// What sites' own API answers name for their videos (pagedata/: the hook in the page's world, the
// reader in ours), kept with the tab and handed over with a click. A part of the background:
// background.js loads the parts in order, into one scope.
//
// The app lists the sites (mdm_ipc::page::sites: Facebook, Instagram, TikTok, X, SoundCloud,
// Vimeo), with the answers read there and the servers their media may be on; the host gives the
// list with Options' rules, left out where the button over videos is off (a site listed in
// Options, the browser's own switch). Only there are the two scripts registered (`syncPageData`;
// none in Safari, which runs no script in a page's own world), and only while DDM takes this
// browser's downloads. What they find stays in memory with the tab's media (tab-media.js: the
// session's storage, never the disk), goes with its page (a new document, NAVS_KEPT moves in
// place), and reaches the app only when a click asks for that video: as the streams "the page
// names" beside yt-dlp's look-up (`pageStreamsFor`: its look-up and its window), and as files the
// menu offers at once when the player's own file isn't known (`namedFiles`).

const PAGE_DATA_IDS = ["ddm-page-data-hook", "ddm-page-data-read"];
// What a tab keeps: its newest NAMED_MAX streams, NAMED_TEXT_MAX of manifests' text, for the
// NAMED_TABS tabs that found some last.
const NAMED_MAX = 150;
const NAMED_TEXT_MAX = 512 << 10;
const NAMED_TABS = 4;

// The scripts registered for the sites the rules list now (none while paused).
async function syncPageData() {
  if (SAFARI || !ext.scripting || !ext.scripting.registerContentScripts) return;
  const r = await storedRules();
  const { paused } = await ext.storage.local.get({ paused: false });
  const sites = !paused && r && Array.isArray(r.pageData) ? r.pageData : [];
  const hosts = [...new Set(sites.flatMap((s) => (Array.isArray(s.hosts) ? s.hosts : [])).filter((h) => /^[a-z0-9.-]+$/.test(h)))];
  // Each host with its subdomains (an address's numbers have none).
  const matches = hosts.flatMap((h) => (/^[\d.]+$/.test(h) ? [`*://${h}/*`] : [`*://${h}/*`, `*://*.${h}/*`]));
  let have = [];
  try {
    have = await ext.scripting.getRegisteredContentScripts({ ids: PAGE_DATA_IDS });
  } catch {
    have = [];
  }
  const same = have.length === PAGE_DATA_IDS.length && have.every((s) => JSON.stringify(s.matches) === JSON.stringify(matches));
  if (same) return;
  if (have.length) await ext.scripting.unregisterContentScripts({ ids: have.map((s) => s.id) }).catch(() => {});
  if (!matches.length) return;
  const common = { matches, runAt: "document_start", allFrames: true, persistAcrossSessions: false };
  await ext.scripting
    .registerContentScripts([
      { id: PAGE_DATA_IDS[0], js: ["pagedata/hook.js"], world: "MAIN", ...common },
      { id: PAGE_DATA_IDS[1], js: ["pagedata/find.js", "pagedata/read.js"], ...common },
    ])
    .catch(() => {});
}
ext.storage.onChanged.addListener((changes, area) => {
  if (area === "local" && (changes.rules || changes.paused)) syncPageData().catch(() => {});
});
// As the script starts: the browser forgets them when it closes (registered for this session).
syncPageData().catch(() => {});

// The sites as the host said them: their hosts, and the patterns that are regular expressions;
// none from an older DDM.
function pageDataOf(said) {
  if (!Array.isArray(said)) return [];
  const pattern = (p) => {
    try {
      return typeof p === "string" && p.length <= 500 && Boolean(new RegExp(p));
    } catch {
      return false;
    }
  };
  return said
    .filter((s) => s && typeof s.name === "string" && Array.isArray(s.hosts) && Array.isArray(s.answers) && Array.isArray(s.media))
    .map((s) => ({
      name: s.name.slice(0, 40),
      hosts: s.hosts.filter((h) => typeof h === "string" && /^[a-z0-9.-]{1,253}$/.test(h)),
      answers: s.answers.filter(pattern),
      media: s.media.filter(pattern),
    }))
    .filter((s) => s.hosts.length && s.answers.length && s.media.length)
    .slice(0, 20);
}

