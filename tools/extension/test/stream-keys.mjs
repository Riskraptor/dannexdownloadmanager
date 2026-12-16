// A stream's AES-128 key whose server answers its player alone (#owner, Boomplay: "the stream's
// key was refused"): the key the player got itself (keys.js, in the page's own world), what the
// player's request for the key carried (sent.js: its 16-byte answer), repeated by the extension's
// own asks in the player's frame and handed over to DDM with the stream.
import vm from "node:vm";
import assert from "node:assert/strict";
import { extensionText, fakeApi, fetchedHeaders, load, settle, natives, serve, ok } from "./harness.mjs";
import { H, res } from "./helpers.mjs";

const PAGE = "https://www.song.test/songs/7";
const MASTER = "https://cdn.song.test/7/master.m3u8";
const MEDIA = "https://cdn.song.test/7/hi/index.m3u8";
const KEY = "https://cdn.song.test/resource/getKey";
const KEY_BYTES = new TextEncoder().encode("0123456789abcdef");
const KEY_HEX = Buffer.from(KEY_BYTES).toString("hex");
const MEDIA_TEXT = `#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI="${KEY}"\n#EXTINF:10,\na.ts\n#EXT-X-ENDLIST\n`;
const tabs = { 12: { id: 12, url: PAGE } };
const header = (name, value) => ({ name, value });
// A value from the extension's own world, as this one's (its arrays aren't this world's).
const plain = (v) => JSON.parse(JSON.stringify(v));
const sent = (url, headers, more = {}) => ({ requestId: url, url, tabId: 12, frameId: 0, type: "xmlhttprequest", method: "GET", requestHeaders: headers, ...more });
const click = async (listeners, calls) => {
  const sender = { id: "ours", url: PAGE, frameId: 0, tab: { id: 12, url: PAGE } };
  const before = natives(calls).length;
  await new Promise((r) => listeners.message({ type: "video", src: "" }, sender, r));
  return natives(calls).slice(before).find((m) => m.video);
};

// The player's key request carried its own header (the site's name for its player) and got 16
// bytes: kept. The extension's ask for the key in the player's frame repeats it (its server
// answers nothing else), and the header goes to DDM with the stream, for the stream's origin.
{
  serve({
    [MASTER]: { body: '#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=128000\nhi/index.m3u8\n' },
    [MEDIA]: { body: MEDIA_TEXT },
    [KEY]: { bytes: KEY_BYTES, wants: ["X-Song-Ref", "Player_WEB1"] },
  });
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs, pageMediaResult: [] });
  const g = load(api, false);
  listeners.tabUpdated(12, { url: PAGE });
  await settle();
  listeners.sendHeaders(sent(MASTER, [header("Accept", "*/*"), header("Referer", PAGE)]));
  listeners.responseStarted(res(MASTER, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { tabId: 12, requestId: MASTER }));
  listeners.sendHeaders(sent(KEY, [header("X-Song-Ref", "Player_WEB1"), header("Sec-Fetch-Mode", "cors"), header("Origin", "https://www.song.test")]));
  listeners.responseStarted(res(KEY, "xmlhttprequest", H("application/octet-stream", { "Content-Length": "16" }), { tabId: 12, requestId: KEY }));
  // A picture's answer (its length not a key's): never kept.
  listeners.sendHeaders(sent("https://cdn.song.test/pic.jpg", [header("X-Song-Ref", "pic")]));
  listeners.responseStarted(res("https://cdn.song.test/pic.jpg", "xmlhttprequest", H("image/jpeg", { "Content-Length": "5120" }), { tabId: 12, requestId: "https://cdn.song.test/pic.jpg" }));
  await settle();
  assert.deepEqual(plain(g.sentFor(KEY) && g.sentFor(KEY).headers.map((h) => h.name)), ["X-Song-Ref", "Origin"], "the key request's own headers, kept");
  assert.equal(g.sentFor("https://cdn.song.test/pic.jpg"), null, "a picture's: never");
  assert.deepEqual(plain(g.pageHeaders(KEY, MASTER)), [["X-Song-Ref", "Player_WEB1"]], "repeated in a frame: never what a fetch can't set (Origin)");
  assert.deepEqual(plain(g.pageHeaders(MEDIA, MASTER)), [], "the playlist's own request carried none of its own");
  const m = await click(listeners, calls);
  assert.equal(m.src, MASTER);
  assert.deepEqual(m.streamKeys, [{ url: KEY, key: KEY_HEX }], "the key, asked as the player asks it");
  assert.ok(fetchedHeaders.some(([u, h]) => u === KEY && h.some(([n, v]) => n === "X-Song-Ref" && v === "Player_WEB1")), "with the player's header");
  assert.ok(m.headers.some((h) => h.name === "X-Song-Ref" && h.value === "Player_WEB1"), "the key's header handed over with the stream (DDM's requests to its origin)");
  ok("a stream key's request: its player's own header kept, repeated by the extension's ask and handed over");
}

