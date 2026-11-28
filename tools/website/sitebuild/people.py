"""The people who made DDM possible (tools/contributors.py), read once per build: the home
page's row of photos, each release's thanks on the News page, /contributors.html."""

from __future__ import annotations

import sys

import contributors  # tools/contributors.py: the people the site thanks

from .config import REPO, NAME, TODAY
from .frame import esc, crumbs_ld, write, page_head


# The people who made DDM possible (tools/contributors.py), read once per build: everyone, and the
# releases for each one's own. None when GitHub can't be read: the home page then leaves its
# section out, /contributors.html says so, and the News page thanks nobody (with a warning).
CREW: list[dict] | None = None
CREW_RELEASES: list[dict] | None = None


def load_crew() -> None:
    global CREW, CREW_RELEASES
    CREW = contributors.everyone()
    CREW_RELEASES = contributors.releases() if CREW is not None else None
    if CREW is None:
        print("warning: the contributors couldn't be read from GitHub; the site is built without "
              "them (set GITHUB_TOKEN if the rate limit ran out)", file=sys.stderr)


def face(p: dict, size: int) -> str:
    """One contributor's round photo, linked to their GitHub profile; the login is the link's
    name, shown over the photo on hover and focus (never translated)."""
    return (f'<li translate="no"><a class="face" href="{esc(p["profile"])}"><img src="{esc(contributors.avatar(p["avatar"], size * 2))}" '
            f'width="{size}" height="{size}" alt="" loading="lazy" decoding="async">'
            f'<span class="face-name">{esc(p["login"])}</span></a></li>')


def faces(people: list[dict], size: int = 56) -> str:
    """Round photos of `people` (a release on the News page), row under row."""
    return f'<ul class="faces" style="--face: {size}px" role="list">{"".join(face(p, size) for p in people)}</ul>'


def people_count(n: int) -> str:
    """"26 people", the number kept out of the text to translate (one text for every count)."""
    return f'<span translate="no">{n}</span> {"person" if n == 1 else "people"}'


# How many photos the home page's row shows, by the screen's width (styles.css .pile, the same
# breakpoints): (from this width up, photos). The rest are "+N", which opens /contributors.html.
PILE_TIERS = [(0, 7), (561, 11), (1200, 15)]


def crew_pile() -> str:
    """The home page's end credits: everyone on GitHub who helped, a row of round photos and
    "+N" for the ones the row has no room for, under "With thanks to"."""
    if not CREW:
        return ""
    n = len(CREW)
    shown = max(cap for _, cap in PILE_TIERS)
    # "+N" for each width where the row is full: its count there, and only there.
    more = "".join(f'<span class="pile-n pile-n-{cap}">+{n - cap}</span>' for _, cap in PILE_TIERS if n > cap)
    more_li = (f'<li class="pile-more"><a href="/contributors.html"><span translate="no" dir="ltr">{more}</span> '
               f'<span class="sr-only">Everyone who helped</span></a></li>' if more else "")
    full = " ".join(f"pile-full-{cap}" for _, cap in PILE_TIERS if n > cap)
    return f"""<div class="thanks">
          <h3 class="thanks-title" id="crew-title">With thanks to</h3>
          <ul class="faces pile {full}" style="--face: 44px" role="list" aria-labelledby="crew-title">{"".join(face(p, 44) for p in CREW[:shown])}{more_li}</ul>
          <p class="thanks-fine">{people_count(n)} who sent code, reported a problem or joined a conversation on GitHub. <a href="/contributors.html">See everyone</a></p>
        </div>"""



def release_thanks(ver: str) -> str:
    """A release's closing thanks: everyone active on GitHub between the release before it and
    this one (tools/contributors.py window()), as round photos. Empty for a release GitHub doesn't
    list, or one nobody but the maintainer worked on."""
    if CREW is None or not CREW_RELEASES:
        return ""
    rel = next((r for r in CREW_RELEASES if contributors.vparts(r["version"]) == contributors.vparts(ver)), None)
    people = contributors.for_release(rel["tag"], CREW_RELEASES) if rel else None
    if not people:
        return ""
    before = [r["version"] for r in CREW_RELEASES if contributors.vparts(r["version"]) < contributors.vparts(ver)]
    since = (f'<p class="fine">Everyone who sent a pull request, opened an issue or commented on GitHub '
             f'since version <span translate="no">{esc(max(before, key=contributors.vparts))}</span>.</p>' if before else "")
    return f"""<div class="release-thanks">
          <h3>With thanks to</h3>
          {faces(people, 40)}
          {since}
        </div>"""


def build_contributors() -> None:
    """/contributors.html: everyone the home page thanks, in their groups, with what they did."""
    path = "/contributors.html"
    trail = [("Home", "/"), ("Contributors", path)]
    groups = [("pr", "Pull requests"), ("issue", "Issues"), ("comment", "Comments")]
    words = {"prs": ("pull request", "pull requests"), "issues": ("issue", "issues"), "comments": ("comment", "comments")}
    sheets = []
    for key, name in groups:
        people = [p for p in CREW or [] if p["group"] == key]
        if not people:
            continue
        rows = []
        for p in people:
            counts = "".join(
                f'<li><b translate="no">{p[k]}</b> {w[0] if p[k] == 1 else w[1]}</li>'
                for k, w in words.items() if p[k])
            # The login in a block of its own marked translate="no": an inline one alone in its
            # block would still go to the translators (sitei18n unwraps a lone element).
            # The photo links there too, for the pointer only (the login is the link to tab to).
            rows.append(f'<li><a class="roster-pic" href="{esc(p["profile"])}" tabindex="-1" aria-hidden="true"><img src="{esc(contributors.avatar(p["avatar"], 96))}" '
                        f'width="48" height="48" alt="" loading="lazy" decoding="async"></a>'
                        f'<p class="roster-who" translate="no"><a href="{esc(p["profile"])}">{esc(p["login"])}</a></p>'
                        f'<ul class="roster-counts" role="list">{counts}</ul></li>')
        sheets.append(f"""<section class="sheet sheet-labelled roster-sheet" aria-labelledby="crew-{key}">
        <h2 class="sheet-band" id="crew-{key}"><b>{name}</b><span>{people_count(len(people))}</span></h2>
        <ul class="roster" role="list">{"".join(rows)}</ul>
      </section>""")
    if CREW is None:
        body = f"""<div class="page-body prose">
        <p>The list couldn't be read from GitHub when this page was built. Everyone is on GitHub meanwhile, in the project's <a href="{REPO}/pulls?q=is%3Apr">pull requests</a> and <a href="{REPO}/issues?q=is%3Aissue">issues</a>.</p>
      </div>"""
    else:
        body = "\n      ".join(sheets)
    lede = ("Everyone who sent code, opened an issue or joined a conversation on GitHub. DDM is better "
            "for each of them.")
    fine = (f"From GitHub's public record, <time datetime=\"{TODAY}\" translate=\"no\">{TODAY}</time>: people with pull requests "
            "first, then those who opened issues, then those who commented, each once. The maintainer and "
            "automated accounts aren't counted.")
    write(path, f"The people behind {NAME}",
          f"The people who made {NAME} possible: everyone who sent a pull request, opened an issue or joined a conversation on GitHub.",
          f"""{page_head("The people behind DDM", lede, trail, fine)}
    <div class="wrap crew-page">
      {body}
      <p class="crew-join"><a class="btn btn-line" href="/contributing.html">Join in: how to contribute</a></p>
    </div>""", jsonld=[crumbs_ld(trail)], priority="0.5")
