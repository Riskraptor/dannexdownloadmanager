// The video button's question and the streams and files a page's players load: another DDM,
// manifests, a player's own files (TikTok's, X's), Options followed within seconds.
import vm from "node:vm";
import assert from "node:assert/strict";
import { fakeApi, served, serve, remoteAsked, load, settle, natives, ok } from "./harness.mjs";
import { ON, mp4 } from "./helpers.mjs";

// Another DDM chosen (#157): the button's question about a page, and a video, are never added
// there as a file (its remote control adds files by address: the page itself was added each time a
// page with a video opened); they go to this computer's DDM.
{
  const { api, calls, listeners, store } = fakeApi({ firefox: false });
  load(api, false);
  await settle();
  store.remote = { url: "https://server.test:8463/", token: "k" };
  remoteAsked.length = 0;
  const ask = (m, page = "https://tube.test/embed/9") =>
    new Promise((resolve) => {
      const async_ = listeners.message(m, { id: "ours", url: page, tab: { url: "https://blog.test/post", incognito: false } }, (r) =>
        resolve(JSON.parse(JSON.stringify(r))),
      );
      if (!async_) resolve(undefined);
    });
  await ask({ type: "panel" });
  await ask({ type: "video" });
  assert.deepEqual(
    remoteAsked.filter((r) => r.url.endsWith("api/add")),
    [],
    "nothing added on the other DDM",
  );
  assert.ok(natives(calls).some((m) => m.panel), "the question went to this computer's DDM");
  ok("another DDM: the video button's question and a video stay this computer's");
}

