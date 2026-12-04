"""The frame every page shares: text helpers, the header and its menus, the footer, <head>,
breadcrumbs, and write(), which puts a page together and notes it for the sitemap."""

from __future__ import annotations

import datetime
import html
import json
import re
import urllib.parse
import urllib.request

import markdown

from .config import (
    OUT,
    SITE,
    REPO,
    FIREFOX_PAGE,
    STORE_ID,
    AMO,
    CWS,
    SPONSORS,
    NAME,
    UPCOMING,
    VERSION,
    SETUP_SIZE,
    FILES,
    PAGES,
    stats_code,
    STATS,
)


def esc(s: str) -> str:
    return html.escape(s, quote=True)


def github_slug(text: str, separator: str = "-") -> str:
    """A heading's id as GitHub makes it, so a docs link such as `options.md#proxy--socks` works
    on GitHub and here alike: lower case, punctuation dropped (letters of every script, digits,
    `-` and `_` kept), each space a dash, runs of dashes kept."""
    return re.sub(r"[^\w\- ]", "", text.strip().lower()).replace(" ", separator)


def old_aliases(out: str) -> str:
    """Each heading whose GitHub id differs from the id this site gave it before (Python
    Markdown's own: ASCII only, a run of dashes made one) keeps that one reachable too, for the
    links already out there (`options.html#proxy-socks`)."""
    from markdown.extensions.toc import slugify

    def alias(m: re.Match) -> str:
        text = html.unescape(re.sub(r"<[^>]+>", "", m.group(3)))
        old = slugify(text, "-")
        # A heading with an id of its own (`{#not-running}`) never had another.
        if not old or old == m.group(2) or not m.group(2).startswith(github_slug(text)):
            return m.group(0)
        # Before the heading, not inside it: the heading's text stays one segment, translated
        # as it was (sitei18n).
        return f'<span id="{esc(old)}" class="anchor-alias"></span>{m.group(0)}'

    return re.sub(r'(<h[1-6] id="([^"]*)">)(.*?)(</h[1-6]>)', alias, out, flags=re.S)


def md(text: str) -> str:
    out = markdown.markdown(
        text, extensions=["tables", "fenced_code", "toc", "attr_list", "sane_lists", "md_in_html"],
        extension_configs={"toc": {"permalink": False, "slugify": github_slug}},
    )
    out = old_aliases(out)
    # A table wider than the column scrolls inside its own box, not the page (#169).
    return re.sub(r"<table\b.*?</table>", lambda m: f'<div class="table-wrap">{m.group(0)}</div>', out, flags=re.S)


def plain(text: str) -> str:
    """Markdown or HTML to one line of plain text (descriptions)."""
    text = re.sub(r"<[^>]+>", "", text)
    text = re.sub(r"!\[[^\]]*\]\([^)]*\)", "", text)
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text)
    text = re.sub(r"[*_`>#]", "", text)
    return " ".join(html.unescape(text).split())


def clip(text: str, n: int = 158) -> str:
    text = plain(text)
    if len(text) <= n:
        return text
    cut = text[: n - 1].rsplit(" ", 1)[0].rstrip(",;:—-")
    return cut + "…"


def front(text: str) -> tuple[dict, str]:
    m = re.match(r"(?s)^---\n(.*?)\n---\n(.*)$", text)
    if not m:
        return {}, text
    meta = dict(l.split(": ", 1) for l in m.group(1).splitlines() if ": " in l)
    return meta, m.group(2)


# ---- The frame every page shares ---------------------------------------------------------------

