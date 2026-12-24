"""Machine-translate the website (every page build.py makes, the help pages included) into the
languages of sitei18n.LANGS, through the Claude API (Claude Haiku 5.5, as the app's catalogs).

    python tools/website/translate_site.py --status              # what each language still lacks
    python tools/website/translate_site.py --langs es --dry-run  # what would be sent, and its cost
    python tools/website/translate_site.py --langs es,fr         # translate what they lack
    python tools/website/translate_site.py --all                 # every language

Progressive and resumable: the English site is built first (target/site), split into segments
(sitei18n), and only the segments a language's catalog (i18n/site/<lang>.json) lacks are sent.
The catalog is saved after every batch, so a run that stops (a failure, the budget, Ctrl+C) is
simply run again: it sends what is still missing, the failures included, and nothing else.

Every answer is checked here in plain code before it is kept: the placeholders (links, bold,
icons, code) exactly as given and properly paired, the names kept, the language's own script,
no Arabic tashkeel or bidi marks, no line breaks, a sane length. An item that fails goes back once
with the reason; one that fails twice stays English on the page (sitei18n falls back) and is
listed in target/site-i18n/<lang>.failures.json. Each run's spending is appended to
target/site-i18n/runs.jsonl.

The key: ANTHROPIC_API_KEY, else %USERPROFILE%\\.mdm-dev\\anthropic.key (never in the repo;
tools/i18n/claude.py). Without one, --export DIR writes each language's missing texts (DIR/<code>.json: the rules a model
gets and the batches) for translators working outside the API, and --import DIR reads their
answers (DIR/out/<code>.out.json: {batch id: {item id: text}}) through the same clean-up and checks.
Needs: pip install markdown babel anthropic (the English build, tools/i18n/translate.py's helpers).
"""
from __future__ import annotations

import argparse
import datetime
import json
import os
import re
import subprocess
import sys
import threading
import time
import unicodedata
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(ROOT / "tools" / "i18n"))
import sitei18n as si  # noqa: E402
import translate as tr  # noqa: E402  (the app catalogs' tool: API call, checks, language data)
import lingo  # noqa: E402  (each language's termbase and style guide, shared with the app)

OUT = ROOT / "target" / "site"
LOG = ROOT / "target" / "site-i18n"
MODEL = tr.MODEL
BATCH_ITEMS = 30
BATCH_WORDS = 1400
# Names that stay as they are (the app's list, and the site's own).
KEEP = sorted(set(tr.KEEP + ["macOS", "Linux", "Rust", "YouTube", "Vimeo", "Tonec", "Ahmed Nefzaoui",
                             "Statcounter", "OpenRouter", "Gemini", "Homebrew", "AppImage", "Flatpak",
                             "Chromium", "Vivaldi", "Safari", "MCP", "GPL",
                             # The other download managers idm-alternative.html compares.
                             "Free Download Manager", "AB Download Manager", "Motrix",
                             "Neat Download Manager", "Prism", "JDownloader 2", "JDownloader",
                             "Xtreme Download Manager", "Gopeed", "DOWNitUP", "PyIDM", "aria2",
                             "Hugging Face"]), key=len, reverse=True)
