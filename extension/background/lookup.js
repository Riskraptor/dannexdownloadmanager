// The video lookup: the app looks the video up, the page lists the qualities it names meanwhile,
// and lookups asked ahead. A part of the background: background.js loads the parts in order, into
// one scope.

// ---- the button's qualities: the app looks the video up, the page lists what it found --------
// The click asks the app to look the video up (yt-dlp, in the background), video.js asks how it
// is going until it is done, and the quality picked is downloaded without the app's window. Only
// with an app that says it can (`videoLookup`, noteLookup) and never for another DDM: else
// ({fallback: true}) the click opens the app's Download video window, as it always did. None of
// these messages has `video` or a top-level `url`: an older host refuses them and does nothing.
// What a lookup comes to travels in `lookup`, never in `why`: the toolbar button's status (and
// the rule for PDFs and music that follows it) is the host's, not a video's.

// ---- the qualities the page itself names, shown the moment the menu opens -------------------------
// yt-dlp takes seconds to look a video up; the page that plays it often says its qualities already:
// YouTube's player (its player response's formats), another site's HLS or DASH manifest the tab
// loaded. Read into yt-dlp's terms ({duration, live, formats: [{height, fps, video, audio, ext,
// size, tbr, hls}]}) and answered on their own (`video-page`, videoPage), never waiting for the
// app: video.js lists them as the app will (pageChoices) until the app's own list takes their
// place, row for row. A row picked from them goes to the app by what it is (videoPick's `want`, the
// app's key for it), and the app takes its own choice of that kind when its look-up ends. What the
// page can't say is left out (a protected format, a video format without its height); a page that
// says nothing usable (a video that doesn't play, one not yet streamed): nothing, and the menu
// waits for the app as before.

// A positive number, or null.
const positive = (x) => {
  const n = Number(x);
  return Number.isFinite(n) && n > 0 ? n : null;
};

// yt-dlp's file type for a MIME type, as it names them (mimetype2ext).
const MIME_EXT = { "video/mp4": "mp4", "video/webm": "webm", "video/3gpp": "3gp", "audio/mp4": "m4a", "audio/webm": "webm", "audio/mpeg": "mp3" };

// The codecs of a CODECS list: [video, audio] (yt-dlp's parse_codecs, in short), null when none is
// known.
function codecKinds(list) {
  let video = false;
  let audio = false;
  let known = false;
  for (const c of String(list || "").split(",").map((s) => s.trim().toLowerCase().split(".")[0])) {
    if (/^(avc[1-4]|h26[345]|hvc1|hev1|dvh[1e]|vp0?[89]|vp09|av01|theora|mp4v)$/.test(c)) [video, known] = [true, true];
    else if (/^(mp4a|opus|vorbis|flac|ac-3|ec-3|eac3|mp3|alac|dtsc|aac)$/.test(c)) [audio, known] = [true, true];
  }
  return known ? [video, audio] : null;
}

// The video and sound codecs a CODECS list names, as yt-dlp's parse_codecs splits them ({vcodec,
// acodec}, each "" when unnamed): what the menu ranks a height's formats by, as yt-dlp does.
function codecNames(list) {
  let vcodec = "";
  let acodec = "";
  for (const c of String(list || "").split(",").map((s) => s.trim().toLowerCase())) {
    const base = c.split(".")[0];
    if (!vcodec && /^(avc[1-4]|h26[345]|hvc1|hev1|dvh[1e]|vp0?[89]|vp09|av01|theora|mp4v)$/.test(base)) vcodec = c.slice(0, 40);
    else if (!acodec && /^(mp4a|opus|vorbis|flac|ac-3|ec-3|eac3|mp3|alac|dtsc|aac)$/.test(base)) acodec = c.slice(0, 40);
  }
  return { vcodec, acodec };
}

// What a picture's quality is called: its shorter side (a phone's upright 1080 × 1920 is 1080p too),
// or its height when the width isn't known.
const linesOf = (width, height) => (positive(width) && positive(height) ? Math.min(width, height) : positive(height));