// The download button over videos: the page asks once a minute per site, a click opens the
// app's video window for the page the browser says sent it (with the tab as referrer and its
// cookies), "Never on this site" goes to the app and is remembered at once; nothing from
// another extension is answered.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const ask = (m, page = "https://tube.test/embed/1", sender) =>
    new Promise((resolve) => {
      // Plain copies: objects from the sandbox have its prototypes.
      const async_ = listeners.message(m, sender || { id: "ours", url: page, tab: { url: "https://blog.test/post", incognito: false } }, (r) =>
        resolve(JSON.parse(JSON.stringify(r))),
      );
      if (!async_) resolve(undefined);
    });
  assert.deepEqual(await ask({ type: "panel" }), ON);
  assert.deepEqual(await ask({ type: "panel" }, "https://tube.test/embed/2"), ON);
  assert.equal(natives(calls).filter((m) => m.panel).length, 1, "asked once for the site");
  assert.equal((await ask({ type: "video", page: "https://evil.test/" })).ok, true);
  const video = natives(calls).find((m) => m.video);
  assert.equal(video.url, "https://tube.test/embed/1", "the page the browser names, not the message's");
  assert.equal(video.referrer, "https://blog.test/post");
  assert.equal(video.cookies, "sid=1");
  // Each cookie with its domain and flags, for yt-dlp asking another host of the site.
  assert.deepEqual(video.cookieJar, [{ name: "sid", value: "1", domain: ".tube.test", hostOnly: false, path: "/", secure: true, expirationDate: 1893456000.5 }]);
  assert.deepEqual(await ask({ type: "hide-site", host: "elsewhere.test" }), { ok: true });
  assert.ok(natives(calls).some((m) => m.hideSite === "tube.test"));
  assert.deepEqual(await ask({ type: "panel" }, "https://tube.test/embed/3"), { on: false }, "off at once");
  assert.deepEqual(await ask({ type: "panel" }, "https://tube.test:8443/embed/4"), { on: false }, "whatever the port");
  assert.deepEqual(await ask({ type: "video" }, "javascript:alert(1)"), { ok: false });
  // The video's own address, when the content script names one of its site's: a watch page opened
  // from a mix or a playlist is the list in the address bar, but the video the button is on is one
  // video. The tab stays the referrer, and its cookies are read for that address.
  assert.equal((await ask({ type: "video", url: "https://tube.test/watch?v=abc123" })).ok, true);
  const own = natives(calls).filter((m) => m.video).at(-1);
  assert.equal(own.url, "https://tube.test/watch?v=abc123", "the video's own page");
  assert.equal(own.referrer, "https://blog.test/post");
  assert.equal(own.cookies, "sid=1");
  // Another site's address is not the page's: ignored, as any message content was before.
  assert.equal((await ask({ type: "video", url: "https://evil.test/watch?v=abc123" })).ok, true);
  assert.equal(
    natives(calls).filter((m) => m.video).at(-1).url,
    "https://tube.test/embed/1",
    "another site's address is ignored",
  );
  assert.equal(await ask({ type: "panel" }, "https://x.test/", { id: "someone-else", url: "https://x.test/", tab: {} }), undefined);
}
// A player playing a stream (HLS) from a blob: the button sends the manifest its frame loaded
// first; the tab going elsewhere forgets it.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const sender = { id: "ours", url: "https://news.test/story", frameId: 0, tab: { id: 5, url: "https://news.test/story" } };
  listeners.responseStarted({ tabId: 5, frameId: 0, url: "https://cdn.test/v/master.m3u8?t=1", responseHeaders: [] });
  listeners.responseStarted({ tabId: 5, frameId: 0, url: "https://cdn.test/v/720p.m3u8", responseHeaders: [] });
  listeners.responseStarted({ tabId: 5, frameId: 0, url: "https://cdn.test/v/seg1.ts", responseHeaders: [{ name: "Content-Type", value: "video/mp2t" }] });
  const send = (m) => new Promise((r) => listeners.message(m, sender, r));
  await send({ type: "video", src: "", title: "A story's film" });
  const first = natives(calls).find((m) => m.video);
  assert.deepEqual([first.src, first.title], ["https://cdn.test/v/master.m3u8?t=1", "A story's film"], "the page's title goes with its stream");
  listeners.tabUpdated(5, { url: "https://news.test/other" });
  await send({ type: "video", src: "" });
  assert.equal(natives(calls).filter((m) => m.video)[1].src, undefined, "forgotten on another page");
  ok("streams: the frame's manifest goes with the button");
}
// #155: the right-click menu on a player playing from a blob: sends the manifest its frame loaded
// (it sent the page alone, which yt-dlp answered "Unsupported URL"), with the manifest's cookies;
// a manifest's own link goes with its cookies too; the button asks for the stream's cookies.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  listeners.responseStarted({ tabId: 7, frameId: 2, url: "https://cdn.test/s/master.m3u8", responseHeaders: [] });
  listeners.responseStarted({ tabId: 7, frameId: 0, url: "https://other.test/x/main.mpd", responseHeaders: [] });
  await listeners.menu(
    { menuItemId: "mdm-link", srcUrl: "blob:https://player.test/1", frameId: 2, frameUrl: "https://player.test/embed", pageUrl: "https://blog.test/post" },
    { id: 7, incognito: false, title: "A post with a film" },
  );
  await settle();
  const m = natives(calls).find((x) => x.video);
  assert.deepEqual(
    [m.url, m.src, m.referrer, m.explicit, m.title],
    ["https://player.test/embed", "https://cdn.test/s/master.m3u8", "https://blog.test/post", true, "A post with a film"],
    "the frame's stream, not the page alone; the tab's title names its file",
  );
  assert.ok(calls.some((c) => c[0] === "cookies" && c[1].url === "https://cdn.test/s/master.m3u8"), "the stream's cookies");
  await listeners.menu({ menuItemId: "mdm-link", linkUrl: "https://cdn.test/s/other.m3u8", pageUrl: "https://blog.test/post" }, { id: 7, incognito: false, title: "A post with a film" });
  await settle();
  const linked = natives(calls).filter((x) => x.video)[1];
  assert.deepEqual([linked.src, linked.title], ["https://cdn.test/s/other.m3u8", "A post with a film"], "a manifest's link: named after its tab");
  assert.ok(calls.some((c) => c[0] === "cookies" && c[1].url === "https://cdn.test/s/other.m3u8"), "the manifest's cookies");
  // Firefox names no address for a player fed by a MediaSource: the same stream goes.
  await listeners.menu({ menuItemId: "mdm-link", mediaType: "video", frameId: 2, frameUrl: "https://player.test/embed", pageUrl: "https://blog.test/post" }, { id: 7, incognito: false });
  await settle();
  assert.equal(natives(calls).filter((x) => x.video).pop().src, "https://cdn.test/s/master.m3u8", "Firefox: no srcUrl");
  // Nothing loaded in that tab: the page, as before (a page yt-dlp may know).
  await listeners.menu({ menuItemId: "mdm-link", srcUrl: "blob:https://tube.test/2", frameId: 0, pageUrl: "https://tube.test/watch" }, { id: 9, incognito: false });
  await settle();
  const page = natives(calls).filter((x) => x.video).pop();
  assert.deepEqual([page.url, page.src], ["https://tube.test/watch", undefined]);
  // The button: the stream's cookies, not the page's.
  const sender = { id: "ours", url: "https://blog.test/post", frameId: 0, tab: { id: 7, url: "https://blog.test/post" } };
  calls.length = 0;
  await new Promise((r) => listeners.message({ type: "video", src: "" }, sender, r));
  assert.ok(calls.some((c) => c[0] === "cookies" && c[1].url === "https://other.test/x/main.mpd"), "the button: the stream's cookies");
  ok("#155: the right-click menu on a stream's player sends its manifest; cookies of the stream");
}

