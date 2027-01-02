use crate::renderer::HtmlRenderer;
use notionrs_types::prelude::File;
use reqwest::{Client, Url};
use serde::Deserialize;
use std::{collections::HashMap, sync::LazyLock, time::Duration};

use HtmlRenderer as Html;

fn web_url(raw: &str) -> Option<Url> {
    let url = Url::parse(raw.trim()).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

fn query(url: &Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find_map(|(k, v)| (k == key).then(|| v.into_owned()))
}

fn alphanumeric(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric())
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

fn siren_id(url: &Url) -> Option<&str> {
    let id = url.path().strip_prefix("/music/")?.trim_end_matches('/');
    (url.host_str() == Some("monster-siren.hypergryph.com") && digits(id)).then_some(id)
}

struct Frame {
    src: Url,
    class: &'static str,
    title: &'static str,
}

fn frame(url: &Url) -> Option<Frame> {
    let host = url.host_str()?;
    let parts: Vec<_> = url.path().split('/').filter(|s| !s.is_empty()).collect();
    if host == "open.spotify.com" {
        let parts: Vec<_> = parts
            .into_iter()
            .filter(|s| *s != "embed" && !s.starts_with("intl-"))
            .collect();
        let [kind, id] = parts.as_slice() else {
            return None;
        };
        if !matches!(
            *kind,
            "track" | "album" | "playlist" | "artist" | "episode" | "show"
        ) || id.len() != 22
            || !alphanumeric(id)
        {
            return None;
        }
        let mut src = Url::parse(&format!("https://open.spotify.com/embed/{kind}/{id}")).ok()?;
        if query(url, "theme").as_deref() == Some("0") {
            src.query_pairs_mut().append_pair("theme", "0");
        }
        return Some(Frame {
            src,
            class: if matches!(*kind, "track" | "episode") {
                "Spotify Compact"
            } else {
                "Spotify"
            },
            title: "Spotify 音乐播放器",
        });
    }
    if matches!(
        host,
        "youtube.com"
            | "www.youtube.com"
            | "m.youtube.com"
            | "youtu.be"
            | "www.youtube-nocookie.com"
    ) {
        let id = if host == "youtu.be" {
            parts.first().map(|s| s.to_string())
        } else if matches!(parts.first(), Some(&"embed" | &"shorts" | &"live")) {
            parts.get(1).map(|s| s.to_string())
        } else {
            query(url, "v")
        }?;
        if id.len() != 11
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return None;
        }
        let mut src = Url::parse(&format!("https://www.youtube-nocookie.com/embed/{id}")).ok()?;
        if let Some(start) = query(url, "start").or_else(|| query(url, "t")) {
            let start = start.trim_end_matches('s');
            if digits(start) {
                src.query_pairs_mut().append_pair("start", start);
            }
        }
        return Some(Frame {
            src,
            class: "Video",
            title: "YouTube 视频播放器",
        });
    }
    if matches!(
        host,
        "bilibili.com" | "www.bilibili.com" | "m.bilibili.com" | "player.bilibili.com"
    ) {
        let id = parts
            .windows(2)
            .find_map(|p| (p[0] == "video").then_some(p[1]));
        let mut src = Url::parse("https://player.bilibili.com/player.html").ok()?;
        if let Some(bvid) =
            query(url, "bvid").or_else(|| id.filter(|s| s.starts_with("BV")).map(str::to_string))
        {
            if !bvid.starts_with("BV") || !alphanumeric(&bvid) {
                return None;
            }
            src.query_pairs_mut().append_pair("bvid", &bvid);
        } else if let Some(aid) =
            query(url, "aid").or_else(|| id.and_then(|s| s.strip_prefix("av")).map(str::to_string))
        {
            if !digits(&aid) {
                return None;
            }
            src.query_pairs_mut().append_pair("aid", &aid);
        } else {
            return None;
        }
        if let Some(page) =
            query(url, "p").filter(|s| digits(s) && s.parse::<u32>().is_ok_and(|p| p > 0))
        {
            src.query_pairs_mut().append_pair("p", &page);
        }
        src.query_pairs_mut().append_pair("autoplay", "0");
        return Some(Frame {
            src,
            class: "Video",
            title: "哔哩哔哩视频播放器",
        });
    }
    if siren_id(url).is_some() {
        return None;
    }
    Some(Frame {
        src: url.clone(),
        class: "Web",
        title: "网页嵌入内容",
    })
}