// YouTube's words for a sound's quality, as yt-dlp's YouTube reader ranks them (its `quality`).
const AUDIO_QUALITY = { audio_quality_ultralow: 1, audio_quality_low: 2, audio_quality_medium: 3, audio_quality_high: 4 };

// YouTube's player response, as playingAt read it in the page, for the video `id`: its formats in
// yt-dlp's terms (its YouTube reader's: the type from the MIME type, the height, the frame rate,
// the size from contentLength, else from the bitrate and the format's length). A protected format,
// a type yt-dlp doesn't list and a video format without its height are left out, the rest kept. A
// live broadcast, or one that just ended and is still being made into a video (post-live), has no
// size nor length yet: its heights alone (`live`). Null for another video, one that doesn't play
// (signed-in only, unavailable), one not yet streamed (upcoming), or one with no video format
// left.
function ytFormats(p, id) {
  if (!p || typeof p !== "object" || !id || p.id !== id || p.status !== "OK" || p.upcoming) return null;
  const live = Boolean(p.live || p.postLive);
  const formats = [];
  for (const f of Array.isArray(p.formats) ? p.formats.slice(0, 300) : []) {
    if (!f || typeof f !== "object" || f.drm) continue;
    const m = /^\s*(video|audio)\/([\w.+-]+)\s*(?:;\s*codecs\s*=\s*"([^"]*)")?/i.exec(String(f.mimeType || ""));
    const ext = m && MIME_EXT[`${m[1]}/${m[2]}`.toLowerCase()];
    if (!ext) continue;
    const kinds = codecKinds(m[3]);
    const video = m[1].toLowerCase() === "video";
    const audio = !video || Boolean(kinds && kinds[1]);
    const height = video ? positive(f.height) : null;
    if (video && !height) continue;
    const rate = positive(f.averageBitrate) || positive(f.bitrate);
    const tbr = rate ? rate / 1000 : null;
    const length = live || f.live ? null : positive(f.approxDurationMs);
    const bytes = live || f.live ? null : positive(f.contentLength);
    const size = bytes ? Math.floor(bytes) : tbr && length ? Math.floor((length / 1000) * tbr * 125) : null;
    const { vcodec, acodec } = codecNames(m[3]);
    // How yt-dlp ranks the sound (its YouTube reader): the original or default track first, a
    // DRC copy half a quality below the plain one.
    const aq = AUDIO_QUALITY[String(f.audioQuality || "").toLowerCase()] || 0;
    formats.push({
      width: video ? positive(f.width) : null,
      height: height && Math.round(height),
      fps: video ? positive(f.fps) : null,
      video,
      audio,
      ext,
      size,
      tbr,
      hls: false,
      vcodec: video ? vcodec : "",
      acodec: audio ? acodec : "",
      quality: video ? 0 : aq - (f.drc ? 0.5 : 0),
      channels: audio ? positive(f.audioChannels) : null,
      lang: f.original ? 2 : f.defaultTrack === false ? -1 : f.defaultTrack ? 1 : 0,
    });
  }
  if (!formats.some((f) => f.video)) return null;
  return { duration: live ? null : positive(p.length), ...(live ? { live: true } : {}), formats };
}

