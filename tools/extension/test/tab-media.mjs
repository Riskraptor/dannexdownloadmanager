// #38: the media a tab loaded (streams, files it played, manifests read when asked), detection,
// copy-protected media, sound players, media.js, the button's dock and logo.
import { readFileSync } from "node:fs";
import vm from "node:vm";
import assert from "node:assert/strict";
import { videoSource, fakeApi, served, serve, fetched, load, settle, natives, ok } from "./harness.mjs";
import { mp4, H, res } from "./helpers.mjs";

// #38: the media a tab loaded. A response is media by its type or its address; segments, byte
// ranges and small pieces a player fetched are parts of a stream. What is kept goes two ways: the
// stream a frame's player loaded first, with the download button over the video (and the
// right-click menu on it); the files the tab played, with "Download all videos and audio with DDM".

// The stream the button over the video in frame `frameId` of tab `tabId` (at `page`) sends, or
// undefined (none: the page goes alone).
const streamSent = async (listeners, calls, tabId, frameId, page) => {
  const sender = { id: "ours", url: page, frameId, tab: { id: tabId, url: page } };
  const before = natives(calls).length;
  await new Promise((r) => listeners.message({ type: "video", src: "" }, sender, r));
  const sent = natives(calls).slice(before).find((m) => m.video);
  assert.ok(sent, "the button's click went to DDM");
  return sent.src;
};
// The files the tab played, as "Download all videos and audio with DDM" sends them (the page's own
// elements and links name none here): [] when nothing is sent.
const playedSent = async (listeners, calls, tabId) => {
  const before = natives(calls).length;
  await listeners.menu({ menuItemId: "mdm-media", pageUrl: "https://watch.test/", frameId: 0 }, { id: tabId, incognito: false });
  await settle();
  const sent = natives(calls).slice(before).find((m) => Array.isArray(m.links));
  return sent ? sent.links : [];
};
const MPD = (protect) => `<?xml version="1.0"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static" mediaPresentationDuration="PT1M30S">
<Period><AdaptationSet mimeType="video/mp4">${protect ? '<ContentProtection schemeIdUri="urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed"/>' : ""}
<Representation id="1080p" bandwidth="4000000" width="1920" height="1080"/>
<Representation id="480p" bandwidth="900000" width="854" height="480"/>
</AdaptationSet></Period></MPD>`;
{
  serve({});
  const { api, calls, listeners } = fakeApi({ firefox: false, pageMediaResult: [] });
  load(api, false);
  listeners.tabUpdated(9, { url: "https://watch.test/v/1" });
  await settle();
  fetched.length = 0;
  const seen = [
    // HLS: the master, then its variants (with a query) and segments.
    res("https://cdn.test/v/master.m3u8", "xmlhttprequest", H("application/vnd.apple.mpegurl")),
    res("https://cdn.test/v/720p/index.m3u8?tok=1", "xmlhttprequest", H("application/vnd.apple.mpegurl")),
    res("https://cdn.test/v/audio/index.m3u8", "xmlhttprequest", H("audio/mpegurl")),
    res("https://cdn.test/v/720p/seg0.ts", "xmlhttprequest", H("video/mp2t")),
    // DASH, its init segment (video/mp4, in its folder) and fragments.
    res("https://cdn.test/d/manifest.mpd", "xmlhttprequest", H("application/dash+xml")),
    res("https://cdn.test/d/1080p/init.mp4", "xmlhttprequest", H("video/mp4", { "Content-Length": "4000000" })),
    res("https://cdn.test/d/1080p/seg1.m4s", "xmlhttprequest", H("video/iso.segment")),
    // An embedded player's stream, in a frame of its own.
    res("https://locked.test/l/master.m3u8", "xmlhttprequest", H("application/x-mpegURL"), { frameId: 3 }),
    res("https://locked.test/l/hd/index.m3u8", "xmlhttprequest", H("application/x-mpegURL"), { frameId: 3 }),
    // A <video>'s own file in ranges (its size from Content-Range), asked twice.
    res("https://files.test/movie.mp4", "media", H("video/mp4", { "Content-Range": "bytes 0-1023/52428800" }), { statusCode: 206 }),
    res("https://files.test/movie.mp4", "media", H("video/mp4", { "Content-Range": "bytes 1024-2047/52428800" }), { statusCode: 206 }),
    // An <audio>'s file sent as octet-stream, known by its extension.
    res("https://files.test/song.mp3?x=1", "media", H("application/octet-stream", { "Content-Length": "3000000" })),
    // A player's fetch: a whole large file is kept; a range, a small piece, a 404 are not.
    res("https://files.test/whole.webm", "xmlhttprequest", H("video/webm", { "Content-Length": "9000000" })),
    res("https://files.test/part.mp4", "xmlhttprequest", H("video/mp4", { "Content-Range": "bytes 0-99/900000000" }), { statusCode: 206 }),
    res("https://yt.test/videoplayback?id=1&range=0-50000", "xmlhttprequest", H("video/mp4", { "Content-Length": "5000000" })),
    res("https://files.test/tiny.mp4", "xmlhttprequest", H("video/mp4", { "Content-Length": "40000" })),
    res("https://files.test/gone.mp4", "media", H("video/mp4"), { statusCode: 404 }),
    // Not media; not the tab's (the extension's own fetch); not a web address.
    res("https://files.test/page.html", "xmlhttprequest", H("text/html", { "Content-Length": "9000000" })),
    res("https://files.test/other.mp4", "media", H("video/mp4"), { tabId: -1 }),
    res("blob:https://files.test/1", "media", H("video/mp4")),
  ];
  for (const d of seen) listeners.responseStarted(d);
  await settle();
  assert.deepEqual(
    await playedSent(listeners, calls, 9),
    ["https://files.test/movie.mp4", "https://files.test/song.mp3?x=1", "https://files.test/whole.webm"],
    "the files the tab played, each once: no stream's manifest, segment or piece",
  );
  assert.equal(await streamSent(listeners, calls, 9, 0, "https://watch.test/v/1"), "https://cdn.test/v/master.m3u8", "the frame's first stream, its master");
  assert.equal(await streamSent(listeners, calls, 9, 3, "https://player.test/embed/7"), "https://locked.test/l/master.m3u8", "an embedded player's own");
  // (Each sent HLS master is read for its AES-128 keys and handed over with it; a frame's streams,
  // of several, for their lengths (#main: none says one here, so the first loaded): nothing else.
  // Not served here, each is asked for in its frame, then from the background: in-frame.js.)
  assert.deepEqual(
    [...new Set(fetched.map(([u]) => u))].sort(),
    [
      "https://cdn.test/d/manifest.mpd",
      "https://cdn.test/v/720p/index.m3u8?tok=1",
      "https://cdn.test/v/audio/index.m3u8",
      "https://cdn.test/v/master.m3u8",
      "https://locked.test/l/hd/index.m3u8",
      "https://locked.test/l/master.m3u8",
    ],
    "streams known by their type: nothing sniffed",
  );
  ok("media a tab loaded: the button's stream, the files it played");

  // A move within the page keeps them; another page clears them; so does closing the tab.
  listeners.tabUpdated(9, { url: "https://watch.test/v/1#t=30" });
  await settle();
  assert.equal((await playedSent(listeners, calls, 9)).length, 3);
  listeners.tabUpdated(9, { url: "https://watch.test/v/2" });
  await settle();
  assert.deepEqual(await playedSent(listeners, calls, 9), []);
  assert.equal(await streamSent(listeners, calls, 9, 0, "https://watch.test/v/2"), undefined, "the last page's stream is forgotten");
  listeners.responseStarted(res("https://files.test/movie.mp4", "media", H("video/mp4")));
  await settle();
  listeners.tabRemoved(9);
  await settle();
  assert.deepEqual(await playedSent(listeners, calls, 9), []);
  ok("media a tab loaded: cleared on another page, kept within one");
}
{
  // Bounded: a page loading file after file keeps at most 60 per tab, its first stream (the one
  // the button sends) included; at most 50 tabs.
  serve({});
  const { api, calls, listeners } = fakeApi({ firefox: true, pageMediaResult: [] });
  load(api, true);
  for (let tab = 100; tab < 160; tab++) listeners.responseStarted(res("https://x.test/a.mp4", "media", H("video/mp4"), { tabId: tab }));
  listeners.responseStarted(res("https://live.test/s/master.m3u8", "xmlhttprequest", H("application/vnd.apple.mpegurl")));
  for (let i = 0; i < 500; i++) listeners.responseStarted(res(`https://live.test/clip${i}.mp4`, "media", H("video/mp4")));
  await settle();
  const files = await playedSent(listeners, calls, 9);
  assert.equal(files.length, 59, "60 kept, the stream one of them");
  assert.deepEqual([files[0], files.at(-1)], ["https://live.test/clip441.mp4", "https://live.test/clip499.mp4"]);
  assert.equal(await streamSent(listeners, calls, 9, 0, "https://live.test/"), "https://live.test/s/master.m3u8");
  assert.deepEqual(await playedSent(listeners, calls, 100), [], "the least recent tabs go");
  assert.deepEqual(await playedSent(listeners, calls, 159), ["https://x.test/a.mp4"]);
  ok("media a tab loaded: bounded per tab and in tabs");
}
{
  // The browser stopped the script and started it again: what the tab loaded is read back.
  const session = {};
  const first = fakeApi({ firefox: false, session });
  load(first.api, false);
  first.listeners.responseStarted(res("https://files.test/kept.mp4", "media", H("video/mp4")));
  first.listeners.responseStarted(res("https://cdn.test/k/master.m3u8", "xmlhttprequest", H("application/vnd.apple.mpegurl")));
  await new Promise((r) => setTimeout(r, 300));
  const again = fakeApi({ firefox: false, session, pageMediaResult: [] });
  load(again.api, false);
  assert.deepEqual(await playedSent(again.listeners, again.calls, 9), ["https://files.test/kept.mp4"]);
  assert.equal(await streamSent(again.listeners, again.calls, 9, 0, "https://watch.test/k"), "https://cdn.test/k/master.m3u8");
  ok("media a tab loaded: kept across the script's restarts");
}
{
  // A page's short sound isn't one of its media (a click, a voice-search chime), a real file is.
  const { api, calls, listeners } = fakeApi({ firefox: false, pageMediaResult: [] });
  load(api, false);
  const sound = (url, length) => listeners.responseStarted({ tabId: 3, frameId: 0, type: "media", url, statusCode: 200, responseHeaders: [{ name: "content-type", value: "audio/mpeg" }, { name: "content-length", value: String(length) }] });
  sound("https://x.test/open.mp3", 6000);
  sound("https://x.test/song.mp3", 5 << 20);
  await settle();
  assert.deepEqual(await playedSent(listeners, calls, 3), ["https://x.test/song.mp3"]);
  ok("media a tab loaded: a page's short sound isn't kept");
}

