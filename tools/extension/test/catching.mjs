// Catching what the browser catches, sooner: the requests' own headers (G1), a service worker's
// requests (G5), playlists read in their frame (G6), the button as soon as a stream is seen (G7),
// Options' keys for any download (G8), prerendered pages (G9), blank and inline frames (G10).
import { readFileSync } from "node:fs";
import vm from "node:vm";
import assert from "node:assert/strict";
import { extensionText, fakeApi, load, settle, natives, serve, serveFrame, ok } from "./harness.mjs";
import { H, res } from "./helpers.mjs";

const PAGE = "https://watch.test/v/1";
const MASTER = "https://cdn.test/v/master.m3u8";
const VARIANT = "https://cdn.test/v/720/index.m3u8";
const MASTER_TEXT = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=1280x720\n720/index.m3u8\n";
const VARIANT_TEXT = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\ns0.ts\n#EXT-X-ENDLIST\n";
const sent = (url, headers, more = {}) => ({ requestId: more.requestId || url, url, tabId: 9, frameId: 0, type: "xmlhttprequest", method: "GET", requestHeaders: headers, ...more });
const header = (name, value) => ({ name, value });
// The button's click on the video in frame `frameId` of tab 9: what went to the app.
const click = async (listeners, calls, { frameId = 0, url = PAGE, origin } = {}) => {
  const sender = { id: "ours", url, frameId, tab: { id: 9, url: PAGE }, ...(origin ? { origin } : {}) };
  const before = natives(calls).length;
  await new Promise((r) => listeners.message({ type: "video", src: "" }, sender, r));
  return natives(calls).slice(before).find((m) => m.video);
};
const tabs = { 9: { id: 9, url: PAGE } };

// G1: a player's request for its stream carried the site's own token header, an Authorization,
// the page's Origin and a Cookie header with a partitioned cookie the cookies API doesn't list:
// the click hands them over (the browser's own headers never), the cookie in the header and in
// the jar (that host's alone). Only an answer that is media or a file keeps them; a new page or
// the tab closed drops them.
{
  serve({ [MASTER]: { body: MASTER_TEXT }, [VARIANT]: { body: VARIANT_TEXT } });
  const session = {};
  const { api, calls, listeners, store } = fakeApi({ firefox: false, tabs, session });
  const g = load(api, false);
  listeners.tabUpdated(9, { url: PAGE });
  await settle();
  listeners.sendHeaders(
    sent(MASTER, [
      header("Authorization", "Bearer abc"),
      header("X-Playback-Token", "t1"),
      header("Origin", "https://watch.test"),
      header("Cookie", "part=p1; sid=1"),
      header("User-Agent", "UA"),
      header("Accept", "*/*"),
      header("Sec-Fetch-Mode", "cors"),
      header("Referer", PAGE),
    ]),
  );
  listeners.responseStarted(res(MASTER, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { requestId: MASTER }));
  // A picture's request with the same token: never kept.
  listeners.sendHeaders(sent("https://cdn.test/thumb.jpg", [header("Authorization", "Bearer pic")]));
  listeners.responseStarted(res("https://cdn.test/thumb.jpg", "xmlhttprequest", H("image/jpeg"), { requestId: "https://cdn.test/thumb.jpg" }));
  await settle();
  const m = await click(listeners, calls);
  assert.equal(m.src, MASTER);
  assert.deepEqual(m.headers, [header("Authorization", "Bearer abc"), header("X-Playback-Token", "t1"), header("Origin", "https://watch.test")], "the site's own headers, never the browser's");
  assert.ok(m.cookies.startsWith("part=p1; sid=1"), "the Cookie header as sent");
  const part = m.cookieJar.find((c) => c.name === "part");
  assert.deepEqual(part && [part.domain, part.hostOnly], ["cdn.test", true], "a cookie the cookies API didn't list, in the jar for that host alone");
  assert.equal(g.sentFor("https://cdn.test/thumb.jpg"), null, "a picture's request: forgotten");
  assert.ok(g.sentFor(MASTER), "kept while the page stays");
  // Another page in the tab: what its requests carried goes.
  listeners.responseStarted({ type: "main_frame", tabId: 9, frameId: 0, statusCode: 200, url: "https://watch.test/v/2", responseHeaders: H("text/html") });
  listeners.tabUpdated(9, { url: "https://watch.test/v/2" });
  await settle();
  assert.equal(g.sentFor(MASTER), null, "another page: forgotten");
  assert.ok(!JSON.stringify([store, session]).includes("Bearer"), "never written to the browser's storage");
  ok("G1: a stream's request headers and cookies as the player sent them, handed over with it; a picture's never");
}

