// YouTube: what its watch page knows as it plays, for the app's look-up of the video (yt-dlp's
// YouTube extractor's arguments: mdm_ipc::page::YouTubeFacts, mdm_tools::proc::youtube). A part
// of the background: background.js loads the parts in order, into one scope.
//
// yt-dlp reading a watch page again comes to YouTube as a stranger: no session of its own, no
// proof that a real player asks, a player script to fetch first. The page in the tab has all of
// that. What it knows (its visitor data, whether it is signed in, the client it plays as, its
// player script's version: messages.js playingAt) and the proof-of-origin tokens its own requests
// carry (its media requests' `pot`, its player request's, its subtitles') go with the look-up, so
// yt-dlp starts where the page already is. The requests are only looked at as they leave, never
// changed or held; what is taken stays in this script's memory (gone when the browser stops it or
// the tab closes) and goes to the app only with a look-up that a click, or the page's own video
// playing, asks for.
//
// The page's media requests say two more things. The first one for a page means its video's
// stream is coming (tab-media.js never notes YouTube's pieces): the frame is told (`streamSeen`),
// and the look-up starts then, not once the pointer has rested on the video. And a player fed only
// through YouTube's own streaming protocol (SABR: its requests say `sabr=1`) is noted: if yt-dlp
// then finds no format, the menu says why in plain words (the app's sabr_lookup_error).

// A token as YouTube writes it (base64url, maybe %-escaped), within reason.
const YT_TOKEN = /^[\w\-=%.]{1,4096}$/;
const YT_VIDEO = /^[\w-]{11}$/;
const YT_BODY_MAX = 256 << 10;
const YT_CAPTIONS_MAX = 8000;
// What the tab's requests carried: {gvs: {client: token}, player: {video, token, client},
// subs: {video, token, url}, visitorData, sabr: video id, announced}.
const ytTabs = new Map();
// What the tab's page said of the video it plays (playingAt): {video, facts}.
const ytPages = new Map();
const YT_TABS = 50;
ext.tabs.onRemoved.addListener((id) => {
  ytTabs.delete(id);
  ytPages.delete(id);
});

function ytTab(tabId) {
  let t = ytTabs.get(tabId);
  if (!t) {
    t = { gvs: {} };
    ytTabs.set(tabId, t);
    for (const id of ytTabs.keys()) {
      if (ytTabs.size <= YT_TABS) break;
      ytTabs.delete(id);
    }
  }
  return t;
}

// The page a request came from: Firefox says; else the tab's page as tab-media.js follows it.
const ytPageOf = (d) => (typeof d.documentUrl === "string" && d.documentUrl) || ((media.get(d.tabId) || {}).page || "");

// A request's JSON body (the player request's), or null.
function ytBody(d) {
  const raw = d.requestBody && Array.isArray(d.requestBody.raw) ? d.requestBody.raw : [];
  const bytes = raw.length === 1 && raw[0] && raw[0].bytes;
  if (!bytes || !bytes.byteLength || bytes.byteLength > YT_BODY_MAX) return null;
  try {
    const body = JSON.parse(new TextDecoder().decode(bytes));
    return body && typeof body === "object" ? body : null;
  } catch {
    return null;
  }
}

const ytClientName = (c) => (typeof c === "string" && /^[A-Z0-9_]{1,40}$/i.test(c) ? c.toUpperCase() : "");

function ytRequest(d) {
  if (!(d.tabId >= 0)) return;
  let url;
  try {
    url = new URL(d.url);
  } catch {
    return;
  }
  const q = url.searchParams;
  const tab = ytTab(d.tabId);
  if (/\.googlevideo\.com$/i.test(url.hostname) && url.pathname === "/videoplayback") {
    const pot = q.get("pot") || "";
    const client = ytClientName(q.get("c"));
    if (client && YT_TOKEN.test(pot)) tab.gvs[client] = pot;
    const page = ytPageOf(d);
    if (q.get("sabr") === "1") tab.sabr = youTubeVideo(page);
    // The first of a page's (in that frame): its stream is coming.
    const key = `${d.frameId || 0} ${page}`;
    if (tab.announced !== key) {
      tab.announced = key;
      streamSeen(d.tabId, d.frameId || 0);
    }
    return;
  }
  if (url.pathname === "/api/timedtext") {
    const [video, pot] = [q.get("v") || "", q.get("pot") || ""];
    // The whole request too: a translation is asked for as the player asked for its captions.
    const whole = url.protocol === "https:" && d.url.length <= YT_CAPTIONS_MAX ? d.url : "";
    if (YT_VIDEO.test(video)) tab.subs = { video, token: YT_TOKEN.test(pot) ? pot : "", url: whole };
    return;
  }
  if (/^\/youtubei\/v1\/player\/?$/.test(url.pathname)) {
    const body = ytBody(d);
    if (!body) return;
    const client = (body.context && body.context.client) || {};
    const visitor = typeof client.visitorData === "string" ? client.visitorData : "";
    if (YT_TOKEN.test(visitor)) tab.visitorData = visitor;
    const token = body.serviceIntegrityDimensions && body.serviceIntegrityDimensions.poToken;
    const video = typeof body.videoId === "string" ? body.videoId : "";
    if (YT_VIDEO.test(video) && typeof token === "string" && YT_TOKEN.test(token)) tab.player = { video, token, client: ytClientName(client.clientName) };
  }
}

