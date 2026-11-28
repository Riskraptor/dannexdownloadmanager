"""The other pages: the FAQ, the News page and its feed, the languages, the repository's
documents, the pages written as Markdown, and the hand-written ones (home, download,
benchmark, the comparison, 404)."""

from __future__ import annotations

import json
import re
import shutil

from .config import (
    ROOT,
    WEB,
    CONTENT,
    OUT,
    SITE,
    REPO,
    AMO,
    CWS,
    SPONSORS,
    NAME,
    VERSION,
    SETUP_SIZE,
    LANG_COUNT,
    TODAY,
    FILES,
    PAGES,
    FAQ_MD,
    STATS,
)
from .frame import (
    esc,
    md,
    plain,
    clip,
    front,
    gh_pill,
    split_button,
    amo_button,
    cws_button,
    listed_blocks,
    os_data,
    store_buttons,
    header,
    footer,
    THEME_SCRIPT,
    crumbs_ld,
    write,
    page_head,
    page_tools,
    cta_band,
    vparts,
    coming_banner,
    coming_marks,
    new_mark,
    SOFTWARE_LD,
)
from .people import crew_pile, release_thanks
from .help import doc_link
from .features import FEATURE_IMAGES, feature_list, manifest


# ---- FAQ: website/content/faq.md ----------------------------------------------------------------

