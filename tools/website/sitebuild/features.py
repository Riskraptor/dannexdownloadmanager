"""The features: website/content/features/*.md as pages, tiles and the index, and the pictures
they show."""

from __future__ import annotations

import re
import shutil
import sys

from .config import ROOT, WEB, CONTENT, OUT, NAME
from .frame import (
    esc,
    md,
    front,
    crumbs_ld,
    write,
    page_head,
    page_tools,
    cta_band,
    upcoming,
    is_coming,
    coming_banner,
    coming_marks,
)
from .help import doc_link, image_size, dark_of, help_figures


# ---- Features: website/content/features/*.md, and the Themes page --------------------------------

FEATURES_DIR = CONTENT / "features"
# The features' groups, in the order the tiles and the index show them.
GROUPS = [("downloading", "What it downloads"), ("organising", "Keeping order"),
          ("network", "Network and remote"), ("app", "Around the app")]
# docs/images files the feature and theme pages show (copied to /help/images/ as the help's are).
FEATURE_IMAGES: set[str] = set()


def feature_list() -> list[dict]:
    """Every feature file's front matter (and its body), by group, then `order`."""
    out = []
    for f in sorted(FEATURES_DIR.glob("*.md")):
        meta, body = front(f.read_text("utf-8"))
        meta = {k.strip(): v.strip() for k, v in meta.items()}
        for key in ("name", "line", "group", "order", "since"):
            if not meta.get(key):
                sys.exit(f"{f.relative_to(ROOT)}: no {key}")
        if meta["group"] not in dict(GROUPS):
            sys.exit(f"{f.relative_to(ROOT)}: group {meta['group']!r} isn't one of {[g for g, _ in GROUPS]}")
        meta.update(slug=f.stem, body=body, file=f, href=meta.get("href") or f"/features/{f.stem}.html")
        out.append(meta)
    rank = {g: i for i, (g, _) in enumerate(GROUPS)}
    return sorted(out, key=lambda m: (rank[m["group"]], int(m["order"])))


def picture(src: str, alt: str, lazy: bool = False) -> str:
    """A screenshot and its night version, the site's theme choosing which shows: `images/...`
    (docs/images, as the help pages have them) or `/assets/screens/<x>-light.webp` (the home
    page's)."""
    load = ' loading="lazy" decoding="async"' if lazy else ' decoding="async"'
    if src.startswith("/assets/"):
        dark = src.replace("-light.", "-dark.")
        size = image_size(WEB / src.lstrip("/"))
        dsize = image_size(WEB / dark.lstrip("/")) if dark != src else None
        url, durl = src, dark
    else:
        name = src.removeprefix("images/")
        size = image_size(ROOT / "docs" / "images" / name)
        d = dark_of(name)
        dsize = image_size(ROOT / "docs" / "images" / d) if d else None
        url, durl = f"/help/images/{name}", f"/help/images/{d}"
        FEATURE_IMAGES.update({name} | ({d} if d else set()))
    if not size:
        sys.exit(f"picture {src}: no such picture")
    dims = f' width="{size[0]}" height="{size[1]}"'
    if not dsize:
        return f'<img src="{url}"{dims} alt="{esc(alt)}"{load}>'
    return (f'<img class="for-light" src="{url}"{dims} alt="{esc(alt)}"{load}>'
            f'<img class="for-dark" src="{durl}" width="{dsize[0]}" height="{dsize[1]}" alt="{esc(alt)}" loading="lazy" decoding="async">')


def manifest(feats: list[dict], heading: str = "h3") -> str:
    """Every feature as the house's programme: a lit rail for each group, its features listed
    under it, each a link to its page (/features/)."""
    rows = []
    for g, label in GROUPS:
        items = "".join(
            f'<li><a href="{m["href"]}"><b>{esc(m["name"])}</b><span>{esc(m["line"])}</span>'
            f'{coming_banner("tag") if is_coming(m["since"]) else ""}</a></li>'
            for m in feats if m["group"] == g)
        rows.append(f'<section class="prog-group"><{heading} class="prog-name"><span>{label}</span></{heading}>'
                    f'<ul class="prog-list" role="list">{items}</ul></section>')
    soon = sum(is_coming(m["since"]) for m in feats)
    fine = f"{len(feats)} features, all of them free" + (f" · {soon} coming with version {upcoming()}" if soon else "")
    return f'<div class="programme">{"".join(rows)}<p class="prog-fine">{fine}</p></div>'


