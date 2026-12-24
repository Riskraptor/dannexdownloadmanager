// ---- the toolbar button: a click turns taking downloads off and on ---------------------------
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fakeApi, complaints, load, settle, natives, ok } from "./harness.mjs";
import { TOOLBAR_ITEMS, toolbarItems, button, UNPACKED, ownAsk } from "./helpers.mjs";

// The extension installed without the app: the status page opens, once, by itself (it says what
// is missing, offers DDM's download and turns green once DDM answers).
{
  const { api, calls, listeners } = fakeApi({ firefox: false, host: false });
  load(api, false);
  await listeners.installed({ reason: "install" });
  await settle();
  assert.deepEqual(calls.filter((c) => c[0] === "openTab").map((c) => c[1]), ["chrome-extension://ours/install.html"]);
  const items = calls.filter((c) => c[0] === "menu-item").map((c) => c[1].id);
  assert.deepEqual(items, ["mdm-link", "mdm-selected", "mdm-all", "mdm-images", "mdm-media", ...TOOLBAR_ITEMS]);
  assert.deepEqual(
    calls.filter((c) => c[0] === "menu-item").slice(2, 5).map((c) => c[1].contexts),
    [["page"], ["page"], ["page"]],
    "a page's links, pictures, videos and sounds: on the page",
  );
  // An update, or an install where DDM answers: nothing opens.
  const later = fakeApi({ firefox: false, host: false });
  load(later.api, false);
  await later.listeners.installed({ reason: "update" });
  const there = fakeApi({ firefox: false });
  load(there.api, false);
  await there.listeners.installed({ reason: "install" });
  await settle();
  assert.ok(!later.calls.some((c) => c[0] === "openTab") && !there.calls.some((c) => c[0] === "openTab"));
  ok("installed without the app: the status page, once; the menus");
}

// Connected: the click turns it off (grey with an X, "OFF", the tooltip says so and that a click
// turns it on) and on again (in colour, no badge, so it looks as any button does); nothing is
// taken while off; the switch is the browser's, not a tab's (no tab named). The status page's
// switch is the same.
{
  const { api, calls, listeners, store } = fakeApi({ firefox: false });
  load(api, false);
  listeners.startup();
  await settle();
  assert.deepEqual(button(calls), { badge: "", color: "#6B6B6B", title: "tip_on", icon: "icons/icon-16.png" });
  await listeners.toolbar({ id: 5, url: "https://x.test/" });
  await settle();
  assert.equal(store.paused, true);
  assert.deepEqual(button(calls), { badge: "badge_off", color: "#6B6B6B", title: "tip_off", icon: "icons/icon-off-16.png" });
  assert.ok(!calls.some((c) => (c[0] === "badge" || c[0] === "icon" || c[0] === "title") && c.length > 2), "for every tab");
  let suggested = false;
  listeners.determining({ id: 61, url: "https://x/a.zip", filename: "a.zip" }, () => (suggested = true));
  await settle();
  assert.ok(suggested && natives(calls).length === 0, "off: the browser keeps it");
  const off = await ownAsk(listeners, { type: "status" });
  assert.deepEqual([off.connected, off.paused, off.look], [true, true, "off"]);
  await listeners.toolbar({ id: 6, url: "https://y.test/" });
  await settle();
  assert.equal(store.paused, false);
  assert.deepEqual(button(calls).icon, "icons/icon-16.png");
  assert.equal(button(calls).badge, "");
  // The status page's switch is the same.
  assert.deepEqual(await ownAsk(listeners, { type: "pause", paused: true }), { ok: true });
  assert.equal(button(calls).badge, "badge_off");
  assert.deepEqual(await ownAsk(listeners, { type: "toggle" }), { ok: false }, "no other way to flip it");
  assert.ok(!calls.some((c) => c[0] === "openTab" || c[0] === "window"), "a click opens nothing while connected");
  ok("the toolbar button: a click turns it off (grey, X, OFF) and on, for the whole browser");
}

