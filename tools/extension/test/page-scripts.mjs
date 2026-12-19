// Another DDM's file types, Safari (no downloads API: page.js), the right-click media items,
// pageMedia, the extension's own pages.
import { readFileSync } from "node:fs";
import vm from "node:vm";
import assert from "node:assert/strict";
import { code, fakeApi, load, settle, natives, notices, ok } from "./harness.mjs";
import { H, res } from "./helpers.mjs";

// Another DDM (#157): the file types caught for it are the app's defaults, and every message
// the pairing can end with is there.
{
  const capture = readFileSync(new URL("../../../crates/ipc/src/capture.rs", import.meta.url), "utf8");
  const app = /pub const DEFAULT_AUTO_TYPES: &str = "([^"]+)"/.exec(capture)[1];
  const ours = /const DEFAULT_TYPES =\s*"([^"]+)"/.exec(code)[1];
  assert.equal(ours, app, "DEFAULT_TYPES is the app's DEFAULT_AUTO_TYPES");
  const english = JSON.parse(readFileSync(new URL("../../../extension/_locales/en/messages.json", import.meta.url), "utf8"));
  for (const why of ["address", "unreachable", "wrong_code", "no_code", "too_soon", "failed", "device_name"]) {
    assert.ok(english[`remote_${why}`], `remote_${why}`);
  }
  assert.ok(english.status_remote, "status_remote");
  ok("another DDM: the app's file types, every pairing message");
}
// Safari has no downloads API: the extension still starts, and a link page.js holds (a file type
// Options lists) is offered to the app as a browser's download is; the app taking it is told to
// page.js, which lets the click go on when it isn't.
{
  const { api, calls, listeners } = fakeApi({ firefox: true, safari: true });
  load(api, true);
  const send = (m, sender) => new Promise((r) => listeners.message(m, sender, (v) => r(JSON.parse(JSON.stringify(v)))));
  const sender = { id: "ours", frameId: 0, url: "https://page.test/", tab: { id: 3, url: "https://page.test/dl", incognito: false } };
  assert.deepEqual(await send({ type: "link", url: "https://x.test/files/a.zip" }, sender), { taken: true });
  const m = natives(calls)[0];
  assert.deepEqual([m.url, m.filename, m.referrer, m.cookies], ["https://x.test/files/a.zip", "a.zip", "https://page.test/dl", "sid=1"]);
  assert.ok(!("explicit" in m), "Options' rules apply, as for the browser's own downloads");
  // Not a listed type: the click goes on, and DDM's log hears why.
  calls.length = 0;
  assert.deepEqual(await send({ type: "link", url: "https://x.test/page.html" }, sender), { taken: false });
  await settle();
  assert.deepEqual(natives(calls), []);
  assert.deepEqual(notices(calls), [{ why: "file-type", name: "page.html", site: "x.test" }]);
  // A `download` name (page.js sends it) decides the type and names the file.
  calls.length = 0;
  assert.deepEqual(await send({ type: "link", url: "https://x.test/dl?id=4", name: "b.iso" }, sender), { taken: true });
  assert.equal(natives(calls)[0].filename, "b.iso");
  // An address's own name reaches the app readable, not percent-encoded.
  calls.length = 0;
  assert.deepEqual(await send({ type: "link", url: "https://x.test/f/My%20Report.zip?x=1" }, sender), { taken: true });
  assert.equal(natives(calls)[0].filename, "My Report.zip");
  calls.length = 0;
  assert.deepEqual(await send({ type: "link", url: "https://x.test/f/Report%2Ezip" }, sender), { taken: true });
  assert.equal(natives(calls)[0].filename, "Report.zip", "its type too");
  calls.length = 0;
  assert.deepEqual(await send({ type: "link", url: "https://x.test/f/bad%ZZ.zip" }, sender), { taken: true });
  assert.equal(natives(calls)[0].filename, "bad%ZZ.zip", "not percent-encoding: left as it is");
  // page.js's "rules" at a page's start: fresh ones aren't asked for again.
  calls.length = 0;
  assert.deepEqual(await send({ type: "rules" }, sender), { ok: true });
  await settle();
  assert.deepEqual(natives(calls), []);
  // A PDF is the browser's own to open unless Options say to take such files too.
  const closed = fakeApi({ firefox: true, safari: true, rules: { opened: false } });
  load(closed.api, true);
  const closedAsk = (m) => new Promise((r) => closed.listeners.message(m, sender, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await closedAsk({ type: "link", url: "https://x.test/d.pdf" }, sender), { taken: false });
  assert.deepEqual(await closedAsk({ type: "link", url: "https://x.test/d.zip" }, sender), { taken: true });
  // The app says no: the click goes on.
  const refused = fakeApi({ firefox: true, safari: true, reply: { ok: false } });
  load(refused.api, true);
  const ask = (m, sender) => new Promise((r) => refused.listeners.message(m, sender, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await ask({ type: "link", url: "https://x.test/b.iso" }, sender), { taken: false });
  // Alt held: the browser's own (page.js sends `bypass`).
  await ask({ type: "bypass", url: "https://x.test/c.zip" }, sender);
  assert.deepEqual(await ask({ type: "link", url: "https://x.test/c.zip" }, sender), { taken: false });
  ok("Safari: no downloads API; a held link is offered to the app, else the click goes on");
}

// page.js, in a page: Safari holds a plain click on a link to a listed file type, tells the app,
// and (when it isn't taken) clicks again; Alt and other types are never held.
{
  const pageCode = readFileSync(new URL("../../../extension/page.js", import.meta.url), "utf8");
  const run = async ({ safari, taken, types = "ZIP ISO R0*", capture = true }) => {
    const sent = [];
    const handlers = {};
    class Element {
      constructor(href, attrs = {}) {
        Object.assign(this, { href, attrs });
        this.clicks = 0;
      }
      closest() {
        return this;
      }
      getAttribute(n) {
        return this.attrs[n] || "";
      }
      click() {
        this.dispatchEvent(new MouseEvent("click", {}));
      }
      dispatchEvent(ev) {
        this.clicks++;
        this.again = ev;
        handlers.click({ type: "click", button: 0, isTrusted: false, target: this, preventDefault() {} });
      }
    }
    class MouseEvent {
      constructor(type, init) {
        Object.assign(this, { type }, init);
      }
    }
    const stored = { rules: { types, capture } };
    const api = {
      runtime: {
        id: "ours",
        getManifest: () => (safari ? { browser_specific_settings: { safari: {} } } : {}),
        sendMessage: async (m) => (sent.push(JSON.parse(JSON.stringify(m))), m.type === "link" ? { taken } : { ok: true }),
      },
      storage: { local: { get: async () => stored }, onChanged: { addListener() {}, removeListener() {} } },
    };
    vm.runInNewContext(pageCode, {
      browser: api,
      Element,
      MouseEvent,
      URL,
      Promise,
      addEventListener: (n, f) => (handlers[n] = f),
      removeEventListener() {},
    });
    await settle();
    const click = (href, extra = {}, attrs) => {
      const a = new Element(href, attrs);
      const e = { type: "click", button: 0, isTrusted: true, altKey: false, target: a, defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() {}, ...extra };
      handlers.click(e);
      return { a, e };
    };
    return { click, sent, settle };
  };
  let t = await run({ safari: true, taken: true });
  let { a, e } = t.click("https://x.test/f/a.zip");
  await t.settle();
  assert.ok(e.defaultPrevented && a.clicks === 0);
  // At the page's start it has the rules refreshed when old (Safari's background sees no downloads).
  assert.deepEqual(t.sent, [{ type: "rules" }, { type: "link", url: "https://x.test/f/a.zip" }]);
  // R0* is a wildcard; the type is the last name's, the query is not part of it.
  ({ e } = t.click("https://x.test/f/a.r07?x=1.html"));
  assert.ok(e.defaultPrevented);
  ({ e } = t.click("https://x.test/f/page.html"));
  assert.ok(!e.defaultPrevented, "not a listed type");
  // An address written in percent-encoding names the same file.
  ({ e } = t.click("https://x.test/f/Report%2Ezip"));
  assert.ok(e.defaultPrevented, "the type is the decoded name's");
  ({ e } = t.click("https://x.test/f/bad%ZZ.zip"));
  assert.ok(e.defaultPrevented, "one that doesn't decode is read as written");
  ({ a } = t.click("https://x.test/f/a.zip", { altKey: true }));
  assert.deepEqual(t.sent.at(-1), { type: "bypass", url: "https://x.test/f/a.zip" });
  await t.settle();
  assert.ok(a.clicks === 1 && t.sent.at(-1).type === "bypass", "Alt: the browser's, clicked again as a plain link and not held");
  ({ e } = t.click("https://x.test/dl?id=4", {}, { download: "b.iso" }));
  assert.ok(e.defaultPrevented, "a download attribute names the type");
  assert.deepEqual(t.sent.at(-1), { type: "link", url: "https://x.test/dl?id=4", name: "b.iso" }, "and is sent with it");
  ({ e } = t.click("https://x.test/f/a.zip", { button: 1 }));
  assert.ok(!e.defaultPrevented, "only the primary button");
  // The app doesn't take it: the same link is clicked again, untrusted, and let through.
  t = await run({ safari: true, taken: false });
  ({ a, e } = t.click("https://x.test/f/a.zip"));
  await t.settle();
  assert.ok(e.defaultPrevented && a.clicks === 1, "clicked again");
  // Cmd held (a new tab): the click let through holds it too.
  ({ a } = t.click("https://x.test/f/a.zip", { metaKey: true, shiftKey: false, ctrlKey: false }));
  await t.settle();
  assert.ok(a.clicks === 1 && a.again.metaKey === true && a.again.bubbles, "Cmd kept");
  assert.equal(t.sent.filter((m) => m.type === "link").length, 2, "the clicks let through are not held");
  // Capture off in Options, or another browser: nothing held.
  t = await run({ safari: true, taken: true, capture: false });
  assert.ok(!t.click("https://x.test/f/a.zip").e.defaultPrevented);
  t = await run({ safari: false, taken: true });
  assert.ok(!t.click("https://x.test/f/a.zip").e.defaultPrevented, "Chrome and Firefox take it from the downloads API");
  ok("Safari: page.js holds a click on a listed file type, never Alt or other types");
}

// Right-click on a page: all its pictures, or all its videos and sounds (with the files its players
// played), to DDM's Link grabber, as "Download all links" sends a page's links.
{
  const tab = { id: 9, url: "https://gallery.test/p", incognito: false };
  const { api, calls, listeners } = fakeApi({ firefox: false, pageMediaResult: ["https://img.test/1.jpg", "https://img.test/2.png"] });
  load(api, false);
  await listeners.menu({ menuItemId: "mdm-images", pageUrl: "https://gallery.test/p", frameId: 0 }, tab);
  await settle();
  assert.deepEqual(calls.filter((c) => c[0] === "pageMedia").map((c) => c[1]), [["images"]]);
  let m = natives(calls).at(-1);
  assert.deepEqual([m.links, m.referrer, m.cookies], [["https://img.test/1.jpg", "https://img.test/2.png"], "https://gallery.test/p", "sid=1"]);
  // Videos and sounds: the page's, then the files its players played without naming them in the
  // page; a stream's manifest is no file (not sent).
  const media = fakeApi({ firefox: false, pageMediaResult: ["https://v.test/clip.webm", "https://files.test/movie.mp4"] });
  load(media.api, false);
  media.listeners.responseStarted(res("https://files.test/movie.mp4", "media", H("video/mp4")));
  media.listeners.responseStarted(res("https://files.test/song.mp3", "media", H("audio/mpeg")));
  media.listeners.responseStarted(res("https://live.test/s/master.m3u8", "xmlhttprequest", H("application/vnd.apple.mpegurl")));
  await media.listeners.menu({ menuItemId: "mdm-media", pageUrl: "https://gallery.test/p", frameId: 0 }, tab);
  await settle();
  assert.deepEqual(media.calls.filter((c) => c[0] === "pageMedia").map((c) => c[1]), [["media"]]);
  m = natives(media.calls).at(-1);
  assert.deepEqual(m.links, ["https://v.test/clip.webm", "https://files.test/movie.mp4", "https://files.test/song.mp3"], "each once, no manifest; nothing known of them: the page's order");
  // #main: a page with adverts, a trailer and the film (played from a file the page doesn't name,
  // its length not known). The film first (its 1.5 GB as long as they would play), the rest in the
  // page's order, a short or muted looping clip last; its songs keep their order (only a video is
  // moved up).
  const film = fakeApi({
    firefox: false,
    pageMediaResult: {
      links: ["https://ads.test/spot.mp4", "https://v.test/trailer.mp4", "https://v.test/a.mp3", "https://v.test/b.mp3", "https://v.test/loop.webm"],
      facts: [{ seconds: 30, clip: false }, { seconds: 150, clip: false }, { seconds: 200, clip: false }, null, { seconds: 0, clip: true }],
    },
  });
  load(film.api, false);
  film.listeners.responseStarted(res("https://cdn.test/film.mp4", "media", H("video/mp4", { "Content-Range": "bytes 0-1023/1500000000" }), { statusCode: 206 }));
  film.listeners.responseStarted(res("https://ads.test/mid.mp4", "media", H("video/mp4", { "Content-Range": "bytes 0-1023/4000000" }), { statusCode: 206 }));
  await film.listeners.menu({ menuItemId: "mdm-media", pageUrl: "https://films.test/watch/1", frameId: 0 }, tab);
  await settle();
  assert.deepEqual(
    natives(film.calls).at(-1).links,
    ["https://cdn.test/film.mp4", "https://v.test/trailer.mp4", "https://v.test/a.mp3", "https://v.test/b.mp3", "https://ads.test/mid.mp4", "https://ads.test/spot.mp4", "https://v.test/loop.webm"],
    "the film, then the page's order, its clips last",
  );
  // The rule alone: the longer of two whose lengths are known, though smaller; a size as long as
  // it would play at 4 Mbit/s (3 GB: 6,000 s); a clip last however large; equals in their order.
  const rule = load(film.api, false);
  const order = (list, facts) => JSON.parse(JSON.stringify(rule.mainOrder(list, facts)));
  assert.deepEqual(order(["a", "b", "c", "d"], [{ seconds: 600, size: 9e8 }, { seconds: 5400, size: 7e8 }, { size: 3e9 }, { seconds: 20, size: 5e9 }]), ["c", "b", "a", "d"]);
  assert.deepEqual(order(["a", "b", "c"], [{ clip: true, seconds: 900 }, {}, null]), ["b", "c", "a"], "a muted loop last, whatever its length; nothing known: as loaded");
  assert.deepEqual(order(["a", "b"], [{ seconds: 59.9 }, { seconds: 60 }]), ["b", "a"], "a clip: under a minute");
  ok("#main: Download all videos and audio lists the page's main video first, its clips last");
  // Nothing found: nothing sent.
  const none = fakeApi({ firefox: false, pageMediaResult: [] });
  load(none.api, false);
  await none.listeners.menu({ menuItemId: "mdm-images", pageUrl: "https://gallery.test/p", frameId: 0 }, tab);
  await settle();
  assert.deepEqual(natives(none.calls), []);
  ok("right-click: all images, all videos and sounds (with the files its players played) to the Link grabber");
}

// pageMedia, in a page: a picture at the largest size its srcset offers, the address a lazy page
// keeps, links to such files; a player's file, its sources; never data:, blob: or the page itself.
{
  const { api } = fakeApi({ firefox: false });
  const ctx = load(api, false);
  const el = (tag, attrs = {}, props = {}, parent = "") => ({ tag, attrs, parent, getAttribute: (n) => attrs[n] ?? null, ...props });
  // querySelectorAll for the selectors pageMedia uses: `tag`, `parent tag`, `tag[attr]`.
  const page = (els) => ({
    baseURI: "https://gallery.test/p/",
    querySelectorAll: (sel) =>
      els.filter((e) =>
        sel.split(",").some((part) => {
          const [, parent, tag, attr] = /^(?:(\w+) )?(\w+)(?:\[(\w+)\])?$/.exec(part.trim());
          return e.tag === tag && (!attr || e.attrs[attr] != null) && (!parent || e.parent === parent);
        }),
      ),
  });
  ctx.document = page([
    el("img", { srcset: "small.jpg 400w, big.jpg 1600w, mid.jpg 800w", src: "small.jpg" }, { currentSrc: "https://gallery.test/p/mid.jpg", src: "https://gallery.test/p/small.jpg" }),
    el("img", { src: "data:image/gif;base64,R0l", "data-src": "/lazy/real.webp" }, { currentSrc: "data:image/gif;base64,R0l", src: "data:image/gif;base64,R0l" }),
    el("img", { src: "https://cdn.test/a.png" }, { currentSrc: "https://cdn.test/a.png", src: "https://cdn.test/a.png" }),
    el("img", { src: "blob:https://gallery.test/1" }, { currentSrc: "blob:https://gallery.test/1", src: "blob:https://gallery.test/1" }),
    el("source", { srcset: "https://cdn.test/hero.avif 1x, https://cdn.test/hero@2x.avif 2x" }, {}, "picture"),
    el("a", { href: "x" }, { href: "https://cdn.test/full/photo.JPG?size=orig" }),
    el("a", { href: "x" }, { href: "https://gallery.test/page.html" }),
    el("a", { href: "x" }, { href: "https://cdn.test/a.png" }),
  ]);
  assert.deepEqual(JSON.parse(JSON.stringify(ctx.pageMedia("images"))), [
    "https://gallery.test/p/big.jpg",
    "https://gallery.test/lazy/real.webp",
    "https://cdn.test/a.png",
    "https://cdn.test/hero@2x.avif",
    "https://cdn.test/full/photo.JPG?size=orig",
  ]);
  // A muted picture looping with no controls (a preview); a film whose length its player knows,
  // played from one of its sources.
  const film = { duration: 5400, muted: false, loop: false, controls: true };
  ctx.document = page([
    el("video", { src: "https://v.test/clip.mp4" }, { currentSrc: "https://v.test/clip.mp4", src: "https://v.test/clip.mp4", duration: 12, muted: true, loop: true, controls: false }),
    el("video", {}, { currentSrc: "blob:https://v.test/9", src: "" }),
    el("source", { src: "alt.webm" }, { src: "https://v.test/alt.webm", closest: () => film }, "video"),
    el("audio", {}, { currentSrc: "", src: "", duration: NaN }),
    el("a", { href: "x" }, { href: "https://v.test/song.mp3" }),
    el("a", { href: "x" }, { href: "https://v.test/doc.pdf" }),
    el("a", { href: "x" }, { href: "https://v.test/pic.jpg" }),
  ]);
  assert.deepEqual(JSON.parse(JSON.stringify(ctx.pageMedia("media"))), {
    links: ["https://v.test/clip.mp4", "https://v.test/alt.webm", "https://v.test/song.mp3"],
    facts: [{ seconds: 12, clip: true }, { seconds: 5400, clip: false }, null],
  });
  ok("pageMedia: largest pictures, lazy ones, links to files; players' files, each with its player's length and whether it loops muted; nothing else");
}

// The extension's pages (the options page, the status page): only two, no credit footer (the
// owner's choice: the copyright and the credit are in DDM's About), the footer's two quiet links
// (Help, Support DDM: the GitHub Sponsors page in a new tab, no badge or nag), their texts in English, no
// markup written from data, nothing loaded from outside (no remote code: MV3), only their own
// scripts, Comet's colours by day and by night, no side stripes; nothing of the Downloads and
// links window, Open DDM, media names or the keys hint left.
{
  const read = (f) => readFileSync(new URL(`../../../extension/${f}`, import.meta.url), "utf8");
  const scripts = ["pages.js", "options.js", "install.js", "links.js"].map(read).join("\n");
  const pages = ["options.html", "install.html"];
  const html = pages.map(read).join("\n");
  const css = read("pages.css");
  const en = JSON.parse(read("_locales/en/messages.json"));
  assert.throws(() => read("popup.css"), /ENOENT/, "popup.css is gone");
  // The toolbar button's panel is gone (its click is the switch, as other download managers'
  // buttons are): no page, no script, no styles of its own.
  for (const f of ["popup.html", "popup.js"]) assert.throws(() => read(f), /ENOENT/, `${f} is gone`);
  assert.ok(!/body\.popup|\.popup /.test(css), "no panel styles");
  for (const page of pages) {
    assert.ok(!/id="credit"|popup_credit/.test(read(page)), `${page}: no credit link`);
    const footer = /<footer>([\s\S]*?)<\/footer>/.exec(read(page))[1];
    assert.deepEqual([...footer.matchAll(/<a id="(\w+)"[^>]*data-i18n="(\w+)"[^>]*target="_blank" rel="noopener"><\/a>/g)].map((m) => [m[1], m[2]]), [["help", "popup_help"], ["support", "page_support"]], `${page}: the footer has Help and Support DDM, each in a new tab`);
    assert.ok(/<span id="version"><\/span>/.test(footer), `${page}: and the version`);
    assert.ok(new RegExp(`<script src="${page.replace(".html", ".js")}"`).test(read(page)) && /\$\("support"\)\.href = SUPPORT;/.test(read(page.replace(".html", ".js"))), `${page}: its script points Support DDM at the page`);
    assert.ok(!/popup\.css/.test(read(page)), `${page}: its own styles only`);
    // pages.js first: the page's own script uses what it shares.
    const srcs = [...read(page).matchAll(/<script src="([^"]+)"/g)].map((m) => m[1]);
    assert.equal(srcs[0], "pages.js", page);
    assert.ok(srcs.every((s) => /^[\w-]+\.js$/.test(s)), `${page}: its own scripts only`);
  }
  assert.ok(!/UPSTREAM|misterdownloadmanager|popup_credit/.test(scripts), "no credit link in the scripts");
  for (const key of ["popup_credit", "popup_credit_title", "popup_open", "toolbar_open", "toolbar_panel", "toolbar_options", "toolbar_status", "popup_media_title_name", "options_media_note", "popup_alt", "popup_keys_prevent", "popup_keys_force", "popup_media", "popup_downloads", "status_connected", "status_connected_version", "status_active", "page_turn_off", "popup_status", "popup_options", "popup_fix", "popup_video", "popup_all", "popup_no_links", "popup_drm"]) {
    assert.equal(en[key], undefined, `${key} is gone`);
  }
  assert.ok(!/open-app|open-panel|keys-hint|media-title-name|"downloads"|add-url/.test(scripts + html), "nothing of the old window, Open DDM, media names or the keys hint");
  assert.ok(read("pages.js").includes('const SUPPORT = "https://github.com/sponsors/Riskraptor";'), "Support DDM: the owner's GitHub Sponsors page");
  assert.equal(en.page_support.message, "Support DDM");
  assert.equal((scripts + html).match(/github\.com\/sponsors/gi).length, 1, "one link, nowhere else: no badge or nag");
  assert.ok(!/innerHTML|insertAdjacentHTML|outerHTML|eval\(|new Function/.test(scripts), "built as text, no code from data");
  assert.ok(!/\bfetch\(|XMLHttpRequest/.test(scripts), "the pages fetch nothing (links only)");
  assert.ok(!/https?:\/\/(?!www\.w3\.org\/2000\/svg)/.test(css) && !/<(?:link|script)[^>]+https?:/.test(html), "nothing from outside");
  assert.ok(!/\b(left|right)\s*:|margin-(left|right)|padding-(left|right)|text-align:\s*(left|right)|border-(left|right)/.test(css), "only logical sides (right to left)");
  assert.ok(/prefers-color-scheme: dark/.test(css), "dark");
  for (const colour of ["#1e2a66", "#070a1e", "#fff7e6", "#ffb23e", "#ff6a45", "#b43a8c"]) assert.ok(css.toLowerCase().includes(colour), `Comet's ${colour}`);
  assert.ok(!/border-inline-(start|end)\s*:\s*[2-9]px|border-(top|bottom|block-start|block-end)\s*:\s*[2-9]px solid/.test(css), "no thick side stripe on a card");
  ok("the extension's pages: two, Help in the footer, their texts, no markup from data, nothing from outside, logical sides, Comet day and night");
}
