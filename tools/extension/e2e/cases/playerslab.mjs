// The case `players`: every kind of web player of the lab's players lab (/players/,
// crates/labserver/src/players.rs), each page's media on another origin: per page, whether the
// video button shows over its player, the streams its menu lists, whether it shows the length,
// the download of its first row (complete, named after the page's title, of the right type, as
// long as the clicked player's video when probed: the lab's `secs`). The table goes to <work>/players-<browser>.json and .md
// (docs/players-checked.md shows it); the case fails on any page that gives other than the lab
// says it should (`/players/list.json`). A page of several players' streams offers "Download all"
// in the menu: those downloads are followed too (each complete, named after the page's title,
// numbered when taken, as long as the stream), and no window may open for them.
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { LAB, WIN, work, sleep, until, Skip } from "../base.mjs";
import { downloads, mdmList, ffmpeg } from "../app.mjs";
import { NO_UIA, fileInfoReady, appPid, appWindows } from "../windows.mjs";
import { rect } from "../button.mjs";

// The length of the media file at `file`, probed (ffprobe beside the run's ffmpeg), or null.
function probe(file) {
  if (!ffmpeg) return null;
  const exe = path.join(path.dirname(ffmpeg), WIN ? "ffprobe.exe" : "ffprobe");
  if (!fs.existsSync(exe)) return null;
  const r = spawnSync(exe, ["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1", file], { encoding: "utf8" });
  const d = Number(String(r.stdout).trim());
  return Number.isFinite(d) && d > 0 ? d : null;
}

// Where the page's player is, in the page's coordinates, and the offset of the frame it is in
// (0, 0 in the page itself): `#id`, `frame:#id`, `shadow:#host`.
async function playerAt(s, where) {
  if (where.startsWith("frame:")) {
    const f = await rect(s, "#frame");
    return f && { v: f, off: { x: f.l, y: f.t } };
  }
  if (where.startsWith("shadow:")) {
    const v = await s.evaluate(`(() => { const h = document.querySelector(${JSON.stringify(where.slice(7))});
      const e = h && h.shadowRoot && h.shadowRoot.querySelector("video"); if (!e) return null;
      const r = e.getBoundingClientRect(); return { l: r.left, t: r.top, r: r.right, b: r.bottom }; })()`);
    return v && { v, off: { x: 0, y: 0 } };
  }
  const v = await rect(s, where);
  return v && { v, off: { x: 0, y: 0 } };
}

// The button, in the page's coordinates, while shown: its pill's place in its frame moved by
// the frame's offset (the pill is found in any frame, another process's too).
async function buttonAt(s, off) {
  const p = await s.pill().catch(() => null);
  if (!p || !p.shown || !p.w) return null;
  return { l: off.x + p.l, t: off.y + p.t, r: off.x + p.l + p.w, b: off.y + p.t + p.h };
}

// The page's player state: "done" or "error: why" (in a frame: as its page says, which a frame
// of another origin can't be asked: then a moment's wait).
async function played(s, where) {
  if (where.startsWith("frame:")) {
    const inner = await s.evaluate(`(() => { try { const d = document.getElementById("frame").contentDocument; return d ? (d.body && d.body.dataset.stream) || "" : null; } catch { return null; } })()`);
    if (inner === null) {
      await sleep(4000);
      return "done";
    }
    return until("the frame's player", 20000, () => s.evaluate(`(document.getElementById("frame").contentDocument.body || {}).dataset?.stream || ""`));
  }
  const st = await until("the page's players", 20000, () => s.evaluate("document.body.dataset.stream || ''"));
  return st === "error" ? `error: ${await s.evaluate("document.body.dataset.streamError || ''")}` : st;
}

// The button over the player found and clicked: the menu's rows once settled, or null.
async function openMenu(s, v, off, tries) {
  let b = null;
  for (let i = 0; i < tries && !b; i++) {
    await s.mouse((v.l + v.r) / 2 + (i % 2), (v.t + v.b) / 2);
    b = await buttonAt(s, off);
    if (!b) await sleep(200);
  }
  if (!b) return { b: null, m: null };
  await s.mouse(b.l + 14, (b.t + b.b) / 2, "click");
  const m = await until("the menu's rows", 30000, async () => {
    const q = await s.picks("row");
    return q && !q.busy ? q : null;
  }).catch(() => null);
  return { b, m };
}