// G1: the browser tells a new page's answer and its player's first requests together (Firefox, on a
// busy computer): the new page's own are kept, only the last page's go.
{
  const { api, listeners } = fakeApi({ firefox: true, tabs });
  const g = load(api, true);
  const OLD = "https://cdn.test/old/master.m3u8";
  listeners.sendHeaders(sent(OLD, [header("Authorization", "Bearer old")]));
  listeners.responseStarted(res(OLD, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { requestId: OLD }));
  await settle();
  await new Promise((r) => setTimeout(r, 5));
  // In one go, nothing awaited between them.
  listeners.responseStarted({ requestId: "doc", type: "main_frame", tabId: 9, frameId: 0, statusCode: 200, url: "https://watch.test/v/3", responseHeaders: H("text/html"), timeStamp: Date.now() });
  listeners.sendHeaders(sent(MASTER, [header("Authorization", "Bearer new")]));
  listeners.responseStarted(res(MASTER, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { requestId: MASTER }));
  await settle();
  assert.equal(g.sentFor(OLD), null, "the last page's: forgotten");
  assert.deepEqual(g.sentFor(MASTER) && [...g.sentFor(MASTER).headers].map((h) => h.value), ["Bearer new"], "the new page's player's: kept");
  ok("G1: a new page told together with its player's first requests keeps what they carried");
}

// G1: a file the browser downloads (a page load answered with an attachment): the hand-off asks
// as the browser did; the tab closed, nothing is kept.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const FILE = "https://files.test/get?id=7";
  listeners.sendHeaders({ requestId: "r7", url: FILE, tabId: 4, frameId: 0, type: "main_frame", requestHeaders: [header("Authorization", "Basic dTpw"), header("Cookie", "chips=c1"), header("Host", "files.test")] });
  listeners.responseStarted({ requestId: "r7", type: "main_frame", tabId: 4, frameId: 0, statusCode: 200, url: FILE, responseHeaders: H("application/octet-stream", { "Content-Disposition": 'attachment; filename="report.zip"' }) });
  listeners.determining({ id: 70, url: FILE, filename: "report.zip" }, () => {});
  await settle();
  const [m] = natives(calls);
  assert.deepEqual(m.headers, [header("Authorization", "Basic dTpw")]);
  assert.equal(m.cookies, "chips=c1; sid=1", "as sent, then what the cookies API adds");
  listeners.tabRemoved(4);
  listeners.determining({ id: 71, url: FILE, filename: "report.zip" }, () => {});
  await settle();
  const again = natives(calls).at(-1);
  assert.equal(again.headers, undefined, "the tab closed: forgotten");
  ok("G1: a download asked for as the browser asked (its Authorization, its Cookie header); dropped with the tab");
}

// G5: a service worker's request for the page's stream comes with no tab: it is the tab's whose
// document sent it (its Referer), its stream, its headers.
{
  serve({});
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs });
  load(api, false);
  listeners.tabUpdated(9, { url: PAGE });
  listeners.responseStarted({ type: "main_frame", tabId: 9, frameId: 0, statusCode: 200, url: PAGE, responseHeaders: H("text/html; charset=utf-8") });
  await settle();
  const SW = "https://cdn.test/sw/master.m3u8";
  listeners.sendHeaders(sent(SW, [header("Referer", PAGE), header("X-Token", "w1")], { tabId: -1, frameId: -1, initiator: "https://watch.test" }));
  listeners.responseStarted(res(SW, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { tabId: -1, frameId: -1, requestId: SW, initiator: "https://watch.test" }));
  await settle();
  const m = await click(listeners, calls);
  assert.equal(m.src, SW, "the worker's stream is the tab's");
  assert.deepEqual(m.headers, [header("X-Token", "w1")]);
  ok("G5: a service worker's request is its page's tab's, by its Referer and origin");
}

