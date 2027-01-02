use anyhow::{Context, Result};
use notionrs_types::prelude::BlockResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};
use tokio::time::{Duration, Instant, sleep_until};

#[derive(Deserialize)]
struct Page {
    results: Vec<Value>,
    has_more: bool,
    next_cursor: Option<String>,
}

fn parse_blocks(rows: Vec<Value>) -> Vec<BlockResponse> {
    // Old columns may omit the ratio. Split the remaining width equally.
    let columns = rows.iter().filter(|r| r["type"] == "column");
    let count = columns.clone().count();
    let widths = columns.filter_map(|r| r["column"]["width_ratio"].as_f64().filter(|w| *w > 0.0));
    let missing = count - widths.clone().count();
    let remaining = 1.0 - widths.sum::<f64>();
    let ratio = if missing > 0 && remaining > 0.0 {
        remaining / missing as f64
    } else {
        1.0 / count.max(1) as f64
    };
    rows.into_iter()
        .filter_map(|mut row| {
            if row["type"] == "column"
                && row["column"].is_object()
                && !row["column"]["width_ratio"]
                    .as_f64()
                    .is_some_and(|w| w > 0.0)
            {
                row["column"]["width_ratio"] = json!(ratio);
            }
            // notionrs_types does not yet model the standalone link_to_page block.
            if row["type"] == "link_to_page"
                && let Some(id) = row["link_to_page"]["page_id"].as_str()
            {
                let label = notionrs_types::prelude::RichText::from("打开关联页面").href(format!(
                    "https://www.notion.so/{}",
                    crate::normalize_notion_id(id)
                ));
                row["type"] = json!("paragraph");
                row["paragraph"] = json!({"color":"default", "rich_text":[label]});
            }
            match BlockResponse::deserialize(&row) {
                Ok(block) => Some(block),
                Err(err) => {
                    eprintln!(
                        "Warning: block {} ({}) failed to parse: {err}",
                        row["id"], row["type"]
                    );
                    // Keep the original ID and child flag so recursion still works.
                    let obj = row.as_object_mut()?;
                    let kind = obj.insert("type".into(), json!("unsupported"))?;
                    obj.insert("unsupported".into(), json!({"block_type":kind}));
                    serde_json::from_value(row).ok()
                }
            }
        })
        .collect()
}

pub fn client(token: &str) -> Result<reqwest::Client> {
    use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};
    let mut auth = HeaderValue::from_str(&format!("Bearer {token}"))?;
    auth.set_sensitive(true);
    let mut headers = HeaderMap::new();
    headers.insert(AUTHORIZATION, auth);
    headers.insert("notion-version", HeaderValue::from_static("2026-03-11"));
    Ok(reqwest::Client::builder()
        .default_headers(headers)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(60))
        .build()?)
}

static HITS: AtomicUsize = AtomicUsize::new(0);
static FETCHES: AtomicUsize = AtomicUsize::new(0);

pub fn report() {
    println!(
        "内容块列表：复用 {}，拉取 {}",
        HITS.load(Ordering::Relaxed),
        FETCHES.load(Ordering::Relaxed)
    );
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    revision: String,
    rows: Vec<Value>,
}

fn snapshot_path(id: &str) -> std::path::PathBuf {
    Path::new("target/notion-blocks/v1").join(format!("{:x}.json", Sha256::digest(id.as_bytes())))
}

fn read_snapshot(path: &Path, revision: &str) -> Option<Vec<Value>> {
    let snapshot: Snapshot = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    (snapshot.revision == revision
        && snapshot
            .rows
            .iter()
            .all(|r| r["id"].is_string() && r["type"].is_string()))
    .then_some(snapshot.rows)
}