ICONS = """<svg width="0" height="0" class="defs" aria-hidden="true">
  <symbol id="os-windows" viewBox="0 0 24 24"><path d="M2 4.6 10 3.5v7.9H2zM11 3.4 22 2v9.4H11zM2 12.4h8v7.9l-8-1.1zM11 12.4h11V22l-11-1.5z"/></symbol>
  <symbol id="os-macos" viewBox="0 0 24 24"><path d="M12.152 6.896c-.948 0-2.415-1.078-3.96-1.04-2.04.027-3.91 1.183-4.961 3.014-2.117 3.675-.546 9.103 1.519 12.09 1.013 1.454 2.208 3.09 3.792 3.039 1.52-.065 2.09-.987 3.935-.987 1.831 0 2.35.987 3.96.948 1.637-.026 2.676-1.48 3.676-2.948 1.156-1.688 1.636-3.325 1.662-3.415-.039-.013-3.182-1.221-3.22-4.857-.026-3.04 2.48-4.494 2.597-4.559-1.429-2.09-3.623-2.324-4.39-2.376-2-.156-3.675 1.09-4.61 1.09zM15.53 3.83c.843-1.012 1.4-2.427 1.245-3.83-1.207.052-2.662.805-3.532 1.818-.78.896-1.454 2.338-1.273 3.714 1.338.104 2.715-.688 3.559-1.701"/></symbol>
  <symbol id="os-android" viewBox="0 0 24 24"><path fill-rule="evenodd" d="M7.5 1.5h9A2.5 2.5 0 0 1 19 4v16a2.5 2.5 0 0 1-2.5 2.5h-9A2.5 2.5 0 0 1 5 20V4a2.5 2.5 0 0 1 2.5-2.5zM7 4.5v13.4h10V4.5z"/><circle cx="12" cy="20.2" r="1.05"/></symbol>
  <symbol id="os-linux" viewBox="0 0 24 24"><path d="M12 1.5c-2.6 0-4.3 2-4.3 4.6 0 1.4.3 2.3-.6 3.6C5.6 11.9 4.6 14 4.6 16.3c0 3.2 3.1 5.7 7.4 5.7s7.4-2.5 7.4-5.7c0-2.3-1-4.4-2.5-6.6-.9-1.3-.6-2.2-.6-3.6 0-2.6-1.7-4.6-4.3-4.6z"/><path d="M12 9.6c-2.4 0-4.1 2.9-4.1 6.2 0 2.6 1.8 4.4 4.1 4.4s4.1-1.8 4.1-4.4c0-3.3-1.7-6.2-4.1-6.2z" fill="var(--paper)"/><circle cx="10.5" cy="5.6" r=".95" fill="var(--paper)"/><circle cx="13.5" cy="5.6" r=".95" fill="var(--paper)"/><path d="M10.3 7.3h3.4L12 9.2z" fill="#f2b630"/><path d="M3.6 21.6c.4-2.2 2.6-3.3 4.6-2.3-.2 2-2.6 3.3-4.6 2.3zm16.8 0c-.4-2.2-2.6-3.3-4.6-2.3.2 2 2.6 3.3 4.6 2.3z" fill="#f2b630"/></symbol>
  <symbol id="i-github" viewBox="0 0 24 24"><path d="M12 .5a11.5 11.5 0 0 0-3.64 22.41c.58.1.79-.25.79-.56v-2c-3.2.7-3.88-1.37-3.88-1.37-.52-1.33-1.28-1.69-1.28-1.69-1.05-.71.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.77 2.7 1.26 3.36.96.1-.75.4-1.26.73-1.55-2.55-.29-5.24-1.28-5.24-5.69 0-1.26.45-2.29 1.19-3.09-.12-.29-.52-1.46.11-3.05 0 0 .97-.31 3.17 1.18a11 11 0 0 1 5.77 0c2.2-1.49 3.17-1.18 3.17-1.18.63 1.59.23 2.76.11 3.05.74.8 1.19 1.83 1.19 3.09 0 4.42-2.69 5.39-5.26 5.68.41.36.78 1.06.78 2.14v3.17c0 .31.21.67.8.56A11.5 11.5 0 0 0 12 .5z"/></symbol>
  <symbol id="i-star" viewBox="0 0 24 24"><path d="M12 2.8l2.84 5.76 6.36.92-4.6 4.49 1.08 6.33L12 17.31l-5.68 2.99 1.08-6.33-4.6-4.49 6.36-.92z"/></symbol>
  <symbol id="i-fork" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" d="M6 3v4a4 4 0 0 0 4 4h4a4 4 0 0 0 4-4V3M12 11v10"/><circle cx="6" cy="4" r="2"/><circle cx="18" cy="4" r="2"/><circle cx="12" cy="20" r="2"/></symbol>
  <symbol id="i-issue" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="2"/><circle cx="12" cy="12" r="2.2"/></symbol>
  <symbol id="i-chevron" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" d="M6 9l6 6 6-6"/></symbol>
  <symbol id="i-out" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M7 17L17 7M9 7h8v8"/></symbol>
  <symbol id="i-edit" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4"/></symbol>
  <symbol id="i-code" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M8 7l-5 5 5 5M16 7l5 5-5 5M13.5 4l-3 16"/></symbol>
  <symbol id="i-heart" viewBox="0 0 24 24"><path d="M12 20.5s-8.5-5-8.5-11A4.5 4.5 0 0 1 12 6.6a4.5 4.5 0 0 1 8.5 2.9c0 6-8.5 11-8.5 11z"/></symbol>
  <symbol id="i-tag" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" d="M3 12V4h8l10 10-8 8z"/><circle cx="7.5" cy="8.5" r="1.5"/></symbol>
  <symbol id="i-moon" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z"/></symbol>
  <symbol id="i-clock" viewBox="0 0 24 24"><g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></g></symbol>
  <symbol id="i-plus" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" d="M12 5v14M5 12h14"/></symbol>
  <symbol id="i-copy" viewBox="0 0 24 24"><g fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3"/></g></symbol>
  <symbol id="i-arrow" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M5 12h14M13 6l6 6-6 6"/></symbol>
  <symbol id="i-sun" viewBox="0 0 24 24"><g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></g></symbol>
  <symbol id="p-https" viewBox="0 0 24 24"><g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="5" y="10.5" width="14" height="10" rx="2"/><path d="M8 10.5V8a4 4 0 0 1 8 0v2.5M12 14.5v2.5"/></g></symbol>
  <symbol id="p-ftp" viewBox="0 0 24 24"><g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7h6l2 2h10v10H3z"/><path d="M12 16v-5m-2.5 2.5L12 11l2.5 2.5"/></g></symbol>
  <symbol id="p-torrent" viewBox="0 0 24 24"><g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="5" r="2.2"/><circle cx="5" cy="17" r="2.2"/><circle cx="19" cy="17" r="2.2"/><path d="M10.8 6.9 6.2 15M13.2 6.9 17.8 15M7.2 17h9.6"/></g></symbol>
  <symbol id="p-magnet" viewBox="0 0 24 24"><g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M6 4v8a6 6 0 0 0 12 0V4h-4v8a2 2 0 0 1-4 0V4z"/><path d="M6 8h4M14 8h4"/></g></symbol>
  <symbol id="p-proxy" viewBox="0 0 24 24"><g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l8 3v6c0 4.5-3.4 8-8 9-4.6-1-8-4.5-8-9V6z"/><path d="M9 12h6m-2-2 2 2-2 2"/></g></symbol>
  <symbol id="p-pac" viewBox="0 0 24 24"><g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M8 4c-2 0-2 1.5-2 3s0 3-2 5c2 2 2 3.5 2 5s0 3 2 3M16 4c2 0 2 1.5 2 3s0 3 2 5c-2 2-2 3.5-2 5s0 3-2 3"/></g></symbol>
  <symbol id="comet" viewBox="0 0 400 400" overflow="visible">
    <defs>
      <radialGradient id="comet-halo" cx="318" cy="318" r="82" gradientUnits="userSpaceOnUse"><stop offset=".6" stop-color="#FFB23E" stop-opacity=".45"/><stop offset=".8" stop-color="#FF7A45" stop-opacity=".18"/><stop offset="1" stop-color="#FF6A45" stop-opacity="0"/></radialGradient>
      <linearGradient id="comet-tail" x1="30" y1="30" x2="318" y2="318" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#B43A8C" stop-opacity="0"/><stop offset=".38" stop-color="#E2466E" stop-opacity=".55"/><stop offset=".72" stop-color="#FF6A45" stop-opacity=".94"/><stop offset="1" stop-color="#FFB23E"/></linearGradient>
      <linearGradient id="comet-side" x1="30" y1="30" x2="318" y2="318" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#B43A8C" stop-opacity="0"/><stop offset=".55" stop-color="#FF6A45" stop-opacity=".6"/><stop offset="1" stop-color="#FFB23E" stop-opacity=".95"/></linearGradient>
      <radialGradient id="comet-head" cx="306" cy="306" r="62" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#FFFFFF"/><stop offset=".5" stop-color="#FFF3D6"/><stop offset=".85" stop-color="#FFCD6E"/><stop offset="1" stop-color="#FFB23E"/></radialGradient>
    </defs>
    <circle cx="318" cy="318" r="82" fill="url(#comet-halo)"/>
    <path d="M140 30L335.7 214.3A8 8 0 0 1 324.3 225.7Z" fill="url(#comet-side)"/>
    <path d="M30 140L225.7 324.3A8 8 0 0 1 214.3 335.7Z" fill="url(#comet-side)"/>
    <path d="M30 30L357.6 278.4A56 56 0 0 1 278.4 357.6Z" fill="url(#comet-tail)"/>
    <circle cx="318" cy="318" r="56" fill="url(#comet-head)"/>
  </symbol>
  <symbol id="p-import" viewBox="0 0 24 24"><g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v11m-4-4 4 4 4-4"/><path d="M4 15v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4"/></g></symbol>
  <symbol id="i-play" viewBox="0 0 24 24"><path d="M8 5.5v13a1 1 0 0 0 1.5.86l10.6-6.5a1 1 0 0 0 0-1.72L9.5 4.64A1 1 0 0 0 8 5.5z"/></symbol>
</svg>"""

