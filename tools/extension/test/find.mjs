// Which videos the page shows, where the button goes over them, and the streams a page wrote for
// a video not played yet (video/find.js, video/place.js's snap, and the background's part).
import vm from "node:vm";
import assert from "node:assert/strict";
import { extensionText, fakeApi, load, natives, ok, serve, settle } from "./harness.mjs";

// A page of made-up elements: enough of the DOM for video/find.js.
class El {
  constructor(localName, box = [0, 0, 0, 0], more = {}) {
    Object.assign(this, { localName, box, parentNode: null, children: [], style: {}, states: [], attributes: [], isConnected: true }, more);
  }
  add(...kids) {
    for (const k of kids) {
      k.parentNode = this;
      this.children.push(k);
    }
    return this;
  }
  get firstChild() {
    return this.children[0] || null;
  }
  getBoundingClientRect() {
    const [left, top, width, height] = this.box;
    return { left, top, width, height, right: left + width, bottom: top + height };
  }
  *all() {
    for (const k of this.children) {
      yield k;
      yield* k.all();
    }
  }
  querySelectorAll(sel) {
    const names = sel.split(",").map((s) => s.trim());
    return [...this.all()].filter((e) => names.some((n) => (n.startsWith("[") ? e.attributes.some((a) => `[${a.name}]` === n) : e.localName === n)));
  }
  matches(sel) {
    if (sel.includes("popover") && this.old) throw new SyntaxError("an older browser");
    return this.states.includes(sel);
  }
  contains(o) {
    return o === this || [...this.all()].includes(o);
  }
  closest(sel) {
    for (let n = this; n; n = n.parentNode) if (n.kind === sel) return n;
    return null;
  }
}
class HTMLVideoElement extends El {
  constructor(box, more = {}) {
    super("video", box, { readyState: 4, currentTime: 0, ...more });
  }
}
class HTMLAudioElement extends El {}

function page({ host = "films.test", body = [], scripts = [], chromium = true, under = null } = {}) {
  const html = new El("html", [0, 0, 1200, 800]).add(...body);
  const asked = [];
  const document = {
    documentElement: html,
    baseURI: `https://${host}/watch/7`,
    scripts: scripts.map((textContent) => ({ src: "", textContent })),
    fullscreenElement: null,
    elementFromPoint: () => under,
    querySelectorAll: (s) => html.querySelectorAll(s),
    createTreeWalker: (from) => {
      const all = [...from.all()];
      return { nextNode: () => all.shift() || null };
    },
  };
  const world = vm.createContext({
    HTMLVideoElement, HTMLAudioElement, NodeFilter: { SHOW_ELEMENT: 1 }, URL, document, innerWidth: 1200, innerHeight: 800,
    location: { hostname: host }, getComputedStyle: (e) => ({ visibility: "visible", display: "block", opacity: "1", ...e.style }),
  });
  vm.runInContext(extensionText("video/address.js"), world);
  vm.runInContext(extensionText("video/find.js"), world, { filename: "video/find.js" });
  const parts = vm.runInContext("globalThis.__ddmVideoParts", world);
  const ext = chromium ? { dom: { openOrClosedShadowRoot: (e) => (asked.push(e), e.closed || null) } } : {};
  const ctx = {
    MIN_W: 200, MIN_H: 112, MIN_AUDIO_H: 24, SITES: parts.address.SITES, siteName: parts.address.siteName, ext, root: new El("ddm-video-button"),
    get videos() { return html.querySelectorAll("video"); }, get audios() { return html.querySelectorAll("audio"); }, small: () => false,
  };
  const find = parts.find(ctx);
  ctx.eligible = (v) => find.showsAsPlayer(v);
  return { find, document, html, asked, ctx };
}

// A player in a closed shadow tree (a web component that keeps itself to itself) is found, as one
// in an open tree: by Chromium's call, by Firefox's property; the page's words aren't asked about.
{
  for (const chromium of [true, false]) {
    const video = new HTMLVideoElement([100, 100, 640, 360]);
    const tree = new El("#tree", [0, 0, 0, 0]).add(video);
    const player = new El("film-player", [100, 100, 640, 360], chromium ? { closed: tree } : { openOrClosedShadowRoot: tree });
    tree.host = player;
    const words = new El("p").add(new El("b"));
    const { find, asked } = page({ body: [player, words], chromium });
    assert.equal(find.videoAt(300, 300), video, chromium ? "Chromium" : "Firefox");
    assert.ok(!asked.includes(words) && !asked.includes(words.firstChild), "not every word");
  }
  ok("the button finds a player in a closed part of the page");
}

