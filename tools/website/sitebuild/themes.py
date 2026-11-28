"""The Themes page: website/content/themes.toml, and the theme file format read from the app's
own code."""

from __future__ import annotations

import re
import sys

from .config import ROOT, CONTENT, REPO, NAME
from .frame import (
    esc,
    head,
    crumbs_ld,
    write,
    page_head,
    page_tools,
    cta_band,
    is_coming,
    coming_banner,
)
from .features import feature_list, picture


# ---- Themes: website/content/themes.toml, and the theme file format from the app's own code -----

THEME_SAMPLE = '''name = "Harbour"
inherits = "classic"
icons = "color"

[seeds.light]
background = "#eef3f6"
surface = "#ffffff"
text = "#11202b"
accent = "#0f6c8c"

[seeds.dark]
background = "#14212a"
surface = "#0e171d"
text = "#e8f0f4"
accent = "#5cc3e6"

[sizes]
radius = 6

[controls]
focus = "ring"'''


def palette_source() -> str:
    """The app's palette module, its root and its parts (crates/app/src/palette.rs and
    palette/, its tests left out), in one text: the root first, then the parts by name."""
    src = ROOT / "crates" / "app" / "src"
    parts = sorted(p for p in (src / "palette").glob("*.rs") if p.name != "tests.rs")
    return "\n".join(p.read_text("utf-8") for p in [src / "palette.rs", *parts])


def theme_keys() -> dict[str, list[tuple[str, str]]]:
    """The keys a theme file can set, read from the app's palette module (the colour roles and
    the sizes with their descriptions, the control styles), so the page never drifts from what
    the app reads (themefile.rs)."""
    src = palette_source()
    keys = re.findall(r'(?m)^\s+[a-z_0-9]+: "([a-z0-9.-]+)", "([^"]+)" =', src)
    sizes = [k for k in keys if k[0] in ("border", "focus-line") or k[0].startswith(("radius", "chevron.width", "font.", "list.row", "list.header", "tooltip."))]
    colors = [k for k in keys if k not in sizes]
    styles: dict[str, list[str]] = {}
    for k, v in re.findall(r'\("([a-z-]+)", "([a-z-]+)"\) =>', src):
        styles.setdefault(k, []).append(v)
    if len(colors) < 50 or len(sizes) < 5 or len(styles) < 4:
        sys.exit("crates/app/src/palette: the theme keys couldn't be read (build.py theme_keys)")
    return {"colors": colors, "sizes": sizes, "controls": [(k, ", ".join(v)) for k, v in styles.items()]}


def keys_table(rows: list[tuple[str, str]], head: str, ids: bool = False) -> str:
    """The keys of a theme file and what each holds; `ids`: the second column lists the names a
    theme file writes (a control's styles), each code a translation leaves as it is."""
    def cell(d: str) -> str:
        if not ids:
            return esc(d)
        return ", ".join(f'<code translate="no">{esc(n.strip())}</code>' for n in d.split(","))
    body = "".join(f'<tr><td><code translate="no">{esc(k)}</code></td><td>{cell(d)}</td></tr>' for k, d in rows)
    return f'<div class="table-wrap"><table class="keys"><thead><tr><th>Key</th><th>{head}</th></tr></thead><tbody>{body}</tbody></table></div>'