// #171: a manifest whose address and type don't say so (text/plain, octet-stream, no .m3u8 or
// .mpd) is noted, never read on sight, and read (its first 4 KB) only when a stream is asked
// for: the button over a video, the right-click menu on one.
{
  const PL = "https://cdn.test/p/playlist?id=7";
  const PL_720 = "https://cdn.test/p/playlist?id=7&v=720";
  const DASH = "https://cdn.test/q/manifest?id=7";
  const CONFIG = "https://cdn.test/p/config?id=7";
  const FEED = "https://cdn.test/p/feed";
  const LONG = "https://cdn.test/p/log";
  serve({
    [PL]: { body: "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1280000,RESOLUTION=1280x720\nplaylist?id=7&v=720\n" },
    [PL_720]: { body: "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4.0,\nseg?i=0\n#EXT-X-ENDLIST\n" },
    // With a byte order mark and a comment before the MPD.
    [DASH]: { body: `﻿<?xml version="1.0"?>\n<!-- made by a packager -->\n${MPD(false).replace(/^<\?xml[^>]*\?>\n/, "")}` },
    [CONFIG]: { body: '{"autoplay":true}' },
    [FEED]: { body: '<?xml version="1.0"?><rss><channel><title>MPD news</title></channel></rss>' },
    // Text going on and on: only its start is read.
    [LONG]: { body: "x".repeat(200_000) },
  });
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  listeners.tabUpdated(9, { url: "https://watch.test/v/3" });
  await settle();
  fetched.length = 0;
  for (const d of [
    res(PL, "xmlhttprequest", H("text/plain; charset=utf-8")),
    res(PL_720, "xmlhttprequest", H("text/plain")),
    res("https://cdn.test/p/seg?i=0", "xmlhttprequest", H("video/mp2t")),
    // A DASH manifest served as a file, in an embedded player's frame.
    res(DASH, "xmlhttprequest", H("application/octet-stream"), { frameId: 1 }),
    res(CONFIG, "xmlhttprequest", H("text/plain")),
    res(FEED, "other", H("application/xml")),
    res(LONG, "xmlhttprequest", []),
    // A <video>'s own small whole answer, of no extension: the browser's own HLS player's playlist,
    // maybe (read when asked, as the others).
    res("https://cdn.test/p/el", "media", H("text/plain", { "Content-Length": "900" })),
    // Not possible manifests: too large, a piece, a media element's ranged file, a page, JSON.
    res("https://cdn.test/p/huge", "xmlhttprequest", H("text/plain", { "Content-Length": String(3 << 20) })),
    res("https://cdn.test/p/part", "xmlhttprequest", H("application/octet-stream", { "Content-Range": "bytes 0-9/99" }), { statusCode: 206 }),
    res("https://cdn.test/p/elr", "media", H("application/octet-stream", { "Content-Range": "bytes 0-9/99" }), { statusCode: 206 }),
    res("https://cdn.test/p/page", "xmlhttprequest", H("text/html")),
    res("https://cdn.test/p/api", "xmlhttprequest", H("application/json")),
  ]) {
    listeners.responseStarted(d);
  }
  await settle();
  assert.equal(fetched.length, 0, "nothing read on sight");
  assert.equal(await streamSent(listeners, calls, 9, 0, "https://watch.test/v/3"), PL, "the button: the playlist that is one, its master first");
  assert.equal(await streamSent(listeners, calls, 9, 1, "https://player.test/e/3"), DASH, "the embedded player's: the DASH manifest, read");
  const sniffed = new Set(fetched.map(([u]) => u));
  for (const u of [PL, PL_720, DASH, CONFIG, FEED, LONG, "https://cdn.test/p/el"]) assert.ok(sniffed.has(u), `read: ${u}`);
  for (const u of ["https://cdn.test/p/huge", "https://cdn.test/p/part", "https://cdn.test/p/elr", "https://cdn.test/p/page", "https://cdn.test/p/api"]) {
    assert.ok(!sniffed.has(u), `never read: ${u}`);
  }
  // 4 KB, and the stream's own read-ahead of a chunk or two.
  assert.ok(served[LONG].read <= 6 * 1024, `only the start read (${served[LONG].read} of 200000 bytes)`);
  // Without them only once refused with them (a server that lets any origin read: "*").
  assert.ok(
    fetched.every(([u, c], i) => c === "include" || (c === "same-origin" && fetched.slice(0, i).some(([v, d]) => v === u && d === "include"))),
    "read with the site's cookies",
  );
  const reads = fetched.length;
  await streamSent(listeners, calls, 9, 0, "https://watch.test/v/3");
  await playedSent(listeners, calls, 9);
  assert.equal(fetched.length, reads, "each read once");
  ok("#171: manifests without .m3u8/.mpd or their type: noted, read only when asked, sent");
}
{
  // SVT Play (#377): the player first loads .../dash-full.mpd, a JSON answer naming the manifest,
  // then the manifest itself from an address without .mpd. The button must send the manifest.
  const SWITCHER = "https://switcher.test/resolve/1/dash-full.mpd";
  const REAL = "https://api.test/manifest?manifestUrl=x";
  serve({ [SWITCHER]: { body: '{"location":"https://cdn.test/dash-full.mpd"}' } });
  const tabs = { 9: { id: 9, url: "https://watch.test/v/5", title: "Clip", incognito: false } };
  const sender = { id: "ours", url: "https://watch.test/v/5", frameId: 0, tab: { id: 9, url: "https://watch.test/v/5" } };
  {
    const { api, calls, listeners } = fakeApi({ firefox: false, tabs });
    load(api, false);
    listeners.tabUpdated(9, { url: "https://watch.test/v/5" });
    await settle();
    fetched.length = 0;
    listeners.responseStarted(res(SWITCHER, "xmlhttprequest", H("application/json")));
    listeners.responseStarted(res(REAL, "xmlhttprequest", H("application/dash+xml")));
    await settle();
    await new Promise((r) => listeners.message({ type: "video", src: "" }, sender, r));
    assert.equal(natives(calls).find((x) => x.video).src, REAL, "the manifest, not the JSON that names it");
    assert.ok(!fetched.some(([u]) => u === SWITCHER), "a real stream known: the other isn't even read");
  }
  {
    // Alone, it is read when a stream is asked for: JSON is no stream, so nothing goes as one.
    const { api, calls, listeners } = fakeApi({ firefox: false, tabs });
    load(api, false);
    listeners.tabUpdated(9, { url: "https://watch.test/v/5" });
    await settle();
    fetched.length = 0;
    listeners.responseStarted(res(SWITCHER, "xmlhttprequest", H("application/json")));
    await settle();
    await new Promise((r) => listeners.message({ type: "video", src: "" }, sender, r));
    const m = natives(calls).find((x) => x.video);
    assert.equal(m.url, "https://watch.test/v/5", "the page goes");
    assert.equal(m.src, undefined, "no stream");
    assert.ok(fetched.some(([u]) => u === SWITCHER), "read before believed");
  }
  {
    // What keeps working: a .m3u8 or .mpd served as its own type, as text or as a file, is a stream
    // on sight; one served as something else is a stream too once read and found to be one.
    const OK_HLS = "https://cdn.test/a/index.m3u8";
    const TXT_MPD = "https://cdn.test/b/stream.mpd";
    const ODD = "https://cdn.test/c/odd.m3u8";
    serve({ [ODD]: { body: "#EXTM3U"+String.fromCharCode(10)+"#EXT-X-ENDLIST"+String.fromCharCode(10) } });
    const { api, calls, listeners } = fakeApi({ firefox: false, tabs });
    load(api, false);
    listeners.tabUpdated(9, { url: "https://watch.test/v/5" });
    await settle();
    fetched.length = 0;
    listeners.responseStarted(res(OK_HLS, "xmlhttprequest", H("application/vnd.apple.mpegurl")));
    listeners.responseStarted(res(TXT_MPD, "xmlhttprequest", H("text/plain"), { frameId: 1 }));
    await settle();
    assert.equal(await streamSent(listeners, calls, 9, 0, "https://watch.test/v/5"), OK_HLS);
    assert.equal(await streamSent(listeners, calls, 9, 1, "https://player.test/e/5"), TXT_MPD);
    // (Each is read once sent, its playlists to go with it and the HLS one's keys, in its frame
    // then from here: in-frame.js; not to be believed.)
    assert.deepEqual([...new Set(fetched.map(([u]) => u))], [OK_HLS, TXT_MPD], "not read to be believed");
    fetched.length = 0;
    listeners.tabUpdated(9, { url: "https://watch.test/v/6" });
    await settle();
    listeners.responseStarted(res(ODD, "xmlhttprequest", H("video/mp2t")));
    await settle();
    await new Promise((r) => listeners.message({ type: "video", src: "" }, { ...sender, url: "https://watch.test/v/6", tab: { id: 9, url: "https://watch.test/v/6" } }, r));
    assert.equal(natives(calls).filter((x) => x.video).pop().src, ODD, "read, and it is one");
  }
  ok("#377: a .mpd or .m3u8 address answering JSON is no stream: read first, the real manifest goes");
}
{
  // The button over a player playing from a blob: and the right-click menu: no stream known, the
  // frame's possible manifests are read and the one that is goes; a frame of its own first.
  const PL = "https://emb.test/e/playlist?id=9";
  serve({
    [PL]: { body: "#EXTM3U\n#EXT-X-STREAM-INF:RESOLUTION=640x360\nplaylist?id=9&v=360\n" },
    "https://emb.test/e/settings": { body: "volume=1" },
    "https://blog.test/ads/list": { body: "#EXTM3U\n#EXTINF:5,\nad.ts\n" },
  });
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  // The page's own frame loaded another playlist (an ad's); the player's frame (2) its stream.
  listeners.responseStarted({ tabId: 7, frameId: 0, url: "https://blog.test/ads/list", type: "xmlhttprequest", statusCode: 200, responseHeaders: H("text/plain") });
  listeners.responseStarted({ tabId: 7, frameId: 2, url: "https://emb.test/e/settings", type: "xmlhttprequest", statusCode: 200, responseHeaders: H("text/plain") });
  listeners.responseStarted({ tabId: 7, frameId: 2, url: PL, type: "xmlhttprequest", statusCode: 200, responseHeaders: H("application/octet-stream") });
  await settle();
  fetched.length = 0;
  await listeners.menu(
    { menuItemId: "mdm-link", srcUrl: "blob:https://emb.test/1", frameId: 2, frameUrl: "https://emb.test/player", pageUrl: "https://blog.test/post" },
    { id: 7, incognito: false },
  );
  await settle();
  const m = natives(calls).find((x) => x.video);
  assert.deepEqual([m.url, m.src], ["https://emb.test/player", PL], "the menu: the frame's sniffed stream");
  assert.ok(!fetched.some(([u]) => u === "https://blog.test/ads/list"), "the frame's own found: the page's frame isn't read");
  assert.ok(calls.some((c) => c[0] === "cookies" && c[1].url === PL), "the stream's cookies");
  // The button in the page's frame (0): none of its own known yet; its frame's read, it goes.
  const sender = { id: "ours", url: "https://blog.test/post", frameId: 0, tab: { id: 7, url: "https://blog.test/post" } };
  await new Promise((r) => listeners.message({ type: "video", src: "" }, sender, r));
  assert.equal(natives(calls).filter((x) => x.video).pop().src, "https://blog.test/ads/list", "the button: its own frame's");
  ok("#171: the button and the menu read the frame's possible manifests when no stream is known");
}