// The site of `page` in the rules kept, with its patterns made: {answers, media} or null.
async function pageDataSite(page) {
  const r = await storedRules();
  let host = "";
  try {
    host = new URL(page).hostname.toLowerCase();
  } catch {
    return null;
  }
  const s = r && Array.isArray(r.pageData) ? r.pageData.find((x) => Array.isArray(x.hosts) && x.hosts.some((h) => host === h || host.endsWith(`.${h}`))) : null;
  if (!s) return null;
  try {
    return { media: s.media.map((p) => new RegExp(p)) };
  } catch {
    return null;
  }
}

const NAMED_KINDS = ["file", "hls", "dash"];
const namedNum = (x) => (Number.isFinite(Number(x)) && Number(x) > 0 ? Number(x) : 0);
const namedText = (x, max) => (typeof x === "string" ? x.replace(/[\u0000-\u001f\u007f]+/g, " ").trim().slice(0, max) : "");

// pagedata/read.js: what an answer of the page named. Checked again (the site's own media servers,
// a manifest only under the page's address), kept with the tab.
async function notePageStreams(m, page, sender) {
  const tab = sender.tab || {};
  if (!(tab.id >= 0) || !Array.isArray(m.streams)) return { ok: false };
  const site = await pageDataSite(page);
  if (!site) return { ok: false };
  await mediaBack;
  const kept = media.get(tab.id) || { page: page.split("#")[0], items: [], nav: 0 };
  const now = Date.now();
  const list = (kept.named = kept.named || []);
  const under = `${page.split("#")[0]}#ddm-dash-`;
  for (const s of m.streams.slice(0, NAMED_MAX)) {
    if (!s || typeof s.url !== "string" || s.url.length > URL_MAX || !NAMED_KINDS.includes(s.kind)) continue;
    const manifest = typeof s.manifest === "string" && s.kind === "dash" && s.url.startsWith(under) && s.manifest.length <= 256 << 10 ? s.manifest : "";
    if (!manifest && !site.media.some((r) => r.test(s.url))) continue;
    const old = list.findIndex((o) => o.url === s.url);
    if (old >= 0) list.splice(old, 1);
    list.push({
      url: s.url,
      kind: s.kind,
      ...(namedText(s.video, 100) ? { video: namedText(s.video, 100) } : {}),
      audio: s.audio === true,
      ...(namedText(s.mime, 100) ? { mime: namedText(s.mime, 100) } : {}),
      ...(namedNum(s.width) ? { width: Math.round(namedNum(s.width)) } : {}),
      ...(namedNum(s.height) ? { height: Math.round(namedNum(s.height)) } : {}),
      ...(namedNum(s.bitrate) ? { bitrate: Math.round(namedNum(s.bitrate)) } : {}),
      ...(namedNum(s.duration) ? { duration: namedNum(s.duration) } : {}),
      ...(namedText(s.title, 300) ? { title: namedText(s.title, 300) } : {}),
      ...(typeof s.thumbnail === "string" && /^https:/i.test(s.thumbnail) && s.thumbnail.length <= URL_MAX ? { thumbnail: s.thumbnail } : {}),
      keys: Array.isArray(s.keys) ? s.keys.filter((k) => typeof k === "string" && k.length >= 5 && k.length <= 100).slice(0, 8) : [],
      ...(manifest ? { manifest } : {}),
      frameId: sender.frameId || 0,
      nav: navOf(kept),
      at: now,
    });
  }
  if (list.length > NAMED_MAX) list.splice(0, list.length - NAMED_MAX);
  // The manifests' text within NAMED_TEXT_MAX: the oldest let go first (their streams too).
  let text = list.reduce((n, s) => n + (s.manifest ? s.manifest.length : 0), 0);
  while (text > NAMED_TEXT_MAX) {
    const i = list.findIndex((s) => s.manifest);
    text -= list[i].manifest.length;
    list.splice(i, 1);
  }
  if (!media.has(tab.id)) media.set(tab.id, kept);
  // Only the NAMED_TABS tabs that found some last keep theirs.
  const finders = [...media].filter(([id, t]) => t.named && t.named.length && id !== tab.id).sort((a, b) => (b[1].named.at(-1).at || 0) - (a[1].named.at(-1).at || 0));
  for (const [, t] of finders.slice(NAMED_TABS - 1)) delete t.named;
  keepMedia();
  return { ok: true };
}