// TikTok's player: its <video> see-through, its picture drawn on a canvas of its size.
{
  const build = (time, canvasBox, style = {}) => {
    const video = new HTMLVideoElement([100, 0, 400, 700], { currentTime: time, style: { opacity: "0" } });
    const { find } = page({ body: [new El("div", [100, 0, 400, 700]).add(new El("div").add(video), new El("canvas", canvasBox, { style }))] });
    return find.showsAsPlayer(video);
  };
  assert.equal(build(3, [100, 0, 400, 700]), true);
  assert.equal(build(0, [100, 0, 400, 700]), false, "a backdrop that never played");
  assert.equal(build(3, [100, 0, 90, 90]), false, "another canvas of the page");
  assert.equal(build(3, [100, 0, 400, 700], { display: "none" }), false, "a canvas not shown");
  ok("the button shows over a video its page draws on a canvas (TikTok)");
}

// YouTube's player in another site's page, waiting for its click: its <video> has its full size,
// out of sight above the player.
{
  const video = new HTMLVideoElement([0, -360, 640, 360], { readyState: 0 });
  const player = new El("div", [0, 0, 640, 360], { kind: ".html5-video-player" }).add(video);
  const cover = new El("div");
  player.add(cover);
  const { find } = page({ host: "www.youtube.com", body: [player], under: cover });
  assert.equal(find.videoAt(300, 200), video);
  assert.equal(find.boxOf(video).top, 0, "over the player, not above the window");
  ok("the button shows over an embedded YouTube player before it plays");
}

// Over a player that pops up (a modal dialog, a popover) the button goes inside it: the browser
// draws those above everything else in the page.
{
  const video = new HTMLVideoElement([100, 100, 640, 360]);
  const tree = new El("#tree").add(video);
  const host = new El("film-player", [100, 100, 640, 360], { shadowRoot: tree });
  tree.host = host;
  const dialog = new El("dialog", [0, 0, 1200, 800]).add(host);
  const { find, html, document } = page({ body: [dialog] });
  assert.equal(find.layerOf(video), html, "a dialog of the page's own layer");
  dialog.states = ["dialog:modal"];
  assert.equal(find.layerOf(video), dialog, "through its shadow tree");
  dialog.states = [":popover-open"];
  assert.equal(find.layerOf(video), dialog);
  dialog.old = true;
  assert.equal(find.layerOf(video), html, "a browser without popovers");
  // In fullscreen: the element that fills the screen, when the video is in it.
  document.fullscreenElement = dialog;
  assert.equal(find.layerOf(video), dialog);
  const box = new El("div").add(video);
  tree.children = [];
  tree.add(box);
  document.fullscreenElement = host;
  tree.fullscreenElement = box;
  assert.equal(find.layerOf(video), box, "the one in the shadow tree, not its host");
  tree.fullscreenElement = video;
  assert.equal(find.layerOf(video), null, "a fullscreen <video> holds nothing");
  delete tree.fullscreenElement;
  document.fullscreenElement = new El("div");
  assert.equal(find.layerOf(video), null, "hidden behind another");
  ok("the button is drawn over players that pop up, and in what fills the screen");
}