// Detection on any site: a media element's own answer whatever its server says, a radio station's
// endless stream (named after the station), a page that moves in place keeping what its player
// loaded (tied to the player only), a new document starting afresh.
{
  serve({});
  const { api, calls, listeners } = fakeApi({ firefox: false, pageMediaResult: [] });
  const g = load(api, false);
  const items = (tabId) => JSON.parse(JSON.stringify(((vm.runInContext("media", g).get(tabId) || {}).items || []).map((it) => [it.url, it.kind, Boolean(it.typeless), Boolean(it.live), it.name || "", it.nav])));
  listeners.responseStarted(res("https://radio.test/", "main_frame", H("text/html; charset=utf-8"), { tabId: 11 }));
  listeners.tabUpdated(11, { url: "https://radio.test/" });
  // An <audio>'s own answer naming no type at an address naming no file: one of the page's files.
  listeners.responseStarted(res("https://radio.test/play?id=5", "media", [{ name: "Content-Range", value: "bytes 0-99/3000000" }], { tabId: 11, statusCode: 206 }));
  // The same from a script (no element): only a possible manifest, never a file unread.
  listeners.responseStarted(res("https://radio.test/api?id=5", "xmlhttprequest", [], { tabId: 11 }));
  // A radio station's stream: no length, its name in icy-name.
  listeners.responseStarted(res("https://stream.test/lab-fm", "media", H("audio/mpeg", { "icy-name": "Lab FM \u0007Live", "icy-br": "128" }), { tabId: 11 }));
  await settle();
  assert.deepEqual(items(11), [
    ["https://radio.test/play?id=5", "video", true, false, "", 0],
    ["https://stream.test/lab-fm", "audio", false, true, "Lab FM Live", 0],
  ]);
  assert.deepEqual(await playedSent(listeners, calls, 11), ["https://radio.test/play?id=5", "https://stream.test/lab-fm"]);
  // The station's stream played by a sound player: offered as played, named after the station
  // when nothing else names it; after what the page's player says it plays when it does.
  const sender = { id: "ours", url: "https://radio.test/", frameId: 0, tab: { id: 11, url: "https://radio.test/", incognito: false } };
  const ask = (m) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  const live = await ask({ type: "video-files", kind: "audio", url: null, played: "https://stream.test/lab-fm", src: "https://stream.test/lab-fm" });
  assert.deepEqual(live.files, [{ n: 0, ext: "mp3", audio: true, own: true }]);
  await ask({ type: "video-file", token: live.token, file: 0 });
  assert.equal(natives(calls).filter((m) => m.url).pop().filename, "Lab FM Live.mp3");
  const song = await ask({ type: "video-files", kind: "audio", url: null, track: "Lab Artist - Lab Song", played: "https://stream.test/lab-fm" });
  await ask({ type: "video-file", token: song.token, file: 0 });
  assert.equal(natives(calls).filter((m) => m.url).pop().filename, "Lab Artist - Lab Song.mp3");
  ok("detection: an element's own answer whatever its type, a radio station's stream by its name");

  // A page moving in place (X's feed, then a post opened from it): the feed's stream stays, as
  // before the move: never this page's own (Download all, the frame's first), but the player's
  // when its poster names it; fetched again after the move, this page's.
  const x = (url, more = {}) => res(url, "xmlhttprequest", H("application/x-mpegURL"), { tabId: 12, ...more });
  const STREAM = "https://video.test/ext_tw_video/1234567890123/pu/pl/a.m3u8";
  listeners.responseStarted(res("https://x.test/home", "main_frame", H("text/html"), { tabId: 12 }));
  listeners.tabUpdated(12, { url: "https://x.test/home" });
  listeners.responseStarted(x(STREAM));
  listeners.responseStarted(res("https://files.test/feed.mp4", "media", H("video/mp4"), { tabId: 12 }));
  await settle();
  listeners.tabUpdated(12, { url: "https://x.test/user/status/1" });
  await settle();
  assert.deepEqual(items(12).map((i) => [i[0], i[5]]), [[STREAM, 0], ["https://files.test/feed.mp4", 0]], "kept, as before the move");
  assert.deepEqual(await playedSent(listeners, calls, 12), [], "Download all: this page's files only");
  assert.equal(await streamSent(listeners, calls, 12, 0, "https://x.test/user/status/1"), undefined, "nothing ties it: no stream");
  const post = { id: "ours", url: "https://x.test/user/status/1", frameId: 0, tab: { id: 12, url: "https://x.test/user/status/1" } };
  const before = natives(calls).length;
  await new Promise((r) => listeners.message({ type: "video", src: "", poster: "https://pbs.test/ext_tw_video_thumb/1234567890123/pu/img/a.jpg" }, post, r));
  assert.equal(natives(calls).slice(before).find((m) => m.video).src, STREAM, "its poster's id ties it to the player");
  listeners.responseStarted(x(STREAM));
  await settle();
  assert.equal(await streamSent(listeners, calls, 12, 0, "https://x.test/user/status/1"), STREAM, "fetched again: this page's");
  // NAVS_KEPT moves on, what came before them goes; a new document starts from nothing.
  for (let i = 2; i <= 4; i++) listeners.tabUpdated(12, { url: `https://x.test/user/status/${i}` });
  await settle();
  assert.deepEqual(items(12).map((i) => i[0]), [STREAM], "the file of four moves ago is gone, the stream seen three moves ago stays");
  listeners.responseStarted(res("https://x.test/explore", "main_frame", H("text/html; charset=utf-8"), { tabId: 12 }));
  await settle();
  assert.deepEqual(items(12), [], "a new document");
  ok("detection: a page moving in place keeps what its player loaded, tied by poster or length; a new document starts afresh");
}

