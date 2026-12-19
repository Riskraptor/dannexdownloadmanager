// ---- Options → General: Keys..., Customize DDM menu items, Download panels -------------------
import { readFileSync } from "node:fs";
import vm from "node:vm";
import assert from "node:assert/strict";
import { videoSource, fakeApi, load, settle, natives, ok } from "./harness.mjs";
import { ownAsk, ON } from "./helpers.mjs";

// The rules carry the keys a click is held with and the right-click items to show, as Options
// offers them (anything else: none); the menu is made again only when its items change; the
// browser's window getting the focus back asks for the rules again when a few seconds old, so a
// change in Options applies at the next click. An app before them: Alt and every item, as before.
{
  const clock = { t: Date.now() };
  class FakeDate extends Date {
    static now() {
      return clock.t;
    }
  }
  const said = { keys: { prevent: "shift", force: "ctrl+alt" }, menu: ["all", "link", "later"] };
  const { api, calls, listeners, store } = fakeApi({ firefox: false, rules: said });
  load(api, false, { Date: FakeDate });
  const made = () => {
    // The page's items of the last time the menu was made (the toolbar button's own follow).
    const at = calls.map((c) => c[0]).lastIndexOf("menu-clear");
    return calls.slice(at + 1).filter((c) => c[0] === "menu-item" && !c[1].contexts.includes("action")).map((c) => c[1].id);
  };
  const rebuilt = () => calls.filter((c) => c[0] === "menu-clear").length;
  const asked = () => calls.filter((c) => c[0] === "rules").length;
  await listeners.installed({ reason: "install" });
  await settle();
  assert.deepEqual(store.rules.keys, { prevent: "shift", force: "ctrl+alt", take: "" });
  assert.deepEqual(store.rules.menu, ["link", "all"], "Options' order kept, a name it doesn't know left out");
  assert.deepEqual(made(), ["mdm-link", "mdm-all"], "made again with Options' items");
  assert.equal(store.menus, "link all | video all exclude help");
  // Options changed; the browser's window gets the focus back: asked again (once in a few
  // seconds), the menu made again with every item.
  said.menu = ["link", "selected", "all", "images", "media"];
  clock.t += 6000;
  const before = asked();
  listeners.focus(1);
  await settle();
  assert.equal(asked(), before + 1, "asked again at the focus");
  assert.deepEqual(made(), ["mdm-link", "mdm-selected", "mdm-all", "mdm-images", "mdm-media"]);
  clock.t += 1000;
  listeners.focus(2);
  listeners.focus(-1);
  await settle();
  assert.equal(asked(), before + 1, "not again within seconds, nor for no window");
  // The same items again: the menu stays as it is.
  const times = rebuilt();
  clock.t += 6000;
  listeners.focus(1);
  await settle();
  assert.equal(asked(), before + 2);
  assert.equal(rebuilt(), times, "unchanged: not made again");
  // Keys Options doesn't offer, or the same for both: none, or the browser's.
  said.keys = { prevent: "meta", force: "ctrl+alt" };
  await ownAsk(listeners, { type: "state" }, "options.html");
  assert.deepEqual(store.rules.keys, { prevent: "", force: "ctrl+alt", take: "" });
  said.keys = { prevent: "alt", force: "alt" };
  await ownAsk(listeners, { type: "state" }, "options.html");
  assert.deepEqual(store.rules.keys, { prevent: "alt", force: "", take: "" });
  // An app before them: Alt leaves a link to the browser, nothing forces one, every item.
  delete said.keys;
  delete said.menu;
  await ownAsk(listeners, { type: "state" }, "options.html");
  assert.deepEqual([store.rules.keys, store.rules.menu], [{ prevent: "alt", force: "", take: "" }, ["link", "selected", "all", "images", "media"]]);
  // A page that loads asks for them when old (15 s), not each time.
  const sender = { id: "ours", frameId: 0, url: "https://page.test/", tab: { id: 3, url: "https://page.test/" } };
  const fromPage = (m) => new Promise((r) => listeners.message(m, sender, (v) => r(JSON.parse(JSON.stringify(v)))));
  const n = asked();
  await fromPage({ type: "rules" });
  await settle();
  assert.equal(asked(), n, "fresh: not asked");
  clock.t += 16000;
  await fromPage({ type: "rules" });
  await settle();
  assert.equal(asked(), n + 1, "old: asked");
  ok("Keys... and the menu items: the rules carry them, the menu made again when they change, asked again at the window's focus");
}

