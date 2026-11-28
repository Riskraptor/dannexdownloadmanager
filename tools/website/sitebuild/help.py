"""The help pages: docs/*.md, their links and pictures."""

from __future__ import annotations

import re
import shutil
from pathlib import Path

from .config import ROOT, OUT, SITE, REPO, NAME, TODAY, DOCS_MD
from .frame import esc, md, clip, head, crumbs_ld, write, page_head, page_tools, cta_band, AUTHOR_LD


# ---- Help: docs/*.md -------------------------------------------------------------------------

# Repository files that have a page here: links to them stay on the site.
ON_SITE = {
    "CONTRIBUTING.md": "/contributing.html",
    "SECURITY.md": "/security.html",
    "LICENSE": "/license.html",
    "CHANGELOG.md": "/news.html",
    "docs/bench/run5/REPORT.md": "/benchmark.html#report",
    "docs/bench": "/benchmark.html",
    "docs/automation-api.schema.json": "/automation-api.schema.json",
}


def doc_link(target: str, here: Path) -> str:
    """A link inside a docs page, made to work on the site."""
    if re.match(r"^[a-z]+:", target) or target.startswith("#"):
        return target
    path, _, frag = target.partition("#")
    frag = "#" + frag if frag else ""
    if path.endswith(".md") and "/" not in path and here.parent == ROOT / "docs":
        return ("/help/" if path == "README.md" else f"/help/{path[:-3]}.html") + frag
    if path.startswith("images/"):
        return f"/help/{path}"
    resolved = (here.parent / path).resolve()
    try:
        rel = resolved.relative_to(ROOT).as_posix()
    except ValueError:
        return target
    if rel in ON_SITE:
        return ON_SITE[rel] + frag
    if rel.startswith("docs/") and rel.endswith(".md") and rel.count("/") == 1:
        return doc_link(rel[5:], ROOT / "docs" / "x.md") + frag
    kind = "tree" if resolved.is_dir() else "blob"
    return f"{REPO}/{kind}/main/{rel}{frag}"


def doc_sections() -> list[tuple[str, list[tuple[str, str]]]]:
    """docs/README.md's sections and their pages: the help sidebar."""
    out: list[tuple[str, list[tuple[str, str]]]] = []
    for line in (ROOT / "docs" / "README.md").read_text("utf-8").splitlines():
        if line.startswith("## "):
            out.append((line[3:].strip(), []))
        elif out:
            m = re.match(r"- \*\*\[([^\]]+)\]\(([^)#]+\.md)\)\*\*", line)
            if m and m.group(2) not in [p for _, p in out[-1][1]]:
                out[-1][1].append((m.group(1), m.group(2)))
    return [(s, pages) for s, pages in out if pages]


def image_size(path: Path) -> tuple[int, int] | None:
    """A PNG's or WebP's width and height, read from its header (no imaging library)."""
    try:
        head = path.read_bytes()[:40]
    except OSError:
        return None
    if head[:8] == b"\x89PNG\r\n\x1a\n":
        return int.from_bytes(head[16:20], "big"), int.from_bytes(head[20:24], "big")
    if head[:4] == b"RIFF" and head[8:12] == b"WEBP":
        kind = head[12:16]
        if kind == b"VP8L":
            b = int.from_bytes(head[21:25], "little")
            return (b & 0x3FFF) + 1, ((b >> 14) & 0x3FFF) + 1
        if kind == b"VP8X":
            return int.from_bytes(head[24:27], "little") + 1, int.from_bytes(head[27:30], "little") + 1
        if kind == b"VP8 ":
            return int.from_bytes(head[26:28], "little") & 0x3FFF, int.from_bytes(head[28:30], "little") & 0x3FFF
    return None


def dark_of(name: str) -> str | None:
    """The night version of docs/images/<name>, when there is one: x-dark.webp beside x.webp
    (the help pictures, tools/shots/make.py), or main-dark.webp beside main-light.webp."""
    p = Path(name)
    stem = p.stem[: -len("-light")] if p.stem.endswith("-light") else p.stem
    dark = p.with_name(f"{stem}-dark{p.suffix}").as_posix()
    return dark if dark != name and (ROOT / "docs" / "images" / dark).is_file() else None


IMG = re.compile(r'<img\b([^>]*?)\s*/?>')


