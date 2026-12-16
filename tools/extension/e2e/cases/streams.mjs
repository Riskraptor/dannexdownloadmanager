// The cases: streams DDM reads and downloads itself (no yt-dlp), as a streaming site serves them
// (the lab's /tube, crates/labserver/src/tube.rs), and the keys that take the file a click leads to.
import fs from "node:fs";
import path from "node:path";
import { LAB, WIN, sleep, until, Skip } from "../base.mjs";
import { data, downloads, mdmList, requests, clearLog } from "../app.mjs";
import { NO_UIA, appWindows, fileInfoReady, appPid } from "../windows.mjs";
import { rect, hover, mainPart } from "../button.mjs";

// The test instance's log, from `from` (a length) on.
const logFrom = (from = 0) => {
  try {
    return fs.readFileSync(path.join(data, "logs", "ddm.log"), "utf8").slice(from);
  } catch {
    return "";
  }
};

// The bytes of a tube piece (`PIECE_LEN`, crates/labserver/src/tube.rs).
const PIECE_LEN = 188 * 32;

// A song locked with AES-128 on the lab's tube (`key`: its key's own rule): played, the button
// clicked, 720p picked, Start Download pressed, downloaded and decrypted; the key's requests.
async function lockedSong(t, key) {
  if (!WIN) throw new Skip(NO_UIA);
  const s = t.session;
  const id = `e2ekey${t.name}${Date.now() % 1000000}`;
  const pieces = 30;
  const q = `pieces=${pieces}&ext=ts&aes=1&${key}&once=0`;
  await clearLog();
  const logAt = logFrom().length;
  await s.navigate(`${LAB}/tube/_stream?id=${id}&${q}`);
  const state = await until("the tube's player", 15000, () => s.evaluate("document.body.dataset.stream || ''"));
  if (state !== "done") throw new Error(`the page's player: ${state}`);
  const v = await rect(s, "#player");
  const b = await hover(s, v);
  if (!b) throw new Error("no button over the tube's player");
  const before = new Set((await mdmList()).map((d) => d.id));
  await s.mouse(await mainPart(s, b), (b.t + b.b) / 2, "click");
  const m = await until("the stream's qualities in the menu", 30000, async () => {
    const p = await s.picks("row");
    if (p && !p.busy && !p.rows.length) throw new Error(`the menu shows no qualities: "${p.note}"`);
    return p && p.rows.length && !p.busy ? p : null;
  });
  const row = m.rows.find((r) => /\b720p\b/.test(r.name)) || m.rows[0];
  await sleep(400);
  const pid = appPid();
  await s.mouse(row.x, row.y, "click");
  fs.mkdirSync(path.join(downloads, "Video"), { recursive: true });
  await until("Download File Info", 15000, () => fileInfoReady(pid) === true);
  if (!fileInfoReady(pid, true)) throw new Error("Start Download couldn't be pressed");
  const item = await until("the song in DDM's list", 15000, async () => (await mdmList()).find((d) => !before.has(d.id)));
  const done = await until("the song downloaded", 60000, async () => {
    const d = (await mdmList()).find((x) => x.id === item.id);
    if (d && d.status === "Error") throw new Error(`failed: ${d.error}`);
    return d && d.status === "Complete" ? d : null;
  });
  const size = fs.statSync(done.path).size;
  if (size !== pieces * PIECE_LEN) throw new Error(`${done.path}: ${size} bytes, not the stream's ${pieces * PIECE_LEN} decrypted`);
  const lab = await (await fetch(`${LAB}/_log`)).json();
  const keys = lab.filter((e) => e.path === `/tube/${id}/key.bin`);
  const elsewhere = lab.filter((e) => e.path === `/tube/${id}/kk.bin`);
  if (!/handed over 1 stream key/.test(logFrom(logAt))) throw new Error("the app was handed no key (its log line is missing)");
  return { keys, elsewhere, pieces, done, size };
}