# The canopy's lit rail: five doors into the site (the Download button stands apart). The FAQ
# and the news are under Help.
NAV = [
    ("What it does", "/features/", "features"),
    ("Speed", "/benchmark.html", "bench"),
    ("Android", "/android.html", "android"),
    ("Themes", "/themes.html", "themes"),
    ("Help", "/help/", "help"),
]
# Pages that light another door of the rail.
NAV_SECTION = {"faq": "help", "news": "help"}


def gh_pill(cls: str = "gh-pill") -> str:
    """The GitHub link with its star count (when known): header, hero, open-source card."""
    stars = STATS.get("stars")
    count = f'<span class="gh-count">{stars}</span>' if stars else ""
    return (f'<a class="{cls}" href="{REPO}" aria-label="Dannex Download Manager on GitHub'
            f'{f", {stars} stars" if stars else ""}">'
            f'<svg aria-hidden="true"><use href="#i-github"/></svg><span class="gh-label">GitHub</span>{count}</a>')


def os_menu() -> str:
    """The split download button's list: every system and file (hero, final call)."""
    rows = [
        ("windows", "Windows installer", "setup.exe · Windows 10 and 11", FILES["setup"]),
        ("windows", "Windows portable", "portable.zip · runs from a folder or USB stick", FILES["portable"]),
        ("linux", "Linux AppImage", "any distribution", FILES["appimage"]),
        ("linux", "Linux .deb / .rpm", "Debian, Ubuntu · Fedora, openSUSE", "/download.html#linux"),
        ("macos", "macOS Apple Silicon", ".dmg · M1 and later · experimental", FILES["dmg_arm64"]),
        ("macos", "macOS Intel", ".dmg · Macs with an Intel processor · experimental", FILES["dmg_intel"]),
        ("android", "Android", "the phone app · Android 6 and later", "/android.html"),
    ]
    items = "".join(
        f'<li><a href="{href}"><svg class="os-ico" aria-hidden="true"><use href="#os-{os_}"/></svg>'
        f'<span><b>{label}</b><small>{sub}</small></span></a></li>' for os_, label, sub, href in rows)
    return (f'<ul class="split-menu" role="list">{items}'
            f'<li class="split-all"><a href="/download.html#all-files">Every file, with checksums</a></li></ul>')