// A stream's length as its playlists say (`texts`: streamTexts', the master first): its first
// media playlist with an end, its pieces added up. 0 for a live one, or none read.
function hlsSeconds(texts) {
  const list = (texts || []).find((t) => /#EXTINF:/.test(t.text) && /#EXT-X-ENDLIST/.test(t.text));
  return list ? positive([...list.text.matchAll(/#EXTINF:\s*([\d.]+)/g)].reduce((n, m) => n + Number(m[1]), 0)) || 0 : 0;
}

// An HLS master playlist's variants in yt-dlp's terms (its m3u8 reader's: the height of their
// RESOLUTION, FRAME-RATE, the bitrate of AVERAGE-BANDWIDTH or BANDWIDTH, the codecs; a variant whose
// sound is a rendition of its own has none, and the renditions are sound alone), `duration` the
// player's length. Null for anything else: a media playlist, a protected stream, a variant
// without its height.
function hlsFormats(text, duration) {
  const lines = String(text || "").replace(/^﻿/, "").split(/\r?\n/).map((l) => l.trim());
  if (!lines[0] || !lines[0].startsWith("#EXTM3U")) return null;
  const audioGroups = new Set();
  const formats = [];
  for (const l of lines) {
    const a = hlsAttrs(l.slice(l.indexOf(":") + 1));
    if ((l.startsWith("#EXT-X-KEY:") || l.startsWith("#EXT-X-SESSION-KEY:")) && drmKey(a)) return null;
    if (l.startsWith("#EXT-X-MEDIA:") && (a.TYPE || "").toUpperCase() === "AUDIO" && a.URI) {
      audioGroups.add(a["GROUP-ID"]);
      formats.push({ height: null, fps: null, video: false, audio: true, ext: "mp4", size: null, tbr: null, hls: true });
    }
  }
  const length = positive(duration);
  for (const l of lines) {
    if (!l.startsWith("#EXT-X-STREAM-INF:")) continue;
    const a = hlsAttrs(l.slice(l.indexOf(":") + 1));
    const [, width, height] = (/^(\d+)x(\d+)$/i.exec(a.RESOLUTION || "") || []).map(positive);
    if (!height) return null;
    const rate = positive(a["AVERAGE-BANDWIDTH"]) || positive(a.BANDWIDTH);
    const tbr = rate ? rate / 1000 : null;
    const kinds = codecKinds(a.CODECS);
    let audio = kinds ? kinds[1] : true;
    if (kinds && kinds[0] && a.AUDIO && audioGroups.has(a.AUDIO)) audio = false;
    formats.push({ width, height, fps: positive(a["FRAME-RATE"]), video: kinds ? kinds[0] : true, audio, ext: "mp4", size: tbr && length ? Math.floor(length * tbr * 125) : null, tbr, hls: true, ...codecNames(a.CODECS) });
  }
  if (!formats.some((f) => f.video)) return null;
  return { duration: length, formats };
}

// A DASH manifest's representations in yt-dlp's terms (its MPD reader's: each one's type, height,
// frame rate and bandwidth, its adaptation set's where it says none), read as text (a service
// worker has no XML parser). Null for a live or protected manifest, or a video without its height.
function dashFormats(text) {
  const s = String(text || "");
  if (!/<(?:\w+:)?MPD[\s>]/.test(s) || /<(?:\w+:)?ContentProtection\b/.test(s)) return null;
  const attr = (tag, name) => (new RegExp(`\\s${name}\\s*=\\s*["']([^"']*)["']`).exec(tag) || [])[1];
  const mpd = (/<(?:\w+:)?MPD\b[^>]*>/.exec(s) || [""])[0];
  if (attr(mpd, "type") === "dynamic") return null;
  const duration = positive(isoSeconds(attr(mpd, "mediaPresentationDuration")));
  const formats = [];
  for (const [, setTag, body] of s.matchAll(/(<(?:\w+:)?AdaptationSet\b[^>]*>)([\s\S]*?)<\/(?:\w+:)?AdaptationSet>/g)) {
    for (const [rep] of body.matchAll(/<(?:\w+:)?Representation\b[^>]*>/g)) {
      const get = (name) => attr(rep, name) ?? attr(setTag, name);
      const mime = String(get("mimeType") || "").toLowerCase();
      const type = (/^(video|audio)\//.exec(mime) || [])[1] || String(get("contentType") || "").toLowerCase();
      if (type !== "video" && type !== "audio") continue;
      const ext = MIME_EXT[mime] || (type === "audio" ? "m4a" : "mp4");
      const height = type === "video" ? positive(get("height")) : null;
      if (type === "video" && !height) return null;
      const [num, den] = String(get("frameRate") || "").split("/").map(Number);
      const fps = positive(den ? num / den : num);
      const rate = positive(get("bandwidth"));
      const tbr = rate ? rate / 1000 : null;
      formats.push({ width: type === "video" ? positive(get("width")) : null, height, fps: type === "video" ? fps : null, video: type === "video", audio: type === "audio", ext, size: tbr && duration ? Math.floor(duration * tbr * 125) : null, tbr, hls: false, ...codecNames(get("codecs")) });
    }
  }
  if (!formats.some((f) => f.video)) return null;
  return { duration, formats };
}

// The qualities of the stream `src` the tab loaded (an HLS or DASH manifest it noted), read again
// in the frame that loaded it (`frameId` when the tab didn't note it); null when it isn't one or
// doesn't say, or is copy-protected (then kept so, and never sent as the video's
// stream: #drm; a site may serve the same video clear another way, which yt-dlp finds).
// `duration`: the player's length (an HLS master playlist has none).
async function streamFormats(tabId, src, duration, frameId) {
  // A player's own address that may be its playlist (the browser's own HLS player): read first.
  await withTimeout(playedStream(tabId, frameId, src), 3000).catch(() => false);
  const item = ((media.get(tabId) || { items: [] }).items || []).find((it) => it.url === src && isStream(it));
  const kind = item ? item.kind : /\.m3u8(\?|$)/i.test(src) ? "hls" : /\.mpd(\?|$)/i.test(src) ? "dash" : "";
  if (kind !== "hls" && kind !== "dash") return null;
  if (item && item.drm) return null;
  try {
    // As the player's frame read it (in-frame.js; the same reading goes to the app with it).
    const texts = await withTimeout(streamTexts(src, tabId, item ? item.frameId : frameId), 3000);
    const text = texts[0] ? texts[0].text : "";
    if (!text) return null;
    if (manifestProtected(text)) {
      if (item) item.drm = true;
      return null;
    }
    if (kind === "dash") return dashFormats(text);
    // The player's length, else its playlist's (a player that hasn't said it yet).
    const length = positive(duration) || hlsSeconds(texts);
    // A stream of one quality (a media playlist) names no rows: its length still tells the app's.
    return hlsFormats(text, length) || (length ? { duration: length, formats: [] } : null);
  } catch {
    return null;
  }
}

// ---- asking ahead -----------------------------------------------------------------------------
// video.js asks before a click (`prefetch`) when the pointer rests on the button, or over the video
// on that video's own page: the app's answer is then ready, or nearly, when the menu opens. Never
// from a private window. One at a time per tab: a new one for another video takes the old one's
// place, and one the tab left (another page, the tab closed) is called off (`videoCancel`: the app
// stops its yt-dlp while nothing else holds it). The app itself starts one only while no other
// lookup runs.
const ahead = new Map(); // tab id -> {token, key, url: the tab's address then}

// Calls off tab `tabId`'s lookup asked ahead, unless it is `keep`'s.
function cancelAhead(tabId, keep) {
  const a = ahead.get(tabId);
  if (!a || a.key === keep) return;
  ahead.delete(tabId);
  forgetLookup(a.token);
  if (a.token) native({ videoCancel: { token: a.token } }).catch(() => {});
}
ext.tabs.onRemoved.addListener((id) => cancelAhead(id));
ext.tabs.onUpdated.addListener((id, change) => {
  const a = ahead.get(id);
  // Another page (a page that moves in place says so too); a fragment of the same one isn't.
  if (a && typeof change.url === "string" && change.url.split("#")[0] !== a.url.split("#")[0]) cancelAhead(id);
});

async function videoLookup(m, page, sender) {
  if (await remoteTarget()) return { fallback: true };
  const tab = sender.tab || {};
  const prefetch = m.prefetch === true || m.prefetch === "stream";
  // Asked ahead because the player plays a stream (video.js): only when the tab loaded one for it,
  // which the app reads itself with no yt-dlp; else nothing is asked.
  const streamOnly = m.prefetch === "stream";
  // Never asked ahead from a private window: only a click sends its page to the app there.
  if (prefetch && tab.incognito) return { skipped: true };
  if (!(await readStatus()).videoLookup) {
    // An DDM updated since its rules were last asked may look up now: they are asked again,
    // for the next click.
    const r = await storedRules();
    if (!r || Date.now() - r.at > 60000) refreshRules();
    return { fallback: true };
  }
  const v = await videoTarget(m, page, sender);
  if (streamOnly && !(v && v.src && loadedStream(tab.id, v.src))) return { skipped: true };
  // A player playing from a blob: that hasn't said its length yet, on a page of several streams:
  // which one it plays isn't known (streamPlayed tells them by it), so nothing is guessed ahead
  // (the click would share the guess); the click asks with its length.
  if (prefetch && v && v.src && !/^https?:/i.test(m.src || "") && !positive(m.duration) && (await pageStreams(tab.id)).length > 1) return { skipped: true };
  if (!v) return { ok: false, why: isYouTube(page) ? "unnamed" : "feed" };
  // What a YouTube page knows as it plays (youtube.js), and the streams another site's own data
  // named for the video (page-data.js): the app reads them beside yt-dlp's look-up.
  const youtube = isYouTube(page) ? youTubeFacts(tab.id, v.own) : null;
  const named = youtube ? null : pageStreamsFor(tab.id, m, v.own);
  // What the page's own answers named goes to the app only with a click: nothing is asked ahead
  // for such a video (the click's look-up reads that stream at once, and a look-up asked ahead
  // would be shared by the click without it).
  const key = `${v.own} ${v.src}`;
  if (prefetch) cancelAhead(tab.id, key);
  if (prefetch && named) return { skipped: true };
  // Looked up already for this video, from this window and cookie store (asked ahead, or a click
  // a moment ago): that lookup, not a second one (keptLookup).
  const kept = keptLookup(tab, v);
  if (kept) {
    if (!prefetch && ahead.get(tab.id)?.token === kept.token) ahead.delete(tab.id);
    return { lookup: { state: "pending", token: kept.token, ...kept.says }, kept: true };
  }
  // The stream's playlists as its frame read them (in-frame.js), a moment at most: the app reads
  // them rather than ask their server again.
  const manifests = v.src ? await manifestsFor(v.src, tab.id, sender.frameId, LOOKUP_TEXTS_MS) : [];
  const asking = native({
    videoLookup: {
      page: v.own,
      ...(v.src ? { src: v.src } : {}),
      ...(v.title ? { title: v.title } : {}),
      ...(v.referrer ? { referrer: v.referrer } : {}),
      // The lookup is the window's and the container's it was asked from (the app gives its
      // pick to no other).
      ...(tab.cookieStoreId ? { storeId: tab.cookieStoreId } : {}),
      ...(prefetch ? { prefetch: true } : {}),
    },
    cookies: v.cookies,
    cookieJar: v.cookieJar,
    // What the player's requests for the stream and its keys carried (sent.js streamHeaders).
    ...headersOf(streamHeaders(v.headers, v.src, manifests)),
    ...(manifests.length || (named && named.manifests.length) ? { manifests: [...manifests, ...((named && named.manifests) || [])] } : {}),
    ...(named && named.streams.length ? { pageStreams: named.streams } : {}),
    ...(youtube ? { youtube } : {}),
    private: Boolean(tab.incognito),
  });
  const reply = await asking;
  if (reply.lookup && typeof reply.lookup === "object") {
    noteSays(reply.lookup);
    if (lookupToken(reply.lookup.token) && (reply.lookup.state === "pending" || reply.lookup.state === "ready")) keepLookup(tab, v, reply.lookup);
    // A stream locked with AES-128: its keys asked for in the player's frame once the menu has its
    // answer, while a choice is made; handed over with the choice (videoPick). Never on the menu's way.
    if (v.src && hlsStream(tab.id, v.src) && lookupToken(reply.lookup.token)) {
      const token = reply.lookup.token;
      const ask = () => streamKeys(v.src, tab.id, sender.frameId).catch(() => []);
      keepKeys(token, new Promise((done) => setTimeout(done, 0)).then(ask), ask);
    }
    if (prefetch && lookupToken(reply.lookup.token) && tab.id !== undefined) ahead.set(tab.id, { token: reply.lookup.token, key, url: tab.url || page });
    return { lookup: reply.lookup };
  }
  // No `lookup`: a host or an app that can't look up after all (an older one refuses the message),
  // or a host that failed. Not kept as able; its rules are asked again, and this click opens
  // the window.
  await noteLookup(false);
  refreshRules();
  return { fallback: true };
}

// Whether `src` is a stream (HLS, DASH) tab `tabId` loaded, not copy-protected.
function loadedStream(tabId, src) {
  return ((media.get(tabId) || { items: [] }).items || []).some((it) => it.url === src && isStream(it) && !it.drm);
}

// A lookup asked ahead that video.js no longer wants (its page or its video changed).
async function videoCancel(m, sender) {
  if (!lookupToken(m.token) || (await remoteTarget())) return { ok: true };
  const tab = sender.tab || {};
  const a = ahead.get(tab.id);
  if (a && a.token === m.token) ahead.delete(tab.id);
  forgetLookup(m.token);
  await native({ videoCancel: { token: m.token } });
  return { ok: true };
}

// How long a look-up waits for its stream's playlists as the page's frame reads them (from the
// browser's cache, a few milliseconds; on a busy computer, longer: a playlist its server answers
// once can't be had any other way). The page's own qualities had as long before (1.5 s).
const LOOKUP_TEXTS_MS = 1500;

// The token is the app's, from the lookup's answer; it means nothing to anyone else.
const lookupToken = (token) => typeof token === "string" && token.length > 0 && token.length <= 200;

async function videoPoll(m, sender) {
  if (await remoteTarget()) return { fallback: true };
  if (!lookupToken(m.token)) return { lookup: { state: "gone" } };
  // A lookup asked ahead that a click now follows is the click's: never called off for the tab.
  const tab = (sender && sender.tab) || {};
  const a = ahead.get(tab.id);
  if (a && a.token === m.token) ahead.delete(tab.id);
  const reply = await native({ videoPoll: { token: m.token } });
  const s = reply.lookup && typeof reply.lookup === "object" ? reply.lookup : { state: "gone" };
  noteSays(s);
  // Over (gone, failed, a list): not one to share any more.
  if (s.state !== "pending" && s.state !== "ready") forgetLookup(m.token);
  return { lookup: s };
}

// The keys being asked for each lookup (its token), for its choice, and how to ask again
// (`again`): the newest KEYS_LOOKUPS.
const lookupKeys = new Map();
const KEYS_LOOKUPS = 20;
function keepKeys(token, keys, again) {
  lookupKeys.delete(token);
  lookupKeys.set(token, { keys, again });
  for (const k of lookupKeys.keys()) {
    if (lookupKeys.size <= KEYS_LOOKUPS) break;
    lookupKeys.delete(k);
  }
}

// A row's key as the app names its qualities (`VideoChoice::key`: v1080, audio, mp3-320, opus).
const choiceKey = (key) => typeof key === "string" && /^[\w-]{1,24}$/.test(key);

async function videoPick(m, sender) {
  if (await remoteTarget()) return { fallback: true };
  const byPlace = Number.isInteger(m.choice) && m.choice >= 0;
  // A row of the page's own list, picked before the app listed its own: by what it is (`want`),
  // which only an app that said it takes one is sent (video.js: the lookup's `early`).
  const want = choiceKey(m.want) ? m.want : "";
  if (!lookupToken(m.token) || !(byPlace || want)) return { fallback: true };
  const tab = sender.tab || {};
  // The token and the row's number (or its key) from the page, nothing else: private or not and
  // the container are the tab's, as the browser says; the app checks them against the lookup's.
  // The stream's keys as its page got them (asked since the menu opened; a moment more at most).
  // None yet: asked again now. A look-up ahead of the click, as a song starts, asks before its
  // player has fetched its key (Boomplay's); by the choice, it has.
  const kept = lookupKeys.get(m.token);
  let keys = kept ? await withTimeout(kept.keys, 5000).catch(() => []) : [];
  if (kept && !keys.length && kept.again) keys = await withTimeout(kept.again(), 6000).catch(() => []);
  // The app forgets a lookup once a choice is taken from it.
  forgetLookup(m.token);
  const reply = await native({
    videoPick: { token: m.token, choice: byPlace ? m.choice : 0, ...(want ? { want } : {}), ...(tab.cookieStoreId ? { storeId: tab.cookieStoreId } : {}) },
    ...(keys.length ? { streamKeys: keys } : {}),
    private: Boolean(tab.incognito),
  });
  return reply.lookup && typeof reply.lookup === "object" ? { lookup: reply.lookup } : { fallback: true };
}

// ---- one lookup per video -----------------------------------------------------------------------
// A video looked up once (asked ahead as the pointer reached it, or clicked) stays that lookup for
// LOOKUP_KEEP_MS from the same kind of window and cookie store, whoever asks next (the click after
// a hover, another frame's button, a second click): no second yt-dlp, the menu follows the first.
// Kept by what the app looks up (the video's page, its stream) and the song it is named by (a
// station's stream stays, its songs change); forgotten once called off, picked
// from (the app forgets it then), or over without a video (gone, failed, a list).
const keptLookups = new Map(); // key -> {token, at, says: {merge, early}}
const LOOKUP_KEEP_MS = 5 * 60000;
const KEPT_LOOKUPS = 30;
const keptKey = (tab, v) => JSON.stringify([Boolean(tab.incognito), tab.cookieStoreId || "", v.own, v.src || "", v.track || ""]);

function keptLookup(tab, v) {
  const key = keptKey(tab, v);
  const k = keptLookups.get(key);
  if (k && Date.now() - k.at < LOOKUP_KEEP_MS) return k;
  keptLookups.delete(key);
  return null;
}

function keepLookup(tab, v, s) {
  const key = keptKey(tab, v);
  keptLookups.delete(key);
  const says = {};
  if (typeof s.merge === "boolean") says.merge = s.merge;
  if (s.early === true) says.early = true;
  keptLookups.set(key, { token: s.token, at: Date.now(), says });
  for (const k of keptLookups.keys()) {
    if (keptLookups.size <= KEPT_LOOKUPS) break;
    keptLookups.delete(k);
  }
}

function forgetLookup(token) {
  if (!token) return;
  for (const [k, x] of keptLookups) if (x.token === token) keptLookups.delete(k);
}

// Whether DDM joins a picture and a sound (ffmpeg there: the merged qualities offered), as its last
// answer said: the page's own rows are listed that way before the app's first answer (kept for the
// next start of the background; until DDM ever said, as it most often is: yes).
let knownMerge = null;
function noteSays(s) {
  if (!s || typeof s.merge !== "boolean" || s.merge === knownMerge) return;
  knownMerge = s.merge;
  Promise.resolve(ext.storage.local.set({ lookupMerge: s.merge })).catch(() => {});
}
async function mergeNow() {
  if (knownMerge !== null) return knownMerge;
  try {
    knownMerge = (await ext.storage.local.get({ lookupMerge: true })).lookupMerge !== false;
  } catch {
    knownMerge = true;
  }
  return knownMerge;
}

// ---- the rows the page names, at once ----------------------------------------------------------
// video.js asks as its menu opens (`video-page`), beside the lookup and never after it: the
// qualities the page's own player names (YouTube's player response, read in the page; the HLS or
// DASH manifest the player loaded, as its frame read it), whether DDM joins pictures and sounds
// (`merge`) and what names the video (`title`: YouTube's player says it; else the page's, the
// tab's own for a player embedded from another site). Nothing goes to the app. {} where there are
// no lookups (another DDM, an older one); no `page` where the page says nothing usable. `took`:
// how long it took, in milliseconds.
async function videoPage(m, page, sender) {
  const began = Date.now();
  if ((await remoteTarget()) || !(await readStatus()).videoLookup) return {};
  const tab = sender.tab || {};
  let said = null;
  let title = "";
  if (isYouTube(page)) {
    if (m.list === true) return {};
    const playing = await playerAt(sender, m.at, true, m.kind === "audio");
    const own = youTubeVideo(page);
    // The page's main player still on the video before (videoAddress): nothing of that one's.
    if (own && playing.main && playing.id && playing.id !== own) return { took: Date.now() - began };
    said = ytFormats(playing.page, playing.id);
    title = said && typeof playing.page.title === "string" ? playing.page.title : "";
  } else {
    const named = await videoAddress(m, page, sender);
    const src = await targetStream(m, page, sender, named);
    if (src) said = await streamFormats(tab.id, src, m.duration, sender.frameId);
    // A video in a feed or a post: the page's title is the feed's, not the video's.
    if (said && m.url !== null && !(named && named !== page)) title = await videoTitle(m, sender);
  }
  if (!said) return { took: Date.now() - began };
  title = String(title || "").replace(/\s+/g, " ").trim().slice(0, 300);
  return { page: said, merge: await mergeNow(), ...(title ? { title } : {}), took: Date.now() - began };
}

// The title a video is named by: its page's, as video.js read it in the player's frame; for a
// player embedded from another site (a frame whose own title is the player's, or none), the tab's
// page's, read there (pageTitleHere), else the tab's title as the browser says it.
async function videoTitle(m, sender) {
  const own = typeof m.title === "string" ? m.title.replace(/\s+/g, " ").trim().slice(0, 300) : "";
  const tab = sender.tab || {};
  if (!sender.frameId || tab.id === undefined || !/^https?:/i.test(tab.url || "")) return own;
  const frame = senderPage(sender) || "";
  if (own && frame && siteKey(frame) === siteKey(tab.url)) return own;
  let top = [];
  try {
    const [found] = await withTimeout(ext.scripting.executeScript({ target: { tabId: tab.id, frameIds: [0] }, func: pageTitleHere }), 500);
    const titles = found && found.result && found.result.titles;
    top = Array.isArray(titles) ? titles.filter((x) => typeof x === "string") : [];
  } catch {
    top = [];
  }
  const host = (() => {
    try {
      return new URL(tab.url).hostname;
    } catch {
      return "";
    }
  })();
  // The first that names the video (never "(3) Facebook" nor a number when a real title is
  // there): the top page's, the tab's, the frame's own.
  const all = [...top, typeof tab.title === "string" ? tab.title : "", own].map((x) => x.replace(/\s+/g, " ").trim()).filter(Boolean);
  const says = all.find((x) => titleSays(x, host));
  return (says || all[0] || "").replace(/^\(\d{1,3}\+?\)\s*(?=\S)/, "").slice(0, 300);
}

// What a page calls itself, best first: its title, its og:title or Twitter title, its main
// heading (the caller takes the first that names the video). Run in the page: no outside names.
function pageTitleHere() {
  const meta = (n) => (document.querySelector(`meta[property="${n}"]`) || document.querySelector(`meta[name="${n}"]`) || {}).content || "";
  const h1 = document.querySelector("h1");
  const titles = [document.title, meta("og:title"), meta("twitter:title"), h1 && h1.textContent]
    .map((x) => String(x || "").replace(/\s+/g, " ").trim().slice(0, 300))
    .filter(Boolean);
  return { titles };
}

// Whether `title` names the video on site `host` (as video/qualities.js's titleSays, and the
// app's naming::says_nothing): not only the site's name ("(3) Facebook"), a bare number or id,
// nor a server's word for a stream ("videoplayback").
const TITLE_STREAM_WORDS = new Set("videoplayback playback master index playlist manifest chunklist media video audio stream live file download output default source embed player watch play hls dash untitled unknown blob".split(" "));
function titleSays(title, host) {
  const s = String(title || "").replace(/\s+/g, " ").trim().replace(/^\(\d{1,3}\+?\)\s*(?=\S)/, "");
  if (!/[\p{L}\p{N}]/u.test(s)) return false;
  const letters = (x) => x.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
  const site = letters(String(host || "").toLowerCase().replace(/^(www|m|web|mobile)\./, "").split(".")[0] || "");
  const pieces = s.split(/\s[|\-–—·•»«:]+\s/).map(letters).filter(Boolean);
  if (site.length >= 3 && pieces.every((p) => p.startsWith(site) && p.length <= site.length + 6)) return false;
  const words = s
    .replace(/\.[a-z0-9]{2,4}$/i, "")
    .split(/[\s_.+-]+/)
    .filter(Boolean);
  const id = (w) => /^\d{5,}$/.test(w) || (/^[a-z0-9]+$/i.test(w) && ((w.length >= 8 && (w.match(/\d/g) || []).length >= 3) || (w.length >= 16 && /^[0-9a-f]+$/i.test(w))));
  return words.some((w) => w.length > 1 && !id(w) && !TITLE_STREAM_WORDS.has(w.toLowerCase()));
}