# Kept names a language writes in its own script instead (the maintainer's spelling of his name).
OWN_SPELLING = {
    "ar": {"Ahmed Nefzaoui": "أحمد نفزاوي"},
    "fa": {"Ahmed Nefzaoui": "احمد نفزاوی"},
    "bn": {"Ahmed Nefzaoui": "আহমেদ নেফজাউই"},
}
# The spellings the model falls back to in these scripts, whatever it is told (ویندوز for Windows):
# written back as the name the page uses everywhere else before the answer is checked.
RESPELL = {
    "ar": {r"[أا]حمد\s+(?:ال)?نفزاو[يی]": "أحمد نفزاوي", "ويندوز": "Windows", "لينكس": "Linux",
           r"[جغ]يت\s?هاب": "GitHub", "يوتيوب": "YouTube"},
    "fa": {r"[أا]حمد\s+(?:ال)?نفزاو[يی]": "احمد نفزاوی", "ویندوز": "Windows", "لینوکس": "Linux",
           r"گیت(?:\u200c|\s)?هاب": "GitHub", "یوتیوب": "YouTube",
           r"ویوال(?:دی|دي)": "Vivaldi", r"فایرفا(?:کس|كس)": "Firefox",
           r"\bکروم\b": "Chrome", r"\bبریو\b": "Brave", r"\bاپرا\b": "Opera",
           r"\b(?:اج|اِج|ادج|ایج)\b": "Edge"},
    "bn": {r"আহমেদ\s+নেফজা[উও]ই": "আহমেদ নেফজাউই", "উইন্ডোজ": "Windows", "লিনাক্স": "Linux",
           "গিটহাব": "GitHub", "ইউটিউব": "YouTube", "ক্রোম": "Chrome"},
}
# Bengali's vowel signs are no \w, so its letters are its block; Arabic script's are \w (its comma isn't).
BENGALI_LETTER = "\u0980-\u09FF"
# A Bengali ending after a Latin name starts with a hyphen and a full vowel: GitHub-এ, Windows-কে.
BENGALI_VOWEL = dict(zip("\u09be\u09bf\u09c0\u09c1\u09c2\u09c7\u09c8\u09cb\u09cc",
                         "\u0986\u0987\u0988\u0989\u098a\u098f\u0990\u0993\u0994"))


def respell(code: str, src: str, text: str) -> str:
    """`text` with the RESPELL spellings of names `src` uses written as the page writes them."""
    for pattern, name in RESPELL.get(code, {}).items():
        if name.isascii() and name not in src:
            continue
        if code == "bn":
            def ending(m, name=name):
                rest = m.group(1)
                if rest and name.isascii():
                    return name + "-" + BENGALI_VOWEL.get(rest[0], rest[0]) + rest[1:]
                return name + rest
            text = re.sub(f"(?<![{BENGALI_LETTER}])(?:{pattern})([{BENGALI_LETTER}]*)", ending, text)
        else:
            # Only a whole word: a name with a prefix joined to it (بويندوز) is left to the checks.
            text = re.sub(rf"(?<!\w)(?:{pattern})(?!\w)", name, text)
    return text


def latin_digits(text: str) -> str:
    """Persian, Bengali and other native digits as 0-9, as the app writes them (rule 4)."""
    return "".join(str(unicodedata.digit(c)) if unicodedata.category(c) == "Nd" and not c.isascii()
                   else c for c in text)


# Claude's, $ per million tokens: for --dry-run's estimate (its thinking counted in the output).
PRICE_IN, PRICE_OUT = tr.claude.PRICES.get(MODEL, tr.claude.PRICES["claude-opus-5-5"])[:2]

RULES = """You translate the website of Dannex Download Manager (DDM) from English into {english}
({native}, language code {code}). DDM is a free, open-source download manager for Windows (macOS
and Linux builds are experimental). It looks and works like Internet Download Manager (IDM), the
paid download manager many people know, but it is a separate program, written from scratch.

The readers are ordinary computer users who want faster, safer downloads, and people looking for
an IDM alternative. Many are not technical.

How to write:
- Simple words, short sentences, direct and to the point, as a careful native writer would put it
  for this audience. Natural {english}, not word for word.
- Keep the meaning and every fact exactly: add nothing, leave nothing out, no marketing extras.
- The neutral, polite register usual for software websites in this language. {variant}
- A heading or page title stays short. A button or link label stays short.

Input: a JSON object. "page" is the page's title; "ui" lists names of DDM's own menus, buttons,
windows and settings with their translation in DDM itself; "terms" gives this language's settled
translation of terms the texts contain (use them); "items" are the texts. Each item has
"id", "text" (what you translate), "where" it appears (heading, paragraph, button, list item, table
cell, page title, page description for search results, image description, ...) and "section" (the
heading above it). "page", "where" and "section" are context only.

Output: one JSON object mapping every item's "id" to its translation (a string). Nothing else.

Rules:
1. Tags like <g1>...</g1> wrap words (a link, bold text); <x1/> stands for something kept as it is
   (an icon, a line break, code, a key). Keep every tag exactly once, unchanged, with the pairs
   around the words that match the English ones. Move them where your sentence needs them. Never
   translate, drop or add a tag.
2. Keep these names exactly as written: {keep}. Keep file names, extensions, web addresses,
   code, command-line options, version numbers, sizes and units (MB, GB, KB/sec), keyboard keys
   (Ctrl, Alt, Shift, Enter, Delete, F2...) and arrows (→).{spell}
3. When a text names a part of DDM (a menu, a button, a window, a setting; often in bold or joined
   with →), use DDM's own translation from "ui" when it is there.
4. Numbers in Latin digits 0-9. HTML entities like &amp; and &lt; stay as they are.
5. IDM and Internet Download Manager belong to another company (Tonec). Never suggest DDM is IDM
   or made by its makers.
6. No line breaks, notes, explanations or quotes around the translation.
"""