// G6: a playlist its server answers once (or to the page alone): read in the player's frame, as
// the player got it, and handed over with the click and the look-up (`manifests`), its variant's
// too; never a copy-protected one's.
{
  serve({});
  serveFrame({ [MASTER]: { body: MASTER_TEXT }, [VARIANT]: { body: VARIANT_TEXT } });
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs, rules: { videoLookup: true }, lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1" } }) });
  load(api, false);
  listeners.tabUpdated(9, { url: PAGE });
  await settle();
  listeners.responseStarted(res(MASTER, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { frameId: 2 }));
  await settle();
  const m = await click(listeners, calls, { frameId: 2, url: "https://player.test/e/1" });
  assert.deepEqual(
    m.manifests,
    [
      { url: MASTER, text: MASTER_TEXT },
      { url: VARIANT, text: VARIANT_TEXT },
    ],
    "the master and its variant, as the frame read them",
  );
  const asked = calls.filter((c) => c[0] === "pageTexts");
  assert.ok(asked.length && asked.every((c) => c[2].tabId === 9 && c[2].frameIds[0] === 2), "read in the player's own frame");
  const lookupReply = await new Promise((r) => listeners.message({ type: "video-lookup", src: "", url: "https://player.test/e/1" }, { id: "ours", url: "https://player.test/e/1", frameId: 2, tab: { id: 9, url: PAGE } }, r));
  assert.ok(lookupReply.lookup, "looked up");
  const l = natives(calls).filter((x) => x.videoLookup).pop();
  assert.equal(l.manifests && l.manifests.length, 2, "the look-up has them too");
  serveFrame({ "https://cdn.test/drm/master.m3u8": { body: '#EXTM3U\n#EXT-X-SESSION-KEY:METHOD=SAMPLE-AES,URI="skd://k",KEYFORMAT="com.apple.streamingkeydelivery"\n' } });
  const g = load(api, false);
  assert.deepEqual([...g.manifestsOf([{ url: "https://cdn.test/drm/master.m3u8", at: "https://cdn.test/drm/master.m3u8", text: '#EXTM3U\n#EXT-X-SESSION-KEY:METHOD=SAMPLE-AES,KEYFORMAT="com.apple.streamingkeydelivery"\n' }])], [], "a copy-protected stream's: none");
  serveFrame({});
  ok("G6: a stream's playlists read in its frame, from the browser's cache first, and handed over");
}

// G6: a read that got nothing (the frame too slow, or gone) isn't kept: the next question reads
// again, and the stream's keys are looked for again too.
{
  serve({});
  serveFrame({});
  const { api, listeners } = fakeApi({ firefox: false, tabs });
  const g = load(api, false);
  listeners.tabUpdated(9, { url: PAGE });
  await settle();
  const late = "https://cdn.test/late/master.m3u8";
  assert.equal((await g.streamTexts(late, 9, 0)).length, 0, "nothing read yet");
  assert.equal((await g.streamKeyUrls(late, 9, 0)).length, 0);
  await settle();
  serveFrame({ [late]: { body: '#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI="key.bin"\n#EXTINF:6,\ns0.ts\n#EXT-X-ENDLIST\n' } });
  assert.equal((await g.streamTexts(late, 9, 0)).length, 1, "read again, not the empty answer kept");
  assert.deepEqual([...(await g.streamKeyUrls(late, 9, 0))], ["https://cdn.test/late/key.bin"], "its key found then");
  serveFrame({});
  ok("G6: a frame's read that got nothing isn't kept, nor its keys' absence");
}