def split_button(extra_class: str = "") -> str:
    """Download for <your system>, with the other systems under its arrow."""
    return f"""<div class="split{extra_class}">
          <a class="btn btn-go split-main" href="/download.html" data-os-cta>
            <svg class="os-ico" aria-hidden="true"><use href="#os-windows" data-os-cta-icon/></svg>
            <span data-os-label>Download for Windows</span>
          </a>
          <details class="split-more">
            <summary class="btn btn-go" aria-label="Other systems and files"><svg aria-hidden="true"><use href="#i-chevron"/></svg></summary>
            {os_menu()}
          </details>
        </div>"""


def amo_button(extra_class: str = "") -> str:
    """Add to Firefox: the add-on's listing on addons.mozilla.org, drawn in line (never ember:
    ember is Download's), with Firefox's own logo; in words, so it's translated (Mozilla's badge
    is an English picture)."""
    return (f'<a class="btn btn-line store-btn{extra_class}" href="{AMO}">'
            '<img src="/assets/browsers/firefox.svg" width="22" height="22" alt=""> Add to Firefox</a>')


def cws_button(extra_class: str = "") -> str:
    """Add to Chrome: the extension's listing in the Chrome Web Store (Edge, Brave, Opera and
    Vivaldi install from it too), drawn as Add to Firefox is."""
    return (f'<a class="btn btn-line store-btn{extra_class}" href="{CWS}">'
            '<img src="/assets/browsers/chrome.svg" width="22" height="22" alt=""> Add to Chrome</a>')


def listed_blocks(text: str) -> str:
    """<!--@if-cws-->listed<!--@else-->not yet<!--/@if-cws--> (and @if-amo, Firefox's): the part
    that is true now, whether the Chrome Web Store (STORE_ID) or addons.mozilla.org
    (FIREFOX_PAGE) lists the extension. The <!--@else--> part may be left out."""
    for key, listed in (("cws", bool(STORE_ID)), ("amo", bool(FIREFOX_PAGE))):
        def pick(m: re.Match, listed: bool = listed) -> str:
            yes, _, no = m.group(1).partition("<!--@else-->")
            return yes if listed else no
        text = re.sub(rf"<!--@if-{key}-->(.*?)<!--/@if-{key}-->", pick, text, flags=re.S)
    return text


