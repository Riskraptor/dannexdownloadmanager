// The quality menu's rows as IDM's read (the video's title, then what the file is: "MP4 file,
// quality 1080p"), and the title a video is named after on any site: never "(3) Facebook", a bare
// number or a stream's word when a real title is known, an embedded player's video named after
// the page it is on; a row of the page's own list picked by its key.
import assert from "node:assert/strict";
import { videoSource, fakeApi, load, natives, settle, ok } from "./harness.mjs";

const source = videoSource();
// A plain function of video.js's parts, by its braces.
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
const bare = (s) => String(s).replace(/[⁦⁩]/g, "");
// The locale's texts, $1… filled in, as the page's `t` does.
const t = (key, ...subs) => {
  const en = {
    video_kind_quality: "$1 file, quality $2",
    video_kind_audio: "$1 file, original audio",
    video_kind_vbr: "$1 file, variable bitrate",
    video_kind_rate: "$1 file, $2 kbps",
    video_kind_file: "$1 file",
    video_kind_length: "$1 file, $2",
    video_length_hm: "$1 h $2 min",
    video_length_ms: "$1 min $2 sec",
    video_length_s: "$1 sec",
  }[key];
  assert.ok(en, key);
  return en.replace(/\$(\d)/g, (_, n) => subs[n - 1]);
};

// A row's kind and the video's length.
{
  const lengthText = new Function(`${fn("lengthText")}\nreturn lengthText;`)();
  assert.equal(lengthText(2557, t), "42 min 37 sec");
  assert.equal(lengthText(3725, t), "1 h 02 min");
  assert.equal(lengthText(59.6, t), "1 min 00 sec");
  assert.equal(lengthText(9, t), "9 sec");
  for (const none of [0, -1, NaN, "x", undefined]) assert.equal(lengthText(none, t), "");
  const rowKind = new Function(`${fn("rowKind")}\nreturn rowKind;`)();
  const kind = (row, length) => {
    const k = rowKind(row, t, length);
    return k === null ? null : bare(k);
  };
  assert.equal(kind({ key: "v1080", label: "1080p MP4", ext: "mp4" }), "MP4 file, quality 1080p");
  assert.equal(kind({ key: "v2160", label: "2160p 60fps WEBM", ext: "webm" }), "WEBM file, quality 2160p60", "a frame rate over 30 after it");
  assert.equal(kind({ key: "v720", label: "720p 30fps MP4", ext: "mp4" }), "MP4 file, quality 720p");
  assert.equal(kind({ key: "v1920", label: "\u20661080p 60fps MP4\u2069", ext: "mp4" }), "MP4 file, quality 1080p60", "an upright video: as its row is called, not its height");
  assert.equal(kind({ key: "audio", label: "Audio only, original M4A", ext: "m4a" }), "M4A file, original audio");
  assert.equal(kind({ key: "mp3-0", label: "Audio only MP3 VBR", ext: "mp3" }), "MP3 file, variable bitrate");
  assert.equal(kind({ key: "mp3-320", label: "Audio only MP3 320 kbps", ext: "mp3" }), "MP3 file, 320 kbps");
  assert.equal(kind({ key: "opus", label: "Audio only OPUS", ext: "opus" }, "42 min 37 sec"), "OPUS file", "a conversion: its type alone");
  // The player's own files: by their height, else their type and the length.
  assert.equal(kind({ key: "file-0", label: "1024p MP4", ext: "mp4", height: 1024, audio: false }), "MP4 file, quality 1024p");
  assert.equal(kind({ key: "file-1", label: "Audio only, original M4A", ext: "m4a", audio: true }), "M4A file, original audio");
  assert.equal(kind({ key: "file-2", label: "MP4", ext: "mp4", audio: false }, "3 min 05 sec"), "MP4 file, 3 min 05 sec");
  // A stream offered in one quality (the app's own row, keyed by its place): its type and length.
  assert.equal(kind({ key: "#0", label: "⁦TS⁩", ext: "ts" }, "42 min 37 sec"), "TS file, 42 min 37 sec");
  assert.equal(kind({ key: "#0", label: "⁦TS⁩", ext: "ts" }), "TS file");
  // Anything else: the row's own text.
  assert.equal(kind({ key: "#3", label: "Something else", ext: "mp4" }), null);
  assert.equal(kind(null), null);
  assert.equal(kind({ key: "v1080", label: "<b>", ext: "<img>" }), "IMG file, quality 1080p", "the type: letters and digits only");
  ok("the menu's rows: the file's type and its quality, the sound's, a stream's length");
}