// Row `pick` of the menu picked as a person picks it, Start Download pressed in Download File
// Info, the download followed to its end: { download, file, title, type, secs, window }.
async function fetchRow(s, off, pick, p, ext) {
  const out = { download: "", file: "", title: false, type: false, secs: null, window: "" };
  const before = new Set((await mdmList()).map((d) => d.id));
  await sleep(400); // rows that just came take no click in their first 300 ms
  const pid = appPid();
  await s.mouse(off.x + pick.x, off.y + pick.y, "click");
  fs.mkdirSync(path.join(downloads, "Video"), { recursive: true });
  const info = await until("Download File Info", 15000, () => fileInfoReady(pid) === true).catch(() => false);
  if (!info) {
    out.download = "no Download File Info";
    out.window = appWindows(pid).join(", ");
    return out;
  }
  if (!fileInfoReady(pid, true)) {
    out.download = "Start Download couldn't be pressed";
    return out;
  }
  const item = await until("the download in DDM's list", 15000, async () => (await mdmList()).find((d) => !before.has(d.id))).catch(() => null);
  if (!item) {
    out.download = "not in DDM's list";
    return out;
  }
  // Its category in DDM's list (a stream's is Video). That the stream was read, not its
  // playlist saved, shows in the probe: only a whole stream plays its full length.
  out.window = item.category || "";
  const done = await until("the download", 90000, async () => {
    const d = (await mdmList()).find((x) => x.id === item.id);
    if (d && d.status === "Error") return d;
    return d && d.status === "Complete" ? d : null;
  }).catch(() => mdmList().then((l) => l.find((x) => x.id === item.id)));
  if (!done || done.status !== "Complete") {
    out.download = done ? `${done.status}${done.error ? `: ${done.error}` : ""}` : "gone";
    out.file = (done && done.file) || "";
    return out;
  }
  out.download = "complete";
  out.file = path.basename(done.path || done.file || "");
  out.title = out.file.startsWith(p.title.replace(/ - Players Lab$/, ""));
  out.type = out.file.toLowerCase().endsWith(`.${ext}`);
  out.secs = done.path ? probe(done.path) : null;
  return out;
}

// A row's words with the isolates the menu puts around types taken off.
const words = (r) => r.name.replace(/[\u2066-\u2069]/g, "").replace(/\s+/g, " ").trim();

// One page in this browser: its row of the table. A TS stream's page (`ext` ts) offers its MP4
// too (the same pieces put in an MP4): that row is downloaded as well.
async function onePage(t, p) {
  const s = t.session;
  const row = { page: p.name, button: false, listed: [], length: false, download: "", file: "", title: false, type: false, secs: null, mp4: null, notes: [] };
  const id = `${t.name}-${p.name}-${Date.now() % 1000000}`;
  await s.navigate(`${LAB}/players/${p.name}?id=${id}&${p.rules}`);
  const state = await played(s, p.player);
  if (state !== "done") row.notes.push(`player: ${state}`);
  const at = await playerAt(s, p.player);
  if (!at) {
    row.notes.push("no player on the page");
    return row;
  }
  const { v, off } = at;
  // Pointed at for up to 4 s: the button shows, or doesn't.
  const { b, m } = await openMenu(s, v, off, p.button ? 20 : 8);
  row.button = Boolean(b);
  if (!b) return row;
  if (!m) {
    row.notes.push("the menu never settled");
    return row;
  }
  row.listed = m.rows.map(words);
  row.allShown = Boolean(m.all);
  // "16 sec", "1 min 05 sec", or 0:16.
  row.length = /\b\d+ (sec|min)\b|\b\d{1,2}:\d\d\b/.test(`${m.note} ${row.listed.join(" ")}`);
  if (!m.rows.length) {
    row.notes.push(`no rows: "${m.note}"`);
    await s.mouse(2, 2, "click");
    return row;
  }
  if (!p.download) {
    await s.mouse(2, 2, "click");
    return row;
  }
  Object.assign(row, await fetchRow(s, off, m.rows[0], p, p.ext));
  if (p.ext === "ts" && row.download === "complete" && ffmpeg) {
    // The MP4 row of the same stream, offered when DDM has ffmpeg (E2E_FFMPEG, else one on PATH).
    await s.mouse(2, 2, "click");
    await sleep(300);
    const again = await openMenu(s, v, off, 20);
    const mp4 = again.m && again.m.rows.find((r) => /\bMP4\b/.test(words(r)));
    row.mp4 = mp4 ? await fetchRow(s, off, mp4, p, "mp4") : { download: "no MP4 row" };
  }
  if (p.all.length) row.all = await fetchAll(t, p);
  return row;
}