def os_data() -> str:
    """The visitor's system, for main.js: each system's main file and the words its Download
    button takes (data-href, data-label, data-meta), hidden; the box office's buttons follow
    the one the browser reports."""
    size = f" · {SETUP_SIZE}" if SETUP_SIZE else ""
    rows = [
        ("windows", FILES["setup"], "Download for Windows", f"setup.exe{size} · Windows 10 and 11, 64-bit"),
        ("linux", FILES["appimage"], "Download for Linux", "AppImage · any distribution, x86-64"),
        ("macos", FILES["dmg_arm64"], "Download for Mac", ".dmg · Apple Silicon · experimental"),
        ("android", FILES["apk"], "Download for Android", "dannex-android.apk · Android 6 and later"),
    ]
    items = "".join(f'<li class="os-card" data-os="{o}" data-href="{h}" data-label="{l}" data-meta="{esc(m)}"></li>'
                    for o, h, l, m in rows)
    return f'<ul class="os-data" hidden>{items}</ul>'


def store_buttons() -> str:
    """Both stores' buttons side by side: Firefox's, then the Chrome Web Store's."""
    return f'<span class="store-btns">{amo_button()}{cws_button()}</span>'


def header(section: str = "") -> str:
    """The canopy: the house's name at the start, its five doors on a lit rail, then the
    language, light and dark, GitHub and Download. Under 1100px (or sooner, HEADER_FIT) the rail
    goes into the menu."""
    section = NAV_SECTION.get(section, section)
    sponsor_icon = (f'<a class="icon-btn top-sponsor" href="{SPONSORS}" aria-label="Sponsor '
                    f'Dannex Download Manager" title="Sponsor"><svg aria-hidden="true"><use '
                    f'href="#i-heart"/></svg></a>') if SPONSORS else ""
    sponsor_link = f'<a href="{SPONSORS}">Sponsor</a>' if SPONSORS else ""
    links = "\n          ".join(
        f'<a href="{href}"{" aria-current=\"page\"" if key == section else ""}>{label}</a>'
        for label, href, key in NAV
    )
    return f"""<a class="skip-link" href="#main">Skip to content</a>
  {ICONS}
  <header class="top">
    <div class="wrap top-inner">
      <a class="brand" href="/">
        <img src="/assets/logo-64.png" width="36" height="36" alt="">
        <span>{NAME}</span>
      </a>
      <nav class="nav" aria-label="Main">
        <div class="nav-rail">
          {links}
        </div>
      </nav>
      <div class="top-actions">
        <!--@langs-->
        <button class="icon-btn theme" type="button" aria-label="Switch between light and dark" title="Light / dark">
          <svg class="for-light-i" aria-hidden="true"><use href="#i-moon"/></svg><svg class="for-dark-i" aria-hidden="true"><use href="#i-sun"/></svg>
        </button>
        <a class="icon-btn top-gh" href="{REPO}" aria-label="Dannex Download Manager on GitHub" title="GitHub"><svg aria-hidden="true"><use href="#i-github"/></svg></a>
        {sponsor_icon}
        <a class="btn btn-go top-dl" href="/download.html">Download</a>
        <details class="menu">
          <summary class="icon-btn" aria-label="Menu"><svg aria-hidden="true" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" d="M4 7h16M4 12h16M4 17h16"/></svg></summary>
          <nav class="menu-panel" aria-label="Main">
            {links}
            <a href="/faq/">Questions</a>
            <a href="/news.html">Release notes</a>
            <a href="/idm-alternative.html">Coming from IDM</a>
            <a href="/languages.html">Languages</a>
            <a href="/contributing.html">Contribute</a>
            <a href="{REPO}">GitHub</a>
            {sponsor_link}
          </nav>
        </details>
      </div>
    </div>
  </header>
  {HEADER_FIT}"""


