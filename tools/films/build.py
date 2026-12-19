#!/usr/bin/env python3
"""The table of films anyone may share (crates/films/src/free.tsv): the Movies page's own list,
which works without a key and without a network.

    python tools/films/build.py --work DIR            # ask what DIR lacks, then write the table
    python tools/films/build.py --work DIR --offline  # write it from what DIR has

A film is in it when Wikidata (CC0) says it is in the public domain and it came out before 1978,
or when it was published under a licence that lets anyone share it, and the Internet Archive has
it as a film to play, with a torrent of its own. Nothing else is looked for, anywhere.

Both services are asked slowly, one question at a time, and every answer is kept in DIR.
"""

import argparse
import collections
import concurrent.futures
import csv
import datetime
import json
import pathlib
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[2]
TABLE = ROOT / "crates" / "films" / "src" / "free.tsv"
AGENT = {"User-Agent": "free-films-table/1.0"}

# Later films said to be in the public domain are mostly mistakes: in the United States a film
# from 1978 on is protected without any notice or renewal.
LAST_YEAR = 1977

FREE = "?f wdt:P724 ?ia ; wdt:P4947 ?tmdb ; wdt:P6216 wd:Q19652 ."
QUESTIONS = {
    "archive": f"SELECT DISTINCT ?f ?tmdb ?ia ?date ?len WHERE {{ {FREE} "
    "OPTIONAL { ?f wdt:P577 ?date } OPTIONAL { ?f wdt:P2047 ?len } }",
    "titles": f"SELECT DISTINCT ?f ?l WHERE {{ {FREE} "
    "?f rdfs:label ?l FILTER(LANG(?l)='en') }",
    "genres": f"SELECT DISTINCT ?f ?g WHERE {{ {FREE} "
    "?f wdt:P136 ?x . ?x rdfs:label ?g FILTER(LANG(?g)='en') }",
    "makers": f"SELECT DISTINCT ?f ?d WHERE {{ {FREE} "
    "?f wdt:P57 ?x . ?x rdfs:label ?d FILTER(LANG(?d)='en') }",
    "langs": f"SELECT DISTINCT ?f ?c WHERE {{ {FREE} "
    "?f wdt:P364 ?x . ?x wdt:P218 ?c }",
}

# Films their makers published for anyone to share: (TMDB id, Archive id, year, title, makers,
# genres, licence). Checked by hand against each film's own page.
OPEN = [
    ("45745", "Sintel", 2010, "Sintel", "Colin Levy", "animation,fantasy", "CC BY 3.0"),
    ("10378", "BigBuckBunny_124", 2008, "Big Buck Bunny", "Sacha Goedegebure", "animation,comedy", "CC BY 3.0"),
    ("133701", "Tears-of-Steel", 2012, "Tears of Steel", "Ian Hubert", "science fiction", "CC BY 3.0"),
    ("9761", "ElephantsDream", 2006, "Elephants Dream", "Bassam Kurdali", "animation,science fiction", "CC BY 3.0 US"),
]

# Wikidata's many names for a genre, as the page's few. One that is none of these isn't shown.
GENRES = [
    ("horror", "horror"),
    ("western", "western"),
    ("noir", "crime"),
    ("crime", "crime"),
    ("gangster", "crime"),
    ("detective", "mystery"),
    ("mystery", "mystery"),
    ("thriller", "thriller"),
    ("spy", "thriller"),
    ("science fiction", "science fiction"),
    ("fantasy", "fantasy"),
    ("comedy", "comedy"),
    ("slapstick", "comedy"),
    ("musical", "music"),
    ("music", "music"),
    ("romance", "romance"),
    ("romantic", "romance"),
    ("war ", "war"),
    ("propaganda", "war"),
    ("adventure", "adventure"),
    ("action", "action"),
    ("martial", "action"),
    ("animat", "animation"),
    ("documentary", "documentary"),
    ("newsreel", "documentary"),
    ("historical", "history"),
    ("biographical", "history"),
    ("sport", "sport"),
    ("children", "family"),
    ("family", "family"),
    ("drama", "drama"),
]

ITEM = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]*")
VIDEO = re.compile(r"\.(mp4|mkv|avi|ogv|mpe?g|m4v|mov|webm)$", re.I)