// G7: a stream first seen for a frame: its button's answer asked now and kept for the site, and
// the frame told (`ddm-stream`) once per document; the frame's question then needs no app.
{
  serve({});
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs: { 9: { id: 9, url: PAGE } } });
  load(api, false);
  listeners.tabUpdated(9, { url: PAGE });
  await settle();
  listeners.responseStarted(res(MASTER, "xmlhttprequest", H("application/vnd.apple.mpegurl")));
  listeners.responseStarted(res(VARIANT, "xmlhttprequest", H("application/vnd.apple.mpegurl")));
  await settle();
  const told = calls.filter((c) => c[0] === "tab-message" && c[2].type === "ddm-stream");
  assert.equal(told.length, 1, "told once");
  assert.deepEqual([told[0][1], told[0][3]], [9, 0]);
  const panels = () => natives(calls).filter((m) => m.panel).length;
  assert.equal(panels(), 1, "the app asked as the stream was seen");
  const answer = await new Promise((r) => listeners.message({ type: "panel" }, { id: "ours", url: PAGE, frameId: 0, tab: { id: 9, url: PAGE } }, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.equal(answer.on, true);
  assert.equal(panels(), 1, "the page's question answered from what is kept");
  // The site's next page in the tab (a new document): its button needs no round trip either.
  const next = `${PAGE}?next=1`;
  listeners.responseStarted(res(next, "main_frame", H("text/html")));
  await settle();
  const again = await new Promise((r) => listeners.message({ type: "panel" }, { id: "ours", url: next, frameId: 0, tab: { id: 9, url: next } }, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.equal(again.on, true);
  assert.equal(panels(), 1, "the site's next page answered from what is kept");
  ok("G7: the button's answer asked as the stream is seen, the frame told at once, kept for the site");
}

// G7: video/soon.js, in a page's world: a frame told of its stream shows the button on its
// playing video and asks its qualities; a small player has it too if it is the frame's biggest.
{
  class HTMLVideoElement {
    constructor(w, h, paused = true) {
      Object.assign(this, { w, h, paused, isConnected: true, readyState: 4 });
    }
    getBoundingClientRect() {
      return { width: this.w, height: this.h };
    }
  }
  const world = vm.createContext({ HTMLVideoElement });
  vm.runInContext("globalThis.globalThis = globalThis;", world);
  vm.runInContext(extensionText("video/soon.js"), world, { filename: "video/soon.js" });
  const small = new HTMLVideoElement(160, 90, false);
  const thumb = new HTMLVideoElement(140, 79);
  const shown = [];
  const asked = [];
  const ctx = { videos: [small, thumb], never: false, panelOpts: {}, ask: async () => {}, autoShow: (v) => shown.push(v), askAhead: (v, why) => asked.push([v, why]), showsAsPlayer: () => true };
  const soon = vm.runInContext("globalThis.__ddmVideoParts", world).soon(ctx);
  assert.equal(soon.small(small, small.getBoundingClientRect()), false, "no stream known: the usual least size");
  soon.streamSeen();
  await settle();
  assert.equal(soon.small(small, small.getBoundingClientRect()), true, "the frame's biggest video, its stream known");
  assert.equal(soon.small(thumb, thumb.getBoundingClientRect()), false, "a smaller one beside it: never");
  assert.equal(soon.small(new HTMLVideoElement(100, 56), { width: 100, height: 56 }), false, "below 128 × 72: never");
  assert.deepEqual(shown, [small], "the playing one shows the button");
  assert.equal(asked.length, 2, "both asked about (each as the player it is)");
  ok("G7: video/soon.js shows the button as the stream is seen; small embedded players get it");
}

// G7, G10: the video button runs from the document's start, in blank, inline and blob: frames too.
{
  for (const f of ["manifest.json", "manifest.firefox.json", "manifest.safari.json"]) {
    const m = JSON.parse(extensionText(f));
    const button = m.content_scripts.find((c) => c.js.includes("video.js"));
    assert.equal(button.run_at, "document_start", `${f}: the button from the document's start`);
    for (const c of m.content_scripts) {
      assert.equal(c.match_about_blank, true, `${f}: ${c.js.at(-1)} in blank and inline frames`);
      if (f !== "manifest.safari.json") assert.equal(c.match_origin_as_fallback, true, `${f}: ${c.js.at(-1)} in blob: frames`);
    }
  }
  ok("G7, G10: the scripts from the document's start, in about:blank, about:srcdoc and blob: frames");
}

// G10: a player in an inline (srcdoc) or blob: frame: the click is its tab's page's.
{
  serve({});
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs });
  load(api, false);
  listeners.tabUpdated(9, { url: PAGE });
  await settle();
  listeners.responseStarted(res(MASTER, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { frameId: 4 }));
  await settle();
  let m = await click(listeners, calls, { frameId: 4, url: "about:srcdoc", origin: "https://watch.test" });
  assert.deepEqual([m.url, m.src], [PAGE, MASTER], "an inline frame: its tab's page, its stream");
  m = await click(listeners, calls, { frameId: 4, url: "blob:https://other.test/5d1c", origin: "https://other.test" });
  assert.equal(m.url, "https://other.test/", "a blob: frame of another site: that site");
  const g = load(api, false);
  assert.equal(g.senderPage({ frameId: 2, url: "about:blank", tab: { url: "chrome://newtab/" } }), null, "no web page around it: none");
  ok("G10: a player in an about:srcdoc or blob: frame is its page's");
}

// G9: a page the browser prerenders in a tab keeps what it loads apart: the page shown keeps its
// streams; shown, the prerendered page's become the tab's (its frame 0).
{
  serve({});
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs });
  load(api, false);
  listeners.tabUpdated(9, { url: PAGE });
  await settle();
  listeners.responseStarted(res(MASTER, "xmlhttprequest", H("application/vnd.apple.mpegurl")));
  const NEXT = "https://watch.test/v/next";
  const PRE = "https://cdn.test/next/master.m3u8";
  listeners.responseStarted({ type: "main_frame", tabId: 9, frameId: 6, documentLifecycle: "prerender", statusCode: 200, url: NEXT, responseHeaders: H("text/html") });
  listeners.responseStarted(res(PRE, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { frameId: 6, documentLifecycle: "prerender" }));
  await settle();
  assert.equal((await click(listeners, calls)).src, MASTER, "the page shown keeps its own stream");
  tabs[9] = { id: 9, url: NEXT };
  listeners.tabUpdated(9, { url: NEXT });
  await settle();
  const sender = { id: "ours", url: NEXT, frameId: 0, tab: { id: 9, url: NEXT } };
  const before = natives(calls).length;
  await new Promise((r) => listeners.message({ type: "video", src: "" }, sender, r));
  assert.equal(natives(calls).slice(before).find((x) => x.video).src, PRE, "shown: the prerendered page's stream, as its frame 0's");
  tabs[9] = { id: 9, url: PAGE };
  ok("G9: a prerendered page never wipes the page shown; shown, its streams are the tab's");
}