# Right after the header, before the first paint: the header gives up, one step at a time, what
# doesn't fit its row in this language at this width (the Sponsor heart, then some spacing, then
# the links for the menu, then the language's name beside its flag, then GitHub), so no language
# runs past the page (#168). The media queries in styles.css are the floor, and all there is without scripts.
HEADER_FIT = """<script>
    (function () {
      var top = document.currentScript.previousElementSibling, row = top.firstElementChild;
      var steps = ['fit-sponsor', 'fit-tight', 'fit-menu', 'fit-flag', 'fit-gh'];
      // Its pieces, end to end, against the row's content box (overflow into the padding counts).
      function over() {
        var s = getComputedStyle(row), lo = Infinity, hi = -Infinity;
        for (var k = row.firstElementChild; k; k = k.nextElementSibling) {
          var b = k.getBoundingClientRect();
          if (b.width) { lo = Math.min(lo, b.left); hi = Math.max(hi, b.right); }
        }
        return hi - lo > row.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight) + 0.5;
      }
      function fit() {
        for (var i = 0; i < steps.length; i++) top.classList.remove(steps[i]);
        for (var j = 0; j < steps.length && over(); j++) top.classList.add(steps[j]);
      }
      fit();
      if (window.ResizeObserver) new ResizeObserver(fit).observe(row);
      // Archivo may arrive after this runs (or start loading only once laid out): fit again then.
      if (document.fonts) { document.fonts.ready.then(fit); document.fonts.addEventListener('loadingdone', fit); }
    })();
  </script>"""


def footer() -> str:
    """End credits: each role at the end of a centre gutter, its links at the start of it, the
    way a film's credits roll; the house's name above, the small print below."""
    year = datetime.date.today().year
    sponsor = f'<li><a href="{SPONSORS}">Sponsor</a></li>' if SPONSORS else ""
    store = (f'<li><a href="{CWS}">Add to Chrome</a></li>' if STORE_ID
             else '<li><a href="/download.html#extension">Browser extension</a></li>')
    roll = [
        ("Get it", f"""<li><a href="/download.html">Download</a></li>
            <li><a href="/download.html#windows">Windows</a></li>
            <li><a href="/download.html#linux">Linux</a></li>
            <li><a href="/download.html#macos">macOS</a></li>
            <li><a href="/android.html">Android</a></li>
            {store}"""),
        ("See it", """<li><a href="/features/">What it does</a></li>
            <li><a href="/benchmark.html">Speed</a></li>
            <li><a href="/themes.html">Themes</a></li>
            <li><a href="/idm-alternative.html">Free IDM alternative</a></li>
            <li><a href="/languages.html">Languages</a></li>"""),
        ("Use it", """<li><a href="/help/">Help</a></li>
            <li><a href="/help/#tutorials">Tutorials</a></li>
            <li><a href="/faq/">Questions</a></li>
            <li><a href="/help/troubleshooting.html">Troubleshooting</a></li>
            <li><a href="/help/keyboard-shortcuts.html">Keyboard shortcuts</a></li>"""),
        ("Join in", f"""<li><a href="{REPO}">Source code</a></li>
            <li><a href="{REPO}/issues/new?template=bug.yml">Report a bug</a></li>
            <li><a href="/contributing.html">Contributing</a></li>
            <li><a href="/contributors.html">Contributors</a></li>
            <li><a href="/news.html">Release notes</a></li>
            <li><a href="/news.xml">News feed</a></li>
            {sponsor}"""),
        ("Small print", """<li><a href="/privacy.html">Privacy</a></li>
            <li><a href="/terms.html">Terms of use</a></li>
            <li><a href="/license.html">License</a></li>
            <li><a href="/security.html">Security</a></li>"""),
    ]
    rows = "\n        ".join(
        f"""<div class="roll-row"><h2 class="roll-role">{role}</h2><ul class="roll-names" role="list">
            {links}
          </ul></div>""" for role, links in roll)
    return f"""<footer class="foot">
    <div class="wrap foot-inner">
      <a class="foot-brand" href="/"><img src="/assets/logo-64.png" width="48" height="48" alt=""><span>{NAME}</span></a>
      <p class="foot-tag">A free download manager for Windows, Linux, Mac and Android. Open source, written from scratch in Rust.</p>
      <div class="roll">
        {rows}
      </div>
      <p class="foot-small">© {year} Riskraptor · free software under the GPL-3.0 · <a href="{REPO}">made in the open on GitHub</a></p>
      <p class="legal">Not affiliated with Tonec Inc.; Internet Download Manager and IDM are trademarks of their owner, named here only to compare.</p>
    </div>
  </footer>
  {stats_code()}"""


# In every head (templated pages get it through <!--@theme-->): the font, then the theme before
# the first paint.
THEME_SCRIPT = """<link rel="preload" href="/vendor/archivo/archivo-latin.woff2" as="font" type="font/woff2" crossorigin>
  <script>
    (function () {
      var d = document.documentElement;
      d.classList.remove('js-off');
      var q = /[?&]theme=(light|dark)/.exec(location.search);
      try {
        var t = q ? q[1] : localStorage.getItem('mdm-theme');
        if (t === 'light' || t === 'dark') d.setAttribute('data-theme', t);
      } catch (e) { if (q) d.setAttribute('data-theme', q[1]); }
    })();
  </script>"""