// The page opened again (streams of their own: the row's download above is no duplicate of
// theirs), its menu's "Download all N videos" clicked, the page's videos followed in DDM's list to
// their end, no window opened for them: { offered, window, downloads: [{ download, file, secs }] }.
async function fetchAll(t, p) {
  const s = t.session;
  const out = { offered: "", window: "", downloads: [] };
  await s.mouse(2, 2, "click");
  await s.navigate(`${LAB}/players/${p.name}?id=${t.name}-${p.name}-all-${Date.now() % 1000000}&${p.rules}`);
  await played(s, p.player);
  const at = await playerAt(s, p.player);
  if (!at) return out;
  const { v, off } = at;
  const { m } = await openMenu(s, v, off, 20);
  if (!m) return out;
  // It comes a moment after the rows (the background counts the page's streams).
  const q = await until("Download all", 8000, async () => {
    const x = await s.picks("all");
    return x && x.all ? x : null;
  }).catch(() => null);
  if (!q) {
    await s.mouse(2, 2, "click");
    return out;
  }
  out.offered = q.all.text;
  const before = new Set((await mdmList()).map((d) => d.id));
  await sleep(400);
  const pid = appPid();
  await s.mouse(off.x + q.all.x, off.y + q.all.y, "click");
  const added = () => mdmList().then((l) => l.filter((d) => !before.has(d.id)));
  const items = await until("the page's videos in DDM's list", 60000, async () => {
    const l = await added();
    return l.length >= p.all.length ? l : null;
  }).catch(added);
  if (fileInfoReady(pid) === true) out.window = "Download File Info opened";
  for (const item of items) {
    const done = await until("the download", 90000, async () => {
      const d = (await mdmList()).find((x) => x.id === item.id);
      return d && (d.status === "Complete" || d.status === "Error") ? d : null;
    }).catch(() => mdmList().then((l) => l.find((x) => x.id === item.id)));
    const ok = done && done.status === "Complete";
    out.downloads.push({
      download: ok ? "complete" : done ? `${done.status}${done.error ? `: ${done.error}` : ""}` : "gone",
      file: path.basename((done && (done.path || done.file)) || ""),
      secs: ok && done.path ? probe(done.path) : null,
    });
  }
  out.downloads.sort((a, b) => a.file.localeCompare(b.file));
  return out;
}

// What a row lacks of what its page should give.
function short(p, r) {
  const out = [];
  if (r.button !== p.button) out.push(p.button ? "no button" : "a button over a player nobody sees");
  if (!p.button) return out;
  if (!r.listed.length) out.push("nothing listed");
  if (!p.download) return out;
  if (r.download !== "complete") out.push(`download: ${r.download || "not started"}`);
  else {
    if (!r.title) out.push(`named ${r.file}, not after the page's title`);
    if (!r.type) out.push(`${r.file}: not a .${p.ext}`);
    if (r.secs !== null && Math.abs(r.secs - p.secs) > 1.5) out.push(`plays ${r.secs.toFixed(1)} s, not ${p.secs}`);
    if (!r.length) out.push("no length shown");
  }
  if (!p.all.length && r.allShown) out.push("Download all offered for one video");
  if (p.all.length) {
    const a = r.all || { downloads: [] };
    if (!a.offered) out.push("no Download all");
    else if (!a.offered.includes(String(p.all.length))) out.push(`Download all says "${a.offered}"`);
    if (a.window) out.push(`Download all: ${a.window}`);
    if (a.offered && a.downloads.length !== p.all.length) out.push(`Download all: ${a.downloads.length} of ${p.all.length} videos`);
    // Each named after the page's title, numbered as DDM numbers a name already taken:
    // "<title> (1).mp4".
    const named = (f) => f.startsWith(p.title) && /^(?: \(\d+\))?\.[a-z0-9]+$/.test(f.slice(p.title.length));
    for (const d of a.downloads) {
      if (d.download !== "complete") out.push(`Download all: ${d.file || "a video"}: ${d.download}`);
      else if (!named(d.file)) out.push(`Download all: named ${d.file}`);
    }
    // Each as long as its video (the page's videos' lengths, in any order).
    const secs = a.downloads.map((d) => d.secs).filter((x) => x !== null).sort((x, y) => x - y);
    const want = [...p.all].sort((x, y) => x - y);
    if (secs.length === want.length && secs.some((x, i) => Math.abs(x - want[i]) > 1.5)) out.push(`Download all: they play ${secs.map((x) => x.toFixed(1)).join(", ")} s, not ${want.join(", ")}`);
  }
  if (p.ext === "ts" && r.download === "complete" && ffmpeg) {
    const m = r.mp4 || {};
    if (m.download !== "complete") out.push(`MP4 row: ${m.download || "not tried"}`);
    else if (!m.type || !m.title) out.push(`MP4 row named ${m.file}`);
    else if (m.secs !== null && Math.abs(m.secs - p.secs) > 1.5) out.push(`MP4 plays ${m.secs.toFixed(1)} s`);
  }
  return out;
}