// G8: Options' keys for a download no link names (a button's, a form's, a script's): page.js
// tells the keys held and a press with them; the background leaves the next download to the
// browser (prevent) or takes it whatever its type (force, take).
{
  const pageCode = readFileSync(new URL("../../../extension/page.js", import.meta.url), "utf8");
  const told = [];
  const handlers = {};
  class Element {
    closest() {
      return null;
    }
  }
  const api = {
    runtime: { id: "ours", getManifest: () => ({}), sendMessage: async (m) => (told.push(JSON.parse(JSON.stringify(m))), { ok: true }) },
    storage: { local: { get: async () => ({ rules: { keys: { prevent: "alt", force: "ctrl+alt", take: "" } } }) }, onChanged: { addListener() {}, removeListener() {} } },
  };
  const window = {};
  vm.runInNewContext(pageCode, { chrome: api, Element, URL, Promise, navigator: { platform: "Win32" }, window, addEventListener: (n, f) => (handlers[n] = f), removeEventListener() {} });
  await settle();
  const key = (type, keys) => handlers[type]({ type, isTrusted: true, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...keys });
  key("keydown", { altKey: true });
  key("keydown", { altKey: true });
  key("keyup", {});
  assert.deepEqual(told.filter((m) => m.type === "keys"), [{ type: "keys", held: "prevent" }, { type: "keys", held: "" }], "told as they change, not on each key");
  handlers.click({ type: "click", button: 0, isTrusted: true, ctrlKey: true, altKey: true, shiftKey: false, metaKey: false, target: new Element() });
  assert.deepEqual(told.at(-1), { type: "press", held: "force" }, "a button pressed with the force keys");

  const { api: bg, calls, listeners } = fakeApi({ firefox: false });
  load(bg, false);
  const page = { id: "ours", url: "https://files.test/", frameId: 0, tab: { id: 3, url: "https://files.test/" } };
  const say = (m) => new Promise((r) => listeners.message(m, page, r));
  await say({ type: "keys", held: "prevent" });
  let suggested = false;
  listeners.determining({ id: 81, url: "https://files.test/a.zip", filename: "a.zip" }, () => (suggested = true));
  await settle();
  assert.ok(suggested && !natives(calls).length, "held: the browser's");
  await say({ type: "keys", held: "" });
  listeners.determining({ id: 82, url: "https://files.test/b.zip", filename: "b.zip" }, () => {});
  await settle();
  assert.equal(natives(calls).length, 1, "let go: DDM's again");
  await say({ type: "press", held: "force" });
  listeners.determining({ id: 83, url: "https://files.test/notes.txt", filename: "notes.txt" }, () => {});
  await settle();
  const forced = natives(calls).at(-1);
  assert.deepEqual([forced.url, forced.explicit], ["https://files.test/notes.txt", true], "pressed with the force keys: DDM's, whatever its type");
  suggested = false;
  listeners.determining({ id: 84, url: "https://files.test/c.txt", filename: "c.txt" }, () => (suggested = true));
  await settle();
  assert.ok(suggested, "a press counts for the next download only");
  await say({ type: "keys", held: "prevent" });
  listeners.focus(-1);
  listeners.determining({ id: 85, url: "https://files.test/d.zip", filename: "d.zip" }, () => {});
  await settle();
  assert.equal(natives(calls).at(-1).url, "https://files.test/d.zip", "the window left: no keys held");
  ok("G8: Options' keys held, or pressed on a button, govern the download it starts");
}

