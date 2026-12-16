// Media detection: the media each tab loaded (#38), kept across the script's stops, and what a
// stream's manifest says. A part of the background: background.js loads the parts in order, into
// one scope.

// ---- the media a tab loaded (#38) ------------------------------------------------------------

// What the tab's pages loaded that can be downloaded, per tab, in the order seen: streams'
// manifests (HLS .m3u8, DASH .mpd; a master playlist comes before its variants) and plain video
// and sound files (a <video>'s or <audio>'s own file, or a large whole file a player fetched). The
// download button over a video, and the right-click menu on one, send the stream its frame loaded
// first (`streamFor`): a player that plays from a blob: has no address of its own, and yt-dlp
// reads the manifest (qualities, separate audio). "Download all videos and audio with DDM" adds
// the files the tab played (`playedFiles`). Segments and byte ranges are pieces of a stream, never
// kept. Bounded: MEDIA_MAX per tab, MEDIA_TABS tabs; forgotten when the tab goes to another page
// or closes.
const media = new Map(); // tab id -> {page, items: [{url, kind, frameId, mime, size}], maybe}
const MEDIA_MAX = 60;
const MEDIA_TABS = 50;
const URL_MAX = 8192;
// A player's own fetch of a whole file is listed from this size (smaller ones are pieces).
const FETCHED_MIN = 1 << 20;
// Less than this of a single file, played by the page itself: a page's sound effect (mediaKind).
const SOUND_MIN = 64 << 10;
const MANIFEST = /\.(m3u8|mpd)(?:[?#]|$)/i;
const SEGMENT_TYPE = /^(video\/mp2t|video\/iso\.segment|audio\/iso\.segment)$/;
const SEGMENT_EXT = /\.(ts|m4s|m4f|cmfv|cmfa|cmft)$/;
const MEDIA_EXT = /\.(mp4|m4v|webm|mkv|mov|avi|wmv|flv|f4v|3gp|3g2|ogv|mpg|mpeg|mp3|m4a|m4b|aac|ogg|oga|opus|flac|wav|wma|weba|mka|aif|aiff|amr|alac)$/;
const AUDIO_EXT = /^(mp3|m4a|m4b|aac|oga|ogg|opus|flac|wav|wma|weba|mka|aif|aiff|amr|alac)$/;
// The types a manifest is sometimes served as, besides its own (#171): plain text, no type, a
// file's, XML. Such an answer is only noted (`maybe`, MAYBE_MAX a tab), never listed unread.
const MAYBE_TYPE = /^(text\/plain|(application|binary)\/octet-stream|(application|text)\/xml|)$/;
const MAYBE_MAX = 20;
// A manifest's own types: HLS's (Apple's and the x- ones), DASH's (and its older video/ name).
const MANIFEST_TYPE = /mpegurl|dash\+xml|dash\.mpd/;
const MANIFEST_MAX = 2 << 20;

const pathOf = (url) => url.split(/[?#]/)[0];
const headerOf = (d, name) => ((d.responseHeaders || []).find((h) => h.name.toLowerCase() === name) || {}).value || "";

// A page that moves in place (history.pushState: YouTube, X, TikTok, SoundCloud) keeps what it
// loaded: its player may play on what came before (X's post opened from its feed plays the stream
// the feed loaded). Each move counts (`nav`); what was seen before it counts only where it is tied
// to the player (its poster's id, its length), never as this page's own, and goes after NAVS_KEPT
// more moves. A new document (its page's HTML loaded in the tab) starts again from nothing.
const NAVS_KEPT = 3;
const navOf = (tab) => (tab && tab.nav) || 0;
// Seen on the page as it is now (since its last move).
const isHere = (tab, it) => (it.nav || 0) === navOf(tab);

// What a response the tab got is, for the list: {kind: "hls" | "dash" | "video" | "audio", mime,
// size}, or null (not media, a segment, a piece of a file, too small to be a file of its own).
function mediaKind(d) {
  if (d.tabId < 0 || !/^https?:/i.test(d.url) || d.url.length > URL_MAX) return null;
  if (d.statusCode && (d.statusCode < 200 || d.statusCode > 299)) return null;
  const mime = headerOf(d, "content-type").split(";")[0].trim().toLowerCase();
  const path = pathOf(d.url).toLowerCase();
  // The address says manifest, the type says it isn't: a page or JSON that names one (SVT Play's
  // switcher answers .../dash-full.mpd with JSON naming the real manifest; loaded first, it went
  // to the app and yt-dlp found no video in it, #377). Read before believed, like any `maybe`.
  if (/\.(m3u8|mpd)$/.test(path) && !MANIFEST_TYPE.test(mime) && !MAYBE_TYPE.test(mime)) {
    return Number(headerOf(d, "content-length")) > MANIFEST_MAX ? null : { kind: "maybe", mime, size: 0 };
  }
  if (/\.m3u8$/.test(path) || /mpegurl/.test(mime)) return { kind: "hls", mime, size: 0 };
  if (/\.mpd$/.test(path) || /dash\+xml/.test(mime)) return { kind: "dash", mime, size: 0 };
  if (SEGMENT_TYPE.test(mime) || SEGMENT_EXT.test(path)) return null;
  const ext = (MEDIA_EXT.exec(path) || [])[1] || "";
  // Maybe a manifest whose address and type don't say so (#171): a player's own small text or
  // untyped answer, read only when a stream is asked for and none is known (`sniffTab`).
  if (d.type !== "media" && !ext && MAYBE_TYPE.test(mime) && d.statusCode !== 206 && !headerOf(d, "content-range")) {
    const len = Number(headerOf(d, "content-length"));
    return len > MANIFEST_MAX ? null : { kind: "maybe", mime, size: 0 };
  }
  const whole = Number(headerOf(d, "content-length"));
  // A <video>'s own playlist, played by the browser itself (Chrome's and Safari's own HLS player:
  // `<video src=playlist>`), served whole under a type that doesn't say so and an address with no
  // extension (`/aes/0/<hex>`, application/octet-stream): noted as a possible manifest, read
  // before it is believed, never offered as a file of its own (the menu's file row led to the
  // plain engine on the playlist). One this small that isn't is a page's short sound (below),
  // dropped once read; a media file comes in ranges (206), or is larger. One of no length said
  // is noted as the file it was before, and read when a player plays it (playedStream).
  if (d.type === "media" && !ext && MAYBE_TYPE.test(mime) && d.statusCode !== 206 && !headerOf(d, "content-range") && whole > 0 && whole < SOUND_MIN) {
    return { kind: "maybe", mime, size: 0, element: true };
  }
  // A page's own short sound (a click, a voice-search chime: 6 kB on YouTube in Edge), not media
  // anyone came for: the list would show nothing else on a page whose video is streamed.
  if (d.type === "media" && whole > 0 && whole < SOUND_MIN) return null;
  const typed = /^(video|audio)\//.test(mime) || mime === "application/ogg";
  const untyped = !mime || /^(application|binary)\/octet-stream$/.test(mime);
  // A media element's own answer is media whatever its address and however little its server says
  // (`<audio src="/play?id=5">` served as a file, or with no type): `typeless`, a sound or a picture
  // as the element that plays it says (videoFiles takes it for either).
  const element = d.type === "media" && untyped && !ext;
  if (!typed && !(ext && untyped) && !element) return null;
  // The whole file's size: a range's total, else the length of a whole answer.
  const range = headerOf(d, "content-range");
  const total = /\/\s*(\d+)\s*$/.exec(range);
  const size = total ? Number(total[1]) : d.statusCode === 206 ? 0 : Number(headerOf(d, "content-length")) || 0;
  // A stream with no end (a radio station's, from Icecast or SHOUTcast: no length, its station
  // named in icy-name): kept with that name, which names its file.
  const station = headerOf(d, "icy-name") || (headerOf(d, "icy-br") || headerOf(d, "icy-metaint") ? " " : "");
  const live = Boolean(station) && !range && !whole;
  const name = live ? String(station).replace(/[\u0000-\u001f\u007f]+/g, " ").replace(/\s+/g, " ").trim().slice(0, 100) : "";
  // A <video>'s or <audio>'s own file comes in ranges. A player's fetch of a small file, or of a
  // piece its address names (?bytestart=), is a piece of a stream. Its fetch of a range of a large
  // file (the Range in its header, the whole file's size in the answer's) is of that file:
  // TikTok's player fetches its MP4 so, 45 kB at a time, remuxing it for a MediaSource. Such a
  // file is `ranged`: a DASH stream's own files come the same way (a picture without its sound),
  // so it is offered only once its header says it is the clicked player's whole video
  // (videoFiles), never listed unread.
  if (d.type !== "media" && (/[?&](range|bytestart|byterange)=/i.test(d.url) || size < FETCHED_MIN)) return null;
  const audio = mime.startsWith("audio/") || (!mime.startsWith("video/") && AUDIO_EXT.test(ext));
  const ranged = d.type !== "media" && (d.statusCode === 206 || Boolean(range));
  return {
    kind: audio ? "audio" : "video",
    mime: element ? "" : mime,
    size,
    ...(ranged ? { ranged: true } : {}),
    ...(element && !audio ? { typeless: true } : {}),
    ...(live ? { live: true } : {}),
    ...(name ? { name } : {}),
  };
}

const isStream = (it) => it.kind === "hls" || it.kind === "dash";
// The folder a manifest's pieces are in ("https://cdn/v/"), or null for a site's root (every
// file of the site would be its piece).
function folderOf(url) {
  const p = pathOf(url);
  const dir = p.slice(0, p.lastIndexOf("/") + 1);
  return /^https?:\/\/[^/]+\/.+/i.test(dir) ? dir : null;
}

function noteMedia(d, found) {
  const tab = media.get(d.tabId) || { page: null, items: [], nav: 0 };
  const now = Date.now();
  // The same file again (a player's next range of it: TikTok's 45 kB at a time, a <video>'s
  // seeks): one file, seen once more, and of this page now (one that moved in place, below).
  const old = tab.items.find((it) => it.url === d.url);
  if (old) {
    if (found.size && !old.size) old.size = found.size;
    old.seen = now;
    old.hits = (old.hits || 1) + 1;
    old.nav = navOf(tab);
    return;
  }
  // A file in a stream's own folder is one of its pieces (a DASH init segment, a fragment).
  const inStream = (it) => isStream(it) && folderOf(it.url) && d.url.startsWith(folderOf(it.url));
  if (!isStream(found) && tab.items.some(inStream)) return;
  // A playlist in a folder under a stream's own, with the same video id, is its variant (X:
  // …/amplify_video/<id>/pl/<token>.m3u8, then …/pl/avc1/480x270/….m3u8 and …/pl/mp4a/…): not
  // noted apart, or a feed's many would push out its masters.
  const variantOf = (it) => {
    const [top, mine] = [folderOf(it.url), folderOf(d.url)];
    return isStream(it) && top && mine && mine !== top && mine.startsWith(top) && [...idsIn(it.url)].some((id) => idsIn(d.url).has(id));
  };
  if (isStream(found) && tab.items.some(variantOf)) return;
  tab.items.push({
    url: d.url,
    kind: found.kind,
    frameId: d.frameId || 0,
    mime: found.mime,
    size: found.size,
    ...(found.ranged ? { ranged: true } : {}),
    ...(found.typeless ? { typeless: true } : {}),
    ...(found.live ? { live: true } : {}),
    ...(found.name ? { name: found.name } : {}),
    ...(found.drm ? { drm: true } : {}),
    // When it was first and last seen, and on which of the page's places (`nav`).
    at: now,
    seen: now,
    hits: 1,
    nav: navOf(tab),
  });
  // A stream or a player's file seen first: the frame's button may show at once (streamSeen).
  if (typeof d.tabId === "number" && !found.drm && (isStream(found) || !found.ranged)) streamSeen(d.tabId, d.frameId || 0);
  // Over the cap: the oldest go, but each frame's first stream stays (the button sends it).
  while (tab.items.length > MEDIA_MAX) {
    const firsts = new Set();
    const i = tab.items.findIndex((it) => {
      if (!isStream(it) || firsts.has(it.frameId)) return true;
      firsts.add(it.frameId);
      return false;
    });
    tab.items.splice(Math.max(i, 0), 1);
  }
  // The tab seen last goes last; the least recent ones go past MEDIA_TABS.
  media.delete(d.tabId);
  media.set(d.tabId, tab);
  for (const id of media.keys()) {
    if (media.size <= MEDIA_TABS) break;
    media.delete(id);
  }
  keepMedia();
}

// A response that may be a manifest (#171), noted apart: the newest MAYBE_MAX of the tab. A
// <video>'s own (`element`: the browser's own HLS player) is read, as the others, only when asked:
// the button's stream (sniffTab), the menu's files and the hand-over (playedStream).
function noteMaybe(d, found) {
  const tab = media.get(d.tabId) || { page: null, items: [] };
  if (tab.items.some((it) => it.url === d.url)) return;
  tab.maybe = (tab.maybe || []).filter((m) => m.url !== d.url);
  tab.maybe.push({ url: d.url, frameId: d.frameId || 0, mime: found.mime, ...(found.element ? { element: true } : {}) });
  if (tab.maybe.length > MAYBE_MAX) tab.maybe.splice(0, tab.maybe.length - MAYBE_MAX);
  if (!media.has(d.tabId)) {
    media.set(d.tabId, tab);
    for (const id of media.keys()) {
      if (media.size <= MEDIA_TABS) break;
      media.delete(id);
    }
  }
  keepMedia();
}

// What a text starts as: an HLS playlist ("hls"), a DASH manifest ("dash"), or neither ("").
function manifestKind(text) {
  const t = String(text).replace(/^﻿/, "").trimStart();
  if (t.startsWith("#EXTM3U")) return "hls";
  // An XML declaration, comments, then the MPD element (with a namespace prefix or not).
  if (/^(?:<\?xml[^>]*\?>\s*)?(?:<!--[\s\S]*?-->\s*)*<(?:[\w-]+:)?MPD[\s>/]/.test(t)) return "dash";
  return "";
}

// A possible manifest is read for its start alone (SNIFF_BYTES), in the frame that loaded it, the
// browser's cache first, as its player got it (sniffTab; in-frame.js frameRead): what it is
// (`manifestKind`; `drm` when that start already says it is copy-protected), or none (refused,
// too slow, not a manifest).
const SNIFF_BYTES = 4096;
const SNIFF_MS = 5000;

// The tab's possible manifests read, those of `frames` only (a Set of frame ids, or null: all),
// each once: the ones that are become its streams, in the order they were loaded. One reading at
// a time per tab: a second ask waits for the first.
const sniffing = new Map();
function sniffTab(tabId, frames) {
  const run = async () => {
    const tab = media.get(tabId);
    if (!tab || !tab.maybe || !tab.maybe.length) return;
    const asked = tab.maybe.filter((m) => !frames || frames.has(m.frameId));
    if (!asked.length) return;
    tab.maybe = tab.maybe.filter((m) => !asked.includes(m));
    // Read in the frame that loaded them first (in-frame.js: a playlist its server answers once,
    // or the page alone, as the player got it), the rest from here.
    const heads = new Map();
    const ids = [...new Set(asked.map((m) => m.frameId))];
    const read = await Promise.all(ids.map((f) => frameRead(asked.filter((m) => m.frameId === f).map((m) => m.url), tabId, f, { ms: SNIFF_MS, max: SNIFF_BYTES, head: true }).catch(() => [])));
    for (const h of read.flat()) heads.set(h.url, h.text);
    const kinds = asked.map((m) => {
      const head = heads.get(m.url) || "";
      const kind = manifestKind(head);
      return { kind, ...(kind && manifestProtected(head) ? { drm: true } : {}) };
    });
    // The tab went to another page meanwhile: its old page's answers don't count.
    if (media.get(tabId) !== tab) return;
    asked.forEach((m, i) => {
      const k = kinds[i];
      if (k.kind) noteMedia({ tabId, url: m.url, frameId: m.frameId }, { kind: k.kind, mime: m.mime, size: 0, ...(k.drm ? { drm: true } : {}) });
    });
    keepMedia();
  };
  const next = (sniffing.get(tabId) || Promise.resolve()).then(run, run);
  sniffing.set(tabId, next);
  next.finally(() => sniffing.get(tabId) === next && sniffing.delete(tabId)).catch(() => {});
  return next;
}

// Is `url` (a player's own address: its `src`) a stream's manifest? Known as one, or one of the
// tab's possible manifests read now (its start, in its frame, as sniffTab reads them): one that
// is becomes the tab's stream (its texts, its keys, the button's stream follow), never a file of
// its own (the browser's own HLS player plays `<video src=playlist>`, an address with no
// extension under a type that doesn't say). One reading per address at a time.
const playedReads = new Map(); // url -> Promise<boolean>
async function playedStream(tabId, frameId, url) {
  if (!/^https?:/i.test(url || "") || tabId === undefined || tabId === null) return false;
  await mediaBack;
  const tab = media.get(tabId);
  if (!tab) return false;
  const it = tab.items.find((x) => x.url === url);
  // A <video>'s own answer of no length said, noted as its file: it may be its playlist too.
  const unread = it && it.typeless && !it.size && !it.read;
  if (it && !unread) return isStream(it);
  const maybe = it ? { frameId: it.frameId, mime: "" } : (tab.maybe || []).find((m) => m.url === url);
  if (!maybe) return false;
  if (playedReads.has(url)) return playedReads.get(url);
  const read = (async () => {
    const [h] = await frameRead([url], tabId, maybe.frameId ?? frameId, { ms: SNIFF_MS, max: SNIFF_BYTES, head: true }).catch(() => []);
    const head = (h && h.text) || "";
    const kind = manifestKind(head);
    if (media.get(tabId) !== tab) return false;
    tab.maybe = (tab.maybe || []).filter((m) => m.url !== url);
    if (it) {
      it.read = true;
      if (kind) tab.items = tab.items.filter((x) => x !== it);
    }
    // One that isn't: a short sound (a maybe), or the file it was noted as.
    if (kind) noteMedia({ tabId, url, frameId: maybe.frameId }, { kind, mime: maybe.mime, size: 0, ...(manifestProtected(head) ? { drm: true } : {}) });
    keepMedia();
    return Boolean(kind);
  })();
  playedReads.set(url, read);
  read.then(() => playedReads.delete(url), () => playedReads.delete(url));
  return read;
}

// A page the browser prerenders in a tab, ahead of a click that may never come (Chromium's
// speculation rules: documentLifecycle "prerender", its main frame not frame 0): what it loads is
// kept apart (`pre:<tab>`), never in place of what the page shown loaded; it becomes the tab's
// when the page is shown (`activated`), its main frame then frame 0.
const preKey = (tabId) => `pre:${tabId}`;
const prerendering = (d) => d.documentLifecycle === "prerender" || (d.type === "main_frame" && d.frameId > 0);

// An answer the tab got (or a service worker's for it: sent.js requestTab): a new document, media.
function noteResponse(d) {
  if (d.type === "main_frame" || d.type === "sub_frame") {
    const type = (d.responseHeaders || []).find((h) => h.name.toLowerCase() === "content-type");
    if (d.statusCode === 200 && type && /^\s*(text\/html|application\/xhtml)/i.test(type.value || "")) {
      forget(loadedPages, 120000);
      loadedPages.set(d.url, { at: Date.now() });
      // A new document in the tab: what the last one loaded goes. A prerendered one waits apart.
      if (d.type === "main_frame" && d.tabId >= 0) {
        mediaBack.then(() => (prerendering(d) ? newDocument(preKey(d.tabId), d.url, d.frameId) : newDocument(d.tabId, d.url, undefined, d.timeStamp)));
      }
    }
    return;
  }
  const found = mediaKind(d);
  if (!found) return;
  const at = prerendering(d) ? { ...d, tabId: preKey(d.tabId) } : d;
  mediaBack.then(() => (found.kind === "maybe" ? noteMaybe(at, found) : noteMedia(at, found)));
}

if (ext.webRequest && ext.webRequest.onResponseStarted) {
  ext.webRequest.onResponseStarted.addListener(noteResponse, { urls: ["<all_urls>"], types: ["main_frame", "sub_frame", "xmlhttprequest", "media", "other"] }, [
    "responseHeaders",
  ]);
}
ext.tabs.onRemoved.addListener((id) =>
  mediaBack.then(() => {
    media.delete(preKey(id));
    if (media.delete(id)) keepMedia();
  }),
);

// The tab loaded a new document at `url`, its answer begun at `since`: nothing of the last one's
// is kept, nor what its requests carried (sent.js). `frame`: a prerendered page's main frame.
function newDocument(tabId, url, frame, since) {
  media.set(tabId, { page: url.split("#")[0], items: [], nav: 0, ...(frame ? { frame } : {}) });
  if (typeof tabId === "number") dropSent(tabId, since);
  keepMedia();
}

// The page prerendered in tab `id` shown at `page`: what it loaded is the tab's, its main frame's
// as frame 0's. False when none was prerendered for that address.
function activated(id, page) {
  const pre = media.get(preKey(id));
  if (!pre || pre.page !== page) return false;
  media.delete(preKey(id));
  const top = (f) => (f === pre.frame ? 0 : f);
  media.set(id, {
    page,
    nav: 0,
    items: pre.items.map((it) => ({ ...it, frameId: top(it.frameId) })),
    maybe: (pre.maybe || []).map((m) => ({ ...m, frameId: top(m.frameId) })),
  });
  // Its documents (sent.js): the prerendered page's main frame is the tab's top one now.
  docs.set(id, (docs.get(id) || []).filter((x) => x.frameId === pre.frame).map((x) => ({ ...x, frameId: 0 })));
  dropSent(id);
  keepMedia();
  return true;
}

// Another address in the tab (not a move to a part of the page, #part). With no new document
// loaded for it, the page moved in place: what it loaded stays, as before the move (NAVS_KEPT).
// A prerendered page shown takes the tab's place (`activated`).
ext.tabs.onUpdated.addListener((id, change) => {
  if (!change.url) return;
  mediaBack.then(() => {
    const page = change.url.split("#")[0];
    if (activated(id, page)) return;
    const tab = media.get(id);
    if (tab && tab.page === page) return;
    if (!tab) {
      media.set(id, { page, items: [], nav: 0 });
      return keepMedia();
    }
    tab.page = page;
    tab.nav = navOf(tab) + 1;
    tab.items = tab.items.filter((it) => (it.nav || 0) >= tab.nav - NAVS_KEPT);
    // What the page's own answers named (page-data.js) goes the same way.
    if (tab.named) tab.named = tab.named.filter((it) => (it.nav || 0) >= tab.nav - NAVS_KEPT);
    tab.maybe = [];
    delete tab.drm;
    keepMedia();
  });
});

// The tab started or stopped making sound (the browser's speaker icon on it): video.js is told in
// the frames whose players loaded media on this page, the most recent first (else the top frame),
// so a player with nothing to point at (a music site's `new Audio()`, a hidden <audio>, sound
// a page decodes itself) gets the button on its bar (video.js `heard`). `media`: that frame loaded
// something to offer.
const AUDIBLE_FRAMES = 3;
function tellAudible(tabId, on) {
  const tab = media.get(tabId);
  const frames = new Map();
  for (const it of (tab && tab.items) || []) {
    if (isHere(tab, it)) frames.set(it.frameId, Math.max(frames.get(it.frameId) || 0, it.seen || 0));
  }
  const order = [...frames].sort((a, b) => b[1] - a[1]).map(([f]) => f).slice(0, AUDIBLE_FRAMES);
  if (!order.includes(0)) order.push(0);
  for (const frameId of order) {
    try {
      Promise.resolve(ext.tabs.sendMessage(tabId, { type: "ddm-audible", on, media: frames.has(frameId) }, { frameId })).catch(() => {});
    } catch {
      // No script of ours in that frame (a page extensions may not read).
    }
  }
}
ext.tabs.onUpdated.addListener((id, change) => {
  if (typeof change.audible !== "boolean" || !ext.tabs.sendMessage) return;
  mediaBack.then(() => tellAudible(id, change.audible));
});

// Kept in the session's storage (memory only, gone with the browser): the browser stops this
// script when idle, and a tab's player loaded its stream long before it is asked for. Read back
// once at start, merged with what was seen meanwhile; everything else waits for it.
const session = ext.storage.session;
let keeping = null;
function keepMedia() {
  if (!session || keeping) return;
  keeping = setTimeout(() => {
    keeping = null;
    session.set({ media: [...media] }).catch(() => {});
  }, 200);
}
const mediaBack = session
  ? session
      .get({ media: [] })
      .then((v) => {
        for (const [id, kept] of v.media || []) {
          const now = media.get(id);
          const fresh = ((now && now.items) || []).filter((s) => !kept.items.some((o) => o.url === s.url));
          const maybe = [...(kept.maybe || []), ...((now && now.maybe) || [])].filter((m, i, all) => all.findIndex((o) => o.url === m.url) === i);
          media.set(id, { ...kept, page: (now && now.page) || kept.page, items: [...kept.items, ...fresh].slice(-MEDIA_MAX), maybe: maybe.slice(-MAYBE_MAX) });
        }
      })
      .catch(() => {})
  : Promise.resolve();

// The long numbers (10 digits or more) in an address's path: a video's id, which its player's
// poster and its stream often both carry (X: pbs.twimg.com/ext_tw_video_thumb/<id>/pu/img/… and
// video.twimg.com/ext_tw_video/<id>/pu/pl/….m3u8).
function idsIn(url) {
  try {
    return new Set(new URL(url).pathname.match(/\d{10,}/g) || []);
  } catch {
    return new Set();
  }
}

// Of `list` (streams, in the order loaded), the one whose address shares an id with the player's
// `poster`, or null: the master playlist (highest in its folders: its variants sit below it), the
// first loaded of equals. Never the variant the player plays (it starts at the lowest).
function posterStream(list, poster) {
  const ids = idsIn(poster);
  if (!ids.size) return null;
  const depth = (s) => pathOf(s.url).split("/").length;
  return list.filter((s) => [...idsIn(s.url)].some((id) => ids.has(id))).reduce((best, s) => (!best || depth(s) < depth(best) ? s : best), null);
}

// The stream a frame's player loaded first (its master playlist), else the tab's: of the page as
// it is now (a stream seen before it moved in place is another video's, unless tied: streamPlayed).
// Never one known to be copy-protected. Whether there is one at all (streamFor): which one is
// sent is the page's main one (streamMain).
function streamOf(sender) {
  const tab = (sender.tab && media.get(sender.tab.id)) || { items: [] };
  const list = tab.items.filter((it) => isStream(it) && isHere(tab, it) && !it.drm);
  const mine = list.find((s) => s.frameId === sender.frameId);
  return (mine || list[0] || {}).url || "";
}

// A stream's length in seconds, as its manifest says (fetched again as `probe` does, kept): a DASH
// manifest's duration; an HLS master playlist's first variant's, or a media playlist's, pieces
// added up. 0 when it doesn't say (a live stream, a refusal, 1.5 s gone).
const lengths = new Map();
const LENGTHS_MAX = 200;
async function streamLength(item, tabId) {
  if (lengths.has(item.url)) return lengths.get(item.url);
  const text = async (url) => {
    // In the frame that loaded it, as its player got it (in-frame.js).
    if (tabId >= 0) return ((await frameRead([url], tabId, item.frameId, { ms: 1500 }))[0] || { text: "" }).text;
    const r = await withTimeout(fetch(url, { credentials: "include" }), 1500);
    if (!r.ok || Number(r.headers.get("content-length")) > MANIFEST_MAX) return "";
    const t = await withTimeout(r.text(), 1500);
    return t.length > MANIFEST_MAX ? "" : t;
  };
  let seconds = 0;
  // Its text read (one that wasn't, too slow or refused, isn't kept: the next question reads again).
  let read = false;
  try {
    let t = await text(item.url);
    if (manifestProtected(t)) item.drm = true;
    if (item.kind === "dash") {
      const mpd = (/<(?:\w+:)?MPD\b[^>]*>/.exec(t) || [""])[0];
      if (!/type\s*=\s*["']dynamic/.test(mpd)) seconds = isoSeconds((/mediaPresentationDuration\s*=\s*["']([^"']*)/.exec(mpd) || [])[1]);
    } else {
      const lines = t.split(/\r?\n/).map((l) => l.trim());
      const at = lines.findIndex((l) => l.startsWith("#EXT-X-STREAM-INF:"));
      const variant = at >= 0 ? lines.slice(at + 1).find((l) => l && !l.startsWith("#")) : "";
      if (variant) t = await text(new URL(variant, item.url).href);
      // A variant's own keys say it too (a master names none of them).
      if (manifestProtected(t)) item.drm = true;
      if (/#EXT-X-ENDLIST/.test(t)) seconds = [...t.matchAll(/#EXTINF:\s*([\d.]+)/g)].reduce((n, m) => n + Number(m[1]), 0);
    }
    read = Boolean(t);
  } catch {
    seconds = 0;
  }
  if (!read) return seconds;
  lengths.set(item.url, seconds);
  for (const k of lengths.keys()) {
    if (lengths.size <= LENGTHS_MAX) break;
    lengths.delete(k);
  }
  return seconds;
}

// The stream the player of `want` plays, of the tab's (its frame's first): the one whose address
// shares an id with its `poster` (X: a post's and a promoted one under it, in no set order), else,
// of several (`strict`: of any), the one alone as long as the player (`duration`, half a second
// or 1%), else (not `strict`) the frame's first. `strict` (a video in a feed or a post: the feed's
// first stream may be another video's): "" rather than a guess.
async function streamPlayed(sender, { poster = "", duration = 0, strict = false }) {
  const tab = (sender.tab && media.get(sender.tab.id)) || { items: [] };
  const every = tab.items.filter(isStream);
  // This page's, and those seen before it moved in place (its player may play on with one of
  // them): those only by its poster or its length, never as the frame's first.
  const list = every.filter((s) => isHere(tab, s));
  const before = every.filter((s) => !isHere(tab, s) && s.frameId === sender.frameId);
  const own = list.filter((s) => s.frameId === sender.frameId);
  const named = posterStream(own, poster) || posterStream(list, poster) || posterStream(before, poster);
  if (named) return named.drm ? "" : named.url;
  const want = positive(duration);
  const fit = async (among) => {
    const seconds = await Promise.all(among.map((s) => streamLength(s, sender.tab && sender.tab.id)));
    const fits = among.filter((s, i) => Math.abs(seconds[i] - want) <= Math.max(0.5, want * 0.01));
    if (fits.length < 2) return fits[0] || null;
    // A master playlist and its variant are as long: one video, the master's.
    const masters = await mastersOf(fits, sender.tab && sender.tab.id);
    return masters.length === 1 ? masters[0] : null;
  };
  const among = (own.length ? own : list).slice(-8);
  if (want && (strict ? among.length : among.length > 1)) {
    const one = await fit(among);
    if (one) return one.drm ? "" : one.url;
  }
  if (want && !among.length && before.length) {
    const one = await fit(before.slice(-8));
    if (one) return one.drm ? "" : one.url;
  }
  if (strict) return "";
  const main = await mainStream(own.length ? own : list, sender.tab && sender.tab.id);
  return !main || main.drm ? "" : main.url;
}

// Of `list` (a tab's streams), those no other one of it names: a master playlist names its
// variants and its sound's, often kept in its own folder (noted apart: noteMedia knows a variant
// only by a folder under its master's). As the frame read them (in-frame.js streamTexts).
async function mastersOf(list, tabId) {
  const named = new Set();
  for (const it of list.filter((x) => x.kind === "hls")) {
    const [top] = await withTimeout(streamTexts(it.url, tabId, it.frameId), 3000).catch(() => []);
    if (top && /#EXT-X-STREAM-INF:/.test(top.text)) for (const u of hlsNames(top.text, top.at).lists) named.add(u);
  }
  return list.filter((it) => !named.has(it.url));
}

// ---- the page's main video (#main) --------------------------------------------------------------
// A page that loads several videos (adverts, a trailer or a preview, the film itself) has one the
// person came for. It is told apart the same way on every site, by what was caught of each: the
// longest first (a film runs longer than what plays around it; a file whose length isn't known, by
// its size, as long as it would play at MAIN_RATE); a short clip (under CLIP_SECONDS, or a muted
// picture that loops: an advert, a preview) after every other; else in the order loaded. A list of
// them puts it first; what sends one video of the page sends it.
const CLIP_SECONDS = 60;
// Bytes a second a size counts as (4 Mbit/s, a high-definition video's): on the short side, so a
// file known only by its size goes before one whose length is known only when it is far larger
// (a 1.5 GB film: 50 minutes; a 40 MB trailer: 80 seconds).
const MAIN_RATE = 500000;
// The streams read for their length at most, the newest the tab loaded.
const MAIN_READ = 20;

// What is known of a video for that ({seconds, size, clip}; 0 or none where not known): `clip`,
// said or by its length; `long`, its length, else as long as its size would play.
function mainFacts(f) {
  const seconds = positive(f && f.seconds) || 0;
  const size = positive(f && f.size) || 0;
  return { clip: Boolean(f && f.clip) || (seconds > 0 && seconds < CLIP_SECONDS), long: seconds || size / MAIN_RATE };
}

// `list` main first (a new array); `facts[i]` (mainFacts) is what is known of `list[i]`.
function mainOrder(list, facts) {
  return list
    .map((it, i) => ({ it, i, f: mainFacts(facts && facts[i]) }))
    .sort((a, b) => a.f.clip - b.f.clip || b.f.long - a.f.long || a.i - b.i)
    .map((x) => x.it);
}

// `list` as a list of a page's files shows it (the Link grabber's): its main video first (of those
// `isVideo` says are videos, by mainOrder; never a short clip), the others in the page's order,
// short clips last. A page of songs or episodes keeps its order.
function mainFirst(list, facts, isVideo) {
  const f = list.map((_, i) => mainFacts(facts && facts[i]));
  const videos = list.map((_, i) => i).filter((i) => isVideo(list[i]));
  const [main] = mainOrder(
    videos,
    videos.map((i) => facts && facts[i]),
  );
  const rest = list.map((_, i) => i).filter((i) => i !== main || f[i].clip);
  const top = main !== undefined && !f[main].clip ? [main] : [];
  return [...top, ...rest.filter((i) => !f[i].clip), ...rest.filter((i) => f[i].clip)].map((i) => list[i]);
}

// Of `list` (a tab's streams, in the order loaded), the main one (mainOrder, by each one's length
// as its manifest says: streamLength), or null: the first loaded where only one is there or none
// says its length. Masters only (mastersOf): a variant or a sound's playlist noted apart is as
// long as its master, or a little longer. It may be copy-protected (read so meanwhile): its caller
// sends none then, never another of the page's in its place (an advert).
async function mainStream(list, tabId) {
  const recent = list.slice(-MAIN_READ);
  if (recent.length < 2) return recent[0] || null;
  const masters = await mastersOf(recent, tabId);
  const among = masters.length ? masters : recent;
  if (among.length < 2) return among[0] || null;
  const seconds = await Promise.all(among.map((s) => streamLength(s, tabId)));
  return mainOrder(
    among,
    seconds.map((n) => ({ seconds: n })),
  )[0];
}

// The page's main stream (mainStream) of those streamOf chooses from: the frame's own, else the
// tab's; `anyFrame`, the tab's whichever frame loaded them (the toolbar's item: the tab's video,
// its player maybe in a frame of its own beside the page's adverts).
async function streamMain(sender, anyFrame = false) {
  const tab = (sender.tab && media.get(sender.tab.id)) || { items: [] };
  const list = tab.items.filter((it) => isStream(it) && isHere(tab, it));
  const mine = anyFrame ? [] : list.filter((s) => s.frameId === sender.frameId);
  const main = await mainStream(mine.length ? mine : list, sender.tab && sender.tab.id);
  return !main || main.drm ? "" : main.url;
}

// The same for a player that plays from a blob: (asked by the button over it or the right-click
// menu), reading the tab's possible manifests when no stream is known (#171): the frame's own
// first, then the tab's other frames'. With `want` (the button's: the player's poster and
// length; `strict` in a feed), the stream that player plays (streamPlayed), and in a feed none is
// read: only what the tab already knows as streams counts. Else the page's main one (streamMain;
// `anyFrame`: of the whole tab's).
async function streamFor(sender, want = null, anyFrame = false) {
  const tabId = sender.tab && sender.tab.id;
  if (want && want.strict) return streamPlayed(sender, want);
  if (tabId === undefined || tabId === null) return streamOf(sender);
  const frameId = sender.frameId || 0;
  const own = () => {
    const tab = media.get(tabId) || { items: [] };
    return tab.items.some((it) => isStream(it) && it.frameId === frameId && isHere(tab, it));
  };
  if (!own()) await sniffTab(tabId, new Set([frameId]));
  if (!own() && !streamOf(sender)) await sniffTab(tabId, null);
  return want ? streamPlayed(sender, want) : streamMain(sender, anyFrame);
}

// ---- a stream's manifest: what its tags say (the qualities the page names, below, read them) ----

// An HLS tag's attributes (KEY=value,KEY="value").
function hlsAttrs(s) {
  const out = {};
  for (const [, k, v] of s.matchAll(/([A-Z0-9-]+)=("[^"]*"|[^,]*)/g)) out[k] = v.replace(/^"|"$/g, "");
  return out;
}

// A copy-protected (DRM) key: a key system's (Apple's FairPlay, Google's Widevine, Microsoft's
// PlayReady), or SAMPLE-AES, which no download tool decrypts. AES-128 with a plain key
// ("identity") is not DRM: yt-dlp fetches its key as the player does.
function drmKey(a) {
  const method = (a.METHOD || "").toUpperCase();
  if (!method || method === "NONE") return false;
  return method.startsWith("SAMPLE-AES") || (a.KEYFORMAT !== undefined && a.KEYFORMAT !== "identity");
}

// Is a manifest's text a copy-protected stream's? An HLS playlist with a DRM key (drmKey), a DASH
// manifest with ContentProtection (Widevine, PlayReady, FairPlay, or CENC's own scheme: the
// pieces are encrypted). No tool may break that, and DDM doesn't try (#drm).
function manifestProtected(text) {
  const s = String(text || "");
  if (/<(?:\w+:)?ContentProtection\b/.test(s)) return true;
  for (const [, attrs] of s.matchAll(/^\s*#EXT-X-(?:SESSION-)?KEY:(.*)$/gm)) if (drmKey(hlsAttrs(attrs.trim()))) return true;
  return false;
}

// Seconds of an ISO 8601 duration (PT1H2M3.5S).
function isoSeconds(d) {
  const m = /P(?:(\d+)D)?T?(?:(\d+)H)?(?:(\d+)M)?(?:([\d.]+)S)?/.exec(d || "") || [];
  return (+m[1] || 0) * 86400 + (+m[2] || 0) * 3600 + (+m[3] || 0) * 60 + (+m[4] || 0);
}

// ---- a stream's keys, as its page gets them -----------------------------------------------------

// An HLS stream locked with AES-128 (a plain key, not DRM) has its key on a server that may answer
// only the page's own requests: behind the site's session, its bot check's cookie, a header its
// player's script adds, a key address signed for a moment, or one that answers once. The keys the
// stream's playlists name are taken as the player got them (keys.js kept its answers), else asked
// for in the player's own frame, as its player asks for them (the page's origin, its cookies, the
// headers its player's requests carried, the browser's cache), and go to the app with the stream
// (`streamKeys`), which then needs to ask no key server. Bounded: the master playlist's first
// STREAM_VARIANTS variants and renditions, STREAM_KEYS keys.
const STREAM_VARIANTS = 6;
const STREAM_KEYS = 8;
const streamKeysKept = new Map(); // stream address -> {at, urls}
const KEYS_KEPT_MS = 60000;

// Is `src` an HLS stream: its address says so, or the tab loaded it as one (a playlist served
// without .m3u8). A file or a DASH manifest is never read for keys.
function hlsStream(tabId, src) {
  if (!/^https?:/i.test(src || "")) return false;
  if (/\.m3u8(?:[?#]|$)/i.test(src)) return true;
  const tab = media.get(tabId);
  return Boolean(tab && tab.items.some((it) => it.url === src && it.kind === "hls"));
}

// The text of the playlist at `url` and where it ended up (its keys and variants are relative to
// that), or null.
async function playlistAt(url) {
  try {
    const r = await withTimeout(fetch(url, { credentials: "include" }), 3000);
    if (!r.ok || Number(r.headers.get("content-length")) > MANIFEST_MAX) return null;
    const text = await withTimeout(r.text(), 3000);
    return text.length > MANIFEST_MAX || manifestKind(text) !== "hls" ? null : { url, text, at: r.url || url };
  } catch {
    return null;
  }
}

// HLS stream `src`'s playlists read from here (no tab to read them in): the master and its first
// STREAM_VARIANTS variants' and renditions'.
async function playlistsAt(src) {
  const top = /^https?:/i.test(src || "") ? await playlistAt(src) : null;
  if (!top) return [];
  const lists = await Promise.all(hlsNames(top.text, top.at).lists.slice(0, STREAM_VARIANTS).map(playlistAt));
  return [top, ...lists.filter(Boolean)];
}

// What an HLS playlist's text names: its AES-128 keys' addresses (`keys`) and, a master
// playlist's, its variants' and renditions' (`lists`), each resolved against `base`.
function hlsNames(text, base) {
  const keys = [];
  const lists = [];
  const resolve = (u) => {
    try {
      const a = new URL(u, base);
      return /^https?:$/.test(a.protocol) ? a.href : "";
    } catch {
      return "";
    }
  };
  const lines = String(text).split(/\r?\n/).map((l) => l.trim());
  lines.forEach((l, i) => {
    const key = /^#EXT-X-(?:SESSION-)?KEY:(.*)$/.exec(l);
    if (key) {
      const a = hlsAttrs(key[1]);
      if ((a.METHOD || "").toUpperCase() === "AES-128" && !drmKey(a) && a.URI) keys.push(resolve(a.URI));
      return;
    }
    if (l.startsWith("#EXT-X-MEDIA:")) {
      const a = hlsAttrs(l.slice(13));
      if (a.URI) lists.push(resolve(a.URI));
      return;
    }
    if (l.startsWith("#EXT-X-STREAM-INF:")) {
      const next = lines.slice(i + 1).find((x) => x && !x.startsWith("#"));
      if (next) lists.push(resolve(next));
    }
  });
  const unique = (list) => list.filter((u, k) => u && list.indexOf(u) === k);
  return { keys: unique(keys), lists: unique(lists) };
}

// The AES-128 keys' addresses of stream `src` (an HLS playlist, master or media), kept a minute
// (the button's look-up ahead and its click ask the same). [] when it names none, or isn't HLS.
// Its playlists as frame `frameId` of tab `tabId` read them (in-frame.js streamTexts), with
// no tab as read from here.
async function streamKeyUrls(src, tabId, frameId) {
  const kept = streamKeysKept.get(src);
  if (kept && Date.now() - kept.at < KEYS_KEPT_MS) return kept.urls;
  let urls = [];
  const texts = tabId >= 0 ? await streamTexts(src, tabId, frameId) : await playlistsAt(src);
  for (const t of texts) if (manifestKind(t.text) === "hls") urls.push(...hlsNames(t.text, t.at).keys);
  urls = urls.filter((u, k) => urls.indexOf(u) === k).slice(0, STREAM_KEYS);
  // Its playlists unread (the frame too slow): the next question reads them again.
  if (!texts.length) return urls;
  streamKeysKept.set(src, { at: Date.now(), urls });
  for (const k of streamKeysKept.keys()) {
    if (streamKeysKept.size <= 50) break;
    streamKeysKept.delete(k);
  }
  return urls;
}

// Run in the page's own world: the keys at `urls` its player got itself, as keys.js kept them
// ([{url, key}], 16 bytes in hex), [] where keys.js isn't (a page extensions may not read).
function keptKeys(urls) {
  const kept = globalThis[Symbol.for("ddm.keys")];
  try {
    return kept && typeof kept.asked === "function" ? kept.asked(urls) : [];
  } catch {
    return [];
  }
}

// Run in the player's frame: each key at `urls` asked for as the page asks (its origin, its
// cookies, the browser's cache first, and `extra`: by address, the headers its player's own request
// for it carried, sent.js pageHeaders), [{url, key}] of those that came as 16 bytes (hex).
async function pageKeys(urls, extra) {
  const hex = (b) => [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
  // Without the cookies where its server lets any origin read it ("*": with them, refused).
  const plain = (url, headers) =>
    fetch(url, { credentials: "include", cache: "force-cache", headers }).catch(() => fetch(url, { credentials: "same-origin", cache: "force-cache", headers }));
  const one = async (url) => {
    try {
      const headers = (extra && extra[url]) || [];
      let r = headers.length ? await plain(url, headers).catch(() => null) : null;
      if (!r || !r.ok) r = await plain(url, []);
      if (!r.ok) return null;
      const b = new Uint8Array(await r.arrayBuffer());
      return b.length === 16 ? { url, key: hex(b) } : null;
    } catch {
      return null;
    }
  };
  return (await Promise.all(urls.map(one))).filter(Boolean);
}

// The keys of stream `src` as the page in frame `frameId` of tab `tabId` gets them: first those its
// player got itself (keys.js, in any of the tab's frames: a key server that answers its player
// alone, once, or just after its playlist was read), then those asked for in the player's frame
// with what its player's requests carried, then those asked from here (the site's cookies, no page
// around them). [] for a stream with no AES-128 key.
async function streamKeys(src, tabId, frameId, urls) {
  const wanted = urls || (await streamKeyUrls(src, tabId, frameId).catch(() => []));
  if (!wanted.length || tabId === undefined || tabId === null || tabId < 0) return [];
  const valid = (list) => (Array.isArray(list) ? list : []).filter((g) => g && typeof g.url === "string" && wanted.includes(g.url) && /^[0-9a-f]{32}$/.test(g.key));
  const missing = (got) => wanted.filter((u) => !got.some((g) => g.url === u));
  let got = [];
  try {
    const all = await withTimeout(ext.scripting.executeScript({ target: { tabId, allFrames: true }, world: "MAIN", func: keptKeys, args: [wanted] }), 2000);
    for (const r of all || []) for (const g of valid(r && r.result)) if (!got.some((o) => o.url === g.url)) got.push(g);
  } catch {
    got = [];
  }
  const extra = pageHeadersOf(missing(got), src);
  if (missing(got).length) {
    try {
      const [res] = await withTimeout(
        ext.scripting.executeScript({ target: { tabId, frameIds: [frameId || 0] }, func: pageKeys, args: [missing(got), extra] }),
        4000,
      );
      got.push(...valid(res && res.result));
    } catch {
      // The frame gone, or not ours to read: asked from here.
    }
  }
  if (missing(got).length) got.push(...valid(await withTimeout(pageKeys(missing(got), extra), 4000).catch(() => [])));
  return got.slice(0, STREAM_KEYS);
}