// A link clicked with Options' keys to force it (page.js): DDM takes it whatever its type, with
// the page as referrer, the link's download name and its cookies, as Download with DDM does;
// only web and FTP addresses; DDM not reached: the help page's section opens.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const sender = { id: "ours", frameId: 0, url: "https://page.test/list", tab: { id: 3, url: "https://page.test/list", incognito: false } };
  const send = (l, m) => new Promise((r) => l.message(m, sender, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await send(listeners, { type: "force", url: "https://x.test/notes.html", name: "C:\\x\\notes.html" }), { ok: true });
  const m = natives(calls).at(-1);
  assert.deepEqual(
    [m.url, m.explicit, m.referrer, m.filename, m.cookies],
    ["https://x.test/notes.html", true, "https://page.test/list", "notes.html", "sid=1"],
  );
  assert.deepEqual(await send(listeners, { type: "force", url: "ftp://files.test/a.iso" }), { ok: true });
  assert.equal(natives(calls).at(-1).url, "ftp://files.test/a.iso");
  const count = natives(calls).length;
  assert.deepEqual(await send(listeners, { type: "force", url: "javascript:alert(1)" }), { ok: false });
  assert.deepEqual(await send(listeners, { type: "force", url: 7 }), { ok: false });
  assert.equal(natives(calls).length, count, "nothing sent");
  const away = fakeApi({ firefox: false, host: false });
  load(away.api, false);
  assert.equal((await send(away.listeners, { type: "force", url: "https://x.test/a.html" })).ok, false);
  await settle();
  assert.ok(away.calls.some((c) => c[0] === "openTab" && c[1].endsWith("/install.html")), "the status page");
  ok("a link clicked with the keys to force it: DDM's whatever its type, as Download with DDM");
}