def slug(s: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", s.lower()).strip("-")


def build_faq() -> None:
    text = (CONTENT / "faq.md").read_text("utf-8").replace("{{REPO}}", REPO)
    groups: list[tuple[str, list[tuple[str, str, str]]]] = []  # (group, [(q, slug, answer md)])
    q = None
    for block in re.split(r"(?m)^(#{2,3} .+)$", text)[1:]:
        if block.startswith("## "):
            groups.append((block[3:].strip(), []))
        elif block.startswith("### "):
            m = re.match(r"### (.+?)(?:\s*\{#([\w-]+)\})?$", block.strip())
            q = (m.group(1).strip(), m.group(2) or slug(m.group(1)))
        elif q:
            groups[-1][1].append((q[0], q[1], block.strip()))
            q = None
    allq = [x for _, qs in groups for x in qs]
    FAQ_MD.extend((question, f"/faq/{s}.html", a) for question, s, a in allq)
    trail = [("Home", "/"), ("Questions", "/faq/")]
    parts = []
    for g, qs in groups:
        parts.append(f'<h2 id="{slug(g)}">{esc(g)}</h2><ul class="faq-list">')
        parts += [f'<li><a href="/faq/{s}.html">{esc(question)}</a></li>' for question, s, _ in qs]
        parts.append("</ul>")
    ld = [crumbs_ld(trail), {
        "@context": "https://schema.org", "@type": "FAQPage",
        "mainEntity": [{"@type": "Question", "name": question,
                        "acceptedAnswer": {"@type": "Answer", "text": md(a)}} for question, _, a in allq],
    }]
    write("/faq/", f"Questions people ask — {NAME}",
          f"Answers about {NAME}: is it free, is it safe, how it compares with IDM, browsers, videos, torrents, speed, Mac and Linux, and more.",
          f"""{page_head("Questions people ask", "Straight answers, each with a page of its own and a link to the full guide.", trail)}
    <div class="wrap narrow prose page-body">
      {"".join(parts)}
      {page_tools("website/content/faq.md", "/faq/", "Questions and answers")}
      {cta_band()}
    </div>""", section="faq", jsonld=ld, priority="0.8")
    for gi, (g, qs) in enumerate(groups):
        for question, s, answer in qs:
            path = f"/faq/{s}.html"
            t = trail + [(question, path)]
            others = [x for x in qs if x[1] != s][:6]
            rel = '<aside class="related"><h2>Also asked</h2><ul>' + "".join(
                f'<li><a href="/faq/{o[1]}.html">{esc(o[0])}</a></li>' for o in others) + "</ul></aside>"
            ld = [crumbs_ld(t), {"@context": "https://schema.org", "@type": "QAPage",
                                 "mainEntity": {"@type": "Question", "name": question, "answerCount": 1,
                                                "acceptedAnswer": {"@type": "Answer", "text": plain(md(answer))}}}]
            write(path, f"{question} — {NAME}", clip(md(answer)), f"""{page_head(esc(question), trail=t)}
    <div class="wrap narrow prose page-body">
      {md(answer)}
      {rel}
      {page_tools("website/content/faq.md", path, question)}
      {cta_band()}
    </div>""", section="faq", jsonld=ld, og_type="article")


# ---- News: CHANGELOG.md -------------------------------------------------------------------------


def build_news() -> None:
    text = (ROOT / "CHANGELOG.md").read_text("utf-8")
    releases = []
    for m in re.finditer(r"(?ms)^## \[([^\]]+)\](?: - (\d{4}-\d{2}-\d{2}))?\s*\n(.*?)(?=^## |\Z)", text):
        ver, date, body = m.group(1), m.group(2), m.group(3).strip()
        # Changes not released yet aren't news: a version past the published one comes with its
        # release (the release rebuilds the site).
        if ver.lower() == "unreleased" or (re.fullmatch(r"[\d.]+", ver) and vparts(ver) > vparts(VERSION)):
            continue
        body = re.sub(r"\]\((docs/[^)]+)\)", lambda x: "](" + doc_link(x.group(1).split("/", 1)[1], ROOT / "docs" / "x.md") + ")", body)
        releases.append((ver, date, body))
    trail = [("Home", "/"), ("Release notes", "/news.html")]
    parts = []
    for ver, date, body in releases:
        when = f'<time datetime="{date}">{date}</time>' if date else '<time>Coming soon</time>'
        parts.append(f"""<section class="release" id="v{esc(ver)}">
        <h2>Version {esc(ver)} {when}</h2>
        {md(body)}
        <p><a href="{REPO}/releases/tag/v{esc(ver)}">This version's files on GitHub</a></p>
        {release_thanks(ver)}
      </section>""")
    write("/news.html", f"Release notes — {NAME}, version by version",
          f"Every {NAME} release and what it changed, newest first: new features, fixes and downloads.",
          f"""{page_head("Release notes", f"What each version changed, newest first. Follow along with the <a href=\"/news.xml\">news feed</a>, or watch the project on GitHub.", trail)}
    <div class="wrap narrow prose page-body">
      {"".join(parts)}
      {page_tools("CHANGELOG.md", "/news.html", "Release notes")}
      {cta_band()}
    </div>""", section="news", jsonld=[crumbs_ld(trail)], priority="0.8")
    # Atom feed
    entries = []
    for ver, date, body in releases:
        updated = (date or TODAY) + "T00:00:00Z"
        entries.append(f"""  <entry>
    <title>{esc(NAME)} {esc(ver)}</title>
    <id>{SITE}/news.html#v{esc(ver)}</id>
    <link href="{SITE}/news.html#v{esc(ver)}"/>
    <updated>{updated}</updated>
    <content type="html">{esc(md(body))}</content>
  </entry>""")
    feed = f"""<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>{esc(NAME)} news</title>
  <id>{SITE}/news.xml</id>
  <link href="{SITE}/news.xml" rel="self"/>
  <link href="{SITE}/news.html"/>
  <updated>{TODAY}T00:00:00Z</updated>
  <author><name>Dannex Download Manager contributors</name></author>
{chr(10).join(entries)}
</feed>
"""
    (OUT / "news.xml").write_text(feed, "utf-8", newline="\n")


# ---- Languages: i18n/languages.tsv ---------------------------------------------------------------

def build_languages() -> None:
    rows = [l.split("\t") for l in (ROOT / "i18n" / "languages.tsv").read_text("utf-8").splitlines()
            if l and not l.startswith("#")]
    flags = ROOT / "crates" / "app" / "assets" / "flags"
    (OUT / "assets" / "flags").mkdir(parents=True, exist_ok=True)
    items = []
    for code, english, native, flag, *_ in sorted(rows, key=lambda r: r[1]):
        src = flags / f"{flag}.svg"
        img = ""
        if src.is_file():
            shutil.copy2(src, OUT / "assets" / "flags" / src.name)
            img = f'<img src="/assets/flags/{flag}.svg" width="24" height="18" alt="" loading="lazy">'
        tsv = f"{REPO}/blob/main/i18n/{code}.tsv"
        items.append(f'<li>{img}<span><a href="{tsv}" lang="{esc(code)}">{esc(native)}</a><small>{esc(english)}</small></span></li>')
    trail = [("Home", "/"), ("Languages", "/languages.html")]
    body = f"""{page_head(f"{NAME} in {len(rows)} languages", "Every display language Windows 11 offers, chosen by flag on the first start or any time in View → Language. Arabic, Hebrew, Persian, Urdu and Uyghur are laid out right to left.", trail)}
    <div class="wrap prose page-body" style="max-width:1180px">
      <h2>Every language</h2>
      <ul class="lang-grid" translate="no">{"".join(items)}</ul>
      <h2>Help translate</h2>
      <p>Most translations were made by machine and are waiting for a native speaker. If DDM speaks your language a little oddly, you can fix it in a few minutes, no programming needed:</p>
      <ol>
        <li>Click your language above: it opens its file on GitHub, one text per row.</li>
        <li>Correct the translation in the third column and delete the row's <code>#, machine</code> line.</li>
        <li>Propose the change with GitHub's pencil button. Your name goes into the release notes.</li>
      </ol>
      <p>The full guide is in the <a href="/contributing.html">contributing guide</a>, and <a href="/help/languages.html">Languages</a> in the help explains the picker and right-to-left layouts.</p>
      {cta_band()}
    </div>"""
    write("/languages.html", f"{NAME} in {len(rows)} languages — translations",
          f"{NAME} speaks {len(rows)} languages, every one Windows 11 offers, right to left included. See them all and help improve your own.",
          body, jsonld=[crumbs_ld(trail)], priority="0.6")


# ---- Repository documents shown as pages --------------------------------------------------------

def build_repo_pages() -> None:
    """CONTRIBUTING.md as /contributing.html, its links kept working on the site."""
    f = ROOT / "CONTRIBUTING.md"
    text = f.read_text("utf-8")
    text = re.sub(r"(!?\[[^\]]*\])\(([^)\s]+)\)", lambda m: f"{m.group(1)}({doc_link(m.group(2), f)})", text)
    lines = text.splitlines()
    # The page's lede says what the file's first paragraph does.
    rest = "\n".join(lines[1:]).strip().split("\n\n", 1)[1]
    path = "/contributing.html"
    trail = [("Home", "/"), ("Contributing", path)]
    lede = ("Bug reports, ideas, translation fixes and pull requests are all welcome. "
            f'Everything happens in the open on <a href="{REPO}">GitHub</a>.')
    body = f"""{page_head("Help make DDM better", lede, trail)}
    <div class="wrap narrow prose page-body">
      <div class="contrib-ways">
        <a href="{REPO}/issues/new?template=bug.yml"><b>Report a bug</b><span>Something broken or odd? Tell us what you saw.</span></a>
        <a href="/languages.html"><b>Fix a translation</b><span>Five minutes on GitHub, no programming.</span></a>
        <a href="{REPO}/issues"><b>Pick an issue</b><span>See what's open and lend a hand.</span></a>
        <a href="{REPO}"><b>Star the project</b><span>It helps other people find it.</span></a>
      </div>
      {md(rest)}
      {page_tools("CONTRIBUTING.md", path, "Contributing")}
    </div>"""
    write(path, f"Contribute — {NAME}",
          "How to help Dannex Download Manager: report bugs, fix translations, build it from source and send pull requests. The checks CI runs and the project's rules.",
          body, jsonld=[crumbs_ld(trail)], priority="0.5")


def bench_report() -> str:
    """docs/bench/run5/REPORT.md's table, for the benchmark page."""
    text = (ROOT / "docs" / "bench" / "run5" / "REPORT.md").read_text("utf-8")
    table = "\n".join(l for l in text.splitlines() if l.startswith("|"))
    env = next((l for l in text.splitlines()[1:] if l.strip()), "")
    return md(table) + f'<p class="fine">{esc(env)}</p>'


# ---- Pages written as Markdown (legal) -----------------------------------------------------------


def build_content_pages() -> None:
    for f in sorted(CONTENT.glob("*.md")):
        if f.name == "faq.md":
            continue
        raw = f.read_text("utf-8").replace("{{VERSION}}", VERSION).replace("{{REPO}}", REPO)
        meta, text = front(raw.replace("{{TODAY}}", TODAY))
        if "{{THIRD_PARTY}}" in text:
            text = text.replace("{{THIRD_PARTY}}", third_party_table())
        path = f"/{f.stem}.html"
        trail = [("Home", "/"), (meta["title"], path)]
        body = f"""{page_head(esc(meta["title"]), meta.get("lede", ""), trail, meta.get("fine", ""))}
    <div class="wrap narrow prose page-body">
      {md(text)}
      {page_tools(f"website/content/{f.name}", path, meta["title"])}
    </div>"""
        write(path, f'{meta["title"]} — {NAME}', meta["description"], body,
              jsonld=[crumbs_ld(trail)], priority=meta.get("priority", "0.3"))


def third_party_table() -> str:
    rows = [l.split("\t") for l in (CONTENT / "third-party.tsv").read_text("utf-8").splitlines()
            if l and not l.startswith("#")]
    body = "".join(
        f'<tr><td>{f"<a href={chr(34)}{esc(r[3])}{chr(34)}>{esc(r[0])}</a>" if len(r) > 3 and r[3] else esc(r[0])}</td>'
        f"<td>{esc(r[1])}</td><td>{esc(r[2])}</td></tr>" for r in rows)
    return (f'<div class="table-wrap"><table class="crates" translate="no"><thead><tr><th>Library</th><th>Version</th>'
            f'<th>Licence</th></tr></thead><tbody>{body}</tbody></table></div>\n\n'
            f'{len(rows)} libraries.')


# ---- Hand-written pages: the home page, download, comparison, 404 --------------------------------

def fill(text: str) -> str:
    for k, v in FILES.items():
        text = text.replace("{{FILE_" + k.upper() + "}}", v)
    if "{{BENCH_REPORT}}" in text:
        text = text.replace("{{BENCH_REPORT}}", bench_report())
    for k in ("stars", "forks", "issues", "watchers"):
        text = text.replace("{{" + k.upper() + "}}", STATS.get(k, "–"))
    text = text.replace("<!--@split-->", split_button()).replace("<!--@gh-->", gh_pill("btn btn-ghost btn-big gh-big"))
    text = listed_blocks(text)
    text = text.replace("<!--@stores-->", store_buttons()).replace("<!--@amo-->", amo_button())
    text = text.replace("<!--@cws-->", cws_button())
    text = text.replace("{{AMO}}", AMO).replace("{{CWS}}", CWS)
    if "<!--@features-->" in text:
        text = text.replace("<!--@features-->", manifest(feature_list()))
    text = coming_marks(text.replace("<!--@coming-->", coming_banner()))
    text = text.replace("<!--@crew-->", crew_pile())
    text = re.sub(r"<!--@support-->(.*?)<!--/@support-->", (lambda m: m.group(1)) if SPONSORS else "",
                  text, flags=re.S)
    text = re.sub(r"<!--@new ([\d.]+)-->", lambda m: new_mark(m.group(1)), text)
    text = text.replace("<!--@os-data-->", os_data())
    if "{{FEATURES}}" in text:
        text = text.replace("{{FEATURES}}", str(len(feature_list())))
    if "{{THEMES}}" in text:
        import tomllib
        text = text.replace("{{THEMES}}", str(len(tomllib.loads((CONTENT / "themes.toml").read_text("utf-8"))["theme"])))
    text = text.replace("{{LANGS}}", str(LANG_COUNT)).replace("{{SETUP_SIZE}}", SETUP_SIZE or "about 20 MB")
    return (text.replace("{{VERSION}}", VERSION).replace("{{REPO}}", REPO).replace("{{SITE}}", SITE)
            .replace("{{SPONSORS}}", SPONSORS or REPO).replace("{{SOFTWARE_LD}}", json.dumps(SOFTWARE_LD, ensure_ascii=False, separators=(",", ":"))))


def build_templated(name: str, path: str, section: str, priority: str) -> None:
    """website/<name>: a full page whose <!--@header--> and <!--@footer--> are filled in."""
    text = fill((WEB / name).read_text("utf-8"))
    # Help pictures a hand-written page shows (the home page's posters) are copied with the help's.
    FEATURE_IMAGES.update(re.findall(r'/help/images/([\w./-]+\.webp)', text))
    text = text.replace("<!--@header-->", header(section)).replace("<!--@footer-->", footer())
    text = text.replace("<!--@theme-->", THEME_SCRIPT)
    target = OUT / (path.lstrip("/") or "index.html")
    if path.endswith("/"):
        target = OUT / path.lstrip("/") / "index.html"
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(text, "utf-8", newline="\n")
    if name != "404.html":
        PAGES.append((path, priority))
