// What the page's own data says of its videos: a listed site's API answers read in the page
// (pagedata/hook.js: teed, JSON only, within a size, only the answers the site's patterns name),
// the streams found in them (pagedata/find.js), kept with the tab and handed over with a click
// (background/page-data.js); and what a YouTube watch page knows as it plays (background/youtube.js).
import vm from "node:vm";
import assert from "node:assert/strict";
import { extensionText, fakeApi, load, settle, natives, ok } from "./harness.mjs";

const ask = (listeners, m, sender) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
const FB_SITE = { name: "facebook", hosts: ["facebook.com"], answers: ["^https://(www|web|m)\\.facebook\\.com/api/graphql/?(\\?|$)"], media: ["^https://[^/?#]+\\.fbcdn\\.net/"] };

// ---- the hook, in a page of its own --------------------------------------------------------------
{
  const target = new EventTarget();
  const told = [];
  let hellos = 0;
  target.addEventListener("ddm-page-data", (e) => told.push(JSON.parse(e.detail)));
  target.addEventListener("ddm-page-data-hello", () => hellos++);
  // The site's answers by address: [body, type, status, more headers].
  const served = {};
  let last = null;
  const pageFetch = (input) => {
    const url = typeof input === "string" ? input : input.url;
    const [body, type, status = 200, more = {}] = served[url] || ["", "text/plain", 404];
    last = Promise.resolve(new Response(body, { status, headers: { "content-type": type, ...more } }));
    return last;
  };
  // An XMLHttpRequest as the page's: its answer given by the test.
  class FakeXHR {
    constructor() {
      this.handlers = [];
      this.responseType = "";
    }
    addEventListener(kind, f) {
      if (kind === "load") this.handlers.push(f);
    }
    getResponseHeader() {
      return this.type;
    }
  }
  FakeXHR.prototype.open = function (method, url) {
    this.url = url;
  };
  FakeXHR.prototype.send = function () {
    const [body, type, status = 200] = served[new URL(this.url, "https://www.facebook.com/").href] || ["", "text/plain", 404];
    Object.assign(this, { responseText: body, type, status });
    // As a browser calls them: `this` the request.
    queueMicrotask(() => this.handlers.forEach((f) => f.call(this)));
  };
  const page = vm.createContext({
    fetch: pageFetch,
    XMLHttpRequest: FakeXHR,
    location: { href: "https://www.facebook.com/watch/" },
    addEventListener: target.addEventListener.bind(target),
    dispatchEvent: target.dispatchEvent.bind(target),
    CustomEvent,
    URL,
    TextDecoder,
  });
  vm.runInContext(extensionText("pagedata/hook.js"), page, { filename: "pagedata/hook.js" });
  // Twice, as two copies of the extension would: one hook.
  vm.runInContext(extensionText("pagedata/hook.js"), page, { filename: "pagedata/hook.js" });
  assert.equal(hellos, 1, "the hook asks for its patterns once");
  const gql = "https://www.facebook.com/api/graphql/";
  const answer = 'for (;;);{"data":{"video":{"id":"1"}}}';
  served[gql] = [answer, "text/html; charset=utf-8"];
  served["https://www.facebook.com/ajax/bz"] = ['{"other":1}', "application/json"];
  const run = (code) => vm.runInContext(code, page);
  // Before the patterns: the first answers held, then read or dropped by them.
  await run(`fetch("${gql}").then((r) => r.text())`);
  await run(`fetch("/ajax/bz").then((r) => r.text())`);
  await settle();
  assert.deepEqual(told, [], "nothing passed on before the patterns are known");
  target.dispatchEvent(new CustomEvent("ddm-page-data-rules", { detail: JSON.stringify(FB_SITE.answers) }));
  assert.deepEqual(told, [{ url: gql, text: answer }], "held answers: only those the patterns name");
  told.length = 0;

  // Teed: the page gets its own answer, the same promise and whole body, the hook a copy.
  const p = run(`globalThis.got = fetch("${gql}?q=1"); got`);
  assert.equal(p, last, "the page's fetch returns the site's answer itself, nothing in between");
  served[`${gql}?q=1`] = [answer, "application/json"];
  const p2 = run(`fetch("${gql}?q=1")`);
  const r2 = await p2;
  assert.equal(await r2.text(), answer, "the page reads its body whole");
  await settle();
  assert.deepEqual(told, [{ url: `${gql}?q=1`, text: answer }], "a copy read beside it");
  told.length = 0;

  // JSON only, a success only, within the size; an answer the patterns don't name never read.
  served[`${gql}?html`] = ["<html>not data</html>", "text/html"];
  served[`${gql}?bad`] = ['{"error":1}', "application/json", 500];
  served[`${gql}?big`] = [`{"a":"${"x".repeat((2 << 20) + 10)}"}`, "application/json"];
  served[`${gql}?long`] = ['{"a":1}', "application/json", 200, { "content-length": String((2 << 20) + 1) }];
  served[`${gql}?pic`] = ['{"a":1}', "image/png"];
  served["https://www.facebook.com/other/api"] = ['{"a":1}', "application/json"];
  for (const q of ["?html", "?bad", "?big", "?long", "?pic"]) await (await run(`fetch("${gql}${q}")`)).text();
  await (await run(`fetch("https://www.facebook.com/other/api")`)).text();
  await settle();
  assert.deepEqual(told, [], "not JSON, not a success, too large, a picture, another address: none passed on");

  // An XMLHttpRequest's answer, once loaded, read as the page reads it.
  served[`${gql}?xhr`] = ['{"data":2}', "application/json"];
  run(`const x = new XMLHttpRequest(); x.open("POST", "/api/graphql/?xhr"); x.send("q");`);
  await settle();
  assert.deepEqual(told, [{ url: `${gql}?xhr`, text: '{"data":2}' }], "an XMLHttpRequest's answer");
  // One request object sent again and again (a page that polls): each answer once, under the
  // address it was last opened with.
  told.length = 0;
  served[`${gql}?poll1`] = ['{"n":1}', "application/json"];
  served[`${gql}?poll2`] = ['{"n":2}', "application/json"];
  run(`globalThis.px = new XMLHttpRequest(); px.open("POST", "/api/graphql/?poll1"); px.send("q");`);
  await settle();
  run(`px.open("POST", "/api/graphql/?poll2"); px.send("q");`);
  await settle();
  run(`px.open("POST", "/api/graphql/?poll2"); px.send("q");`);
  await settle();
  assert.deepEqual(
    told.map((t) => t.url),
    [`${gql}?poll1`, `${gql}?poll2`, `${gql}?poll2`],
    "a polling request: each answer once, never again for every send before it",
  );
  ok("the page's own answers: teed, JSON only, within a size, only those the site's patterns name, never held up");
}

