"""Translate DDM for Android's texts (app/src/main/res/values/strings.xml) into the desktop app's
languages (i18n/languages.tsv), through the Claude API (tools/i18n/claude.py: the key, the model).

    python android/tools/translate_strings.py --all              # every language, at once
    python android/tools/translate_strings.py --langs de,ar      # some
    python android/tools/translate_strings.py --all --dry-run    # what would be sent
    python android/tools/translate_strings.py --all --batch      # as one Message Batch: half the
                                                                 # price, up to an hour
    python android/tools/translate_strings.py --collect          # a batch sent before, read again

Only the texts a language lacks, or whose English changed since they were translated
(android/i18n/english.json keeps the English each was translated from), and those that kept
their English last time (kept-english.json), are sent, in parallel at once (the owner's rule: fast,
on Claude Haiku). --batch sends them as one Message Batch instead (half the price, most done
within the hour), its id kept in target/android-i18n/ so --collect reads its answers if this
stopped.

Every answer is checked in plain code before it is written: the format placeholders (%1$s, %d,
%%) exactly as the English has them, every plural form with the number, and the desktop catalogs'
checks (the language's script, Latin digits, no tashkeel or invisible characters, names kept).
A text that fails goes back once with the reason; one that fails twice keeps its English in that
language (lint wants every text in every language) and is listed. Writes values-<language>/
strings.xml and xml/locales_config.xml (Android 13's per-app language list).
"""

import argparse
import json
import re
import sys
import time
import xml.etree.ElementTree as ET
from pathlib import Path
from xml.sax.saxutils import escape

ROOT = Path(__file__).resolve().parents[2]
RES = ROOT / "android" / "app" / "src" / "main" / "res"
SENT = ROOT / "android" / "i18n" / "english.json"
# Per language, the texts that failed their checks and kept their English: asked again next run.
KEPT = ROOT / "android" / "i18n" / "kept-english.json"
WORK = ROOT / "target" / "android-i18n"
sys.path.insert(0, str(ROOT / "tools" / "i18n"))
import claude  # noqa: E402
import lingo  # noqa: E402
import translate as tr  # noqa: E402

BATCH = 40
TOOLS = "{http://schemas.android.com/tools}"

# Resource folders: Android's older codes (he -> iw, id -> in), regions as -rXX, and BCP 47's
# b+ form for three-letter languages and scripts (read from Android 7; before it, English).
FOLDER = {"he": "iw", "id": "in", "es-mx": "es-rMX", "fr-ca": "fr-rCA", "pt-br": "pt-rBR",
          "sr-latn": "b+sr+Latn", "zh-hans": "b+zh+Hans", "zh-hant": "b+zh+Hant",
          "ca-es-valencia": "b+ca+ES+valencia"}
TAG = {"zh-hans": "zh-Hans", "zh-hant": "zh-Hant", "sr-latn": "sr-Latn", "pt-br": "pt-BR",
       "es-mx": "es-MX", "fr-ca": "fr-CA", "ca-es-valencia": "ca-ES-valencia"}
SPEC = re.compile(r"%(?:\d+\$)?[sdf]|%%")

RULES = """You translate the texts of DDM for Android, the phone app of Dannex Download Manager
(its own downloads and torrents, Dannex Player, and a remote for DDM on the user's computers),
from English into {english} ({native}, language code {code}). Write exactly what Samsung (One UI)
and Google ship on Android phones in this language.

Input: a JSON object. "texts" is the list of texts: "text" (or "one" and "other" for a plural
text) is what you translate; "notes" says where it shows and what it means: never translate it
and never put it in your answer; "terms" gives this language's settled translation of terms the
text contains (DDM's desktop app uses them): use them.

Output: one JSON object mapping each input "id" to its translation (a string; for a plural text,
an array with one string per form asked for, in that order). Nothing else.

Rules:
1. Placeholders such as %1$s, %2$d, %d, %s and %% stay exactly as written. You may move a
   numbered one (%1$s) where the grammar needs it; never change, translate or drop one.
2. Never translate these names: {keep}. Keep web addresses, file names and extensions as
   written.
3. Digits: Latin digits 0-9 only.
4. Arabic script: no tashkeel. No Unicode direction marks or invisible characters.
5. A line break only where the English has one. Keep a trailing "..." or "…" or ":" as the
   English has it; no final period the English doesn't have.
6. Tabs, buttons, titles and menu items stay about as short as the English: a phone's screen is
   narrow. Everywhere else natural, complete grammar.
7. Address the user the way the style guide below says (the desktop app's register).
{variant}
"""


