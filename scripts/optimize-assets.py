"""Generate fonts and responsive previews without altering the original images."""
import hashlib
import html
import json
import re
import shutil
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from PIL import Image

ROOT = Path("public")
CACHE = Path("target/asset-cache")
VERSION = hashlib.sha256(Path(__file__).read_bytes() + Path("scripts/requirements-assets.txt").read_bytes()).hexdigest()[:12]
FONT = "LXGWNeoZhiSong"
IMAGE = re.compile(r'(<img src="((?:\.\./)*assets/images/([0-9a-f]{64}\.(?:jpg|webp|png)))")(?= alt=")')


def cached(name, render, dest):
    path = CACHE / name
    if not path.is_file():
        tmp = path.with_suffix(".tmp")
        render(tmp)
        tmp.replace(path)
    dest.parent.mkdir(parents=True, exist_ok=True)
    if not dest.exists() or dest.stat().st_size != path.stat().st_size:
        shutil.copyfile(path, dest)
    return path.stat().st_size


def responsive(match):
    tag, url, name = match.groups()
    path = ROOT / "assets/images" / name
    size = path.stat().st_size
    if size < 96 * 1024:
        return tag
    with Image.open(path) as image:
        if getattr(image, "is_animated", False) or image.getexif().get(274, 1) != 1 or image.info.get("icc_profile"):
            return tag
        w, h = image.size
        variants = []
        for width in (640, 1280):
            if width >= w:
                break
            def render(tmp):
                small = image.resize((width, max(1, round(h * width / w))), Image.Resampling.LANCZOS, reducing_gap=2)
                small.save(tmp, "WEBP", quality=88, method=4)
            file = f"{name.split('.')[0]}-{VERSION}-{width}.webp"
            if cached(file, render, path.with_name(file)) < size:
                variants.append(f"{url[:-len(name)]}{file} {width}w")
        if variants:
            variants.append(f"{url} {w}w")
            tag += f' srcset="{", ".join(variants)}" sizes="(max-width: 840px) 94vw, 780px"'
        return tag + f' width="{w}" height="{h}" decoding="async"'


def characters(markup):
    return set(map(ord, html.unescape(re.sub(r"<[^>]+>", "", markup))))


def fonts(pages):
    source = Path("templates/fonts") / (FONT + ".ttf")
    key = hashlib.sha256(source.read_bytes()).digest()
    available = set(TTFont(source).getBestCmap())
    # Keep article-only glyphs out of the home page download.
    nav = set()
    core = set(range(32, 127))
    other = set()
    headings = set()
    for page in pages:
        source_html = page.read_text(encoding="utf-8")
        body = re.sub(r"<(script|style)\b[^>]*>.*?</\1>", "", source_html, flags=re.S)
        for match in re.finditer(r'<h[1-4]\b[^>]*>.*?</h[1-4]>|<nav class="PostNav".*?</nav>', body, re.S):
            headings.update(characters(match[0]))
        if page.parent not in (ROOT, ROOT / "tag") and '<body class="BarPage">' not in source_html:
            continue
        if page == ROOT / "index.html":
            navigation = re.search(r'<nav class="Navbar".*?</nav>', body, re.S)
            if navigation:
                nav.update(characters(navigation[0]))
        (core if page.name == "index.html" else other).update(characters(body))
    rules = []
    total = 0
    for group in (nav, core, other, headings):
        chars = group & available
        available -= chars
        if not chars:
            continue
        codes = ",".join(f"U+{c:X}" for c in sorted(chars))
        token = hashlib.sha256(key + codes.encode()).hexdigest()[:16]
        name = f"zh-{VERSION}-{token}.woff2"
        def render(tmp):
            font = TTFont(source, recalcTimestamp=False)
            options = subset.Options()
            options.name_IDs += [13, 14]
            sub = subset.Subsetter(options=options)
            sub.populate(unicodes=chars)
            sub.subset(font)
            font.flavor = "woff2"
            font.save(tmp)
        total += cached(name, render, ROOT / "fonts" / name)
        rules.append(f"""@font-face {{
  font-family: 'LXGW Neo ZhiSong';
  src: url('../fonts/{name}') format('woff2');
  font-display: swap;
  unicode-range: {codes};
}}""")
    if not rules:
        raise RuntimeError("Missing font character set")
    css = Path("templates/css/CustomSetting.css").read_text()
    (ROOT / "css/CustomSetting.css").write_text(re.sub(r"@font-face\s*\{[^}]*LXGWNeoZhiSong\.ttf[^}]*\}", "\n".join(rules), css, count=1))
    print(f"WOFF2: {total:,} bytes, {len(rules)} subsets")


def main():
    CACHE.mkdir(parents=True, exist_ok=True)
    pages = [ROOT / path for path in json.loads(Path("target/site-pages.json").read_text())] if "--manifest" in sys.argv else list(ROOT.rglob("*.html"))
    fonts(pages)
    changed = 0
    for path in pages:
        source = path.read_text()
        output = IMAGE.sub(responsive, source)
        if output != source:
            path.write_text(output)
            changed += 1
    print(f"Responsive images: {changed} pages updated")


if __name__ == "__main__":
    main()