// The streams a page wrote for a video that has loaded nothing yet.
{
  const { find } = page();
  const read = (text) => [...find.streamsIn(text, "https://films.test/watch/7")];
  assert.deepEqual(read('setup({"file":"https:\\/\\/cdn.test\\/v\\/master.m3u8?a=1\\u0026b=2","label":"720p"})'), ["https://cdn.test/v/master.m3u8?a=1&b=2"]);
  assert.deepEqual(read("src='/hls/7/index.m3u8'; other=`//cdn.test/x.mpd`"), ["https://films.test/hls/7/index.m3u8", "https://cdn.test/x.mpd"]);
  assert.deepEqual(read('if (u.endsWith(".m3u8") || /\\.m3u8$/.test(u)) load(`${base}/a.m3u8`); "x.m3u8s"'), [], "code names no stream");
  assert.equal(read(Array.from({ length: 50 }, (_, i) => `"https://cdn.test/${i}.m3u8"`).join()).length, 5);
  const began = Date.now();
  read(`"${"a=".repeat(1 << 20)}.m3u8 ${".m3u8".repeat(20000)}`);
  assert.ok(Date.now() - began < 3000, "a page made to be slow to read");

  const script = 'player({src: "https://cdn.test/v/master.m3u8"})';
  const video = (more) => new HTMLVideoElement([0, 0, 640, 360], { readyState: 0, ...more });
  const said = (opts, v = video()) => [...page({ scripts: [script], body: [v], ...opts }).find.written(v)];
  assert.deepEqual(said({}), ["https://cdn.test/v/master.m3u8"]);
  const own = video({ attributes: [{ name: "data-hls", value: "/own.m3u8" }] });
  assert.deepEqual(said({}, own), ["https://films.test/own.m3u8", "https://cdn.test/v/master.m3u8"], "the player's own first");
  assert.deepEqual(said({}, video({ readyState: 1 })), [], "it plays: the tab knows what it loaded");
  const two = video();
  assert.deepEqual(said({ body: [two, video()] }, two), [], "a page of several videos: whose is it?");
  assert.deepEqual(said({ host: "www.youtube.com" }), [], "a site read by its page");
  ok("a video not played yet: the streams its page wrote, read from the page alone");
}

// Such a stream is read by the click, in its frame, and goes to the app when it is one.
{
  const PAGE = "https://films.test/watch/7";
  const LIST = "https://cdn.test/v/master.m3u8";
  const MASTER = '#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=1280x720,CODECS="avc1.64001f,mp4a.40.2"\n720.m3u8\n';
  serve({ [LIST]: { body: MASTER } });
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs: { 9: { id: 9, url: PAGE } } });
  load(api, false);
  await settle();
  const ask = (m) => new Promise((r) => listeners.message(m, { id: "ours", url: PAGE, frameId: 0, tab: { id: 9, url: PAGE, incognito: false } }, (v) => r(JSON.parse(JSON.stringify(v)))));
  const asked = { src: "", title: "Tears", url: PAGE };
  await ask({ type: "video", ...asked });
  assert.ok(!natives(calls).filter((m) => m.video).at(-1).src, "nothing known: the page alone");
  await ask({ type: "video", ...asked, written: ["https://cdn.test/not-one.m3u8", LIST, "file:///c:/x.m3u8", 7] });
  const sent = natives(calls).filter((m) => m.video).at(-1);
  assert.deepEqual([sent.url, sent.src], [PAGE, LIST]);
  assert.ok(!JSON.stringify(natives(calls)).includes("file:///"));
  ok("a video not played yet: its page's stream goes to the app with the click");
}

// Dropped beside a corner it stays there; right at the corner it goes into it, whatever the size
// of the player.
{
  const stub = new Proxy(function () {}, { get: (_, k) => (k === Symbol.toPrimitive ? () => "" : stub), apply: () => stub });
  const world = vm.createContext({});
  vm.runInContext(extensionText("video/place.js"), world, { filename: "video/place.js" });
  const { snap } = vm.runInContext("globalThis.__ddmVideoParts", world).place(new Proxy({}, { get: (_, k) => (k === "CORNER_SPOTS" ? {} : stub) }));
  const at = (x, y, w = 1800, h = 1000) => ({ ...snap({ x: x / w, y: y / h }, w, h) });
  assert.deepEqual(at(1720, 3), { x: 1720 / 1800, y: 0 }, "80 pixels from the corner: there");
  assert.deepEqual(at(1770, 3), { x: 1770 / 1800, y: 0 }, "30 pixels from it too");
  assert.deepEqual(at(1792, 3), { x: 1, y: 0 });
  assert.deepEqual(at(15, 997), { x: 0, y: 1 }, "as near as a hand drops it in the corner");
  assert.deepEqual(at(2, 995), { x: 0, y: 1 });
  assert.deepEqual(at(60, 100), { x: 0, y: 0.1 }, "the nearest side in pixels");
  assert.deepEqual({ ...snap({ x: 0.97, y: 0 }) }, { x: 0.97, y: 0 }, "a place kept: as it was");
  assert.deepEqual({ ...snap({ x: 1, y: 0.02 }) }, { x: 1, y: 0.02 });
  ok("the button stays where it is dropped, by a corner too");
}