def ask(url, wait, tries=8):
    """`url`'s JSON, after `wait` seconds; a refusal waits longer each time."""
    for n in range(tries):
        time.sleep(wait * (n + 1))
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=AGENT), timeout=90) as r:
                return json.load(r)
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return None
            if e.code == 400:
                sys.exit(f"a question the server can't read: {url[:300]}")
            print(f"  {e.code}, asked again", file=sys.stderr)
        except (OSError, ValueError) as e:
            print(f"  {type(e).__name__}, asked again", file=sys.stderr)
    return None


def wikidata(work, offline):
    out = {}
    for name, question in QUESTIONS.items():
        at = work / f"{name}.json"
        if not at.exists():
            if offline:
                sys.exit(f"{at} isn't there")
            print(f"Wikidata: {name}")
            url = "https://query.wikidata.org/sparql?format=json&query=" + urllib.parse.quote(question)
            answer = ask(url, 75)
            if answer is None:
                sys.exit(f"Wikidata didn't answer ({name}): run it again later")
            at.write_text(json.dumps(answer["results"]["bindings"]), encoding="utf-8")
        rows = json.loads(at.read_text(encoding="utf-8"))
        out[name] = [{k: v["value"] for k, v in r.items()} for r in rows]
    return out


def archive_item(work, name, offline):
    """What the page needs of an item: its torrent, its films' sizes, how often it was had."""
    at = work / "items" / f"{re.sub(r'[^A-Za-z0-9._-]', '_', name)}.json"
    if not at.exists():
        if offline:
            return None
        v = ask("https://archive.org/metadata/" + urllib.parse.quote(name), 0.7, 4)
        kept = {}
        if v and not v.get("is_dark"):
            m = v.get("metadata", {})
            files = v.get("files", [])
            kept = {
                "type": m.get("mediatype"),
                "licence": m.get("licenseurl"),
                "torrent": any(f["name"] == f"{name}_archive.torrent" for f in files),
                "private": any(f.get("private") == "true" for f in files if VIDEO.search(f["name"])),
                "films": [
                    (f["name"], int(f.get("size", 0)), f.get("length"))
                    for f in files
                    if VIDEO.search(f["name"])
                ],
            }
        at.parent.mkdir(exist_ok=True)
        at.write_text(json.dumps(kept), encoding="utf-8")
    return json.loads(at.read_text(encoding="utf-8"))


def facts(work, names, offline):
    """What the Archive's search says of every item, some fifty at a time: whether it is there, a film
    with a torrent, and how often it was watched. Spares most of the questions about one item."""
    at = work / "facts.json"
    have = json.loads(at.read_text(encoding="utf-8")) if at.exists() else {}
    missing = [n for n in names if n not in have]
    for some in [] if offline else batches(missing):
        q = "identifier:(" + " OR ".join(f'"{n}"' for n in some) + ")"
        fields = ["identifier", "mediatype", "format", "downloads", "access-restricted-item"]
        v = ask(
            "https://archive.org/advancedsearch.php?"
            + urllib.parse.urlencode(
                [("q", q), *(("fl[]", f) for f in fields), ("rows", "100"), ("output", "json")]
            ),
            1.0,
        )
        if v is None:
            sys.exit("the Internet Archive didn't answer: run it again later")
        found = {d["identifier"]: d for d in v["response"]["docs"]}
        have.update({n: found.get(n, {}) for n in some})
        at.write_text(json.dumps(have), encoding="utf-8")
    return have


def batches(names):
    """`names` in questions the Archive still reads: it refuses one of some 2,000 letters."""
    some, long = [], 0
    for n in names:
        if some and (len(some) == 50 or long + len(n) > 1000):
            yield some
            some, long = [], 0
        some.append(n)
        long += len(n) + 6
    if some:
        yield some


def may_be_film(fact):
    """Whether an item is worth asking about: a film anyone may have, with its torrent."""
    formats = fact.get("format", [])
    formats = [formats] if isinstance(formats, str) else formats
    return (
        fact.get("mediatype") == "movies"
        and str(fact.get("access-restricted-item", "")).lower() != "true"
        and "Archive BitTorrent" in formats
    )


def seconds(length):
    """"5400.12" or "1:30:00"."""
    try:
        s = 0.0
        for part in str(length).split(":"):
            s = s * 60 + float(part)
        return s
    except ValueError:
        return 0.0


def playable(item, minutes):
    """Whether an item is the whole film: one video at least, about as long as the film."""
    if not item or item.get("type") != "movies" or not item["torrent"] or item["private"]:
        return False
    if not item["films"]:
        return False
    longest = max(seconds(length) for _, _, length in item["films"]) / 60
    return not (minutes and longest) or longest > minutes * 0.6


