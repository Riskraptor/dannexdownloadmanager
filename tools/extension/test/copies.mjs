// ---- two copies in one browser: the Chrome Web Store's acts, the unpacked one stands aside ------
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import { code, fakeApi, load, settle, natives, ok } from "./harness.mjs";
import { TOOLBAR_ITEMS, toolbarItems, button, STORE, UNPACKED, ownAsk } from "./helpers.mjs";

// background.js names the copies as crates/ipc/src/extension.rs does (the store's first).
{
  const ipc = readFileSync(new URL("../../../crates/ipc/src/extension.rs", import.meta.url), "utf8");
  assert.equal(ipc.match(/pub const STORE_ID: &str = "([a-p]{32})"/)[1], STORE);
  assert.equal(ipc.match(/pub const UNPACKED_ID: &str = "([a-p]{32})"/)[1], UNPACKED);
  assert.ok(code.includes(`const STORE_COPY = "${STORE}";`) && code.includes(`const UNPACKED_COPY = "${UNPACKED}";`));
  assert.ok(/const COPIES = \[STORE_COPY, UNPACKED_COPY\];/.test(code), "the store's preferred");
  const manifest = JSON.parse(readFileSync(new URL("../../../extension/manifest.json", import.meta.url), "utf8"));
  assert.equal(manifest.externally_connectable, undefined, "other extensions may ask by ID, no web page may");
  ok("two copies: the same IDs as the native host, the store's first");
}

