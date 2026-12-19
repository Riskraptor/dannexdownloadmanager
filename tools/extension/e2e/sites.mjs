// ---- real sites (the sites case, E2E_SITES) ----------------------------------------------------
import fs from "node:fs";
import path from "node:path";
import { work, WIN, sleep, until } from "./base.mjs";
import { downloads, ipc, mdmList } from "./app.mjs";
import { appWindows, videoAddress, VIDEO_WINDOW, fileInfoReady, appPid } from "./windows.mjs";
import { rect, hover, mainPart } from "./button.mjs";
import { PILL_LABEL } from "./feeds.mjs";

// Pages anyone can open without an account. `find`: a link on `url` to follow first (a site whose
// media pages change: its first video's); `play`: what to click to start it (else its media
// element is played, else a generic play button); `audio`: a sound site (the button on its bar,
// the Audio tab). The pages and what they hold change: a failure here is a finding, not a bug in
// itself.
export const SITES = [
  // YouTube's page kinds, with Creative Commons and public domain videos (Blender's films, NASA's):
  // a watch page, a Short, the mobile site, a watch page played from a playlist, a channel's page.
  // (An embedded player's own page, opened by itself, plays nothing since 2025: YouTube wants the
  // page around it; the lab's iframe pages stand for frames.) YouTube may ask a headless browser
  // to "Sign in to confirm you're not a bot" instead of playing: the button shows over that too.
  { name: "youtube-watch", url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ" },
  // NASA's own Short (a channel's Shorts page links others' Shorts too).
  { name: "youtube-shorts", url: "https://www.youtube.com/shorts/k5Z7sFwFF7Q" },
  { name: "youtube-mobile", url: "https://m.youtube.com/watch?v=YE7VzlLtp-4" },
  { name: "youtube-playlist", url: "https://www.youtube.com/@BlenderOfficial/playlists", find: 'a[href*="/watch?v="][href*="list=PL"]' },
  // In-page navigation: the next video of a Blender playlist clicked in its panel (no new
  // document); DDM must be handed that one, never the one before.
  { name: "youtube-next", url: "https://www.youtube.com/watch?v=WfXW6iY7_Gw&list=PLa1F2ddGya_-I9y1nXALrBqrZNdlUE012", next: 'ytd-playlist-panel-video-renderer a[href*="/watch?v="]' },
  { name: "youtube-channel", url: "https://www.youtube.com/@NASA" },
  { name: "youtube-music", url: "https://music.youtube.com/watch?v=aqz-KE-bpKQ", audio: true },
  { name: "soundcloud", url: "https://soundcloud.com/forss/flickermood", play: [".fullHero__playButton .sc-button-play", ".sound__header .sc-button-play", ".sc-button-play", '[class*="playButton"]', 'button[title="Play"]'], audio: true },
  { name: "boomplay", url: "https://www.boomplay.com/", find: 'a[href*="/songs/"]', play: [".playBtn", ".btn_play", 'button[class*="play" i]', '[class*="play" i][role="button"]'], audio: true },
  { name: "bandcamp", url: "https://chriszabriskie.bandcamp.com/album/cylinders", play: [".playbutton", ".play-btn", 'button[aria-label*="Play" i]'], audio: true },
  { name: "mixcloud", url: "https://www.mixcloud.com/discover/", find: 'a[href^="https://www.mixcloud.com/"][href*="/"][data-testid*="title" i], main a[href^="/"][href$="/"]', audio: true },
  { name: "audiomack", url: "https://audiomack.com/trending-now", find: 'a[href*="/song/"]', play: ['button[aria-label*="Play" i]', '[class*="play" i] button', 'button[class*="play" i]'], audio: true },
  { name: "archive-audio", url: "https://archive.org/details/MLKDream", play: [".jw-icon-display", 'button[aria-label*="Play" i]', ".iconochive-play"], audio: true },
  // A player of a stream locked with AES-128 (a plain key, as Boomplay's songs; hls.js's own demo
  // page, its public test stream).
  { name: "hlsjs-aes", url: "https://hlsjs.video-dev.org/demo/?src=https%3A%2F%2Fplayertest.longtailvideo.com%2Fadaptive%2Foceans_aes%2Foceans_aes.m3u8" },
  { name: "vimeo", url: "https://vimeo.com/76979871" },
  // Its video pages hold the player in a frame of another site, which this case can't look into: the
  // player's own page instead (frames themselves: the lab's iframe pages, the video case).
  { name: "dailymotion", url: "https://www.dailymotion.com/embed/video/xc0a1mm" },
  { name: "reddit", url: "https://www.reddit.com/r/aww/" },
  { name: "twitch", url: "https://www.twitch.tv/" },
  { name: "instagram", url: "https://www.instagram.com/instagram/reels/", find: 'a[href*="/reel/"]' },
  { name: "facebook", url: "https://www.facebook.com/watch/" },
  { name: "threads", url: "https://www.threads.net/@zuck" },
  { name: "pinterest", url: "https://www.pinterest.com/ideas/" },
  { name: "linkedin", url: "https://www.linkedin.com/feed/" },
  { name: "videojs", url: "https://videojs.com/advanced/" },
  { name: "jwplayer", url: "https://www.jwplayer.com/developers/web-player-demos/" },
  { name: "dw-news", url: "https://www.dw.com/en/live-tv/channel-english", play: [".video-player .bg-poster", ".bg-poster"] },
  { name: "nhk-world", url: "https://www3.nhk.or.jp/nhkworld/en/live/" },
  { name: "npr-podcast", url: "https://www.npr.org/podcasts/510289/planet-money", play: ['[class*="audio-module-listen"]', 'button[aria-label^="Play" i]', ".audio-module-controls-play", 'button[data-metrics-action*="play" i]'], audio: true },
  { name: "somafm-radio", url: "https://somafm.com/player/#/now-playing/groovesalad", play: ['button[aria-label*="Play" i]', ".play-button", 'button[title*="Play" i]'], audio: true },
  { name: "radio-paradise", url: "https://radioparadise.com/player", play: ['button[aria-label*="Play" i]', '[class*="play" i][role="button"]', 'button[class*="play" i]', '[class*="play-button" i]'], audio: true },
  { name: "fip-radio", url: "https://www.radiofrance.fr/fip", play: ['button[aria-label*="couter" i]', 'button[class*="play" i]', 'button[aria-label*="Play" i]'], audio: true },
  { name: "w3s-video", url: "https://www.w3schools.com/html/html5_video.asp" },
  { name: "w3s-audio", url: "https://www.w3schools.com/html/html5_audio.asp", audio: true },
  { name: "tiktok", url: "https://www.tiktok.com/@scout2015/video/6718335390845095173" },
];

// In the page (its own world), before the play: when its first media started playing (`playing`,
// any element of the document) and when the button first showed (its element's style).
export const SITE_CLOCK = `(() => {
  const c = (window.__ddmClock = { t0: performance.now(), playing: 0, button: 0, plays: 0, loose: 0 });
  // How the page plays (for the report): play() calls, those of a player out of the document.
  const P = HTMLMediaElement.prototype; const real = P.play;
  P.play = function () { c.plays += 1; if (!this.isConnected) c.loose += 1; return real.apply(this, arguments); };
  document.addEventListener("playing", () => { if (!c.playing) c.playing = performance.now(); }, true);
  const seen = () => { const b = document.querySelector("ddm-video-button"); if (b && b.style.display === "block" && !c.button) c.button = performance.now(); };
  let held = null;
  const hold = () => { const b = document.querySelector("ddm-video-button"); if (b && b !== held) { held = b; new MutationObserver(seen).observe(b, { attributes: true, attributeFilter: ["style"] }); } seen(); };
  new MutationObserver(hold).observe(document.documentElement, { childList: true });
  hold();
  return true;
})()`;

// What to click to start the page's media (a site's own selectors, else a play button, else a
// big visible video): its middle, or null; or "played" when a media element took play() itself.
const SITE_PLAY = (selectors) => `(async () => {
  const visible = (e) => { const r = e.getBoundingClientRect(); return r.width > 8 && r.height > 8 && r.bottom > 0 && r.top < innerHeight ? r : null; };
  const at = (e) => { e.scrollIntoView({ block: "center", behavior: "instant" }); const r = visible(e); return r && { x: r.left + r.width / 2, y: r.top + r.height / 2, what: e.localName + (e.className && typeof e.className === "string" ? "." + e.className.split(" ")[0] : "") }; };
  const shown = (e) => { const r = e.getBoundingClientRect(); return r.width > 8 && r.height > 8; };
  // A player made of custom elements (archive.org's) has its parts in their open shadow roots.
  const roots = [document]; const walk = (root, d) => { if (d > 6) return; for (const e of root.querySelectorAll("*")) if (e.shadowRoot) { roots.push(e.shadowRoot); walk(e.shadowRoot, d + 1); } };
  walk(document, 0);
  const every = (sel) => roots.flatMap((root) => [...root.querySelectorAll(sel)]);
  for (const sel of ${JSON.stringify(selectors)}) for (const e of every(sel)) if (shown(e)) return at(e);
  // A button that says it in words ("Écouter", "Listen live").
  for (const e of every("button, [role=button]")) if (shown(e) && /^(play|listen|listen live|watch live|écouter|abspielen|jetzt hören|reproducir|escuchar)$/i.test((e.textContent || "").trim())) return at(e);
  const all = every("video, audio");
  // A video its page keeps tiny until its poster is clicked (DW's is 1 px wide): its player's box.
  for (const m of all) if (m.paused && m.localName === "video" && m.getBoundingClientRect().width < 50) { let box = m.parentElement; while (box && box.getBoundingClientRect().width < 200) box = box.parentElement; if (box && box !== document.body && box !== document.documentElement && box.getBoundingClientRect().height >= 100) return at(box); }
  for (const m of all) if (m.paused && (m.currentSrc || m.src || m.querySelector("source"))) { try { m.scrollIntoView({ block: "center", behavior: "instant" }); m.muted = false; await m.play(); return "played"; } catch {} }
  const generic = 'button[aria-label^="Play" i], [role="button"][aria-label^="Play" i], button[title^="Play" i], .vjs-big-play-button, .jw-icon-display, .ytp-large-play-button, .ytmusic-player-bar #play-pause-button';
  for (const e of every(generic)) if (shown(e)) return at(e);
  return null;
})()`;

// A consent banner's button that refuses what isn't needed (never one that accepts): its middle.
const SITE_DECLINE = `(() => {
  for (const b of document.querySelectorAll("button, [role=button], a")) {
    const t = (b.textContent || "").trim();
    if (t.length < 40 && /^(reject all|reject|decline|decline all|only necessary|necessary only|essential only|use necessary cookies only|refuse all|deny)$/i.test(t)) {
      const r = b.getBoundingClientRect();
      if (r.width && r.height) return { x: r.left + r.width / 2, y: r.top + r.height / 2, t };
    }
  }
  return null;
})()`;

// The largest media element in view (light DOM and open shadow roots): its rectangle.
const SITE_MEDIA = `(() => {
  const all = [...document.querySelectorAll("video, audio")]; const walk = (root, d) => { if (d > 4) return; for (const e of root.querySelectorAll("*")) if (e.shadowRoot) { all.push(...e.shadowRoot.querySelectorAll("video, audio")); walk(e.shadowRoot, d + 1); } };
  walk(document, 0);
  // A video YouTube's player hasn't sized yet (nothing played): its player's box (video.js boxOf).
  const box = (m) => { const r = m.getBoundingClientRect(); const p = r.width < 2 && m.closest && m.closest(".html5-video-player"); return p ? p.getBoundingClientRect() : r; };
  // The one playing first, else the largest; scrolled into view, as someone watching it has it.
  const pick = all.filter((m) => !m.paused).concat(all).find((m) => { const r = box(m); return r.width >= 200 && r.height >= 24; });
  if (pick) ((pick.getBoundingClientRect().width < 2 && pick.closest(".html5-video-player")) || pick).scrollIntoView({ block: "center", behavior: "instant" });
  let best = null;
  for (const m of pick ? [pick] : all) { const r = box(m); if (r.width * r.height > (best ? best.w * best.h : 0) && r.bottom > 0 && r.top < innerHeight) best = { l: r.left, t: r.top, r: r.right, b: r.bottom, w: r.width, h: r.height, paused: m.paused, src: String(m.currentSrc || "").slice(0, 80), drm: Boolean(m.mediaKeys) }; }
  return { count: all.length, playing: all.filter((m) => !m.paused).length, best };
})()`;

// One site (SITES' entry), its findings in `r` (see the sites case).
// E2E_SITES_SOON=1: the button clicked as soon as it shows (none of a person's pauses before),
// for the time from a page's start to its menu's qualities.
const SOON = process.env.E2E_SITES_SOON === "1";
const pause = (ms) => (SOON ? Promise.resolve() : sleep(ms));

export async function oneSite(s, site, r) {
  let at = await s.navigate(site.url, { loose: true });
  const decline = async () => {
    const d = await s.evaluate(SITE_DECLINE).catch(() => null);
    if (d) {
      await s.mouse(d.x, d.y, "click");
      r.notes.push(`declined "${d.t}"`);
      await sleep(1500);
    }
  };
  await sleep(3000);
  // A bot check in place of the page (Cloudflare's "Just a moment...", a CAPTCHA): a person's
  // browser passes it; a headless one is stopped, and nothing here tries to get past it.
  // (Its title, or the page's first words: Vimeo's keeps its own title over "Verify to continue".)
  const blocked = async () =>
    /^(just a moment|attention required|verify you are human|access denied)/i.test(String(await s.evaluate("document.title").catch(() => "")).trim()) ||
    /\b(verify to continue|confirm that you('|’)re a human|verify you are human|checking if the site connection is secure|enter the characters seen in the image)\b/i.test(String(await s.evaluate("document.body ? document.body.innerText.slice(0, 2000) : ''").catch(() => "")));
  // A windowed browser (E2E_HEADED) often passes such a check by itself in a few seconds, as a
  // person's does (its address carries __cf_chl meanwhile): waited for, nothing clicked here.
  // One that asks for a tick ("Verify you are human") waits for the person at the screen:
  // E2E_SITES_CHECK_MS (45 s).
  const checking = async () => /[?&]__cf_chl/.test(String(await s.evaluate("location.href").catch(() => ""))) || (await blocked());
  if (await checking()) {
    const wait = Number(process.env.E2E_SITES_CHECK_MS) || 45000;
    const passed = await until("the bot check to pass", wait, async () => !(await checking())).catch(() => false);
    if (!passed) {
      fs.mkdirSync(path.join(work, "sites"), { recursive: true });
      await s.screenshot(path.join(work, "sites", `${site.name}-blocked.png`)).catch(() => {});
      r.notes.push("the site's bot check didn't let this browser through (not passed: check it in a person's browser)");
      r.blocked = true;
      return;
    }
    r.notes.push("its bot check let the browser through");
    at = await s.evaluate("location.href");
    await sleep(2000);
  }
  await decline();
  if (site.find) {
    const href = await until(`a link ${site.find}`, 25000, () => s.evaluate(`(() => { const a = [...document.querySelectorAll(${JSON.stringify(site.find)})].find((a) => a.getBoundingClientRect().width > 0); return a ? a.href : ""; })()`)).catch(() => "");
    if (!href) throw new Error(`no ${site.find} on ${at}`);
    at = await s.navigate(href, { loose: true });
    await sleep(3000);
    await decline();
  }
  r.page = at;
  await s.evaluate(SITE_CLOCK);
  const started = await until("something to play", 20000, () => s.evaluate(SITE_PLAY(site.play || []))).catch(() => null);
  if (started && typeof started === "object") {
    await s.mouse(started.x, started.y, "click");
    r.notes.push(`clicked ${started.what}`);
  } else if (started) {
    r.notes.push("played its element");
  } else {
    r.notes.push("nothing to start: autoplay");
  }
  // What the page shows then (target/e2e/sites/NAME-played.png), for the report.
  const shot = (what) => s.screenshot(path.join(work, "sites", `${site.name}-${what}.png`)).catch(() => {});
  fs.mkdirSync(path.join(work, "sites"), { recursive: true });
  await pause(1500);
  // `next`: the page moves in place to another video first (YouTube's next video, a link of its
  // own clicked: no new document), the button then has to be about that one.
  if (site.next) {
    const before = await s.evaluate("location.href");
    const link = await until(`a link ${site.next}`, 12000, () => s.evaluate(`(() => { const a = [...document.querySelectorAll(${JSON.stringify(site.next)})].find((a) => { const r = a.getBoundingClientRect(); return r.width > 20 && r.height > 20 && !a.href.includes(new URL(location.href).searchParams.get("v")); }); if (!a) return null; a.scrollIntoView({ block: "center", behavior: "instant" }); const r = a.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, href: a.href }; })()`)).catch(() => null);
    if (!link) throw new Error(`no ${site.next} to go on to`);
    await s.mouse(link.x, link.y, "click");
    r.page = await until("the page moved in place", 15000, () => s.evaluate(`[location.href, window.__ddmClock ? 1 : 0]`).then(([at, same]) => same && at !== before && at)).catch(() => null);
    if (!r.page) throw new Error("the page didn't move in place (a new document, or none)");
    r.notes.push(`moved in place to ${r.page}`);
    await s.evaluate("scrollTo(0, 0)");
    await sleep(2500);
  }
  await shot("played");
  // The button: by itself (a video or a sound playing in view), else over the largest video.
  let b = await until("the button", 12000, () => rect(s, "ddm-video-button")).catch(() => null);
  const media = await s.evaluate(SITE_MEDIA).catch(() => ({}));
  r.notes.push(`${media.count || 0} media (${media.playing || 0} playing)${media.best && media.best.drm ? ", MediaKeys" : ""}`);
  // It may have scrolled the player into view: where the button is now.
  if (b) {
    await pause(400);
    b = (await rect(s, "ddm-video-button")) || (media.best && media.best.w >= 200 ? await hover(s, media.best) : null);
  }
  if (!b && media.best && media.best.w >= 200) b = await hover(s, media.best);
  const clock = await s.evaluate("window.__ddmClock || null").catch(() => null);
  if (clock && clock.button) r.playToButtonMs = Math.round(clock.button - (clock.playing || clock.t0));
  if (clock) r.notes.push(`play() ${clock.plays}x (${clock.loose} out of the document)${await s.evaluate("navigator.mediaSession && navigator.mediaSession.metadata ? `, session: ${navigator.mediaSession.metadata.title}` : \"\"").catch(() => "")}`);
  if (!b) {
    // A play button that is a plain link to the file (a podcast's): DDM takes the click itself.
    if (WIN && fileInfoReady(appPid()) !== null) r.notes.push("the click itself went to DDM (Download File Info)");
    r.notes.push("no button");
    return;
  }
  r.detected = "y";
  if (r.playToButtonMs === null) r.notes.push("button after a hover");
  const said = JSON.parse(JSON.stringify((await s.pill(PILL_LABEL)) || {}));
  r.label = said.text;
  if (said.text === "Protected") r.notes.push("protected (DRM)");
  // Pointed at first, as a person does (the button comes out of its faded look and settles).
  if (media.best && media.best.w >= 200) {
    await s.mouse((media.best.l + media.best.r) / 2, (media.best.t + media.best.b) / 2);
    await pause(500);
    b = (await rect(s, "ddm-video-button")) || b;
  }
  // The click: the menu's first rows, then DDM's own.
  const before = new Set((await mdmList()).map((d) => d.id));
  const pid = appPid();
  await s.mouse(await mainPart(s, b), (b.t + b.b) / 2, "click");
  const clicked = Date.now();
  let first = 0;
  let last = null;
  const m = await until("the menu's rows", 60000, async () => {
    const p = await s.picks("row");
    if (p && p.rows.length && !first) first = Date.now() - clicked;
    last = p || last;
    if (!p) {
      const l = JSON.parse(JSON.stringify((await s.pill(PILL_LABEL)) || {}));
      if (l.err || /Sent|Protected/.test(l.text || "")) throw new Error(`the button says "${l.text}"`);
    }
    return p && !p.busy && (p.rows.length || p.note) ? p : null;
  }).catch(async (e) => {
    r.notes.push(e.message);
    await shot("menu");
    return last;
  });
  r.clickToRowsMs = first || null;
  if (m && !m.busy) r.clickToDdmMs = Date.now() - clicked;
  if (m && m.list) r.notes.push(`menu offers "${m.list}"`);
  if (site.next) {
    // The address DDM is handed for the video (its Download video window, by "Open in…"): the
    // one the page moved to, never the one before.
    const open = await s.picks("open");
    if (!open) throw new Error("the menu closed");
    await s.mouse(open.open.x, open.open.y, "click");
    const address = await until("the Download video window's address", 20000, () => appWindows(pid).includes(VIDEO_WINDOW) && videoAddress(pid)).catch(() => "");
    appWindows(pid, VIDEO_WINDOW);
    const id = (u) => (u ? new URL(u).searchParams.get("v") : null);
    r.follows = address && id(address) === id(r.page) ? "ok" : `WRONG (${address || "no window"})`;
    r.notes.push(`follows the move: ${r.follows}`);
    return;
  }
  if (!m || !m.rows.length) {
    if (m && m.note) r.notes.push(`menu: ${m.note}`);
    return;
  }
  r.rows = m.rows.map((x) => `${x.name}${x.size ? ` ${x.size}` : ""}`).slice(0, 12);
  // The file the page played, else the smallest row (a sound site's Audio tab first).
  let p = m;
  if (site.audio && p.tabs.some((x) => x.tab === "audio" && !x.selected)) {
    const tab = p.tabs.find((x) => x.tab === "audio");
    await s.mouse(tab.x, tab.y, "click");
    await sleep(500);
    p = (await s.picks("row")) || p;
  }
  const bytes = (x) => {
    const n = /([\d.,]+)\s*(KB|MB|GB|B)/i.exec(x.size || "");
    return n ? Number(n[1].replace(",", "")) * { b: 1, kb: 1024, mb: 1 << 20, gb: 1 << 30 }[n[2].toLowerCase()] : Infinity;
  };
  // (No sizes, a live stream's: the last, its lowest quality.)
  const sized = p.rows.filter((x) => bytes(x) < Infinity);
  const row = p.rows.find((x) => x.key.startsWith("file-")) || (sized.length ? sized.sort((a, c) => bytes(a) - bytes(c))[0] : p.rows[p.rows.length - 1]);
  // The categories' folders there, as a person's are (else Download File Info asks to make one).
  for (const sub of ["Music", "Video", "Compressed", "Documents"]) fs.mkdirSync(path.join(downloads, sub), { recursive: true });
  await sleep(400);
  await s.mouse(row.x, row.y, "click");
  const pickedAt = Date.now();
  r.picked = row.name;
  const got = await until("Download File Info, or the download", 20000, async () => (WIN && fileInfoReady(pid) === true ? "window" : (await mdmList()).some((d) => !before.has(d.id)) ? "list" : null)).catch(() => null);
  // From the pick to DDM taking it (its window, or the download in its list), and from the
  // button's click to then (the menu's wait and this script's own pauses included).
  if (got) {
    r.pickToDdmMs = Date.now() - pickedAt;
    r.clickToStartMs = Date.now() - clicked;
  }
  if (!got) {
    const l = JSON.parse(JSON.stringify((await s.pill(PILL_LABEL)) || {}));
    r.download = `nothing reached DDM ("${l.text}")`;
    return;
  }
  // Its Start Download, once it can be pressed (the window may still be reading the file's size).
  if (got === "window") await until("Start Download pressed", 15000, () => fileInfoReady(pid, true)).catch(() => r.notes.push("Start Download not pressed"));
  const item = await until("the download in DDM's list", 15000, async () => (await mdmList()).find((d) => !before.has(d.id))).catch(() => null);
  if (!item) {
    r.download = "Download File Info, not started";
    return;
  }
  // Complete, failed, or still coming after 60 s (what came so far).
  const end = await until("the download", 60000, async () => {
    const d = (await mdmList()).find((x) => x.id === item.id);
    return d && (d.status === "Complete" || d.status === "Error") ? d : null;
  }).catch(async () => (await mdmList()).find((x) => x.id === item.id));
  const kb = (n) => `${Math.round((n || 0) / 1024)} KB`;
  r.download = !end ? "gone from the list" : end.status === "Complete" ? `OK ${end.file} ${kb(end.downloaded)}` : end.status === "Error" ? `FAILED ${end.error || ""}`.trim() : `${end.status} ${end.file} ${kb(end.downloaded)} of ${end.size ? kb(end.size) : "?"} in 60 s`;
  // Not kept: the next site gets the connection.
  await ipc({ action: "pause", ids: [item.id] }).catch(() => {});
  await ipc({ action: "delete", ids: [item.id] }).catch(() => {});
}