def folder(code):
    return "values-" + FOLDER.get(code, code if len(code) == 2 else "b+" + code)


def unescape(s):
    """A resource string's text as Android shows it."""
    s = s or ""
    if len(s) >= 2 and s[0] == '"' and s[-1] == '"':
        s = s[1:-1]
    else:
        s = re.sub(r"\s+", " ", s).strip()
    out, i = [], 0
    while i < len(s):
        c = s[i]
        if c == "\\" and i + 1 < len(s):
            n = s[i + 1]
            if n == "u" and re.fullmatch(r"[0-9a-fA-F]{4}", s[i + 2:i + 6]):
                out.append(chr(int(s[i + 2:i + 6], 16)))
                i += 6
                continue
            out.append({"n": "\n", "t": "\t"}.get(n, n))
            i += 2
            continue
        out.append(c)
        i += 1
    return "".join(out)


def android(s):
    """`s` written as a resource string."""
    s = (s.replace("\\", "\\\\").replace("'", "\\'").replace('"', '\\"')
         .replace("\n", "\\n").replace("\t", "\\t"))
    if s[:1] in ("@", "?"):
        s = "\\" + s
    return escape(s)


def read(path, notes=False):
    """name -> text (str) or {quantity: text} of a strings.xml; with `notes`, name -> its row."""
    if not path.exists():
        return {}
    parser = ET.XMLParser(target=ET.TreeBuilder(insert_comments=True))
    root = ET.parse(path, parser=parser).getroot()
    out, note = {}, None
    for el in root:
        if el.tag is ET.Comment:
            note = " ".join((el.text or "").split())
            continue
        if el.get("translatable") == "false":
            note = None
            continue
        name = el.get("name")
        if el.tag == "string":
            text = unescape("".join(el.itertext()))
            out[name] = {"text": text, "notes": note} if notes else text
        elif el.tag == "plurals":
            forms = {i.get("quantity"): unescape("".join(i.itertext())) for i in el}
            out[name] = {"forms": forms, "notes": note} if notes else forms
        note = None
    return out


def english_of(row):
    """The English a text was translated from (english.json's form)."""
    return row["text"] if "text" in row else row["forms"]


def specs(s):
    return sorted(SPEC.findall(s))


def check(code, row, t, forms):
    """Why `t` can't be used for `row`, or None."""
    if "text" in row:
        if not isinstance(t, str):
            return "a string"
        src = row["text"]
        if specs(src) != specs(t):
            return "placeholders must be exactly " + " ".join(specs(src))
        plain = [s for s in SPEC.findall(src) if "$" not in s and s != "%%"]
        if len(plain) > 1 and [s for s in SPEC.findall(t) if s in plain] != plain:
            return "keep the unnumbered placeholders in the English order"
        return tr.check(code, src, t)
    if isinstance(t, str) and len(forms) == 1:
        t = [t]
    if not isinstance(t, list) or len(t) != len(forms):
        return f"a plural text needs a list of exactly {len(forms)} forms"
    other = row["forms"].get("other", "")
    for f in t:
        if not isinstance(f, str):
            return "each form a string"
        # Every form says the number (in many languages "one" isn't only 1: lint's ImpliedQuantity).
        if specs(f) != specs(other):
            return "each form keeps exactly " + " ".join(specs(other))
        why = tr.check(code, other, f)
        if why:
            return why
    return None