def build_themes() -> None:
    import tomllib
    data = tomllib.loads((CONTENT / "themes.toml").read_text("utf-8"))
    themes = data["theme"]
    keys = theme_keys()
    since = next(m["since"] for m in feature_list() if m["href"] == "/themes.html")
    tiles = []
    for i, th in enumerate(themes):
        tag = coming_banner("tag") if th.get("tag") and is_coming(since) else ""
        note = f'<p class="theme-note">{esc(th["note"])}</p>' if th.get("note") else ""
        tiles.append(f"""<li class="theme-tile">
          <figure class="theme-shot" data-lightbox>{picture(th["shot"], f"The main window in the {th['name']} theme", lazy=i > 3)}{note}</figure>
          <div class="theme-text"><h3>{esc(th["name"])}</h3><p>{esc(th["feel"])}</p>{tag}</div>
        </li>""")
    tiles.append("""<li class="theme-tile theme-own"><a href="#make-your-own">
          <span class="theme-plus"><svg aria-hidden="true"><use href="#i-plus"/></svg></span>
          <span class="theme-text"><b>Make your own theme</b><span>A text file of colours and sizes, tried in seconds. Three steps.</span></span></a></li>""")
    prompt = (CONTENT / "theme-prompt.txt").read_text("utf-8").strip()
    builtin = ", ".join(f"<code>{esc(t['id'])}</code>" for t in themes if t["id"] != "native"
                        and (ROOT / "crates" / "app" / "assets" / "themes" / f"{t['id']}.toml").is_file())
    trail = [("Home", "/"), ("Themes", "/themes.html")]
    themes_dir = f"{REPO}/tree/main/crates/app/assets/themes"
    body = f"""{page_head("Pick a look, or make your own", "View → Theme changes how the whole window looks in one click, and everything stays where it was. Each built-in look has a light and a dark side, and your own theme is one small text file.", trail)}
    <div class="wrap themes">
      {coming_banner() if is_coming(since) else ""}
      <div class="themes-bar">
        <h2>{len(themes)} looks, each light and dark</h2>
        <div class="variant-seg" role="group" aria-label="Show the themes" data-variant-switch hidden>
          <button type="button" aria-pressed="true" data-variant="light">Light</button><button type="button" aria-pressed="false" data-variant="dark">Dark</button>
        </div>
      </div>
      <ul class="theme-grid" role="list" data-variant-grid>
        {"".join(tiles)}
      </ul>
    </div>
    <div class="wrap narrow page-body prose make-own" id="make-your-own">
      <h2>Make your own theme</h2>
      <p>A theme is one small text file, in <a href="https://toml.io/">TOML</a> (or JSON). It names only what it changes; everything else comes from the theme it builds on. You don't need to build DDM or know how to program.</p>
      <ol class="make-steps">
        <li id="make-it"><h3>Make it</h3>
          <p>Start with a few colours, then add more as you go:</p>
          <pre><code translate="no">{esc(THEME_SAMPLE)}</code></pre>
          <ul>
            <li><code>inherits</code> is the theme yours starts from: <code>classic</code> (the default), {builtin}, or another theme file in the same folder.</li>
            <li><code>[seeds]</code> are a handful of colours (<code>background</code>, <code>surface</code>, <code>header</code>, <code>text</code>, <code>accent</code>, <code>selection</code>, <code>error</code>, <code>warning</code>, <code>success</code>) that DDM spreads over every control. <code>[seeds.light]</code> and <code>[seeds.dark]</code> give each side its own.</li>
            <li><code>[colors]</code> sets single colour roles on both sides, <code>[light]</code> and <code>[dark]</code> on one side only: <code>#rrggbb</code>, or <code>#rrggbbaa</code> with transparency.</li>
            <li><code>[sizes]</code> are corner radii, border widths, font sizes and row heights, in pixels. <code>[controls]</code> chooses the shape of text boxes, check boxes, buttons, progress bars, scroll bars, the focus mark and the title bar.</li>
            <li><code>icons</code> is <code>color</code>, <code>mono</code> or <code>accent</code>. A theme in a folder of its own (<code>my-theme/theme.toml</code>) can bring its icons in <code>icons/16</code> and <code>icons/24</code>, each named for what it shows (<code>tb-add-url.svg</code>, <code>cat-music.png</code>); <code>-symbolic</code> ones take the theme's text colour.</li>
            <li><code>contrast = "high"</code> strengthens every edge and text colour on top.</li>
          </ul>
          <p>A key DDM doesn't know, or a value it can't read, is skipped and written to DDM's log (the <code>logs</code> folder beside the themes folder), so a file made for a newer DDM still loads. The built-in themes are written the same way: <a href="{themes_dir}">read them on GitHub</a>.</p>
          <details class="keys-ref"><summary>Every colour role ({len(keys["colors"])})</summary>{keys_table(keys["colors"], "What it colours")}</details>
          <details class="keys-ref"><summary>Every size ({len(keys["sizes"])})</summary>{keys_table(keys["sizes"], "What it sets")}</details>
          <details class="keys-ref"><summary>Every control style ({len(keys["controls"])})</summary>{keys_table(keys["controls"], "Its styles", ids=True)}</details>
          <h4 id="ai-prompt">Or let an AI assistant write it</h4>
          <p>Copy this prompt into your AI assistant and describe the look you want at its end. It gives the assistant the format, the keys and the rules: readable text and a visible focus in both sides, and nothing copied from anyone else's artwork. Look at both sides yourself before you share the result.</p>
          <div class="prompt-box">
            <button class="btn btn-line copy-btn" type="button" data-copy="theme-prompt" hidden><svg class="os-ico" aria-hidden="true"><use href="#i-copy"/></svg><span data-copy-label>Copy the prompt</span></button>
            <pre id="theme-prompt"><code translate="no">{esc(prompt)}</code></pre>
          </div>
        </li>
        <li id="try-it"><h3>Try it, without building DDM</h3>
          <p>Put the file in DDM's themes folder. <b>View → Theme → Open themes folder</b> opens it, and makes it the first time. It is in DDM's data folder:</p>
          <dl class="fields os-paths">
            <div><dt>Windows</dt><dd><code translate="no">%APPDATA%\\dannexdownloadmanager\\themes</code></dd></div>
            <div><dt>Linux</dt><dd><code translate="no">~/.local/share/dannexdownloadmanager/themes</code></dd></div>
            <div><dt>macOS</dt><dd><code translate="no">~/Library/Application Support/dannexdownloadmanager/themes</code></dd></div>
            <div><dt>Portable copy</dt><dd><code translate="no">data\\themes</code> beside the program</dd></div>
          </dl>
          <p>Within two seconds it shows in <b>View → Theme</b>, under the built-in themes, by the <code>name</code> it gives itself. Pick it and the whole window changes at once. After you edit the file, pick it again in <b>View → Theme</b> to see the change. <b>View → Dark Mode support</b> and <b>Always dark</b> switch between its light and dark side.</p>
          <p><b>View → Theme → Add a theme file…</b> does it for you: pick the file anywhere, and DDM copies it into the themes folder and uses it at once.</p>
          <h4 id="schemes">Already have a Base16 or pywal scheme?</h4>
          <p>It's a theme already. A <a href="https://github.com/tinted-theming/schemes">Base16 or Base24 scheme</a> (<code>.yaml</code>) or pywal's <code>colors.json</code>, added the same way, changes DDM's colours and nothing else: the scheme's backgrounds behind the list and the windows, its text kept readable (4.5:1 or more), its blue on the focus, the selection and the progress bar. Once <code>wal</code> has run, <b>View → Theme</b> lists <b>pywal</b>, read from <code>~/.cache/wal/colors.json</code> (<code translate="no">%USERPROFILE%\\.cache\\wal\\colors.json</code> on Windows), and DDM follows each new wallpaper's colours within two seconds. <a href="{REPO}/blob/main/docs/themes.md#base16-and-pywal-colour-schemes">The guide</a> shows which colour goes where.</p>
        </li>
        <li id="share-it"><h3>Share it</h3>
          <p>Made something others would like? Open a <a href="{REPO}/pulls">pull request on GitHub</a> that adds it to <a href="{themes_dir}"><code>crates/app/assets/themes</code></a>, with:</p>
          <ul>
            <li>the <code>.toml</code> file, and its folder of icons if it has one;</li>
            <li>screenshots of the main window in its light and its dark side;</li>
            <li>a <code>SOURCES.txt</code> beside any icons, saying who drew them and under which licence. Icons must be your own or under a licence that lets DDM share them (GPL-3.0), never copied from another program.</li>
          </ul>
          <p>Not sure yet? <a href="{REPO}/discussions">Show it in the discussions</a> first. The <a href="/contributing.html">contributing guide</a> explains how pull requests work here.</p>
        </li>
      </ol>
      {page_tools("website/content/themes.toml", "/themes.html", "Themes")}
      {cta_band()}
    </div>"""
    write("/themes.html", f"Themes — {NAME}",
          f"{len(themes)} built-in looks for {NAME}, each light and dark: "
          + ", ".join(t["name"] for t in themes) + ". Or make your own in a text file.",
          body, section="themes", jsonld=[crumbs_ld(trail)], priority="0.7")