// The files a player played (TikTok's: a whole MP4 its player fetched in ranges and plays from a
// blob:, its own address in no element): noted from the ranges' answers as one file of the whole
// size, offered by the button's menu once its header says it is the clicked player's (its length,
// its picture's size), and the one picked handed to the app as a download with the browser's
// cookies and the page as its Referer. Never a DASH stream's piece, another player's file, or one
// of two videos of the same length; never listed by "Download all videos and audio" unread.
{
  const page = "https://www.tiktok.com/@scout2015/video/6718335390845095173";
  const sender = { id: "ours", url: page, frameId: 0, tab: { id: 9, url: page, incognito: false } };
  const ask = (listeners, m) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  const cdn = (name) => `https://v16-webapp-prime.tiktok.com/video/tos/alisg/${name}/?a=1988&mime_type=video_mp4&tk=tt_chain_token`;
  const ranged = (listeners, url, total, mime = "video/mp4", tabId = 9) =>
    listeners.responseStarted({ tabId, frameId: 0, type: "xmlhttprequest", statusCode: 206, url, responseHeaders: [{ name: "Content-Type", value: mime }, { name: "Content-Range", value: `bytes 0-45055/${total}` }] });
  const { api, calls, listeners } = fakeApi({ firefox: false });
  const g = load(api, false);
  serve({});
  // The clicked one (10.5 s, 576x1024), the next in the feed (133 s), TikTok's own placeholder clip.
  served[cdn("current")] = { bytes: mp4({ seconds: 10.496 }) };
  served[cdn("next")] = { bytes: mp4({ seconds: 133.2, width: 1080, height: 1920 }) };
  ranged(listeners, cdn("current"), 1202896);
  ranged(listeners, cdn("current"), 1202896);
  ranged(listeners, cdn("next"), 22000000);
  // A piece its address names, and a small ranged answer: pieces of a stream, never files.
  ranged(listeners, "https://scontent.test/v/x.mp4?bytestart=0&byteend=900", 5000000);
  ranged(listeners, "https://cdn.test/small.mp4", 300000);
  listeners.responseStarted({ tabId: 9, frameId: 0, type: "media", statusCode: 206, url: "https://sf16.ttwstatic.test/playback1.mp4", responseHeaders: [{ name: "Content-Type", value: "video/mp4" }, { name: "Content-Range", value: "bytes 0-197970/197971" }] });
  await settle();
  const noted = JSON.parse(JSON.stringify(vm.runInContext("media", g).get(9).items.map((it) => [it.url.split("/")[6] || it.url, it.kind, it.size, Boolean(it.ranged)])));
  assert.deepEqual(noted, [["current", "video", 1202896, true], ["next", "video", 22000000, true], ["https://sf16.ttwstatic.test/playback1.mp4", "video", 197971, false]], "one file per address, its whole size");
  assert.deepEqual(JSON.parse(JSON.stringify(await g.playedFiles(9))), ["https://sf16.ttwstatic.test/playback1.mp4"], "Download all: a ranged file isn't listed unread");
  // The click on the current video: its file, read and offered; the placeholder (another player's
  // own file) not read at all.
  const asked = { type: "video-files", src: "", url: page, title: "TikTok - Make Your Day", duration: 10.610113, width: 576, height: 1024, others: ["https://sf16.ttwstatic.test/playback1.mp4"] };
  const r = await ask(listeners, asked);
  assert.equal(typeof r.token, "string");
  assert.deepEqual(r.files, [{ n: 0, ext: "mp4", size: 1202896, height: 576, audio: false, own: false }], "called by its shorter side");
  assert.deepEqual(calls.filter((c) => c[0] === "mediaHead").pop()[1], [cdn("current"), cdn("next")], "the tab's files of that kind, not the other player's");
  assert.ok(!natives(calls).some((m) => m.url), "nothing sent to the app yet");
  // Picked: a download of that file, with the page as its Referer and the app's title for it.
  const picked = await ask(listeners, { type: "video-file", token: r.token, file: 0, title: "Scout, Suki & Stella: a 10/10 nap" });
  assert.deepEqual(picked, { ok: true });
  const h = natives(calls).filter((m) => m.url).pop();
  assert.deepEqual(
    [h.url, h.referrer, h.filename, h.size, h.mime, h.explicit, h.cookies, h.userAgent],
    [cdn("current"), page, "Scout, Suki & Stella  a 10 10 nap.mp4".replace("  ", " "), 1202896, "video/mp4", true, "sid=1", "UA"],
  );
  assert.ok(calls.some((c) => c[0] === "cookies" && c[1].url === cdn("current")), "the file's own server's cookies");
  // Without the app's title: the page's (it is the video's own page).
  await ask(listeners, { type: "video-file", token: r.token, file: 0 });
  assert.equal(natives(calls).filter((m) => m.url).pop().filename, "TikTok - Make Your Day.mp4");
  // Not from this offer, a number it didn't offer, another page: nothing.
  assert.deepEqual(await ask(listeners, { type: "video-file", token: "other", file: 0 }), { ok: false, why: "gone" });
  assert.deepEqual(await ask(listeners, { type: "video-file", token: r.token, file: 1 }), { ok: false, why: "gone" });
  const elsewhere = { ...sender, tab: { ...sender.tab, url: "https://www.tiktok.com/@other/video/1" } };
  assert.deepEqual(await new Promise((res) => listeners.message({ type: "video-file", token: r.token, file: 0 }, elsewhere, (x) => res(JSON.parse(JSON.stringify(x))))), { ok: false, why: "gone" });
  // The next video in the feed, nothing naming its post: its own file, untitled (the feed's
  // title isn't its), named after the site.
  const next = await ask(listeners, { ...asked, url: null, duration: 133.25, width: 1080, height: 1920 });
  assert.deepEqual(next.files.map((f) => [f.size, f.height]), [[22000000, 1080]]);
  await ask(listeners, { type: "video-file", token: next.token, file: 0 });
  assert.equal(natives(calls).filter((m) => m.url).pop().filename, "www.tiktok.com video.mp4".replace("www.", ""));
  // A length no file has, none known: nothing offered.
  assert.deepEqual((await ask(listeners, { ...asked, duration: 31 })).files, []);
  assert.deepEqual((await ask(listeners, { ...asked, duration: 0 })).files, []);
  // A player playing its own file: that file, unread, its own (the app looks it up too).
  const own = await ask(listeners, { ...asked, src: "https://sf16.ttwstatic.test/playback1.mp4", played: "https://sf16.ttwstatic.test/playback1.mp4", width: 640, height: 360 });
  assert.deepEqual(own.files, [{ n: 0, ext: "mp4", size: 197971, height: 360, audio: false, own: true }]);
  // A manifest is never a file.
  listeners.responseStarted({ tabId: 9, frameId: 0, type: "xmlhttprequest", url: "https://cdn.test/v/master.m3u8", responseHeaders: [] });
  await settle();
  assert.deepEqual((await ask(listeners, { ...asked, src: "https://cdn.test/v/master.m3u8", played: "", duration: 99 })).files, []);
  // Nor is a playlist the browser's own HLS player plays (`<video src>`), at an address with no
  // extension, served as a file: read, it is the tab's stream, never a file row (which led to the
  // plain engine on a few KB of text).
  const native = "https://srv1.cdn.test/aes/0/9f86d081884c7d659a2feaa0";
  served[native] = { body: "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4.0,\n/aes/2/9f86d081884c7d659a2feaa0/0\n#EXT-X-ENDLIST\n" };
  listeners.responseStarted({ tabId: 9, frameId: 0, type: "media", statusCode: 200, url: native, responseHeaders: [{ name: "Content-Type", value: "application/octet-stream" }, { name: "Content-Length", value: "120" }] });
  await settle();
  assert.deepEqual((await ask(listeners, { ...asked, src: native, played: native, duration: 16 })).files, [], "the native player's playlist: no file");
  const kept = vm.runInContext("media", g).get(9).items.find((it) => it.url === native);
  assert.equal(kept && kept.kind, "hls", "noted as the tab's stream once read");
  // Of no length said (sent in chunks): noted as its file at once, as before, and read when the
  // player is asked about: a playlist becomes the stream, a file stays one.
  const chunked = "https://srv2.cdn.test/aes/0/60303ae22b998861bce3b28f";
  served[chunked] = { body: "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=60000\n/aes/1/60303ae22b998861bce3b28f\n" };
  const clip = "https://files.test/play?id=5";
  served[clip] = { bytes: mp4({ seconds: 16 }) };
  for (const u of [chunked, clip]) listeners.responseStarted({ tabId: 9, frameId: 0, type: "media", statusCode: 200, url: u, responseHeaders: [{ name: "Content-Type", value: "application/octet-stream" }] });
  await settle();
  const kindOf = (u) => vm.runInContext("media", g).get(9).items.find((it) => it.url === u)?.kind;
  assert.deepEqual([kindOf(chunked), kindOf(clip)], ["video", "video"], "noted as files on sight");
  assert.deepEqual((await ask(listeners, { ...asked, src: chunked, played: chunked, duration: 33 })).files, [], "a playlist after all: no file");
  await ask(listeners, { ...asked, src: clip, played: clip, duration: 16 });
  assert.deepEqual([kindOf(chunked), kindOf(clip)], ["hls", "video"], "read: a stream, a file");
  ok("a player's files: noted from its ranges, read and offered, the one picked handed over with the page's cookies and Referer");
}
{
  const page = "https://feed.test/";
  const sender = { id: "ours", url: page, frameId: 0, tab: { id: 4, url: page, incognito: false } };
  const ask = (listeners, m) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  const file = (n) => `https://cdn.feed.test/v/${n}.mp4`;
  const typed = (listeners, url, size) => listeners.responseStarted({ tabId: 4, frameId: 0, type: "xmlhttprequest", statusCode: 200, url, responseHeaders: [{ name: "Content-Type", value: "video/mp4" }, { name: "Content-Length", value: String(size) }] });
  const { api, listeners } = fakeApi({ firefox: false });
  const g = load(api, false);
  serve({});
  // Two videos of one length (15 s): their picture's size tells them apart; when it doesn't, neither is sure.
  served[file("a")] = { bytes: mp4({ seconds: 15, width: 720, height: 1280 }) };
  served[file("b")] = { bytes: mp4({ seconds: 15.3, width: 1080, height: 1920, v1: true }) };
  // A DASH representation (fragmented): never offered, whatever its length.
  served[file("dash")] = { bytes: mp4({ seconds: 15, width: 640, height: 360, mvex: true }) };
  for (const n of ["a", "b", "dash"]) typed(listeners, file(n), 3 << 20);
  await settle();
  const want = (w, h) => ({ type: "video-files", url: null, duration: 15, width: w, height: h });
  assert.deepEqual((await ask(listeners, want(720, 1280))).files.map((f) => f.height), [720], "its picture's size");
  assert.deepEqual((await ask(listeners, want(1080, 1920))).files.map((f) => f.height), [1080], "a 64-bit header too");
  assert.deepEqual((await ask(listeners, want(640, 360))).files, [], "two of one length, neither of its size: none");
  // One video's two qualities (one length to 50 ms): both, best first.
  served[file("b")] = { bytes: mp4({ seconds: 15.01, width: 1080, height: 1920 }) };
  // Read again (the headers read are kept by address).
  vm.runInContext("offers", g).clear();
  vm.runInContext("heads", g).clear();
  assert.deepEqual((await ask(listeners, want(0, 0))).files.map((f) => f.height), [1080, 720]);
  // The page can't read it (a server whose CORS allows the page no Range: Reddit's): read from the
  // extension itself.
  const inPage = api.scripting.executeScript;
  api.scripting.executeScript = async (q) => (q.func && q.func.name === "mediaHead" ? [{ result: [null, null, null] }] : inPage(q));
  vm.runInContext("offers", g).clear();
  vm.runInContext("heads", g).clear();
  assert.deepEqual((await ask(listeners, want(720, 1280))).files.map((f) => f.height), [720], "read from here");
  api.scripting.executeScript = async (q) => (q.func && q.func.name === "mediaHead" ? Promise.reject(new Error("Cannot access contents of the page")) : inPage(q));
  vm.runInContext("heads", g).clear();
  assert.ok((await ask(listeners, want(0, 0))).files.length, "the page refused to the extension: read from here");
  api.scripting.executeScript = inPage;
  // The pure parts: the same page but for what it adds; file names; types.
  assert.equal(g.samePage("https://x.test/a/status/1", "https://x.test/a/status/1?s=20#c"), true);
  assert.equal(g.samePage("https://x.test/watch?v=1", "https://x.test/watch?v=1&t=3"), true);
  assert.equal(g.samePage("https://x.test/watch?v=1", "https://x.test/watch?v=2"), false);
  assert.equal(g.samePage("https://x.test/a", "https://y.test/a"), false);
  assert.equal(g.fileName(' A: "b"/c\u0001 ', "mp4"), "A b c.mp4");
  assert.equal(g.fileName("   ", "webm"), "video.webm");
  assert.equal(g.fileExt("https://x.test/v/", "video/webm", false), "webm");
  assert.equal(g.fileExt("https://x.test/s.m4a?x=1", "", true), "m4a");
  assert.equal(g.fileExt("https://x.test/v/", "", false), "mp4");
  ok("a player's files: told apart by length and picture, a DASH piece or an unsure one never offered");
}
// X: a feed's or a post's video plays an HLS stream from a blob:, its master playlist loaded
// first, then its variants under it; its poster names the same id (amplify_video_thumb/<id>,
// amplify_video/<id>/pl/…). The button sends that master (all its qualities) even in a feed
// (nothing naming the post), never the variant playing nor a promoted video's; a poster naming
// nothing: the stream alone as long as the player.
{
  const page = "https://x.com/NASA";
  const sender = { id: "ours", url: page, frameId: 0, tab: { id: 6, url: page, incognito: false } };
  const ask = (listeners, m) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  const hls = (listeners, url) => listeners.responseStarted({ tabId: 6, frameId: 0, type: "xmlhttprequest", statusCode: 200, url, responseHeaders: [{ name: "Content-Type", value: "application/x-mpegURL" }] });
  const base = (kind, id) => `https://video.twimg.com/${kind}/${id}`;
  const post = base("amplify_video", "2125641730489782272");
  const promoted = base("ext_tw_video", "1600009362759733248") + "/pu";
  const { api, calls, listeners } = fakeApi({ firefox: false, rules: { videoLookup: true }, lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1" } }) });
  const g = load(api, false);
  await settle();
  serve({});
  // The promoted one's master first (no set order), then the post's and its variants.
  hls(listeners, `${promoted}/pl/jDeo2enqjnKfG4Vo.m3u8?tag=12`);
  hls(listeners, `${post}/pl/jo77WiVXW4XkHTp-.m3u8?tag=16`);
  hls(listeners, `${post}/pl/avc1/480x270/kYIfztCmxZGwAP4S.m3u8`);
  hls(listeners, `${post}/pl/mp4a/32000/n6YXPLI0yw4mCYdm.m3u8`);
  await settle();
  assert.deepEqual(JSON.parse(JSON.stringify(vm.runInContext("media", g).get(6).items.map((it) => it.url.split("?")[0].slice(24)))), ["ext_tw_video/1600009362759733248/pu/pl/jDeo2enqjnKfG4Vo.m3u8", "amplify_video/2125641730489782272/pl/jo77WiVXW4XkHTp-.m3u8"], "variants under their master: not noted apart");
  assert.equal(g.posterStream([{ url: `${post}/pl/avc1/480x270/k.m3u8` }, { url: `${post}/pl/m.m3u8` }], "https://pbs.twimg.com/amplify_video_thumb/2125641730489782272/img/U.jpg").url, `${post}/pl/m.m3u8`, "the master, not the variant playing");
  // In the feed, nothing naming the post: the poster's master goes to the app.
  const poster = "https://pbs.twimg.com/amplify_video_thumb/2125641730489782272/img/UxQhuq5d?format=jpg&name=medium";
  const r = await ask(listeners, { type: "video-lookup", src: "", url: null, poster, duration: 17.67, title: "NASA (@NASA) / X", at: { x: 1, y: 1 } });
  assert.deepEqual(r.lookup, { state: "pending", token: "t1" });
  const m = natives(calls).find((x) => x.videoLookup);
  assert.equal(m.videoLookup.src, `${post}/pl/jo77WiVXW4XkHTp-.m3u8?tag=16`);
  assert.equal(m.videoLookup.title, undefined, "a feed's title isn't the video's");
  // The promoted one's poster: its own.
  await ask(listeners, { type: "video-lookup", src: "", url: null, poster: "https://pbs.twimg.com/ext_tw_video_thumb/1600009362759733248/pu/img/X.jpg", at: { x: 1, y: 1 } });
  assert.equal(natives(calls).filter((x) => x.videoLookup).pop().videoLookup.src, `${promoted}/pl/jDeo2enqjnKfG4Vo.m3u8?tag=12`);
  // A poster naming nothing (an image's key): the stream as long as the player, by its first
  // variant's pieces; of two as long, or none, nothing: the feed's word, as before.
  served[`${post}/pl/jo77WiVXW4XkHTp-.m3u8?tag=16`] = { body: "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=102136,RESOLUTION=480x270\n/amplify_video/2125641730489782272/pl/avc1/480x270/kYIfztCmxZGwAP4S.m3u8\n" };
  served[`${post}/pl/avc1/480x270/kYIfztCmxZGwAP4S.m3u8`] = { body: "#EXTM3U\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXTINF:3.000,\na.m4s\n#EXTINF:3.000,\nb.m4s\n#EXTINF:3.000,\nc.m4s\n#EXTINF:3.000,\nd.m4s\n#EXTINF:3.000,\ne.m4s\n#EXTINF:2.670,\nf.m4s\n#EXT-X-ENDLIST\n" };
  served[`${promoted}/pl/jDeo2enqjnKfG4Vo.m3u8?tag=12`] = { body: "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,RESOLUTION=480x270\n480x270/v.m3u8\n" };
  served[`${promoted}/pl/480x270/v.m3u8`] = { body: "#EXTM3U\n#EXTINF:139.96,\na.ts\n#EXT-X-ENDLIST\n" };
  const image = "https://pbs.twimg.com/media/HX_L6d4WoAAWOU-?format=jpg&name=medium";
  // (The lookups above kept for their videos: forgotten here, so this one asks the app anew.)
  vm.runInContext("keptLookups.clear()", g);
  await ask(listeners, { type: "video-lookup", src: "", url: null, poster: image, duration: 17.67, at: { x: 1, y: 1 } });
  assert.equal(natives(calls).filter((x) => x.videoLookup).pop().videoLookup.src, `${post}/pl/jo77WiVXW4XkHTp-.m3u8?tag=16`, "by its length");
  const before = natives(calls).filter((x) => x.videoLookup).length;
  assert.deepEqual(await ask(listeners, { type: "video-lookup", src: "", url: null, poster: image, duration: 64, at: { x: 1, y: 1 } }), { ok: false, why: "feed" });
  assert.equal(natives(calls).filter((x) => x.videoLookup).length, before, "no stream that long: nothing sent");
  ok("X: a feed's video sends its own master playlist, by its poster's id or its length; never a variant nor a promoted video's");
}
// "Download all": a page with two players, each an HLS master playlist with its variant beside it
// (noted apart): two streams counted, never a variant; each looked up (its playlists as the page
// read them), followed until its choices came, its first choice taken; named after the page's
// title (DDM numbers a name already taken). One stream alone: nothing to offer. Their CDN lets any origin read
// them ("*"): read without the cookies, as their players read them. Then the button over each
// player: the stream as long as it (a master, not its variant, as long); over a player that hasn't
// said its length, the playlist's length.
{
  const page = "https://lessons.test/course/7";
  const sender = { id: "ours", url: page, frameId: 0, tab: { id: 7, url: page, title: "Course 7", incognito: false } };
  const ask = (listeners, m) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  const hls = (listeners, url) => listeners.responseStarted({ tabId: 7, frameId: 0, type: "xmlhttprequest", statusCode: 200, url, responseHeaders: [{ name: "Content-Type", value: "application/vnd.apple.mpegurl" }] });
  const polls = new Map();
  let n = 0;
  const lookup = (m) => {
    if (m.videoLookup) return { ok: true, lookup: { state: "pending", token: `t${++n}` } };
    if (m.videoPoll) {
      const k = (polls.get(m.videoPoll.token) || 0) + 1;
      polls.set(m.videoPoll.token, k);
      return { ok: true, lookup: k < 2 ? { state: "pending", token: m.videoPoll.token } : { state: "ready", token: m.videoPoll.token, choices: [{ label: "TS" }] } };
    }
    return { ok: true, lookup: { state: "started" } };
  };
  const { api, calls, listeners } = fakeApi({ firefox: false, rules: { videoLookup: true }, lookup });
  const g = load(api, false);
  await settle();
  serve({});
  const cdn = "https://cdn.test/v";
  for (const [s, pieces] of [["a", 1], ["b", 3]]) {
    served[`${cdn}/${s}/master.m3u8`] = { body: "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nlow.m3u8\n", anyOrigin: true };
    served[`${cdn}/${s}/low.m3u8`] = { body: `#EXTM3U\n${"#EXTINF:4,\ns.ts\n".repeat(pieces)}#EXT-X-ENDLIST\n`, anyOrigin: true };
  }
  hls(listeners, `${cdn}/a/master.m3u8`);
  hls(listeners, `${cdn}/a/low.m3u8`);
  assert.deepEqual(await ask(listeners, { type: "video-streams" }), { count: 1 }, "one player's stream: its variant isn't another");
  hls(listeners, `${cdn}/b/master.m3u8`);
  hls(listeners, `${cdn}/b/low.m3u8`);
  await settle();
  assert.deepEqual(await ask(listeners, { type: "video-streams" }), { count: 2 }, "two players' streams, not their variants");
  assert.deepEqual(await ask(listeners, { type: "video-all", title: "Course 7: lesson" }), { ok: true, sent: 2 });
  const looked = natives(calls).filter((m) => m.videoLookup);
  assert.deepEqual(
    looked.map((m) => [m.videoLookup.src, m.videoLookup.title]),
    [
      [`${cdn}/a/master.m3u8`, "Course 7: lesson"],
      [`${cdn}/b/master.m3u8`, "Course 7: lesson"],
    ],
  );
  assert.ok(looked.every((m) => m.manifests && m.manifests[0].text.startsWith("#EXTM3U")), "its playlists as the page read them");
  assert.ok(looked.every((m) => m.videoLookup.page === page && m.cookies === "sid=1"), "the page and the stream's cookies");
  assert.deepEqual(
    natives(calls)
      .filter((m) => m.videoPick)
      .map((m) => [m.videoPick.token, m.videoPick.choice, m.videoPick.now]),
    [
      ["t1", 0, true],
      ["t2", 0, true],
    ],
    "each one's first choice, once its choices came, added at once",
  );
  // Asked ahead before its player said its length: which of the two it plays isn't known, and
  // nothing is guessed (the click would share the guess).
  vm.runInContext("keptLookups.clear()", g);
  const sent = natives(calls).filter((m) => m.videoLookup).length;
  assert.deepEqual(await ask(listeners, { type: "video-lookup", src: "", url: page, prefetch: "stream", title: "Course 7", at: { x: 1, y: 1 } }), { skipped: true });
  assert.equal(natives(calls).filter((m) => m.videoLookup).length, sent, "nothing asked ahead");
  // The second player's button (its video 12 s long): its master, not its variant, as long.
  await ask(listeners, { type: "video-lookup", src: "", url: page, duration: 12, title: "Course 7", at: { x: 1, y: 1 } });
  assert.equal(natives(calls).filter((m) => m.videoLookup).pop().videoLookup.src, `${cdn}/b/master.m3u8`, "the stream as long as the player");
  // A player that hasn't said its length (its pieces not played yet): the page's main stream's
  // playlist's (#main: the longer of the two, not the first loaded).
  assert.equal((await ask(listeners, { type: "video-page", src: "", url: page, at: { x: 1, y: 1 } })).page.duration, 12, "the main playlist's length");
  ok("Download all: every player's stream of the page, each looked up and its first choice taken, named after the page; read where any origin may; each player's own stream and length");
}
// #532: Options changed while a page with a video is open: the app's answer is kept for the site
// (G7: the button shows with no round trip to the app) until the browser's window is back in
// front (how one comes back from DDM's Options) or a minute passes, so the button follows (the
// page asks again: video.js ASK_MS). An embedded player asks with its tab's address, so the site
// in the address bar counts too.
{
  const clock = { t: Date.now() };
  class FakeDate extends Date {
    static now() {
      return clock.t;
    }
  }
  let appSays = true;
  const { api, calls, listeners } = fakeApi({ firefox: false, panelOn: () => appSays });
  load(api, false, { Date: FakeDate });
  const embed = { id: "ours", url: "https://tube.test/embed/1", frameId: 3, tab: { url: "https://blog.test/post" } };
  const top = { id: "ours", url: "https://tube.test/watch", frameId: 0, tab: { url: "https://tube.test/watch" } };
  const ask = (sender) =>
    new Promise((r) => listeners.message({ type: "panel" }, sender, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await ask(embed), ON);
  const asked = () => natives(calls).filter((m) => m.panel);
  assert.equal(asked()[0].referrer, "https://blog.test/post", "the tab's address with an embedded player's question");
  assert.deepEqual(await ask(top), ON);
  assert.equal(asked()[1].referrer, undefined, "none for the tab's own page");
  appSays = false;
  clock.t += 6000;
  assert.deepEqual(await ask(top), ON, "kept for the site (the page's frames, its next question, its next pages)");
  assert.equal(asked().length, 2);
  listeners.focus(-1);
  listeners.focus(1);
  assert.deepEqual(await ask(top), { on: false }, "switched off in Options: back in the browser, the next question has it");
  assert.deepEqual(await ask(embed), { on: false });
  appSays = true;
  clock.t += 61000;
  assert.deepEqual(await ask(embed), ON, "and on again, a minute on at most");
  // "Never on this site" from the embed: off at once, in its tab and in any other.
  await new Promise((r) => listeners.message({ type: "hide-site" }, embed, r));
  assert.deepEqual(await ask(embed), { on: false });
  assert.deepEqual(await ask({ ...embed, tab: { url: "https://news.test/" } }), { on: false }, "whatever the tab");
  ok("#532: the video button follows Options within seconds; an embed asks with its tab's address");
}