def shot_html(attrs: str, lazy: bool) -> str:
    """A help picture as the page shows it: its real size (width and height, so nothing moves as
    it loads), lazy below the first one, and its night version beside it, the site's theme
    choosing which shows (.for-light / .for-dark, as on the home page: they follow the system's
    choice and the header's switch alike; a hidden lazy picture isn't fetched)."""
    a = dict(re.findall(r'(\w[\w-]*)="([^"]*)"', attrs))
    src = a.get("src", "")
    m = re.match(r"/help/images/([\w./-]+)$", src)
    if not m:
        return f"<img{attrs}>"
    name = m.group(1)
    size = image_size(ROOT / "docs" / "images" / name)
    dims = f' width="{size[0]}" height="{size[1]}"' if size else ""
    alt = a.get("alt", "")
    load = ' loading="lazy" decoding="async"' if lazy else ' decoding="async"'
    dark = dark_of(name)
    if not dark:
        return f'<img src="{src}"{dims} alt="{alt}"{load}>'
    dsize = image_size(ROOT / "docs" / "images" / dark)
    ddims = f' width="{dsize[0]}" height="{dsize[1]}"' if dsize else dims
    return (f'<img class="for-light" src="{src}"{dims} alt="{alt}"{load}>'
            f'<img class="for-dark" src="/help/images/{dark}"{ddims} alt="{alt}" loading="lazy" decoding="async">')


def help_figures(body: str) -> str:
    """docs/ pictures into figures. The Markdown stays plain for GitHub:

        ![What it shows](images/help/add-url.webp)
        *The caption.*

    is a figure with its caption (an image, then an italic line, in one paragraph); a picture
    alone in its paragraph is a figure without one. A numbered list after `<!-- steps -->` whose
    items are each a picture and its caption is a step strip: the pictures side by side, in
    order, each under its step; a bulleted list after `<!-- pictures -->`, pictures side by
    side without numbers. Every help picture gets its size, lazy loading after the first, and
    its night version."""
    seen = [0]

    def pic(attrs: str) -> str:
        seen[0] += 1
        return shot_html(attrs, lazy=seen[0] > 1)

    def figure(inner: str, cls: str = "shot") -> str | None:
        m = re.fullmatch(r"\s*(?:<p>)?\s*<img\b([^>]*?)\s*/?>\s*(?:<br\s*/?>)?\s*(?:<em>((?:(?!</?p>).)*?)</em>)?\s*(?:</p>)?\s*", inner, re.S)
        if not m:
            return None
        cap = f"<figcaption>{m.group(2).strip()}</figcaption>" if m.group(2) else ""
        # A step reads what to do, then shows it.
        if cls == "step":
            return f'<figure class="{cls}">{cap}{pic(m.group(1))}</figure>'
        return f'<figure class="{cls}">{pic(m.group(1))}{cap}</figure>'

    def strip(m: re.Match) -> str:
        """A step strip (<!-- steps --> and a numbered list) or pictures side by side
        (<!-- pictures --> and a bulleted list)."""
        numbered = m.group(1) is not None
        items = re.findall(r"<li>(.*?)</li>", m.group(1) if numbered else m.group(2), re.S)
        figs = [figure(i, "step" if numbered else "shot") for i in items]
        if not items or None in figs:
            return re.sub(r"<!-- (steps|pictures) -->\s*", "", m.group(0))
        lis = "".join(f"<li>{f}</li>" for f in figs)
        tag, cls = ("ol", "steps") if numbered else ("ul", "pics")
        return f'<{tag} class="{cls} {cls}-{len(items)}">{lis}</{tag}>'

    # In page order, so the first picture is the one not loaded lazily.
    out = []
    pos = 0
    pat = re.compile(r"<!-- steps -->\s*<ol>(.*?)</ol>|<!-- pictures -->\s*<ul>(.*?)</ul>|<p>\s*<img\b[^>]*>\s*(?:<br\s*/?>)?\s*(?:<em>(?:(?!</?p>).)*?</em>)?\s*</p>|<img\b[^>]*>", re.S)
    for m in pat.finditer(body):
        out.append(body[pos:m.start()])
        text = m.group(0)
        if text.startswith("<!--"):
            out.append(strip(m))
        elif text.startswith("<p>"):
            out.append(figure(text) or text)
        else:
            out.append(pic(IMG.match(text).group(1)))
        pos = m.end()
    out.append(body[pos:])
    return "".join(out)


