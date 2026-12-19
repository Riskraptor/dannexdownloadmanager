// What the browser's own requests for a tab's media and files carried, and whose tab a request
// without one is. A part of the background: background.js loads the parts in order, into one scope.

// ---- the request as the browser sent it -------------------------------------------------------
// A player's request for its stream, or the browser's for a file, may carry what a program's
// wouldn't have: the Cookie header as sent (with the partitioned cookies, and those of an embedded
// frame's site, which the cookies API doesn't list for the page), an Authorization, a site's own
// token header, the page's Origin, and for a player's own POST its body. The app asks with the
// same (`sentFor`: the hand-off's `headers`, its cookies, its body), so a stream or a file behind
// those comes as the page got it. Only the answers that are media or files are kept (a request
// whose answer is a page, a picture, a script or data is forgotten as its answer starts), in
// memory only (never stored, never logged), SENT_MS, dropped with the tab.
const SENT_MS = 10 * 60000;
const SENT_MAX = 300;
const PENDING_MS = 60000;
const PENDING_MAX = 600;
// The request types a file or media comes as.
const SENT_TYPES = ["main_frame", "sub_frame", "xmlhttprequest", "media", "other"];
// The headers the browser sets for itself, which the app sets its own way (the Referer, the
// User-Agent and the Cookie go apart; `Range` and the cache's questions are its own), never
// repeated. The native host filters the same (mdm_ipc::BrowserHeader::kept).
const SENT_SKIP = /^(host|connection|keep-alive|content-length|content-type|cookie2?|expect|range|if-[\w-]+|accept|accept-encoding|accept-language|priority|purpose|referer|te|trailer|transfer-encoding|upgrade|upgrade-insecure-requests|user-agent|x-client-data|cache-control|pragma|dnt|sec-[\w-]+|proxy-[\w-]+)$/i;
const SENT_VALUE_MAX = 8192;
const SENT_HEADERS_MAX = 24;
const pendingSent = new Map(); // request id -> {at, url, headers, cookie, referer, post, first}
const sentKept = new Map(); // address -> {at, tabId, headers, cookie, post}

function forgetPending() {
  forget(pendingSent, PENDING_MS);
  for (const k of pendingSent.keys()) {
    if (pendingSent.size <= PENDING_MAX) break;
    pendingSent.delete(k);
  }
}

// The request's headers as kept: those to repeat, the Cookie header, the Referer.
function sentHeaders(list) {
  const headers = [];
  let cookie = "";
  let referer = "";
  for (const h of list || []) {
    const name = String(h.name || "");
    const value = typeof h.value === "string" ? h.value : "";
    const lower = name.toLowerCase();
    if (lower === "cookie") cookie = value;
    else if (lower === "referer") referer = value;
    else if (value && value.length <= SENT_VALUE_MAX && !SENT_SKIP.test(name) && headers.length < SENT_HEADERS_MAX) headers.push({ name, value });
  }
  return { headers, cookie, referer };
}

// A player's POST (its manifest asked with a body): the body, as a form's is kept (`formBody`).
function notePostBody(d) {
  if (d.method !== "POST" || !/^https?:/i.test(d.url)) return;
  forgetPending();
  const body = formBody(d);
  if (!body.fields && typeof body.body !== "string") return;
  pendingSent.set(d.requestId, { ...(pendingSent.get(d.requestId) || {}), at: Date.now(), postBody: body });
}

function noteSent(d) {
  if (!/^https?:/i.test(d.url) || d.url.length > URL_MAX) return;
  forgetPending();
  const was = pendingSent.get(d.requestId);
  const seen = sentHeaders(d.requestHeaders);
  // A redirect's next request has the same id: what the first one carried stays with its address
  // (the app asks that address first).
  const led = was && was.url && was.url !== d.url;
  const first = led ? was.first || { url: was.url, headers: was.headers, cookie: was.cookie, postBody: was.postBody } : was && was.first;
  pendingSent.set(d.requestId, {
    at: Date.now(),
    url: d.url,
    store: storeOf(d),
    ...seen,
    // A body goes on with a redirect only while the request stays a POST.
    ...(was && was.postBody && !(led && d.method && d.method !== "POST") ? { postBody: was.postBody } : {}),
    ...(first ? { first } : {}),
  });
}