if (ext.webRequest && ext.webRequest.onBeforeRequest) {
  const urls = ["*://*.googlevideo.com/videoplayback*", "*://*.youtube.com/youtubei/v1/player*", "*://*.youtube.com/api/timedtext*", "*://*.youtube-nocookie.com/youtubei/v1/player*"];
  try {
    ext.webRequest.onBeforeRequest.addListener(ytRequest, { urls, types: ["xmlhttprequest", "media", "other"] }, ["requestBody"]);
  } catch {
    // A browser that offers no request bodies here (Safari): the media requests alone.
    try {
      ext.webRequest.onBeforeRequest.addListener(ytRequest, { urls, types: ["xmlhttprequest", "media", "other"] });
    } catch {
      // No request listener at all: the page's own facts still go (playingAt).
    }
  }
}

// What playingAt read in tab `tabId`'s page about video `video` (its player's): kept for its look-up.
function notePageFacts(tabId, video, f) {
  if (!(tabId >= 0) || !YT_VIDEO.test(video)) return;
  const text = (s, max) => (typeof s === "string" && s.length <= max ? s : "");
  ytPages.set(tabId, {
    video,
    facts: {
      visitorData: YT_TOKEN.test(f.visitorData || "") ? f.visitorData : "",
      signedIn: typeof f.signedIn === "boolean" ? f.signedIn : null,
      client: ytClientName(f.client),
      sts: Number.isInteger(f.sts) && f.sts > 0 ? f.sts : 0,
      hash: /^[0-9a-f]{8,16}$/.test(text(f.hash, 16)) ? f.hash : "",
      sabr: f.sabr === true,
    },
  });
}

// What goes with the look-up of the YouTube video at `own` asked from tab `tabId`
// (mdm_ipc::page::YouTubeFacts), or null: the page's facts while its player plays that video,
// the media requests' token for the client it plays as (a session's), the player request's and
// the subtitles' only when they were that video's own.
function youTubeFacts(tabId, own) {
  const video = youTubeVideo(own);
  if (!YT_VIDEO.test(video)) return null;
  const page = ytPages.get(tabId);
  const p = page && page.video === video ? page.facts : null;
  const t = ytTabs.get(tabId) || { gvs: {} };
  const client = (p && p.client) || (t.player && t.player.video === video && t.player.client) || (Object.keys(t.gvs).length === 1 ? Object.keys(t.gvs)[0] : "");
  const tokens = [];
  if (client && t.gvs[client]) tokens.push({ context: "gvs", token: t.gvs[client] });
  if (t.player && t.player.video === video && (!client || t.player.client === client)) tokens.push({ context: "player", token: t.player.token });
  const subs = t.subs && t.subs.video === video ? t.subs : null;
  if (subs && subs.token) tokens.push({ context: "subs", token: subs.token });
  if (!p && !tokens.length && !(subs && subs.url)) return null;
  const visitorData = (p && p.visitorData) || t.visitorData || "";
  return {
    video,
    ...(visitorData ? { visitorData } : {}),
    ...(p && typeof p.signedIn === "boolean" ? { signedIn: p.signedIn } : {}),
    ...(client ? { client } : {}),
    tokens,
    ...(p && p.sts && p.hash ? { player: { sts: p.sts, hash: p.hash } } : {}),
    sabr: Boolean((p && p.sabr) || t.sabr === video),
    ...(subs && subs.url ? { captions: subs.url } : {}),
  };
}