def build_help() -> None:
    sections = doc_sections()
    docs = sorted((ROOT / "docs").glob("*.md"))
    titles = {}
    for f in docs:
        first = f.read_text("utf-8").splitlines()[0]
        titles[f.name] = first.lstrip("# ").strip()
    used_images: set[str] = set()
    for f in docs:
        text = f.read_text("utf-8")
        text = re.sub(r"(?m)^\[← Back to docs index\]\(README\.md\)\s*\n", "", text)
        text = re.sub(r"(!?\[[^\]]*\])\(([^)\s]+)\)", lambda m: f"{m.group(1)}({doc_link(m.group(2), f)})", text)
        used_images.update(re.findall(r"/help/images/([\w./-]+)", text))
        lines = text.splitlines()
        h1 = lines[0].lstrip("# ").strip()
        rest = "\n".join(lines[1:])
        first_para = next((p for p in rest.split("\n\n") if p.strip() and not p.lstrip().startswith(("!", "#", "-", "|", ">"))), h1)
        is_index = f.name == "README.md"
        path = "/help/" if is_index else f"/help/{f.stem}.html"
        heading = "How to use DDM" if is_index else re.sub(r"^Tutorial: (.)", lambda m: m.group(1).upper(), h1)
        title = (f"How to use {NAME}: help and tutorials" if is_index
                 else f"{heading} — {NAME} help")
        desc = clip(first_para)
        trail = [("Home", "/"), ("Help", "/help/")] + ([] if is_index else [(heading, path)])
        nav = ['<nav class="doc-nav" aria-label="Help pages">']
        for sec, pages in sections:
            nav.append(f"<p>{esc(sec)}</p>")
            for label, p in pages:
                href = f"/help/{p[:-3]}.html"
                cur = ' aria-current="page"' if p == f.name else ""
                nav.append(f'<a href="{href}"{cur}>{esc(label)}</a>')
        # The FAQ and the release notes live under Help since the header's rail has four doors.
        nav.append('<p>More answers</p><a href="/faq/">Questions people ask</a>'
                   '<a href="/news.html">Release notes</a><a href="/idm-alternative.html">Coming from IDM</a>')
        nav.append("</nav>")
        related = ""
        if not is_index:
            sib = next((pages for _, pages in sections if any(p == f.name for _, p in pages)), [])
            others = [(l, p) for l, p in sib if p != f.name][:5]
            if others:
                related = '<aside class="related"><h2>Read next</h2><ul>' + "".join(
                    f'<li><a href="/help/{p[:-3]}.html">{esc(l)}</a></li>' for l, p in others) + "</ul></aside>"
        body = f"""{page_head(esc(heading), trail=trail)}
    <div class="wrap doc">
      {"".join(nav)}
      <article class="prose">
        {help_figures(md(rest))}
        {related}
        {page_tools(f"docs/{f.name}", path, heading)}
        {cta_band()}
      </article>
    </div>"""
        md_path = "/help/index.md" if is_index else f"/help/{f.stem}.md"
        text_md = re.sub(r"\]\((/[^)\s]*)\)", lambda m: f"]({SITE}{m.group(1)})", f"# {heading}\n{rest}")
        (OUT / md_path.lstrip("/")).parent.mkdir(parents=True, exist_ok=True)
        (OUT / md_path.lstrip("/")).write_text(text_md.strip() + "\n", "utf-8", newline="\n")
        DOCS_MD.append((md_path, heading, desc, text_md))
        ld = [crumbs_ld(trail)]
        if not is_index:
            ld.append({"@context": "https://schema.org", "@type": "TechArticle", "headline": heading,
                       "description": desc, "inLanguage": "en", "dateModified": TODAY,
                       "about": {"@type": "SoftwareApplication", "name": NAME},
                       "author": AUTHOR_LD})
        write(path, title, desc, body, section="help", jsonld=ld, og_type="article",
              priority="0.7" if f.stem.startswith("guide-") or is_index else "0.6",
              extra=f'\n  <link rel="alternate" type="text/markdown" href="{md_path}">')
    dst = OUT / "help" / "images"
    used_images |= {d for d in map(dark_of, used_images) if d}
    for name in used_images:
        src = ROOT / "docs" / "images" / name
        if src.is_file():
            (dst / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dst / name)