// The key the player got itself (keys.js): taken first, from the page's own world in any frame,
// and no server asked at all (a key that answers once, or just after its playlist was read).
{
  serve({
    [MASTER]: { body: '#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=128000\nhi/index.m3u8\n' },
    [MEDIA]: { body: MEDIA_TEXT },
    [KEY]: { status: 403, body: "refused" },
  });
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs, pageMediaResult: [], playerKeys: [{ url: KEY, key: KEY_HEX }, { url: "https://other.test/k", key: "00".repeat(16) }] });
  load(api, false);
  listeners.tabUpdated(12, { url: PAGE });
  await settle();
  listeners.responseStarted(res(MASTER, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { tabId: 12, requestId: MASTER }));
  await settle();
  const m = await click(listeners, calls);
  assert.deepEqual(m.streamKeys, [{ url: KEY, key: KEY_HEX }], "the player's own key, only the stream's");
  const kept = calls.find((c) => c[0] === "keptKeys");
  assert.ok(kept && kept[3] === "MAIN" && kept[2].allFrames && kept[2].tabId === 12, "read in the page's own world, every frame");
  assert.ok(!calls.some((c) => c[0] === "pageKeys"), "no server asked for a key the player had");
  ok("a stream's key as its player got it (keys.js): taken first, no key server asked");
}

// keys.js in a page: the 16-byte answers the page's own requests got (XMLHttpRequest with an
// ArrayBuffer, as hls.js asks; fetch), by address, last 32; nothing else; once per page.
{
  const listenersOf = new WeakMap();
  class XMLHttpRequest {
    open(method, url) {
      this.url = url;
    }
    addEventListener(type, f) {
      listenersOf.set(this, f);
    }
    send() {}
    answer(status, bytes, responseURL) {
      Object.assign(this, { status, response: bytes && bytes.buffer, responseURL: responseURL || "" });
      const f = listenersOf.get(this);
      if (f) f.call(this);
    }
  }
  const page = vm.createContext({
    location: { href: "https://www.song.test/songs/7" },
    URL,
    Uint8Array,
    ArrayBuffer,
    Promise,
    Map,
    WeakMap,
    Symbol,
    Object,
    Proxy,
    Reflect,
    Array,
    String,
    XMLHttpRequest,
    fetch: async (url) => {
      const bytes = url.endsWith("/k2") ? KEY_BYTES : new TextEncoder().encode("not a key: a longer answer");
      const r = {
        ok: true,
        url,
        bodyUsed: false,
        headers: { get: (n) => (n.toLowerCase() === "content-length" ? String(bytes.length) : null) },
        clone: () => r,
        arrayBuffer: async () => bytes.slice().buffer,
      };
      return r;
    },
  });
  page.globalThis = page;
  vm.runInContext(extensionText("keys.js"), page, { filename: "keys.js" });
  vm.runInContext(extensionText("keys.js"), page, { filename: "keys.js" });
  const x = new page.XMLHttpRequest();
  x.open("GET", "/resource/getKey");
  x.responseType = "arraybuffer";
  x.send();
  x.answer(200, KEY_BYTES, "https://www.song.test/resource/getKey");
  const y = new page.XMLHttpRequest();
  y.open("GET", "https://cdn.song.test/refused");
  y.responseType = "arraybuffer";
  y.send();
  y.answer(403, KEY_BYTES);
  const z = new page.XMLHttpRequest();
  z.open("GET", "https://cdn.song.test/long");
  z.responseType = "arraybuffer";
  z.send();
  z.answer(200, new Uint8Array(17));
  await page.fetch("https://cdn.song.test/k2");
  await page.fetch("https://cdn.song.test/notkey");
  await settle();
  const kept = vm.runInContext('globalThis[Symbol.for("ddm.keys")]', page);
  assert.deepEqual(
    JSON.parse(JSON.stringify(kept.asked(["https://www.song.test/resource/getKey", "https://cdn.song.test/k2", "https://cdn.song.test/refused", "https://cdn.song.test/long", "https://cdn.song.test/notkey"]))),
    [
      { url: "https://www.song.test/resource/getKey", key: KEY_HEX },
      { url: "https://cdn.song.test/k2", key: KEY_HEX },
    ],
    "the 16-byte answers of 2xx only, by their full address",
  );
  assert.deepEqual(JSON.parse(JSON.stringify(kept.asked(["https://elsewhere.test/k"]))), [], "only what was asked");
  ok("keys.js: a page's 16-byte key answers kept by address (XMLHttpRequest and fetch), nothing else");
}
