#!/usr/bin/env python3
"""Builds dannex.kavangi.co.ke into target/site (GitHub Pages publishes it, .github/workflows/
pages.yml). No framework: website/ holds the hand-written home page, styles, scripts and assets;
website/content/ the pages written as Markdown (FAQ, legal); the rest comes from the repository
itself so the site never drifts from it: docs/*.md become the help pages, CHANGELOG.md the news
page, i18n/languages.tsv the languages page. Every page gets the shared header and footer, its
own title, description, canonical address, social card and structured data, and goes into
sitemap.xml.

    python tools/website/build.py            # build target/site
    python tools/website/build.py --serve    # build, then serve it on http://127.0.0.1:8765

The repository's stars, forks and open issues are read from GitHub's API while building (with
GITHUB_TOKEN when set), so visitors' browsers never call GitHub; offline, the numbers are left
out. With MDM_STATCOUNTER_PROJECT and MDM_STATCOUNTER_SECURITY (the site owner's Statcounter
project), every page carries its visit counter; without them, or with MDM_SITE_NO_STATS=1 (a
local preview), none does.

Needs: pip install markdown
"""
from __future__ import annotations

import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import sitei18n  # noqa: E402

from sitebuild.config import OUT, SITE, PAGES, repo_stats, STATS  # noqa: E402
from sitebuild.people import load_crew, build_contributors  # noqa: E402
from sitebuild.help import build_help  # noqa: E402
from sitebuild.pages import (  # noqa: E402
    build_faq,
    build_news,
    build_languages,
    build_repo_pages,
    build_content_pages,
    build_templated,
)
from sitebuild.features import build_features, copy_feature_images  # noqa: E402
from sitebuild.themes import build_themes  # noqa: E402
from sitebuild.finish import build_llms, copy_static, finish  # noqa: E402


def main() -> None:
    STATS.update(repo_stats())
    load_crew()
    copy_static()
    build_templated("index.html", "/", "home", "1.0")
    build_templated("download.html", "/download.html", "download", "0.9")
    # The page the app's QR code opens on a phone (crates/app/src/app/phone_card.rs).
    build_templated("android.html", "/android.html", "download", "0.8")
    build_templated("benchmark.html", "/benchmark.html", "bench", "0.8")
    build_templated("idm-alternative.html", "/idm-alternative.html", "compare", "0.9")
    build_templated("404.html", "/404.html", "", "0")
    build_help()
    build_faq()
    build_news()
    build_languages()
    build_repo_pages()
    build_contributors()
    build_content_pages()
    build_features()
    build_themes()
    copy_feature_images()
    build_llms()
    # The same pages in every language with a catalog (i18n/site/<lang>.json), under /<lang>/.
    # MDM_SITE_ENGLISH_ONLY=1 (translate_site.py's own build): English pages only.
    only = ["none"] if os.environ.get("MDM_SITE_ENGLISH_ONLY") == "1" else None
    # MDM_SITE_PREVIEW=1: the English pages with their language picker, nothing translated (fast).
    available = sitei18n.localize(OUT, SITE, only, translated=os.environ.get("MDM_SITE_PREVIEW") != "1")
    finish(available)
    langs = len({c for v in available.values() for c in v})
    print(f"{len(PAGES)} pages in {langs} language(s) -> {OUT}")
    if "--serve" in sys.argv:
        import functools
        import http.server
        handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(OUT))
        print("http://127.0.0.1:8765/")
        http.server.ThreadingHTTPServer(("127.0.0.1", 8765), handler).serve_forever()


if __name__ == "__main__":
    main()
