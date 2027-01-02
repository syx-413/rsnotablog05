"""Check local URLs and fragment targets against this build, ignoring stale pages."""
from html.parser import HTMLParser
import json
from pathlib import Path
import sys
from urllib.parse import unquote, urlsplit

ROOT = Path("public").resolve()


class Page(HTMLParser):
    def __init__(self, path):
        super().__init__()
        self.ids = set()
        self.links = []
        self.feed(path.read_text(encoding="utf-8"))
        self.close()

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if "id" in attrs:
            self.ids.add(attrs["id"])
        if tag == "a" and attrs.get("href"):
            self.links.append(attrs["href"])
        if tag == "img":
            if attrs.get("src"):
                self.links.append(attrs["src"])
            for src in attrs.get("srcset", "").split(","):
                if src.strip():
                    self.links.append(src.split()[0])


def check(paths):
    pages = {p: Page(p) for p in paths}
    errors = []
    for page, content in pages.items():
        for href in content.links:
            url = urlsplit(href)
            if url.netloc or url.scheme:
                continue
            rel = unquote(url.path)
            base = ROOT if rel.startswith("/") else page.parent
            target = (base / rel.lstrip("/")).resolve() if rel else page
            if target in pages:
                if not url.fragment or unquote(url.fragment) in pages[target].ids:
                    continue
            elif target.suffix != ".html" and target.is_relative_to(ROOT) and target.is_file():
                continue
            errors.append(f"{page.relative_to(ROOT)} → {href}")
    print(f"Checked {len(pages)} pages, {len(errors)} broken local links")
    return errors


if __name__ == "__main__":
    paths = [ROOT / name for name in json.loads(Path("target/site-pages.json").read_text(encoding="utf-8"))] if "--manifest" in sys.argv else ROOT.rglob("*.html")
    errors = check(paths)
    if errors:
        sys.exit("\n".join(errors))
