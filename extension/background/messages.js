// Messages from the page (video.js, page.js) and the extension's own pages. A part of the
// background: background.js loads the parts in order, into one scope.

// ---- messages from the page (video.js, page.js) and the extension's own pages ---------------

// The download button over videos asks: may it show on this page, the button was clicked, its
// menu. The app decides through the native host, from Options as saved now; its answer is kept
// for the site (the page's frames ask together, its next pages too, and each page asks again when
// its answer is older: video.js ASK_MS), PANEL_KEEP_MS at most, and forgotten whenever Options may
// have changed (`panelForget`: the browser's window back in front, which is how one comes back
// from DDM's Options, the rules asked again, the toolbar's switch, DDM saying so on the open
// port: port.js), so a change in Options reaches the pages already open (#532) and a page's
// button shows without a round trip to the app. A failure to reach it isn't kept. `top`: the
// tab's address, when the frame asking is another page's (a player embedded from another site):
// the button stays off there too when the tab's site is listed. A site hidden ("Never on this
// site") stays off until it is too old.
const PANEL_KEEP_MS = 60000;
const panelCache = new Map();
function panelForget() {
  for (const [k, v] of panelCache) if (!v.hidden) panelCache.delete(k);
}
if (ext.windows && ext.windows.onFocusChanged) ext.windows.onFocusChanged.addListener(() => panelForget());
ext.storage.onChanged.addListener((changes, area) => {
  if (area === "local" && (changes.rules || changes.paused)) panelForget();
});
// Options changed in DDM; the port closed (DDM quit: its Options may change before it's back, and
// nothing would say so) or opened again.
onPortPush("rules", panelForget);
onPortClose(panelForget);
onPortOpen(panelForget);
// Download panels (Options): over videos, over sound players, not on media shorter than
// `minSeconds` (0: any), its first corner, its size and look. A host before them says none: as
// before.
const PANEL_CORNERS = ["top-right", "top-left", "bottom-left", "bottom-right"];
const PANEL_SIZES = ["small", "normal", "large"];
const PANEL_LOOKS = ["auto", "light", "dark"];
function panelLook(said) {
  const p = said && typeof said === "object" ? said : {};
  return {
    video: p.video !== false,
    audio: p.audio !== false,
    minSeconds: Number.isInteger(p.minSeconds) && p.minSeconds > 0 ? p.minSeconds : 0,
    corner: PANEL_CORNERS.includes(p.corner) ? p.corner : PANEL_CORNERS[0],
    size: PANEL_SIZES.includes(p.size) ? p.size : "normal",
    look: PANEL_LOOKS.includes(p.look) ? p.look : "auto",
  };
}
// {on, video, audio, minSeconds, corner, size, look}.
async function panelOn(page, top) {
  // The host name without a port: as video.js names the site, and as the app matches sites.
  const site = new URL(page).hostname;
  const tabSite = top ? new URL(top).hostname : "";
  const key = tabSite && tabSite !== site ? `${site} ${tabSite}` : site;
  forget(panelCache, PANEL_KEEP_MS);
  if (panelCache.get(site)?.hidden) return { on: false };
  // Turned off with the toolbar button: DDM stands aside in this browser, its buttons over videos
  // and sound players too, not only the downloads it would take.
  if ((await ext.storage.local.get({ paused: false })).paused) return { on: false };
  const kept = panelCache.get(key);
  if (kept) return kept.answer;
  // The frames of a page ask together: one question to the app.
  if (!panelAsking.has(key)) {
    const asking = native({ panel: true, url: page, ...(key !== site ? { referrer: top } : {}) }).then((reply) => {
      const answer = reply.ok ? { on: true, ...panelLook(reply.panel) } : { on: false };
      if (reply.ok || !reply.why) panelCache.set(key, { answer, at: Date.now() });
      return answer;
    });
    panelAsking.set(key, asking);
    asking.finally(() => panelAsking.delete(key)).catch(() => {});
  }
  return panelAsking.get(key);
}
const panelAsking = new Map();