fn store_snapshot(path: &Path, snapshot: &Snapshot) -> Result<()> {
    // Always refresh lists containing child metadata, expiring files or synced content.
    let bytes = serde_json::to_vec(snapshot)?;
    let text = std::str::from_utf8(&bytes)?;
    if snapshot
        .rows
        .iter()
        .any(|r| matches!(r["type"].as_str(), Some("child_page" | "synced_block")))
        || text.contains("expiry_time")
        || text.to_ascii_lowercase().contains("x-amz-")
    {
        return Ok(());
    }
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, path)?;
    Ok(())
}

pub async fn children(
    client: &reqwest::Client,
    id: &str,
    revision: Option<&str>,
) -> Result<Vec<BlockResponse>> {
    let path = snapshot_path(id);
    if let Some(stamp) = revision
        && !crate::env_truthy("NOTION_FORCE_REFRESH")
        && let Some(rows) = read_snapshot(&path, stamp)
    {
        HITS.fetch_add(1, Ordering::Relaxed);
        return Ok(parse_blocks(rows));
    }
    FETCHES.fetch_add(1, Ordering::Relaxed);
    let snapshot = Snapshot {
        revision: revision.unwrap_or_default().to_owned(),
        rows: fetch_rows(client, id).await?,
    };
    if revision.is_some()
        && let Err(e) = store_snapshot(&path, &snapshot)
    {
        eprintln!("无法更新内容缓存 {id}: {e}");
    }
    Ok(parse_blocks(snapshot.rows))
}