fn link(url: &Url, label: &str) -> String {
    format!(
        r#"<a href="{}" target="_blank" rel="noopener noreferrer">{} <span aria-hidden="true">↗</span></a>"#,
        Html::escape_html(url.as_str()),
        Html::escape_html(label)
    )
}

fn caption(text: &str) -> String {
    if text.is_empty() {
        String::new()
    } else {
        format!(r#"<div class="Embed__Caption">{text}</div>"#)
    }
}

fn render_frame(url: &Url, note: &str) -> String {
    let Some(frame) = frame(url) else {
        return format!(
            r#"<div class="Embed Embed--Link"><div class="Embed__Fallback">{}</div>{}</div>"#,
            link(
                url,
                if siren_id(url).is_some() {
                    "在塞壬唱片收听"
                } else {
                    "打开原链接"
                }
            ),
            caption(note)
        );
    };
    let classes = frame
        .class
        .split(' ')
        .map(|c| format!(" Embed--{c}"))
        .collect::<String>();
    format!(
        r#"<div class="Embed{classes}"><div class="Embed__ResponsiveContainer"><iframe src="{}" title="{}" loading="lazy" allow="autoplay; clipboard-write; encrypted-media; fullscreen; picture-in-picture" allowfullscreen referrerpolicy="strict-origin-when-cross-origin"></iframe></div>{}<div class="Embed__Footer"><span>{}</span>{}</div></div>"#,
        Html::escape_html(frame.src.as_str()),
        frame.title,
        caption(note),
        Html::escape_html(
            url.host_str()
                .unwrap_or_default()
                .trim_start_matches("www.")
        ),
        link(url, "打开原链接")
    )
}

pub fn render_embed(raw: &str) -> String {
    match web_url(raw) {
        Some(url) => render_frame(&url, ""),
        None => {
            r#"<div class="Embed Embed--Link"><p class="Embed__Fallback">嵌入链接不可用</p></div>"#
                .into()
        }
    }
}

pub fn render_media(file: &File, kind: &str) -> String {
    let (raw, rich_text) = match file {
        File::External(ext) => (
            ext.external.url.as_str(),
            ext.caption.as_deref().unwrap_or_default(),
        ),
        File::NotionHosted(int) => (
            int.file.url.as_str(),
            int.caption.as_deref().unwrap_or_default(),
        ),
        _ => return render_embed(""),
    };
    let note = Html::default().render_rich_text(rich_text);
    let Some(url) = web_url(raw) else {
        return render_embed("");
    };
    if kind != "Pdf" && frame(&url).is_some_and(|f| f.class != "Web") {
        return render_frame(&url, &note);
    }
    let src = Html::escape_html(url.as_str());
    let content = match kind {
        "Video" => format!(
            r#"<video controls playsinline preload="metadata" src="{src}">{}</video>"#,
            link(&url, "打开视频")
        ),
        "Audio" => format!(
            r#"<audio controls preload="none" src="{src}">{}</audio>"#,
            link(&url, "打开音频")
        ),
        "Pdf" => format!(r#"<iframe src="{src}" title="PDF 文档预览" loading="lazy"></iframe>"#),
        _ => return render_embed(raw),
    };
    format!(
        r#"<div class="Embed Embed--{kind} {kind}"><div class="Embed__ResponsiveContainer">{content}</div>{}<div class="Embed__Footer"><span>{}</span>{}</div></div>"#,
        caption(&note),
        if kind == "Pdf" { "PDF 文档" } else { "" },
        link(&url, "打开原链接")
    )
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Song {
    name: String,
    source_url: String,
    album_cid: String,
    #[serde(default)]
    artists: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Album {
    cover_url: String,
}

#[derive(Deserialize)]
struct Api<T> {
    code: i32,
    data: Option<T>,
}

// Public music requests must never use the authenticated Notion API client.
static CLIENT: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap()
});
static SONGS: LazyLock<tokio::sync::Mutex<HashMap<String, String>>> =
    LazyLock::new(|| tokio::sync::Mutex::new(HashMap::new()));

fn cdn_url(raw: &str) -> Option<Url> {
    let url = web_url(raw)?;
    (url.scheme() == "https" && url.host_str()?.ends_with(".hycdn.cn")).then_some(url)
}

async fn api<T: serde::de::DeserializeOwned>(path: &str) -> Option<T> {
    let response = CLIENT
        .get(format!("https://monster-siren.hypergryph.com/api/{path}"))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let bytes = response.bytes().await.ok()?;
    let result: Api<T> = serde_json::from_slice(&bytes).ok()?;
    (result.code == 0).then_some(result.data).flatten()
}

fn siren_card(url: &Url, song: &Song, cover: Option<&str>) -> Option<String> {
    let source = cdn_url(&song.source_url)?;
    let cover = cover
        .and_then(cdn_url)
        .map(|url| {
            format!(
                r#"<img class="MusicCard__Cover" src="{}" alt="" loading="lazy">"#,
                Html::escape_html(url.as_str())
            )
        })
        .unwrap_or_else(|| {
            r#"<span class="MusicCard__Cover MusicCard__Placeholder" aria-hidden="true">♫</span>"#
                .into()
        });
    Some(format!(
        r#"<div class="Embed Embed--Music"><div class="MusicCard">{cover}<div class="MusicCard__Info"><span class="MusicCard__Source">塞壬唱片 · MONSTER SIREN RECORDS</span><h2 class="MusicCard__Title">{}</h2><p class="MusicCard__Artist">{}</p></div><audio controls preload="none" src="{}" aria-label="播放 {}">{}</audio><p class="MusicCard__Status" role="status" hidden>音源暂时不可用，可前往塞壬唱片收听。</p></div><div class="Embed__Footer"><span>官方音源</span>{}</div></div>"#,
        Html::escape_html(&song.name),
        Html::escape_html(&song.artists.join(" / ")),
        Html::escape_html(source.as_str()),
        Html::escape_html(&song.name),
        link(url, "在塞壬唱片收听"),
        link(url, "在塞壬唱片收听")
    ))
}

pub async fn render_enriched(raw: &str) -> String {
    let Some(url) = web_url(raw) else {
        return render_embed(raw);
    };
    let Some(id) = siren_id(&url) else {
        return render_embed(raw);
    };
    let mut songs = SONGS.lock().await;
    if let Some(html) = songs.get(id) {
        return html.clone();
    }
    let mut html = render_embed(raw);
    if let Some(song) = api::<Song>(&format!("song/{id}")).await {
        let album = if digits(&song.album_cid) {
            api::<Album>(&format!("album/{}/detail", song.album_cid)).await
        } else {
            None
        };
        if let Some(card) = siren_card(&url, &song, album.as_ref().map(|a| a.cover_url.as_str())) {
            html = card;
        }
    }
    songs.insert(id.into(), html.clone());
    html
}

fn unescape(raw: &str) -> String {
    raw.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x2F;", "/")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn capture(html: &str, pattern: &str) -> Option<String> {
    regex::Regex::new(pattern)
        .ok()?
        .captures(html)
        .map(|c| unescape(&c[1]))
}

pub fn player_config(html: &str, note_url: &str) -> serde_json::Value {
    let playlist = regex::Regex::new(r#"<iframe\b[^>]*\ssrc="([^"]+)""#)
        .unwrap()
        .captures_iter(html)
        .filter_map(|c| web_url(&unescape(&c[1])))
        .find(|url| {
            url.host_str() == Some("open.spotify.com") && url.path().starts_with("/embed/playlist/")
        })
        .map(|url| url.to_string());
    let cards =
        regex::Regex::new(r#"<div class="MusicCard">([\s\S]*?)</div><div class="Embed__Footer">"#)
            .unwrap();
    let tracks: Vec<_> = cards
        .captures_iter(html)
        .filter_map(|c| {
            let src = capture(&c[1], r#"<audio\b[^>]*\ssrc="([^"]+)""#)?;
            let src = cdn_url(&src)?;
            let title = capture(&c[1], r#"<h2 class="MusicCard__Title">([^<]*)</h2>"#)?;
            let artist =
                capture(&c[1], r#"<p class="MusicCard__Artist">([^<]*)</p>"#).unwrap_or_default();
            let cover = capture(&c[1], r#"<img class="MusicCard__Cover" src="([^"]+)""#)
                .and_then(|url| cdn_url(&url))
                .map(|url| url.to_string());
            Some(
                serde_json::json!({"src":src.as_str(),"title":title,"artist":artist,"cover":cover}),
            )
        })
        .collect();
    serde_json::json!({"playlist":playlist,"tracks":tracks,"noteUrl":note_url})
}

pub fn write_player_config(html: Option<&str>, note_url: Option<&str>) -> anyhow::Result<()> {
    std::fs::create_dir_all("public/assets")?;
    let config = player_config(html.unwrap_or_default(), note_url.unwrap_or("index.html"));
    std::fs::write(
        "public/assets/music-config.js",
        format!(
            "window.__siteMusic = {};\n",
            serde_json::to_string(&config)?
        ),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use notionrs_types::prelude::{Block, BlockResponse};
    use serde_json::json;

    const TRACKS: [&str; 3] = [
        "https://open.spotify.com/track/3vSoVqNk3vvMNaki3YeuFa?si=b6edba9ccf0b49ae",
        "https://open.spotify.com/embed/track/4bIi9DwDxvJCmemLykVlJ7?utm_source=generator",
        "https://open.spotify.com/track/0kCkx3AREMYFBRSOE9UWDi?si=4e181da1c6734aa9",
    ];
    const SIREN: &str = "https://monster-siren.hypergryph.com/music/232285";

    #[test]
    fn normalizes_all_three_note_tracks_and_locale_links() {
        for raw in TRACKS.into_iter().chain([
            "https://open.spotify.com/intl-zh/track/3vSoVqNk3vvMNaki3YeuFa?theme=0&si=tracking",
        ]) {
            let html = render_embed(raw);
            let iframe = html
                .split("<iframe")
                .nth(1)
                .unwrap()
                .split('>')
                .next()
                .unwrap();
            assert!(iframe.contains("https://open.spotify.com/embed/track/"));
            assert!(!iframe.contains("si=") && !iframe.contains("utm_source="));
            assert!(iframe.contains("loading=\"lazy\"") && iframe.contains("title="));
            assert!(html.contains("Embed--Compact"));
            assert!(html.contains(&Html::escape_html(raw)));
        }
        let raw = "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5";
        assert!(!render_embed(raw).contains("Embed--Compact"));
        assert!(!render_embed("https://open.spotify.com/track/missing").contains("<iframe"));
    }

    #[test]
    fn converts_video_page_links_without_autoplay() {
        for raw in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s",
            "https://youtu.be/dQw4w9WgXcQ?t=42",
            "https://www.youtube.com/shorts/dQw4w9WgXcQ?start=42",
        ] {
            let html = render_embed(raw);
            assert!(html.contains("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?start=42"));
            assert!(html.contains("Embed--Video"));
            assert!(!html.contains("autoplay=1"));
        }
        let html = render_embed("https://www.bilibili.com/video/BV1B7411m7LV?p=2");
        assert!(html.contains(
            "https://player.bilibili.com/player.html?bvid=BV1B7411m7LV&amp;p=2&amp;autoplay=0"
        ));
        let html = render_embed("https://player.bilibili.com/player.html?aid=123&p=0&autoplay=1");
        assert!(html.contains("aid=123&amp;autoplay=0"));
        let iframe = html
            .split("<iframe")
            .nth(1)
            .unwrap()
            .split('>')
            .next()
            .unwrap();
        assert!(!iframe.contains("amp;p=0"));
    }

    #[test]
    fn unsafe_links_never_reach_players_and_lookalike_hosts_stay_generic() {
        for raw in [
            "javascript:alert(1)",
            "data:text/html,test",
            "file:///tmp/a",
            "https://user:secret@example.org/a",
            "",
        ] {
            let html = render_embed(raw);
            assert!(!html.contains("<iframe") && !html.contains("href="));
        }
        let html =
            render_embed("https://open.spotify.com.example.org/track/3vSoVqNk3vvMNaki3YeuFa");
        assert!(html.contains("Embed--Web") && !html.contains("Embed--Spotify"));
        let html = render_embed("https://example.org/?x=1&y=2");
        assert!(html.contains("?x=1&amp;y=2") && html.contains("打开原链接"));
    }

    fn file(url: &str) -> File {
        serde_json::from_value(json!({"type":"external", "external":{"url":url},
            "caption":[{"type":"text","text":{"content":"A & B"},"plain_text":"A & B",
                "annotations":{"bold":true,"italic":false,"underline":false,"strikethrough":false,"code":false,"color":"default"}}]
        })).unwrap()
    }

    #[test]
    fn media_keeps_captions_and_a_link_outside_the_player() {
        for (kind, tag) in [("Video", "video"), ("Audio", "audio"), ("Pdf", "iframe")] {
            let html = render_media(&file("https://example.org/media?x=1&y=2"), kind);
            assert!(html.contains(&format!("<{tag}")));
            assert!(html.contains("<strong>A &amp; B</strong>"));
            assert!(html.contains("?x=1&amp;y=2"));
            assert!(html.contains("Embed__Footer"));
            assert!(!html.contains(" autoplay="));
        }
        let html = render_media(&file(TRACKS[0]), "Audio");
        assert!(html.contains("<iframe") && !html.contains("<audio"));
        let html = render_media(
            &file("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            "Video",
        );
        assert!(html.contains("youtube-nocookie.com/embed/") && !html.contains("<video"));
    }

    #[test]
    fn siren_uses_official_audio_and_escapes_song_metadata() {
        let song = Song {
            name: "<Undertopia>".into(),
            artists: vec!["A & B".into()],
            source_url: "https://res01.hycdn.cn/siren/song.wav?x=1&y=2".into(),
            album_cid: "7784".into(),
        };
        let url = web_url(SIREN).unwrap();
        let html = siren_card(&url, &song, Some("https://web.hycdn.cn/cover.jpg")).unwrap();
        assert!(html.contains("&lt;Undertopia&gt;") && html.contains("A &amp; B"));
        assert!(html.contains("preload=\"none\"") && html.contains("MusicCard__Cover"));
        assert!(html.contains("在塞壬唱片收听") && !html.contains("<iframe"));
        let mut invalid = song;
        invalid.source_url = "https://hycdn.cn.example.org/song.wav".into();
        assert!(siren_card(&url, &invalid, None).is_none());
        assert!(render_embed(SIREN).contains("在塞壬唱片收听"));
    }

    #[test]
    fn shared_player_uses_the_note_playlist_and_official_tracks() {
        let playlist = "https://open.spotify.com/playlist/0GTuoMIUyMX1TDHFa4oE2E?si=tracking";
        let song = Song {
            name: "A < B".into(),
            artists: vec!["C & D".into()],
            album_cid: "7784".into(),
            source_url: "https://res01.hycdn.cn/siren/song.wav?x=1&y=2".into(),
        };
        let card = siren_card(
            &web_url(SIREN).unwrap(),
            &song,
            Some("https://web.hycdn.cn/cover.jpg"),
        )
        .unwrap();
        let html = format!(
            "{}{}{}",
            render_embed(TRACKS[0]),
            render_embed(playlist),
            card
        );
        let config = player_config(&html, "tag/uncategorized/note.html");
        assert_eq!(
            config["playlist"],
            "https://open.spotify.com/embed/playlist/0GTuoMIUyMX1TDHFa4oE2E"
        );
        assert_eq!(config["tracks"][0]["title"], "A < B");
        assert_eq!(config["tracks"][0]["artist"], "C & D");
        assert_eq!(config["tracks"][0]["src"], song.source_url);
        assert_eq!(config["noteUrl"], "tag/uncategorized/note.html");
        let empty = player_config("", "index.html");
        assert!(empty["playlist"].is_null() && empty["tracks"].as_array().unwrap().is_empty());
    }

    fn block(id: &str, kind: &str, data: serde_json::Value) -> BlockResponse {
        serde_json::from_value(json!({"object":"block","id":id,"type":kind,kind:data,
            "parent":{"type":"page_id","page_id":"note"},
            "created_time":"2024-01-01T00:00:00Z","last_edited_time":"2024-01-01T00:00:00Z",
            "created_by":{"object":"user","id":"user"},"last_edited_by":{"object":"user","id":"user"},
            "has_children":false,"in_trash":false})).unwrap()
    }

    async fn note_page(include_siren: bool, root: &str) -> String {
        let mut blocks: Vec<_> = TRACKS
            .iter()
            .enumerate()
            .map(|(i, url)| block(&format!("track-{i}"), "embed", json!({"url":url})))
            .collect();
        if include_siren {
            blocks.push(block("divider", "divider", json!({})));
            blocks.push(block("siren", "embed", json!({"url":SIREN})));
        }
        let mut cache = crate::BlockCache {
            renderer: Default::default(),
            http: Client::new(),
            rows: Default::default(),
            visiting: Default::default(),
            tab_group: 0,
            toc_rendered: false,
            children: Default::default(),
            child_links: Default::default(),
        };
        cache.rows.insert("note".into(), blocks.into());
        let (content, _) =
            crate::get_page_html(&notionrs::Client::new("unused"), "note", &[], &mut cache)
                .await
                .unwrap();
        let context = tera::Context::from_value(json!({
            "comments":[], "commentPage":"note",
            "rootPath":root,"siteMeta":{"title":"413’s Website","pages":[]},
            "post":{"title":"Note","date":"2025-05-13","tags":[],"iconUrl":"🎶",
                "description":"","cover":null,"content":content}
        }))
        .unwrap();
        tera::Tera::new("templates/**/*.html")
            .unwrap()
            .render("note.html", &context)
            .unwrap()
    }

    #[tokio::test]
    async fn note_page_renders_through_the_production_pipeline() {
        let html = note_page(false, "../..").await;
        assert_eq!(
            html.matches("<iframe src=\"https://open.spotify.com/embed/track/")
                .count(),
            3
        );
        assert!(
            html.replace("&#x2F;", "/").contains("../../assets/note.js")
                && html.contains("PageRoot--Note")
        );
        let block = Block::Embed {
            embed: TRACKS[0].into(),
        };
        assert!(
            Html::default()
                .render_block(&block, "one")
                .contains("Embed--Compact")
        );
    }

    // An opt-in preview uses the same renderer and official metadata as a site build.
    #[tokio::test]
    #[ignore = "requires the official music API; writes target/note-preview/index.html"]
    async fn preview_note_with_official_music() {
        let html = note_page(true, "../../public").await;
        assert!(html.contains("Undertopia") && html.contains("<audio"));
        for dir in ["assets", "css", "fonts"] {
            crate::copy_dir_recursive(
                std::path::Path::new(&format!("templates/{dir}")),
                std::path::Path::new(&format!("public/{dir}")),
            )
            .unwrap();
        }
        std::fs::create_dir_all("target/note-preview").unwrap();
        std::fs::write("target/note-preview/index.html", html).unwrap();
    }
}
