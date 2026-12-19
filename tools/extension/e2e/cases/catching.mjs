// The cases: what the browser itself sent or read goes to DDM with the stream or the file (a
// site's token header, a service worker's requests, a player in an inline frame, playlists that
// answer once, a button's download with Options' keys held), and how soon the button shows
// (crates/labserver/src/catch.rs and tube.rs serve the pages).
import fs from "node:fs";
import path from "node:path";
import { LAB, WIN, sleep, until, Skip } from "../base.mjs";
import { data, downloads, mdmList, keptNothing } from "../app.mjs";
import { NO_UIA, appWindows, fileInfoReady, appPid } from "../windows.mjs";
import { rect, hover, clickMain } from "../button.mjs";
import { optionsReach } from "../options.mjs";

// The bytes of a tube piece (`PIECE_LEN`, crates/labserver/src/tube.rs).
const PIECE_LEN = 188 * 32;

// The test instance's log, from `from` (a length) on.
export const logFrom = (from = 0) => {
  try {
    return fs.readFileSync(path.join(data, "logs", "ddm.log"), "utf8").slice(from);
  } catch {
    return "";
  }
};

export const labLog = async () => (await fetch(`${LAB}/_log`)).json();
// DDM's own requests for `p` (a program's: no Sec-Fetch-Mode, which browsers send).
const ddmAsked = async (p) => (await labLog()).filter((e) => e.path === p && !e.sec_fetch_mode);

// The click on the button `b` (`x`: where its main part is; `shown`: where it is now, for one in a
// frame), then its menu's rows: DDM's look-up of what the extension handed over.
async function rowsAfterClick(s, b, x, shown) {
  await clickMain(s, b, x, shown);
  return until("the stream's qualities in the menu", 30000, async () => {
    const p = await s.picks("row");
    if (p && !p.busy && !p.rows.length) throw new Error(`the menu shows no qualities: "${p.note}"`);
    return p && p.rows.length && !p.busy ? p : null;
  });
}

// The row matching `want` (else the first) picked and started from Download File Info: DDM's
// item, complete.
export async function pickAndDownload(s, m, want) {
  const row = m.rows.find((r) => want.test(r.name)) || m.rows[0];
  await sleep(400); // rows that just came take no click in their first 300 ms
  const before = new Set((await mdmList()).map((d) => d.id));
  const pid = appPid();
  await s.mouse(row.x, row.y, "click");
  fs.mkdirSync(path.join(downloads, "Video"), { recursive: true });
  await until("Download File Info", 15000, () => fileInfoReady(pid) === true).catch((e) => {
    e.message += ` (DDM's windows: ${appWindows(pid).join(", ")})`;
    throw e;
  });
  if (!fileInfoReady(pid, true)) throw new Error("Start Download couldn't be pressed");
  const item = await until("the video in DDM's list", 15000, async () => (await mdmList()).find((d) => !before.has(d.id)));
  return until("the video downloaded", 60000, async () => {
    const d = (await mdmList()).find((x) => x.id === item.id);
    if (d && d.status === "Error") throw new Error(`failed: ${d.error}`);
    return d && d.status === "Complete" ? d : null;
  });
}

// The lab's tube page `id` with `q`, played: the button over its player.
async function tubeButton(s, id, q) {
  await s.navigate(`${LAB}/tube/_stream?id=${id}&${q}`);
  const state = await until("the tube's player", 15000, () => s.evaluate("document.body.dataset.stream || ''"));
  if (state !== "done") throw new Error(`the page's player: ${state}`);
  const b = await hover(s, await rect(s, "#player"));
  if (!b) throw new Error("no button over the tube's player");
  return b;
}

// In every new document, before its own scripts: when the button first showed (its element's
// style), when a video was first in the document, when one first played; in ms from the start of
// the navigation (performance.now()).
const SHOW_CLOCK = `(() => {
  const c = (window.__ddmShow = { button: 0, video: 0, playing: 0 });
  const now = () => Math.round(performance.now());
  const shown = (b) => { if (!c.button && b.style.display === "block") c.button = now(); };
  const watch = (b) => { new MutationObserver(() => shown(b)).observe(b, { attributes: true, attributeFilter: ["style"] }); shown(b); };
  new MutationObserver((list) => {
    for (const m of list) for (const n of m.addedNodes) {
      if (n.localName === "ddm-video-button") watch(n);
      if (!c.video && (n.localName === "video" || (n.querySelector && n.querySelector("video")))) c.video = now();
    }
  }).observe(document, { childList: true, subtree: true });
  document.addEventListener("playing", () => { if (!c.playing) c.playing = now(); }, true);
})()`;