// Which title names a video, in the page (video/qualities.js) and in the background (lookup.js):
// the same rule, as the app's naming::says_nothing.
{
  const titleSays = new Function(`const STREAM_WORDS = new Set(${JSON.stringify("videoplayback playback master index playlist manifest chunklist media video audio stream live file download output default source embed player watch play hls dash untitled unknown blob".split(" "))});\n${fn("titleSays")}\nreturn titleSays;`)();
  const { api } = fakeApi({ firefox: true });
  const g = load(api, true);
  const fb = "www.facebook.com";
  const nothing = ["", "  ", "1459196862990387", "1459196862990387.mp4", "1459196862990387_n", "video_1459196862990387", "videoplayback", "master", "index.m3u8", "playlist", "chunklist_b2000000", "a9f3c2e1b7d4e5f6a9f3c2e1", "Facebook", "(3) Facebook", "Facebook | Facebook Watch", "untitled", "--"];
  const something = ["Sunset over the lake", "(3) Sunset over the lake | Facebook", "Episode 12", "Big Buck Bunny 60fps 4K", "2026 Highlights", "Master of Puppets", "Video by Jane Doe", "Jeje", "Daft Punk - One More Time", "Ngoma ya Kale", "Тихий вечер", "夜の街"];
  for (const s of nothing) {
    assert.equal(titleSays(s, fb), false, `page: ${s}`);
    assert.equal(g.titleSays(s, fb), false, `background: ${s}`);
  }
  for (const s of something) {
    assert.equal(titleSays(s, fb), true, `page: ${s}`);
    assert.equal(g.titleSays(s, fb), true, `background: ${s}`);
  }
  // The page's own and the background's are the same function.
  const same = (s, words) => s.replace(words, "W").replace(/\s+/g, " ");
  assert.equal(same(fn("titleSays"), /STREAM_WORDS/g), same(String(g.titleSays), /TITLE_STREAM_WORDS/g));
  const bestTitle = new Function("titleSays", `${fn("bestTitle")}\nreturn bestTitle;`)(titleSays);
  assert.equal(bestTitle(["1459196862990387", "(3) Facebook", "(3) Sunset over the lake | Facebook"], fb), "Sunset over the lake | Facebook", "the first that names it, its count off");
  assert.equal(bestTitle(["", "(3) Facebook"], fb), "Facebook", "none names it: the first there is (the app's rule decides)");
  assert.equal(bestTitle([undefined, null, ""], fb), "");
  ok("a title names a video: never only the site's name, a bare number or a stream's word");
}