def item(name, row, code, base):
    it = {"id": name, "notes": row["notes"]}
    if "text" in row:
        it["text"] = row["text"]
        src = row["text"]
    else:
        it["one"] = row["forms"].get("one", row["forms"].get("other"))
        it["other"] = row["forms"].get("other")
        src = it["other"]
    it["terms"] = lingo.matching_terms(code, src, base) or None
    return {k: v for k, v in it.items() if v is not None}


def system(lang, forms):
    text = RULES.format(english=lang["english"], native=lang["native"], code=lang["code"],
                        keep=", ".join(tr.KEEP + ["Dannex Player", "One UI", "Android", "Wi-Fi",
                                                   "Quick Settings", "QR"]),
                        variant=tr.VARIANTS.get(lang["code"], "Use the standard written form of this language."))
    plural = ", ".join(f"{c} (e.g. {ex})" for c, ex in forms)
    text += (f"\nPlural texts: give {len(forms)} form(s) in this order: {plural}. Each form is the "
             "whole text for counts of that kind, with the number's placeholder kept.\n")
    return text + tr.style_section(lang)


def payload(names, rows, code, reasons=None):
    base = lingo.terms(code)
    items = [item(n, rows[n], code, base) for n in names]
    if reasons:
        for it in items:
            it["previous_attempt_rejected_because"] = reasons[it["id"]]
    return json.dumps({"texts": items}, ensure_ascii=False)


ORDER = ["zero", "one", "two", "few", "many", "other"]


def quantities(code, forms):
    """The plural kinds a language's file gives: those whole numbers reach (`forms`, asked of
    Claude) and the rest CLDR has (Czech's "many" is for fractions: lint wants it all the same),
    which take the "other" form's text."""
    from babel import Locale

    language = code.split("-")[0]
    tag = "pt" if code == "pt-br" else ("pt_PT" if language == "pt" else language)
    try:
        every = set(Locale.parse(tag).plural_form.tags)
    except Exception:  # noqa: BLE001 - a language babel doesn't know: its own forms only
        every = set()
    asked = {q for q, _ in forms}
    return [q for q in ORDER if q in asked | every | {"other"}]


def write(code, rows, have, forms):
    lines = ['<?xml version="1.0" encoding="utf-8"?>',
             f"<!-- {code}: machine translation by Claude (android/tools/translate_strings.py) of",
             "     values/strings.xml, for native review. -->",
             "<resources>"]
    for name, row in rows.items():
        t = have.get(name)
        if t is None:
            continue
        if "text" in row:
            lines.append(f'    <string name="{name}">{android(t)}</string>')
        else:
            lines.append(f'    <plurals name="{name}">')
            for quantity in quantities(code, forms):
                lines.append(f'        <item quantity="{quantity}">{android(t.get(quantity, t.get("other", "")))}</item>')
            lines.append("    </plurals>")
    lines.append("</resources>")
    path = RES / folder(code) / "strings.xml"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


def locales_config(codes):
    lines = ['<?xml version="1.0" encoding="utf-8"?>',
             "<!-- The languages DDM is in: Android 13's own list for the app (Settings, Apps, DDM,",
             "     Language). Written by android/tools/translate_strings.py. -->",
             '<locale-config xmlns:android="http://schemas.android.com/apk/res/android">',
             '    <locale android:name="en" />']
    lines += [f'    <locale android:name="{TAG.get(c, c)}" />' for c in sorted(codes)]
    lines.append("</locale-config>")
    (RES / "xml" / "locales_config.xml").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


def as_forms(t, forms):
    t = [t] if isinstance(t, str) else t
    return {q: f for (q, _), f in zip(forms, t)}


