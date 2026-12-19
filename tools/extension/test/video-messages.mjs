// The video button's messages: qualities looked up by the app and picked in the page, else the
// Download video window.
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import { partText, DEFAULT_TYPES, fakeApi, served, fetched, load, settle, natives, ok } from "./harness.mjs";

{
  const { api, listeners } = fakeApi({ firefox: true, panelOn: false });
  load(api, true);
  const on = await new Promise((r) =>
    listeners.message({ type: "panel" }, { id: "ours", url: "https://x.test/", tab: {} }, (v) => r(JSON.parse(JSON.stringify(v)))),
  );
  assert.deepEqual(on, { on: false }, "where the app says no");
  ok("video button messages");
}

// The button's qualities: an app whose rules say it looks videos up (`videoLookup`, kept with the
// status) gets the click as a lookup, never with `video` or a top-level `url` (an older host
// refuses such a message and does nothing), with the cookies of what yt-dlp is given; its answer
// goes back to the page as `lookup`. Without that (an older app, another DDM chosen, an answer
// that isn't a lookup's) the page gets {fallback: true}: the click as it always was.
{
  const ask = (listeners, m, sender) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  const sender = { id: "ours", url: "https://news.test/story", frameId: 0, tab: { id: 5, url: "https://news.test/story", incognito: false, cookieStoreId: "firefox-container-2" } };
  const lookups = (calls) => natives(calls).filter((m) => m.videoLookup || m.videoPoll || m.videoPick);
  // The lookup: the page names the video, the background what the browser knows.
  {
    const { api, calls, listeners, store } = fakeApi({ firefox: true, rules: { videoLookup: true }, lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1" } }) });
    load(api, true);
    await settle();
    assert.equal(store.status.videoLookup, true, "kept from the answer to rules");
    const r = await ask(listeners, { type: "video-lookup", src: "https://cdn.test/v/clip.mp4", title: "A story's film", url: "https://news.test/story", at: { x: 1, y: 1 } }, sender);
    assert.deepEqual(r, { lookup: { state: "pending", token: "t1" } });
    const m = natives(calls).find((x) => x.videoLookup);
    assert.deepEqual([m.video, m.url], [undefined, undefined], "no `video`, no top-level `url`");
    assert.deepEqual(m.videoLookup, { page: "https://news.test/story", src: "https://cdn.test/v/clip.mp4", title: "A story's film", storeId: "firefox-container-2" });
    assert.deepEqual([m.cookies, m.private, m.userAgent, m.v], ["sid=1", false, "UA", "0.2.5"]);
    assert.equal(m.cookieJar.length, 1, "each cookie with its domain");
    // The file's own first (its header), then the page's for the jar.
    const asked = calls.filter((c) => c[0] === "cookies").slice(-2).map((c) => c[1]);
    assert.deepEqual(asked, [{ url: "https://cdn.test/v/clip.mp4", storeId: "firefox-container-2" }, { url: "https://news.test/story", storeId: "firefox-container-2" }], "the file's cookies, then its page's, from the tab's container");
    // A player's page in a frame, in a private window: that page's cookies, from the private
    // store, and the tab as its referrer.
    const framed = { id: "ours", url: "https://player.test/embed/1", frameId: 3, tab: { id: 6, url: "https://blog.test/post", incognito: true } };
    await ask(listeners, { type: "video-lookup", src: "blob:https://player.test/x", title: "" }, framed);
    const p = natives(calls).filter((x) => x.videoLookup).at(-1);
    assert.deepEqual([p.videoLookup, p.private], [{ page: "https://player.test/embed/1", referrer: "https://blog.test/post" }, true]);
    assert.deepEqual(calls.filter((c) => c[0] === "cookies").at(-1)[1], { url: "https://player.test/embed/1", storeId: "1" }, "the page's cookies, from the private store");
    assert.ok(!natives(calls).some((x) => x.video), "never the window's message");
  }
  // An app whose rules say nothing of it (an older one): the click as it was, no lookup sent.
  {
    const { api, calls, listeners, store } = fakeApi({ firefox: false });
    load(api, false);
    await settle();
    assert.ok(!store.status.videoLookup, "an older app's rules");
    assert.deepEqual(await ask(listeners, { type: "video-lookup", src: "https://cdn.test/v/clip.mp4" }, sender), { fallback: true });
    assert.deepEqual(lookups(calls), []);
  }
  // Another DDM chosen: none of the three goes to the host, nor to the other DDM.
  {
    const { api, calls, listeners, store } = fakeApi({ firefox: false, rules: { videoLookup: true }, lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1" } }) });
    load(api, false);
    await settle();
    store.remote = { url: "https://server.test:8463/", token: "k" };
    fetched.length = 0;
    for (const m of [{ type: "video-lookup", src: "https://cdn.test/v/clip.mp4" }, { type: "video-poll", token: "t1" }, { type: "video-pick", token: "t1", choice: 0 }]) {
      assert.deepEqual(await ask(listeners, m, sender), { fallback: true }, m.type);
    }
    assert.deepEqual(lookups(calls), []);
    assert.deepEqual(fetched, [], "nothing to the other DDM");
  }
  // The ability kept from before, an older host or app now (DDM went back a version): its answer
  // has no `lookup`. Not kept as able, its rules asked again, the click as it was; the next click
  // sends no lookup at all. A refused message is no broken connection.
  {
    const { api, calls, listeners, store } = fakeApi({ firefox: false, reply: { ok: false, why: "refused", error: "not an http(s) or ftp(s) URL" } });
    store.status = { why: null, app: "0.2.5", videoLookup: true };
    store.rules = { types: DEFAULT_TYPES, capture: true, captureOff: "", excludedSites: "", excludedAddresses: [], opened: true, minKb: 0, at: Date.now() };
    load(api, false);
    await settle();
    const asked = () => calls.filter((c) => c[0] === "rules").length;
    const before = asked();
    assert.deepEqual(await ask(listeners, { type: "video-lookup", src: "https://cdn.test/v/clip.mp4" }, sender), { fallback: true });
    await settle();
    assert.equal(store.status.videoLookup, false, "not kept as able");
    assert.ok(asked() > before, "its rules asked again");
    assert.deepEqual(await ask(listeners, { type: "video-lookup", src: "https://cdn.test/v/clip.mp4" }, sender), { fallback: true });
    assert.equal(natives(calls).filter((x) => x.videoLookup).length, 1, "one lookup, then none");
    assert.ok(!calls.some((c) => c[0] === "badge" && c[1] === "!"), "no \"!\"");
  }
  // How the lookup is going, and the quality picked: the token and the row's number from the
  // page; private or not and the container from the tab, whatever the page says.
  {
    const ready = { state: "ready", token: "t1", title: "Film", choices: [{ label: "720p MP4", ext: "mp4", size: 187500000 }] };
    const answers = { videoPoll: { ok: true, lookup: ready }, videoPick: { ok: true, lookup: { state: "started" } } };
    const { api, calls, listeners } = fakeApi({ firefox: true, rules: { videoLookup: true }, lookup: (m) => answers[m.videoPoll ? "videoPoll" : "videoPick"] });
    load(api, true);
    await settle();
    assert.deepEqual(await ask(listeners, { type: "video-poll", token: "t1" }, sender), { lookup: ready });
    assert.deepEqual(natives(calls).find((x) => x.videoPoll).videoPoll, { token: "t1" });
    const privateTab = { id: 8, url: "https://news.test/story", incognito: true, cookieStoreId: "firefox-private" };
    const r = await ask(listeners, { type: "video-pick", token: "t1", choice: 0, private: false, storeId: "firefox-default" }, { id: "ours", url: "https://news.test/story", frameId: 0, tab: privateTab });
    assert.deepEqual(r, { lookup: { state: "started" } });
    const picked = natives(calls).find((x) => x.videoPick);
    assert.deepEqual(
      [picked.videoPick, picked.private, picked.url, picked.video],
      [{ token: "t1", choice: 0, storeId: "firefox-private" }, true, undefined, undefined],
      "the tab's window and container, not the page's say",
    );
    // An answer without `lookup`: the lookup is gone; a pick gets the window.
    answers.videoPoll = { ok: true };
    answers.videoPick = { ok: true };
    assert.deepEqual(await ask(listeners, { type: "video-poll", token: "t1" }, sender), { lookup: { state: "gone" } });
    assert.deepEqual(await ask(listeners, { type: "video-pick", token: "t1", choice: 0 }, sender), { fallback: true });
    // Nothing but a token and a row's number is sent on.
    const sent = natives(calls).length;
    assert.deepEqual(await ask(listeners, { type: "video-poll", token: { x: 1 } }, sender), { lookup: { state: "gone" } });
    assert.deepEqual(await ask(listeners, { type: "video-pick", token: "t1", choice: "0" }, sender), { fallback: true });
    assert.deepEqual(await ask(listeners, { type: "video-pick", token: "t1", choice: -1 }, sender), { fallback: true });
    assert.equal(natives(calls).length, sent);
  }
  // What a lookup comes to is never the connection's status: no "!" on the toolbar button, the
  // rule for PDFs and music untouched, still able.
  {
    const states = [
      { state: "failed", reason: "error", message: "ERROR: Unsupported URL" },
      { state: "failed", reason: "no-ytdlp" },
      { state: "busy" },
      { state: "off" },
      { state: "list" },
      { state: "use-window" },
      { state: "gone" },
    ];
    let next = 0;
    const { api, calls, listeners, store } = fakeApi({ firefox: false, rules: { videoLookup: true }, lookup: () => ({ ok: true, lookup: states[next++] }) });
    load(api, false);
    await settle();
    const rules = calls.filter((c) => c[0] === "dnr").length;
    for (let i = 0; i < states.length; i++) {
      const m = i % 2 ? { type: "video-poll", token: "t1" } : { type: "video-lookup", src: "https://cdn.test/v/clip.mp4" };
      assert.deepEqual((await ask(listeners, m, sender)).lookup, states[i]);
    }
    await settle();
    assert.equal(store.status.why, null);
    assert.ok(!calls.some((c) => c[0] === "badge" && c[1] === "!"), "no \"!\"");
    assert.equal(calls.filter((c) => c[0] === "dnr").length, rules, "the rule for PDFs and music untouched");
    assert.equal(store.status.videoLookup, true, "still able");
  }
  // The page's own word on the qualities is answered on its own (`video-page`), never with the
  // lookup nor after it: on YouTube what its player says (playingAt, asked for the formats),
  // else the stream the tab loaded; nothing when it says nothing usable. The lookup asks the
  // player only what it plays.
  {
    const player = JSON.parse(readFileSync(new URL("../fixtures/youtube-player.json", import.meta.url), "utf8"));
    const pending = { state: "pending", token: "t1", merge: true };
    const yt = { id: "ours", url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ", frameId: 0, tab: { id: 7, url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ", incognito: false } };
    const { api, calls, listeners } = fakeApi({ firefox: false, rules: { videoLookup: true }, playing: { id: "aqz-KE-bpKQ", page: player }, lookup: () => ({ ok: true, lookup: pending }) });
    const asked = [];
    const exec = api.scripting.executeScript;
    api.scripting.executeScript = async (q) => {
      if (q.func && q.func.name === "playingAt") asked.push(JSON.parse(JSON.stringify(q.args)));
      return exec(q);
    };
    load(api, false);
    await settle();
    const r = await ask(listeners, { type: "video-lookup", url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ", title: "Big Buck Bunny", at: { x: 10, y: 10 } }, yt);
    assert.deepEqual(r, { lookup: pending }, "the lookup's answer alone");
    assert.deepEqual(asked, [[10, 10, false, false]], "the lookup: what the player plays, not its formats");
    assert.equal(natives(calls).find((x) => x.videoLookup).videoLookup.page, "https://www.youtube.com/watch?v=aqz-KE-bpKQ");
    const sent = natives(calls).length;
    const p = await ask(listeners, { type: "video-page", url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ", title: "Big Buck Bunny - YouTube", at: { x: 10, y: 10 } }, yt);
    assert.equal(p.page.duration, 635);
    assert.equal(p.page.formats.length, 41);
    assert.equal(p.merge, true, "as DDM said");
    assert.ok(Number.isFinite(p.took), "how long it took");
    assert.deepEqual(asked.at(-1), [10, 10, true, false], "the page's rows: one call, the video and its formats");
    assert.equal(natives(calls).length, sent, "the page's rows: nothing goes to the app");
    // The player's own title names the video (not the page's, "… - YouTube" or a feed's).
    api.scripting.executeScript = async (q) => (q.func && q.func.name === "playingAt" ? [{ result: { id: "aqz-KE-bpKQ", main: true, page: { ...player, title: "Big Buck Bunny 60fps 4K" } } }] : exec(q));
    assert.equal((await ask(listeners, { type: "video-page", url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ", at: { x: 10, y: 10 } }, yt)).title, "Big Buck Bunny 60fps 4K");
    api.scripting.executeScript = async (q) => {
      if (q.func && q.func.name === "playingAt") asked.push(JSON.parse(JSON.stringify(q.args)));
      return exec(q);
    };
    // The window's click asks the video alone.
    await ask(listeners, { type: "video", url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ", at: { x: 1, y: 2 } }, yt);
    assert.deepEqual(asked.at(-1), [1, 2, false, false]);
    // A sound on its player's bar (the dock: `kind` audio): the page's one video playing may stand
    // for it; a video's click never takes another video playing elsewhere.
    await ask(listeners, { type: "video", url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ", kind: "audio", at: { x: 3, y: 4 } }, yt);
    assert.deepEqual(asked.at(-1), [3, 4, false, true]);
    // A YouTube video its player names: yt-dlp reads it from its page, no stream of the tab's
    // looked for (nothing the tab fetched is read again), none sent.
    assert.ok(!natives(calls).some((x) => x.videoLookup && x.videoLookup.src), "no stream with a YouTube video");
  }
  // YouTube moved on in place (or plays an ad) and its main player still says the video before:
  // the tab's own address names the video, and no formats of the other go with it. A preview (not
  // the main player) on a watch page is its own video.
  {
    const player = JSON.parse(readFileSync(new URL("../fixtures/youtube-player.json", import.meta.url), "utf8"));
    const pending = { state: "pending", token: "t1", merge: true };
    const tab = (url) => ({ id: "ours", url, frameId: 0, tab: { id: 9, url, incognito: false } });
    for (const [main, want] of [[true, "https://www.youtube.com/watch?v=NEXTvideo01"], [false, "https://www.youtube.com/watch?v=aqz-KE-bpKQ"]]) {
      const { api, calls, listeners } = fakeApi({ firefox: false, rules: { videoLookup: true }, playing: { id: "aqz-KE-bpKQ", main, page: player }, lookup: () => ({ ok: true, lookup: pending }) });
      load(api, false);
      await settle();
      await ask(listeners, { type: "video-lookup", url: "https://www.youtube.com/watch?v=NEXTvideo01", at: { x: 10, y: 10 } }, tab("https://www.youtube.com/watch?v=NEXTvideo01&list=PLx"));
      assert.equal(natives(calls).find((x) => x.videoLookup).videoLookup.page, want, main ? "the main player lagging" : "a preview");
      const r = await ask(listeners, { type: "video-page", url: "https://www.youtube.com/watch?v=NEXTvideo01", at: { x: 10, y: 10 } }, tab("https://www.youtube.com/watch?v=NEXTvideo01&list=PLx"));
      assert.equal(Boolean(r.page), !main, main ? "not the other video's formats" : "the preview's own");
      await ask(listeners, { type: "video", url: "https://www.youtube.com/watch?v=NEXTvideo01", at: { x: 1, y: 1 } }, tab("https://www.youtube.com/shorts/NEXTvideo01"));
      assert.equal(natives(calls).filter((x) => x.video).at(-1).url, want, "a Short's own address too");
    }
  }
  // "Whole playlist…" (video.js listRow): the list the tab's own address plays from, as
  // its own page, with neither the video's stream nor its title; nothing for a mix or the queue
  // (no page of their own), nor without a list.
  {
    const { api, calls, listeners } = fakeApi({ firefox: false, playing: { id: "aqz-KE-bpKQ" } });
    load(api, false);
    await settle();
    const at = (url) => ({ id: "ours", url, frameId: 0, tab: { id: 8, url, incognito: false } });
    const sent = async (url) => {
      const before = natives(calls).length;
      const r = await ask(listeners, { type: "video", url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ", title: "Big Buck Bunny", list: true, at: { x: 1, y: 1 } }, at(url));
      return [r, natives(calls).slice(before).find((x) => x.video)];
    };
    const [ok, v] = await sent("https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=PLa1F2ddGya_-I9y1nXALrBqrZNdlUE012&index=3");
    assert.equal(ok.ok, true);
    assert.equal(v.url, "https://www.youtube.com/playlist?list=PLa1F2ddGya_-I9y1nXALrBqrZNdlUE012");
    assert.equal(v.title, "", "the list's own title, not the video's");
    assert.equal(v.src, undefined);
    // The button on the playlist's own page (video/whole.js): no player there to ask.
    const [own, whole] = await sent("https://www.youtube.com/playlist?list=PLa1F2ddGya_-I9y1nXALrBqrZNdlUE012");
    assert.deepEqual([own.ok, whole.url, whole.title], [true, "https://www.youtube.com/playlist?list=PLa1F2ddGya_-I9y1nXALrBqrZNdlUE012", ""]);
    for (const page of ["https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=RDaqz-KE-bpKQ", "https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=TLPQMjgxMTIwMjZ", "https://www.youtube.com/watch?v=aqz-KE-bpKQ"]) {
      const [r, none] = await sent(page);
      assert.deepEqual([r.ok, r.why, none], [false, "unnamed", undefined], page);
    }
  }
  // The page's player at a point (playingAt, run in the page): the video there, its player's box
  // standing for a video not sized yet (nothing played: YouTube's "confirm you're not a bot"); the
  // one video playing only for a sound on the player's bar, never for a point where no video is.
  {
    const source = partText.get("background/messages.js");
    const start = source.indexOf("function playingAt(");
    const end = source.indexOf("\nconst isYouTube");
    const playingAt = new Function(`${source.slice(start, end)}; return playingAt;`)();
    const rect = (l, t, w, h) => ({ left: l, top: t, right: l + w, bottom: t + h, width: w, height: h });
    const player = (id, box) => ({ id: id === "main" ? "movie_player" : "", getBoundingClientRect: () => box, getVideoData: () => ({ video_id: id }) });
    const video = (id, box, { paused = true, sized = true } = {}) => {
      const p = player(id, box);
      return { paused, getBoundingClientRect: () => (sized ? box : rect(0, 0, 0, 0)), closest: (s) => (s === ".html5-video-player" ? p : null) };
    };
    const inPage = (videos) => {
      globalThis.document = { querySelectorAll: (s) => (s === "video" ? videos : []) };
      globalThis.window = {};
    };
    inPage([video("main", rect(0, 0, 640, 360), { sized: false })]);
    assert.equal(playingAt(320, 180, false, false).id, "main", "a player that played nothing yet: its box");
    assert.equal(playingAt(320, 180, false, false).main, true, "the page's main player");
    inPage([video("mini", rect(900, 500, 400, 225), { paused: false })]);
    assert.equal(playingAt(100, 100, false, false).id, "", "no video at the point: not the miniplayer's");
    assert.equal(playingAt(100, 100, false, true).id, "mini", "a sound on the bar: the one playing");
    assert.equal(playingAt(100, 100, false, true).main, false, "not a main player");
    delete globalThis.document;
    delete globalThis.window;
  }
  {
    // Another video's word (the player moved on), or none: no `page`.
    const { api, listeners } = fakeApi({ firefox: false, rules: { videoLookup: true }, playing: { id: "aqz-KE-bpKQ", page: { id: "other", status: "OK", formats: [] } }, lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1" } }) });
    load(api, false);
    await settle();
    const yt = { id: "ours", url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ", frameId: 0, tab: { id: 7, url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ" } };
    const r = await ask(listeners, { type: "video-page", at: { x: 1, y: 1 } }, yt);
    assert.equal(r.page, undefined);
    assert.ok(Number.isFinite(r.took));
  }
  {
    // A stream the tab loaded: its master playlist read again (as the tab's player loaded it), its
    // variants sized from the player's length.
    const src = "https://cdn.test/v/stream/master.m3u8";
    served[src] = { body: "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=2500000,RESOLUTION=1280x720\n720.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360\n360.m3u8\n" };
    const { api, listeners } = fakeApi({ firefox: false, rules: { videoLookup: true }, lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1", merge: false } }) });
    load(api, false);
    await settle();
    const r = await ask(listeners, { type: "video-page", src, title: "A film", url: "https://news.test/story", duration: 600, at: { x: 1, y: 1 } }, sender);
    assert.deepEqual(r.page.formats.map((f) => [f.height, f.size]), [[720, 187500000], [360, 60000000]]);
    assert.equal(r.title, "A film", "the page's title names it");
    // DDM said it joins nothing (no ffmpeg): the page's rows say so from then on.
    await ask(listeners, { type: "video-lookup", src, title: "A film", url: "https://news.test/story", duration: 600, at: { x: 1, y: 1 } }, sender);
    assert.equal((await ask(listeners, { type: "video-page", src, url: "https://news.test/story", duration: 600, at: { x: 1, y: 1 } }, sender)).merge, false);
    // A file, not a stream: nothing read.
    const before = fetched.length;
    const f = await ask(listeners, { type: "video-page", src: "https://cdn.test/v/clip.mp4", url: "https://news.test/story", at: { x: 1, y: 1 } }, sender);
    assert.equal(f.page, undefined);
    assert.equal(fetched.length, before);
    delete served[src];
  }
  // Asked ahead (`prefetch`): said so to the app, never from a private window; one at a time per
  // tab, the one before called off for another video; called off when the tab goes to another page
  // or closes, and when video.js says so; a lookup a click follows (asked how it goes) is the
  // click's and never called off for the tab.
  {
    let n = 0;
    const { api, calls, listeners } = fakeApi({ firefox: false, rules: { videoLookup: true }, lookup: (m) => (m.videoLookup ? { ok: true, lookup: { state: "pending", token: `t${++n}` } } : { ok: true, lookup: { state: "gone" } }) });
    load(api, false);
    await settle();
    const tab = { id: 5, url: "https://news.test/story", incognito: false };
    const from = { id: "ours", url: tab.url, frameId: 0, tab };
    const cancels = () => natives(calls).filter((x) => x.videoCancel).map((x) => x.videoCancel.token);
    const r = await ask(listeners, { type: "video-lookup", prefetch: true, src: "https://cdn.test/v/a.mp4", url: tab.url, at: { x: 1, y: 1 } }, from);
    assert.equal(r.lookup.token, "t1");
    assert.equal(natives(calls).filter((x) => x.videoLookup).at(-1).videoLookup.prefetch, true);
    // The same video again: the same lookup (kept for it: no second one asked), no call off.
    // Another: the first called off.
    const lookups = natives(calls).filter((x) => x.videoLookup).length;
    const again = await ask(listeners, { type: "video-lookup", prefetch: true, src: "https://cdn.test/v/a.mp4", url: tab.url, at: { x: 1, y: 1 } }, from);
    assert.deepEqual(again, { lookup: { state: "pending", token: "t1" }, kept: true });
    assert.equal(natives(calls).filter((x) => x.videoLookup).length, lookups, "no second lookup of the same video");
    assert.deepEqual(cancels(), []);
    await ask(listeners, { type: "video-lookup", prefetch: true, src: "https://cdn.test/v/b.mp4", url: tab.url, at: { x: 1, y: 1 } }, from);
    assert.deepEqual(cancels(), ["t1"], "the one before, for another video");
    // Called off: not kept (asked again, it is a new lookup).
    await ask(listeners, { type: "video-lookup", src: "https://cdn.test/v/a.mp4", url: tab.url, at: { x: 1, y: 1 } }, from);
    assert.equal(natives(calls).filter((x) => x.videoLookup).length, lookups + 2);
    // A fragment of the same page: kept; another page: called off.
    listeners.tabUpdated(5, { url: "https://news.test/story#comments" }, tab);
    await settle();
    assert.deepEqual(cancels(), ["t1"]);
    listeners.tabUpdated(5, { url: "https://news.test/other" }, tab);
    await settle();
    assert.deepEqual(cancels(), ["t1", "t2"]);
    // The tab closed.
    await ask(listeners, { type: "video-lookup", prefetch: true, src: "https://cdn.test/v/c.mp4", url: tab.url, at: { x: 1, y: 1 } }, from);
    listeners.tabRemoved(5);
    await settle();
    assert.deepEqual(cancels(), ["t1", "t2", "t4"]);
    // A click follows it: the click's.
    await ask(listeners, { type: "video-lookup", prefetch: true, src: "https://cdn.test/v/d.mp4", url: tab.url, at: { x: 1, y: 1 } }, from);
    await ask(listeners, { type: "video-poll", token: "t5" }, from);
    listeners.tabUpdated(5, { url: "https://news.test/other" }, tab);
    await settle();
    assert.deepEqual(cancels(), ["t1", "t2", "t4"], "never the click's");
    // Over (the app forgot it): not kept; picked from: not kept either (the app forgets it then).
    const d = await ask(listeners, { type: "video-lookup", src: "https://cdn.test/v/d.mp4", url: tab.url, at: { x: 1, y: 1 } }, from);
    assert.equal(d.lookup.token, "t6", "a lookup that ended is looked up anew");
    assert.equal((await ask(listeners, { type: "video-lookup", src: "https://cdn.test/v/d.mp4", url: tab.url, at: { x: 1, y: 1 } }, from)).kept, true);
    await ask(listeners, { type: "video-pick", token: "t6", choice: 0 }, from);
    assert.equal((await ask(listeners, { type: "video-lookup", src: "https://cdn.test/v/d.mp4", url: tab.url, at: { x: 1, y: 1 } }, from)).lookup.token, "t7");
    // video.js calls one off: the token alone goes.
    assert.deepEqual(await ask(listeners, { type: "video-cancel", token: "t9" }, from), { ok: true });
    assert.deepEqual(natives(calls).filter((x) => x.videoCancel).at(-1), { videoCancel: { token: "t9" }, userAgent: "UA", brands: natives(calls).at(-1).brands, v: "0.2.5" });
    const sent = natives(calls).length;
    await ask(listeners, { type: "video-cancel", token: { x: 1 } }, from);
    assert.equal(natives(calls).length, sent, "no token: nothing sent");
    // A private window: never asked ahead.
    const priv = { id: "ours", url: tab.url, frameId: 0, tab: { ...tab, id: 6, incognito: true } };
    assert.deepEqual(await ask(listeners, { type: "video-lookup", prefetch: true, src: "https://cdn.test/v/a.mp4", url: tab.url }, priv), { skipped: true });
    assert.equal(natives(calls).length, sent);
  }
  ok("video button: qualities looked up by the app, picked in the page; else the window, as before");
}