// page.js goes by the keys the rules hold: exactly the keys held (the force keys stop the click
// and send the link; the prevent keys leave it to the browser), the primary button only for
// forcing, the user's own clicks only; changed in the stored rules, the next click goes by them;
// a Mac's Command is Options' Ctrl. Without rules (or an app before Keys...): Alt, as before.
{
  const pageCode = readFileSync(new URL("../../../extension/page.js", import.meta.url), "utf8");
  const run = async ({ rules, platform = "Win32" }) => {
    const sent = [];
    const handlers = {};
    let changed = null;
    const replayed = [];
    class Element {
      constructor(href, attrs = {}) {
        Object.assign(this, { href, attrs });
      }
      closest() {
        return this;
      }
      getAttribute(n) {
        return this.attrs[n] || "";
      }
      dispatchEvent(ev) {
        replayed.push({ type: ev.type, button: ev.button, shiftKey: Boolean(ev.shiftKey), altKey: Boolean(ev.altKey), ctrlKey: Boolean(ev.ctrlKey) });
        return true;
      }
    }
    class MouseEvent {
      constructor(type, init = {}) {
        Object.assign(this, { type, ...init });
      }
    }
    const api = {
      runtime: { id: "ours", getManifest: () => ({}), sendMessage: async (m) => (sent.push(JSON.parse(JSON.stringify(m))), { ok: true }) },
      storage: { local: { get: async () => ({ rules }) }, onChanged: { addListener: (f) => (changed = f), removeListener() {} } },
    };
    vm.runInNewContext(pageCode, { chrome: api, Element, MouseEvent, URL, Promise, navigator: { platform }, addEventListener: (n, f) => (handlers[n] = f), removeEventListener() {} });
    await settle();
    const click = (href, keys = {}, { type = "click", button = 0, trusted = true, attrs } = {}) => {
      const e = {
        type,
        button,
        isTrusted: trusted,
        ctrlKey: false,
        altKey: false,
        shiftKey: false,
        metaKey: false,
        ...keys,
        target: new Element(href, attrs),
        defaultPrevented: false,
        stopped: false,
        preventDefault() {
          this.defaultPrevented = true;
        },
        stopPropagation() {
          this.stopped = true;
        },
      };
      handlers[type](e);
      return e;
    };
    const last = () => sent.at(-1);
    return { click, sent, last, replayed: () => replayed, change: (r) => changed({ rules: { newValue: r } }, "local") };
  };
  let p = await run({ rules: { keys: { prevent: "shift", force: "ctrl+alt" }, types: "ZIP", capture: true } });
  assert.deepEqual(p.sent, [{ type: "rules" }], "the top frame asks for fresh rules at its start");
  let e = p.click("https://x.test/notes.html", { ctrlKey: true, altKey: true });
  assert.ok(e.defaultPrevented && e.stopped, "forced: the page and the browser do nothing else");
  assert.deepEqual(p.last(), { type: "force", url: "https://x.test/notes.html" });
  e = p.click("https://x.test/get?id=1", { ctrlKey: true, altKey: true }, { attrs: { download: "a.bin" } });
  assert.deepEqual(p.last(), { type: "force", url: "https://x.test/get?id=1", name: "a.bin" });
  p.click("ftp://files.test/a.iso", { ctrlKey: true, altKey: true });
  assert.deepEqual(p.last(), { type: "force", url: "ftp://files.test/a.iso" }, "FTP: DDM's");
  const n = p.sent.length;
  e = p.click("https://x.test/a.zip", { ctrlKey: true, altKey: true }, { type: "auxclick", button: 1 });
  assert.ok(!e.defaultPrevented && p.sent.length === n, "a middle click opens its tab as always");
  e = p.click("https://x.test/a.zip", { ctrlKey: true, altKey: true, shiftKey: true });
  assert.ok(!e.defaultPrevented && p.sent.length === n, "more keys than Options': nothing");
  e = p.click("https://x.test/a.zip", { ctrlKey: true, altKey: true }, { trusted: false });
  assert.ok(!e.defaultPrevented && p.sent.length === n, "a page's own made-up click: nothing");
  e = p.click("javascript:void(0)", { ctrlKey: true, altKey: true });
  assert.ok(!e.defaultPrevented && p.sent.length === n, "not an address DDM downloads");
  e = p.click("https://x.test/a.zip", { shiftKey: true });
  assert.ok(!e.defaultPrevented, "the browser's own (a new window)");
  assert.deepEqual(p.last(), { type: "bypass", url: "https://x.test/a.zip" });
  const m = p.sent.length;
  p.click("https://x.test/a.zip", { altKey: true });
  assert.equal(p.sent.length, m, "Alt isn't Options' key now");
  // Changed in Options (the stored rules): the next click goes by them.
  p.change({ keys: { prevent: "alt", force: "" } });
  e = p.click("https://x.test/a.zip", { ctrlKey: true, altKey: true });
  assert.ok(!e.defaultPrevented && p.sent.length === m, "nothing forces now");
  e = p.click("https://x.test/a.zip", { altKey: true });
  assert.deepEqual(p.last(), { type: "bypass", url: "https://x.test/a.zip" });
  // Chromium's own Alt+click saves whatever the link answers with (a bot check's page), Firefox's
  // does nothing: the link is followed instead, as a plain click, once the background knows.
  assert.ok(e.defaultPrevented && e.stopped, "Alt: the browser's own Alt+click doesn't run");
  await settle();
  assert.deepEqual(p.replayed(), [{ type: "click", button: 0, shiftKey: false, altKey: false, ctrlKey: false }]);
  // A Mac: Command for Ctrl; a Control-click (the secondary click) is no choice.
  p = await run({ rules: { keys: { prevent: "alt", force: "ctrl+alt" } }, platform: "MacIntel" });
  p.click("https://x.test/notes.html", { metaKey: true, altKey: true });
  assert.deepEqual(p.last(), { type: "force", url: "https://x.test/notes.html" });
  const k = p.sent.length;
  e = p.click("https://x.test/notes.html", { ctrlKey: true, altKey: true });
  assert.ok(!e.defaultPrevented && p.sent.length === k, "Control on a Mac");
  // Windows' key held too: no choice.
  p = await run({ rules: { keys: { prevent: "alt", force: "ctrl+alt" } } });
  e = p.click("https://x.test/notes.html", { ctrlKey: true, altKey: true, metaKey: true });
  assert.ok(!e.defaultPrevented);
  // No rules yet, or an app before Keys...: Alt leaves the link, nothing forces; the same keys for
  // both: the browser's.
  // Keys it doesn't know: none.
  for (const [rules, altLeaves] of [
    [null, true],
    [{ types: "ZIP", capture: true }, true],
    [{ keys: { prevent: "alt", force: "alt" } }, true],
    [{ keys: { prevent: "<b>", force: 7 } }, false],
  ]) {
    p = await run({ rules });
    e = p.click("https://x.test/a.zip", { ctrlKey: true, altKey: true });
    assert.ok(!e.defaultPrevented, `${JSON.stringify(rules)}: nothing forced`);
    const before = p.sent.length;
    p.click("https://x.test/a.zip", { altKey: true });
    assert.equal(p.sent.length > before && p.last().type === "bypass", altLeaves, `${JSON.stringify(rules)}: Alt`);
  }
  // The take keys (none unless chosen): the click goes on as the page and the browser make it,
  // and the background watches for the file it leads to; the same keys as another list's: none.
  p = await run({ rules: { keys: { prevent: "alt", force: "ctrl+alt", take: "shift" } } });
  e = p.click("https://host.test/file/42", { shiftKey: true });
  assert.ok(e.defaultPrevented && e.stopped, "the keys' own click stopped (no window of Shift's)");
  assert.deepEqual(p.last(), { type: "take", url: "https://host.test/file/42" });
  await settle();
  assert.equal(p.replayed().length, 1, "then the click again, plain: the page and the browser go on as for any click");
  assert.deepEqual(p.replayed()[0], { type: "click", button: 0, shiftKey: false, altKey: false, ctrlKey: false }, "without the keys");
  const t0 = p.sent.length;
  p.click("https://host.test/file/42", { shiftKey: true }, { type: "auxclick", button: 1 });
  assert.equal(p.sent.length, t0, "a middle click: nothing");
  p = await run({ rules: { keys: { prevent: "alt", force: "ctrl+alt", take: "alt" } } });
  p.click("https://host.test/file/42", { altKey: true });
  assert.deepEqual(p.last(), { type: "bypass", url: "https://host.test/file/42" }, "Alt is the browser's: the take keys are none");
  ok("page.js: the keys to force or leave a link, or to take the file it leads to, exactly as held, changed at the next click; Command on a Mac");
}