# ---- The English site's segments -------------------------------------------------------------------

# Whether the English site was built without what GitHub gives it (the contributors): their texts
# are then on no page though they are still used, so no catalog drops a row.
PARTIAL = False


def build_english() -> None:
    global PARTIAL
    env = dict(os.environ, MDM_SITE_NO_STATS="1")
    # Only English: the catalogs being translated mustn't decide what the English pages are.
    env["MDM_SITE_ENGLISH_ONLY"] = "1"
    built = subprocess.run([sys.executable, str(HERE / "build.py")], env=env, encoding="utf-8",
                           errors="replace", stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    sys.stderr.write(built.stderr)
    built.check_returncode()
    PARTIAL = "couldn't be read from GitHub" in built.stderr


HEADINGS = {"page heading", "section heading", "heading"}


def collect() -> dict[str, dict]:
    """Every segment of every translatable English page, once, with its context: key ->
    {"seg", "page", "section", "where", "pages"}."""
    out: dict[str, dict] = {}
    for path in si.site_pages(OUT):
        if not si.translatable(path):
            continue
        doc = si.file_of(OUT, path).read_text("utf-8")
        m = re.search(r"<title>(.*?)</title>", doc, re.S)
        title = si.html.unescape(m.group(1)).strip() if m else path
        section = ""
        for seg in si.page_segments(doc):
            if seg.where in HEADINGS:
                section = re.sub(r"</?[gx]\d+/?>", "", seg.text)
            row = out.setdefault(seg.key, {"seg": seg, "page": title, "section": section,
                                           "where": seg.where, "pages": 0})
            row["pages"] += 1
    for s in si.CHROME:
        seg = si.ui_segment(s)
        out.setdefault(seg.key, {"seg": seg, "page": "every page", "section": "",
                                 "where": "the site's own words (language menu, notes)", "pages": 1})
    for s in si.js_strings():
        seg = si.js_segment(s)
        out.setdefault(seg.key, {"seg": seg, "page": "every page", "section": "",
                                 "where": "text shown by the page's script (a label, a state)", "pages": 1})
    return out


# ---- Checks ----------------------------------------------------------------------------------------

PH = re.compile(r"</?[gx]\d+/?>")


def why_not(code: str, row: dict, text) -> str | None:
    """Why `text` can't be kept as the translation of `row`, or None."""
    seg = row["seg"]
    src = seg.text
    if not isinstance(text, str) or not text.strip():
        return "the translation is empty"
    if "\n" in text:
        return "no line breaks"
    if tr.BIDI.search(text):
        return "no invisible or direction marks"
    if code in ("ar", "fa") and tr.TASHKEEL.search(text):
        return "no tashkeel (harakat)"
    bad = si.check_marks(seg, text)
    if bad:
        return bad
    if sorted(re.findall(r"\{\w+\}", src)) != sorted(re.findall(r"\{\w+\}", text)):
        return "keep every {name} slot exactly as written: " + " ".join(sorted(set(re.findall(r"\{\w+\}", src))))
    for name in KEEP:
        written = OWN_SPELLING.get(code, {}).get(name, name)
        # A language that declines names may add an ending ("Ahmeda Nefzaoui", "na GitHubie"); one
        # without spaces sets a name straight after its own letters ("オープンソースのIDM代替"),
        # so only a Latin letter or digit before it makes it part of another word.
        kept = len(re.findall(r"(?<![0-9A-Za-zÀ-ɏ])" + r"\w*\s+".join(map(re.escape, written.split())), text))
        # Counted in the English the same way: "IP" inside "ZIP" isn't the name, nor "Metal" inside
        # "Metalink", nor "Windows you ask for" the system's.
        in_src = len(re.findall(r"(?<![0-9A-Za-zÀ-ɏ])" + re.escape(name) + r"(?![0-9A-Za-z])",
                                tr.NOT_NAMES.sub("", src)))
        # A long text says the name again and again; a translation may say "it" one time in three.
        if in_src - in_src // 3 > kept and not any(
                name in k and k != name and k in src for k in KEEP):
            return f'write the name "{name}" exactly as "{written}"'
    words = PH.sub(" ", src)
    for name in KEEP:
        words = words.replace(name, " ")
    # Plain words only: not file names, addresses, options or other names (capitalized).
    words = re.sub(r"\S*\w[./\\_=@]\w\S*|(?<!\w)--?\w[\w-]*", " ", words)
    words = re.sub(r"(?<!\w)\.\w+|\w+(?:-\w+)+", " ", words)
    letters = [w for w in re.findall(r"[^\W\d_]{3,}", words) if w.islower() and len(w) <= 15]
    script = tr.SCRIPT.get(code)
    if script and len(letters) >= 2 and not tr.has_script(PH.sub("", text), script):
        return f"write it in {next(l[4] for l in si.LANGS if l[0] == code)} script"
    if strange := tr.foreign(code, src, PH.sub(" ", text)):
        return "letters of another language's script: " + " ".join(strange[:3])
    plain_src, plain_tr = PH.sub("", src), PH.sub("", text)
    if len(plain_src) > 25:
        ratio = len(plain_tr) / len(plain_src)
        # Chinese, Japanese and Korean say it in far fewer characters.
        low = 0.1 if code in ("zh-hans", "ja", "ko") else 0.25
        if not low <= ratio <= 4.0:
            return "the translation's length doesn't match the English (something added or missing)"
        if plain_tr.strip() == plain_src.strip() and len(letters) >= 3:
            return "it is still in English"
    return None