async fn fetch_rows(client: &reqwest::Client, id: &str) -> Result<Vec<Value>> {
    static NEXT: tokio::sync::Mutex<Option<Instant>> = tokio::sync::Mutex::const_new(None);
    let url = format!("https://api.notion.com/v1/blocks/{id}/children");
    let mut cursor: Option<String> = None;
    let mut rows = Vec::new();
    let mut retries = 0;
    loop {
        {
            let mut next = NEXT.lock().await;
            if let Some(deadline) = *next {
                sleep_until(deadline).await;
            }
            *next = Some(Instant::now() + Duration::from_millis(370));
        }
        let mut request = client.get(&url).query(&[("page_size", 100)]);
        if let Some(value) = &cursor {
            request = request.query(&[("start_cursor", value)]);
        }
        let response = request.send().await?;
        if response.status() == 429 && retries < 4 {
            let delay = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0)
                .max(1 << retries);
            retries += 1;
            eprintln!("Notion 429: {id}, retry {retries}/4 in {delay}s");
            let mut next = NEXT.lock().await;
            *next = (*next).max(Some(Instant::now() + Duration::from_secs(delay)));
            continue;
        }
        let page: Page = serde_json::from_slice(&response.error_for_status()?.bytes().await?)?;
        rows.extend(page.results);
        if !page.has_more {
            return Ok(rows);
        }
        cursor = Some(
            page.next_cursor
                .context("Missing Notion pagination cursor")?,
        );
        retries = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notionrs_types::prelude::Block;

    fn column(id: &str, data: Value) -> Value {
        json!({
            "object":"block", "id":id, "type":"column", "column":data,
            "parent":{"type":"block_id","block_id":"parent"},
            "created_time":"2024-01-01T00:00:00Z","last_edited_time":"2024-01-01T00:00:00Z",
            "created_by":{"object":"user","id":"user"},
            "last_edited_by":{"object":"user","id":"user"},
            "has_children":true,"in_trash":false
        })
    }

    #[test]
    fn snapshots_require_exact_revision_and_exclude_transient_content() {
        let path = snapshot_path(&format!("test-{}", std::process::id()));
        let mut snapshot = Snapshot {
            revision: "v1".into(),
            rows: vec![column("abc", json!({}))],
        };
        store_snapshot(&path, &snapshot).unwrap();
        assert_eq!(read_snapshot(&path, "v1").unwrap(), snapshot.rows);
        assert!(read_snapshot(&path, "v2").is_none());
        fs::write(&path, b"truncated").unwrap();
        assert!(read_snapshot(&path, "v1").is_none());
        fs::remove_file(&path).unwrap();
        for row in [
            json!({"type":"child_page"}),
            json!({"type":"synced_block"}),
            json!({"url":"https://example.org/?X-Amz-Signature=secret"}),
            json!({"expiry_time":"tomorrow"}),
        ] {
            snapshot.rows = vec![row];
            store_snapshot(&path, &snapshot).unwrap();
            assert!(!path.exists());
        }
    }

    #[tokio::test]
    async fn unchanged_article_loads_from_disk_and_builds_routes_without_network() {
        if crate::env_truthy("NOTION_FORCE_REFRESH") {
            return;
        }
        let page = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let id = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let path = snapshot_path(page);
        let mut row = column(id, json!({}));
        row["type"] = json!("heading_2");
        row["heading_2"] = json!({"color":"default", "is_toggleable":false,
            "rich_text":[notionrs_types::prelude::RichText::from("Buck")]});
        row["has_children"] = json!(false);
        let snapshot = Snapshot {
            revision: "2027".into(),
            rows: vec![row],
        };
        store_snapshot(&path, &snapshot).unwrap();
        let pages = crate::load_tree(&reqwest::Client::new(), page, "2027".into())
            .await
            .unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(pages[page].1[0].text, "Buck");
        let meta = crate::PostMetadata {
            title: "DCDC".into(),
            url: "tag/power/dcdc.html".into(),
            date: String::new(),
            tags: vec![],
            preview: String::new(),
            publish: true,
            in_menu: false,
            in_list: true,
            icon_url: None,
            cover: None,
        };
        let (routes, paths) = crate::build_routes(&[(page.into(), meta, pages)]).unwrap();
        assert!(paths.contains("tag/power/dcdc.html"));
        let renderer = crate::HtmlRenderer {
            page_links: routes.into(),
            root_path: "../..".into(),
        };
        let html = renderer.render_rich_text(&[notionrs_types::prelude::RichText::from("Buck")
            .href(format!("https://app.notion.com/p/{page}#{id}"))]);
        assert!(
            html.contains(&format!("../../tag/power/dcdc.html#heading-{id}")),
            "{html}"
        );
    }

    #[tokio::test]
    async fn cross_article_links_resolve_blocks_without_changing_external_links() {
        use notionrs_types::prelude::RichText;
        let root = "11111111111111111111111111111111";
        let page = "22222222222222222222222222222222";
        let block = "33333333333333333333333333333333";
        let mut link = column("link", json!({}));
        link["type"] = json!("link_to_page");
        link["link_to_page"] = json!({"type":"page_id","page_id":page});
        link["has_children"] = json!(false);
        let mut rows = parse_blocks(vec![link]);
        rows.push(fixture(block,"paragraph",json!({"color":"default","rich_text":[
            RichText::from("跳到段落").href(format!("https://app.notion.com/p/{page}?pvs=204#{block}")),
            RichText::from("外站").href(format!("https://example.org/{page}"))
        ]}),false));
        let mut cache = cache();
        cache.renderer.root_path = "../..".into();
        cache.renderer.page_links = std::sync::Arc::new(std::collections::HashMap::from([
            (page.to_owned(), "tag/a/b.html".into()),
            (block.to_owned(), format!("tag/a/b.html#block-{block}")),
        ]));
        let entries = crate::collect_children(root, rows, &mut cache)
            .await
            .unwrap();
        let (html, _) =
            crate::get_page_html(&crate::Client::new("test"), root, &entries, &mut cache)
                .await
                .unwrap();
        assert!(
            html.contains(r#"href="../../tag/a/b.html">打开关联页面"#),
            "{html}"
        );
        assert!(html.contains(&format!(r#"href="../../tag/a/b.html#block-{block}""#)));
        assert!(html.contains(&format!(r#"id="block-{block}""#)));
        assert!(html.contains(&format!("https://example.org/{page}")));
    }

    #[test]
    fn fills_missing_widths_without_overwriting_explicit_ratios() {
        let rows = parse_blocks(vec![
            column("a", json!({})),
            column("b", json!({"width_ratio":0.5})),
            column("c", json!({"width_ratio":null})),
        ]);
        let widths: Vec<_> = rows
            .iter()
            .map(|row| match &row.block {
                Block::Column { column } => column.width_ratio,
                _ => panic!("expected a column"),
            })
            .collect();
        assert_eq!(widths, [0.25, 0.5, 0.25]);
    }

    #[test]
    fn preserves_unknown_container_and_siblings() {
        let mut unknown = column("b", json!({}));
        unknown["type"] = json!("future_type");
        let rows = parse_blocks(vec![
            column("a", json!({})),
            unknown,
            column("c", json!({})),
        ]);
        assert_eq!(
            rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["a", "b", "c"]
        );
        assert!(rows[1].has_children);
        assert!(matches!(&rows[1].block, Block::Unsupported { .. }));
    }

    #[test]
    fn malformed_metadata_does_not_drop_valid_rows() {
        let rows = parse_blocks(vec![Value::Null, column("ok", json!({}))]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "ok");
    }

    fn fixture(id: &str, kind: &str, data: Value, children: bool) -> BlockResponse {
        let mut row = column(id, json!({}));
        row.as_object_mut().unwrap().remove("column");
        row["type"] = json!(kind);
        row[kind] = data;
        row["has_children"] = json!(children);
        serde_json::from_value(row).unwrap()
    }

    fn cache() -> crate::BlockCache {
        crate::BlockCache::default()
    }

    #[test]
    fn table_links_resolve_to_local_children_and_keep_adjacent_text() {
        let id = "449d01f06c398157be16e8b25af942e0";
        let mut renderer = crate::HtmlRenderer::default();
        renderer.root_path = "../..".into();
        renderer.page_links = [(id.into(), "subpages/root/child.html".into())]
            .into_iter()
            .collect::<std::collections::HashMap<_, _>>()
            .into();
        for url in [
            format!("https://app.notion.com/p/{id}?pvs=204"),
            format!("https://www.notion.so/Topic-{id}"),
            "/449d01f0-6c39-8157-be16-e8b25af942e0".into(),
        ] {
            let row = fixture(
                "row",
                "table_row",
                json!({"cells":[[
                    {"type":"text","text":{"content":"A & B","link":{"url":url}},
                     "plain_text":"A & B","href":null,
                     "annotations":{"bold":true,"italic":false,"strikethrough":false,
                        "underline":false,"code":false,"color":"default"}},
                    notionrs_types::prelude::RichText::from("，再读 10–12 节")
                ]]}),
                false,
            );
            let html = renderer.render_block(&row.block, "row");
            assert!(html.contains(r#"<a class="RichLink" href="../../subpages/root/child.html"><strong>A &amp; B</strong></a>，再读 10–12 节</td>"#), "{html}");
        }
    }

    #[test]
    fn rich_text_preserves_external_href_and_rejects_unsafe_schemes() {
        use notionrs_types::prelude::RichText;
        let mut link = RichText::from("资料");
        if let RichText::Text { href, .. } = &mut link {
            *href = Some("https://example.org/?a=1&b=2".into());
        }
        let renderer = crate::HtmlRenderer::default();
        let html = renderer.render_rich_text(&[link]);
        assert!(html.contains(r#"href="https://example.org/?a=1&amp;b=2" target="_blank" rel="noopener noreferrer">资料</a>"#));
        for url in [
            "javascript:alert(1)",
            "data:text/html,unsafe",
            "//example.org",
        ] {
            assert_eq!(
                renderer.render_rich_text(&[RichText::from("<x>").href(url)]),
                "&lt;x&gt;"
            );
        }
    }

    #[test]
    fn mention_escapes_labels_and_rejects_script_links() {
        let item = serde_json::from_value(json!({
            "type":"mention", "mention":{"type":"page","page":{"id":"ab-cd"}},
            "annotations":{"bold":true,"italic":false,"underline":false,"strikethrough":false,"code":false,"color":"default"},
            "plain_text":"<A&B>", "href":"javascript:alert(1)"
        })).unwrap();
        let html = crate::HtmlRenderer::default().render_rich_text(&[item]);
        assert!(html.contains("https://www.notion.so/abcd"));
        assert!(html.contains("<strong>&lt;A&amp;B&gt;</strong>"));
        assert!(!html.contains("javascript:"));
    }

    #[tokio::test]
    async fn child_page_is_a_link_and_a_toc_boundary() {
        let mut cache = cache();
        let child = fixture("abc", "child_page", json!({"title":"A & B"}), true);
        let entries = crate::collect_children("root", vec![child], &mut cache)
            .await
            .unwrap();
        assert!(entries.is_empty());
        assert!(!cache.rows.contains_key("abc"));
        let link = crate::HtmlRenderer::child_link(
            "../../subpages/root/abc.html",
            &cache.children["abc"],
            "<preview>",
        );
        cache.child_links.insert("abc".into(), link);
        let (html, text) =
            crate::get_page_html(&crate::Client::new("test"), "root", &entries, &mut cache)
                .await
                .unwrap();
        assert!(html.contains("href=\"../../subpages/root/abc.html\""));
        assert!(html.contains("A &amp; B"));
        assert!(html.contains("&lt;preview&gt;"));
        assert!(!html.contains("notion.so"));
        assert!(!text.contains("preview"));
    }

    #[tokio::test]
    async fn repeated_toc_blocks_share_one_sidebar() {
        let mut cache = cache();
        let blocks = ["first", "second"]
            .map(|id| fixture(id, "table_of_contents", json!({"color":"default"}), false));
        cache.rows.insert("page".into(), Vec::from(blocks).into());
        let entries = [crate::TocEntry {
            level: 1,
            text: "时序".into(),
            anchor_id: "heading-test".into(),
        }];
        let (html, _) =
            crate::get_page_html(&crate::Client::new("test"), "page", &entries, &mut cache)
                .await
                .unwrap();
        assert_eq!(html.matches("本文目录").count(), 1);
        assert_eq!(html.matches("href=\"#heading-test\"").count(), 1);
    }

    #[tokio::test]
    async fn synced_copies_share_tabs_but_have_independent_controls() {
        let mut cache = cache();
        let source = fixture("tabs", "tab", json!({}), true);
        cache.rows.insert("original".into(), vec![source].into());
        let labels = ["a", "b"].map(|id| {
            fixture(
                id,
                "paragraph",
                json!({"color":"default","rich_text":[]}),
                true,
            )
        });
        cache.rows.insert("tabs".into(), Vec::from(labels).into());
        for key in ["a", "b"] {
            cache.rows.insert(
                key.into(),
                vec![fixture("line", "divider", json!({}), false)].into(),
            );
        }
        let copies = ["one", "two"].map(|id| {
            fixture(
                id,
                "synced_block",
                json!({"synced_from":{"type":"block_id","block_id":"original"}}),
                false,
            )
        });
        crate::collect_children("page", Vec::from(copies), &mut cache)
            .await
            .unwrap();
        let (html, _) = crate::get_page_html(&crate::Client::new("test"), "page", &[], &mut cache)
            .await
            .unwrap();
        assert_eq!(html.matches("class=\"Divider\"").count(), 4);
        assert_eq!(html.matches(" checked").count(), 2);
        assert!(html.contains("tab-1-1") && html.contains("tab-2-1"));
    }

    #[tokio::test]
    async fn cyclic_sync_stops_at_placeholder() {
        let mut cache = cache();
        let cycle = fixture(
            "cycle",
            "synced_block",
            json!({"synced_from":{"type":"block_id","block_id":"page"}}),
            true,
        );
        crate::collect_children("page", vec![cycle], &mut cache)
            .await
            .unwrap();
        let (html, _) = crate::get_page_html(&crate::Client::new("test"), "page", &[], &mut cache)
            .await
            .unwrap();
        assert!(html.contains("同步内容暂不可用"));
    }
}