// No panel: the button's click is the switch (the manifests name no popup, so the browser sends
// the click to the background). Its right-click items take the tab's video and links to DDM (only
// a web page's); a page with no links, or copy-protected media, is said on the button for a few
// seconds (a sign on the badge, the reason in its tooltip), nothing sent.
{
  for (const name of ["manifest.json", "manifest.firefox.json", "manifest.safari.json"]) {
    const m = JSON.parse(readFileSync(new URL(`../../../extension/${name}`, import.meta.url), "utf8"));
    assert.equal(m.action.default_popup, undefined, `${name}: no panel on the toolbar button`);
  }
  const tabs = { 9: { id: 9, url: "https://x.test/p", title: "Page", incognito: false } };
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs });
  load(api, false);
  listeners.startup();
  await settle();
  await listeners.menu({ menuItemId: "mdm-toolbar-all" }, tabs[9]);
  await settle();
  const all = natives(calls).at(-1);
  assert.deepEqual([all.links, all.referrer, all.private], [["https://x/1.zip", "https://x/2.zip"], "https://x.test/p", false]);
  // pageLinks' own answer ({ links, texts }): one message for the page, its address the links'
  // referrer, the words shown for each.
  {
    const inPage = api.scripting.executeScript;
    api.scripting.executeScript = async (q) => (q.func && q.func.name === "pageLinks" ? [{ result: { links: ["https://x/a.zip", "https://x/b.pdf"], texts: ["A", ""] } }] : inPage(q));
    await listeners.menu({ menuItemId: "mdm-toolbar-all" }, tabs[9]);
    await settle();
    const one = natives(calls).at(-1);
    assert.deepEqual([one.links, one.texts, one.referrer], [["https://x/a.zip", "https://x/b.pdf"], ["A", ""], "https://x.test/p"]);
    // No links: nothing sent, "–" on the badge and the reason in the tooltip, then back.
    api.scripting.executeScript = async (q) => (q.func && q.func.name === "pageLinks" ? [{ result: { links: [], texts: [] } }] : inPage(q));
    const before = natives(calls).length;
    await listeners.menu({ menuItemId: "mdm-toolbar-all" }, tabs[9]);
    await settle();
    assert.equal(natives(calls).length, before, "no links: nothing sent");
    assert.deepEqual([button(calls).badge, button(calls).title], ["–", "toolbar_no_links"]);
    api.scripting.executeScript = inPage;
  }
  await listeners.menu({ menuItemId: "mdm-toolbar-video" }, tabs[9]);
  await settle();
  const video = natives(calls).at(-1);
  assert.deepEqual([video.video, video.explicit, video.url, video.title], [true, true, "https://x.test/p", "Page"]);
  const sent = natives(calls).length;
  for (const item of ["mdm-toolbar-all", "mdm-toolbar-video"]) await listeners.menu({ menuItemId: item }, { id: 3, url: "about:blank" });
  await settle();
  assert.equal(natives(calls).length, sent, "not a web page: nothing sent");
  assert.ok(!calls.some((c) => c[0] === "window" || c[0] === "options-page"), "no panel, no window");
  ok("no panel: the click is the switch; the right-click items take the tab's video and links, or say why not");
}