// The words a click names its video by: the parts of the post's address and of the player's
// picture's (ids, a file's name), and its length.
function clickWords(m, own) {
  const out = new Set();
  for (const u of [own, m.url, m.poster]) {
    if (typeof u !== "string" || !/^https?:/i.test(u)) continue;
    try {
      const url = new URL(u);
      for (const part of url.pathname.split(/[/._-]/)) if (/^[\w]{5,100}$/.test(part)) out.add(part);
      for (const [, v] of url.searchParams) if (/^[\w-]{5,100}$/.test(v)) out.add(v);
    } catch {
      // Not an address after all.
    }
  }
  return out;
}

// The streams the page named for the video clicked (`m`: video.js's question; `own`: the address
// the app looks up), {streams, manifests}, or null when nothing named ties to it for sure: the
// video whose ids the post's address or the player's picture names (its picture the same file),
// else whose length is the player's, else the page's only one on its own page.
function pageStreamsFor(tabId, m, own) {
  const tab = media.get(tabId);
  const named = ((tab && tab.named) || []).filter((s) => (s.nav || 0) >= navOf(tab) - NAVS_KEPT);
  if (!named.length) return null;
  const groups = new Map();
  for (const s of named) {
    const k = s.video || s.url;
    if (!groups.has(k)) groups.set(k, []);
    groups.get(k).push(s);
  }
  const said = clickWords(m, own);
  const length = namedNum(m.duration);
  const posterFile = typeof m.poster === "string" ? m.poster.split(/[?#]/)[0].split("/").pop() : "";
  const scored = [...groups.values()].map((list) => {
    const keys = new Set(list.flatMap((s) => [...s.keys, s.video || ""]));
    let score = 0;
    if ([...keys].some((k) => said.has(k))) score += 3;
    if (posterFile && posterFile.length >= 8 && list.some((s) => s.thumbnail && s.thumbnail.split(/[?#]/)[0].endsWith(`/${posterFile}`))) score += 3;
    const dur = list.map((s) => s.duration).find(Boolean) || 0;
    if (length && dur && Math.abs(dur - length) <= Math.max(1, length * 0.01)) score += 2;
    return { list, score, dur, here: list.some((s) => (s.nav || 0) === navOf(tab)) };
  });
  scored.sort((a, b) => b.score - a.score);
  const [best, next] = scored;
  const own1 = typeof own === "string" && tab && tab.page && own.split("#")[0] === tab.page;
  // The page's only video, on its own page, whose length can't say otherwise.
  const only = scored.length === 1 && best.here && own1 && !(length && best.dur);
  const sure = (best.score >= 2 && (!next || next.score < best.score)) || only;
  if (!sure) return null;
  const list = best.list.slice(-32);
  return {
    streams: list.map(({ url, kind, video, audio, mime, width, height, bitrate, duration, title, thumbnail }) => ({ url, kind, video, audio, mime, width, height, bitrate, duration, title, thumbnail })),
    manifests: list.filter((s) => s.manifest).map((s) => ({ url: s.url, text: s.manifest })),
  };
}

// The files the page named for the video clicked, as the menu's file rows (played.js videoFiles):
// [{url, mime, size, height, own, name}], the best first; [] when none ties to it for sure.
function namedFiles(tabId, m, own) {
  const n = pageStreamsFor(tabId, m, own);
  const audio = m.kind === "audio";
  return ((n && n.streams) || [])
    .filter((s) => s.kind === "file" && Boolean(s.audio) === audio)
    .map((s) => ({ url: s.url, mime: s.mime || "", size: 0, height: audio ? null : linesOf(s.width, s.height), own: false, name: s.title || "" }));
}