// A download carries the cookies and headers of its own window's request only: another Firefox
// container's (or a private window's) are never taken for it, and a newer request that carried
// nothing (signed out, a private window's) forgets the last one's.
{
  const { api, listeners } = fakeApi({ firefox: true, tabs });
  const g = load(api, true);
  listeners.tabUpdated(9, { url: PAGE });
  await settle();
  const FILE = "https://files.test/report.zip";
  const plain = (v) => JSON.parse(JSON.stringify(v));
  listeners.sendHeaders(sent(FILE, [header("Cookie", "sid=work"), header("X-Token", "w1")], { requestId: "c1", cookieStoreId: "firefox-container-1" }));
  listeners.responseStarted(res(FILE, "xmlhttprequest", H("application/zip", { "Content-Disposition": "attachment" }), { requestId: "c1", tabId: 9 }));
  await settle();
  assert.equal(plain(g.sentFor(FILE, "firefox-container-1")).cookie, "sid=work", "its own container's");
  assert.equal(g.sentFor(FILE, "firefox-default"), null, "never another container's");
  assert.equal(g.sentFor(FILE, "private"), null, "nor a private window's");
  listeners.sendHeaders(sent(FILE, [], { requestId: "c2", cookieStoreId: "firefox-private", incognito: true }));
  listeners.responseStarted(res(FILE, "xmlhttprequest", H("application/zip", { "Content-Disposition": "attachment" }), { requestId: "c2", tabId: 9 }));
  await settle();
  assert.equal(g.sentFor(FILE), null, "a newer request that carried nothing: the last one's forgotten");
  ok("a download's cookies and headers: its own container's or window's only, the newest request's");
}