// On a playlist's or a channel's page the menu's first item says so, and sends that list alone:
// not a stream the page's player loaded, nor the page's title.
{
  const list = "https://www.youtube.com/playlist?list=PLa1F2ddGya_-I9y1nXALrBqrZNdlUE012";
  const tabs = {
    1: { id: 1, url: list, title: "Moon landings - YouTube", active: true, incognito: false },
    2: { id: 2, url: "https://www.youtube.com/@NASA/videos", title: "NASA - YouTube", active: true, incognito: false },
    3: { id: 3, url: "https://x.test/p", title: "Page", active: true, incognito: false },
  };
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs });
  load(api, false);
  listeners.startup();
  await settle();
  const named = async (id) => {
    await listeners.tabActivated({ tabId: id });
    await settle();
    return (calls.filter((c) => c[0] === "menu-update").at(-1) || [])[2];
  };
  assert.equal((await named(1)).title, "toolbar_playlist");
  assert.equal((await named(2)).title, "toolbar_channel");
  assert.equal((await named(3)).title, "toolbar_video");
  const renamed = calls.filter((c) => c[0] === "menu-update").length;
  await named(3);
  assert.equal(calls.filter((c) => c[0] === "menu-update").length, renamed, "the same page again: nothing to rename");
  // The page moved on in place.
  await listeners.tabUpdated(3, { url: list }, { ...tabs[1], id: 3 });
  await settle();
  assert.equal(calls.filter((c) => c[0] === "menu-update").at(-1)[2].title, "toolbar_playlist");
  for (const id of [1, 2]) {
    await listeners.menu({ menuItemId: "mdm-toolbar-video" }, tabs[id]);
    await settle();
    const m = natives(calls).at(-1);
    assert.deepEqual([m.video, m.url, m.title, m.src], [true, tabs[id].url, undefined, undefined], tabs[id].url);
  }
  ok("the toolbar button's menu on a playlist's or a channel's page: named for it, the list sent alone");
}

// DDM not reached: grey with a red "!", the tooltip says why and that a click shows how to fix
// it; the click opens the status page (never toggles). The status page's answer says why.
for (const [why, options] of [
  ["not-installed", { host: false }],
  // An older DDM that doesn't know this copy's ID (the store's, before 0.3).
  ["forbidden", { host: false, hostError: "Access to the specified native messaging host is forbidden." }],
  ["host-failed", { host: false, hostError: "Native host has exited." }],
  // DDM didn't start in time for a download (the host waited 20 s).
  ["not-running", { reply: { ok: false, why: "not-running", error: "Dannex Download Manager did not start" } }],
]) {
  const { api, calls, listeners, store } = fakeApi({ firefox: false, ...options });
  load(api, false);
  listeners.startup();
  await settle();
  if (why === "not-running") {
    listeners.determining({ id: 70, url: "https://x/a.zip", filename: "a.zip" }, () => {});
    await settle();
  }
  assert.equal(store.status.why, why);
  assert.deepEqual(button(calls), { badge: "!", color: "#C42B1C", title: `status_${why.replace(/-/g, "_")}\nclick_fix`, icon: "icons/icon-off-16.png" });
  await listeners.toolbar({ id: 5 });
  await settle();
  assert.equal(store.paused, undefined, "never toggled");
  assert.deepEqual(calls.filter((c) => c[0] === "openTab").map((c) => c[1]), ["chrome-extension://ours/install.html"]);
  const s = await ownAsk(listeners, { type: "status" });
  assert.deepEqual([s.connected, s.why, s.look], [false, why, "problem"]);
  // The status page asks again every few seconds: DDM installed meanwhile (here: answering its
  // rules again), it turns green by itself, and so does the button.
  if (why === "not-running") {
    const again = await ownAsk(listeners, { type: "probe" });
    assert.deepEqual([again.connected, again.why, again.app, again.look], [true, null, "0.2.5", "on"]);
    assert.equal(button(calls).badge, "");
  } else {
    api.runtime.sendNativeMessage = async () => ({ ok: true, version: "0.2.5", types: "ZIP", capture: true });
    const again = await ownAsk(listeners, { type: "probe" });
    assert.deepEqual([again.connected, again.why, again.app], [true, null, "0.2.5"]);
    assert.equal(button(calls).icon, "icons/icon-16.png");
  }
  ok(`the toolbar button: ${why} is a red "!", a click opens the status page, which turns green by itself`);
}

