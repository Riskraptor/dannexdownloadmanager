"""The build's start and end: static files copied, llms.txt, cache-busting addresses, moved
pages, the sitemaps and robots.txt."""

from __future__ import annotations

import json
import re
import shutil
import sys

import sitei18n

from .config import ROOT, WEB, OUT, SITE, REPO, NAME, TODAY, PAGES, DOCS_MD, FAQ_MD
from .frame import esc
from .help import doc_sections


# ---- For AI assistants and search: llms.txt, llms-full.txt (llmstxt.org) ----------------------

def build_llms() -> None:
    """llms.txt: website/llms.txt (what DDM is, the main pages) and, made here, every help page
    (as Markdown) and question. llms-full.txt: all of it in one file. Built from the same
    sources as the pages, so it never drifts from them."""
    head_md = (WEB / "llms.txt").read_text("utf-8").strip()
    order = [p for _, pages in doc_sections() for _, p in pages]
    rank = {f"/help/{p[:-3]}.md": i for i, p in enumerate(order)}
    docs = sorted((d for d in DOCS_MD if d[0] in rank), key=lambda d: rank[d[0]])
    lines = [head_md, "", "## Help pages", ""]
    lines += [f"- [{t}]({SITE}{p}): {d}" for p, t, d, _ in docs]
    lines += ["", "## Questions and answers", ""]
    lines += [f"- [{q}]({SITE}{p})" for q, p, _ in FAQ_MD]
    lines += ["", "## Optional", "",
              f"- [Everything above in one file]({SITE}/llms-full.txt): the help pages and answers, as Markdown"]
    if (OUT / "automation-api.schema.json").is_file():
        lines.append(f"- [Automation API schema]({SITE}/automation-api.schema.json): JSON Schema of the local "
                     "channel other programs use to list, add and control downloads")
    (OUT / "llms.txt").write_text("\n".join(lines) + "\n", "utf-8", newline="\n")
    full = [head_md, ""]
    for p, _, _, text in docs:
        full += ["", "---", "", f"Source: {SITE}{p}", "", text.strip(), ""]
    full += ["", "---", "", "# Questions and answers", ""]
    for q, p, a in FAQ_MD:
        a = re.sub(r"\]\((/[^)\s]*)\)", lambda m: f"]({SITE}{m.group(1)})", a.replace("{{REPO}}", REPO))
        full += [f"## {q}", "", f"Source: {SITE}{p}", "", a.strip(), ""]
    (OUT / "llms-full.txt").write_text("\n".join(full) + "\n", "utf-8", newline="\n")


# ---- Static files, sitemap, robots ------------------------------------------------------------

# The stylesheet's parts in website/styles/, in the order they make the one /styles.css every page
# asks for (the tokens first, the narrower screens and other languages last, overriding).
STYLES = ["tokens", "base", "home", "inner", "download", "features", "narrow"]


def copy_static() -> None:
    # Emptied rather than removed: a preview server may be running in it.
    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.iterdir():
        shutil.rmtree(old) if old.is_dir() else old.unlink()
    for item in WEB.iterdir():
        if item.name in ("content", "styles") or item.suffix == ".html":
            continue
        if item.is_dir():
            shutil.copytree(item, OUT / item.name)
        else:
            shutil.copy2(item, OUT / item.name)
    parts = sorted(p.stem for p in (WEB / "styles").glob("*.css"))
    if parts != sorted(STYLES):
        sys.exit(f"website/styles/ has {parts}; STYLES (sitebuild/finish.py) lists {STYLES}")
    (OUT / "styles.css").write_bytes(b"".join((WEB / "styles" / f"{p}.css").read_bytes() for p in STYLES))
    shutil.copy2(ROOT / "docs" / "images" / "social-preview.png", OUT / "assets" / "social.png")
    # The automation API's JSON Schema, at the address its "$id" names.
    schema = ROOT / "docs" / "automation-api.schema.json"
    if schema.is_file():
        shutil.copy2(schema, OUT / "automation-api.schema.json")
    (OUT / "CNAME").write_text("dannex.kavangi.co.ke\n", "utf-8")
    (OUT / ".nojekyll").write_text("", "utf-8")
    (OUT / "site.webmanifest").write_text(json.dumps({
        "name": NAME, "short_name": "DDM", "start_url": "/", "display": "browser",
        # The icon's night sky (tools/icon/comet_logo.py): its deep end behind, its blue as the theme.
        "background_color": "#111842", "theme_color": "#1E2A66",
        "icons": [{"src": "/assets/logo-640.png", "sizes": "640x640", "type": "image/png"},
                  {"src": "/assets/apple-touch-icon.png", "sizes": "180x180", "type": "image/png"}],
    }, indent=2), "utf-8")


def bust_caches() -> None:
    """Every page asks for /styles.css, /main.js and /bench.js by their content hash, so a
    browser never pairs a new page with an old cached stylesheet."""
    import hashlib
    tags = {}
    for name in ("styles.css", "main.js", "bench.js"):
        tags[name] = hashlib.sha256((OUT / name).read_bytes()).hexdigest()[:10]
    for page in OUT.rglob("*.html"):
        text = page.read_text("utf-8")
        new = text
        for name, h in tags.items():
            new = new.replace(f'"/{name}"', f'"/{name}?v={h}"')
        if new != text:
            page.write_text(new, "utf-8", newline="\n")


# Published addresses that moved: (old path, new path). The old one stays reachable on GitHub
# Pages (no server redirects there) as a small page in each language the new one exists in: a
# meta refresh, the new address as canonical, and a plain link for whatever doesn't follow it.
MOVED = [("/faq/mdm-vs-idm.html", "/faq/ddm-vs-idm.html")]


def write_moved(available: dict[str, list[str]]) -> None:
    langs = {c: (tag, c in sitei18n.RTL) for c, tag, *_ in [sitei18n.ENGLISH] + sitei18n.LANGS}
    for old, new in MOVED:
        if new not in available:
            sys.exit(f"MOVED: {new} isn't a page of the site")
        for code in available[new]:
            tag, rtl = langs[code]
            here, there = sitei18n.lang_path(old, code), sitei18n.lang_path(new, code)
            if not (OUT / there.lstrip("/")).is_file():
                continue  # a preview build (MDM_SITE_PREVIEW) has only the English pages
            url = SITE + there
            target = OUT / here.lstrip("/")
            if target.exists():
                sys.exit(f"MOVED: {here} is a page of its own")
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(f"""<!doctype html>
<html lang="{tag}"{' dir="rtl"' if rtl else ""}>
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="robots" content="noindex">
  <meta http-equiv="refresh" content="0; url={there}">
  <link rel="canonical" href="{url}">
  <title>{esc(NAME)}</title>
</head>
<body>
  <p><a href="{there}">{esc(url)}</a></p>
</body>
</html>
""", "utf-8", newline="\n")


def finish(available: dict[str, list[str]]) -> None:
    write_moved(available)
    bust_caches()
    # One sitemap per language under an index, each page with its languages (sitei18n).
    sitei18n.sitemaps(OUT, SITE, PAGES, available, TODAY)
    (OUT / "robots.txt").write_text(f"User-agent: *\nAllow: /\n\nSitemap: {SITE}/sitemap.xml\n", "utf-8")