// ---- what an answer names --------------------------------------------------------------------------
const find = (() => {
  const world = vm.createContext({});
  vm.runInContext(extensionText("pagedata/find.js"), world, { filename: "pagedata/find.js" });
  return vm.runInContext("globalThis.__ddmPageFind", world);
})();
const site = (media) => ({ media: media.map((p) => new RegExp(p)) });
const plain = (x) => JSON.parse(JSON.stringify(x));
const streamsOf = (body, media, page, answer = "") => plain(find.streamsIn(find.parseAnswer(body), site(media), page, answer));
{
  const manifest = '<?xml version="1.0"?>\n<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" mediaPresentationDuration="PT61S"><Period><AdaptationSet mimeType="video/mp4"><Representation id="v" bandwidth="800000" height="720"><BaseURL>https://video.xx.fbcdn.net/v/dash_720.mp4</BaseURL></Representation></AdaptationSet></Period></MPD>';
  const video = (id, n) => ({
    __typename: "Video",
    id,
    playable_duration_in_ms: 61000,
    preferred_thumbnail: { image: { uri: `https://scontent.xx.fbcdn.net/v/t15/thumb_${n}.jpg?x=1` } },
    playable_url: `https://video.xx.fbcdn.net/v/t42/sd_${n}.mp4?a=1`,
    playable_url_quality_hd: `https://video.xx.fbcdn.net/v/t42/hd_${n}.mp4?a=1`,
    dash_manifest: manifest,
    elsewhere: "https://evil.test/v.mp4",
  });
  const body = `for (;;);${JSON.stringify({ data: { node: { id: "S_100200300", message: { text: "Our trip" }, attachments: [{ media: video("1234567890123", 1) }] } } })}\r\n${JSON.stringify({ data: { node: { media: video("9876543210987", 2) } } })}`;
  const page = "https://www.facebook.com/watch/?v=1";
  const s = streamsOf(body, FB_SITE.media, page);
  assert.deepEqual(
    s.map((x) => [x.kind, x.url.replace(/\?.*/, ""), x.video]),
    [
      ["file", "https://video.xx.fbcdn.net/v/t42/hd_1.mp4", "1234567890123"],
      ["file", "https://video.xx.fbcdn.net/v/t42/sd_1.mp4", "1234567890123"],
      ["dash", "https://www.facebook.com/watch/", "1234567890123"],
      ["file", "https://video.xx.fbcdn.net/v/t42/hd_2.mp4", "9876543210987"],
      ["file", "https://video.xx.fbcdn.net/v/t42/sd_2.mp4", "9876543210987"],
      ["dash", "https://www.facebook.com/watch/", "9876543210987"],
    ],
    "Facebook: each video's files (HD first) and its manifest held whole; no picture, nothing off its servers",
  );
  assert.equal(s[2].url, "https://www.facebook.com/watch/?v=1#ddm-dash-1234567890123", "a manifest held whole is named under the page");
  assert.equal(s[2].manifest, manifest);
  assert.deepEqual([s[0].duration, s[0].title, s[0].thumbnail], [61, "Our trip", "https://scontent.xx.fbcdn.net/v/t15/thumb_1.jpg?x=1"]);
  assert.ok(s[0].keys.includes("S_100200300") && s[0].keys.includes("1234567890123"), "the ids around it: the post's, the video's");

  // Instagram: a post's versions are one video's (their own ids are no video's).
  const ig = JSON.stringify({ items: [{ pk: "3100000000000000001", code: "Cabc123XYZ", video_duration: 12.5, caption: { text: "A cat" }, image_versions2: { candidates: [{ url: "https://scontent.cdninstagram.com/v/t51/cat.jpg", width: 640 }] }, video_versions: [{ type: 101, width: 720, height: 1280, url: "https://scontent.cdninstagram.com/o1/v/t16/cat_720.mp4?efg=1", id: "999" }, { type: 102, width: 480, height: 854, url: "https://scontent.cdninstagram.com/o1/v/t16/cat_480.mp4?efg=1", id: "998" }] }] });
  const i = streamsOf(ig, ["^https://[^/?#]+\\.(cdninstagram\\.com|fbcdn\\.net)/"], "https://www.instagram.com/p/Cabc123XYZ/");
  assert.deepEqual(i.map((x) => [x.video, x.width, x.height, x.duration, x.title]), [["3100000000000000001", 720, 1280, 12.5, "A cat"], ["3100000000000000001", 480, 854, 12.5, "A cat"]], "Instagram: one video, two sizes");
  assert.ok(i[0].keys.includes("Cabc123XYZ"), "the post's code, which its address names");

  // X: the variants of a tweet's video, their sizes from their addresses.
  const media = "1600009300000000000";
  const x = JSON.stringify({ data: { tweetResult: { result: { rest_id: "1600009362759733248", legacy: { full_text: "Launch", extended_entities: { media: [{ id_str: media, media_url_https: `https://pbs.twimg.com/ext_tw_video_thumb/${media}/pu/img/a.jpg`, video_info: { duration_millis: 17670, variants: [{ content_type: "application/x-mpegURL", url: `https://video.twimg.com/ext_tw_video/${media}/pu/pl/abc.m3u8?tag=12` }, { bitrate: 2176000, content_type: "video/mp4", url: `https://video.twimg.com/ext_tw_video/${media}/pu/vid/avc1/1280x720/x.mp4?tag=12` }, { bitrate: 832000, content_type: "video/mp4", url: `https://video.twimg.com/ext_tw_video/${media}/pu/vid/avc1/640x360/y.mp4?tag=12` }] } }] } } } } } });
  const t = streamsOf(x, ["^https://video\\.twimg\\.com/"], "https://x.com/nasa/status/1600009362759733248");
  assert.deepEqual(t.map((s) => [s.kind, s.video, s.width || 0, s.height || 0, s.bitrate || 0]), [["hls", media, 0, 0, 0], ["file", media, 1280, 720, 2176000], ["file", media, 640, 360, 832000]]);
  assert.deepEqual([t[1].duration, t[1].title, t[1].mime], [17.67, "Launch", "video/mp4"]);
  assert.ok(t[1].keys.includes("1600009362759733248"), "X: the tweet's id, which its address names");

  // TikTok: its player's addresses carry no file ending; its qualities' lists of servers.
  const tt = JSON.stringify({ itemInfo: { itemStruct: { id: "7300000000000000001", desc: "Dance", video: { id: "7300000000000000001", duration: 15, width: 576, height: 1024, cover: "https://p16-sign.tiktokcdn-us.com/obj/cover.jpeg", playAddr: "https://v16-webapp-prime.tiktok.com/video/tos/useast2a/abc/?a=1988", bitrateInfo: [{ Bitrate: 1200000, PlayAddr: { Width: 1080, Height: 1920, UrlList: ["https://v16-webapp-prime.tiktok.com/video/tos/useast2a/hq/?a=1988", "https://v19.tiktokcdn-us.com/hq"] } }] } } } });
  const k = streamsOf(tt, ["^https://[^/?#]+\\.(tiktokcdn(-[a-z]+)?\\.com|tiktokv\\.(com|us|eu)|tiktok\\.com|ibytedtos\\.com|byteoversea\\.com)/"], "https://www.tiktok.com/@a/video/7300000000000000001");
  assert.deepEqual(k.map((s) => [s.kind, s.width, s.height, s.bitrate || 0, s.duration, s.title]), [["file", 576, 1024, 0, 15, "Dance"], ["file", 1080, 1920, 1200000, 15, "Dance"]], "TikTok: its player's file and its qualities' first server each");

  // SoundCloud: the answer that is a stream's address, tied to the track its own address names.
  const sc = streamsOf('{"url":"https://cf-hls-media.sndcdn.com/playlist/abc.128.mp3/playlist.m3u8?Policy=1"}', ["^https://[^/?#]+\\.sndcdn\\.com/"], "https://soundcloud.com/a/b", "https://api-v2.soundcloud.com/media/soundcloud:tracks:123456789/abc/stream/hls?client_id=x");
  assert.deepEqual(sc.map((s) => [s.kind, s.video]), [["hls", "123456789"]], "SoundCloud: the stream's address, the track's id");

  // Vimeo's player configuration: its HLS stream and its files (its own JSON manifest isn't one).
  const vm1 = JSON.stringify({ video: { id: 76979871, title: "The New Vimeo Player", duration: 62, thumbs: { base: "https://i.vimeocdn.com/video/452001751" } }, request: { files: { hls: { cdns: { akfire_interconnect_quic: { url: "https://vod-adaptive-ak.vimeocdn.com/exp=1/76979871/playlist.m3u8?x=1" } } }, dash: { cdns: { akfire_interconnect_quic: { url: "https://vod-adaptive-ak.vimeocdn.com/exp=1/76979871/playlist.json" } } }, progressive: [{ url: "https://vod-progressive.akamaized.net/exp=1/76979871/720.mp4", width: 1280, height: 720, mime: "video/mp4" }] } } });
  const v = streamsOf(vm1, ["^https://[^/?#]+\\.(vimeocdn\\.com|akamaized\\.net)/"], "https://vimeo.com/76979871");
  assert.deepEqual(v.map((s) => [s.kind, s.video, s.title, s.duration]), [["hls", "76979871", "The New Vimeo Player", 62], ["file", "76979871", "The New Vimeo Player", 62]], "Vimeo: its HLS stream and its file, with the video's words");

  // Nothing that isn't JSON; nothing protected.
  assert.deepEqual(streamsOf("<html></html>", FB_SITE.media, page), []);
  assert.deepEqual(streamsOf(JSON.stringify({ id: "12345", dash_manifest: manifest.replace("<Period>", "<Period><ContentProtection/>") }), FB_SITE.media, page), [], "a protected manifest isn't taken");
  ok("what a site's answers name: Facebook's, Instagram's, X's, TikTok's, SoundCloud's and Vimeo's videos, each tied to its ids");
}