// #drm: copy-protected media is said so and never sent or looked up: a protected manifest (DASH's
// ContentProtection, an HLS DRM key), encrypted MP4s (CENC's pssh), a frame whose player decrypts.
{
  const g0 = load(fakeApi({ firefox: false }).api, false);
  assert.equal(g0.manifestProtected(MPD(true)), true, "DASH with ContentProtection");
  assert.equal(g0.manifestProtected(MPD(false)), false);
  assert.equal(g0.manifestProtected('#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI="skd://k",KEYFORMAT="com.apple.streamingkeydelivery"\n#EXTINF:4,\na.ts\n'), true, "FairPlay");
  assert.equal(g0.manifestProtected('#EXTM3U\r\n#EXT-X-SESSION-KEY:METHOD=SAMPLE-AES-CTR,KEYFORMAT="urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed",URI="data:x"\r\n'), true, "Widevine, a session key");
  assert.equal(g0.manifestProtected('#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI="key.bin"\n#EXTINF:4,\na.ts\n'), false, "AES-128 with a plain key is no DRM");
  assert.equal(g0.manifestProtected("#EXTM3U\n#EXTINF:4,\na.ts\n"), false);

  const MANIFEST = "https://cdn.drm.test/v/manifest.mpd";
  serve({ [MANIFEST]: { body: MPD(true) } });
  const page = "https://stream.drm.test/watch/1";
  const sender = { id: "ours", url: page, frameId: 0, tab: { id: 14, url: page, incognito: false } };
  const { api, calls, listeners } = fakeApi({ firefox: false, pageMediaResult: [], rules: { videoLookup: true }, lookup: (m) => (m.videoLookup ? { ok: true, lookup: { state: "pending", token: "tk1" } } : { ok: true }) });
  const g = load(api, false);
  await settle();
  const ask = (m, s = sender) => new Promise((r) => listeners.message(m, s, (x) => r(JSON.parse(JSON.stringify(x)))));
  listeners.responseStarted(res(MANIFEST, "xmlhttprequest", H("application/dash+xml"), { tabId: 14 }));
  await settle();
  // The click: the stream read as it is looked up, protected: no qualities of the page's, and from
  // then on never sent as the video's stream (a site may serve it clear another way: Vimeo's HLS is
  // protected, its DASH isn't; yt-dlp reads the page and says when it is all protected). Only a
  // player decrypting (video.js) makes the button say "Protected".
  const r1 = await ask({ type: "video-lookup", src: "", url: page, title: "Film", at: { x: 1, y: 1 } });
  assert.deepEqual(r1.lookup, { state: "pending", token: "tk1" }, "looked up");
  assert.equal(natives(calls).filter((m) => m.videoLookup).pop().videoLookup.src, MANIFEST, "the first time, before it was read");
  // The page's own qualities, asked beside it: read, protected, none shown.
  assert.equal((await ask({ type: "video-page", src: "", url: page, title: "Film", at: { x: 1, y: 1 } })).page, undefined, "the page's qualities not shown");
  assert.equal(vm.runInContext("media", g).get(14).items.find((it) => it.url === MANIFEST).drm, true, "read: protected");
  // (The lookup kept for it: forgotten, so the click below asks the app again.)
  vm.runInContext("keptLookups.clear()", g);
  await ask({ type: "video-lookup", src: "", url: page, at: { x: 1, y: 1 } });
  assert.equal(natives(calls).filter((m) => m.videoLookup).pop().videoLookup.src, undefined, "then the page alone");
  await ask({ type: "video", src: "", url: page });
  assert.equal(natives(calls).filter((m) => m.video).pop().src, undefined, "the window: the page alone");
  ok("#drm: a protected stream is never sent as the video's stream; the page is looked up alone");

  // Encrypted MP4s a player was fed (CENC: Spotify's, Netflix's): never offered, said so; nor
  // listed by Download all once read so. Each file's header is read once.
  const enc = "https://cdn.drm.test/a/track.mp4";
  const clear = "https://cdn.drm.test/a/clear.mp4";
  served[enc] = { bytes: mp4({ seconds: 200, width: 0, height: 0, pssh: true }) };
  served[clear] = { bytes: mp4({ seconds: 31, width: 640, height: 360 }) };
  listeners.responseStarted(res(enc, "xmlhttprequest", H("audio/mp4", { "Content-Length": String(4 << 20) }), { tabId: 14 }));
  listeners.responseStarted(res(clear, "xmlhttprequest", H("video/mp4", { "Content-Length": String(3 << 20) }), { tabId: 14 }));
  await settle();
  const r = await ask({ type: "video-files", kind: "audio", url: page, duration: 200 });
  assert.deepEqual(r, { files: [] }, "the encrypted file: never offered");
  assert.deepEqual(await playedSent(listeners, calls, 14), [clear], "Download all leaves the encrypted one out");
  const v = await ask({ type: "video-files", url: page, duration: 31, width: 640, height: 360 });
  assert.deepEqual(v.files.map((f) => f.height), [360], "the clear one, offered");
  const reads = calls.filter((c) => c[0] === "mediaHead").length;
  assert.deepEqual((await ask({ type: "video-files", url: page, duration: 31, width: 640, height: 360 })).files.length, 1);
  assert.deepEqual(await ask({ type: "video-files", kind: "audio", url: page, duration: 200 }), { files: [] });
  assert.equal(calls.filter((c) => c[0] === "mediaHead").length, reads, "headers already read: not read again");
  // video.js said a player of the tab decrypts: the toolbar button's video item says so for the tab.
  const other = { id: "ours", url: "https://music.test/", frameId: 0, tab: { id: 15, url: "https://music.test/" } };
  listeners.responseStarted(res("https://music.test/", "main_frame", H("text/html"), { tabId: 15 }));
  await settle();
  assert.deepEqual(await ask({ type: "drm" }, other), { ok: true });
  const before = natives(calls).length;
  await listeners.menu({ menuItemId: "mdm-toolbar-video" }, { id: 15, url: "https://music.test/", incognito: false });
  await settle();
  assert.equal(natives(calls).length, before, "copy-protected: nothing sent");
  assert.ok(calls.some((c) => c[0] === "title" && c[1] === "toolbar_drm"), "said in the button's tooltip");
  ok("#drm: encrypted files never offered nor listed; each header read once; the toolbar's video item follows video.js");
}