// A click with the take keys (page.js `take`): the tab is watched, and the first download it
// leads to is DDM's whatever its type (sent as asked for, `explicit`), only that one; the next one
// goes by Options' rules again. A page (HTML) is never the file.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const sender = { id: "ours", frameId: 0, url: "https://host.test/file/42", tab: { id: 7, url: "https://host.test/file/42", incognito: false } };
  const send = (m) => new Promise((r) => listeners.message(m, sender, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await send({ type: "take", url: "https://host.test/file/42" }), { ok: true });
  assert.deepEqual(await send({ type: "take", url: "javascript:alert(1)" }), { ok: false });
  await settle();
  // A page first (the file host's countdown page, downloaded as a file by a script): not it.
  listeners.determining({ id: 1, url: "https://host.test/wait.html", finalUrl: "https://host.test/wait.html", filename: "wait.html", mime: "text/html", referrer: sender.url }, () => {});
  await settle();
  assert.equal(natives(calls).filter((m) => m.url === "https://host.test/wait.html" && m.explicit).length, 0, "a page is never the file");
  // The file: a type Options don't take (.txt), DDM's all the same.
  listeners.determining({ id: 2, url: "https://cdn.host.test/notes.txt", finalUrl: "https://cdn.host.test/notes.txt", filename: "notes.txt", mime: "text/plain", referrer: sender.url }, () => {});
  await settle();
  const taken = natives(calls).filter((m) => m.url === "https://cdn.host.test/notes.txt");
  assert.equal(taken.length, 1, "the file the click led to");
  assert.equal(taken[0].explicit, true, "whatever Options' rules say");
  // Only that one: the next .txt goes by Options' rules (left to the browser).
  listeners.determining({ id: 3, url: "https://cdn.host.test/more.txt", finalUrl: "https://cdn.host.test/more.txt", filename: "more.txt", mime: "text/plain", referrer: sender.url }, () => {});
  await settle();
  assert.equal(natives(calls).filter((m) => m.url === "https://cdn.host.test/more.txt").length, 0, "the next one: Options' rules");
  ok("the take keys: the first file the click leads to is DDM's whatever its type, only that one, never a page");
}

