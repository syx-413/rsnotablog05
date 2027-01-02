mod blocks;
mod comments;
mod embeds;
mod images;
mod renderer;

use anyhow::{Context, Result};
use futures::stream::{self, StreamExt, TryStreamExt};
use notionrs::Client;
use notionrs::PaginateExt;
use notionrs_types::prelude::*;
use renderer::{HtmlRenderer, TocEntry};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

/// 递归拷贝目录
fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    if !dst.exists() {
        fs::create_dir_all(dst)?;
    }

    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());

        if src_path == Path::new("templates/fonts/LXGWNeoZhiSong.ttf") {
            continue; // Copied only when font subsetting is unavailable.
        }
        if ty.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

// -----------------------------------------------------------
// 渲染上下文
// -----------------------------------------------------------
#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct SiteMeta {
    title: String,
    icon_url: Option<String>,
    cover: Option<String>,
    pages: Vec<PostMetadata>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct PageContext {
    site_meta: SiteMeta,
    post: PostMetadataWithContent,
    root_path: String,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct PostMetadataWithContent {
    title: String,
    content: String,
    date: String,
    tags: Vec<Tag>,
    cover: Option<String>,
    icon_url: Option<String>,
    description: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct PostMetadata {
    title: String,
    url: String,
    date: String,
    tags: Vec<Tag>,
    preview: String,
    publish: bool,
    in_menu: bool,
    in_list: bool,
    icon_url: Option<String>,
    cover: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Tag {
    name: String,
    color: String,
    slug: String,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct TagStat {
    name: String,
    slug: String,
    count: usize,
    color: String,
}

fn slugify(s: &str) -> String {
    s.trim()
        .replace(' ', "-")
        .replace('/', "-")
        .replace('?', "")
        .replace(':', "")
        .replace('*', "")
        .replace('"', "")
        .replace('<', "")
        .replace('>', "")
        .replace('|', "")
        .to_lowercase()
}

fn post_url_for(title: &str, tags: &[Tag]) -> String {
    let category_slug = tags
        .first()
        .map(|tag| tag.slug.as_str())
        .filter(|slug| !slug.is_empty())
        .unwrap_or("uncategorized");

    format!("tag/{}/{}.html", category_slug, slugify(title))
}

fn root_path_for_url(url: &str) -> String {
    let depth = url.matches('/').count();
    if depth == 0 {
        ".".to_string()
    } else {
        std::iter::repeat("..")
            .take(depth)
            .collect::<Vec<_>>()
            .join("/")
    }
}

fn extract_file_url(file: &File) -> Option<String> {
    match file {
        File::External(ext) => Some(ext.external.url.clone()),
        File::NotionHosted(f) => Some(f.file.url.clone()),
        _ => None,
    }
}

fn extract_icon_url(icon: &EmojiAndIcon) -> Option<String> {
    match icon {
        EmojiAndIcon::Emoji(emoji) => Some(emoji.emoji.clone()),
        EmojiAndIcon::File(file) => extract_file_url(file),
        EmojiAndIcon::CustomEmoji(custom) => Some(custom.custom_emoji.url.clone()),
        EmojiAndIcon::Icon(icon) => Some(icon.icon.name.clone()),
    }
}

type GenericPageProperties = HashMap<String, PageProperty>;

async fn query_child_database_json(
    client: &Client,
    database_or_data_source_id: &str,
) -> Result<serde_json::Value> {
    let data_source_response = match client
        .retrieve_data_source()
        .data_source_id(database_or_data_source_id)
        .send()
        .await
    {
        Ok(data_source) => data_source,
        Err(_) => {
            let database = client
                .retrieve_database()
                .database_id(database_or_data_source_id)
                .send()
                .await
                .map_err(|e| anyhow::anyhow!(e))?;

            let data_source_id = database
                .data_sources
                .first()
                .map(|ds| ds.id.trim().to_string())
                .unwrap_or_else(|| database_or_data_source_id.to_string());

            client
                .retrieve_data_source()
                .data_source_id(&data_source_id)
                .send()
                .await
                .map_err(|e| anyhow::anyhow!(e))?
        }
    };

    let query_response = client
        .query_data_source()
        .typed::<GenericPageProperties>()
        .data_source_id(&data_source_response.id)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!(e))?;

    Ok(serde_json::to_value(query_response)?)
}

/// 获取正确的 ID - 如果输入的是数据库 ID，则自动转换为数据源 ID
/// notionrs 库的 query_data_source 方法需要数据源 ID，而不是数据库 ID
/// 此函数会自动检测并转换
async fn get_correct_id(
    client: &Client,
    database_id: &str,
) -> Result<(String, Option<String>, Option<String>)> {
    let database_id_trimmed = database_id.trim();

    if let Ok(response) = client
        .retrieve_database()
        .database_id(database_id_trimmed)
        .send()
        .await
    {
        let icon_url = response.icon.as_ref().and_then(extract_icon_url);
        let cover = response.cover.as_ref().and_then(extract_file_url);
        let id = if !response.data_sources.is_empty() {
            response.data_sources[0].id.trim().to_string()
        } else {
            database_id_trimmed.to_string()
        };
        return Ok((id, icon_url, cover));
    }

    let response = client
        .retrieve_data_source()
        .data_source_id(database_id_trimmed)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!(e))?;

    Ok((
        response.id.trim().to_string(),
        response.icon.as_ref().and_then(extract_icon_url),
        response.cover.as_ref().and_then(extract_file_url),
    ))
}

// -----------------------------------------------------------
// 数据结构 (Notion API 响应映射)
// -----------------------------------------------------------
#[derive(Debug, Clone, Serialize, Deserialize)]
struct MyProperties {
    #[serde(rename = "title")]
    pub title: PageTitleProperty,

    #[serde(rename = "tags")]
    pub tags: PageMultiSelectProperty,

    #[serde(rename = "template")]
    pub template: PageSelectProperty,

    #[serde(rename = "publish")]
    pub publish: PageCheckboxProperty,

    #[serde(rename = "inMenu")]
    pub in_menu: PageCheckboxProperty,

    #[serde(rename = "inList")]
    pub in_list: PageCheckboxProperty,

    #[serde(rename = "date")]
    pub date: PageDateProperty,
}

fn env_truthy(key: &str) -> bool {
    std::env::var(key)
        .map(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

fn normalize_notion_id(id: &str) -> String {
    id.trim().replace('-', "").to_lowercase()
}

#[derive(Default)]
struct BlockCache {
    revision: Option<String>,
    renderer: HtmlRenderer,
    http: reqwest::Client,
    rows: HashMap<String, Arc<Vec<BlockResponse>>>,
    visiting: std::collections::HashSet<String>,
    placed: std::collections::HashSet<String>,
    tab_group: usize,
    toc_rendered: bool,
    children: HashMap<String, String>,
    child_links: HashMap<String, String>,
}

async fn collect_toc_entries(block_id: &str, cache: &mut BlockCache) -> Result<Vec<TocEntry>> {
    if cache.rows.contains_key(block_id) {
        return Ok(Vec::new());
    }
    let results = blocks::children(&cache.http, block_id, cache.revision.as_deref()).await?;
    collect_children(block_id, results, cache).await
}

async fn collect_children(
    block_id: &str,
    mut results: Vec<BlockResponse>,
    cache: &mut BlockCache,
) -> Result<Vec<TocEntry>> {
    let mut entries = Vec::new();
    cache.visiting.insert(normalize_notion_id(block_id));

    for block_res in &mut results {
        match &block_res.block {
            Block::ChildPage { child_page } => {
                cache
                    .children
                    .insert(block_res.id.clone(), child_page.title.clone());
                continue;
            }
            Block::Heading1 { heading_1 } => entries.push(TocEntry {
                level: 1,
                text: heading_1.to_string(),
                anchor_id: HtmlRenderer::heading_anchor_id(&block_res.id),
            }),
            Block::Heading2 { heading_2 } => entries.push(TocEntry {
                level: 2,
                text: heading_2.to_string(),
                anchor_id: HtmlRenderer::heading_anchor_id(&block_res.id),
            }),
            Block::Heading3 { heading_3 } => entries.push(TocEntry {
                level: 3,
                text: heading_3.to_string(),
                anchor_id: HtmlRenderer::heading_anchor_id(&block_res.id),
            }),
            Block::Heading4 { heading_4 } => entries.push(TocEntry {
                level: 4,
                text: heading_4.to_string(),
                anchor_id: HtmlRenderer::heading_anchor_id(&block_res.id),
            }),
            _ => {}
        }

        if let Block::SyncedBlock { synced_block } = &block_res.block
            && let Some(source) = &synced_block.synced_from
        {
            let source_id = &source.block_id;
            if cache.visiting.contains(&normalize_notion_id(source_id)) {
                eprintln!("Warning: cyclic synced block {source_id}");
                block_res.has_children = false;
                continue;
            }
            // A synced source can change independently of the article.
            let revision = cache.revision.take();
            let synced = Box::pin(collect_toc_entries(source_id, cache)).await;
            cache.revision = revision;
            match synced {
                Ok(nested) => {
                    entries.extend(nested);
                    block_res.has_children = true;
                    continue;
                }
                Err(err)
                    if !cache.visiting.contains(&normalize_notion_id(source_id))
                        && err
                            .downcast_ref::<reqwest::Error>()
                            .and_then(|e| e.status())
                            .is_some_and(|s| matches!(s.as_u16(), 403 | 404)) =>
                {
                    eprintln!("Warning: synced source {source_id} unavailable");
                    block_res.has_children = false;
                    continue;
                }
                Err(err) => return Err(err),
            }
        }
        let is_database = matches!(block_res.block, Block::ChildDatabase { .. });
        if block_res.has_children && !is_database {
            entries.extend(Box::pin(collect_toc_entries(&block_res.id, cache)).await?);
        }
    }

    cache.visiting.remove(&normalize_notion_id(block_id));
    cache.rows.insert(block_id.to_owned(), Arc::new(results));
    Ok(entries)
}

async fn print_available_views(client: &Client, data_source_id: &str) {
    let result = client
        .list_views()
        .data_source_id(data_source_id)
        .page_size(100)
        .send()
        .await;

    match result {
        Ok(response) => {
            if response.results.is_empty() {
                println!(">>> 当前 data source 没有可列出的 view");
                return;
            }

            println!(">>> 可用 Views:");
            for view_ref in response.results {
                match client.retrieve_view().view_id(&view_ref.id).send().await {
                    Ok(view) => println!("    - {} [{}] {}", view.name, view.r#type, view.id),
                    Err(err) => eprintln!("!!! 读取 view {} 失败: {}", view_ref.id, err),
                }
            }
        }
        Err(err) => eprintln!("!!! 列出 views 失败: {}", err),
    }
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ViewDirectoryItem {
    id: String,
    name: String,
    view_type: String,
    url: String,
}

async fn list_view_directory_items(
    client: &Client,
    data_source_id: &str,
) -> Result<Vec<ViewDirectoryItem>> {
    let response = client
        .list_views()
        .data_source_id(data_source_id)
        .page_size(100)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!(e))?;

    let mut items = Vec::new();
    for view_ref in response.results {
        let view = client
            .retrieve_view()
            .view_id(&view_ref.id)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!(e))?;

        items.push(ViewDirectoryItem {
            id: view.id,
            name: view.name.clone(),
            view_type: view.r#type.to_string(),
            url: format!("view/{}.html", slugify(&view.name)),
        });
    }

    Ok(items)
}

async fn render_view_page(
    client: &Client,
    tera: &tera::Tera,
    site_meta: &SiteMeta,
    processed_posts_by_id: &HashMap<String, PostMetadata>,
    all_tags: &[TagStat],
    view_id: &str,
) -> Result<()> {
    let view = client
        .retrieve_view()
        .view_id(view_id)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!(e))?;

    let query = client
        .create_view_query()
        .view_id(view_id)
        .page_size(100)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!(e))?;

    let results = client
        .get_view_query_results()
        .view_id(view_id)
        .query_id(&query.id)
        .page_size(100)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!(e))?;

    let mut pages = Vec::new();
    for page_ref in &results.results {
        if let Some(meta) = processed_posts_by_id.get(&normalize_notion_id(&page_ref.id)) {
            pages.push(meta.clone());
        }
    }
    pages.sort_by(|a, b| b.date.cmp(&a.date));

    fs::create_dir_all("public/view")?;

    let view_site_meta = SiteMeta {
        title: format!("View: {}", view.name),
        icon_url: site_meta.icon_url.clone(),
        cover: site_meta.cover.clone(),
        pages: pages.clone(),
    };

    let mut context = tera::Context::new();
    context.insert("siteMeta", &view_site_meta);
    context.insert("viewName", &view.name);
    context.insert("viewType", &view.r#type.to_string());
    context.insert("pages", &pages);
    context.insert("allTags", all_tags);
    context.insert("rootPath", "..");

    let output_path = format!("public/view/{}.html", slugify(&view.name));
    let html = tera.render("view.html", &context)?;
    images::write_page(&output_path, html).await?;
    println!(">>> 已生成实验 View 页面: {}", output_path);

    if let Err(err) = client
        .delete_view_query()
        .view_id(view_id)
        .query_id(&query.id)
        .send()
        .await
    {
        eprintln!("!!! 删除 view query 缓存失败: {}", err);
    }

    Ok(())
}

async fn render_view_directory(
    tera: &tera::Tera,
    site_meta: &SiteMeta,
    items: &[ViewDirectoryItem],
) -> Result<()> {
    fs::create_dir_all("public/view")?;
    let mut context = tera::Context::new();
    context.insert("siteMeta", site_meta);
    context.insert("views", items);
    context.insert("rootPath", "..");
    let html = tera.render("viewIndex.html", &context)?;
    images::write_page("public/view/index.html", html).await?;
    println!(">>> 已生成 View 目录页: public/view/index.html");
    Ok(())
}

async fn get_page_html(
    client: &Client,
    page_id: &str,
    toc_entries: &[TocEntry],
    cache: &mut BlockCache,
) -> Result<(String, String)> {
    let mut html = String::new();
    let mut plain_text = String::new();

    let mut list_stack: Vec<&str> = Vec::new();
    // Multiple synced copies can render the same source within one article.
    let results = cache
        .rows
        .get(page_id)
        .context("缺少已读取的内容块")?
        .clone();

    for block_res in results.iter() {
        let block = &block_res.block;

        // 处理列表分组
        let current_list_type = match block {
            Block::BulletedListItem { .. } => Some("ul"),
            Block::NumberedListItem { .. } => Some("ol"),
            _ => None,
        };

        match (list_stack.last().cloned(), current_list_type) {
            (Some(last), Some(current)) if last == current => {
                // 继续同类型列表
            }
            (Some(last), _) => {
                // 关闭之前的列表
                html.push_str(&format!("</{}>\n", last));
                list_stack.pop();
                // 如果当前也是列表，则开启新列表
                if let Some(current) = current_list_type {
                    let wrapper_class = if current == "ul" {
                        "BulletedListWrapper"
                    } else {
                        "NumberedListWrapper"
                    };
                    html.push_str(&format!("<{} class=\"{}\">\n", current, wrapper_class));
                    list_stack.push(current);
                }
            }
            (None, Some(current)) => {
                // 开启新列表
                let wrapper_class = if current == "ul" {
                    "BulletedListWrapper"
                } else {
                    "NumberedListWrapper"
                };
                html.push_str(&format!("<{} class=\"{}\">\n", current, wrapper_class));
                list_stack.push(current);
            }
            (None, None) => {}
        }

        if let Block::SyncedBlock { synced_block } = block
            && synced_block.synced_from.is_some()
            && !block_res.has_children
        {
            html.push_str(r#"<div class="SyncedBlock">同步内容暂不可用</div>"#);
            continue;
        }

        if matches!(block, Block::ChildPage { .. }) {
            html.push_str(
                cache
                    .child_links
                    .get(&block_res.id)
                    .context("缺少子页面链接")?,
            );
            plain_text.push_str(&block.to_string());
            plain_text.push(' ');
            continue;
        }

        if let Block::Tab { .. } = block {
            cache.tab_group += 1;
            let group = cache.tab_group;
            html.push_str(r#"<div class="NotionTabs">"#);
            let tabs = cache.rows.get(&block_res.id).cloned().unwrap_or_default();
            for (index, tab) in tabs.iter().enumerate() {
                let mut label = String::new();
                if let Block::Paragraph { paragraph } = &tab.block {
                    if let Some(icon) = &paragraph.icon {
                        label.push_str(&HtmlRenderer::render_emoji_and_icon(icon));
                    }
                    label.push_str(&cache.renderer.render_rich_text(&paragraph.rich_text));
                }
                if label.trim().is_empty() {
                    label = format!("选项 {}", index + 1);
                }
                let checked = if index == 0 { " checked" } else { "" };
                html.push_str(&format!(r#"<input type="radio" name="tabs-{group}" id="tab-{group}-{index}"{checked}><label for="tab-{group}-{index}">{label}</label><div class="TabPanel">"#));
                if matches!(tab.block, Block::ChildPage { .. }) {
                    html.push_str(
                        cache
                            .child_links
                            .get(&tab.id)
                            .context("缺少标签内子页面链接")?,
                    );
                } else if !matches!(tab.block, Block::Paragraph { .. }) {
                    html.push_str(&cache.renderer.render_block(&tab.block, &tab.id));
                }
                if tab.has_children && !matches!(tab.block, Block::ChildPage { .. }) {
                    let (body, text) =
                        Box::pin(get_page_html(client, &tab.id, toc_entries, cache)).await?;
                    html.push_str(&body);
                    plain_text.push_str(&text);
                }
                html.push_str("</div>");
            }
            html.push_str("</div>");
            continue;
        }

        let mut block_html_content: String;

        // 处理目录与 ChildDatabase 的内容渲染
        if let Block::TableOfContents { .. } = block {
            // Nested and synced blocks share one fixed sidebar per article.
            if cache.toc_rendered {
                continue;
            }
            cache.toc_rendered = true;
            block_html_content = HtmlRenderer::render_table_of_contents(toc_entries);
        } else if let Block::ChildDatabase { .. } = block {
            if let Ok(db_json) = query_child_database_json(client, &block_res.id).await {
                block_html_content = HtmlRenderer::render_database_table(&db_json);
            } else {
                block_html_content = cache.renderer.render_block(block, &block_res.id);
            }
        } else if let Block::Embed { embed } = block {
            block_html_content = embeds::render_enriched(&embed.url).await;
        } else {
            block_html_content = cache.renderer.render_block(block, &block_res.id);
        }

        // Keep the code block markup intact for the diagram compilers.
        let key = normalize_notion_id(&block_res.id);
        if !block_html_content.is_empty()
            && key.len() == 32
            && key.bytes().all(|b| b.is_ascii_hexdigit())
            && cache.placed.insert(key.clone())
            && !matches!(
                block,
                Block::Heading1 { .. }
                    | Block::Heading2 { .. }
                    | Block::Heading3 { .. }
                    | Block::Heading4 { .. }
            )
        {
            if matches!(
                block,
                Block::Code { .. } | Block::Embed { .. } | Block::TableOfContents { .. }
            ) {
                html.push_str(&format!(r#"<span id="block-{key}"></span>"#));
            } else if let Some(end) = block_html_content.find('>') {
                let at = if block_html_content[..end].ends_with('/') {
                    end - 1
                } else {
                    end
                };
                block_html_content.insert_str(at, &format!(r#" id="block-{key}""#));
            }
        }

        // 处理容器类 Block (Toggle, ColumnList, Column, Table, SyncedBlock)
        match block {
            Block::Toggle { .. }
            | Block::ColumnList { .. }
            | Block::Column { .. }
            | Block::Table { .. }
            | Block::SyncedBlock { .. } => {
                html.push_str(&block_html_content);
                if block_res.has_children {
                    // 对于 Toggle，开启内容包装层
                    if let Block::Toggle { .. } = block {
                        html.push_str("<div class=\"Toggle__Content\">\n");
                    }

                    let children_id = match block {
                        Block::SyncedBlock { synced_block } => synced_block
                            .synced_from
                            .as_ref()
                            .map(|source| &source.block_id)
                            .unwrap_or(&block_res.id),
                        _ => &block_res.id,
                    };
                    let (children_html, children_text) =
                        Box::pin(get_page_html(client, children_id, toc_entries, cache)).await?;
                    html.push_str(&children_html);

                    if let Block::Toggle { .. } = block {
                        html.push_str("</div>\n");
                    }

                    if plain_text.len() < 200 {
                        plain_text.push_str(&children_text);
                    }
                }
                match block {
                    Block::Toggle { .. } => html.push_str("</details>\n"),
                    Block::ColumnList { .. } => html.push_str("</div>\n"),
                    Block::Column { .. } => html.push_str("</div>\n"),
                    Block::Table { .. } => html.push_str("</table></div>\n"),
                    Block::SyncedBlock { .. } => html.push_str("</div>\n"),
                    _ => {}
                }
            }
            _ => {
                html.push_str(&block_html_content);
                if !block_html_content.trim().is_empty()
                    && !matches!(block, Block::Image { .. } | Block::File { .. })
                {
                    plain_text.push_str(&block.to_string());
                    plain_text.push(' ');
                }

                // 关键修复：ChildDatabase 虽然可能有子节点（Notion 内部视图），
                // 但这些视图在公开 API 中往往无法正常渲染，会导致“黑框”错误。
                // 此处我们排除 ChildDatabase，不允许其递归渲染子节点。
                let is_database = matches!(block, Block::ChildDatabase { .. });

                if block_res.has_children && !is_database {
                    let (children_html, children_text) =
                        Box::pin(get_page_html(client, &block_res.id, toc_entries, cache)).await?;
                    // 对于普通的有子节点的 block，保持缩进
                    html.push_str("<div style=\"margin-left: 20px;\">");
                    html.push_str(&children_html);
                    html.push_str("</div>\n");
                    if plain_text.len() < 200 {
                        plain_text.push_str(&children_text);
                    }
                }
            }
        }
    }

    // 闭合可能存在的列表
    if let Some(last) = list_stack.pop() {
        html.push_str(&format!("</{}>\n", last));
    }
    Ok((html, plain_text))
}

// Discover every published page before resolving links, regardless of fetch order.
type LoadedPages = HashMap<String, (BlockCache, Vec<TocEntry>)>;

async fn load_tree(http: &reqwest::Client, root: &str, revision: String) -> Result<LoadedPages> {
    let mut pages = LoadedPages::new();
    let mut pending = vec![(root.to_owned(), revision)];
    while let Some((id, stamp)) = pending.pop() {
        let key = normalize_notion_id(&id);
        if pages.contains_key(&key) {
            continue;
        }
        anyhow::ensure!(
            !key.is_empty() && key.chars().all(|c| c.is_ascii_hexdigit()),
            "无效页面 ID"
        );
        let mut cache = BlockCache {
            http: http.clone(),
            revision: Some(stamp),
            ..Default::default()
        };
        let entries = collect_toc_entries(&id, &mut cache)
            .await
            .with_context(|| format!("读取文章失败: {id}"))?;
        // Child page blocks always come from freshly requested lists.
        for row in cache.rows.values().flat_map(|rows| rows.iter()) {
            if matches!(row.block, Block::ChildPage { .. }) {
                pending.push((row.id.clone(), row.last_edited_time.to_string()));
            }
        }
        pages.insert(key, (cache, entries));
    }
    Ok(pages)
}

fn child_url(root: &str, slug: &str) -> String {
    format!("subpages/{root}/{slug}.html")
}

type LoadedArticle = (String, PostMetadata, LoadedPages);

fn build_routes(
    loaded: &[LoadedArticle],
) -> Result<(HashMap<String, String>, std::collections::HashSet<String>)> {
    let mut routes = HashMap::new();
    let mut paths = std::collections::HashSet::new();
    for (id, meta, pages) in loaded {
        let root = normalize_notion_id(id);
        anyhow::ensure!(paths.insert(meta.url.clone()), "文章路径重复：{}", meta.url);
        routes.insert(root.clone(), meta.url.clone());
        for key in pages.keys().filter(|k| *k != &root) {
            let url = child_url(&root, key);
            paths.insert(url.clone());
            routes.entry(key.clone()).or_insert(url);
        }
    }
    for (_, _, pages) in loaded {
        for (page_id, (cache, _)) in pages {
            let path = routes[page_id].clone();
            for row in cache.rows.values().flat_map(|rows| rows.iter()) {
                let key = normalize_notion_id(&row.id);
                let anchor = match row.block {
                    Block::ChildPage { .. } | Block::Template { .. } | Block::Tab { .. } => {
                        continue;
                    }
                    Block::Heading1 { .. }
                    | Block::Heading2 { .. }
                    | Block::Heading3 { .. }
                    | Block::Heading4 { .. } => HtmlRenderer::heading_anchor_id(&row.id),
                    _ => format!("block-{key}"),
                };
                routes
                    .entry(key)
                    .or_insert_with(|| format!("{path}#{anchor}"));
            }
        }
    }
    Ok((routes, paths))
}

struct ArticleTree<'a> {
    pages: LoadedPages,
    routes: Arc<HashMap<String, String>>,
    client: &'a Client,
    tera: &'a tera::Tera,
    comments: &'a [comments::Comment],
    site: &'a SiteMeta,
    root: String,
    seen: std::collections::HashSet<String>,
}

impl ArticleTree<'_> {
    async fn render(
        &mut self,
        page_id: &str,
        meta: &mut PostMetadata,
        parent: Option<&PostMetadata>,
    ) -> Result<()> {
        let (mut cache, toc_entries) = self
            .pages
            .remove(&normalize_notion_id(page_id))
            .context("页面未加载或出现循环引用")?;
        cache.renderer.root_path = root_path_for_url(&meta.url);
        cache.renderer.page_links = self.routes.clone();
        // Render descendants first so previews also work for file:// pages.
        for (id, title) in std::mem::take(&mut cache.children) {
            let slug = normalize_notion_id(&id);
            let url = if slug == self.root {
                self.routes[&slug].clone()
            } else {
                child_url(&self.root, &slug)
            };
            let mut child = PostMetadata {
                title: if title.trim().is_empty() {
                    "无标题".into()
                } else {
                    title
                },
                url,
                tags: meta.tags.clone(),
                date: String::new(),
                preview: String::new(),
                publish: true,
                in_menu: false,
                in_list: false,
                icon_url: None,
                cover: None,
            };
            if self.seen.insert(slug) {
                Box::pin(self.render(&id, &mut child, Some(meta))).await?;
            }
            let href = format!("{}/{}", root_path_for_url(&meta.url), child.url);
            cache.child_links.insert(
                id,
                HtmlRenderer::child_link(&href, &child.title, &child.preview),
            );
        }
        let (mut content_html, plain_text) =
            get_page_html(self.client, page_id, &toc_entries, &mut cache)
                .await
                .with_context(|| format!("渲染文章失败: {} ({page_id})", meta.title))?;

        if parent.is_some() && !cache.toc_rendered {
            content_html.insert_str(0, &HtmlRenderer::render_table_of_contents(&toc_entries));
        }
        let preview = if plain_text.chars().count() > 150 {
            format!("{}...", plain_text.chars().take(150).collect::<String>())
        } else {
            plain_text
        };
        meta.preview = preview;

        let post_context = PostMetadataWithContent {
            title: meta.title.clone(),
            content: content_html,
            date: meta.date.clone(),
            tags: meta.tags.clone(),
            cover: meta.cover.clone(),
            icon_url: meta.icon_url.clone(),
            description: Some(meta.preview.clone()),
        };

        let context = PageContext {
            site_meta: self.site.clone(),
            post: post_context,
            root_path: root_path_for_url(&meta.url),
        };

        // 根据标题或标签选择模板
        let is_note = parent.is_none()
            && (meta.title == "Note" || meta.tags.iter().any(|t| t.name == "Note"));
        let template_name = if is_note { "note.html" } else { "post.html" };

        let mut data = tera::Context::from_serialize(&context)?;
        let page = normalize_notion_id(page_id);
        let approved: Vec<_> = self.comments.iter().filter(|c| c.page == page).collect();
        let listed = self.site.pages.iter().filter(|p| p.publish && p.in_list);
        let linked_tags: Vec<_> = meta
            .tags
            .iter()
            .filter(|tag| {
                listed
                    .clone()
                    .any(|p| p.tags.iter().any(|t| t.name == tag.name))
            })
            .collect();
        data.insert(
            "linkedTags",
            &linked_tags.iter().map(|tag| &tag.slug).collect::<Vec<_>>(),
        );
        data.insert("commentPage", &page);
        data.insert("comments", &approved);
        if let Some(parent) = parent {
            data.insert("parentUrl", &parent.url);
            data.insert("parentTitle", &parent.title);
        }
        if !is_note {
            data.insert("tagLink", &linked_tags.first());
            let related: Vec<_> = listed
                .filter(|p| p.url != meta.url)
                .filter(|p| {
                    p.tags
                        .iter()
                        .any(|t| meta.tags.iter().any(|m| m.name == t.name))
                })
                .take(4)
                .collect();
            data.insert("related", &related);
        }
        let rendered = self.tera.render(template_name, &data)?;
        let output_path = Path::new("public").join(&meta.url);
        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent)?;
        }
        images::write_page(output_path, rendered).await?;

        Ok(())
    }
}

fn optimize_assets(paths: &std::collections::HashSet<String>) -> Result<()> {
    let mut manifest: Vec<_> = paths.iter().collect();
    manifest.sort();
    fs::create_dir_all("target")?;
    fs::write("target/site-pages.json", serde_json::to_vec(&manifest)?)?;
    let python = [
        "target/asset-venv/bin/python",
        "target/asset-venv/Scripts/python.exe",
    ]
    .into_iter()
    .find(|p| Path::new(p).is_file())
    .unwrap_or(if cfg!(windows) { "python" } else { "python3" });
    let status = std::process::Command::new(python)
        .args(["scripts/optimize-assets.py", "--manifest"])
        .status();
    if matches!(&status, Ok(exit) if exit.success()) {
        return Ok(());
    }
    fs::copy(
        "templates/fonts/LXGWNeoZhiSong.ttf",
        "public/fonts/LXGWNeoZhiSong.ttf",
    )?;
    anyhow::ensure!(
        !env_truthy("REQUIRE_ASSET_OPTIMIZATION"),
        "资源优化失败: {status:?}"
    );
    eprintln!("资源优化不可用，保留原始资源。请安装 scripts/requirements-assets.txt 中的依赖。");
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    // 从环境变量读取配置
    let notion_token = std::env::var("NOTION_TOKEN").context("未设置 NOTION_TOKEN 环境变量")?;
    let database_id = std::env::var("DATABASE_ID").context("未设置 DATABASE_ID 环境变量")?;
    let site_title = std::env::var("SITE_TITLE").unwrap_or_else(|_| "My Blog".to_string());
    let comments: Vec<comments::Comment> =
        serde_json::from_str(&fs::read_to_string("comments.json")?)
            .context("无法解析 comments.json")?;
    let site_cover_override = std::env::var("SITE_COVER").ok();
    let print_notion_views = env_truthy("PRINT_NOTION_VIEWS");
    let generate_view_directory = env_truthy("GENERATE_VIEW_DIRECTORY");
    let notion_view_id = std::env::var("NOTION_VIEW_ID")
        .ok()
        .filter(|v| !v.trim().is_empty());

    println!(">>> 配置信息:");
    println!("    Database ID: {}", database_id);
    println!("    Site Title: {}", site_title);
    if let Some(view_id) = &notion_view_id {
        println!("    实验 View ID: {}", view_id);
    }
    if generate_view_directory {
        println!("    生成 View 目录: 开启");
    }

    let client = Arc::new(Client::new(&notion_token));

    // 尝试获取数据库信息以确定正确的 ID 类型
    // 自动获取正确的数据源 ID (以及全站图标/封面)
    let (data_source_id, site_icon, site_cover) = get_correct_id(&client, &database_id).await?;

    if print_notion_views {
        print_available_views(&client, &data_source_id).await;
    }

    // 2. 初始化 Tera 模板引擎
    let mut tera = tera::Tera::new("templates/**/*.html")?;
    tera.full_reload()?;
    let tera = Arc::new(tera);

    // 3. 获取所有文章元数据
    println!(">>> 正在获取文章列表...");
    let filter = Filter::timestamp_is_not_empty();
    let response = client
        .query_data_source()
        .typed::<MyProperties>()
        .data_source_id(&data_source_id)
        .filter(filter)
        .into_stream()
        .try_collect::<Vec<_>>()
        .await
        .map_err(|e| anyhow::anyhow!(e))?;

    let mut all_posts = Vec::new();

    for page in response {
        let p = page.properties;

        // 如果没有点击 publish，则完全跳过该文章的研究与元数据生成
        if !p.publish.checkbox {
            continue;
        }

        let title = p.title.to_string();

        let date_str = p
            .date
            .date
            .as_ref()
            .and_then(|d| d.start.as_ref())
            .map(|dt| dt.to_string())
            .unwrap_or_else(|| "".to_string());

        // 提取页面图标 (Emoji 或 URL)
        let icon_url = page.icon.as_ref().and_then(extract_icon_url);

        // 提取封面图片 URL
        let cover = page.cover.as_ref().and_then(extract_file_url);

        let tags: Vec<Tag> = p
            .tags
            .multi_select
            .iter()
            .map(|opt| {
                let mut color = format!("{:?}", opt.color).to_lowercase();
                if color.starts_with("some(") {
                    color = color
                        .strip_prefix("some(")
                        .unwrap()
                        .strip_suffix(")")
                        .unwrap()
                        .to_string();
                }
                Tag {
                    name: opt.name.clone(),
                    color,
                    slug: slugify(&opt.name),
                }
            })
            .collect();
        let url = post_url_for(&title, &tags);

        all_posts.push((
            page.id.to_string(),
            PostMetadata {
                title,
                url,
                date: date_str,
                tags,
                preview: "".to_string(), // 稍后填充
                publish: p.publish.checkbox,
                in_menu: p.in_menu.checkbox,
                in_list: p.in_list.checkbox,
                icon_url,
                cover,
            },
            page.last_edited_time.to_string(),
        ));
    }

    // 按日期降序排序 (最新的在前)
    all_posts.sort_by(|a, b| b.1.date.cmp(&a.1.date));

    let site_meta = SiteMeta {
        title: site_title,
        icon_url: site_icon,
        cover: site_cover_override.or(site_cover),
        pages: all_posts.iter().map(|(_, m, _)| m.clone()).collect(),
    };

    fs::create_dir_all("public")?;

    // 4. 并发处理每篇文章
    let http = blocks::client(&notion_token)?;
    let concurrency_limit = 5;
    let loaded = stream::iter(all_posts)
        .map(|(id, meta, revision)| {
            let http = &http;
            async move {
                let pages = load_tree(http, &id, revision)
                    .await
                    .with_context(|| meta.title.clone())?;
                Ok::<_, anyhow::Error>((id, meta, pages))
            }
        })
        .buffered(concurrency_limit)
        .try_collect::<Vec<_>>()
        .await?;
    blocks::report();
    let (routes, mut paths) = build_routes(&loaded)?;
    let routes = Arc::new(routes);
    let mut posts_stream = stream::iter(loaded)
        .map(|(page_id, mut meta, pages)| {
            let routes = routes.clone();
            let client = Arc::clone(&client);
            let comments = &comments;
            let tera = Arc::clone(&tera);
            let site_meta = site_meta.clone();

            async move {
                println!(">>> 正在处理: {} ({})", meta.title, page_id);
                let mut tree = ArticleTree {
                    pages,
                    routes,
                    client: &client,
                    comments,
                    tera: &tera,
                    site: &site_meta,
                    root: normalize_notion_id(&page_id),
                    seen: [normalize_notion_id(&page_id)].into(),
                };
                tree.render(&page_id, &mut meta, None).await?;
                Ok::<_, anyhow::Error>((page_id, meta))
            }
        })
        .buffer_unordered(concurrency_limit);

    let mut processed_posts = Vec::new();
    let mut posts_meta_for_index = Vec::new();
    let mut failures = 0;
    while let Some(res) = posts_stream.next().await {
        match res {
            Err(err) => {
                failures += 1;
                eprintln!("文章生成失败: {err:#}");
            }
            Ok((page_id, meta)) => {
                processed_posts.push((page_id.clone(), meta.clone()));
                if meta.in_list {
                    posts_meta_for_index.push(meta);
                }
            }
        }
    }
    anyhow::ensure!(
        failures == 0,
        "{failures} 篇文章生成失败，保留原有首页和标签页"
    );

    // 重新排序，因为并發處理會打亂順序
    posts_meta_for_index.sort_by(|a, b| b.date.cmp(&a.date));

    // 文章归档筛选和标签页共用已发布文章的主题统计。
    let mut tags_map: HashMap<String, Vec<PostMetadata>> = HashMap::new();
    for post in &posts_meta_for_index {
        for tag in &post.tags {
            tags_map
                .entry(tag.name.clone())
                .or_insert_with(Vec::new)
                .push(post.clone());
        }
    }

    // 计算标签统计信息
    let mut all_tags: Vec<TagStat> = Vec::new();
    for (tag_name, posts) in &tags_map {
        let color = posts
            .first()
            .and_then(|p| p.tags.iter().find(|t| t.name == *tag_name))
            .map(|t| t.color.clone())
            .unwrap_or_else(|| "default".to_string());

        all_tags.push(TagStat {
            name: tag_name.clone(),
            slug: slugify(tag_name),
            count: posts.len(),
            color,
        });
    }
    all_tags.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));

    // 5. 渲染首页
    println!(">>> 正在生成首页...");
    let mut index_context = tera::Context::new();
    index_context.insert("siteMeta", &site_meta);
    // Skip standalone links and Notion color markers in the home page excerpts.
    for post in &mut posts_meta_for_index {
        post.preview = post
            .preview
            .split_whitespace()
            .filter(|word| !word.contains("://") && *word != "gray")
            .collect::<Vec<_>>()
            .join(" ");
    }
    index_context.insert("pages", &posts_meta_for_index);
    index_context.insert("allTags", &all_tags);
    index_context.insert("rootPath", ".");
    let index_html = tera.render("index.html", &index_context)?;
    images::write_page("public/index.html", index_html).await?;
    let archive_html = tera.render("archive.html", &index_context)?;
    images::write_page("public/archive.html", archive_html).await?;

    // 6. 生成标签页
    println!(">>> 正在生成标签页...");
    fs::create_dir_all("public/tag")?;

    let processed_posts_by_id: HashMap<String, PostMetadata> = processed_posts
        .into_iter()
        .map(|(id, meta)| (normalize_notion_id(&id), meta))
        .collect();

    if generate_view_directory {
        match list_view_directory_items(&client, &data_source_id).await {
            Ok(items) => {
                if let Err(err) = render_view_directory(&tera, &site_meta, &items).await {
                    eprintln!("!!! 生成 View 目录页失败: {}", err);
                }
            }
            Err(err) => eprintln!("!!! 获取 View 目录失败: {}", err),
        }
    }

    // 渲染每个标签的页面
    for (tag_name, tag_posts) in tags_map {
        let safe_tag_name = slugify(&tag_name);
        paths.insert(format!("tag/{safe_tag_name}.html"));
        let filename = format!("public/tag/{}.html", safe_tag_name);

        let mut context = tera::Context::new();
        context.insert("siteMeta", &site_meta);
        context.insert("tagName", &tag_name);
        context.insert("pages", &tag_posts);
        context.insert("allTags", &all_tags);
        context.insert("rootPath", "..");

        let template_name = if tera.get_template_names().any(|t| t == "tag.html") {
            "tag.html"
        } else {
            "index.html"
        };

        let html = tera.render(template_name, &context)?;
        images::write_page(filename, html).await?;
    }

    if let Some(view_id) = notion_view_id {
        if let Err(err) = render_view_page(
            &client,
            &tera,
            &site_meta,
            &processed_posts_by_id,
            &all_tags,
            &view_id,
        )
        .await
        {
            eprintln!("!!! 生成实验 View 页面失败: {}", err);
        }
    }

    // 7. 拷贝静态资源
    if Path::new("templates/main.css").exists() {
        fs::copy("templates/main.css", "public/main.css")?;
    }

    let assets_dirs = ["assets", "css", "fonts"];
    for dir in assets_dirs {
        let src = Path::new("templates").join(dir);
        if src.exists() {
            println!(">>> 正在拷贝静态资源: {}...", dir);
            let dst = Path::new("public").join(dir);
            copy_dir_recursive(&src, &dst)?;
        }
    }

    let note = processed_posts_by_id
        .values()
        .find(|meta| meta.title == "Note");
    let note_html = note
        .map(|meta| fs::read_to_string(Path::new("public").join(&meta.url)))
        .transpose()?;
    embeds::write_player_config(note_html.as_deref(), note.map(|meta| meta.url.as_str()))?;

    paths.extend(["index.html".into(), "archive.html".into()]);
    optimize_assets(&paths)?;
    println!(">>> 全部完成！请查看 public/index.html");

    Ok(())
}

#[test]
fn mermaid_script_only_loads_for_diagrams() {
    let tera = tera::Tera::new("templates/**/*.html").unwrap();
    for language in ["rust", "mermaid"] {
        let content =
            format!(r#"<pre class="Code"><code class="language-{language}"></code></pre>"#);
        let mut context = tera::Context::new();
        context.insert("post", &serde_json::json!({ "content": content }));
        context.insert("rootPath", "../..");
        let html = tera.render("partials/mermaid.html", &context).unwrap();
        assert_eq!(html.contains("/assets/mermaid.js"), language == "mermaid");
        assert_eq!(html.contains("/assets/pele/pele.js"), language == "mermaid");
        assert!(!html.contains("type=\"module\""));
    }
}

#[test]
fn wavedrom_loads_for_wavejson_but_not_ordinary_json() {
    let tera = tera::Tera::new("templates/**/*.html").unwrap();
    for (source, expected) in [
        ("{ signal: [{ wave: 'p...' }] }", true),
        ("{&quot;wave&quot; : &quot;01&quot;}", true),
        ("{&quot;title&quot;: &quot;wave&quot;}", false),
    ] {
        let content =
            format!(r#"<pre class="Code"><code class="language-json">{source}</code></pre>"#);
        let mut context = tera::Context::new();
        context.insert("post", &serde_json::json!({ "content": content }));
        let html = tera.render("partials/mermaid.html", &context).unwrap();
        assert_eq!(html.contains("/assets/diagram-theme.js"), expected);
        assert_eq!(html.contains("/assets/wavedrom/wavedrom.min.js"), expected);
        assert_eq!(html.contains("/assets/mermaid.js"), expected);
        assert!(!html.contains("pele.js"));
    }
}

#[test]
fn hdl_pages_load_port_diagrams_without_wave_or_pele() {
    let tera = tera::Tera::new("templates/**/*.html").unwrap();
    for language in ["vhdl", "verilog", "systemverilog"] {
        let content =
            format!(r#"<pre class="Code"><code class="language-{language}"></code></pre>"#);
        let mut context = tera::Context::new();
        context.insert("post", &serde_json::json!({ "content": content }));
        let html = tera.render("partials/mermaid.html", &context).unwrap();
        assert!(html.contains("/assets/hdl.js"));
        assert!(html.contains("/assets/mermaid.js"));
        assert!(!html.contains("wavedrom.min.js"));
        assert!(!html.contains("pele.js"));
    }
}

#[test]
fn engineering_assets_load_only_for_matching_code() {
    let tera = tera::Tera::new("templates/**/*.html").unwrap();
    for (source, plot, circuit) in [
        ("{&quot;plot&quot;: &quot;bode&quot;}", true, false),
        ("{ circuit: 'buck' }", false, true),
        ("{ wave: 'p...' }", false, false),
        ("{ title: 'notes' }", false, false),
    ] {
        let mut ctx = tera::Context::new();
        let content =
            format!(r#"<pre class="Code"><code class="language-json">{source}</code></pre>"#);
        ctx.insert("post", &serde_json::json!({ "content": content }));
        ctx.insert("rootPath", "../..");
        let html = tera.render("partials/mermaid.html", &ctx).unwrap();
        assert_eq!(html.contains("plotly-basic.min.js"), plot);
        assert_eq!(html.contains("svg.min.js"), circuit);
        assert_eq!(html.contains("engineering.js"), plot || circuit);
        assert!(html.matches("json5.min.js").count() <= 1);
    }
}

#[test]
fn post_navigation_handles_single_and_related_posts() {
    let tera = tera::Tera::new("templates/**/*.html").unwrap();
    let mut data = tera::Context::new();
    data.insert("rootPath", "../..");
    data.insert("related", &serde_json::json!([]));
    data.insert("tagLink", &serde_json::Value::Null);
    let html = tera.render("partials/postNav.html", &data).unwrap();
    assert!(!html.contains("popovertarget="));
    assert!(html.contains("data-edge=\"top\""));
    assert!(html.contains("data-edge=\"bottom\""));

    data.insert(
        "tagLink",
        &serde_json::json!({"name":"C2000","slug":"c2000"}),
    );
    let html = tera.render("partials/postNav.html", &data).unwrap();
    assert!(html.contains("popovertarget=\"post-related\""));
    assert!(html.contains("id=\"post-related\""));
    assert!(html.contains("/tag/c2000.html"));
    assert!(!html.contains("同标签文章"));

    data.insert(
        "related",
        &serde_json::json!([{"title":"PWM","url":"pwm.html"}]),
    );
    let html = tera.render("partials/postNav.html", &data).unwrap();
    assert!(html.contains("同标签文章"));
    assert!(html.contains("/pwm.html\">PWM</a>"));
}

#[test]
fn only_generated_tag_archives_are_linked() {
    let tera = tera::Tera::new("templates/**/*.html").unwrap();
    let data = tera::Context::from_value(serde_json::json!({
        "rootPath":"../..", "linkedTags":["rust"], "post":{"title":"test","tags":[
            {"name":"Rust","slug":"rust","color":"gray"},
            {"name":"Wiki","slug":"wiki","color":"blue"}]}
    }))
    .unwrap();
    let html = tera.render("partials/postHeader.html", &data).unwrap();
    assert!(html.contains("tag/rust.html"));
    assert!(html.contains("Wiki</span>"));
    assert!(!html.contains("tag/wiki.html"));
}