// The unpacked copy with the store's copy installed (and working) in the same browser: it stands
// aside. It takes no download, shows none of the page's right-click items (the store's are there)
// and only Help on its button, answers its pages nothing (one Download video button,
// one hand-off per Ctrl+Alt click), drops its rule for PDFs; its button is grey with an amber "!"
// and "Remove this copy", and a click opens the status page, which offers to remove it.
{
  const { api, calls, listeners, store } = fakeApi({ firefox: false, id: UNPACKED, copies: { [STORE]: { why: null } } });
  load(api, false);
  await listeners.installed({ reason: "update" });
  await settle();
  assert.ok(calls.some((c) => c[0] === "ask-copy" && c[1] === STORE && c[2] === "ddm-copy"));
  assert.ok(!calls.some((c) => c[0] === "ask-copy" && c[1] === UNPACKED), "never asks itself");
  let suggested = false;
  listeners.determining({ id: 80, url: "https://x/a.zip", filename: "a.zip" }, () => (suggested = true));
  await settle();
  assert.ok(suggested && natives(calls).length === 0, "the browser's: the store's copy takes it");
  const at = calls.map((c) => c[0]).lastIndexOf("menu-clear");
  assert.deepEqual(calls.slice(at + 1).filter((c) => c[0] === "menu-item").map((c) => c[1].id), ["mdm-toolbar-help"]);
  const page = { id: UNPACKED, frameId: 0, url: "https://tube.test/v", tab: { id: 3, url: "https://tube.test/v" } };
  const fromPage = (m) => new Promise((r) => listeners.message(m, page, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await fromPage({ type: "panel" }), { on: false });
  assert.deepEqual(await fromPage({ type: "force", url: "https://x.test/a.html" }), { ok: false });
  assert.equal(natives(calls).filter((m) => m.panel || m.url).length, 0, "nothing asked or handed over");
  assert.deepEqual(button(calls), { badge: "!", color: "#9D5D00", title: "status_duplicate\nclick_fix", icon: "icons/icon-off-16.png" });
  const dnr = calls.filter((c) => c[0] === "dnr").at(-1);
  assert.ok(dnr && dnr[1].addRules.length === 0, "its rule for PDFs and music dropped");
  await listeners.toolbar({ id: 1 });
  await settle();
  assert.equal(store.paused, undefined, "never toggled");
  assert.ok(calls.some((c) => c[0] === "openTab" && c[1] === `chrome-extension://${UNPACKED}/install.html`));
  const s = await ownAsk(listeners, { type: "status" }, "install.html", UNPACKED);
  assert.deepEqual([s.duplicate, s.copy, s.look], ["store", "unpacked", "duplicate"]);
  ok("two copies: the unpacked one stands aside, says to remove it, takes nothing");
}

// The store's copy acts as ever: it asks no one, and answers the unpacked copy (only ours: a
// stranger asking hears nothing), with its connection's state.
{
  const { api, calls, listeners } = fakeApi({ firefox: false, id: STORE });
  load(api, false);
  listeners.startup();
  await settle();
  assert.ok(!calls.some((c) => c[0] === "ask-copy" && c[2] === "ddm-copy"), "the preferred copy asks no one");
  const external = (m, id) =>
    new Promise((r) => {
      const async = listeners.external(m, { id }, (v) => r(JSON.parse(JSON.stringify(v))));
      if (!async) r("no answer");
    });
  assert.deepEqual(await external({ type: "ddm-copy" }, UNPACKED), { ddmCopy: true, version: "0.2.5", why: null, reached: true, paused: false });
  assert.equal(await external({ type: "ddm-copy" }, "abcdefghijklmnopabcdefghijklmnop"), "no answer");
  assert.equal(await external({ type: "pause" }, UNPACKED), "no answer", "nothing else, even from ours");
  let suggested = false;
  listeners.determining({ id: 81, url: "https://x/a.zip", filename: "a.zip" }, () => (suggested = true));
  await settle();
  assert.ok(!suggested && natives(calls).length === 1, "it takes the download");
  // Installed or updated, it tells the copy after it to ask again, before asking DDM anything
  // (that may take half a minute).
  const told = (c) => c.filter((x) => x[0] === "ask-copy" && x[1] === UNPACKED && x[2] === "ddm-copy-changed").length;
  const slow = fakeApi({ firefox: false, id: STORE });
  let answer;
  slow.api.runtime.sendNativeMessage = () => new Promise((r) => (answer = r));
  load(slow.api, false);
  const before = told(slow.calls);
  slow.listeners.installed({ reason: "install" });
  await settle();
  assert.ok(told(slow.calls) > before, "told before DDM answered");
  answer({ ok: true, version: "0.2.5", types: "ZIP", capture: true });
  // And when the browser starts.
  const startup = told(calls);
  listeners.startup();
  await settle();
  assert.ok(told(calls) > startup, "told at the browser's start");
  ok("two copies: the store's acts, and answers ours only; it tells the other at once");
}

// The store's copy turned on again in the browser's extensions page (no install, no browser
// start: only its script starting) tells the other copy too, once per time it is turned on (the
// browser's session storage is emptied then), not at each wake of its script.
{
  const session = {};
  const first = fakeApi({ firefox: false, id: STORE, session });
  load(first.api, false);
  await settle();
  const told = (c) => c.filter((x) => x[0] === "ask-copy" && x[1] === UNPACKED && x[2] === "ddm-copy-changed").length;
  assert.equal(told(first.calls), 1, "turned on: told");
  const woken = fakeApi({ firefox: false, id: STORE, session });
  load(woken.api, false);
  await settle();
  assert.equal(told(woken.calls), 0, "woken again: not told again");
  ok("two copies: the store's copy turned on tells the other at once");
}

// What the store's copy answers is what is true now: with no rules yet, or a reason from before
// (DDM didn't start in time once), it asks DDM first (briefly), so the other copy stands aside only
// when the store's copy really reaches DDM, and never takes a download the store's copy takes too.
{
  const external = (listeners, m, id) => new Promise((r) => listeners.external(m, { id }, (v) => r(JSON.parse(JSON.stringify(v)))));
  // Never asked DDM yet, DDM there: reached.
  const fresh = fakeApi({ firefox: false, id: STORE });
  load(fresh.api, false);
  fresh.store.rules = undefined;
  const a = await external(fresh.listeners, { type: "ddm-copy" }, UNPACKED);
  assert.deepEqual([a.reached, a.why, a.paused], [true, null, false]);
  // DDM not installed (no host): not reached, and why.
  const none = fakeApi({ firefox: false, id: STORE, host: false });
  load(none.api, false);
  const b = await external(none.listeners, { type: "ddm-copy" }, UNPACKED);
  assert.deepEqual([b.reached, b.why], [false, "not-installed"]);
  // A download that DDM didn't start in time a moment ago: asked again, it answers.
  const stale = fakeApi({ firefox: false, id: STORE });
  load(stale.api, false);
  await settle();
  stale.store.status = { why: "not-running" };
  const c = await external(stale.listeners, { type: "ddm-copy" }, UNPACKED);
  assert.deepEqual([c.reached, c.why], [true, null]);
  // Turned off by the user: said.
  const off = fakeApi({ firefox: false, id: STORE });
  load(off.api, false);
  off.store.paused = true;
  assert.equal((await external(off.listeners, { type: "ddm-copy" }, UNPACKED)).paused, true);
  ok("two copies: the store's copy answers what is true now (reached, why, off)");
}

// A worker the browser starts again (its memory empty) for the unpacked copy, with the store's
// copy there: a click asks first, so it never flips this copy's switch (which would come back
// silently OFF once the store's copy is gone); its button is drawn standing aside from the start,
// with no "on" look, and its rule for PDFs never installed. Woken again with the browser's
// session storage kept, it knows at once without asking.
{
  const session = {};
  const rules = { types: "PDF ZIP", capture: true, captureOff: "", excludedSites: "", excludedAddresses: [], opened: true, minKb: 0, keys: { prevent: "alt", force: "ctrl+alt" }, menu: ["link"], store: "", at: Date.now() };
  const cold = fakeApi({ firefox: false, id: UNPACKED, copies: { [STORE]: {} }, copyDelay: 15, session });
  cold.store.rules = rules;
  load(cold.api, false);
  await cold.listeners.toolbar({ id: 1 });
  await settle();
  assert.equal(cold.store.paused, undefined, "a cold click never toggles a copy standing aside");
  assert.ok(!cold.calls.some((c) => c[0] === "icon" && c[1] === "icons/icon-16.png"), "never drawn on");
  assert.ok(!cold.calls.some((c) => c[0] === "badge" && c[1] === ""), "never a moment without its !");
  assert.ok(!cold.calls.some((c) => c[0] === "dnr" && c[1].addRules.length), "its rule for PDFs never installed");
  assert.ok(cold.calls.some((c) => c[0] === "openTab" && c[1].endsWith("/install.html")));
  const woken = fakeApi({ firefox: false, id: UNPACKED, copies: { [STORE]: {} }, copyDelay: 15, session });
  woken.store.rules = rules;
  load(woken.api, false);
  await woken.listeners.toolbar({ id: 1 });
  await settle();
  assert.equal(woken.store.paused, undefined);
  assert.ok(!woken.calls.some((c) => c[0] === "ask-copy" && c[2] === "ddm-copy"), "known from the session: not asked again");
  assert.ok(!woken.calls.some((c) => c[0] === "icon" && c[1] === "icons/icon-16.png"));
  ok("two copies: a cold worker asks first: no toggle, no flicker, no rule");
}

// The unpacked copy stands aside only for a store copy that reaches DDM: one that can't (DDM not
// found, the helper failing, never reached yet) takes nothing, so this one goes on. A store copy
// the user turned off keeps this one off too: off means off, never a silent takeover.
{
  for (const [answer, acts, why] of [
    [{ reached: false, why: "not-installed" }, true, "the store's copy doesn't find DDM"],
    [{ reached: true, why: "host-failed" }, true, "the store's copy's helper fails"],
    [{ reached: false, why: null }, true, "the store's copy never reached DDM"],
    [{ reached: true, why: "update-app" }, false, "the store's copy works (with an older DDM)"],
    [{ reached: true, why: null, paused: true }, false, "the store's copy turned off by the user"],
    [{ reached: false, why: "not-installed", paused: true }, false, "turned off, whatever else"],
  ]) {
    const { api, calls, listeners } = fakeApi({ firefox: false, id: UNPACKED, copies: { [STORE]: answer } });
    load(api, false);
    await settle();
    listeners.determining({ id: 84, url: "https://x/a.zip", filename: "a.zip" }, () => {});
    await settle();
    assert.equal(natives(calls).length, acts ? 1 : 0, why);
  }
  ok("two copies: the unpacked copy stands aside only for a store copy that reaches DDM, or is off");
}

// The unpacked copy goes on taking downloads when the store's copy isn't there, is turned off
// (no answer), or is one this computer's DDM refuses (an app from before the store's ID: only the
// unpacked copy reaches it); and takes them back once the store's copy is gone.
{
  for (const [copies, why] of [
    [{}, "not installed"],
    [{ [STORE]: { why: "forbidden" } }, "refused by an old DDM"],
  ]) {
    const { api, calls, listeners } = fakeApi({ firefox: false, id: UNPACKED, copies });
    load(api, false);
    await settle();
    listeners.determining({ id: 82, url: "https://x/a.zip", filename: "a.zip" }, () => {});
    await settle();
    assert.equal(natives(calls).length, 1, why);
    assert.equal(button(calls).badge, "", why);
  }
  const clock = { t: Date.now() };
  class FakeDate extends Date {
    static now() {
      return clock.t;
    }
  }
  const there = { [STORE]: { why: null } };
  const { api, calls, listeners } = fakeApi({ firefox: false, id: UNPACKED, copies: (id) => there[id] });
  load(api, false, { Date: FakeDate });
  await settle();
  assert.equal(button(calls).badge, "!");
  // The store's copy removed: at the next download (a few seconds on), this one takes it.
  delete there[STORE];
  clock.t += 4000;
  listeners.determining({ id: 83, url: "https://x/b.zip", filename: "b.zip" }, () => {});
  await settle();
  assert.equal(natives(calls).length, 1, "taken at the next download");
  assert.equal(button(calls).icon, "icons/icon-16.png");
  // Installed again: it tells this one, which stands aside at once.
  there[STORE] = { why: null };
  listeners.external({ type: "ddm-copy-changed" }, { id: STORE }, () => {});
  await settle();
  assert.equal(button(calls).badge, "!");
  // Turned off and on again without a word (nothing told): within one download, again.
  delete there[STORE];
  clock.t += 4000;
  listeners.determining({ id: 85, url: "https://x/c.zip", filename: "c.zip" }, () => {});
  await settle();
  assert.equal(natives(calls).length, 2);
  there[STORE] = { why: null };
  clock.t += 4000;
  listeners.determining({ id: 86, url: "https://x/d.zip", filename: "d.zip" }, () => {});
  await settle();
  assert.equal(natives(calls).length, 2, "the store's copy back: this one stands aside within one download");
  // Firefox has one add-on ID wherever it comes from: it never asks.
  const ff = fakeApi({ firefox: true, id: UNPACKED, copies: there });
  load(ff.api, true);
  await settle();
  assert.ok(!ff.calls.some((c) => c[0] === "ask-copy"));
  ok("two copies: the unpacked one acts alone, or with a copy DDM refuses, and takes over when the store's goes");
}

// The Chrome Web Store's listing, once public (DDM's rules carry its page: `store`): the copy
// loaded from DDM's folder, which never updates itself, offers it once and quietly (an item in
// its button's menu and a note on its status and options pages; no badge, nothing opened). Not
// the store's copy, not Firefox, nothing from an older DDM (no `store`) or another address.
{
  const page = "https://chromewebstore.google.com/detail/dannex-download-manager/plmckdlgphkcfkifahbkonbibfedckih";
  const offer = async (options, firefox = false) => {
    const { api, calls, listeners } = fakeApi({ firefox, ...options });
    load(api, firefox);
    await listeners.installed({ reason: "update" });
    await settle();
    const s = await ownAsk(listeners, { type: "status" }, "install.html", options.id || "ours");
    return { items: toolbarItems(calls), store: s.store, badge: button(calls).badge, opened: calls.filter((c) => c[0] === "openTab"), listeners, calls };
  };
  const unpacked = await offer({ id: UNPACKED, rules: { store: page } });
  assert.deepEqual(unpacked.items, [...TOOLBAR_ITEMS, "mdm-toolbar-store"]);
  assert.equal(unpacked.store, page);
  assert.deepEqual([unpacked.badge, unpacked.opened], ["", []], "never a badge, nothing opened");
  await unpacked.listeners.menu({ menuItemId: "mdm-toolbar-store" }, { id: 1 });
  assert.ok(unpacked.calls.some((c) => c[0] === "openTab" && c[1] === page));
  for (const [options, firefox, why] of [
    [{ id: STORE, rules: { store: page } }, false, "the store's copy"],
    [{ id: UNPACKED, rules: { store: page } }, true, "Firefox"],
    [{ id: UNPACKED }, false, "an older DDM, or not listed"],
    [{ id: UNPACKED, rules: { store: "https://evil.test/detail/x/plmckdlgphkcfkifahbkonbibfedckih" } }, false, "another address"],
  ]) {
    const none = await offer(options, firefox);
    assert.deepEqual([none.items.includes("mdm-toolbar-store"), none.store], [false, ""], why);
  }
  ok("the store's listing: offered once, quietly, by the unpacked copy only");
}