# ---- The run -----------------------------------------------------------------------------------------

def ui_terms(code: str) -> list[tuple[str, str]]:
    """DDM's own interface texts in `code` (its app catalog), menu marks and dots dropped, the
    longest first: the "ui" list a batch gets the ones it mentions from."""
    terms = {}
    for (context, source), (text, _machine) in tr.read_catalog(code).items():
        if context in ("unit", "key", "@plural") or not text or "{" in source:
            continue
        # A sentence ("Added." in the log) is no name, and coming first it hid the column's
        # ("Added": Japanese got 追加されました。, "has been added.", for the column's 追加日時).
        if source.endswith(".") and not source.endswith("..."):
            continue
        s = source.replace("&", "").rstrip(".").strip()
        # Without the menu's access letter: "帮助(&H)" is "帮助" on a web page.
        t = re.sub(r"\s*\(&?[A-Za-z0-9]\)", "", text).replace("&", "").rstrip(".").strip()
        # Interface names are capitalized ("Finished", "Delete"); an app phrase like "in the list"
        # is no name, and offering it gets plain words bolded as if they were one.
        if 3 <= len(s) <= 60 and s[:1].isupper() and s not in terms:
            terms[s] = t
    return sorted(terms.items(), key=lambda kv: -len(kv[0]))


def batches(rows: list[dict]) -> list[list[dict]]:
    """Rows grouped by page (context stays together), cut by items and words."""
    by_page: dict[str, list[dict]] = {}
    for r in rows:
        by_page.setdefault(r["page"], []).append(r)
    out, cur, words = [], [], 0
    for page_rows in by_page.values():
        for r in page_rows:
            n = len(r["seg"].text.split())
            if cur and (len(cur) >= BATCH_ITEMS or words + n > BATCH_WORDS or cur[0]["page"] != r["page"]):
                out.append(cur)
                cur, words = [], 0
            cur.append(r)
            words += n
    if cur:
        out.append(cur)
    return out