if (ext.webRequest && ext.webRequest.onSendHeaders) {
  const filter = { urls: ["<all_urls>"], types: SENT_TYPES };
  // Chromium hands the Cookie, Origin and some others only to a listener asking for them.
  try {
    ext.webRequest.onSendHeaders.addListener(noteSent, filter, FIREFOX || SAFARI ? ["requestHeaders"] : ["requestHeaders", "extraHeaders"]);
  } catch {
    try {
      ext.webRequest.onSendHeaders.addListener(noteSent, filter, ["requestHeaders"]);
    } catch {
      // No request headers here (Safari): the hand-off goes with the cookies API's.
    }
  }
  try {
    ext.webRequest.onBeforeRequest.addListener(notePostBody, { urls: ["<all_urls>"], types: ["xmlhttprequest", "media", "other"] }, ["requestBody"]);
  } catch {
    // No bodies here.
  }
  // A failed request leaves nothing (a redirect's next request takes its place: noteSent).
  if (ext.webRequest.onErrorOccurred) {
    try {
      ext.webRequest.onErrorOccurred.addListener((d) => pendingSent.delete(d.requestId), filter);
    } catch {
      // Not in this browser.
    }
  }
}

// Is the answer `d` one whose request is worth keeping: media, a manifest, a file (a page load
// whose answer isn't a page: a download, a PDF), a stream's key?
function sentWorth(d) {
  if (d.statusCode && (d.statusCode < 200 || d.statusCode > 299)) return false;
  const type = headerOf(d, "content-type").split(";")[0].trim().toLowerCase();
  if (d.type === "main_frame" || d.type === "sub_frame") return !/^(text\/html|application\/xhtml\+xml)$/.test(type);
  if (/attachment/i.test(headerOf(d, "content-disposition"))) return true;
  // A player's request for a stream's AES-128 key (16 bytes): what it carried (a header the
  // player's script adds to it alone, the site's name for its player) is what the key's server
  // wants, and the extension's ask and DDM's repeat it (pageHeaders, streamHeaders).
  if (d.type !== "media" && Number(headerOf(d, "content-length")) === 16) return true;
  return Boolean(mediaKind({ ...d, tabId: Math.max(0, d.tabId) }));
}

function keepSent(url, tabId, s) {
  // The newest request for an address is the one its download repeats: one that carried
  // nothing (a private window's, another container's, signed out) forgets the last one's
  // cookies and headers, never left for it to take.
  sentKept.delete(url);
  if (!s || (!s.headers.length && !s.cookie && !s.post)) return;
  sentKept.set(url, { at: Date.now(), tabId, store: s.store || "", headers: s.headers, cookie: s.cookie, ...(s.post ? { post: s.post } : {}) });
  forget(sentKept, SENT_MS);
  for (const k of sentKept.keys()) {
    if (sentKept.size <= SENT_MAX) break;
    sentKept.delete(k);
  }
}

// The answer to a request began: kept if it is media or a file; the tab of one without (G5).
function sentAnswered(d, tabId) {
  const p = pendingSent.get(d.requestId);
  pendingSent.delete(d.requestId);
  if (!p || !sentWorth(d)) return;
  const bodyOf = (x) => (x.postBody ? postBodyOf(x.postBody) : null);
  keepSent(d.url, tabId, { headers: p.headers || [], cookie: p.cookie || "", post: bodyOf(p), store: p.store });
  if (p.first) keepSent(p.first.url, tabId, { headers: p.first.headers || [], cookie: p.first.cookie || "", post: bodyOf(p.first), store: p.store });
}

// A kept body as the app posts it again (`postOf`'s shape), or null.
function postBodyOf(b) {
  if (b.fields) {
    const params = new URLSearchParams();
    for (const [k, v] of b.fields) params.append(k, v);
    return { body: params.toString(), type: "application/x-www-form-urlencoded" };
  }
  return typeof b.body === "string" ? { body: b.body, type: b.type || "" } : null;
}

// What the browser's request for `url` carried, while kept: {headers: [{name, value}], cookie,
// post}, or null.
function sentFor(url, store) {
  const s = url && sentKept.get(url);
  if (!s || Date.now() - s.at >= SENT_MS) return null;
  // Another container's or a private window's (where the browser says whose: Firefox): never.
  if (store && s.store && store !== s.store) return null;
  return s;
}

// Whose cookies a request or a download is (Firefox's container, a private window), as Firefox
// says it; "" where the browser doesn't (Chromium's requests).
function storeOf(d) {
  if (!d) return "";
  if (d.cookieStoreId) return String(d.cookieStoreId);
  return d.incognito ? "private" : "";
}