// DDM's Options take nothing from this browser (integration off, the browser unticked): grey,
// "OFF" in amber, the tooltip says it's DDM's Options and why; the click opens the status page,
// which says the same (the switch here can't turn DDM's on).
for (const captureOff of ["integration-off", "browser"]) {
  const { api, calls, listeners, store } = fakeApi({ firefox: false, rules: { capture: false, captureOff } });
  load(api, false);
  listeners.startup();
  await settle();
  const b = button(calls);
  assert.deepEqual([b.badge, b.color, b.icon], ["badge_off", "#9D5D00", "icons/icon-off-16.png"]);
  assert.equal(b.title, `status_off_in_app\ndeclined_${captureOff.replace(/-/g, "_")}\nclick_details`);
  await listeners.toolbar({ id: 5 });
  await settle();
  assert.equal(store.paused, undefined);
  assert.ok(calls.some((c) => c[0] === "openTab" && c[1].endsWith("/install.html")));
  const s = await ownAsk(listeners, { type: "status" });
  assert.deepEqual([s.connected, s.captureOff, s.look], [true, captureOff, "off-in-app"]);
  ok(`the toolbar button: off in DDM's Options (${captureOff}) is an amber OFF, and a click explains`);
}

// An app older than the extension: still on, and the click still toggles. The tooltip, the status
// page and the options page say to update it only once this extension has been its version here
// for 14 days (the extension reaches the stores before DDM's release): not on the first day; on
// the fifteenth; never once DDM is as new; a new version here counts again; a clock set back
// counts from now. What reaches the background (`why` update-app) is the same from the start.
{
  const DAY = 24 * 60 * 60 * 1000;
  const clock = { t: Date.UTC(2027, 0, 1) };
  class FakeDate extends Date {
    static now() {
      return clock.t;
    }
  }
  const start = async (kept, version = "0.1.0") => {
    const made = fakeApi({ firefox: false, rules: { version } });
    if (kept) made.store.versionSince = kept;
    load(made.api, false, { Date: FakeDate });
    made.listeners.startup();
    await settle();
    const page = async () => (await ownAsk(made.listeners, { type: "status" })).why;
    return { ...made, page };
  };
  const nudge = { badge: "", color: "#6B6B6B", title: "tip_on\nstatus_update_app", icon: "icons/icon-16.png" };
  // A fresh install, its first day.
  const first = await start(null);
  assert.deepEqual(first.store.versionSince, { version: "0.2.5", at: clock.t }, "the count begins");
  assert.equal(first.store.status.why, "update-app", "known all the same");
  assert.equal(button(first.calls).title, "tip_on");
  assert.equal(await first.page(), null, "the status and options pages say nothing either");
  await first.listeners.toolbar({ id: 5 });
  await settle();
  assert.equal(first.store.paused, true, "the click still toggles");
  // 13 days on: still nothing; 14: said, on the button and the pages.
  clock.t += 13 * DAY;
  const later = await start(first.store.versionSince);
  assert.equal(button(later.calls).title, "tip_on");
  clock.t += DAY;
  const due = await start(first.store.versionSince);
  assert.deepEqual(button(due.calls), nudge);
  const s = await ownAsk(due.listeners, { type: "status" });
  assert.deepEqual([s.connected, s.why, s.app, s.behind], [true, "update-app", "0.1.0", false]);
  // DDM updated: nothing to say.
  const updated = await start(first.store.versionSince, "0.2.0");
  assert.deepEqual([button(updated.calls).title, await updated.page()], ["tip_on", null]);
  // A new version of the extension (0.2 here, 0.1 kept): the count begins again.
  const anew = await start({ version: "0.1.9", at: clock.t - 100 * DAY });
  assert.deepEqual(anew.store.versionSince, { version: "0.2.5", at: clock.t });
  assert.equal(button(anew.calls).title, "tip_on");
  // A bug-fix version of the same first two numbers keeps the count.
  const fix = await start({ version: "0.2.4", at: clock.t - 20 * DAY });
  assert.deepEqual(button(fix.calls), nudge);
  // The clock set back: a start ahead of now counts from now.
  const ahead = await start({ version: "0.2.5", at: clock.t + 30 * DAY });
  assert.equal(ahead.store.versionSince.at, clock.t);
  assert.equal(button(ahead.calls).title, "tip_on");
  ok("an older app: the click still toggles; the nudge to update it only after 14 days of this version");
}