// #main: a page whose players loaded several streams (a pre-roll advert's first, a trailer's, the
// film's; the film's player in a frame of its own) sends its main one wherever no player's own
// length or poster says which: the longest, by what each manifest says (a short clip last), never
// the first loaded because it came first. A protected main one: nothing, never an advert in its
// place.
{
  const page = "https://films.test/watch/9";
  const cdn = "https://cdn.films.test";
  const vod = (seconds) => `#EXTM3U\n#EXT-X-PLAYLIST-TYPE:VOD\n${`#EXTINF:${seconds / 2},\ns.ts\n`.repeat(2)}#EXT-X-ENDLIST\n`;
  serve({
    [`${cdn}/ad/index.m3u8`]: { body: vod(30) },
    [`${cdn}/trailer/master.m3u8`]: { body: "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\n720/index.m3u8\n" },
    [`${cdn}/trailer/720/index.m3u8`]: { body: vod(150) },
    [`${cdn}/film/master.m3u8`]: { body: "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\n1080/index.m3u8\n" },
    [`${cdn}/film/1080/index.m3u8`]: { body: vod(6300) },
    [`${cdn}/live/index.m3u8`]: { body: "#EXTM3U\n#EXTINF:4,\ns.ts\n" },
    [`${cdn}/show/master.m3u8`]: {
      body: '#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",NAME="en",URI="https://sound.films.test/show/a.m3u8"\n#EXT-X-STREAM-INF:BANDWIDTH=1,AUDIO="a"\nvideo/index.m3u8\n',
    },
    [`${cdn}/show/video/index.m3u8`]: { body: vod(600) },
    ["https://sound.films.test/show/a.m3u8"]: { body: vod(600.5) },
  });
  const { api, calls, listeners } = fakeApi({ firefox: false, pageMediaResult: [] });
  const g = load(api, false);
  await settle();
  const hls = (url, frameId) => listeners.responseStarted(res(url, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { tabId: 21, frameId }));
  hls(`${cdn}/ad/index.m3u8`, 0);
  hls(`${cdn}/trailer/master.m3u8`, 0);
  hls(`${cdn}/film/master.m3u8`, 4);
  hls(`${cdn}/ad/index.m3u8?mid=1`, 4);
  await settle();
  const sent = async (item, extra = {}) => {
    const before = natives(calls).length;
    await listeners.menu({ menuItemId: item, pageUrl: page, ...extra }, { id: 21, url: page, title: "A film", incognito: false });
    await settle();
    return (natives(calls).slice(before).find((m) => m.video) || {}).src;
  };
  // The toolbar's item (the tab's video): of every frame's, the film's.
  assert.equal(await sent("mdm-toolbar-video"), `${cdn}/film/master.m3u8`, "the tab's video: the film's, not the advert loaded first");
  // The right-click on a player fed from a blob: of its frame's own, the longest (the top frame's
  // trailer, not its advert; the film's frame, the film's, its mid-roll advert after it).
  assert.equal(await sent("mdm-link", { mediaType: "video", srcUrl: "blob:https://films.test/1", frameId: 0, frameUrl: page }), `${cdn}/trailer/master.m3u8`);
  assert.equal(await sent("mdm-link", { mediaType: "video", srcUrl: "blob:https://player.test/2", frameId: 4, frameUrl: "https://player.test/e/9" }), `${cdn}/film/master.m3u8`);
  // The button over a player that hasn't said its length (and no poster names its stream).
  const sender = { id: "ours", url: "https://player.test/e/9", frameId: 4, tab: { id: 21, url: page, incognito: false } };
  await new Promise((r) => listeners.message({ type: "video", src: "" }, sender, r));
  assert.equal(natives(calls).filter((m) => m.video).pop().src, `${cdn}/film/master.m3u8`, "the button's guess: the main one");
  // Nothing says a length (a live stream, unread): the first loaded, as before.
  const rule = (list) => g.mainStream(list, 21).then((s) => s && s.url);
  assert.equal(await rule([{ url: `${cdn}/live/index.m3u8`, kind: "hls", frameId: 0 }, { url: "https://cdn.films.test/gone.m3u8", kind: "hls", frameId: 0 }]), `${cdn}/live/index.m3u8`);
  // A master's sound playlist noted apart (another host), half a second longer: the master.
  const show = [`${cdn}/show/master.m3u8`, "https://sound.films.test/show/a.m3u8"].map((url) => ({ url, kind: "hls", frameId: 0 }));
  assert.equal(await rule(show), `${cdn}/show/master.m3u8`, "masters only: not its sound's playlist");
  // The main one protected (read so): nothing sent, not the advert beside it.
  vm.runInContext("media", g).get(21).items.find((it) => it.url === `${cdn}/film/master.m3u8`).drm = true;
  assert.equal(await sent("mdm-toolbar-video"), undefined, "a protected film: the page alone");
  ok("#main: the toolbar's video, the right-click on a player and the button's guess send the page's main stream (the longest), not the first loaded");
}

