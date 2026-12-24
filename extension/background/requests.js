// What the page told us: forms posted, links clicked with Alt, redirects, pages loaded. A part of
// the background: background.js loads the parts in order, into one scope.

// ---- what the page told us: forms posted, links clicked with Alt -------------------------

// The loads a browser shows a file in: a tab, a frame, an <embed> or <object>.
const PAGE_LOADS = ["main_frame", "sub_frame", "object"];

// Forms posted in a page or frame, by address: a download one answers with is posted again by the
// app, with the same body (it can't be sent as a GET). Kept two minutes, and only while the form
// is the newest request for its address: a form sent again may order twice, so a plain link to
// the same address never takes it along, nor anything after the form was answered with a page or
// led on to another address (`asked`, `formAnswered`).
const posts = new Map();
const BODY_LIMIT = 512 * 1024;
// The Referer each page load was sent with, by request (Firefox, two minutes).
const referrers = new Map();

function forget(map, ms) {
  const now = Date.now();
  for (const [k, v] of map) if (now - v.at > ms) map.delete(k);
}

// A form's body as the browser sent it: its fields (formData: put together again in the
// form's own encoding once its Content-Type is known, `postOf`), or the raw bytes when they
// are text. Anything else (a file upload) can't be sent again: `body: null` leaves its download
// to the browser.
function formBody(details) {
  const rb = details.requestBody;
  if (!rb) return { body: null };
  if (rb.formData) {
    const fields = Object.entries(rb.formData).flatMap(([k, values]) => values.map((v) => [k, String(v)]));
    const size = fields.reduce((n, [k, v]) => n + k.length + v.length + 2, 0);
    return size > BODY_LIMIT ? { body: null } : { fields, type: "application/x-www-form-urlencoded" };
  }
  if (Array.isArray(rb.raw) && rb.raw.every((p) => p.bytes)) {
    const size = rb.raw.reduce((n, p) => n + p.bytes.byteLength, 0);
    if (size > BODY_LIMIT) return { body: null };
    const bytes = new Uint8Array(size);
    let at = 0;
    for (const p of rb.raw) {
      bytes.set(new Uint8Array(p.bytes), at);
      at += p.bytes.byteLength;
    }
    try {
      return { body: new TextDecoder("utf-8", { fatal: true }).decode(bytes), type: null };
    } catch {
      return { body: null };
    }
  }
  return { body: null };
}

// Forms whose answer sent the browser on to another address, asked for without the form ("303 See
// Other"), by their own: the file is there, and the form is done.
const wentOn = new Map();

// Where each load was started from, by address (two minutes): {site, tabId, tab}. `site`: the page
// whose link, form or script asked for it (Firefox; Chromium says its site only), "" for an address
// typed or a bookmark; `tab`: the page its tab showed then. A file of an excluded site may come from
// another server, and a link that stops working is asked for again on its page.
const startedFrom = new Map();
// When startedFrom was last cleared of what is too old to count (each use checks the age too): a
// busy page asks for many files a second, and a sweep each time would go through them all.
let startedSwept = 0;

