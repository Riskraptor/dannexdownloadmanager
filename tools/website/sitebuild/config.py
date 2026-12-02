"""Where everything is, and the facts every page is built with: the release (read from GitHub
while building), its files, the extension's listings, the repository's numbers, and what
the pages collect as they are written (PAGES, the help and FAQ texts for llms.txt)."""

from __future__ import annotations

import datetime
import json
import os
import re
import sys
import urllib.parse
import urllib.request
from pathlib import Path


ROOT = Path(__file__).resolve().parents[3]
WEB = ROOT / "website"
CONTENT = WEB / "content"
OUT = ROOT / "target" / "site"
SITE = "https://dannex.kavangi.co.ke"
REPO = "https://github.com/Riskraptor/dannexdownloadmanager"


def extension_listings() -> tuple[str, str]:
    """The extension's Chrome Web Store ID and Firefox add-on page, as the app has them
    (crates/ipc/src/extension.rs STORE_ID and FIREFOX_PAGE): set once there, when the stores
    list Dannex. A placeholder ID (not 32 letters a-p) or an empty page is no listing."""
    src = (ROOT / "crates" / "ipc" / "src" / "extension.rs").read_text("utf-8")
    store = re.search(r'pub const STORE_ID: &str = "([^"]*)";', src).group(1)
    # Linked only once the store shows the listing (STORE_LISTED); before, the ID waits there.
    if not re.search(r"pub const STORE_LISTED: bool = true;", src):
        store = ""
    amo = re.search(r'pub const FIREFOX_PAGE: &str = "([^"]*)";', src).group(1)
    return (store if re.fullmatch(r"[a-p]{32}", store) else ""), amo


STORE_ID, FIREFOX_PAGE = extension_listings()
# Until a store lists the extension, its buttons lead to the guide to adding it by hand.
EXTENSION_GUIDE = "/help/guide-catch-browser-downloads.html"
# The Firefox add-on's listing: {{AMO}} in pages, and <!--@amo--> for its Add to Firefox button.
AMO = FIREFOX_PAGE or EXTENSION_GUIDE
# The extension's listing in the Chrome Web Store, for Chrome, Edge, Brave, Opera and Vivaldi:
# {{CWS}} in pages; <!--@stores--> is both buttons.
CWS = (f"https://chromewebstore.google.com/detail/dannex-download-manager/{STORE_ID}"
       if STORE_ID else EXTENSION_GUIDE)
# A donation page of Dannex's own (MDM_SPONSORS_URL, a GitHub Sponsors page say): the header's
# heart, the menu, the footer and the home page's Support DDM (<!--@support-->). Dannex has none
# yet, and then they are left out.
SPONSORS = os.environ.get("MDM_SPONSORS_URL", "").strip()
NAME = "Dannex Download Manager"
# The next release, as the site announces it. What is in the source but not in a download yet
# says "Coming with version <this>" (coming_banner(): the feature pages, the Themes page, the
# features' tiles, and <!--@new X--> marks in the hand-written pages), shown for a feature whose
# `since` is this version or later. A published release at or past it hides them at once (the
# release rebuilds the site); an <!--@new X--> mark then reads "New in version X" until the next
# minor version.
UPCOMING = "2.0.0"
CARGO_VERSION = re.search(r'(?m)^version\s*=\s*"([^"]+)"', (ROOT / "Cargo.toml").read_text("utf-8")).group(1)


def github(path: str):
    """GET api.github.com/<path> as JSON, or None (offline, rate-limited)."""
    req = urllib.request.Request(f"https://api.github.com/{path}", headers={
        "Accept": "application/vnd.github+json", "User-Agent": "dannexdownloadmanager-site"})
    if os.environ.get("GITHUB_TOKEN"):
        req.add_header("Authorization", f"Bearer {os.environ['GITHUB_TOKEN']}")
    try:
        with urllib.request.urlopen(req, timeout=15) as r:
            return json.load(r)
    except Exception as e:  # noqa: BLE001 — the site builds without the numbers
        print(f"github {path}: {e}", file=sys.stderr)
        return None


LATEST = github(f"repos/{REPO.split('github.com/')[1]}/releases/latest") or {}


def published_version() -> str:
    """The latest published release's version: what the download links and the version shown
    point at. Cargo.toml's is ahead of it between a merged version bump and its release's
    files (release.yml rebuilds the site once they are published). Not known: on GitHub's
    runners (GITHUB_ACTIONS) the build stops, as Cargo.toml's version would deploy download
    links that don't exist yet; built here (offline), Cargo.toml's, with a warning."""
    tag = LATEST.get("tag_name", "").lstrip("v")
    if tag:
        return tag
    if os.environ.get("GITHUB_ACTIONS"):
        sys.exit(
            "error: the latest release couldn't be read from GitHub (see above), so the site "
            "isn't built: with Cargo.toml's version "
            f"({CARGO_VERSION}) its download links could point at files not published yet."
        )
    print(
        f"warning: the latest release couldn't be read from GitHub; the download links use "
        f"Cargo.toml's version ({CARGO_VERSION}), which may not be published yet",
        file=sys.stderr,
    )
    return CARGO_VERSION