// #audio: the tab starting to make sound (the browser's speaker on it) is told to the frames whose
// players loaded media on this page, the most recent first, and the top frame; stopping, the same.
{
  const { api, calls, listeners } = fakeApi({ firefox: false, pageMediaResult: [] });
  load(api, false);
  listeners.responseStarted(res("https://music.test/", "main_frame", H("text/html"), { tabId: 16 }));
  listeners.responseStarted(res("https://cdn.music.test/a.mp3", "media", H("audio/mpeg", { "Content-Length": "4000000" }), { tabId: 16, frameId: 0 }));
  await settle();
  listeners.responseStarted(res("https://embed.test/p/b.m3u8", "xmlhttprequest", H("application/vnd.apple.mpegurl"), { tabId: 16, frameId: 4 }));
  await settle();
  listeners.tabUpdated(16, { audible: true });
  await settle();
  const told = () => calls.filter((c) => c[0] === "tab-message" && c[1] === 16).map((c) => [c[3], c[2].type, c[2].on, c[2].media]);
  assert.deepEqual(told(), [[4, "ddm-audible", true, true], [0, "ddm-audible", true, true]]);
  listeners.tabUpdated(16, { audible: false });
  await settle();
  assert.deepEqual(told().slice(2), [[4, "ddm-audible", false, true], [0, "ddm-audible", false, true]]);
  // A tab that loaded nothing: its top frame alone, with nothing to offer.
  listeners.tabUpdated(17, { audible: true });
  await settle();
  assert.deepEqual(calls.filter((c) => c[0] === "tab-message" && c[1] === 17).map((c) => [c[3], c[2].media]), [[0, false]]);
  ok("#audio: the tab's sound told to the frames that loaded media, the most recent first");
}

// YouTube Music (#audio): the button on the player bar asks the page's player at a spot with no
// video under it: the page's one video playing is the one meant; of two, none.
{
  const g = load(fakeApi({ firefox: false }).api, false);
  const player = (id) => ({ getVideoData: () => ({ video_id: id }) });
  const video = (id, paused = false) => ({ paused, getBoundingClientRect: () => ({ left: 0, right: 100, top: 0, bottom: 60 }), closest: (sel) => (sel === ".html5-video-player" ? player(id) : null) });
  g.window = {};
  g.document = { querySelectorAll: () => [video("songOne0001")] };
  assert.equal(g.playingAt(500, 700, false, true).id, "songOne0001", "nothing under the spot: the one playing");
  assert.equal(g.playingAt(50, 30, false, true).id, "songOne0001", "under the spot, as before");
  assert.equal(g.playingAt(500, 700, false, false).id, "", "a video's spot (not the bar's): never another video");
  g.document = { querySelectorAll: () => [video("songOne0001"), video("songTwo0002")] };
  assert.equal(g.playingAt(500, 700, false, true).id, "", "two playing: none");
  g.document = { querySelectorAll: () => [video("songOne0001", true)] };
  assert.equal(g.playingAt(500, 700, false, true).id, "", "paused: none");
  ok("#audio: YouTube Music's player asked from its bar");
}