def genre_list(names):
    out = []
    for n in names:
        n = n.lower() + " "
        for word, kind in GENRES:
            if word in n:
                if kind not in out:
                    out.append(kind)
                break
    # "Drama" says little beside another.
    if len(out) > 1 and "drama" in out:
        out.remove("drama")
        out.append("drama")
    return out[:3]


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--work", type=pathlib.Path, required=True)
    p.add_argument("--offline", action="store_true")
    a = p.parse_args()
    a.work.mkdir(parents=True, exist_ok=True)
    w = wikidata(a.work, a.offline)

    films = {}
    for r in w["archive"]:
        f = films.setdefault(r["f"], {"tmdb": r["tmdb"], "ia": [], "years": set(), "len": []})
        # A path into an item, or a whole address: not an item's name.
        if ITEM.fullmatch(r["ia"]) and r["ia"] not in f["ia"]:
            f["ia"].append(r["ia"])
        if re.match(r"\d{4}-", r.get("date", "")):
            f["years"].add(int(r["date"][:4]))
        if "len" in r:
            f["len"].append(float(r["len"]))
    many = lambda name, field: {
        k: [r[field] for r in rows]
        for k, rows in group(w[name]).items()
    }
    titles, genres = many("titles", "l"), many("genres", "g")
    makers, langs = many("makers", "d"), many("langs", "c")

    rows, left = [], collections.Counter()
    wanted = []
    for k, f in sorted(films.items(), key=lambda x: int(x[1]["tmdb"])):
        if k not in titles or not f["years"]:
            left["no title or year"] += 1
        elif min(f["years"]) > LAST_YEAR:
            left["too new"] += 1
        else:
            wanted.append((k, f))
    said = facts(a.work, [n for _, f in wanted for n in f["ia"]] + [o[1] for o in OPEN], a.offline)
    for _, f in wanted:
        f["ia"] = [n for n in f["ia"] if may_be_film(said.get(n, {}))]
    # Three at a time: each answer takes the Archive seconds.
    each = [n for _, f in wanted for n in f["ia"]]
    with concurrent.futures.ThreadPoolExecutor(3) as some:
        for n, _ in enumerate(some.map(lambda x: archive_item(a.work, x, a.offline), each)):
            if n % 100 == 0:
                print(f"{n} of {len(each)}", flush=True)
    for k, f in wanted:
        year = min(f["years"])
        minutes = round(min(f["len"])) if f["len"] else 0
        best = None
        for name in f["ia"]:
            item = archive_item(a.work, name, a.offline)
            if playable(item, minutes):
                size = max(s for _, s, _ in item["films"])
                if best is None or size > best[1]:
                    best = (name, size, item)
        if best is None:
            left["no film at the Archive"] += 1
            continue
        if not minutes:
            minutes = round(max(seconds(x[2]) for x in best[2]["films"]) / 60)
        rows.append(
            (f["tmdb"], best[0], year, minutes, titles[k][0], ", ".join(makers.get(k, [])[:2]),
             ",".join(genre_list(genres.get(k, []))), "".join(langs.get(k, [])[:1]), "")
        )
    for tmdb, name, year, title, by, kinds, licence in OPEN:
        item = archive_item(a.work, name, a.offline)
        if not playable(item, 0):
            sys.exit(f"{name}: not a film at the Archive now")
        minutes = round(max(seconds(x[2]) for x in item["films"]) / 60)
        rows = [r for r in rows if r[0] != tmdb]
        rows.append((tmdb, name, year, minutes, title, by, kinds, "en", licence))

    # How often each was watched, as a power of two: the page's order.
    rank = {n: int(v.get("downloads", 0)).bit_length() for n, v in said.items()}
    rows = sorted((r + (rank.get(r[1], 0),) for r in rows), key=lambda r: int(r[0]))
    with TABLE.open("w", encoding="utf-8", newline="\n") as out:
        out.write(f"# Films anyone may share, {datetime.date.today()}. Written by tools/films/build.py.\n")
        out.write("# Facts from Wikidata (CC0); each film at https://archive.org/details/<id>.\n")
        csv.writer(out, delimiter="\t", lineterminator="\n", quoting=csv.QUOTE_NONE, escapechar="\\").writerows(rows)
    print(f"{len(rows)} films; left out: {dict(left)}")


def group(rows):
    out = collections.defaultdict(list)
    for r in rows:
        out[r["f"]].append(r)
    return out


if __name__ == "__main__":
    main()