def payload(batch: list[dict], terms: list[tuple[str, str]], reasons: dict[str, str] | None = None,
            code: str | None = None) -> dict:
    text = " ".join(r["seg"].text for r in batch)
    ui = {}
    for s, t in terms:
        if len(ui) >= 40:
            break
        if re.search(r"(?<!\w)" + re.escape(s) + r"(?!\w)", text):
            ui[s] = t
    items = []
    for i, r in enumerate(batch):
        it = {"id": str(i), "text": r["seg"].text, "where": r["where"]}
        if r["section"]:
            it["section"] = r["section"]
        if reasons and r["seg"].key in reasons:
            it["problem"] = "Your last translation was refused: " + reasons[r["seg"].key] + ". Fix that."
        items.append(it)
    out = {"page": batch[0]["page"], "ui": ui, "items": items}
    if code:
        found = lingo.matching_terms(code, text)
        if found:
            out["terms"] = found
    return out


def translated(code: str, cat: si.Catalog, r: dict) -> str | None:
    """The catalog's translation of row `r`; None too for one with a word in another language's
    script (taken before that was checked): it is asked for again."""
    text = cat.get(r["seg"])
    if text is not None and tr.foreign(code, r["seg"].text, PH.sub(" ", text)):
        return None
    return text


def run_language(code: str, rows: dict[str, dict], key: str, spend: tr.Spend, workers: int,
                 dry: bool) -> dict:
    lang = next(l for l in si.LANGS if l[0] == code)
    cat = si.Catalog(code)
    missing = [r for r in rows.values() if translated(code, cat, r) is None]
    words = sum(len(r["seg"].text.split()) for r in missing)
    if dry or not missing:
        return {"code": code, "missing": len(missing), "words": words}
    meta = next((l for l in tr.languages() if l["code"] == code), {"english": lang[4], "native": lang[3]})
    system = RULES.format(english=meta["english"], native=meta["native"], code=code,
                          keep=", ".join(n for n in KEEP if n not in OWN_SPELLING.get(code, {})),
                          spell="".join(f' Write "{n}" as "{s}".' for n, s in OWN_SPELLING.get(code, {}).items()),
                          variant=tr.VARIANTS.get(code, "Use the standard written form of this language."))
    system += tr.style_section({"code": code, "english": meta["english"]})
    terms = ui_terms(code)
    lock = threading.Lock()
    failures: dict[str, dict] = {}
    done = [0]

    def attempt(batch, reasons=None):
        out = tr.call(key, MODEL, system, payload(batch, terms, reasons, code), spend)
        ok, bad = [], []
        for i, r in enumerate(batch):
            text = out.get(str(i))
            if isinstance(text, str):
                text = respell(code, r["seg"].text, latin_digits(tr.clean(code, text.strip())))
                # Tags in the answer to a text that had none (bold put round a menu name): dropped.
                if not PH.search(r["seg"].text):
                    text = re.sub(r"\s{2,}", " ", PH.sub("", text)).strip()
            why = why_not(code, r, text)
            (bad if why else ok).append((r, text if not why else why))
        return ok, bad

    def job(batch):
        if spend.over():
            return
        try:
            ok, bad = attempt(batch)
            if bad:
                again = [r for r, _ in bad]
                ok2, bad2 = attempt(again, {r["seg"].key: why for r, why in bad})
                ok += ok2
                bad = bad2
        except Exception as e:  # noqa: BLE001 — the batch is retried by the next run
            ok, bad = [], [(r, f"request failed: {e}") for r in batch]
        with lock:
            for r, text in ok:
                cat.put(r["seg"], text)
                failures.pop(r["seg"].key, None)
            for r, why in bad:
                failures[r["seg"].key] = {"source": r["seg"].text, "page": r["page"], "why": why}
            done[0] += len(ok)
            cat.save()

    todo = batches(missing)
    with ThreadPoolExecutor(max_workers=workers) as pool:
        for f in as_completed([pool.submit(job, b) for b in todo]):
            f.result()
    # Rows no page uses any more (a sentence that changed) are dropped once the run is through.
    if not spend.over() and not PARTIAL:
        cat.save(keep=set().union(*(cat.keys_of(r["seg"]) for r in rows.values())))
    LOG.mkdir(parents=True, exist_ok=True)
    (LOG / f"{code}.failures.json").write_text(json.dumps(failures, ensure_ascii=False, indent=1), "utf-8")
    return {"code": code, "missing": len(missing), "translated": done[0], "failed": len(failures)}