def accept(st, answer, names, rows):
    """Check `answer` for `names`: the good ones kept in `st`, the reasons of the rest returned."""
    bad = {}
    for n in names:
        src = rows[n]["text"] if "text" in rows[n] else rows[n]["forms"].get("other", "")
        t = tr.mend(src, tr.clean(st["code"], answer.get(n)))
        why = check(st["code"], rows[n], t, st["forms"])
        if why:
            bad[n] = why
        else:
            st["have"][n] = t if "text" in rows[n] else as_forms(t, st["forms"])
    return bad


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--langs")
    ap.add_argument("--all", action="store_true")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--batch", action="store_true", help="one Message Batch: half the price, up to an hour")
    ap.add_argument("--collect", action="store_true", help="read the answers of the batch sent last")
    ap.add_argument("--budget", type=float, default=80.0)
    ap.add_argument("--workers", type=int, default=16)
    args = ap.parse_args()

    rows = read(RES / "values" / "strings.xml", notes=True)
    sent = json.loads(SENT.read_text(encoding="utf-8")) if SENT.exists() else {}
    changed = {n for n, r in rows.items() if n in sent and sent[n] != english_of(r)}
    kept = json.loads(KEPT.read_text(encoding="utf-8")) if KEPT.exists() else {}
    langs = [l for l in tr.languages() if l["code"] != "en"]
    if not args.all:
        want = set((args.langs or "").split(","))
        langs = [l for l in langs if l["code"] in want]
    if not langs and not args.collect:
        sys.exit("pick --langs de,ar,... or --all")

    state = {}
    for lang in langs:
        code = lang["code"]
        forms = tr.plural_forms(code)
        have = {}
        for n, t in read(RES / folder(code) / "strings.xml").items():
            if n not in rows or n in changed or isinstance(t, dict) != ("forms" in rows[n]):
                continue
            # A text that kept its English (it failed before) is asked again.
            if n in kept.get(code, ()):
                continue
            # So is one with a word in another language's script (it was taken before the check).
            english = rows[n].get("text") or rows[n]["forms"]["other"]
            if any(tr.foreign(code, english, f) for f in (t.values() if isinstance(t, dict) else (t,))):
                continue
            have[n] = t
        todo = [n for n in rows if n not in have]
        state[code] = {"code": code, "lang": lang, "forms": forms, "have": have, "todo": todo,
                       "failed": {}}
    jobs = [(code, st["todo"][k:k + BATCH]) for code, st in state.items()
            for k in range(0, len(st["todo"]), BATCH)]
    print(f"{len(state)} language(s), {sum(len(st['todo']) for st in state.values())} texts, "
          f"{len(jobs)} request(s)")
    if args.dry_run:
        return

    spend = tr.Spend(args.budget)
    WORK.mkdir(parents=True, exist_ok=True)
    answers = {}
    if args.batch or args.collect:
        from anthropic.types.message_create_params import MessageCreateParamsNonStreaming
        from anthropic.types.messages.batch_create_params import Request

        client = claude.client()
        record = WORK / "batch.json"
        if args.collect:
            meta = json.loads(record.read_text(encoding="utf-8"))
        else:
            requests, ids = [], {}
            for k, (code, names) in enumerate(jobs):
                cid = f"r{k}"
                ids[cid] = [code, names]
                st = state[code]
                requests.append(Request(custom_id=cid, params=MessageCreateParamsNonStreaming(
                    model=tr.MODEL, max_tokens=32000,
                    system=[{"type": "text", "text": system(st["lang"], st["forms"]),
                             "cache_control": {"type": "ephemeral"}}],
                    output_config={"effort": tr.EFFORT},
                    messages=[{"role": "user", "content": payload(names, rows, code)}])))
            batch = client.messages.batches.create(requests=requests)
            meta = {"id": batch.id, "ids": ids}
            record.write_text(json.dumps(meta, ensure_ascii=False), encoding="utf-8")
            print(f"batch {batch.id}: {len(requests)} requests sent")
        while True:
            b = client.messages.batches.retrieve(meta["id"])
            if b.processing_status == "ended":
                break
            c = b.request_counts
            print(f"  {time.strftime('%H:%M')}: {c.succeeded} done, {c.processing} to go", flush=True)
            time.sleep(60)
        p_in, p_out, p_write, p_read = claude.PRICES[tr.MODEL]
        for r in client.messages.batches.results(meta["id"]):
            code, names = meta["ids"][r.custom_id]
            if code not in state:
                continue
            if r.result.type != "succeeded":
                state[code]["failed"].update({n: f"the batch's answer: {r.result.type}" for n in names})
                continue
            msg = r.result.message
            u = msg.usage
            w, rd = u.cache_creation_input_tokens or 0, u.cache_read_input_tokens or 0
            # Half price in a batch.
            spend.add({"cost": (u.input_tokens * p_in + u.output_tokens * p_out + w * p_write + rd * p_read) / 2e6,
                       "prompt_tokens": u.input_tokens + w + rd, "completion_tokens": u.output_tokens})
            try:
                answers[r.custom_id] = (code, names, tr.answer_object(
                    "".join(x.text for x in msg.content if x.type == "text")))
            except json.JSONDecodeError:
                state[code]["failed"].update({n: "the answer wasn't a JSON object" for n in names})
        for code, names, answer in answers.values():
            state[code]["failed"].update(accept(state[code], answer, names, rows))
    else:
        for code, names in jobs:
            state[code]["failed"].update({n: "not answered yet" for n in names})

    # What failed (or, live, everything) asked at once, with the reason; twice at most.
    from concurrent.futures import ThreadPoolExecutor, as_completed

    for attempt in range(3):
        retry = [(code, list(st["failed"])[k:k + BATCH], dict(st["failed"]))
                 for code, st in state.items() for k in range(0, len(st["failed"]), BATCH)]
        if not retry or spend.over():
            break
        for st in state.values():
            st["failed"] = {}

        def ask(job):
            code, names, reasons = job
            st = state[code]
            fresh = all(r in ("not answered yet", "the request failed") for r in reasons.values())
            body = json.loads(payload(names, rows, code, None if fresh else reasons))
            try:
                return code, names, tr.call("", tr.MODEL, system(st["lang"], st["forms"]), body, spend)
            except Exception as e:  # noqa: BLE001 - asked again in the next round, else English
                print(f"{code}: a request failed: {e}"[:300])
                return code, names, None

        with ThreadPoolExecutor(max_workers=args.workers) as pool:
            for f in as_completed([pool.submit(ask, j) for j in retry]):
                code, names, answer = f.result()
                if answer is None:
                    state[code]["failed"].update({n: "the request failed" for n in names})
                else:
                    state[code]["failed"].update(accept(state[code], answer, names, rows))

    done = set()
    for code, st in state.items():
        for n, why in st["failed"].items():
            print(f"  {code}: keeps its English: {n}: {why}")
            st["have"][n] = rows[n]["text"] if "text" in rows[n] else {
                q: rows[n]["forms"].get(q, rows[n]["forms"]["other"]) for q, _ in st["forms"]}
        write(code, rows, st["have"], st["forms"])
        done.add(code)
        print(f"{code}: {len(rows) - len(st['failed'])} of {len(rows)} translated")
    for code, st in state.items():
        kept[code] = sorted(st["failed"])
    KEPT.parent.mkdir(parents=True, exist_ok=True)
    KEPT.write_text(json.dumps({c: n for c, n in sorted(kept.items()) if n}, ensure_ascii=False, indent=1) + "\n",
                    encoding="utf-8", newline="\n")
    have_files = {l["code"] for l in tr.languages() if (RES / folder(l["code"]) / "strings.xml").exists()}
    locales_config(have_files - {"en"})
    # The English each text was translated from, once every language has it.
    if args.all and not any(st["failed"] for st in state.values()):
        SENT.parent.mkdir(parents=True, exist_ok=True)
        SENT.write_text(json.dumps({n: english_of(r) for n, r in rows.items()}, ensure_ascii=False,
                                   indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"${spend.cost:.2f} over {spend.requests} requests, {spend.tokens_in:,} in / {spend.tokens_out:,} out")


if __name__ == "__main__":
    main()