// DDM newer than the extension (the store's review lagging, a copy not reloaded): connected, and
// the status page says this extension is behind; nothing on the button.
{
  const { api, calls, listeners } = fakeApi({ firefox: false, rules: { version: "0.4.0" }, id: UNPACKED });
  load(api, false);
  listeners.startup();
  await settle();
  assert.equal(button(calls).badge, "");
  const s = await ownAsk(listeners, { type: "probe" }, "install.html", UNPACKED);
  assert.deepEqual([s.connected, s.why, s.behind, s.copy], [true, null, true, "unpacked"]);
  ok("DDM newer than the extension: connected, the status page says it's behind");
}

// On, the button counts nothing: no badge after a hand-off, no question to DDM about its list,
// nothing kept awake (no alarm); the Downloads and links window's questions are gone (answered
// nothing, asking DDM nothing).
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  listeners.startup();
  await settle();
  listeners.determining({ id: 71, url: "https://x/a.zip", filename: "a.zip" }, () => {});
  await new Promise((r) => setTimeout(r, 120));
  assert.equal(natives(calls).length, 1, "handed over");
  assert.ok(calls.filter((c) => c[0] === "badge").every((c) => c[1] === ""), "no number, ever");
  assert.ok(!natives(calls).some((m) => m.downloads || m.downloadsAct || m.open), "DDM's list never asked, DDM never brought up");
  assert.equal(api.alarms, undefined);
  for (const type of ["downloads", "downloads-act", "add-url", "media", "media-download", "open-app", "open-panel", "open-status", "exclude-site"]) {
    assert.deepEqual(await ownAsk(listeners, { type, url: "https://x.test/a.zip", tab: 1, ids: [1], action: "pause", host: "x.test" }), { ok: false }, type);
  }
  assert.equal(natives(calls).length, 1, "nothing more sent for those");
  ok("the toolbar button: no count of DDM's downloads; the old window's questions are gone");
}

// Never reached yet (just installed, storage cleared) and no reason known: the click asks DDM
// first, then toggles (or opens the status page when DDM isn't there).
{
  const { api, store, listeners } = fakeApi({ firefox: false });
  load(api, false);
  store.rules = undefined;
  await listeners.toolbar({ id: 1 });
  await settle();
  assert.equal(typeof store.paused, "boolean");
  ok("the toolbar button: a first click asks DDM, then toggles");
}

// The toolbar button's right-click menu: the tab's video and links (above), Don't take downloads
// from this site (a "✓" a moment on the badge) and Help (the status page). Nothing opens DDM, no panel, no Options item of ours
// (the browser has its own); the old items, clicked from a menu made before an update, do
// nothing.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  await listeners.installed({ reason: "update" });
  await settle();
  assert.deepEqual(toolbarItems(calls), TOOLBAR_ITEMS);
  const titles = calls.filter((c) => c[0] === "menu-item" && c[1].contexts.includes("action")).map((c) => c[1].title);
  assert.deepEqual(titles, ["toolbar_video", "toolbar_all", "toolbar_exclude", "toolbar_help"]);
  const tab = { id: 9, url: "https://files.test/page", incognito: false };
  await listeners.menu({ menuItemId: "mdm-toolbar-exclude" }, tab);
  await settle();
  assert.ok(natives(calls).some((m) => m.excludeSite === "files.test"));
  assert.ok(calls.some((c) => c[0] === "badge" && c[1] === "✓"));
  // On the browser's own page: no site to leave, nothing sent.
  const sent = natives(calls).length;
  await listeners.menu({ menuItemId: "mdm-toolbar-exclude" }, { id: 2, url: "chrome://newtab/" });
  assert.equal(natives(calls).length, sent);
  await listeners.menu({ menuItemId: "mdm-toolbar-help" }, tab);
  assert.deepEqual(calls.filter((c) => c[0] === "openTab").map((c) => c[1]), ["chrome-extension://ours/install.html"]);
  for (const old of ["open", "panel", "options", "status"]) await listeners.menu({ menuItemId: `mdm-toolbar-${old}` }, tab);
  await settle();
  assert.equal(natives(calls).length, sent, "Open DDM is gone");
  assert.ok(!calls.some((c) => c[0] === "window" || c[0] === "options-page"), "no panel, no Options of ours");
  assert.equal(calls.filter((c) => c[0] === "openTab").length, 1);
  // Firefox has the same menu (its toolbar button's "action" menu).
  const ff = fakeApi({ firefox: true });
  load(ff.api, true);
  await ff.listeners.installed({ reason: "update" });
  await settle();
  assert.deepEqual(toolbarItems(ff.calls), TOOLBAR_ITEMS);
  ok("the toolbar button's right-click menu: the tab's video and links, don't take this site's downloads, help");
}