// The take's rule (Chromium: a PDF or a video the click leads to made a download) stays while
// the take waits, whatever else updates the session's rules meanwhile (Options' rule for files
// the browser would open, synced as the file host's next page asks for the rules).
{
  const { api, listeners } = fakeApi({ firefox: false, types: "PDF MP3 ZIP" });
  const g = load(api, false);
  const sender = { id: "ours", frameId: 0, url: "https://host.test/file/7", tab: { id: 8, url: "https://host.test/file/7", incognito: false } };
  const send = (m) => new Promise((r) => listeners.message(m, sender, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await send({ type: "take", url: "https://host.test/file/7" }), { ok: true });
  await settle();
  const rules = async () => (await api.declarativeNetRequest.getSessionRules()).map((r) => r.id).sort((a, b) => a - b);
  assert.ok((await rules()).includes(900), "the take's rule");
  await g.syncOpenedRule();
  await settle();
  const after = await rules();
  assert.ok(after.includes(900), `the take's rule kept: ${after}`);
  assert.ok(after.includes(1), "Options' rule there too");
  ok("the take's rule outlives a sync of the other session rules");
}

// A take waits for its own file: a download from another site meanwhile (another tab, a
// private window) goes by Options' rules and leaves the take armed for the file host's file.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const sender = { id: "ours", frameId: 0, url: "https://files.host.test/f/9", tab: { id: 5, url: "https://files.host.test/f/9", incognito: false } };
  const send = (m) => new Promise((r) => listeners.message(m, sender, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await send({ type: "take", url: "https://files.host.test/f/9" }), { ok: true });
  await settle();
  listeners.determining({ id: 11, url: "https://other.test/notes.txt", finalUrl: "https://other.test/notes.txt", filename: "notes.txt", mime: "text/plain", referrer: "https://other.test/page" }, () => {});
  await settle();
  assert.equal(natives(calls).filter((m) => m.url === "https://other.test/notes.txt").length, 0, "another site's download: Options' rules");
  listeners.determining({ id: 12, url: "https://cdn.host.test/x/notes.txt", finalUrl: "https://cdn.host.test/x/notes.txt", filename: "notes.txt", mime: "text/plain", referrer: "https://files.host.test/f/9" }, () => {});
  await settle();
  const taken = natives(calls).filter((m) => m.url === "https://cdn.host.test/x/notes.txt");
  assert.equal(taken.length && taken[0].explicit, true, "the file host's own file: still taken");
  ok("a take waits for its own file: another site's download meanwhile doesn't use it up");
}

// Download panels: the app's answer carries what the button shows over (videos, sound players),
// the least length, its first corner, size and look, checked; "Never on" names the site without its www.
{
  const ask = (l, url) => new Promise((r) => l.message({ type: "panel" }, { id: "ours", url, frameId: 0, tab: { url } }, (v) => r(JSON.parse(JSON.stringify(v)))));
  const said = fakeApi({ firefox: false, panelLookReply: { video: false, audio: true, minSeconds: 30, corner: "bottom-left", size: "large", look: "dark" } });
  load(said.api, false);
  assert.deepEqual(await ask(said.listeners, "https://tube.test/v"), { on: true, video: false, audio: true, minSeconds: 30, corner: "bottom-left", size: "large", look: "dark" });
  const odd = fakeApi({ firefox: false, panelLookReply: { video: "no", minSeconds: -5, corner: "<b>x</b>", size: "huge", look: "red;}" } });
  load(odd.api, false);
  assert.deepEqual(await ask(odd.listeners, "https://tube.test/v"), ON, "what isn't one of them: as installed");
  const off = fakeApi({ firefox: false, panelOn: false, panelLookReply: { video: true } });
  load(off.api, false);
  assert.deepEqual(await ask(off.listeners, "https://tube.test/v"), { on: false });
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  await new Promise((r) => listeners.message({ type: "hide-site" }, { id: "ours", url: "https://www.tube.test/watch", frameId: 0, tab: { url: "https://www.tube.test/watch" } }, r));
  assert.equal(natives(calls).find((x) => x.hideSite).hideSite, "tube.test", "www. left out: the app's name takes its subdomains");
  assert.deepEqual(await ask(listeners, "https://www.tube.test/other"), { on: false }, "off at once on that host");
  // Button settings...: whether DDM was reached, for the button to say so.
  const away = fakeApi({ firefox: false, host: false });
  load(away.api, false);
  const opened = await new Promise((r) => away.listeners.message({ type: "options" }, { id: "ours", url: "https://tube.test/", frameId: 0, tab: {} }, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(opened, { ok: false, why: "not-installed" });
  // Turned off with the toolbar button: the buttons over videos and sound players go too, not
  // only the downloads; on again, they come back (a fresh answer, nothing kept from before).
  const paused = fakeApi({ firefox: false, panelLookReply: { video: true } });
  load(paused.api, false);
  assert.equal((await ask(paused.listeners, "https://tube.test/v")).on, true);
  await paused.api.storage.local.set({ paused: true });
  assert.deepEqual(await ask(paused.listeners, "https://tube.test/other"), { on: false }, "off: no button");
  await paused.api.storage.local.set({ paused: false });
  assert.equal((await ask(paused.listeners, "https://tube.test/third")).on, true, "on again: the button");
  ok("Download panels: over what, from what length, which corner, size and look; Never on names the site without www.; off means no button");
}

// video.js: Download panels' settings read from the answer (as installed when it says none), and
// the least length: a length not known yet, or a live stream's, shows the button.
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
  const { panelLook, longEnough } = new Function(`${fn("panelLook")}\n${fn("longEnough")}\nreturn { panelLook, longEnough };`)();
  const plain = (x) => JSON.parse(JSON.stringify(x));
  const plainDefault = { video: true, audio: true, minSeconds: 0, corner: "top-right", size: "normal", look: "auto" };
  assert.deepEqual(plain(panelLook(null)), plainDefault);
  assert.deepEqual(plain(panelLook({ on: true, video: false, audio: true, minSeconds: 45, corner: "bottom-right", size: "small", look: "light" })), { video: false, audio: true, minSeconds: 45, corner: "bottom-right", size: "small", look: "light" });
  assert.deepEqual(plain(panelLook({ minSeconds: "9", corner: "middle", audio: 0, size: 2, look: "x" })), plainDefault);
  assert.equal(longEnough(10, 0), true, "any length");
  assert.equal(longEnough(10, 30), false);
  assert.equal(longEnough(30, 30), true);
  assert.equal(longEnough(NaN, 30), true, "not loaded yet");
  assert.equal(longEnough(Infinity, 30), true, "a live stream");
  // The button goes by them: eligible() asks both, the answer sets them, Options' corner leads
  // unless the button was dragged on the site.
  assert.ok(fn("eligible").includes("if (!(audio ? panelOpts.audio : panelOpts.video)) return false;"));
  assert.ok(fn("eligible").includes("longEnough(v.duration, panelOpts.minSeconds)"));
  assert.ok(/panelOpts = panelLook\(r\);\s*\/\/[^\n]*\n\s*if \(!chosen\) place = CORNER_SPOTS\[panelOpts\.corner\];\s*dress\(\);/.test(fn("ask")));
  // Size and look: classes on the button and both menus, which the sheet styles (dark always, or
  // with the system's dark scheme for "auto").
  assert.ok(fn("dress").includes("for (const el of [pill, menu, picks])"));
  const look = readFileSync(new URL("../../../extension/video/look.js", import.meta.url), "utf8");
  assert.ok(look.includes('dark(".dark") + `@media (prefers-color-scheme: dark) {${dark(".auto")}}'));
  assert.ok(/\.pill\.small \{ height: 28px;/.test(look) && /\.pill\.large \{ height: 42px;/.test(look));
  // The whole script parses (a name it declares twice would stop it in every page).
  assert.doesNotThrow(() => new vm.Script(source));
  assert.ok(fn("spot").includes("const order = [ctx.place, ...CORNERS.filter((c) => c !== ctx.place)];"));
  assert.ok(source.includes('ext.i18n.getMessage("video_never_site", [site])'), "Never on the site without www.");
  ok("video.js: Download panels' settings and the least length");
}

// video.js: ✕ hides the button on what the player plays now, not on the element: YouTube plays
// every video in one element as the page moves in place, and its ad and video are two blob:s.
{
  const source = videoSource();
  const start = source.indexOf("  const dismissed = new WeakMap();");
  const end = source.indexOf("\n", source.indexOf("  const isDismissed = "));
  assert.ok(start > 0 && end > start, "video.js has its dismissal");
  const location = { href: "https://www.youtube.com/watch?v=one" };
  const { dismissed, dismissedSrc, playing, isDismissed } = new Function(
    "location",
    `${source.slice(start, end)}\nreturn { dismissed, dismissedSrc, playing, isDismissed };`,
  )(location);
  const hide = (v) => {
    dismissed.set(v, playing(v));
    if (v.currentSrc && !v.currentSrc.startsWith("blob:")) dismissedSrc.add(v.currentSrc);
  };
  assert.ok(source.includes("dismissed.set(video, playing(video));"), "✕ remembers what plays");
  const yt = { currentSrc: "blob:https://www.youtube.com/ad" };
  hide(yt);
  assert.equal(isDismissed(yt), true);
  yt.currentSrc = "blob:https://www.youtube.com/video";
  assert.equal(isDismissed(yt), true, "the ad over, the same video: still hidden");
  location.href = "https://www.youtube.com/watch?v=two";
  yt.currentSrc = "blob:https://www.youtube.com/next";
  assert.equal(isDismissed(yt), false, "the next video in the same element: the button again");
  const file = { currentSrc: "https://cdn.example/a.mp4" };
  hide(file);
  const again = { currentSrc: "https://cdn.example/a.mp4" };
  assert.equal(isDismissed(again), true, "that file in another player: still hidden");
  file.currentSrc = "https://cdn.example/b.mp4";
  assert.equal(isDismissed(file), false, "another file in that player: the button");
  ok("video.js: ✕ hides the button on this video only, the next one in the same player shows it");
}