// Headers a page's fetch can't set (the browser's own): never repeated in a frame.
const FETCH_FORBIDDEN = /^(origin|date|via|set-cookie|access-control-[\w-]+|accept-charset|content-length|cookie2?|dnt|expect|host|keep-alive|referer|te|trailer|transfer-encoding|upgrade|connection|sec-[\w-]+|proxy-[\w-]+)$/i;

// What the page's own request for `url` carried that a fetch from its frame repeats (a header its
// player's script adds: a token, the site's own name for its player), as [name, value] pairs: that
// request's, else, at the origin of stream `src`, what the player's request for the stream
// carried. [] when neither was seen.
function pageHeaders(url, src) {
  const own = sentFor(url);
  let list = own ? own.headers : [];
  if (!list.length && src && src !== url && originOf(src) && originOf(src) === originOf(url)) {
    const s = sentFor(src);
    list = s ? s.headers : [];
  }
  return list.filter((h) => !FETCH_FORBIDDEN.test(h.name)).map((h) => [h.name, h.value]);
}

// pageHeaders of each of `urls` that has some, by address (what a frame's reading takes).
function pageHeadersOf(urls, src) {
  const out = {};
  for (const u of urls) {
    const h = pageHeaders(u, src);
    if (h.length) out[u] = h;
  }
  return out;
}

// The headers handed over with stream `src`: what the player's request for it carried (`headers`)
// and, of the keys its playlists (`manifests`, as handed over) name on its origin, what the
// player's requests for them carried besides (a header its script adds to its key requests
// alone): DDM's requests to that origin repeat them (mdm_ipc's `headers`, for the stream's origin
// only).
function streamHeaders(headers, src, manifests) {
  const out = [...(headers || [])];
  const origin = originOf(src || "");
  if (!origin) return out;
  for (const m of manifests || []) {
    for (const key of hlsNames(m.text, m.base || m.url).keys) {
      const s = originOf(key) === origin ? sentFor(key) : null;
      for (const h of (s && s.headers) || []) {
        if (out.length < SENT_HEADERS_MAX && !out.some((o) => o.name.toLowerCase() === h.name.toLowerCase())) out.push(h);
      }
    }
  }
  return out;
}

// A hand-off's `headers`, when there are any.
const headersOf = (list) => (list && list.length ? { headers: list } : {});

const cookieNames = (header) => String(header || "").split(";").map((p) => p.split("=")[0].trim()).filter(Boolean);

// The Cookie header for `url`: the one its request carried (`sent`: the partitioned cookies, an
// embedded frame site's, which the cookies API doesn't list for the page), then those the API
// lists that it didn't (one its answer set since).
function cookiesAsSent(sent, listed) {
  if (!sent) return listed || "";
  const names = new Set(cookieNames(sent));
  const more = String(listed || "").split(";").map((p) => p.trim()).filter((p) => p && !names.has(p.split("=")[0].trim()));
  return [sent, ...more].join("; ");
}

// The jar with what the request for `url` carried that it lacks, each a cookie of that host alone.
function jarWithSent(jar, url, sent) {
  if (!sent) return jar;
  let u;
  try {
    u = new URL(url);
  } catch {
    return jar;
  }
  const host = u.hostname.toLowerCase();
  const takes = (c) => {
    const d = String(c.domain || "").toLowerCase().replace(/^\./, "");
    return host === d || (!c.hostOnly && host.endsWith(`.${d}`));
  };
  const have = new Set(jar.filter(takes).map((c) => c.name));
  const more = [];
  for (const part of sent.split(";")) {
    const at = part.indexOf("=");
    const name = (at < 0 ? part : part.slice(0, at)).trim();
    if (!name || have.has(name)) continue;
    have.add(name);
    more.push({ name, value: at < 0 ? "" : part.slice(at + 1).trim(), domain: host, hostOnly: true, path: "/", secure: u.protocol === "https:" });
  }
  return [...jar, ...more];
}

// A video's cookies (cookies.js videoCookies: {cookies, cookieJar}) with what the browser's own
// request for its stream `src` carried: its Cookie header as sent, its other headers.
function withSent(found, src, store) {
  const sent = src ? sentFor(src, store) : null;
  if (!sent) return found;
  return {
    cookies: cookiesAsSent(sent.cookie, found.cookies),
    cookieJar: jarWithSent(found.cookieJar || [], src, sent.cookie),
    ...(sent.headers.length ? { headers: sent.headers } : {}),
  };
}