// A stream (or a player's file) first seen in frame `frameId` of tab `tabId` (tab-media.js
// noteMedia): the frame's button may show at once over its player (video/soon.js), its answer
// asked now (kept: `panelOn`), not when the player starts playing. Once a frame and document.
const announced = new Map(); // tab id -> Set of "frame page"
async function streamSeen(tabId, frameId) {
  if (!(tabId >= 0) || !ext.tabs.sendMessage) return;
  let tab;
  try {
    tab = await ext.tabs.get(tabId);
  } catch {
    return;
  }
  const top = /^https?:/i.test(tab.url || "") ? tab.url : "";
  const doc = (docs.get(tabId) || []).find((x) => x.frameId === frameId);
  const page = frameId === 0 ? top : (doc && doc.url) || "";
  if (!page) return;
  const seen = announced.get(tabId) || new Set();
  const key = `${frameId} ${page}`;
  if (seen.has(key)) return;
  seen.add(key);
  announced.set(tabId, seen);
  if ((await copyState()).dormant) return;
  const answer = await panelOn(page, top).catch(() => ({ on: false }));
  if (!answer.on) return;
  try {
    Promise.resolve(ext.tabs.sendMessage(tabId, { type: "ddm-stream", ...answer }, { frameId })).catch(() => {});
  } catch {
    // No script of ours in that frame.
  }
}
ext.tabs.onRemoved.addListener((id) => announced.delete(id));
ext.tabs.onUpdated.addListener((id, change) => {
  if (change.url) announced.delete(id);
});

// The page the message came from, as the browser knows it (never what the page says). The top
// frame's is its tab's address, which follows a page that moves in place (history.pushState:
// YouTube, most video sites). `sender.url` is the document's and goes stale there: in Chromium it
// stays the address the document loaded at, in Firefox it lags a navigation behind, so the button
// sent the video watched before this one.
// A blank, inline (srcdoc) or blob: frame (a player a page writes into a frame of its own) has no
// web address: it is its maker's page's, the tab's when of the same origin, else that origin.
function senderPage(sender) {
  const top = sender.frameId === 0 && sender.tab && sender.tab.url;
  const u = top || sender.url || (sender.tab && sender.tab.url) || "";
  if (/^https?:/i.test(u)) return u;
  const tabUrl = (sender.tab && sender.tab.url) || "";
  const blob = /^blob:(https?:\/\/[^/]+)/i.exec(u);
  const origin = (typeof sender.origin === "string" && /^https?:\/\/[^/]+$/i.test(sender.origin) ? sender.origin : "") || (blob ? blob[1] : "");
  if (!/^(about|blob):/i.test(u)) return null;
  if (origin) return /^https?:/i.test(tabUrl) && new URL(tabUrl).origin === origin ? tabUrl : `${origin}/`;
  return /^https?:/i.test(tabUrl) ? tabUrl : null;
}