def head(path: str, title: str, desc: str, *, jsonld: list | None = None, og_type: str = "website",
         extra: str = "", noindex: bool = False) -> str:
    url = SITE + path
    ld = "".join(
        f'\n  <script type="application/ld+json">{json.dumps(x, ensure_ascii=False, separators=(",", ":"))}</script>'
        for x in (jsonld or [])
    )
    robots = '\n  <meta name="robots" content="noindex">' if noindex else ""
    return f"""<meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{esc(title)}</title>
  <meta name="description" content="{esc(desc)}">{robots}
  <meta name="theme-color" content="#111842">
  <meta name="color-scheme" content="light dark">
  <link rel="canonical" href="{url}">
  <meta property="og:type" content="{og_type}">
  <meta property="og:site_name" content="{NAME}">
  <meta property="og:title" content="{esc(title)}">
  <meta property="og:description" content="{esc(desc)}">
  <meta property="og:url" content="{url}">
  <meta property="og:image" content="{SITE}/assets/social.png">
  <meta property="og:image:width" content="1280">
  <meta property="og:image:height" content="640">
  <meta property="og:image:alt" content="{NAME}: a fast, free download manager">
  <meta name="twitter:card" content="summary_large_image">
  <link rel="icon" href="/favicon.ico" sizes="16x16 32x32 48x48 64x64">
  <link rel="icon" href="/assets/favicon-32.png" type="image/png" sizes="32x32">
  <link rel="apple-touch-icon" href="/assets/apple-touch-icon.png">
  <link rel="manifest" href="/site.webmanifest">
  <link rel="alternate" type="application/atom+xml" title="{NAME} news" href="/news.xml">
  <link rel="stylesheet" href="/styles.css">
  {THEME_SCRIPT}
  <script src="/main.js" defer></script>{ld}{extra}"""


def crumbs_ld(trail: list[tuple[str, str]]) -> dict:
    return {
        "@context": "https://schema.org", "@type": "BreadcrumbList",
        "itemListElement": [
            {"@type": "ListItem", "position": i + 1, "name": n, "item": SITE + p}
            for i, (n, p) in enumerate(trail)
        ],
    }


def crumbs_html(trail: list[tuple[str, str]]) -> str:
    items = []
    for i, (n, p) in enumerate(trail):
        last = i == len(trail) - 1
        items.append(f'<li aria-current="page">{esc(n)}</li>' if last else f'<li><a href="{p}">{esc(n)}</a></li>')
    return f'<ol class="crumbs" aria-label="Breadcrumb">{"".join(items)}</ol>'


def write(path: str, title: str, desc: str, body: str, *, section: str = "", jsonld: list | None = None,
          og_type: str = "website", priority: str = "0.6", noindex: bool = False, extra: str = "") -> None:
    doc = f"""<!doctype html>
<html lang="en" class="js-off">
<head>
  {head(path, title, desc, jsonld=jsonld, og_type=og_type, noindex=noindex, extra=extra)}
</head>
<body>
  {header(section)}
  <main id="main">
{body}
  </main>
  {footer()}
</body>
</html>
"""
    target = OUT / (path.lstrip("/") + ("index.html" if path.endswith("/") else ""))
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(doc, "utf-8", newline="\n")
    if not noindex:
        PAGES.append((path, priority))


def page_head(title: str, lede: str = "", trail: list[tuple[str, str]] | None = None, fine: str = "") -> str:
    """An inner page's head: the facade carried on under the canopy, its title in the house's
    lettering, a string of bulbs along its foot."""
    c = crumbs_html(trail) if trail else ""
    l = f'\n        <p class="lede">{lede}</p>' if lede else ""
    f = f'\n        <p class="fine">{fine}</p>' if fine else ""
    return f"""    <section class="page-head">
      <div class="wrap">
        {c}
        <h1>{title}</h1>{l}{f}
      </div>
    </section>"""


def page_tools(src: str, path: str, title: str) -> str:
    """Under an article written in the repository: improve its source, or say what's wrong."""
    q = urllib.parse.quote
    # The Website problem form (.github/ISSUE_TEMPLATE/website.yml), its page filled in.
    issue = f"{REPO}/issues/new?template=website.yml&title={q('Website: ' + title)}&page={q(SITE + path)}"
    return f"""<div class="page-tools">
          <a href="{REPO}/edit/main/{src}"><svg aria-hidden="true"><use href="#i-edit"/></svg>Improve this page</a>
          <a href="{issue}"><svg aria-hidden="true"><use href="#i-issue"/></svg>Something wrong here? Tell us</a>
          <a href="{REPO}/commits/main/{src}"><svg aria-hidden="true"><use href="#i-code"/></svg>Changes to this page</a>
        </div>"""