SITE_REVIEW = """You are now the native reviewer of these translations, before they ship. Each item
also has its "draft". Fix every draft a careful native reviewer would change: a wrong meaning, wrong
grammar or agreement, an unnatural or word-for-word sentence, the wrong register, a term that isn't
the settled one in "terms" or DDM's own name in "ui". Keep a draft that is already right exactly as
it is: never rewrite for taste. Every rule above still holds (tags, names, numbers).

Output one JSON object mapping every item's "id" to its final text (a string). Nothing else.
"""


def rereview_language(code: str, rows: dict[str, dict], key: str, spend: tr.Spend, workers: int) -> dict:
    """Every translation the site's catalog has, reviewed in place (a reviewer proposes, the arbiter
    accepts only clear fixes): the cheap pass that brings old machine text up to the style guide."""
    lang = next(l for l in si.LANGS if l[0] == code)
    cat = si.Catalog(code)
    meta = next((l for l in tr.languages() if l["code"] == code), {"english": lang[4], "native": lang[3]})
    system = RULES.format(english=meta["english"], native=meta["native"], code=code,
                          keep=", ".join(n for n in KEEP if n not in OWN_SPELLING.get(code, {})),
                          spell="".join(f' Write "{n}" as "{s}".' for n, s in OWN_SPELLING.get(code, {}).items()),
                          variant=tr.VARIANTS.get(code, "Use the standard written form of this language."))
    system += tr.style_section({"code": code, "english": meta["english"]}) + "\n" + SITE_REVIEW
    arbiter = tr.ARBITER.format(english=meta["english"], native=meta["native"])
    terms = ui_terms(code)
    have = [r for r in rows.values() if cat.get(r["seg"]) is not None]
    lock = threading.Lock()
    changed = [0]

    def job(batch):
        if spend.over():
            return
        body = payload(batch, terms, None, code)
        for i, r in enumerate(batch):
            body["items"][i]["draft"] = cat.get(r["seg"])
        try:
            out = tr.call(key, tr.REVIEW_MODEL, system, body, spend, max_tokens=32000,
                          reasoning={"effort": "low"})
        except Exception as e:  # noqa: BLE001 — the drafts stay
            print(f"{code}: review failed: {e}")
            return
        proposed = {}
        for i, r in enumerate(batch):
            text = out.get(str(i))
            if not isinstance(text, str):
                continue
            text = respell(code, r["seg"].text, latin_digits(tr.clean(code, text.strip())))
            if not PH.search(r["seg"].text):
                text = re.sub(r"\s{2,}", " ", PH.sub("", text)).strip()
            if text != cat.get(r["seg"]) and not why_not(code, r, text):
                proposed[i] = text
        if proposed and tr.ARBITER_MODEL:
            items = [{"id": str(i), "english": batch[i]["seg"].text, "where": batch[i]["where"],
                      "current": cat.get(batch[i]["seg"]), "proposed": t} for i, t in proposed.items()]
            try:
                verdict = tr.call(key, tr.ARBITER_MODEL, arbiter, {"rows": items}, spend, max_tokens=8192)
            except Exception as e:  # noqa: BLE001
                print(f"{code}: arbiter failed, changes dropped: {e}")
                verdict = {}
            proposed = {i: t for i, t in proposed.items() if verdict.get(str(i)) == "proposed"}
        with lock:
            for i, t in proposed.items():
                cat.put(batch[i]["seg"], t)
            changed[0] += len(proposed)
            cat.save()

    with ThreadPoolExecutor(max_workers=workers) as pool:
        for f in as_completed([pool.submit(job, b) for b in batches(have)]):
            f.result()
    return {"code": code, "reviewed": len(have), "changed": changed[0]}