def setup_size() -> str:
    """The Windows installer's size as the label shows it ("12.4 MB"), or "" offline."""
    for a in LATEST.get("assets", []):
        if a.get("name", "").endswith("-setup.exe"):
            return f"{a['size'] / 1_000_000:.1f} MB"
    return ""


def mac_file(arch: str) -> str:
    """The .dmg for a Mac with `arch` (arm64, x86_64): one per processor (#25), or the one
    universal .dmg of a release from before."""
    universal = f"DannexDownloadManager-{VERSION}-macos-universal-experimental.dmg"
    if any(a.get("name") == universal for a in LATEST.get("assets", [])):
        return f"{RELEASE}-macos-universal-experimental.dmg"
    return f"{RELEASE}-macos-{arch}-experimental.dmg"


def linux_file(ext: str) -> str:
    """The Linux file ending in `ext` (.AppImage, .deb, .rpm, .tar.gz): named without
    "-experimental" from the release after 0.2.4 (tools/installer/build-linux.sh), with it in a
    release from before."""
    old = f"DannexDownloadManager-{VERSION}-linux-x86_64-experimental{ext}"
    if any(a.get("name") == old for a in LATEST.get("assets", [])):
        return f"{RELEASE}-linux-x86_64-experimental{ext}"
    return f"{RELEASE}-linux-x86_64{ext}"


VERSION = published_version()
SETUP_SIZE = setup_size()
# How many interface languages the app has (i18n/languages.tsv): {{LANGS}} in pages.
LANG_COUNT = sum(1 for l in (ROOT / "i18n" / "languages.tsv").read_text("utf-8").splitlines()
                 if l and not l.startswith("#"))
TODAY = datetime.date.today().isoformat()
RELEASE = f"{REPO}/releases/download/v{VERSION}/DannexDownloadManager-{VERSION}"
FILES = {
    "setup": f"{RELEASE}-setup.exe",
    "portable": f"{RELEASE}-portable.zip",
    "zip": f"{RELEASE}-x64.zip",
    "dmg_arm64": mac_file("arm64"),
    "dmg_intel": mac_file("x86_64"),
    "appimage": linux_file(".AppImage"),
    "deb": linux_file(".deb"),
    "rpm": linux_file(".rpm"),
    "tar": linux_file(".tar.gz"),
    "chromium": f"{RELEASE}-extension-chromium.zip",
    "firefox": f"{RELEASE}-extension-firefox.xpi",
    "sums": f"{REPO}/releases/download/v{VERSION}/SHA256SUMS.txt",
    # The phone app: one name on every release, so the latest's link always finds it (as the app's
    # own updates do).
    "apk": f"{REPO}/releases/latest/download/dannex-android.apk",
}

# Every page built, for the sitemap: (path, priority).
PAGES: list[tuple[str, str]] = []
# For llms.txt and llms-full.txt: the help pages as Markdown (path, title, description, text)
# and the FAQ (question, path, answer), as the builders read them.
DOCS_MD: list[tuple[str, str, str, str]] = []
FAQ_MD: list[tuple[str, str, str]] = []

# The visit counter (privacy.md says what it records), Statcounter's own code as given, for the
# site owner's own Statcounter project: MDM_STATCOUNTER_PROJECT and MDM_STATCOUNTER_SECURITY
# (pages.yml passes the repository variables STATCOUNTER_PROJECT and STATCOUNTER_SECURITY).
# Without them no page carries a counter: the code inherited from Mister Download Manager named
# that project's own account, which a Dannex site must never report its visitors to.
STATCOUNTER = """<!-- Default Statcounter code for Dannex Download Manager
https://dannex.kavangi.co.ke/ -->
<script type="text/javascript">
var sc_project={project};
var sc_invisible=1;
var sc_security="{security}";
</script>
<script type="text/javascript"
src="https://www.statcounter.com/counter/counter.js"
async></script>
<noscript><div class="statcounter"><a title="Web Analytics"
href="https://statcounter.com/" target="_blank"><img
class="statcounter"
src="https://c.statcounter.com/{project}/0/{security}/1/"
alt="Web Analytics"
referrerPolicy="no-referrer-when-downgrade"></a></div></noscript>
<!-- End of Statcounter Code -->"""


def stats_code() -> str:
    project = os.environ.get("MDM_STATCOUNTER_PROJECT", "").strip()
    security = os.environ.get("MDM_STATCOUNTER_SECURITY", "").strip()
    if os.environ.get("MDM_SITE_NO_STATS") == "1" or not project.isdigit() or not security.isalnum():
        return ""
    return STATCOUNTER.format(project=project, security=security)


def short_num(n: int) -> str:
    return f"{n / 1000:.1f}k".replace(".0k", "k") if n >= 1000 else str(n)


def repo_stats() -> dict[str, str]:
    """The repository's numbers for the header pill and the open-source card; empty offline."""
    slug_ = REPO.split("github.com/")[1]
    repo = github(f"repos/{slug_}")
    if not repo:
        return {}
    issues = github(f"search/issues?q=repo:{slug_}+type:issue+state:open&per_page=1")
    out = {
        "stars": short_num(repo.get("stargazers_count", 0)),
        "forks": short_num(repo.get("forks_count", 0)),
        "watchers": short_num(repo.get("subscribers_count", 0)),
    }
    if issues is not None:
        out["issues"] = short_num(issues.get("total_count", 0))
    return out


STATS: dict[str, str] = {}