def cta_band(text: str = "Free for Windows, Linux and Mac. No ads, no trial.") -> str:
    """The box office at the foot of a read page: one line and the Download."""
    return f"""<div class="cta-band"><p>{text}</p>
          <a class="btn btn-go" href="/download.html"><svg class="os-ico" aria-hidden="true"><use href="#os-windows"/></svg> Get DDM free</a></div>"""


def vparts(v: str) -> tuple[int, ...]:
    """A version's numbers, padded to three: "0.5" and "0.5.0" are the same version."""
    parts = tuple(int(x) for x in re.findall(r"\d+", v or ""))
    return parts + (0,) * (3 - len(parts))


def upcoming() -> str:
    """UPCOMING while it is still to come: "" once it is unset or a release at or past it is out."""
    return UPCOMING if UPCOMING and vparts(VERSION) < vparts(UPCOMING) else ""


def is_coming(since: str) -> bool:
    """First in UPCOMING (or later): in the source, not in the download yet."""
    up = upcoming()
    return bool(up) and vparts(since) >= vparts(up)


def coming_banner(kind: str = "page") -> str:
    """The one "Coming with version 0.5" mark, wherever something isn't in the download yet: on
    a page ("page"), on a part of one ("section"), on a tile ("tag"). Empty once UPCOMING is out
    (see UPCOMING), so every one goes at once."""
    up = upcoming()
    if not up:
        return ""
    if kind == "tag":
        return f'<span class="coming coming-tag"><svg aria-hidden="true"><use href="#i-clock"/></svg>Coming with version {up}</span>'
    note = (f"It's in the source code now, not yet in the download (version {VERSION})." if kind == "page"
            else f"This part isn't in the download (version {VERSION}) yet.")
    return (f'<p class="coming coming-{kind}"><svg aria-hidden="true"><use href="#i-clock"/></svg>'
            f'<span><b>Coming with version {up}</b> <small>{note}</small></span></p>')


def coming_marks(text: str) -> str:
    """<!--@coming 0.5--> in a page: the section's banner while that version is to come."""
    return re.sub(r"(?:<p>\s*)?<!--@coming ([\d.]+)-->(?:\s*</p>)?",
                  lambda m: coming_banner("section") if is_coming(m.group(1)) else "", text)


def new_mark(ver: str) -> str:
    """<!--@new 2.0.0-->: "Coming with version 2.0.0" while that version is to come, "New in
    version 2.0.0" once it is out, until the next minor version; then nothing."""
    if vparts(VERSION) < vparts(ver):
        return f'<span class="coming coming-tag"><svg aria-hidden="true"><use href="#i-clock"/></svg>Coming with version {ver}</span>'
    if vparts(VERSION)[:2] == vparts(ver)[:2]:
        return f'<span class="coming coming-tag is-new"><svg aria-hidden="true"><use href="#i-star"/></svg>New in version {ver}</span>'
    return ""


# Who makes DDM, for the structured data: its owner.
AUTHOR_LD = {"@type": "Person", "name": "Riskraptor", "url": "https://github.com/Riskraptor"}
SOFTWARE_LD = {
    "@context": "https://schema.org",
    "@type": "SoftwareApplication",
    "name": NAME,
    "alternateName": "DDM",
    "applicationCategory": "UtilitiesApplication",
    "applicationSubCategory": "Download manager",
    "operatingSystem": "Windows 10, Windows 11, Linux, macOS (experimental)",
    "softwareVersion": VERSION,
    "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"},
    "license": "https://www.gnu.org/licenses/gpl-3.0.html",
    "url": SITE + "/",
    "downloadUrl": SITE + "/download.html",
    "installUrl": FILES["setup"],
    "screenshot": SITE + "/assets/screens/main-light.webp",
    "image": SITE + "/assets/logo-640.png",
    "author": AUTHOR_LD,
    "codeRepository": REPO,
    "featureList": [
        "Up to 128 connections per download with dynamic re-splitting",
        "Crash-safe resume", "HTTP, HTTPS, FTP and FTPS", "BitTorrent and magnet links",
        "Video downloads from web pages (yt-dlp)", "Browser extension for Chrome, Edge, Brave, Opera, Vivaldi and Firefox",
        "Queues and scheduler", "Speed limiter", "86 interface languages", "Portable mode",
        "Command line and automation API", "MCP server for AI assistants",
    ],
    "inLanguage": "en",
    "isAccessibleForFree": True,
}