// An embedded player in a frame of another site (a show's page embedding a video host's
// player): named after the page it is on: its title, else its og:title, its heading, the tab's
// title; the first that names the video. A player on its own page: its own title.
{
  const { api } = fakeApi({ firefox: true });
  const g = load(api, true);
  const exec = api.scripting.executeScript;
  let top = { titles: [] };
  const asked = [];
  api.scripting.executeScript = async (q) => {
    if (q.func && q.func.name === "pageTitleHere") {
      asked.push(q.target);
      return [{ frameId: 0, result: top }];
    }
    return exec(q);
  };
  const framed = (title) => ({ id: "ours", url: "https://player.test/embed/1", frameId: 3, tab: { id: 6, url: "https://shows.test/show/5", title } });
  top = { titles: ["Episode 5 - The Show | Shows", "The Show, episode 5"] };
  assert.equal(await g.videoTitle({ title: "player.test" }, framed("Episode 5 - The Show | Shows")), "Episode 5 - The Show | Shows");
  assert.deepEqual(JSON.parse(JSON.stringify(asked.at(-1))), { tabId: 6, frameIds: [0] }, "the top page, read there");
  top = { titles: ["Shows", "Episode 5 - The Show"] };
  assert.equal(await g.videoTitle({ title: "" }, framed("")), "Episode 5 - The Show", "a title that is only the site's: the next");
  top = { titles: [] };
  assert.equal(await g.videoTitle({ title: "Embedded clip" }, framed("(2) Episode 6 - The Show")), "Episode 6 - The Show", "the tab's own title, its count off");
  // The page can't be read (an error page, a store's page): the tab's, else the player's own.
  api.scripting.executeScript = async () => {
    throw new Error("no access");
  };
  assert.equal(await g.videoTitle({ title: "Embedded clip" }, framed("")), "Embedded clip");
  // A player in a frame of the same site, or on its own page: its own title, nothing read.
  api.scripting.executeScript = async () => assert.fail("nothing read");
  assert.equal(await g.videoTitle({ title: "Own" }, { id: "ours", url: "https://shows.test/frame", frameId: 2, tab: { id: 6, url: "https://shows.test/show/5" } }), "Own");
  assert.equal(await g.videoTitle({ title: "  Top   page  " }, { id: "ours", url: "https://shows.test/show/5", frameId: 0, tab: { id: 6, url: "https://shows.test/show/5" } }), "Top page");
  // pageTitleHere, in a page: its titles, best first.
  const doc = { title: " (3)  Facebook ", querySelector: (q) => (q === 'meta[property="og:title"]' ? { content: "Sunset over the lake" } : q === "h1" ? { textContent: " Sunset " } : null) };
  const pageTitleHere = new Function("document", `return (${g.pageTitleHere.toString()})();`);
  assert.deepEqual(JSON.parse(JSON.stringify(pageTitleHere(doc))), { titles: ["(3) Facebook", "Sunset over the lake", "Sunset"] });
  ok("an embedded player's video named after the page it is on");
}

// A row of the page's own list picked before the app listed its own: by its key, to an app that
// takes one (`early`), forgetting the kept lookup; anything not shaped like the app's keys never
// goes.
{
  const { api, calls, listeners } = fakeApi({ firefox: true, rules: { videoLookup: true }, lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1", early: true } }) });
  load(api, true);
  await settle();
  const ask = (m, sender) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  const from = { id: "ours", url: "https://news.test/story", frameId: 0, tab: { id: 5, url: "https://news.test/story", incognito: false, cookieStoreId: "firefox-container-2" } };
  const r = await ask({ type: "video-lookup", src: "https://cdn.test/v/a.mp4", url: from.url, at: { x: 1, y: 1 } }, from);
  assert.equal(r.lookup.early, true, "the app's word goes to the page");
  await ask({ type: "video-pick", token: "t1", want: "v1080" }, from);
  const sent = natives(calls).filter((m) => m.videoPick);
  assert.deepEqual(sent.at(-1).videoPick, { token: "t1", choice: 0, want: "v1080", storeId: "firefox-container-2" });
  // Forgotten: the same video again is a new lookup.
  const before = natives(calls).filter((m) => m.videoLookup).length;
  await ask({ type: "video-lookup", src: "https://cdn.test/v/a.mp4", url: from.url, at: { x: 1, y: 1 } }, from);
  assert.equal(natives(calls).filter((m) => m.videoLookup).length, before + 1);
  for (const want of ["v1080; x", "", "a".repeat(25), 7, { k: 1 }]) {
    const n = natives(calls).filter((m) => m.videoPick).length;
    await ask({ type: "video-pick", token: "t1", want }, from);
    assert.equal(natives(calls).filter((m) => m.videoPick).length, n, `refused: ${JSON.stringify(want)}`);
  }
  ok("a row of the page's own list picked by its key");
}
