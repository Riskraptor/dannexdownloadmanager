// The case `players`: every kind of web player of the lab's players lab (/players/,
// crates/labserver/src/players.rs), each page's media on another origin: per page, whether the
// video button shows over its player, the streams its menu lists, whether it shows the length,
// the download of its first row (complete, named after the page's title, of the right type, as
// long as the stream when probed). The table goes to <work>/players-<browser>.json and .md
// (docs/players-checked.md shows it); the case fails on any page that gives other than the lab
// says it should (`/players/list.json`).
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { LAB, WIN, work, sleep, until, Skip } from "../base.mjs";
import { downloads, mdmList, ffmpeg } from "../app.mjs";
import { NO_UIA, fileInfoReady, appPid, appWindows } from "../windows.mjs";
import { rect } from "../button.mjs";

// The stream's length (the lab's clip: four pieces of 4 s).
const SECS = 16;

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

// One page in this browser: its row of the table.
async function onePage(t, p) {
  const s = t.session;
  const row = { page: p.name, button: false, listed: [], length: false, download: "", file: "", title: false, type: false, secs: null, notes: [] };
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
  let b = null;
  const tries = p.button ? 20 : 8;
  for (let i = 0; i < tries && !b; i++) {
    await s.mouse((v.l + v.r) / 2 + (i % 2), (v.t + v.b) / 2);
    b = await buttonAt(s, off);
    if (!b) await sleep(200);
  }
  row.button = Boolean(b);
  if (!b) return row;
  await s.mouse(b.l + 14, (b.t + b.b) / 2, "click");
  const m = await until("the menu's rows", 30000, async () => {
    const q = await s.picks("row");
    return q && !q.busy ? q : null;
  }).catch(() => null);
  if (!m) {
    row.notes.push("the menu never settled");
    return row;
  }
  row.listed = m.rows.map((r) => r.name.replace(/[⁦-⁩]/g, "").trim());
  row.length = /\b\d{1,2}:\d\d\b/.test(`${m.note} ${row.listed.join(" ")}`);
  if (!m.rows.length) {
    row.notes.push(`no rows: "${m.note}"`);
    await s.mouse(2, 2, "click");
    return row;
  }
  if (!p.download) {
    await s.mouse(2, 2, "click");
    return row;
  }
  // The first row, as a person picks it.
  const pick = m.rows[0];
  const before = new Set((await mdmList()).map((d) => d.id));
  await sleep(400); // rows that just came take no click in their first 300 ms
  const pid = appPid();
  await s.mouse(off.x + pick.x, off.y + pick.y, "click");
  fs.mkdirSync(path.join(downloads, "Video"), { recursive: true });
  const info = await until("Download File Info", 15000, () => fileInfoReady(pid) === true).catch(() => false);
  if (!info) {
    row.download = "no Download File Info";
    row.notes.push(`windows: ${appWindows(pid).join(", ")}`);
    return row;
  }
  if (!fileInfoReady(pid, true)) {
    row.download = "Start Download couldn't be pressed";
    return row;
  }
  const item = await until("the download in DDM's list", 15000, async () => (await mdmList()).find((d) => !before.has(d.id))).catch(() => null);
  if (!item) {
    row.download = "not in DDM's list";
    return row;
  }
  const done = await until("the download", 90000, async () => {
    const d = (await mdmList()).find((x) => x.id === item.id);
    if (d && d.status === "Error") return d;
    return d && d.status === "Complete" ? d : null;
  }).catch(() => (mdmList().then((l) => l.find((x) => x.id === item.id))));
  if (!done || done.status !== "Complete") {
    row.download = done ? `${done.status}${done.error ? `: ${done.error}` : ""}` : "gone";
    row.file = (done && done.file) || "";
    return row;
  }
  row.download = "complete";
  row.file = path.basename(done.path || done.file || "");
  const want = p.title.replace(/ - Players Lab$/, "");
  row.title = row.file.startsWith(want);
  row.type = row.file.toLowerCase().endsWith(`.${p.ext}`);
  row.secs = done.path ? probe(done.path) : null;
  return row;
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
    if (r.secs !== null && Math.abs(r.secs - SECS) > 1.5) out.push(`plays ${r.secs.toFixed(1)} s, not ${SECS}`);
  }
  return out;
}

const yes = (b) => (b ? "yes" : "no");

// The table, in plain words (docs/players-checked.md's).
function table(browser, rows, pages) {
  const head = "| Page | Button | Listed | Length shown | Download | Named after the title | Plays (s) |\n|---|---|---|---|---|---|---|";
  const lines = rows.map((r) => {
    const p = pages.find((x) => x.name === r.page);
    const dl = !p.download ? "n/a" : r.download || "-";
    return `| ${r.page} | ${yes(r.button)} | ${r.listed.join(", ") || "-"} | ${yes(r.length)} | ${dl} | ${r.download === "complete" ? yes(r.title && r.type) : "-"} | ${r.secs ? r.secs.toFixed(1) : "-"} |`;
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