// A YouTube page's player, asked for what it plays. In the page's own world, the only place its
// player's API exists (content scripts are isolated from it, and an injected <script> is refused
// by its Trusted Types; `scripting` isn't). Run in the page: no outside names, only its arguments.
// With `withFormats` (the quality menu), {id, page}: also what the player says of the video's
// formats (its player response's streamingData: each format's type, height, frame rate, size and
// bitrate), its title, whether it is live), from the player's own response (a hover preview's
// too), the page's first answer (ytInitialPlayerResponse) only for its main player and only while
// it is still that video's (a page that moved in place keeps the first video's); `page` null when
// none says.
function playingAt(x, y, withFormats, onBar) {
  let best = null;
  for (const v of document.querySelectorAll("video")) {
    // A video its player hasn't given a box yet (nothing played: video.js boxOf): its player's.
    let r = v.getBoundingClientRect();
    if (r.width < 2 || r.height < 2) r = (v.closest(".html5-video-player") || v).getBoundingClientRect();
    if (x < r.left || x > r.right || y < r.top || y > r.bottom) continue;
    if (!best || r.width * r.height < best.area) best = { v, area: r.width * r.height };
  }
  // Nothing there and the button stands on a player bar (`onBar`: YouTube Music playing a song
  // with its picture hidden, its player closed to the bar): the page's one video playing. Never
  // for a video gone from under the button (a hover preview the page stopped as the pointer went
  // to the button): the one still playing is another (the miniplayer's, the watch page's), and the
  // video's own link (video.js) names it instead.
  if (!best && onBar) {
    const playing = [...document.querySelectorAll("video")].filter((v) => !v.paused && v.closest(".html5-video-player"));
    if (playing.length === 1) best = { v: playing[0], area: 0 };
  }
  const player = best && best.v.closest(".html5-video-player");
  let id = "";
  try {
    id = player && player.getVideoData ? String(player.getVideoData().video_id || "") : "";
  } catch {
    id = "";
  }
  // The page's main player (a watch page's, a Short's), not a preview's or the miniplayer's.
  const main = Boolean(player && (player.id === "movie_player" || player.id === "shorts-player"));
  // What the page knows of its own session, for yt-dlp's look-up of the video (youtube.js): its
  // visitor data, whether it is signed in, the client it plays as, its player script's version,
  // and whether its player was offered the video only through YouTube's own streaming (SABR: a
  // streaming address, and no format with an address of its own).
  let facts = null;
  try {
    const cfg = window.ytcfg;
    const get = (k) => (cfg && typeof cfg.get === "function" ? cfg.get(k) : cfg && cfg.data_ ? cfg.data_[k] : undefined);
    const client = (get("INNERTUBE_CONTEXT") || {}).client || {};
    const r = id && player && player.getPlayerResponse ? player.getPlayerResponse() : null;
    const sd = r && r.videoDetails && String(r.videoDetails.videoId || "") === id ? r.streamingData || {} : null;
    const all = sd ? [...(sd.formats || []), ...(sd.adaptiveFormats || [])] : [];
    const signedIn = get("LOGGED_IN");
    facts = {
      visitorData: String(get("VISITOR_DATA") || client.visitorData || "").slice(0, 4096),
      signedIn: typeof signedIn === "boolean" ? signedIn : null,
      client: String(client.clientName || get("INNERTUBE_CLIENT_NAME") || "").slice(0, 40),
      sts: Number(get("STS")) || 0,
      hash: (/\/s\/player\/([0-9a-f]{8,16})\//.exec(String(get("PLAYER_JS_URL") || "")) || [])[1] || "",
      sabr: Boolean(sd && sd.serverAbrStreamingUrl && !all.some((f) => f.url || f.signatureCipher || f.cipher)),
    };
  } catch {
    facts = null;
  }
  if (!withFormats) return { id, main, page: null, facts };
  let page = null;
  try {
    const of = (r) => (r && typeof r === "object" && r.videoDetails && String(r.videoDetails.videoId || "") === id && id ? r : null);
    // A hover preview's player (a feed's, the home page's) holds its own response; the elements
    // around it may too. The page's first answer only for its main player: on a feed it is the
    // feed's (or another video's), never the preview's.
    const around = () => {
      let e = player && player.parentElement;
      for (let i = 0; e && i < 12; i += 1, e = e.parentElement) {
        const d = e.__data || e.data;
        const r = of(e.playerResponse) || of(d && d.playerResponse) || of(d && d.playerData && d.playerData.playerResponse);
        if (r) return r;
      }
      return null;
    };
    const r = of(player && player.getPlayerResponse && player.getPlayerResponse()) || around() || (main ? of(window.ytInitialPlayerResponse) : null);
    if (r) {
      const d = r.videoDetails || {};
      const sd = r.streamingData || {};
      const track = (f) => (f.audioTrack && typeof f.audioTrack === "object" ? f.audioTrack : null);
      const one = (f) => ({
        mimeType: String(f.mimeType || "").slice(0, 200),
        width: f.width,
        height: f.height,
        fps: f.fps,
        contentLength: f.contentLength,
        bitrate: f.bitrate,
        averageBitrate: f.averageBitrate,
        approxDurationMs: f.approxDurationMs,
        drm: Boolean(f.drmFamilies),
        live: f.targetDurationSec !== undefined,
        // What yt-dlp's YouTube reader sorts by besides: the sound's quality and channels, a
        // dynamic-range-compressed copy (DRC), the track's language (the original, the default).
        audioQuality: String(f.audioQuality || "").slice(0, 40),
        audioChannels: f.audioChannels,
        drc: Boolean(f.isDrc),
        original: Boolean(track(f) && /original/i.test(String(track(f).displayName || ""))),
        defaultTrack: track(f) ? Boolean(track(f).audioIsDefault) : null,
      });
      page = {
        id,
        status: String((r.playabilityStatus || {}).status || ""),
        length: d.lengthSeconds,
        title: String(d.title || "").slice(0, 300),
        // Live now, not yet streamed, or just streamed and still being made into a video.
        live: Boolean(d.isLive),
        upcoming: Boolean(d.isUpcoming),
        postLive: Boolean(d.isPostLiveDvr),
        formats: [...(sd.formats || []), ...(sd.adaptiveFormats || [])].slice(0, 300).map(one),
      };
    }
  } catch {
    page = null;
  }
  return { id, main, page, facts };
}

const isYouTube = (url) => /(^|\.)(youtube\.com|youtube-nocookie\.com|youtu\.be)$/i.test(siteOf(url));

// The video a YouTube page is the own page of (a watch page's v=, a Short's or a live stream's
// /shorts/<id>, /live/<id>), or "".
function youTubeVideo(page) {
  try {
    const url = new URL(page);
    const [, kind, id] = url.pathname.split("/");
    const v = /^\/watch\/?$/.test(url.pathname) ? url.searchParams.get("v") : kind === "shorts" || kind === "live" ? id : "";
    return /^[\w-]{6,32}$/.test(v || "") ? v : "";
  } catch {
    return "";
  }
}

// The playlist a YouTube watch page plays from (…&list=<id>), or the one whose own page this is,
// as its own page, which yt-dlp lists; "" for none, or a list only YouTube makes as it plays (a
// mix, RD…; the queue, TLPQ…), which has no page of its own (video.js listPage: the menu offers
// it only when there is one).
function youTubeList(page) {
  try {
    const url = new URL(page);
    if (!/^\/(?:watch|playlist)\/?$/.test(url.pathname)) return "";
    const id = url.searchParams.get("list") || "";
    return /^[\w-]{10,64}$/.test(id) && !/^(?:RD|TLPQ|TLGG|UL)/.test(id) ? `https://www.youtube.com/playlist?list=${id}` : "";
  } catch {
    return "";
  }
}

// What a tab's page lists, as the toolbar button's menu says it: "playlist" (its own page),
// "channel" (a channel's home, videos, Shorts, live streams, playlists), "" for any other page.
function listKind(page) {
  if (!isYouTube(page)) return "";
  try {
    const { pathname } = new URL(page);
    if (/^\/playlist\/?$/.test(pathname)) return youTubeList(page) ? "playlist" : "";
    return /^\/(?:@[^/]+|(?:channel|c|user)\/[^/]+)(?:\/(?:featured|videos|shorts|streams|live|playlists|podcasts))?\/?$/.test(pathname) ? "channel" : "";
  } catch {
    return "";
  }
}

// What the player at `at` (the video's middle, in the sender's frame) plays: {address, page}, its
// watch address ("": a page without such a player, one too old for `world`, a page extensions may
// not read), and with `withFormats`, what it says of the video's formats (playingAt's `page`,
// as the page wrote it: read with ytFormats).
async function playerAt(sender, at, withFormats, onBar) {
  if (!at || !ext.scripting || !sender.tab) return { address: "", page: null };
  try {
    const [found] = await withTimeout(
      ext.scripting.executeScript({
        target: { tabId: sender.tab.id, frameIds: [sender.frameId || 0] },
        world: "MAIN",
        func: playingAt,
        args: [Number(at.x) || 0, Number(at.y) || 0, Boolean(withFormats), Boolean(onBar)],
      }),
      3000,
    );
    const r = found && found.result;
    const id = r && typeof r === "object" ? r.id : r;
    if (!/^[\w-]{6,32}$/.test(typeof id === "string" ? id : "")) return { address: "", page: null };
    const o = r && typeof r === "object" ? r : {};
    // Kept with the tab, in memory, for the look-up of this video (youtube.js).
    if (o.facts && typeof o.facts === "object") notePageFacts(sender.tab.id, id, o.facts);
    return { address: `https://www.youtube.com/watch?v=${id}`, id, main: o.main === true, page: o.page || null };
  } catch {
    return { address: "", page: null };
  }
}

// The watch address of what the player at `at` plays, or "" (playerAt).
async function playingVideo(sender, at) {
  return (await playerAt(sender, at, false)).address;
}

// A site's name for comparing two addresses: without its www., mobile or other front host
// (old.reddit.com is reddit.com), its short-link hosts as the site (fb.watch is Facebook's,
// twitter.com is x.com).
const SITE_ALIASES = { "fb.watch": "facebook.com", "twitter.com": "x.com" };
function siteKey(url) {
  const host = siteOf(url).replace(/^(www|m|mobile|web|touch|old|new|sh|music|geo|player)\./, "");
  return SITE_ALIASES[host] || host;
}

// The address the app looks a video up by: the one video's, never a list's. On YouTube that is
// what the player plays; else the address the content script named (video.js videoPage: the post
// the video sits in on a feed, #689), if it is this site's; else the page's. "" where nothing
// names the video: on YouTube (its own address is a list, the home page, a channel, to yt-dlp),
// and on a feed (`url` null: video.js found the page is many videos', LinkedIn's or Facebook's
// home, and no post around the video naming it).
async function videoAddress(m, page, sender) {
  const named = typeof m.url === "string" && /^https?:/i.test(m.url) ? m.url : "";
  if (isYouTube(page)) {
    // "Whole playlist…", or the button on its own page: the list of the tab's own address.
    if (m.list === true) return youTubeList(page);
    // A sound on its player's bar (video.js's dock: `kind` audio) is what the page plays.
    const playing = await playerAt(sender, m.at, false, m.kind === "audio");
    // The page's main player still on the video before (the page moved on to the next a moment
    // ago and its player hasn't loaded it yet), or on an ad: the tab's own address names the
    // video; never the last one, nor that one's formats.
    const own = youTubeVideo(page);
    if (own && playing.main && playing.id && playing.id !== own) return `https://www.youtube.com/watch?v=${own}`;
    return playing.address || (isYouTube(named) ? named : "");
  }
  if (m.url === null) return "";
  return named && siteKey(named) === siteKey(page) ? named : page;
}

// What the button's click is about, as the browser knows it: the address yt-dlp is given (`own`,
// the video's page), the video's own file or stream (`src`), the page's title, the tab as
// referrer, and the cookies of what yt-dlp asks. Null when nothing names the video.
async function videoTarget(m, page, sender) {
  const tab = sender.tab || {};
  await mediaBack;
  const named = await videoAddress(m, page, sender);
  const youtube = isYouTube(page);
  // The post a video in a feed sits in (#689): the app looks that up. Nothing names it (`url`
  // null): the feed is never sent as its page, only the video's own plain file, if it has one.
  // Either way no stream the tab loaded goes with it (a feed's first stream may be another
  // video's), nor the page's title (the feed's). A song on a music site's bar, whose link is its
  // own page, is one too: it has its own name all the same (`track`: what its player or its bar
  // says it plays), never the page's it is heard on.
  const post = !youtube && Boolean(named) && named !== page;
  const feed = !youtube && m.url === null;
  // A whole playlist (video.js's "Whole playlist…"): the list alone, neither the stream
  // nor the title of the video playing.
  const list = youtube && m.list === true;
  const src = await targetStream(m, page, sender, named);
  if (!named && !src) return null;
  const own = named || page;
  const track = !list && typeof m.track === "string" ? m.track.replace(/\s+/g, " ").trim().slice(0, 300) : "";
  return {
    own,
    src,
    track,
    // A player embedded from another site is named by the tab's page (videoTitle).
    title: !post && !feed && !list ? await videoTitle(m, sender) : track,
    referrer: tab.url && tab.url !== own ? tab.url : "",
    // The cookies of what yt-dlp is given (the app files them under its host), and of the page,
    // each under its own domain: the stream's own server may not be the page's, and its key may
    // be on the page's, behind the site's session. A stream's: with what the player's request
    // for it carried (sent.js withSent: its Cookie header as sent, its other headers).
    ...withSent(await videoCookies(src || own, { incognito: tab.incognito, storeId: tab.cookieStoreId }, src ? [tab.url || page] : []), src, storeOf({ cookieStoreId: tab.cookieStoreId, incognito: tab.incognito })),
  };
}

// The video's own file or the stream it plays, for the address `named` names it by (videoAddress),
// or "". The video's own file (video.js leaves it out beside a post a big site's reader knows), or
// a stream it plays, goes as `src`, with the page for its Referer. In a feed or a post, only a
// stream known to be that player's (its poster's id, its length: an X feed's video goes as its own
// HLS stream, not through X's API). A YouTube video its player names is yt-dlp's to read from its
// page alone, and a whole playlist is the list alone: no stream of the tab's is looked for
// (reading the answers the page fetched that may be streams took seconds on a slow network).
async function targetStream(m, page, sender, named) {
  await mediaBack;
  const youtube = isYouTube(page);
  if (youtube && (m.list === true || named)) return "";
  const strict = (!youtube && Boolean(named) && named !== page) || (!youtube && m.url === null);
  const file = typeof m.src === "string" && /^https?:/i.test(m.src) ? m.src : "";
  // Not played yet: the streams its page wrote for it (video/find.js `written`, with a click only),
  // read before they are believed, as any answer that may be one (sniffTab).
  if (!strict && Array.isArray(m.written) && sender.tab) {
    for (const url of m.written.slice(0, 5)) {
      if (typeof url === "string" && url.length <= URL_MAX && /^https?:/i.test(url)) noteMaybe({ tabId: sender.tab.id, frameId: sender.frameId, url }, { mime: "" });
    }
  }
  const poster = typeof m.poster === "string" && /^https?:/i.test(m.poster) ? m.poster : "";
  return file || (await streamFor(sender, { poster, duration: m.duration, strict }));
}