// media.js, in the page's own world: a player out of the document told as it plays, pauses and
// changes (never one in it: video.js sees those), MediaKeys told when set; the methods it wraps
// give the page what they always did; once per page.
{
  const source = readFileSync(new URL("../../../extension/media.js", import.meta.url), "utf8");
  const told = [];
  class HTMLMediaElement {}
  const realPlay = function (...a) {
    return { played: this, a };
  };
  HTMLMediaElement.prototype.play = realPlay;
  HTMLMediaElement.prototype.setMediaKeys = function (k) {
    return Promise.resolve(["keys", this, k]);
  };
  const doc = {};
  const element = (connected) => {
    const listeners = {};
    const el = Object.create(HTMLMediaElement.prototype);
    Object.assign(el, {
      isConnected: connected,
      ownerDocument: doc,
      getRootNode: () => (connected ? doc : el),
      currentSrc: "https://cdn.test/song.mp3",
      duration: 245.5,
      paused: true,
      muted: false,
      volume: 1,
      localName: "audio",
      addEventListener: (type, f) => (listeners[type] = f),
      fire: (type) => listeners[type] && listeners[type](),
      listeners,
    });
    return el;
  };
  const ctx = {
    HTMLMediaElement,
    window: { dispatchEvent: (e) => told.push([e.type, JSON.parse(e.detail)]) },
    CustomEvent: class {
      constructor(type, o) {
        this.type = type;
        this.detail = o.detail;
      }
    },
    Symbol,
    Object,
    JSON,
    Number,
    String,
    Boolean,
  };
  ctx.globalThis = ctx;
  vm.runInNewContext(source, ctx);
  assert.notEqual(HTMLMediaElement.prototype.play, realPlay, "wrapped");
  const wrapped = HTMLMediaElement.prototype.play;
  vm.runInNewContext(source, ctx);
  assert.equal(HTMLMediaElement.prototype.play, wrapped, "once per page");
  const out = element(false);
  const r = out.play(1, 2);
  assert.equal(r.played, out, "the page's own `this`");
  assert.deepEqual(r.a, [1, 2], "its arguments, its result");
  assert.deepEqual(Object.keys(out.listeners).sort(), ["durationchange", "emptied", "ended", "pause", "playing", "volumechange"]);
  assert.deepEqual([told.length, told.pop()[1].paused], [1, true], "told at once, not playing yet (video.js asks DDM meanwhile)");
  out.paused = false;
  out.fire("playing");
  assert.deepEqual(told.pop(), ["ddm-media", { id: 1, what: "state", src: "https://cdn.test/song.mp3", duration: 245.5, paused: false, muted: false, shadow: false, own: false, audio: true }]);
  out.duration = Infinity;
  out.fire("durationchange");
  assert.equal(told.pop()[1].duration, -1, "a live stream's length: -1");
  const inside = element(true);
  inside.play();
  assert.deepEqual(Object.keys(inside.listeners), [], "one in the document: video.js's own to see");
  assert.equal(told.length, 0);
  inside.setMediaKeys({ k: 1 });
  assert.deepEqual([told[0][1].what, told[0][1].own], ["keys", true]);
  inside.setMediaKeys(null);
  assert.equal(told.length, 1, "keys taken away: nothing");
  ok("media.js: players out of the document told, MediaKeys told, the page's methods unchanged");
}