// ---- the documents in each tab, and a request without a tab ---------------------------------
// A service worker's fetch for its page's player (a site that streams through its worker) comes
// with no tab (-1). It is the tab's whose frame is the page that asked (its Referer, Firefox's
// document address) or, failing that, of that origin (Chromium's initiator, Firefox's origin): the
// one that loaded a document or media last. DOCS_MAX documents a tab, forgotten with it.
const docs = new Map(); // tab id -> [{frameId, url, origin, at}]
const DOCS_MAX = 20;
const originOf = (u) => {
  try {
    const o = new URL(u).origin;
    return /^https?:/i.test(o) ? o : "";
  } catch {
    return "";
  }
};

function noteDoc(tabId, frameId, url, fresh) {
  if (!(tabId >= 0)) return;
  const list = fresh ? [] : docs.get(tabId) || [];
  const page = url.split("#")[0];
  const kept = list.filter((x) => x.frameId !== frameId);
  kept.push({ frameId, url: page, origin: originOf(page), at: Date.now() });
  docs.delete(tabId);
  docs.set(tabId, kept.slice(-DOCS_MAX));
}
ext.tabs.onRemoved.addListener((id) => docs.delete(id));

// The tab and frame request `d` (no tab of its own) belongs to, or null. `asked`: what its request
// carried (the Referer).
let tabsSeen = { at: 0, list: [] };
async function requestTab(d, referer) {
  const page = String(referer || d.documentUrl || "").split("#")[0];
  const origin = originOf(d.initiator || d.originUrl || page);
  if (!origin) return null;
  let best = null;
  for (const [tabId, list] of docs) {
    for (const doc of list) {
      const score = page && doc.url === page ? 3 : doc.origin === origin ? 1 : 0;
      if (score && (!best || score > best.score || (score === best.score && doc.at >= best.at))) best = { tabId, frameId: doc.frameId, score, at: doc.at };
    }
  }
  if (best) return { tabId: best.tabId, frameId: best.frameId };
  // Tabs from before this script started (it may have been stopped): by their address.
  try {
    if (Date.now() - tabsSeen.at > 2000) tabsSeen = { at: Date.now(), list: await ext.tabs.query({}) };
  } catch {
    return null;
  }
  const same = tabsSeen.list.filter((t) => originOf(t.url || "") === origin);
  const tab = same.find((t) => (t.url || "").split("#")[0] === page) || same.find((t) => t.active) || same[0];
  return tab ? { tabId: tab.id, frameId: 0 } : null;
}

if (ext.webRequest && ext.webRequest.onResponseStarted) {
  ext.webRequest.onResponseStarted.addListener(
    (d) => {
      const p = pendingSent.get(d.requestId);
      const html = /^\s*(text\/html|application\/xhtml)/i.test(headerOf(d, "content-type"));
      if ((d.type === "main_frame" || d.type === "sub_frame") && html && d.statusCode === 200 && d.tabId >= 0) {
        const shown = d.type === "main_frame" && !prerendering(d);
        noteDoc(d.tabId, shown ? 0 : d.frameId, d.url, shown);
      }
      if (d.tabId >= 0 || d.type === "main_frame" || d.type === "sub_frame") return sentAnswered(d, d.tabId);
      // A request without a tab (a service worker's): its tab found, it counts as that tab's
      // media (tab-media.js noteResponse) and its request as that tab's.
      const referer = (p && p.referer) || "";
      sentAnswered(d, -1);
      requestTab(d, referer)
        .then((t) => {
          if (!t) return;
          const s = sentKept.get(d.url);
          if (s) s.tabId = t.tabId;
          noteResponse({ ...d, tabId: t.tabId, frameId: t.frameId });
        })
        .catch(() => {});
    },
    { urls: ["<all_urls>"], types: SENT_TYPES },
    ["responseHeaders"],
  );
}

// The tab closed, or a new document in it, whose answer began at `since` (ms): what its requests
// carried goes with it, never what the new document's own did (the browser may tell the new page's
// answer and its player's first ones together, and its own are kept before this runs).
function dropSent(tabId, since) {
  for (const [k, s] of sentKept) if (s.tabId === tabId && !(since > 0 && s.at >= since)) sentKept.delete(k);
}
ext.tabs.onRemoved.addListener((id) => dropSent(id));