// What the status page hears of the browser: Firefox's temporary add-on, private windows not
// allowed, site access limited; none of it changes the button.
{
  const { api, calls, listeners } = fakeApi({ firefox: true, installType: "development", incognitoAllowed: false, allSites: false });
  load(api, true);
  listeners.startup();
  await settle();
  const s = await ownAsk(listeners, { type: "status" });
  assert.deepEqual([s.browser, s.temporary, s.incognito, s.allSites, s.connected], ["firefox", true, false, false, true]);
  assert.equal(button(calls).badge, "");
  // Told at its install too (Firefox's onInstalled says `temporary`).
  const told = fakeApi({ firefox: true });
  load(told.api, true);
  await told.listeners.installed({ reason: "install", temporary: true });
  assert.equal((await ownAsk(told.listeners, { type: "status" })).temporary, true);
  // Chrome's unpacked copy is "development" too, and no temporary add-on.
  const chrome = fakeApi({ firefox: false, installType: "development" });
  load(chrome.api, false);
  const c = await ownAsk(chrome.listeners, { type: "status" });
  assert.deepEqual([c.browser, c.temporary, c.incognito, c.allSites], ["chromium", false, true, true]);
  ok("the status page hears of Firefox's temporary add-on, private windows, site access");
}

// Safari: the click toggles as elsewhere (no right-click menu on its button: its creation is
// refused quietly, the options page has the same).
{
  const { api, calls, listeners, store } = fakeApi({ safari: true, firefox: true });
  api.contextMenus.create = (item, done) => {
    if (item.contexts.includes("action")) throw new TypeError("Invalid context: action");
    calls.push(["menu-item", item]);
    if (done) done();
  };
  load(api, true);
  await listeners.installed({ reason: "update" });
  await listeners.toolbar({ id: 1 });
  await settle();
  assert.equal(store.paused, true);
  assert.equal(button(calls).icon, "icons/icon-off-16.png");
  assert.ok(calls.some((c) => c[0] === "menu-item" && c[1].id === "mdm-link"), "the page's items still made");
  assert.deepEqual(complaints, []);
  ok("Safari: the click toggles; no menu on its button, quietly");
}

// Turned off, then the browser stops the script and starts it again (no browser start, no install):
// the button is drawn off straight after loading, by the script's own start.
for (const firefox of [false, true]) {
  const { api, calls, store } = fakeApi({ firefox });
  store.paused = true;
  load(api, firefox);
  await settle();
  const b = button(calls);
  assert.deepEqual([b.badge, b.icon, b.color], ["badge_off", "icons/icon-off-16.png", "#6B6B6B"], firefox ? "Firefox" : "Chrome");
  assert.equal(b.title, "tip_off");
}
ok("the toolbar button: off as it was, straight after the script starts again");
