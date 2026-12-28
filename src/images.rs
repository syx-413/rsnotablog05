// Resolve signed Notion URLs after Tera has decided whether an icon is an emoji or an image.
use anyhow::{Context, Result, bail, ensure};
use image::{ImageFormat, ImageReader};
use regex::Regex;
use reqwest::{Client, Url};
use sha2::{Digest, Sha256};
use std::{fs, io::Cursor, path::Path, sync::LazyLock, time::Duration};

const CACHE: &str = "target/notion-images";
const OUTPUT: &str = "public/assets/images";
const LIMIT: usize = 50 * 1024 * 1024;
static ATTR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<(?:img\b[^>]*?\ssrc|meta\s+property="og:image"\s+content)="([^"]+)""#).unwrap()
});
static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-f0-9]{64}\.(png|jpg|webp|gif|avif|bmp|ico|svg)$").unwrap());
// Keep image requests separate from the authenticated Notion API client.
static CLIENT: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(40))
        .build()
        .unwrap()
});
static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn signed_image(raw: &str) -> Option<Url> {
    let url = Url::parse(&raw.replace("&#x2F;", "/").replace("&amp;", "&")).ok()?;
    let host = url.host_str()?;
    let notion = matches!(
        host,
        "prod-files-secure.s3.us-west-2.amazonaws.com"
            | "secure.notion-static.com"
            | "prod-files-secure.s3.amazonaws.com"
            | "secure.notion-static.com.s3.us-west-2.amazonaws.com"
    ) || (matches!(host, "s3.us-west-2.amazonaws.com" | "s3.amazonaws.com")
        && (url.path().starts_with("/secure.notion-static.com/")
            || url.path().starts_with("/prod-files-secure/")));
    (notion
        && url.scheme() == "https"
        && url.port().is_none()
        && url
            .query_pairs()
            .any(|(k, _)| k.eq_ignore_ascii_case("X-Amz-Signature")))
    .then_some(url)
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn cache_key(url: &Url) -> String {
    // Notion uses immutable upload paths. A refreshed signature is not a new upload.
    digest(format!("{}{}", url.host_str().unwrap(), url.path()).as_bytes())
}

async fn request(url: &Url) -> Result<Vec<u8>> {
    let mut res = CLIENT
        .get(url.clone())
        .send()
        .await
        .map_err(reqwest::Error::without_url)?;
    ensure!(res.status().is_success(), "HTTP {}", res.status());
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(reqwest::Error::without_url)? {
        ensure!(bytes.len() + chunk.len() <= LIMIT, "图片超过 50 MiB");
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn download(url: &Url) -> Result<Vec<u8>> {
    for delay in [1, 2, 4] {
        match request(url).await {
            Ok(bytes) => return Ok(bytes),
            Err(_) => tokio::time::sleep(Duration::from_secs(delay)).await,
        }
    }
    request(url).await
}

fn webp(bytes: &[u8]) -> Option<Vec<u8>> {
    // Preserve animations, orientation metadata, color profiles and high bit depths.
    if bytes
        .windows(4)
        .any(|w| matches!(w, b"acTL" | b"iCCP" | b"eXIf"))
    {
        return None;
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(64 << 20);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    if img.color().bits_per_pixel() > 8 * u16::from(img.color().channel_count()) {
        return None;
    }
    let mut dst = Cursor::new(Vec::new());
    img.write_to(&mut dst, ImageFormat::WebP).ok()?;
    (dst.get_ref().len() < bytes.len()).then(|| dst.into_inner())
}

fn prepare(bytes: Vec<u8>) -> Result<(&'static str, Vec<u8>)> {
    let ext = match image::guess_format(&bytes) {
        Ok(ImageFormat::Png) => {
            if let Some(smaller) = webp(&bytes) {
                return Ok(("webp", smaller));
            }
            "png"
        }
        Ok(ImageFormat::Jpeg) => "jpg",
        Ok(ImageFormat::Gif) => "gif",
        Ok(ImageFormat::WebP) => "webp",
        Ok(ImageFormat::Avif) => "avif",
        Ok(ImageFormat::Bmp) => "bmp",
        Ok(ImageFormat::Ico) => "ico",
        _ if std::str::from_utf8(&bytes).is_ok_and(|s| {
            s.trim_start().starts_with("<svg")
                || (s.trim_start().starts_with("<?xml") && s.contains("<svg "))
        }) =>
        {
            "svg"
        }
        _ => bail!("不支持的图片格式"),
    };
    Ok((ext, bytes))
}

async fn local_image(url: &Url) -> Result<String> {
    // Article rendering is concurrent. Serialize cache fills and bound encoder memory.
    let _guard = LOCK.lock().await;
    let cache = Path::new(CACHE);
    let index = cache.join(cache_key(url));
    fs::create_dir_all(cache)?;
    fs::create_dir_all(OUTPUT)?;
    let name = if let Some(name) = fs::read_to_string(&index)
        .ok()
        .filter(|s| NAME.is_match(s) && cache.join(s).is_file())
    {
        name
    } else {
        let bytes = download(url).await?;
        let (ext, data) = tokio::task::spawn_blocking(move || prepare(bytes)).await??;
        let name = format!("{}.{ext}", digest(&data));
        fs::write(cache.join(&name), data)?;
        fs::write(index, &name)?;
        name
    };
    let dest = Path::new(OUTPUT).join(&name);
    if !dest.exists() {
        fs::copy(cache.join(&name), dest)?;
    }
    Ok(name)
}

pub async fn write_page(path: impl AsRef<Path>, html: String) -> Result<()> {
    let path = path.as_ref();
    let depth = path.strip_prefix("public")?.components().count() - 1;
    let mut out = String::with_capacity(html.len());
    let mut pos = 0;
    for caps in ATTR.captures_iter(&html) {
        let value = caps.get(1).unwrap();
        if let Some(url) = signed_image(value.as_str()) {
            let name = local_image(&url).await.with_context(|| {
                format!(
                    "{} 图片下载失败 ({})",
                    path.display(),
                    &cache_key(&url)[..10]
                )
            })?;
            out.push_str(&html[pos..value.start()]);
            out.push_str(&"../".repeat(depth));
            out.push_str("assets/images/");
            out.push_str(&name);
            pos = value.end();
        }
    }
    out.push_str(&html[pos..]);
    fs::write(path, out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_and_template_escaping_do_not_change_cache_identity() {
        let raw = "https://prod-files-secure.s3.us-west-2.amazonaws.com/site/file/photo.png?X-Amz-Signature=old&x=1";
        let escaped = raw
            .replace('&', "&amp;")
            .replace('/', "&#x2F;")
            .replace("old", "fresh");
        let html = format!(
            r#"<img src="{raw}"><img alt="" src="{escaped}"><meta property="og:image" content="{escaped}"><a href="{raw}">file</a>"#
        );
        let keys: Vec<_> = ATTR
            .captures_iter(&html)
            .map(|m| cache_key(&signed_image(&m[1]).unwrap()))
            .collect();
        assert_eq!(keys.len(), 3);
        assert!(keys.iter().all(|k| k == &keys[0]));
        assert_ne!(
            cache_key(&signed_image(&raw.replace("file/", "new/")).unwrap()),
            keys[0]
        );
        assert!(signed_image(&raw.replace("amazonaws.com", "amazonaws.com.example.org")).is_none());
        assert!(signed_image("https://example.org/image.png").is_none());
    }

    #[test]
    fn lossless_conversion_preserves_pixels_and_never_increases_size() {
        let original = image::RgbaImage::from_pixel(128, 128, image::Rgba([25, 100, 120, 230]));
        let mut png = Cursor::new(Vec::new());
        original.write_to(&mut png, ImageFormat::Png).unwrap();
        let (_, data) = prepare(png.get_ref().clone()).unwrap();
        assert!(data.len() <= png.get_ref().len());
        assert_eq!(image::load_from_memory(&data).unwrap().to_rgba8(), original);
        assert!(prepare(b"<html>expired</html>".to_vec()).is_err());
    }
}