// The pages timed, each pointed at: the lab's (a video file, an HLS player, a streaming site's),
// and with E2E_SHOWTIME_SITES (names) public ones.
const SHOW_LAB = [
  { name: "video", path: "/page?video=1", sel: "#video" },
  { name: "hls", path: "/page?hls=1", sel: "#player" },
  { name: "tube", path: "/tube/_stream?id=showtime&pieces=40&ext=ts&once=0", sel: "#player" },
];
const SHOW_SITES = [
  { name: "youtube", url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ" },
  { name: "videojs", url: "https://videojs.com/advanced/" },
];
// The largest video in view: its middle.
const BIGGEST = `(() => {
  let best = null;
  for (const v of document.querySelectorAll("video")) {
    const p = v.closest(".html5-video-player") || v;
    const r = (v.getBoundingClientRect().width < 2 ? p : v).getBoundingClientRect();
    if (r.width >= 200 && r.height >= 100 && r.top < innerHeight && (!best || r.width * r.height > best.a)) best = { x: r.left + r.width / 2, y: r.top + r.height / 2, a: r.width * r.height };
  }
  return best;
})()`;
const SHOW_RUNS = 3;
const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];

export const CATCH_CASES = {
  // A stream behind a token the page's script sends (Authorization: Bearer; the lab's tube with
  // `auth`): its playlists and key answer nobody else (401). The extension hands over the playlists
  // and the key the player got, and what its requests carried: whatever DDM still asks that host
  // for goes with it, the pieces' other host gets none, and the download completes, decrypted.
  async token(t) {
    if (!WIN) throw new Skip(NO_UIA);
    const s = t.session;
    const id = `e2etok${t.name}${Date.now() % 1000000}`;
    const pieces = 20;
    const logAt = logFrom().length;
    const b = await tubeButton(s, id, `pieces=${pieces}&ext=ts&aes=1&once=0&auth=lab42`);
    const done = await pickAndDownload(s, await rowsAfterClick(s, b), /\b720p\b/);
    const size = fs.statSync(done.path).size;
    if (size !== pieces * PIECE_LEN) throw new Error(`${done.path}: ${size} bytes, not the stream's ${pieces * PIECE_LEN} decrypted`);
    const asked = [];
    for (const f of ["index.m3u8", "video.m3u8", "key.bin"]) asked.push(...(await ddmAsked(`/tube/${id}/${f}`)));
    const said = asked.map((e) => `${e.path.split("/").pop()} ${e.status}`).join(", ");
    if (asked.some((e) => e.status !== 200 || !/^Bearer /.test(e.authorization || ""))) throw new Error(`DDM's own requests: ${said}`);
    if (!asked.length && !/handed over [1-9]\d* stream playlist/.test(logFrom(logAt))) throw new Error("DDM asked for nothing and was handed no playlist");
    const pieceAsks = (await labLog()).filter((e) => e.path.startsWith(`/tube/${id}/s_`) && !e.sec_fetch_mode);
    if (!pieceAsks.length || pieceAsks.some((e) => e.authorization)) throw new Error("the token went to the pieces' other host, or DDM asked for no piece");
    return `${said ? `DDM asked with the page's token (${said})` : "the playlists and the key handed over, DDM asked for neither"}, the pieces' other host got none; ${pieces} pieces decrypted into ${path.basename(done.path)} (${size} bytes)`;
  },

  // Playlists that answer once (the lab's tube with `manifest_once`: addresses signed for one
  // request): the page's player had them; the extension reads them again in the player's frame
  // (from the browser's cache) and hands them over; DDM reads those, asks the server for none,
  // and the download completes.
  async once(t) {
    if (!WIN) throw new Skip(NO_UIA);
    const s = t.session;
    const id = `e2eonce${t.name}${Date.now() % 1000000}`;
    const pieces = 20;
    const logAt = logFrom().length;
    const b = await tubeButton(s, id, `pieces=${pieces}&ext=ts&once=0&manifest_once=1`);
    const done = await pickAndDownload(s, await rowsAfterClick(s, b), /\b720p\b/);
    const size = fs.statSync(done.path).size;
    if (size !== pieces * PIECE_LEN) throw new Error(`${done.path}: ${size} bytes, not the stream's ${pieces * PIECE_LEN}`);
    const ddm = [...(await ddmAsked(`/tube/${id}/index.m3u8`)), ...(await ddmAsked(`/tube/${id}/video.m3u8`))];
    if (ddm.length) throw new Error(`DDM asked the server again: ${ddm.map((e) => `${e.path} ${e.status}`).join(", ")}`);
    const served = (await labLog()).filter((e) => /\/(index|video)\.m3u8$/.test(e.path) && e.path.startsWith(`/tube/${id}/`) && e.status === 200).length;
    if (!/handed over [1-9]\d* stream playlist/.test(logFrom(logAt))) throw new Error("the app was handed no playlist (its log line is missing)");
    return `the playlists answered ${served} times (the page's player); DDM read what the extension handed over and asked for none; ${path.basename(done.path)} complete (${size} bytes)`;
  },

  // A player whose requests go through its page's service worker (the lab's /catch/sw): the
  // browser shows them as the worker's, with no tab. The extension finds the tab by the page they
  // came from: the button over the player lists the stream's qualities, read by DDM.
  async worker(t) {
    const s = t.session;
    const logAt = logFrom().length;
    await s.navigate(`${LAB}/catch/sw?manifest=${encodeURIComponent("/hls/master.m3u8")}`);
    const state = await until("the worker's player", 20000, () => s.evaluate("document.body.dataset.stream || ''"));
    if (state !== "done") throw new Error(`the page's player: ${state} ${await s.evaluate("document.body.dataset.streamError || ''")}`);
    if ((await s.evaluate("document.body.dataset.worker || ''")) !== "on") throw new Error("the worker never took the page");
    const b = await hover(s, await rect(s, "#player"));
    if (!b) throw new Error("no button over the worker's player");
    const m = await rowsAfterClick(s, b);
    await s.mouse(2, 2, "click");
    if (!/read by DDM in \d+ ms, no yt-dlp/.test(logFrom(logAt))) throw new Error("the look-up wasn't DDM's own reading of the stream (its log line is missing)");
    return `the worker's requests matched to the tab: the button lists ${m.rows.map((r) => r.name).join(", ")}`;
  },

  // A player in an inline frame with no address of its own (<iframe srcdoc>: about:srcdoc; the
  // lab's /catch/srcdoc): the extension's scripts run in it too, the button shows over its player
  // and lists its stream's qualities.
  async srcdoc(t) {
    const s = t.session;
    const logAt = logFrom().length;
    await s.navigate(`${LAB}/catch/srcdoc?manifest=${encodeURIComponent("/hls/master.m3u8")}`);
    const inner = (expr) => s.evaluate(`(() => { const f = document.getElementById("frame"); const d = f && f.contentDocument; return d ? (${expr}) : null; })()`);
    const state = await until("the frame's player", 20000, () => inner(`(d.body && d.body.dataset.stream) || ""`));
    if (state !== "done") throw new Error(`the frame's player: ${state}`);
    // An element of the frame, in the page's coordinates (the button's only while shown).
    const at = (sel) =>
      inner(`(() => { const e = d.querySelector(${JSON.stringify(sel)});
        if (!e || (e.localName === "ddm-video-button" && e.style.display !== "block")) return null;
        const o = f.getBoundingClientRect(), r = e.getBoundingClientRect(), x = o.left + f.clientLeft, y = o.top + f.clientTop;
        return { l: x + r.left, t: y + r.top, r: x + r.right, b: y + r.bottom }; })()`);
    const v = await at("#player");
    let b = null;
    for (let i = 0; i < 40 && !b; i++) {
      await s.mouse((v.l + v.r) / 2 + (i % 2), (v.t + v.b) / 2);
      b = await at("ddm-video-button");
      if (!b) await sleep(200);
    }
    if (!b) throw new Error("no button over the inline frame's player");
    const m = await rowsAfterClick(s, b, b.l + 14, () => at("ddm-video-button"));
    await s.mouse(2, 2, "click");
    if (!/read by DDM in \d+ ms, no yt-dlp/.test(logFrom(logAt))) throw new Error("the look-up wasn't DDM's own reading of the stream (its log line is missing)");
    return `the button over the about:srcdoc frame's player, its stream's qualities listed: ${m.rows.map((r) => r.name).join(", ")}`;
  },

  // A download a button's script starts (the lab's /catch/button: no link names the file), with
  // Options' keys as installed held: Ctrl+Alt makes a type Options leave to the browser (.dat)
  // DDM's; Alt leaves a .zip, which DDM takes otherwise, to the browser.
  async scripted(t) {
    const s = t.session;
    await optionsReach(t, null, (st) => st.rules.keys && st.rules.keys.prevent === "alt" && st.rules.keys.force === "ctrl+alt");
    const press = async (file, keys) => {
      await s.navigate(`${LAB}/catch/button?file=${encodeURIComponent(file)}`);
      const r = await rect(s, "#get");
      await s.mouse((r.l + r.r) / 2, (r.t + r.b) / 2, "click", keys);
    };
    const forced = `e2e-scripted-${t.name}.dat`;
    const before = new Set((await mdmList()).map((d) => d.id));
    await press(`/gen/64K/${forced}`, { ctrl: true, alt: true });
    const item = await until(`${forced} in DDM's list`, 20000, async () => (await mdmList()).find((d) => !before.has(d.id) && d.file === forced));
    await until(`${forced} downloaded`, 20000, async () => ((await mdmList()).find((d) => d.id === item.id) || {}).status === "Complete");
    await keptNothing(t.dl);
    const left = `e2e-scripted-${t.name}.zip`;
    await press(`/gen/1M/${left}`, { alt: true });
    const kept = path.join(t.dl, left);
    await until(`${left} in the browser's folder`, 20000, () => fs.existsSync(kept) && fs.statSync(kept).size === 1 << 20);
    await sleep(1500);
    if ((await mdmList()).some((d) => d.file === left)) throw new Error("Alt: DDM got it too");
    fs.rmSync(kept);
    return `Ctrl+Alt on a button: ${forced} (a type Options leave to the browser) DDM's, the browser keeping nothing; Alt: ${left} the browser's own, DDM untouched`;
  },

  // How soon the button shows: each page opened SHOW_RUNS times with the clock (SHOW_CLOCK) in it
  // from its start, the pointer resting on its player (moving a pixel each 40 ms, as a hand
  // does); the median, in ms from the start of the navigation. Public pages with
  // E2E_SHOWTIME_SITES (youtube, videojs; network).
  async showtime(t) {
    const s = t.session;
    const want = (process.env.E2E_SHOWTIME_SITES || "").split(",").filter(Boolean);
    const pages = [...SHOW_LAB.map((p) => ({ ...p, url: LAB + p.path })), ...SHOW_SITES.filter((p) => want.includes(p.name))];
    const out = [];
    for (const p of pages) {
      const site = !p.path;
      // Where its player is (a first visit, which fills the browser's cache for every run).
      await s.navigate(p.url, site ? { loose: true } : {});
      const spot = await until(`${p.name}'s player`, 20000, () => (p.sel ? rect(s, p.sel).then((r) => r && { x: (r.l + r.r) / 2, y: (r.t + r.b) / 2 }) : s.evaluate(BIGGEST))).catch(() => null);
      if (!spot) {
        out.push(`${p.name}: no player found`);
        continue;
      }
      const runs = [];
      for (let i = 0; i < SHOW_RUNS; i++) {
        await s.navigate(`${LAB}/page?link=none`);
        await s.mouse(2, 2);
        const stop = await s.onNewDocument(SHOW_CLOCK);
        let going = true;
        const rest = (async () => {
          for (let k = 0; going; k++) {
            await s.mouse(spot.x + (k % 2), spot.y).catch(() => {});
            await sleep(40);
          }
        })();
        try {
          const nav = s.navigate(p.url, site ? { loose: true } : {}).catch(() => {});
          const c = await until(`the button on ${p.name}`, 20000, () => s.evaluate("window.__ddmShow && window.__ddmShow.button ? window.__ddmShow : null").catch(() => null)).catch(() => null);
          await nav;
          runs.push(c);
        } finally {
          going = false;
          await rest;
          await stop();
        }
        if (site) await sleep(2000);
      }
      const shown = runs.filter(Boolean);
      if (!shown.length) {
        out.push(`${p.name}: no button in ${SHOW_RUNS} runs`);
        continue;
      }
      const plays = shown.filter((c) => c.playing);
      out.push(
        `${p.name}: ${median(shown.map((c) => c.button))} ms (runs ${runs.map((c) => (c ? c.button : "-")).join("/")}; video in the page at ${median(shown.map((c) => c.video || 0))} ms` +
          `${plays.length ? `, playing at ${median(plays.map((c) => c.playing))} ms` : ""})`,
      );
    }
    return out.join("; ");
  },
};
