use anyhow::{Context, Result};
use notionrs_types::prelude::BlockResponse;
use serde::Deserialize;
use serde_json::{Value, json};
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

pub async fn children(client: &reqwest::Client, id: &str) -> Result<Vec<BlockResponse>> {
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
            return Ok(parse_blocks(rows));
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
        crate::BlockCache {
            renderer: Default::default(),
            http: reqwest::Client::new(),
            rows: Default::default(),
            visiting: Default::default(),
            tab_group: 0,
            toc_rendered: false,
            children: Default::default(),
            child_links: Default::default(),
        }
    }

    #[test]
    fn table_links_resolve_to_local_children_and_keep_adjacent_text() {
        let id = "449d01f06c398157be16e8b25af942e0";
        let mut renderer = crate::HtmlRenderer::default();
        renderer
            .page_links
            .insert(id.into(), "../../subpages/root/child.html".into());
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