const yes = (b) => (b ? "yes" : "no");

// The table, in plain words (docs/players-checked.md's).
function table(browser, rows, pages) {
  const head = "| Page | Button | Listed | Length shown | Download | Named after the title | Plays (s) | MP4 row | Download all |\n|---|---|---|---|---|---|---|---|---|";
  const lines = rows.map((r) => {
    const p = pages.find((x) => x.name === r.page);
    const dl = !p.download ? "n/a" : r.download || "-";
    const m = r.mp4;
    const mp4 = !m ? "-" : m.download === "complete" ? `complete, ${m.secs ? m.secs.toFixed(1) : "?"} s` : m.download;
    const a = r.all;
    const all = !p.all.length ? (r.allShown ? "offered" : "-") : !a || !a.offered ? "not offered" : `${a.downloads.filter((d) => d.download === "complete").length} of ${p.all.length} complete (${a.downloads.map((d) => `${d.file}, ${d.secs ? d.secs.toFixed(1) : "?"} s`).join("; ")})`;
    return `| ${r.page} | ${yes(r.button)} | ${r.listed.join("; ") || "-"} | ${yes(r.length)} | ${dl} | ${r.download === "complete" ? yes(r.title && r.type) : "-"} | ${r.secs ? r.secs.toFixed(1) : "-"} | ${mp4} | ${all} |`;
  });
  return `### ${browser}\n\n${head}\n${lines.join("\n")}\n`;
}

export const PLAYERS_LAB_CASES = {
  async players(t) {
    if (!WIN) throw new Skip(NO_UIA);
    const pages = await (await fetch(`${LAB}/players/list.json`)).json();
    const only = (process.env.E2E_PLAYERS || "").split(",").filter(Boolean);
    const rows = [];
    for (const p of pages) {
      if (only.length && !only.includes(p.name)) continue;
      let r;
      try {
        r = await onePage(t, p);
      } catch (e) {
        r = { page: p.name, button: false, listed: [], length: false, download: `failed: ${e.message}`, file: "", title: false, type: false, secs: null, notes: [] };
      }
      rows.push(r);
      if (process.env.E2E_DEBUG) console.error(`  ${t.name} players ${p.name}: ${JSON.stringify(r)}`);
      await s_close(t);
    }
    fs.mkdirSync(work, { recursive: true });
    fs.writeFileSync(path.join(work, `players-${t.name}.json`), JSON.stringify(rows, null, 1));
    fs.writeFileSync(path.join(work, `players-${t.name}.md`), table(t.name, rows, pages));
    const bad = rows.map((r) => [r.page, short(pages.find((p) => p.name === r.page), r)]).filter(([, w]) => w.length);
    const good = rows.length - bad.length;
    if (bad.length) throw new Error(`${good}/${rows.length} pages as they should be; ${bad.map(([n, w]) => `${n}: ${w.join("; ")}`).join(" | ")}`);
    return `${good}/${rows.length} pages as they should be (${path.join(work, `players-${t.name}.md`)})`;
  },
};

// The menu closed and the pointer away, before the next page.
async function s_close(t) {
  await t.session.mouse(2, 2, "click").catch(() => {});
}