// ---- kept with the tab, handed over with a click ---------------------------------------------------
{
  const PAGE = "https://www.facebook.com/watch/?v=1234567890123";
  const sender = { id: "ours", url: PAGE, frameId: 0, tab: { id: 9, url: PAGE, incognito: false } };
  const bad = { name: "bad", hosts: ["bad.test"], answers: ["(unclosed"], media: ["^https://x/"] };
  const session = {};
  const { api, calls, listeners, store } = fakeApi({ firefox: false, session, tabs: { 9: { id: 9, url: PAGE } }, rules: { videoLookup: true, pageData: [FB_SITE, bad] }, lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1" } }) });
  let registered = [];
  api.scripting.registerContentScripts = async (list) => {
    calls.push(["register", plain(list)]);
    registered = list;
  };
  api.scripting.getRegisteredContentScripts = async () => registered;
  api.scripting.unregisterContentScripts = async ({ ids }) => {
    calls.push(["unregister", plain(ids)]);
    registered = registered.filter((s) => !ids.includes(s.id));
  };
  load(api, false);
  await settle();
  await settle();
  assert.deepEqual(store.rules.pageData.map((s) => s.name), ["facebook"], "the sites as the host said them, those whose patterns are expressions");
  const reg = calls.filter((c) => c[0] === "register").at(-1)[1];
  assert.deepEqual(
    reg.map((s) => [s.id, s.js, s.world || "ISOLATED", s.matches, s.runAt, s.allFrames]),
    [
      ["ddm-page-data-hook", ["pagedata/hook.js"], "MAIN", ["*://facebook.com/*", "*://*.facebook.com/*"], "document_start", true],
      ["ddm-page-data-read", ["pagedata/find.js", "pagedata/read.js"], "ISOLATED", ["*://facebook.com/*", "*://*.facebook.com/*"], "document_start", true],
    ],
    "the hook in the page's world and its reader, on the listed sites only, at their start, in every frame",
  );

  // What the reader found: kept, checked again (the site's servers, a manifest under the page).
  const manifest = '<MPD xmlns="urn:mpeg:dash:schema:mpd:2011"><Period/></MPD>';
  const found = [
    { url: "https://video.xx.fbcdn.net/v/hd_1.mp4", kind: "file", video: "1234567890123", duration: 61, title: "Trip", keys: ["S_100200300", "1234567890123"], thumbnail: "https://scontent.xx.fbcdn.net/v/thumb_1.jpg" },
    { url: "https://video.xx.fbcdn.net/v/sd_1.mp4", kind: "file", video: "1234567890123", duration: 61, keys: ["1234567890123"] },
    { url: `${PAGE}#ddm-dash-1234567890123`, kind: "dash", video: "1234567890123", manifest, keys: ["1234567890123"] },
    { url: "https://video.xx.fbcdn.net/v/other.mp4", kind: "file", video: "5555555555555", duration: 30, keys: ["5555555555555"] },
    { url: "https://evil.test/x.mp4", kind: "file", video: "1234567890123" },
    { url: "https://other.test/#ddm-dash-1", kind: "dash", manifest },
  ];
  assert.deepEqual(await ask(listeners, { type: "page-streams", streams: found }, sender), { ok: true });
  await settle();
  await new Promise((r) => setTimeout(r, 250));
  assert.ok(!JSON.stringify(store).includes("hd_1.mp4"), "never in the extension's lasting storage");
  assert.ok(JSON.stringify(session).includes("hd_1.mp4"), "kept in the session's memory with the tab's media");

  // Asked ahead (the pointer resting, no click): nothing goes for a video the page's data named.
  const before = natives(calls).length;
  assert.deepEqual(await ask(listeners, { type: "video-lookup", url: PAGE, duration: 61.2, at: { x: 1, y: 1 }, prefetch: true }, sender), { skipped: true });
  assert.equal(natives(calls).length, before, "nothing of the page's data sent before a click");
  // The click on the video: its streams and its manifest go with the look-up, not the other's.
  await ask(listeners, { type: "video-lookup", url: PAGE, duration: 61.2, at: { x: 1, y: 1 } }, sender);
  const m = natives(calls).find((x) => x.videoLookup);
  assert.deepEqual(m.pageStreams.map((s) => s.url), ["https://video.xx.fbcdn.net/v/hd_1.mp4", "https://video.xx.fbcdn.net/v/sd_1.mp4", `${PAGE}#ddm-dash-1234567890123`], "the clicked video's streams, as the page named them");
  assert.deepEqual(m.manifests, [{ url: `${PAGE}#ddm-dash-1234567890123`, text: manifest }], "its manifest's text with them");
  assert.ok(!m.pageStreams.some((s) => "manifest" in s || "keys" in s), "the streams alone: their text goes as a manifest");
  // A click the page's data can't tie to one video (a feed's, another length): nothing named goes.
  await ask(listeners, { type: "video-lookup", url: "https://www.facebook.com/", duration: 99, at: { x: 1, y: 1 } }, { ...sender, url: "https://www.facebook.com/" });
  assert.ok(!natives(calls).filter((x) => x.videoLookup).at(-1).pageStreams, "nothing it can't tie to the video");
  // The menu's file rows: the named files when the player's own file isn't known.
  const files = await ask(listeners, { type: "video-files", url: PAGE, duration: 61, at: { x: 1, y: 1 } }, sender);
  assert.equal(files.files.length, 2, "the page's named files as rows");
  // The window's click (Download a post opens from it) carries them too.
  await ask(listeners, { type: "video", url: PAGE, duration: 61, at: { x: 1, y: 1 } }, sender);
  assert.equal(natives(calls).filter((x) => x.video).at(-1).pageStreams.length, 3);

  // Turned off with the toolbar button: the scripts go.
  await api.storage.local.set({ paused: true });
  await settle();
  assert.equal(registered.length, 0, "paused: nothing reads the pages");
  ok("what the page named: kept with the tab in memory, checked again, the clicked video's handed over with its click");
}

// ---- YouTube: what its page knows -----------------------------------------------------------------
{
  const WATCH = "https://www.youtube.com/watch?v=aqz-KE-bpKQ";
  const yt = { id: "ours", url: WATCH, frameId: 0, tab: { id: 7, url: WATCH, incognito: false } };
  const facts = { visitorData: "CgtWaXNpdG9y%3D%3D", signedIn: false, client: "WEB", sts: 20788, hash: "05692067", sabr: true };
  const session = {};
  const { api, calls, listeners, store } = fakeApi({ firefox: false, session, tabs: { 7: { id: 7, url: WATCH } }, rules: { videoLookup: true }, playing: { id: "aqz-KE-bpKQ", main: true, page: null, facts }, lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1" } }) });
  load(api, false);
  await settle();
  // The page's media requests, its player request, its subtitles' (another video's).
  const req = (url, more = {}) => listeners.beforeRequest({ tabId: 7, frameId: 0, type: "xmlhttprequest", method: "POST", url, ...more });
  req("https://rr2---sn-x.googlevideo.com/videoplayback?expire=1&c=WEB&sabr=1&pot=MnGvsToken_-");
  const body = new TextEncoder().encode(JSON.stringify({ context: { client: { clientName: "WEB", visitorData: "CgtWaXNpdG9y%3D%3D" } }, videoId: "aqz-KE-bpKQ", serviceIntegrityDimensions: { poToken: "MnPlayerToken" } }));
  req("https://www.youtube.com/youtubei/v1/player?prettyPrint=false", { requestBody: { raw: [{ bytes: body.buffer }] } });
  req("https://www.youtube.com/api/timedtext?v=dQw4w9WgXcQ&pot=MnSubs&c=WEB", { method: "GET" });
  await settle();
  await settle();
  assert.ok(calls.some((c) => c[0] === "tab-message" && c[1] === 7 && c[2].type === "ddm-stream"), "the first media request: the frame told its stream is coming");
  await ask(listeners, { type: "video-lookup", url: WATCH, at: { x: 1, y: 1 } }, yt);
  const m = natives(calls).find((x) => x.videoLookup);
  assert.deepEqual(m.youtube, {
    video: "aqz-KE-bpKQ",
    visitorData: "CgtWaXNpdG9y%3D%3D",
    signedIn: false,
    client: "WEB",
    tokens: [
      { context: "gvs", token: "MnGvsToken_-" },
      { context: "player", token: "MnPlayerToken" },
    ],
    player: { sts: 20788, hash: "05692067" },
    sabr: true,
  }, "the page's session, its tokens for this video, its player's version, and SABR said");
  assert.ok(!m.pageStreams, "nothing named by page data on YouTube");
  await new Promise((r) => setTimeout(r, 250));
  assert.ok(!JSON.stringify(store).includes("MnGvsToken") && !JSON.stringify(session).includes("MnGvsToken"), "the tokens never stored, not even for the session");
  // Another video's look-up: neither the player's token nor the page's facts (its player plays another).
  await ask(listeners, { type: "video", url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ", at: { x: 1, y: 1 } }, { ...yt, url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ", tab: { id: 7, url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ" } });
  const other = natives(calls).filter((x) => x.video).at(-1).youtube;
  assert.ok(!other || !other.tokens.some((t) => t.context === "player"), "the player request's token is its video's alone");
  // Its captions, as its player asked for them: this video's alone, the whole request (a
  // translation is asked for at the same address).
  assert.equal(m.youtube.captions, undefined, "another video's captions are not this one's");
  const captions = "https://www.youtube.com/api/timedtext?v=aqz-KE-bpKQ&signature=A1&lang=en&fmt=json3&pot=MnSubs&c=WEB";
  req(captions, { method: "GET" });
  await ask(listeners, { type: "video", url: WATCH, at: { x: 1, y: 1 } }, yt);
  const own = natives(calls).filter((x) => x.video).at(-1).youtube;
  assert.equal(own.captions, captions);
  assert.ok(own.tokens.some((t) => t.context === "subs" && t.token === "MnSubs"));
  req(`${captions}&x=${"y".repeat(9000)}`, { method: "GET" });
  await ask(listeners, { type: "video", url: WATCH, at: { x: 1, y: 1 } }, yt);
  assert.equal(natives(calls).filter((x) => x.video).at(-1).youtube.captions, undefined, "one too long to be real: not sent");
  ok("YouTube: what its watch page knows and its requests carry go with the look-up of that video, in memory only");
}

// ---- what playingAt reads in a YouTube page (run in the page's own world) -------------------------
{
  const g = load(fakeApi({ firefox: false }).api, false);
  const cfg = {
    VISITOR_DATA: "CgtWaXNpdG9y",
    LOGGED_IN: false,
    STS: 20788,
    PLAYER_JS_URL: "/s/player/05692067/player_es6.vflset/en_US/base.js",
    INNERTUBE_CONTEXT: { client: { clientName: "WEB" } },
  };
  const sabrOnly = { videoDetails: { videoId: "aqz-KE-bpKQ" }, streamingData: { serverAbrStreamingUrl: "https://rr2---sn.googlevideo.com/videoplayback?x=1", adaptiveFormats: [{ itag: 137, mimeType: "video/mp4" }] } };
  let response = sabrOnly;
  const player = { id: "movie_player", getVideoData: () => ({ video_id: "aqz-KE-bpKQ" }), getPlayerResponse: () => response };
  const video = { paused: false, getBoundingClientRect: () => ({ left: 0, right: 100, top: 0, bottom: 60, width: 100, height: 60 }), closest: (sel) => (sel === ".html5-video-player" ? player : null) };
  g.window = { ytcfg: { get: (k) => cfg[k] } };
  g.document = { querySelectorAll: () => [video] };
  const facts = () => JSON.parse(JSON.stringify(g.playingAt(50, 30, false, false).facts));
  assert.deepEqual(facts(), { visitorData: "CgtWaXNpdG9y", signedIn: false, client: "WEB", sts: 20788, hash: "05692067", sabr: true });
  response = { ...sabrOnly, streamingData: { ...sabrOnly.streamingData, formats: [{ itag: 18, url: "https://rr2---sn.googlevideo.com/videoplayback?itag=18" }] } };
  assert.equal(g.playingAt(50, 30, true, false).facts.sabr, false, "a format with an address of its own: not SABR only");
  response = { videoDetails: { videoId: "otherVideo1" }, streamingData: { serverAbrStreamingUrl: "https://x.example/" } };
  assert.equal(facts().sabr, false, "another video's answer says nothing of this one");
  cfg.LOGGED_IN = "yes";
  assert.equal(facts().signedIn, null, "signed in or out only as the page says it");
  g.window = { ytcfg: { data_: { ...cfg, LOGGED_IN: true } } };
  assert.equal(facts().signedIn, true, "the page's configuration read without its getter too");
  ok("YouTube: the page's session, its player's version and SABR, as its own world says them");
}