export const STREAM_CASES = {
  // Options → General → Keys..., the take keys (none as installed), set from the extension's own
  // options page (Shift), which DDM's Options keep: a Shift-click on a link to a waiting page
  // (a file host's: its refresh leads to the file a second later) goes on as a plain click, in the
  // same tab, and the file it leads to (a .dat, which Options' file types leave to the browser) is
  // DDM's; the page, its style sheet and the next plain click's file never are. Put back after.
  async take(t) {
    const s = t.session;
    const options = async (keys, want) => {
      const popup = await s.tab(`${s.base}options.html`);
      try {
        await until("the options page's key lists", 10000, () => popup.evaluate(`Boolean(document.getElementById("key-take") && document.getElementById("key-take").options.length)`));
        for (const [kind, k] of Object.entries(keys)) {
          await popup.evaluate(`(() => { const l = document.getElementById("key-${kind}"); l.value = ${JSON.stringify(k)}; l.dispatchEvent(new Event("change")); return true; })()`);
          await sleep(300);
        }
        // Kept in DDM's Options: the extension's next asking brings them back as set.
        let got = null;
        await until("the keys in DDM's Options", 15000, async () => {
          await popup.evaluate(`(globalThis.browser ?? chrome).runtime.sendMessage({ type: "state" })`).catch(() => null);
          got = await popup.evaluate(`(globalThis.browser ?? chrome).storage.local.get("rules")`).catch(() => null);
          return got && got.rules && want(got.rules.keys || {});
        }).catch((e) => {
          e.message += ` (stored: ${JSON.stringify(got && got.rules && got.rules.keys)})`;
          throw e;
        });
        const saved = JSON.parse(fs.readFileSync(path.join(data, "downloads.json"), "utf8").replace(/^\uFEFF/, "")).settings;
        return saved;
      } finally {
        await popup.close();
      }
    };
    const file = `e2e-take-${t.name}.dat`;
    const other = `e2e-take-next-${t.name}.dat`;
    const before = new Set((await mdmList()).map((d) => d.id));
    try {
      await options({ take: "shift" }, (k) => k.take === "shift");
      await clearLog();
      const wait = `/hop?to=${encodeURIComponent(`/gen/64K/${file}`)}&how=meta&wait=1`;
      await s.navigate(`${LAB}/page?link=${encodeURIComponent(wait)}&link=${encodeURIComponent(`/gen/64K/${other}`)}`);
      const a = await rect(s, "#link");
      const pages = s.pages ? (await s.pages()).length : 0;
      await s.mouse((a.l + a.r) / 2, (a.t + a.b) / 2, "click", { shift: true });
      const item = await until(`${file} in DDM's list`, 20000, async () => (await mdmList()).find((d) => !before.has(d.id) && d.file === file));
      await until(`${file} downloaded`, 20000, async () => ((await mdmList()).find((d) => d.id === item.id) || {}).status === "Complete");
      if (s.pages && (await s.pages()).length !== pages) throw new Error("Shift opened a window: the click wasn't a plain one");
      const at = await s.evaluate("location.href");
      if (!at.startsWith(`${LAB}/hop`)) throw new Error(`the tab went to ${at}, not the waiting page`);
      // The next file, a plain click: Options' rules (the browser's).
      await s.navigate(`${LAB}/page?link=${encodeURIComponent(`/gen/64K/${other}`)}`);
      const b = await rect(s, "#link");
      await s.mouse((b.l + b.r) / 2, (b.t + b.b) / 2, "click");
      await until(`${other} in the browser's folder`, 20000, () => fs.existsSync(path.join(t.dl, other)));
      await sleep(1000);
      const got = (await mdmList()).filter((d) => !before.has(d.id));
      if (got.length !== 1) throw new Error(`DDM got ${got.map((d) => d.file).join(", ")}, not the one file`);
      const mine = got[0];
      if (mine.size !== 64 << 10) throw new Error(`${file}: ${mine.size} bytes in DDM, not 64 KB`);
      fs.rmSync(path.join(t.dl, other), { force: true });
      return `Shift (set on the extension's options page, kept by DDM) on a link to a waiting page: a plain click in the same tab, the waiting page loaded, then ${file} (a type Options leave to the browser) DDM's, whole; nothing else of the page DDM's; the next plain click's file the browser's`;
    } finally {
      await options({ take: "" }, (k) => k.take === "").catch(() => {});
    }
  },

  // A streaming site as the owner met one (#owner, reproduced in the lab): a player page that
  // answers once, its HLS stream's pieces on another host, named and served as pictures
  // (`s_<n>.jpg`, image/jpeg) behind a real PNG's header, and the network gone for 4 s at piece
  // 40. The button's menu lists the stream's quality at once (DDM read it itself), the pick
  // downloads it with no yt-dlp, waiting for the network and going on, into a .ts of the stream's
  // very bytes; DDM never asks the page (which would answer 404 now).
  async tube(t) {
    if (!WIN) throw new Skip(NO_UIA);
    const s = t.session;
    const id = `e2e${t.name}${Date.now() % 1000000}`;
    const pieces = 120;
    const q = `pieces=${pieces}&ext=jpg&prefix=png&outage=40:4&slow_ms=10`;
    await clearLog();
    const logAt = logFrom().length;
    await s.navigate(`${LAB}/tube/_stream?id=${id}&${q}`);
    const state = await until("the tube's player", 15000, () => s.evaluate("document.body.dataset.stream || ''"));
    if (state !== "done") throw new Error(`the page's player: ${state}`);
    const v = await rect(s, "#player");
    const b = await hover(s, v);
    if (!b) throw new Error("no button over the tube's player");
    const before = new Set((await mdmList()).map((d) => d.id));
    await s.mouse(await mainPart(s, b), (b.t + b.b) / 2, "click");
    const clicked = Date.now();
    const m = await until("the stream's qualities in the menu", 30000, async () => {
      const p = await s.picks("row");
      if (p && !p.busy && !p.rows.length) throw new Error(`the menu shows no qualities: "${p.note}"`);
      return p && p.rows.length && !p.busy ? p : null;
    });
    const rowsMs = Date.now() - clicked;
    // A stream of one quality: offered by its type and the video's length (and as an MP4 of the
    // same pieces when DDM has ffmpeg), the TS taken here.
    const row = m.rows.find((r) => /^⁦TS⁩ file, \d+ min \d\d sec$/.test(r.name));
    if (!row) throw new Error(`no TS row with the stream's length: ${JSON.stringify(m.rows.map((r) => r.name))}`);
    await sleep(400); // rows that just came take no click in their first 300 ms
    const pid = appPid();
    await s.mouse(row.x, row.y, "click");
    fs.mkdirSync(path.join(downloads, "Video"), { recursive: true });
    await until("Download File Info", 15000, () => fileInfoReady(pid) === true).catch((e) => {
      e.message += ` (DDM's windows: ${appWindows(pid).join(", ")})`;
      throw e;
    });
    const started = Date.now();
    if (!fileInfoReady(pid, true)) throw new Error("Start Download couldn't be pressed");
    const item = await until("the tube's video in DDM's list", 15000, async () => (await mdmList()).find((d) => !before.has(d.id)));
    const done = await until("the tube's video downloaded", 120000, async () => {
      const d = (await mdmList()).find((x) => x.id === item.id);
      if (d && d.status === "Error") throw new Error(`failed: ${d.error}`);
      return d && d.status === "Complete" ? d : null;
    });
    const doneMs = Date.now() - started;
    const size = fs.statSync(done.path).size;
    if (size !== pieces * PIECE_LEN) throw new Error(`${done.path}: ${size} bytes, not the stream's ${pieces * PIECE_LEN}`);
    if (!done.path.endsWith(".ts")) throw new Error(`saved as ${done.path}, not named for its MPEG-TS`);
    // The page was the browser's alone (once); the pieces came from the other host.
    const pages = await requests("/tube/_stream");
    if (pages.length !== 1) throw new Error(`the one-time page was asked for ${pages.length} times`);
    const got = (await (await fetch(`${LAB}/_log`)).json()).filter((e) => e.path.startsWith(`/tube/${id}/s_`));
    if (!got.some((e) => (e.host || "").startsWith("localhost"))) throw new Error("no piece came from the other host");
    const dropped = got.filter((e) => e.outcome === "fault:network-down").length;
    if (!dropped) throw new Error("no piece's answer was dropped: the network never went");
    const log = logFrom(logAt);
    if (!/read by DDM in \d+ ms, no yt-dlp/.test(log)) throw new Error("the look-up wasn't DDM's own (its log line is missing)");
    if (!/started, read by DDM itself \(no yt-dlp\)/.test(log)) throw new Error("the download wasn't DDM's own (its log line is missing)");
    return `click to DDM's rows ${rowsMs} ms (${m.rows.map((r) => r.name).join(", ")}); "${row.name}" picked; ${pieces} pieces as pictures from the other host, ${dropped} answers dropped while the network was gone, complete ${doneMs} ms after Start Download as ${path.basename(done.path)} (${size} bytes, the stream's own); the one-time page asked once (the browser's), no yt-dlp`;
  },

  // A song's stream locked with AES-128 whose key server answers only the page (#owner,
  // Boomplay: "the key: the server answered 403"): the key wants the site's session cookie (set
  // by the page) and a browser's request (Sec-Fetch-Mode: a bot check that lets no program
  // through). The extension asks for the key in the player's frame, as the page does, and hands it
  // over with the stream; DDM's pieces take it and ask no key server: the download completes,
  // decrypted.
  async tubekey(t) {
    const { keys, pieces, done, size } = await lockedSong(t, "key_cookie=1&key_browser=1");
    if (!keys.some((e) => e.status === 200)) throw new Error("the page's own request for the key never got it");
    return `the key asked ${keys.length} time(s) (${keys.map((e) => e.status).join(", ")}): the page's own request got it and the extension handed it over; ${pieces} encrypted pieces decrypted into ${path.basename(done.path)} (${size} bytes)`;
  },

  // #owner (Boomplay: "the stream's key was refused"): the key answers only the header its
  // player's script adds (X-Tube-Player), and once for each read of its playlist: the player read
  // it and took the key's one answer. The key the player got (keys.js, in the page's own world)
  // goes to DDM with the stream, which asks no key server: the song comes down, decrypted.
  async playerkey(t) {
    const { keys, pieces, done, size } = await lockedSong(t, "key_player=1");
    const first = keys[0];
    if (!first || first.status !== 200) throw new Error(`the player's own request for the key: ${first ? first.status : "never made"}`);
    // A browser's requests say Sec-Fetch-Mode; DDM's never.
    if (keys.some((e) => !e.sec_fetch_mode)) throw new Error("DDM asked the key server itself");
    return `the key asked ${keys.length} time(s) (${keys.map((e) => e.status).join(", ")}): the player's own request got it, the extension handed it over; ${pieces} encrypted pieces decrypted into ${path.basename(done.path)} (${size} bytes)`;
  },

  // #owner (Boomplay, in a person's browser): the playlist's key address answers no one; the
  // player asks for its key at an address of its own. The key the player got (keys.js) is told
  // by the stream's first piece it decrypts and handed over for the playlist's address: DDM asks
  // no key server, and the song comes down decrypted.
  async elsewherekey(t) {
    const { keys, elsewhere, pieces, done, size } = await lockedSong(t, "key_elsewhere=1");
    if (!elsewhere.some((e) => e.status === 200 && e.sec_fetch_mode)) throw new Error("the player never got its key at its own address");
    if ([...keys, ...elsewhere].some((e) => !e.sec_fetch_mode)) throw new Error("DDM asked a key server itself");
    return `the player's key at its own address (${elsewhere.map((e) => e.status).join(", ")}), the playlist's address ${keys.length ? `refused (${keys.map((e) => e.status).join(", ")})` : "never asked"}; the extension told the key by the first piece and handed it over; ${pieces} encrypted pieces decrypted into ${path.basename(done.path)} (${size} bytes)`;
  },
};