// video.js: the dock (#audio) and copy-protected media (#drm), wired.
{
  const source = videoSource();
  const fn = (name) => {
    const start = source.indexOf(`function ${name}(`);
    assert.ok(start > 0, `video.js has ${name}`);
    let depth = 0;
    for (let i = source.indexOf(") {", start) + 2; i < source.length; i += 1) {
      if (source[i] === "{") depth += 1;
      if (source[i] === "}" && --depth === 0) return source.slice(start, i + 1);
    }
    throw new Error(`${name}: no end`);
  };
  // What the page's player says it plays, as "Artist - Title".
  const sessionTitle = (metadata) => new Function("navigator", `${fn("sessionTitle")}\nreturn sessionTitle();`)({ mediaSession: { metadata } });
  assert.equal(sessionTitle({ title: " Lab Song ", artist: "Lab Artist" }), "Lab Artist - Lab Song");
  assert.equal(sessionTitle({ title: "Lab Artist - Lab Song", artist: "Lab Artist" }), "Lab Artist - Lab Song", "the artist named already");
  assert.equal(sessionTitle({ title: "", artist: "Lab Artist" }), "");
  assert.equal(sessionTitle(null), "");
  assert.equal(new Function("navigator", `${fn("sessionTitle")}\nreturn sessionTitle();`)({}), "");
  // The wiring.
  assert.ok(fn("eligible").startsWith("function eligible(v) {\n    // The sound with nothing to point at") && fn("eligible").includes("if (v === DOCK) return dockLive();"));
  assert.ok(fn("autoShow").includes("if (hiddenSound(v) && !(v instanceof HTMLVideoElement)) return dockOn({ el: v });"), "a hidden sound playing: on its bar");
  assert.ok(/addEventListener\("volumechange", [\s\S]{0,160}silent\.has\(v\) && hiddenSound\(v\) && silent\.delete\(v\)\) autoShow\(v\);/.test(source), "a song faded in: looked at again once it can be heard");
  assert.ok(/if \(!v\.paused && hiddenSound\(v\)\) dockOn\(\{ el: v \}\);\s*else if \(!v\.paused\) autoShow\(v\);/.test(fn("autoShow")), "a hidden video: only if it stays hidden, else the button over it");
  assert.ok(source.includes('addEventListener("ddm-media", looseNews, true);'), "media.js's word");
  assert.ok(/if \(m && m\.type === "ddm-audible"\) heard\(m\.on === true, m\.media === true\);/.test(source), "the background's word");
  assert.ok(/d\.src\.length <= 8192/.test(fn("looseNews")) && /\/\^https\?:\/i\.test\(d\.src\)/.test(fn("looseNews")), "a page's word is checked");
  assert.ok(fn("spot").includes("if (ctx.chosen || ctx.video === ctx.DOCK) return ctx.place;"), "the dock stays at its corner");
  assert.ok(/const isProtected = \(v\) => Boolean\(v\) && \(v === DOCK \? dockProtected\(\) : Boolean\(v\.mediaKeys\) \|\| encryptedEls\.has\(v\)\);/.test(source));
  assert.ok(fn("describe").includes("drm: isProtected(v),"));
  assert.ok(fn("download").includes('if (d.drm) return flash("err", protectedText(video));'), "the click says why and sends nothing");
  assert.ok(fn("applyRows").includes('const start = j.audioFirst && j.groups.audio.length ? "audio" : j.groups.start;'), "a sound's menu opens on Audio");
  assert.ok(/addEventListener\("encrypted", \(e\) => \{\s*if \(!e\.isTrusted/.test(source), "the player's own encrypted event");
  const english = JSON.parse(readFileSync(new URL("../../../extension/_locales/en/messages.json", import.meta.url), "utf8"));
  for (const key of ["video_drm_audio", "video_protected", "video_download_audio"]) {
    assert.ok(source.includes(`${key}: ${JSON.stringify(english[key].message)}`), `video.js FALLBACK: ${key}`);
  }
  ok("video.js: the dock and copy-protected media wired, the page's player's title read");
}

// The button's logo is the extension's own icon, kept in video.js as data.
{
  const video = videoSource();
  const icon = readFileSync(new URL("../../../extension/icons/icon-48.png", import.meta.url)).toString("base64");
  assert.ok(video.includes(`"data:image/png;base64,${icon}"`), "video.js's LOGO is extension/icons/icon-48.png");
  ok("video button logo");
}

// #owner (Boomplay): a stream locked with AES-128 whose key answers only the page. The keys its
// playlists name (a master's variants' and renditions', resolved where each playlist ended up;
// never a DRM key) are asked for in the player's own frame and handed over with the stream
// (`streamKeys`, 16 bytes in hex); the jar holds the page's and the keys' servers' cookies too,
// each under its own domain.
{
  const MASTER = "https://cdn.song.test/s/master.m3u8";
  const KEY = "https://www.song.test/api/key?id=7";
  serve({
    [MASTER]: { body: '#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=128000\nhi/index.m3u8\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",URI="aud/index.m3u8"\n' },
    "https://cdn.song.test/s/hi/index.m3u8": { url: "https://cdn2.song.test/s/hi/index.m3u8", body: `#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI="${KEY}"\n#EXTINF:10,\na.ts\n#EXT-X-KEY:METHOD=AES-128,URI="k2.bin"\n#EXTINF:10,\nb.ts\n#EXT-X-ENDLIST\n` },
    "https://cdn.song.test/s/aud/index.m3u8": { body: '#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI="skd://x",KEYFORMAT="com.apple.streamingkeydelivery"\n#EXTINF:10,\na.aac\n#EXT-X-ENDLIST\n' },
    [KEY]: { bytes: new TextEncoder().encode("0123456789abcdef") },
    "https://cdn2.song.test/s/hi/k2.bin": { bytes: new TextEncoder().encode("short") },
  });
  const g = load(fakeApi({ firefox: false }).api, false);
  const n = g.hlsNames('#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI="../k.bin"\n#EXT-X-KEY:METHOD=NONE\n#EXT-X-KEY:METHOD=AES-128,URI="../k.bin"\n#EXTINF:4,\na.ts\n', "https://c.test/a/b/i.m3u8");
  assert.deepEqual([...n.keys], ["https://c.test/a/k.bin"], "one key, resolved; METHOD=NONE none");
  assert.deepEqual([...(await g.streamKeyUrls(MASTER))], [KEY, "https://cdn2.song.test/s/hi/k2.bin"], "the variants' AES-128 keys, resolved where each playlist ended up; the FairPlay one never");
  const page = "https://www.song.test/artist/9";
  const { api, calls, listeners } = fakeApi({ firefox: false, pageMediaResult: [] });
  api.cookies.getAll = async ({ url }) => (url.startsWith("https://www.song.test/") ? [{ name: "session", value: "s1", domain: "www.song.test", hostOnly: true, path: "/" }] : [{ name: "cdn", value: "c1", domain: ".song.test", hostOnly: false, path: "/" }]);
  load(api, false);
  listeners.tabUpdated(31, { url: page });
  listeners.responseStarted(res(MASTER, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { tabId: 31, frameId: 2 }));
  await settle();
  const sender = { id: "ours", url: page, frameId: 2, tab: { id: 31, url: page } };
  const before = natives(calls).length;
  await new Promise((r) => listeners.message({ type: "video", src: "" }, sender, r));
  const sent = natives(calls).slice(before).find((m) => m.video);
  assert.equal(sent.src, MASTER);
  assert.deepEqual(sent.streamKeys, [{ url: KEY, key: Buffer.from("0123456789abcdef").toString("hex") }], "the 16-byte key only, as the page got it");
  const asked = calls.find((c) => c[0] === "pageKeys");
  assert.ok(asked && asked[2].tabId === 31 && asked[2].frameIds[0] === 2, "asked in the player's own frame");
  assert.deepEqual(sent.cookieJar.map((c) => `${c.name}@${c.domain}`).sort(), ["cdn@.song.test", "session@www.song.test"], "the page's and the key server's cookies join the stream's");
  assert.equal(sent.cookies, "cdn=c1", "the header stays the stream's own");
  ok("a stream's AES-128 keys asked for as its page asks, and handed over with it; the page's cookies in the jar");
}

// One video loaded twice in a tab left open (its address signed anew): the newest is played; two
// videos as long as each other are still two.
{
  const LIST = (s) => ({ body: `#EXTM3U\n#EXT-X-TARGETDURATION:${s}\n#EXTINF:${s},\na.ts\n#EXT-X-ENDLIST\n` });
  const H = [{ name: "Content-Type", value: "application/vnd.apple.mpegurl" }];
  const played = async (urls) => {
    serve(Object.fromEntries(urls.map((u) => [u, LIST(61)])));
    const url = "https://feed.test/";
    const { api, calls, listeners } = fakeApi({ firefox: false, tabs: { 9: { id: 9, url } } });
    load(api, false);
    listeners.tabUpdated(9, { url });
    await settle();
    for (const u of urls) listeners.responseStarted({ tabId: 9, frameId: 0, type: "xmlhttprequest", statusCode: 200, method: "GET", url: u, responseHeaders: H });
    await settle();
    // A video of a feed nothing names (`url` null): only a stream known to be its own.
    await new Promise((r) => listeners.message({ type: "video", src: "", url: null, duration: 61 }, { id: "ours", url, frameId: 0, tab: { id: 9, url } }, r));
    const m = natives(calls).find((x) => x.video);
    return (m && m.src) || "";
  };
  const one = "https://c1.test/v/7/720/index.m3u8?id=7&token=aaa&expires=1700000000";
  const again = "https://c2.test/v/7/720/index.m3u8?id=7&token=bbb&expires=1700009999";
  assert.equal(await played([one, again]), again);
  assert.equal(await played([one, again.replace("id=7", "id=8")]), "", "another video as long");
  assert.equal(await played([one, again.replace("/720/", "/1080/")]), "", "another quality");
  const inPath = (time, hash) => `https://c1.test/${hash}/${time}/v/7/index.m3u8`;
  const newest = inPath(1700009999, "9f8e7d6c5b4a39281706f5e4");
  assert.equal(await played([inPath(1700000000, "0a1b2c3d4e5f60718293a4b5"), newest]), newest);
  ok("one video loaded again is one video: its newest address");
}

// A page full of players, each in its own frame: the first one's button still sends its stream,
// however many the others loaded after it, and so it does once the browser wakes the extension.
{
  serve({});
  const url = "https://wall.test/";
  const stream = (n, part = "master") => `https://cdn.test/${n}/${part}.m3u8`;
  const H2 = [{ name: "Content-Type", value: "application/vnd.apple.mpegurl" }];
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs: { 9: { id: 9, url } } });
  load(api, false);
  listeners.tabUpdated(9, { url });
  await settle();
  const loads = (frameId, part) => listeners.responseStarted({ tabId: 9, frameId, type: "xmlhttprequest", statusCode: 200, method: "GET", url: stream(frameId, part), responseHeaders: H2 });
  for (let n = 1; n <= 70; n += 1) loads(n);
  for (let n = 1; n <= 70; n += 1) loads(n, "720p");
  await settle();
  assert.equal(await streamSent(listeners, calls, 9, 1, url), stream(1), "the first of more players than the cap");
  assert.equal(await streamSent(listeners, calls, 9, 70, url), stream(70));
  ok("a page with more players than the cap: each one's first stream stays");
}