def status(rows: dict[str, dict], codes: list[str]) -> None:
    total = len(rows)
    print(f"{total} texts on the site ({sum(len(r['seg'].text.split()) for r in rows.values())} words)")
    for code in codes:
        cat = si.Catalog(code)
        have = sum(1 for r in rows.values() if translated(code, cat, r) is not None)
        fail_file = LOG / f"{code}.failures.json"
        failed = len(json.loads(fail_file.read_text("utf-8"))) if fail_file.exists() else 0
        print(f"  {code:8} {have:5}/{total} done ({100 * have / total:5.1f}%), {total - have} missing"
              + (f", {failed} failed last run" if failed else ""))


def system_for(code: str) -> str:
    """The rules a batch of `code` is sent with (run_language's)."""
    lang = next(l for l in si.LANGS if l[0] == code)
    meta = next((l for l in tr.languages() if l["code"] == code), {"english": lang[4], "native": lang[3]})
    system = RULES.format(english=meta["english"], native=meta["native"], code=code,
                          keep=", ".join(n for n in KEEP if n not in OWN_SPELLING.get(code, {})),
                          spell="".join(f' Write "{n}" as "{s}".' for n, s in OWN_SPELLING.get(code, {}).items()),
                          variant=tr.VARIANTS.get(code, "Use the standard written form of this language."))
    return system + tr.style_section({"code": code, "english": meta["english"]})


def export_languages(codes: list[str], rows: dict[str, dict], out: Path) -> None:
    """--export: DIR/<code>.json per language that lacks texts, what a model would get."""
    out.mkdir(parents=True, exist_ok=True)
    for code in codes:
        cat = si.Catalog(code)
        todo = batches([r for r in rows.values() if translated(code, cat, r) is None])
        if not todo:
            continue
        terms = ui_terms(code)
        doc = {"code": code, "system": system_for(code),
               "output": "DIR/out/<code>.out.json: {batch id: {item id: translation}}",
               "batches": [{"bid": str(i), "request": payload(b, terms, None, code),
                            "keys": [r["seg"].key for r in b]} for i, b in enumerate(todo)]}
        (out / f"{code}.json").write_text(json.dumps(doc, ensure_ascii=False, indent=1), "utf-8")
        print(f"  {code}: {sum(map(len, todo))} texts in {len(todo)} batches")


