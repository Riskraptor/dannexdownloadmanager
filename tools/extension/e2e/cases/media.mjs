// The cases: the button's qualities, real media from the lab, real sites (E2E_SITES).
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { root, work, LAB, WIN, sleep, until, Skip } from "../base.mjs";
import { data, downloads, ytdlp, ffmpeg, appExe, mdmList, stopApp, arrived, requests, clearLog } from "../app.mjs";
import { NO_UIA, appWindows, VIDEO_WINDOW, FILE_INFO_WINDOW, fileInfoReady, appPid } from "../windows.mjs";
import { rect, hover, clickMain } from "../button.mjs";
import { PILL_LABEL } from "../feeds.mjs";
import { SITES, SITE_CLOCK, oneSite } from "../sites.mjs";

export const MEDIA_CASES = {
  // The button's qualities' menu on a stream's player: the click has DDM look the stream up
  // (yt-dlp), the menu lists its qualities with their sizes (estimated from the variants' bitrate
  // and the stream's length), and the one picked opens the Download video window at once with that
  // quality chosen, nothing downloaded before its Download Now, which then downloads it with its
  // progress window: DDM, started in the notification area (as with the session), keeps its main
  // window hidden. Needs a yt-dlp, as streams does, and an ffmpeg: the lab's stream
  // has its sound apart (EXT-X-MEDIA), and without ffmpeg to put them together only the sound is
  // offered, as the Download video window does.
  async qualities(t) {
    if (!ytdlp) throw new Skip("no yt-dlp (E2E_YTDLP or PATH)");
    if (!ffmpeg) throw new Skip("no ffmpeg (E2E_FFMPEG or PATH)");
    if (!WIN) throw new Skip(NO_UIA);
    await stopApp();
    fs.rmSync(path.join(data, "ipc.json"), { force: true });
    spawn(appExe, ["/startup"], { env: process.env, stdio: "ignore", detached: false });
    try {
      await until("the test instance, in the notification area", 20000, () => mdmList().then(() => true, () => false));
      const pid = appPid();
      const main = (titles) => titles.filter((x) => /^Dannex Download Manager \d/.test(x));
      const progress = (titles) => titles.find((x) => /^\d+% /.test(x));
      const at = appWindows(pid);
      if (main(at).length) throw new Error(`started in the notification area, its main window shows (${at.join(", ")})`);
      await t.session.navigate(`${LAB}/page?hls=1`);
      const state = await until("the stream player", 15000, () => t.session.evaluate("document.body.dataset.stream || ''"));
      if (state !== "done") throw new Error(`the page's player: ${state}`);
      const v = await rect(t.session, "#player");
      const b = await hover(t.session, v);
      if (!b) throw new Error("no button over the stream's player");
      const before = new Set((await mdmList()).map((d) => d.id));
      // What the page's own shortcuts would see (a player's Space and arrows).
      await t.session.evaluate('(() => { window.__mdmKeys = 0; document.addEventListener("keydown", () => { window.__mdmKeys += 1; }); })()');
      // The button's main part is at its start: on the right in a right-to-left language (E2E_LANG).
      const rtl = /^(ar|he|fa|ur)\b/i.test(process.env.E2E_LANG || "");
      await t.session.mouse(rtl ? b.r - 14 : b.l + 14, (b.t + b.b) / 2, "click");
      const clicked = Date.now();
      // Pictures for a pull request (E2E_SHOTS, see the top): the player and the menu together.
      const shots = process.env.E2E_SHOTS && t.session.shot ? path.resolve(process.env.E2E_SHOTS) : "";
      const lang = process.env.E2E_LANG || "en";
      const snap = (name, p) => {
        const box = { l: Math.min(v.l, p.box.l) - 10, t: Math.min(v.t, p.box.t) - 10, r: Math.max(v.r, p.box.r) + 10, b: Math.max(v.b, p.box.b) + 10 };
        return t.session.shot(path.join(shots, `${lang}-${name}.png`), box);
      };
      let shotLooking = false;
      // The menu, looking (the qualities the stream itself names may show at once, while DDM
      // looks), then the qualities DDM found.
      let looked = false;
      let firstRowsMs = 0;
      const m = await until("the qualities in the menu", 60000, async () => {
        if (appWindows(pid).includes(VIDEO_WINDOW)) throw new Error("the click opened the Download video window, not the menu");
        const p = await t.session.picks("row");
        looked ||= Boolean(p && p.busy);
        if (p && p.rows.length && !firstRowsMs) firstRowsMs = Date.now() - clicked;
        if (shots && p && p.busy && !shotLooking) {
          shotLooking = true;
          await snap("looking", p);
        }
        if (p && !p.busy && !p.rows.length) throw new Error(`the menu shows no qualities: "${p.note}"`);
        return p && p.rows.length && !p.busy ? p : null;
      });
      const rowsMs = Date.now() - clicked;
      if (!m.rows.some((r) => r.size)) throw new Error(`no row has a size: ${JSON.stringify(m.rows.map((r) => [r.name, r.size]))}`);
      if (!m.open.text) throw new Error("no \"Open in…\" under the qualities");
      // The arrows move through the menu, and the page's shortcuts don't hear them.
      await t.session.key("ArrowDown");
      await t.session.key("ArrowUp");
      const heard = await t.session.evaluate("window.__mdmKeys");
      if (heard !== 0) throw new Error(`the page heard ${heard} keys the menu used`);
      // Video and Audio tabs (the ffmpeg gives MP3, Opus and FLAC rows beside the picture's): the
      // Video one first, each listing only its kind.
      const tabNames = m.tabs.map((x) => x.tab).join(",");
      if (tabNames !== "video,audio") throw new Error(`the tabs are "${tabNames}", not video,audio: ${JSON.stringify(m.tabs.map((x) => x.name))}`);
      if (m.tabs.some((x) => !x.name)) throw new Error("a tab has no text");
      if (!m.tabs[0].selected || m.tabs[1].selected) throw new Error("the Video tab isn't the one shown first");
      const picture = /\b\d{3,4}p\b/;
      if (m.rows.some((r) => !picture.test(r.name))) throw new Error(`the Video tab lists a sound: ${JSON.stringify(m.rows.map((r) => r.name))}`);
      // Rows that just came take no click in their first 300 ms (video.js).
      await sleep(500);
      if (shots) await snap("video-tab", await t.session.picks());
      const tab = async (kind) => {
        const now = await t.session.picks("row");
        const x = now.tabs.find((y) => y.tab === kind);
        await t.session.mouse(x.x, x.y, "click");
        return until(`the ${kind} tab's qualities`, 5000, async () => {
          const p = await t.session.picks("row");
          return p && p.tabs.find((y) => y.tab === kind)?.selected && p.rows.length ? p : null;
        });
      };
      const sounds = await tab("audio");
      if (shots) await snap("audio-tab", await t.session.picks());
      if (sounds.rows.some((r) => picture.test(r.name))) throw new Error(`the Audio tab lists a picture: ${JSON.stringify(sounds.rows.map((r) => r.name))}`);
      if (sounds.rows.some((r) => m.rows.some((v) => v.name === r.name))) throw new Error("a quality is in both tabs");
      const pictures = await tab("video");
      // 720p from the Video tab.
      const row = pictures.rows.find((r) => /\b720p\b/.test(r.name));
      if (!row) throw new Error(`no 720p in the Video tab: ${JSON.stringify(pictures.rows.map((r) => r.name))}`);
      const picked = Date.now();
      await t.session.mouse(row.x, row.y, "click");
      // Download File Info opens at once for that one file, the quality chosen and ready
      // (nothing looked up again, never the page's window): nothing is downloaded before its
      // Start Download.
      await until("the Download File Info window", 15000, () => appWindows(pid).includes(FILE_INFO_WINDOW));
      if (appWindows(pid).includes(VIDEO_WINDOW)) throw new Error("the page's Download video window opened, not Download File Info");
      await until("its Start Download enabled", 5000, () => fileInfoReady(pid) === true);
      const windowMs = Date.now() - picked;
      if (await t.session.picks()) throw new Error("the menu stayed open after the pick");
      const early = (await mdmList()).filter((d) => !before.has(d.id));
      if (early.length) throw new Error(`downloading before Download Now: ${early.map((d) => d.file).join(", ")}`);
      if (shots) await sleep(400);
      if (shots) {
        const r = spawnSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(root, "tools", "lab", "cap-own.ps1"), "-ProcessId", String(pid), "-Title", FILE_INFO_WINDOW, "-Out", path.join(shots, `${lang}-picked.png`)], { encoding: "utf8" });
        if (r.status) console.error(`the Download File Info window's picture: ${r.stdout}${r.stderr}`);
      }
      // Video's folder there, as a person's is: else the window asks to make it first.
      fs.mkdirSync(path.join(downloads, "Video"), { recursive: true });
      const startedAt = Date.now();
      if (!fileInfoReady(pid, true)) throw new Error("Start Download couldn't be pressed");
      // Its Start Download downloads the stream's manifest, in the quality picked, with only the
      // download's progress window.
      const item = await until("the quality picked, in DDM's list", 15000, async () => (await mdmList()).find((d) => !before.has(d.id)));
      if (item.url !== `${LAB}/hls/master.m3u8`) throw new Error(`DDM downloads ${item.url}, not the stream's manifest`);
      const opened = await until("the download's progress window", 15000, () => progress(appWindows(pid)));
      const after = appWindows(pid);
      if (main(after).length) throw new Error(`the main window showed (${after.join(", ")})`);
      // The whole video in: Start Download to the file in place, and whether yt-dlp was run for
      // it (a stream DDM reads itself needs none).
      const done = await until("the video downloaded", 60000, async () => {
        const d = (await mdmList()).find((x) => x.id === item.id);
        if (d && d.status === "Error") throw new Error(`the video's download failed ${Date.now() - startedAt} ms after Start Download: ${d.error} (click to first rows ${firstRowsMs} ms, to DDM's ${rowsMs} ms)`);
        return d && d.status === "Complete" ? d : null;
      });
      const doneMs = Date.now() - startedAt;
      const list = (rs) => rs.map((r) => `${r.name}${r.size ? ` ${r.size}` : ""}`).join(", ");
      return `${looked ? "looking, then " : ""}Video tab ${pictures.rows.length} (${list(pictures.rows)}), Audio tab ${sounds.rows.length} (${list(sounds.rows)}); "${row.name}" picked: Download File Info ready in ${windowMs} ms, then ${item.file} (${item.status}) with its progress window "${opened}", the main window hidden, complete as ${path.basename(done.path)} ${doneMs} ms after Start Download; click to first rows ${firstRowsMs} ms, to DDM's ${rowsMs} ms`;
    } finally {
      // The next case starts DDM as usual.
      await stopApp();
    }
  },

  // Real media the lab serves (src/media.rs, a tone and a test picture made with ffmpeg), played
  // as sites play it, timed from the play to the button and from the click to the menu's rows:
  // - #audio: a sound out of the document (`new Audio()`) behind a music site's bar: the button
  //   on the bar ("Download audio"), its menu opening on the sound the page plays, named after the
  //   Media Session's title, downloaded by DDM; a hidden <audio> in a podcast's player box: the
  //   button over that box;
  // - TikTok's way: a 2 MB MP4 fetched in 64 KB ranges and played from a blob: noted as one file,
  //   its header read, offered as a quality of its own, downloaded whole;
  // - #drm: MediaKeys set (Clear Key) on a video and on a sound out of the document: "Protected",
  //   the click says so, nothing reaches DDM.
  async media(t) {
    const s = t.session;
    const done = [];
    const label = async () => JSON.parse(JSON.stringify(await s.pill(PILL_LABEL))) || {};
    const pillClass = () => s.pill(`function () { return JSON.stringify(this.querySelector(".pill").className); }`);
    // Play the page's players (a click: browsers play sound only after one), then wait for the
    // button: its rectangle and how long it took.
    // The time is the page's own: from the media's first `playing` (or the play's promise, for a
    // sound out of the document) to the button's element showing (SITE_CLOCK).
    const play = async (page) => {
      await s.navigate(`${LAB}${page}`);
      await s.mouse(5, 5);
      await s.evaluate(SITE_CLOCK);
      await s.evaluate("window.labPlay()");
      const b = await until("the button, after the play", 5000, () => rect(s, "ddm-video-button"));
      const c = await until("the button's time", 2000, () => s.evaluate("window.__ddmClock.button ? [window.__ddmClock.button, window.__ddmClock.playing || Number(document.body.dataset.playing)] : null"));
      return { b, ms: Math.round(c[0] - c[1]) };
    };
    // The row of the file the page played: the page's own, or DDM's for the same file.
    const isFile = (r) => r.key.startsWith("file-") || r.key === "audio";
    // Click the button's main part; the menu's rows and how long the first ones took.
    const menuRows = async (b, what) => {
      await clickMain(s, b);
      const at = Date.now();
      await until(`the menu's rows (${what})`, 10000, async () => {
        const p = await s.picks("row");
        return p && p.rows.some(isFile) ? p : null;
      });
      const ms = Date.now() - at;
      // DDM's own rows come a moment later, and its row for the file the page played takes the
      // page's place: the row as it is then, where it is then.
      const m = await until(`the menu at rest (${what})`, 20000, async () => {
        const p = await s.picks("row");
        return p && !p.busy && p.rows.some(isFile) ? p : null;
      });
      return { m, ms };
    };
    // Pick a row: DDM's Download File Info, started, and the file in DDM's folder.
    const pickFile = async (row, file, size, sub) => {
      const pid = appPid();
      const before = new Set((await mdmList()).map((d) => d.id));
      await sleep(400); // rows that just came take no click in their first 300 ms
      await s.mouse(row.x, row.y, "click");
      fs.mkdirSync(path.join(downloads, sub), { recursive: true });
      const said = [];
      const got = await until("Download File Info, or the download", 15000, async () => {
        const l = await label().catch(() => ({}));
        if (l.text && !said.includes(l.text)) said.push(l.text);
        return WIN && fileInfoReady(pid) === true ? "window" : (await mdmList()).some((d) => !before.has(d.id)) ? "list" : null;
      }).catch((e) => {
        e.message += ` (the button said: ${said.join(" / ") || "nothing"}; DDM's windows: ${WIN ? appWindows(pid).join(", ") : "?"})`;
        throw e;
      });
      if (got === "window" && !fileInfoReady(pid, true)) throw new Error("Start Download couldn't be pressed");
      return arrived(file, size, sub, 30000);
    };

    // DDM just started: its first answer to "may the button show here" (the native host started for
    // it, DDM still loading) is not what the timings are about.
    await s.navigate(`${LAB}/page?video=${encodeURIComponent("/media/clip.mp4")}`);
    await hover(s, await rect(s, "#video"));
    // A music site: its sound out of the document, its bar at the window's bottom.
    {
      // Its own address and name in each browser (one DDM serves them all: the same address
      // again is a duplicate there).
      const { b, ms } = await play(`/page?bar=1&loose=${encodeURIComponent(`/media/tone.mp3?b=${t.name}`)}&session=${encodeURIComponent(`Lab Song ${t.name}|Lab Artist`)}`);
      const bar = await rect(s, "#bar");
      if (b.b > bar.t + 1 || b.t < bar.t - 80) throw new Error(`the button isn't on the bar: ${JSON.stringify(b)}, the bar ${JSON.stringify(bar)}`);
      const l = await label();
      if (l.text !== "Download audio") throw new Error(`the button says "${l.text}"`);
      const { m, ms: rowsMs } = await menuRows(b, "the sound");
      const row = m.rows.find(isFile);
      if (!/MP3.*original audio|original.*MP3/i.test(row.name)) throw new Error(`the sound's row: ${row.name}`);
      const item = await pickFile(row, `Lab Artist - Lab Song ${t.name}.mp3`, 40306, "Music");
      done.push(`music bar: button on the bar ${ms} ms after the play, rows ${rowsMs} ms after the click (${m.rows.map((r) => r.name).join(", ")}), ${item.file} downloaded`);
    }
    // A music site's home page (Boomplay's): its player says nothing of what it plays (no Media
    // Session) and its bar holds its play queue too, hidden. The song is named by the bar's own
    // song and artist, never the page's title ("Lab Music - Home") nor a queued song.
    {
      const { b } = await play(`/page?bar=queue&song=${encodeURIComponent(`Bar Song ${t.name}`)}&loose=${encodeURIComponent(`/media/tone.mp3?bar=queue&b=${t.name}`)}&title=${encodeURIComponent("Lab Music - Home")}`);
      const { m } = await menuRows(b, "the bar's song");
      const row = m.rows.find(isFile);
      const item = await pickFile(row, `Bar Singer - Bar Song ${t.name}.mp3`, 40306, "Music");
      done.push(`music bar with its queue, no Media Session: ${item.file} (the bar's song, not the page's title)`);
    }
    // A podcast: a hidden <audio> in the page's own player box.
    {
      const { b, ms } = await play(`/page?hidden=1&session=${encodeURIComponent("Episode 1|Lab Podcast")}`);
      const box = await rect(s, "#player-box");
      // On its top edge, or under its bottom one when the box is at the window's top.
      const edge = b.b <= box.t + 1 ? box.t - b.b : b.t >= box.b - 1 ? b.t - box.b : -1;
      if (edge < 0 || edge > 24 || b.r > box.r + 1 || b.l < box.l - 1) throw new Error(`the button isn't on the player box: ${JSON.stringify(b)}, the box ${JSON.stringify(box)}`);
      const { m, ms: rowsMs } = await menuRows(b, "the hidden sound");
      done.push(`podcast box: button over it ${ms} ms after the play, rows ${rowsMs} ms after the click (${m.rows.map((r) => r.name).join(", ")})`);
      // The player asks for the same episode again, at another address (the Internet Archive's, on a
      // slow line): the menu stays. Another episode: the menu, the first one's, goes.
      const load = (src, name) => s.evaluate(`(async () => {
        const a = document.querySelector("#player-box audio") || document.querySelector("audio");
        a.src = ${JSON.stringify(src)};
        await a.play();
        // (As many sites do: the new one plays before the page says its name.)
        await new Promise((r) => setTimeout(r, 250));
        if (${JSON.stringify(name)}) navigator.mediaSession.metadata = new MediaMetadata({ title: ${JSON.stringify(name)}, artist: "Lab Podcast" });
      })()`);
      await load(`/media/tone.mp3?again=1&b=${t.name}`, "");
      await sleep(700);
      const kept = await s.picks("row");
      if (!kept || !kept.rows.some(isFile)) throw new Error("the same episode at another address closed the menu");
      await load(`/media/tone.mp3?episode=2&b=${t.name}`, "Episode 2");
      await until("the menu gone with its episode", 3000, async () => !(await s.picks("row")));
      done.push("the same episode loaded again keeps the menu, another one closes it");
      // A click elsewhere closes the menu.
      await s.mouse(5, 300, "click");
      // A radio's next song: a second hidden player started silent and faded in as the first one
      // fades out and stops. The tab is never silent meanwhile, so nothing but the sound itself
      // says that another plays: the button stays, for that one.
      const next = `/media/tone.mp3?next=1&b=${t.name}`;
      await s.evaluate(`(async () => {
        const one = document.querySelector("#player-box audio") || document.querySelector("audio");
        const two = one.cloneNode(false);
        one.loop = two.loop = true;
        two.removeAttribute("id");
        two.src = ${JSON.stringify(next)};
        two.volume = 0;
        one.parentElement.append(two);
        await two.play();
        for (let v = 1; v <= 10; v += 1) {
          two.volume = v / 10;
          one.volume = 1 - v / 10;
          await new Promise((r) => setTimeout(r, 60));
        }
        one.pause();
      })()`);
      await sleep(1500);
      const still = await rect(s, "ddm-video-button");
      if (!still) throw new Error("the next song faded in: the button is gone");
      const { m: m2 } = await menuRows(still, "the next song");
      done.push(`the next song, faded in: the button stays (${m2.rows.length} rows)`);
      await s.mouse(5, 300, "click");
    }
    // TikTok's way: ranges of one file, played from a blob:.
    {
      await clearLog();
      const size = 66256 + (2 << 20);
      const { ms } = await play(`/page?title=${encodeURIComponent(`Ranged clip ${t.name}`)}&ranged=${encodeURIComponent(`/media/clip.mp4?pad=2M&b=${t.name}`)}`);
      const ranges = (await requests("/media/clip.mp4")).filter((e) => e.range).length;
      const v = await rect(s, "#video");
      const b = await hover(s, v);
      if (!b) throw new Error("no button over the player");
      const { m, ms: rowsMs } = await menuRows(b, "the ranged file");
      const row = m.rows.find(isFile);
      if (!/^⁦MP4⁩ file, quality ⁦180p⁩$/.test(row.name)) throw new Error(`the file's row: ${row.name}`);
      const item = await pickFile(row, `Ranged clip ${t.name}.mp4`, size, "Video");
      done.push(`ranges: ${ranges} ranges of one file, button ${ms} ms after the play, rows ${rowsMs} ms after the click (${row.name} ${row.size}), ${item.file} downloaded whole (${size} bytes)`);
    }
    // Copy-protected: a video, then a sound out of the document, given MediaKeys.
    for (const [page, what] of [
      [`/page?video=${encodeURIComponent("/media/clip.mp4")}&eme=video`, "video"],
      ["/page?bar=1&loose=1&eme=loose", "audio"],
    ]) {
      const before = (await mdmList()).length;
      await s.navigate(`${LAB}${page}`);
      await s.mouse(5, 5);
      await s.evaluate("window.labPlay().then(() => document.querySelector('#video') && document.querySelector('#video').play())");
      const eme = await until("the MediaKeys", 5000, () => s.evaluate("document.body.dataset.eme || ''"));
      if (eme !== "set") throw new Error(`Clear Key: ${eme}`);
      const b = what === "video" ? await hover(s, await rect(s, "#video")) : await until("the button on the bar", 5000, () => rect(s, "ddm-video-button"));
      if (!b) throw new Error(`no button over the protected ${what}`);
      const shown = await until(`"Protected" on the ${what}'s button`, 3000, async () => ((await label()).text === "Protected" ? label() : null));
      if (!/\bdrm\b/.test(await pillClass())) throw new Error("not marked protected");
      await clickMain(s, b);
      const said = await until("the button saying why", 3000, async () => {
        const l = await label();
        return l.err && /Protected (video|audio)/.test(l.text) ? l.text : null;
      });
      await sleep(800);
      if (await s.picks()) throw new Error("a menu opened over protected media");
      if ((await mdmList()).length !== before) throw new Error("protected media reached DDM");
      done.push(`${what} with MediaKeys: "${shown.text}", the click says "${said}", nothing sent`);
    }
    return done.join("; ");
  },

  // Real sites (only with E2E_SITES=all, or some of SITES' names): each visited once, its media
  // played, timed from the play to the button and from the click to the menu's rows, and one
  // choice downloaded by DDM (the file the page played, else the smallest quality), then removed.
  // Sites ask to be asked seldom (TikTok turns an address away for minutes): E2E_SITES_GAP_MS
  // between two (8 s). Each site's line also goes to target/e2e/sites.jsonl as it comes.
  async sites(t) {
    const want = (process.env.E2E_SITES || "").split(",").filter(Boolean);
    if (!want.length) throw new Skip("real sites only with E2E_SITES (all, or names)");
    const strange = want.filter((n) => n !== "all" && !SITES.some((x) => x.name === n));
    if (strange.length) throw new Error(`no such site in E2E_SITES: ${strange.join(", ")}`);
    const list = SITES.filter((x) => want.includes("all") || want.includes(x.name));
    // A new data folder has no video helper yet (DDM fetches it as it starts, ~100 MB): until it
    // is there the button opens the Download video window instead of its menu, as it should.
    const helper = path.join(data, "tools", "ffmpeg", "current.json");
    if (WIN && !fs.existsSync(helper)) await until("DDM's video helper to be there", 600000, () => fs.existsSync(helper)).catch((e) => console.error(`  ${e.message}`));
    const out = [];
    for (const [i, site] of list.entries()) {
      if (i) await sleep(Number(process.env.E2E_SITES_GAP_MS || 8000));
      const r = { site: site.name, detected: "n", playToButtonMs: null, clickToRowsMs: null, clickToDdmMs: null, rows: [], download: "", notes: [] };
      try {
        await oneSite(t.session, site, r);
      } catch (e) {
        r.notes.push(String(e.message).slice(0, 240));
      }
      await t.session.mouse(2, 2, "click").catch(() => {});
      // A Download video window left open would keep the next site's choice waiting behind it, and
      // each one waiting opens as the one before it closes.
      for (let quiet = 0; WIN && quiet < 3; await sleep(500)) {
        if (!appWindows(appPid()).includes(VIDEO_WINDOW)) quiet += 1;
        else appWindows(appPid(), VIDEO_WINDOW);
      }
      out.push(r);
      fs.appendFileSync(path.join(work, "sites.jsonl"), `${JSON.stringify(r)}\n`);
      console.error(`  site ${site.name}: ${JSON.stringify(r)}`);
    }
    return `\n${out.map((r) => `    ${r.site.padEnd(14)} detected ${r.detected}  play->button ${r.playToButtonMs ?? "-"} ms  click->rows ${r.clickToRowsMs ?? "-"} ms  download ${r.download || "-"}  ${r.notes.join(" | ")}`).join("\n")}`;
  },
};