// The web page tab `id` shows, else (a tab just opened for a link, still blank) the one of the tab
// that opened it; "" when neither shows one.
async function tabPage(id) {
  const web = (tab) => (/^https?:\/\//i.test(tab.url || "") ? tab.url : "");
  try {
    const tab = await ext.tabs.get(id);
    return web(tab) || (tab.openerTabId >= 0 ? web(await ext.tabs.get(tab.openerTabId)) : "");
  } catch {
    return ""; // closed already
  }
}

// A request for a page, a frame or a file began. The browser's downloads name no request, only an
// address, so what is kept by address must be of the newest request for it: one of its own
// clears what an earlier one left (a redirect keeps its request's number, and what led to it).
function asked(d) {
  const before = startedFrom.get(d.url);
  if (!before || before.id !== d.requestId) {
    if (Date.now() - startedSwept > 1000) {
      startedSwept = Date.now();
      forget(startedFrom, 120000);
    }
    const way = redirected.get(d.url);
    if (way && way.id !== d.requestId) redirected.delete(d.url);
    const from = d.originUrl || d.documentUrl || d.initiator || "";
    const site = /^https?:/i.test(from) ? from : "";
    const tabId = d.tabId >= 0 ? d.tabId : -1;
    startedFrom.set(d.url, { at: Date.now(), id: d.requestId, site, tabId, tab: site && tabId >= 0 ? tabPage(tabId) : null });
  }
  wentOn.delete(d.url);
  if (d.method === "POST") {
    forget(posts, 120000);
    posts.set(d.url, { ...formBody(d), at: Date.now(), id: d.requestId });
    return;
  }
  posts.delete(d.url);
  const script = sentKept.get(d.url);
  if (script) delete script.post;
  // The same request was a form a moment ago: its answer led on here.
  for (const [form, p] of posts) {
    if (p.id !== d.requestId) continue;
    posts.delete(form);
    redirected.delete(d.url);
    forget(wentOn, 120000);
    wentOn.set(form, { at: Date.now(), to: d.url });
  }
}

// The request `d` was answered with a page: a form that asked for it is done.
function formAnswered(d) {
  const p = posts.get(d.url);
  if (p && p.id === d.requestId) posts.delete(d.url);
}

if (ext.webRequest) {
  const navigations = { urls: ["<all_urls>"], types: PAGE_LOADS };
  ext.webRequest.onBeforeRequest.addListener((d) => void asked(d), navigations, ["requestBody"]);
  // A link's own download (its `download` name, the menu's Save link as) is no page load.
  ext.webRequest.onBeforeRequest.addListener((d) => void (d.method === "GET" && asked(d)), { urls: ["<all_urls>"], types: ["other"] });
  // The Content-Type the form went with (a multipart boundary must stay the same), and (Firefox)
  // the page a load came from, for a download caught from its answer (`headersReceived`).
  ext.webRequest.onBeforeSendHeaders.addListener(
    (d) => {
      const header = (n) => (d.requestHeaders || []).find((h) => h.name.toLowerCase() === n);
      if (FIREFOX) {
        forget(referrers, 120000);
        const ref = header("referer");
        if (ref && ref.value) referrers.set(d.requestId, { url: ref.value, at: Date.now() });
      }
      if (d.method !== "POST") return;
      const p = posts.get(d.url);
      const ct = header("content-type");
      if (p && p.id === d.requestId && ct && ct.value) p.type = ct.value;
    },
    navigations,
    ["requestHeaders"],
  );
}

// The form posted to `url` (within two minutes), as the app sends it again: urlencoded fields,
// or a raw text body with its own type. null: it can't be sent again (a file in it; a multipart
// form, whose fields the browser gives without its files): the browser keeps the download.
// `id`: the request the download is the answer to, where the browser says it (Firefox).
function postOf(url, id) {
  const p = posts.get(url);
  if (!p || Date.now() - p.at > 120000 || (id && p.id !== id)) return undefined;
  if (p.body === null || (p.fields && /multipart/i.test(p.type || ""))) return null;
  if (!p.fields) return { body: p.body, type: p.type };
  const params = new URLSearchParams();
  for (const [k, v] of p.fields) params.append(k, v);
  return { body: params.toString(), type: "application/x-www-form-urlencoded" };
}

// Where page loads' redirects started, by where they ended (two minutes): Firefox names a
// download by its last address only, and the app keeps the first (an expired signed link is
// renewed from it). `hops`: the addresses between the two, whose sites' cookies the app needs
// on the same way (`fileCookies`).
const HOPS_MAX = 10;
const redirected = new Map();
if (ext.webRequest && ext.webRequest.onBeforeRedirect) {
  ext.webRequest.onBeforeRedirect.addListener(
    (d) => {
      forget(redirected, 120000);
      const was = redirected.get(d.url);
      const before = was && was.id === d.requestId ? was : null;
      const hops = before ? [...before.hops, d.url].slice(-HOPS_MAX) : [];
      redirected.set(d.redirectUrl, { from: before ? before.from : d.url, hops, id: d.requestId, at: Date.now() });
    },
    { urls: ["<all_urls>"], types: [...PAGE_LOADS, "other"] },
  );
}

// The addresses the browser went through to `url`, between the first and it.
function hopsTo(url) {
  const r = redirected.get(url);
  return r && Date.now() - r.at < 120000 ? r.hops : [];
}

// Pages the browser loaded in a tab or frame (two minutes), by address (the listener below).
const loadedPages = new Map();

// The address a download was first asked for: the browser's own (Chromium), else the start of
// the redirects that led to it. Chromium also counts the page a script or a meta refresh left
// from as a download's start (#374: a thank-you page setting location.href to the installer);
// that page isn't the file, and asking it again would save the page under the file's name.
function firstUrl(item) {
  // A form that led on to the file: asked there, never at the form's address.
  const on = wentOn.get(item.url);
  if (on && Date.now() - on.at < 120000) return on.to;
  if (item.finalUrl && item.finalUrl !== item.url) {
    const page = loadedPages.get(item.url);
    return page && Date.now() - page.at < 120000 ? item.finalUrl : item.url;
  }
  const r = redirected.get(item.url);
  return r && Date.now() - r.at < 120000 ? r.from : item.url;
}

// What is known of the request download `item` came of (`url`: its last address), or undefined.
function startSeen(item, url) {
  return [firstUrl(item), item.url, url].map((u) => startedFrom.get(u)).find((s) => s && Date.now() - s.at < 120000);
}

// Where a download was started from: {page, sites}. `page`: the web page its tab showed then
// ("" when the browser doesn't say); `sites`: an address of every site it may be said to come
// from, for the excluded sites (the page's, a frame's in it, the referrer's, which is often cut
// to its site and which a page may hide).
async function startOf(item, url) {
  const seen = startSeen(item, url);
  const shown = (seen && seen.tab && (await seen.tab)) || "";
  const page = [firstUrl(item), item.url, url].includes(shown) ? "" : shown;
  const sites = [page, seen && seen.site, item.referrer].filter((u) => /^https?:/i.test(u || ""));
  return { page, sites };
}

// Links clicked with Options' keys that leave them to the browser (Alt; page.js), by address:
// {at, tab}. The download that follows is the browser's, under the link's own address,
// or once more under another one: the page the link opens may be a site's bot check, whose script
// goes on to the file. That page has BYPASS_CHECK_MS for it; another page in the tab BYPASS_MS.
const bypass = new Map();
const BYPASS_CHECK_MS = 60000;
const BYPASS_MS = 10000;

// Whether `item` is the download of a link left to the browser. `clicked`: a link just clicked
// without the keys (Safari's `link`): its own address only.
function leftByKeys(item, url, tabId, clicked) {
  forget(bypass, BYPASS_CHECK_MS);
  const own = [item.url, url, firstUrl(item)].filter((u) => bypass.has(u));
  if (own.length) {
    // That download only: a plain click on the same link afterwards is DDM's again.
    for (const u of own) bypass.delete(u);
    return true;
  }
  if (clicked) return false;
  const plain = (u) => String(u || "").split(/[?#]/)[0];
  const tab = tabId >= 0 ? tabId : (startSeen(item, url) || {}).tabId;
  for (const [link, b] of bypass) {
    const soon = Date.now() - b.at < BYPASS_MS;
    const check = Boolean(item.referrer) && plain(item.referrer) === plain(link);
    if (check || (soon && tab >= 0 && tab === b.tab)) {
      bypass.delete(link);
      return true;
    }
  }
  return false;
}

// Options' keys for a download no link names (a button's, a form's, a page script's: page.js):
// held as it comes (`keysHeld`, as the focused page last told: its keys up, or the page or the
// window left, clear it), or pressed with a click a moment before (`pressed`, PRESS_MS, for the
// next download only, however slow its server). "prevent" leaves it to the browser; "force" and
// "take" make it DDM's.
const PRESS_MS = 8000;
const KEYS_HELD_MS = 120000;
let keysHeld = { held: "", at: 0 };
let pressed = { held: "", at: 0 };
const KEY_NAMES = ["prevent", "force", "take"];
function noteKeys(held, press) {
  const k = { held: KEY_NAMES.includes(held) ? held : "", at: Date.now() };
  if (press) pressed = k;
  else keysHeld = k;
}
if (ext.windows && ext.windows.onFocusChanged) ext.windows.onFocusChanged.addListener(() => (keysHeld = { held: "", at: 0 }));

// The keys a download coming now was asked with: a press's (taken, once), else those held.
function heldFor() {
  if (pressed.held && Date.now() - pressed.at < PRESS_MS) {
    const { held } = pressed;
    pressed = { held: "", at: 0 };
    return held;
  }
  return keysHeld.held && Date.now() - keysHeld.at < KEYS_HELD_MS ? keysHeld.held : "";
}