def import_languages(codes: list[str], rows: dict[str, dict], d: Path) -> None:
    """--import: each DIR/out/<code>.out.json's answers cleaned and checked as a model's are;
    what passes kept, what doesn't listed in DIR/out/<code>.refused.json."""
    for code in codes:
        src_path, ans_path = d / f"{code}.json", d / "out" / f"{code}.out.json"
        if not (src_path.exists() and ans_path.exists()):
            continue
        src = json.loads(src_path.read_text("utf-8"))
        answers = json.loads(ans_path.read_text("utf-8"))
        cat = si.Catalog(code)
        kept, refused = 0, []
        for b in src["batches"]:
            got = answers.get(b["bid"], {})
            for i, key in enumerate(b["keys"]):
                r = rows.get(key)
                if r is None:
                    continue
                text = got.get(str(i))
                if isinstance(text, str):
                    text = respell(code, r["seg"].text, latin_digits(tr.clean(code, text.strip())))
                    if not PH.search(r["seg"].text):
                        text = re.sub(r"\s{2,}", " ", PH.sub("", text)).strip()
                why = why_not(code, r, text)
                if why:
                    refused.append({"bid": b["bid"], "id": str(i), "source": r["seg"].text, "why": why})
                else:
                    cat.put(r["seg"], text)
                    kept += 1
        cat.save()
        (d / "out" / f"{code}.refused.json").write_text(json.dumps(refused, ensure_ascii=False, indent=1), "utf-8")
        print(f"  {code}: {kept} kept, {len(refused)} refused")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--langs", help="comma-separated codes from sitei18n.LANGS")
    ap.add_argument("--all", action="store_true")
    ap.add_argument("--status", action="store_true", help="show what each language lacks, send nothing")
    ap.add_argument("--dry-run", action="store_true", help="show what would be sent and its cost")
    ap.add_argument("--budget", type=float, default=15.0, help="stop spending at this many dollars")
    ap.add_argument("--workers", type=int, default=16)
    ap.add_argument("--no-build", action="store_true", help="use target/site as it is")
    ap.add_argument("--rereview", action="store_true",
                    help="review every existing translation in place (translate.py's reviewer and arbiter)")
    ap.add_argument("--export", metavar="DIR", type=Path,
                    help="no request: write DIR/<code>.json, what a model would get, for translators "
                         "working outside the API")
    ap.add_argument("--import", dest="import_dir", metavar="DIR", type=Path,
                    help="no request: read DIR/out/<code>.out.json, check every answer as a model's is, "
                         "keep what passes")
    args = ap.parse_args()
    codes = [c for c, *_ in si.LANGS] if (args.all or args.status) and not args.langs else (
        args.langs.split(",") if args.langs else [])
    unknown = [c for c in codes if c not in {l[0] for l in si.LANGS}]
    if unknown or not codes:
        sys.exit(f"name languages with --langs or --all (unknown: {unknown})")
    if not args.no_build:
        build_english()
    rows = collect()
    if args.export:
        export_languages(codes, rows, args.export)
        return 0
    if args.import_dir:
        import_languages(codes, rows, args.import_dir)
        status(rows, codes)
        return 0
    if args.status:
        status(rows, codes)
        return 0
    if args.dry_run:
        tokens_in = tokens_out = 0
        for code in codes:
            r = run_language(code, rows, "", tr.Spend(0), 1, True)
            n = len(batches([x for x in rows.values() if si.Catalog(code).get(x["seg"]) is None]))
            tokens_in += n * 1400 + r["words"] * 2
            tokens_out += int(r["words"] * 2.2)
            print(f"  {code}: {r['missing']} texts, {r['words']} words, {n} requests")
        cost = tokens_in / 1e6 * PRICE_IN + tokens_out / 1e6 * PRICE_OUT
        print(f"about {tokens_in:,} tokens in, {tokens_out:,} out: ${cost:.2f}")
        return 0
    if args.rereview and not tr.REVIEW_MODEL:
        sys.exit("--rereview needs translate.py's REVIEW_MODEL (none is set)")
    key = tr.api_keys(MODEL, *((tr.REVIEW_MODEL, tr.ARBITER_MODEL) if args.rereview else ()))
    spend = tr.Spend(args.budget)
    started = time.time()
    results = []
    if args.rereview:
        for code in codes:
            r = rereview_language(code, rows, key, spend, args.workers)
            print(f"  {code}: {r['reviewed']} reviewed, {r['changed']} changed, ${spend.cost:.2f} so far",
                  flush=True)
            if spend.over():
                print(f"budget of ${args.budget:.2f} reached: run again to go on")
                break
        return 0
    for code in codes:
        r = run_language(code, rows, key, spend, args.workers, False)
        results.append(r)
        print(f"  {code}: {r.get('translated', 0)} translated, {r.get('failed', 0)} failed, "
              f"${spend.cost:.2f} so far", flush=True)
        if spend.over():
            print(f"budget of ${args.budget:.2f} reached: run again to go on")
            break
    LOG.mkdir(parents=True, exist_ok=True)
    with open(LOG / "runs.jsonl", "a", encoding="utf-8") as f:
        f.write(json.dumps({"when": datetime.datetime.now().isoformat(timespec="seconds"),
                            "model": MODEL, "cost": round(spend.cost, 4), "requests": spend.requests,
                            "tokens_in": spend.tokens_in, "tokens_out": spend.tokens_out,
                            "seconds": round(time.time() - started), "languages": results}) + "\n")
    print(f"${spend.cost:.2f} over {spend.requests} requests, {spend.tokens_in:,} in / "
          f"{spend.tokens_out:,} out, {time.time() - started:.0f} s")
    status(rows, codes)
    return 0


if __name__ == "__main__":
    sys.exit(main())