def site_md(text: str) -> str:
    """A feature page's Markdown, written as docs/ pages are (their links and pictures), as HTML."""
    here = ROOT / "docs" / "x.md"
    text = re.sub(r"(!?\[[^\]]*\])\(([^)\s]+)\)", lambda m: f"{m.group(1)}({doc_link(m.group(2), here)})", text)
    used = set(re.findall(r"/help/images/([\w./-]+)", text))
    FEATURE_IMAGES.update(used | {d for d in map(dark_of, used) if d})
    return coming_marks(help_figures(md(text)))


def help_href(ref: str) -> str:
    page, _, frag = ref.partition("#")
    return doc_link(page, ROOT / "docs" / "x.md") + (f"#{frag}" if frag else "")


def feature_label(m: dict) -> str:
    """A feature's facts as a poster's credit block, beside its window: where it is in the app,
    since when, what it costs, and the guide."""
    if is_coming(m["since"]):
        since = f'<dd>Version {esc(upcoming())} <small>coming</small></dd>'
    else:
        since = f'<dd><a href="/news.html#v{esc(m["since"])}">Version {esc(m["since"])}</a> <small>and later</small></dd>'
    rows = []
    if m.get("where"):
        where = re.sub(r"`([^`]+)`", r'<code translate="no">\1</code>', esc(m["where"]))
        rows.append(f'<div><dt>In the app</dt><dd>{where}</dd></div>')
    rows.append(f"<div><dt>Since</dt>{since}</div>")
    rows.append('<div><dt>Price</dt><dd>Free, like everything in DDM</dd></div>')
    if m.get("help"):
        rows.append(f'<div><dt>Step by step</dt><dd><a href="{help_href(m["help"])}">The guide in the help</a></dd></div>')
    return (f'<aside class="feature-credits" aria-label="At a glance"><p class="fc-name">{esc(m["name"])}</p>'
            f'<dl>{"".join(rows)}</dl></aside>')


def build_features() -> None:
    feats = feature_list()
    index_trail = [("Home", "/"), ("What it does", "/features/")]
    for m in feats:
        if m["href"] != f"/features/{m['slug']}.html":
            continue  # a feature with a page of its own elsewhere (Themes)
        for key in ("title", "headline", "lede", "description"):
            if not m.get(key):
                sys.exit(f"{m['file'].relative_to(ROOT)}: no {key}")
        path = m["href"]
        trail = index_trail + [(m["name"], path)]
        shot = (f'<figure class="feature-shot" data-lightbox>{picture(m["shot"], m.get("shot_alt") or m["name"])}</figure>'
                if m.get("shot") else "")
        others = [x for x in feats if x["group"] == m["group"] and x is not m]
        more = "".join(f'<li><a href="{x["href"]}">{esc(x["name"])}</a></li>' for x in others)
        group = dict(GROUPS)[m["group"]]
        body = f"""{page_head(esc(m["headline"]), esc(m["lede"]), trail)}
    <div class="wrap feature-top">
      {coming_banner() if is_coming(m["since"]) else ""}
      <div class="feature-stage{"" if shot else " no-shot"}">{shot}{feature_label(m)}</div>
    </div>
    <div class="wrap narrow page-body prose feature-body">
      {site_md(m["body"])}
      <aside class="related more-features"><h2>Also in {esc(group)}</h2><ul>{more}<li><a href="/features/">Everything DDM does</a></li></ul></aside>
      {page_tools(f"website/content/features/{m['slug']}.md", path, m["name"])}
      {cta_band()}
    </div>"""
        ld = [crumbs_ld(trail), {"@context": "https://schema.org", "@type": "WebPage", "name": m["title"],
                                 "description": m["description"], "inLanguage": "en",
                                 "about": {"@type": "SoftwareApplication", "name": NAME}}]
        write(path, f'{m["title"]} — {NAME}', m["description"], body, section="features", jsonld=ld, priority="0.7")
    body = f"""{page_head("Everything DDM does", "Each feature has its own page: what it does, where to find it in the app, and the real window. All of it is free, in every copy.", index_trail)}
    <div class="wrap features-index">
      {manifest(feats, "h2")}
    </div>"""
    write("/features/", f"What it does: every feature — {NAME}",
          f"Every feature of {NAME}: acceleration and resume, the browser extension, video, torrents, the scheduler, the link grabber, themes and more.",
          body, section="features", jsonld=[crumbs_ld(index_trail)], priority="0.8")


def copy_feature_images() -> None:
    dst = OUT / "help" / "images"
    for name in FEATURE_IMAGES:
        src = ROOT / "docs" / "images" / name
        if src.is_file():
            (dst / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dst / name)
