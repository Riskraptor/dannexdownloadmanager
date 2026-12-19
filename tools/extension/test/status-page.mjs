// ---- the extension's pages, run against a fake page -------------------------------------------
import { readFileSync } from "node:fs";
import vm from "node:vm";
import assert from "node:assert/strict";
import { settle, ok } from "./harness.mjs";

const pageEnglish = JSON.parse(readFileSync(new URL("../../../extension/_locales/en/messages.json", import.meta.url), "utf8"));
// English's text of `key`, with its placeholders filled.
export const english = (key, subs = []) => {
  const m = pageEnglish[key];
  if (!m) return "";
  return m.message.replace(/\$(\w+)\$/g, (_, name) => subs[Number(m.placeholders[name].content.slice(1)) - 1]);
};
// One of the extension's pages (`file`, after pages.js, as its <script>s load them) in a fake
// document: `answer(m)` is the background's answer to each message; `nav` the browser's navigator;
// its timers are run by hand (`run()`: those due, in order). Returns its elements by ID, what it
// asked (and the whole messages), what it opened, and the timers. `os`: what
// runtime.getPlatformInfo says ("android": Firefox for Android; none: a browser without it);
// `runtime`: more of the browser's runtime functions.
export function runPage(file, { answer, nav = { platform: "Win32", userAgent: "Chrome/141" }, search = "", hash = "", manifest = { permissions: [] }, extra = {}, runtime = {}, os }) {
  const els = {};
  const element = (tag = "div") => {
    const classes = new Set();
    const listeners = {};
    const el = {
      tag,
      hidden: false,
      textContent: "",
      dataset: {},
      style: {},
      children: [],
      classList: {
        add: (...c) => c.forEach((x) => classes.add(x)),
        remove: (...c) => c.forEach((x) => classes.delete(x)),
        toggle: (c, on) => (on ?? !classes.has(c) ? classes.add(c) : classes.delete(c)),
        contains: (c) => classes.has(c),
      },
      set className(v) {
        classes.clear();
        String(v).split(/\s+/).filter(Boolean).forEach((x) => classes.add(x));
      },
      get className() {
        return [...classes].join(" ");
      },
      setAttribute() {},
      hasAttribute: () => true,
      focus() {},
      addEventListener: (type, f) => (listeners[type] = f),
      click: () => listeners.click && listeners.click({ target: el }),
      // An event of `type` (a switch's change), as the browser sends it.
      fire: async (type, ev = {}) => listeners[type] && listeners[type]({ target: el, ...ev }),
      append: (...kids) => el.children.push(...kids),
      replaceChildren: (...kids) => (el.children = kids),
    };
    return el;
  };
  const timers = [];
  const storageListeners = [];
  const asked = [];
  const sent = [];
  const opened = [];
  const document = {
    documentElement: {},
    visibilityState: "visible",
    addEventListener() {},
    querySelectorAll: () => [],
    getElementById: (id) => (els[id] ||= element()),
    createElement: element,
    createElementNS: element,
  };
  const api = {
    runtime: {
      id: "ours",
      sendMessage: async (m) => {
        asked.push(m.type);
        sent.push(JSON.parse(JSON.stringify(m)));
        return JSON.parse(JSON.stringify(answer(m)));
      },
      getManifest: () => manifest,
      getURL: (p) => `chrome-extension://ours/${p}`,
      openOptionsPage: async () => opened.push("options"),
      reload: () => opened.push("reload"),
      ...runtime,
      ...(os ? { getPlatformInfo: async () => ({ os, arch: "aarch64" }) } : {}),
    },
    storage: { local: { get: async (d) => d, set: async () => {} }, onChanged: { addListener: (f) => storageListeners.push(f) } },
    tabs: { query: async () => [], get: async (id) => ({ id, url: "https://x.test/" }), create: async (t) => opened.push(t.url) },
    permissions: { contains: async () => false, request: async (q) => opened.push(["request", JSON.parse(JSON.stringify(q))]) },
    management: { uninstallSelf: async (o) => opened.push(["uninstall", JSON.parse(JSON.stringify(o))]) },
    i18n: { getMessage: (k, subs) => english(k, subs), getUILanguage: () => "en" },
    ...extra,
  };
  const code = readFileSync(new URL("../../../extension/pages.js", import.meta.url), "utf8") + "\n" + readFileSync(new URL(`../../../extension/${file}`, import.meta.url), "utf8");
  const fakeTimeout = (f, ms) => {
    timers.push({ f, ms });
    return timers.length;
  };
  vm.runInNewContext(code, { chrome: api, document, navigator: nav, location: { search, hash }, URL, URLSearchParams, Intl, Promise, JSON, setTimeout: fakeTimeout, clearTimeout() {}, window: { close() {} } });
  // The timers set meanwhile, run once each (the page sets the next one as it goes).
  const run = async () => {
    const due = timers.splice(0);
    for (const t of due) await t.f();
    await settle();
    return due.map((t) => t.ms);
  };
  // A change in the extension's storage, as the browser tells the page.
  const changed = async (changes) => {
    for (const f of storageListeners) await f(JSON.parse(JSON.stringify(changes)), "local");
    await settle();
  };
  return { els, api, asked, sent, opened, timers, run, changed };
}
// A status page note's sentences (one line each), as one text.
const noteText = (li) => li.children.filter((c) => c.tag === "p" && !c.classList.contains("note")).map((c) => c.textContent).join(" ");

// What a page shows a person: its visible texts (headline, lead, steps, notes, buttons, the
// switch's label), in English.
export const shown = (els) => {
  const texts = [];
  const walk = (el) => {
    if (!el || el.hidden) return;
    if (el.textContent) texts.push(el.textContent);
    for (const c of el.children || []) walk(c);
  };
  for (const id of ["headline", "lead", "steps", "already", "notes", "retry", "app-options", "remove", "extensions", "download-files", "status-text"]) walk(els[id]);
  return texts.join(" | ");
};
// Words a person who isn't a developer doesn't use.
const TECHNICAL = /\b(connected|connection|native|host|helper|handshake|origin|nmhost|integration module|extension id)\b/i;

// The status page: DDM missing, then installed. It asks every two seconds (never more while
// hidden), says plainly what's missing, offers DDM's download for this system (the website's
// download page at its files; GitHub's latest release beside it) with three short steps, and
// turns into "Dannex Download Manager is installed" by itself once DDM answers, with its on/off
// switch and no version in the headline; then asks every five seconds.
{
  let s = { connected: false, why: "not-installed", version: "0.6.5", browser: "chromium", copy: "store", paused: false, allSites: true, incognito: true };
  const page = runPage("install.js", { answer: (m) => (m.type === "probe" ? s : { ok: true }) });
  await settle();
  const { els } = page;
  assert.equal(els.headline.textContent, "Dannex Download Manager isn't installed");
  assert.equal(els.lead.textContent, english("page_lead_not_installed"));
  assert.ok(els.hero.classList.contains("bad") && !els.hero.classList.contains("wait"));
  assert.ok(!els.get.hidden);
  assert.equal(els.download.href, "https://dannex.kavangi.co.ke/download.html#windows");
  assert.equal(els["download-files"].textContent, english("page_files_windows"));
  assert.equal(els["all-downloads"].href, "https://github.com/Riskraptor/dannexdownloadmanager/releases/latest");
  assert.deepEqual(els.steps.children.map((li) => li.textContent), ["page_step_windows", "page_step_wait", "page_step_restart"].map((k) => english(k)), "three short steps");
  assert.ok(!els.already.hidden, "and a line for one already installed");
  assert.ok(els.retry.hidden && els["toggle-row"].hidden, "the download is its one button");
  assert.equal(els.help.href, "https://dannex.kavangi.co.ke/help/browser-help.html#not-installed");
  assert.equal(els.version.textContent, "Dannex Download Manager 0.6.5", "the version small, at the bottom");
  assert.equal(els.support.href, "https://github.com/sponsors/Riskraptor", "Support DDM, beside Help");
  assert.ok(!TECHNICAL.test(shown(els)), shown(els));
  assert.deepEqual(await page.run(), [2000], "asked again in two seconds");
  // DDM installed meanwhile: installed, by itself.
  s = { ...s, connected: true, why: null, app: "0.6.5" };
  await page.run();
  assert.equal(els.headline.textContent, "Dannex Download Manager is installed");
  assert.equal(els.lead.textContent, "Downloads you start in this browser go to Dannex Download Manager.");
  assert.ok(!/\d+\.\d+/.test(els.headline.textContent + els.lead.textContent), "no version in the headline");
  assert.ok(els.hero.classList.contains("ok") && els.get.hidden && els.steps.hidden && els.already.hidden);
  assert.ok(!els["toggle-row"].hidden && els.toggle.checked, "the switch, on");
  assert.ok(els.retry.hidden && els["app-options"].hidden && !els.open, "no other button: nothing opens DDM");
  assert.equal(els.help.href, "https://dannex.kavangi.co.ke/help/browser-help.html");
  assert.ok(!TECHNICAL.test(shown(els)), shown(els));
  assert.deepEqual(await page.run(), [5000], "then every five seconds");
  assert.ok(page.asked.every((t) => t === "probe"));
  // Its switch is the toolbar button's.
  s = { ...s, paused: true };
  els.toggle.checked = false;
  await els.toggle.fire("change");
  await settle();
  assert.deepEqual(page.sent.find((m) => m.type === "pause"), { type: "pause", paused: true });
  assert.ok(!els.toggle.checked && els.hero.classList.contains("off"));
  assert.equal(els.lead.textContent, english("page_off_lead"));
  ok("the status page: missing, the download and three steps, then installed by itself, with its switch");
}

// The status page picks the download as the website does: a Mac's .dmg, Linux's AppImage, .deb
// or .rpm, and the whole page on a system DDM doesn't run on (a phone, a Chromebook), where the one
// step says so.
for (const [nav, system] of [
  [{ platform: "MacIntel", userAgent: "Mac OS X", maxTouchPoints: 0 }, "macos"],
  [{ userAgentData: { platform: "Linux" }, userAgent: "X11; Linux x86_64" }, "linux"],
  [{ platform: "Linux armv8l", userAgent: "Android 14; Mobile" }, "other"],
  [{ platform: "MacIntel", userAgent: "Mac OS X", maxTouchPoints: 5 }, "other"],
  [{ platform: "Linux x86_64", userAgent: "X11; CrOS x86_64" }, "other"],
]) {
  const page = runPage("install.js", { answer: () => ({ connected: false, why: "not-installed", version: "0.6.5", browser: "chromium" }), nav });
  await settle();
  assert.equal(page.els.download.href, `https://dannex.kavangi.co.ke/download.html${system === "other" ? "" : `#${system}`}`, system);
  assert.equal(page.els["download-files"].textContent, english(`page_files_${system}`));
  assert.equal(page.els.steps.children[0].textContent, english(`page_step_${system}`));
  assert.equal(page.els.steps.children.length, system === "other" ? 1 : 3);
  assert.equal(page.els.already.hidden, system === "other");
}
ok("the status page: the download for this computer's system");

// The status page's other states: one or two plain sentences and one clear button each, the
// help page's section, and no developer's words.
{
  const at = async (s, nav) => {
    const page = runPage("install.js", { answer: () => ({ version: "0.6.5", browser: "chromium", ...s }), nav });
    await settle();
    return page;
  };
  const buttons = (p) => ["retry", "app-options", "remove", "extensions"].filter((id) => !p.els[id].hidden);
  const plain = (p) => assert.ok(!TECHNICAL.test(shown(p.els)), shown(p.els));
  let p = await at({ connected: false, why: "not-running" });
  assert.equal(p.els.headline.textContent, "Dannex Download Manager didn't start");
  assert.equal(p.els.lead.textContent, english("page_lead_not_running"));
  assert.ok(p.els.get.hidden && p.els.steps.hidden);
  assert.deepEqual(buttons(p), ["retry"]);
  assert.equal(p.els.help.href, "https://dannex.kavangi.co.ke/help/browser-help.html#not-running");
  plain(p);
  p = await at({ connected: false, why: "host-failed" });
  assert.equal(p.els.headline.textContent, english("status_host_failed"));
  assert.equal(p.els.lead.textContent, english("page_lead_host_failed"));
  assert.ok(!p.els.get.hidden && p.els.steps.hidden, "install again: the download");
  assert.deepEqual(buttons(p), []);
  plain(p);
  p = await at({ connected: false, why: "forbidden" });
  assert.equal(p.els.headline.textContent, "Update Dannex Download Manager");
  assert.equal(p.els.lead.textContent, english("page_lead_forbidden"));
  assert.ok(!p.els.get.hidden);
  plain(p);
  p = await at({ connected: false, why: "too-large" });
  assert.equal(p.els.lead.textContent, english("page_lead_too_large"));
  assert.deepEqual(buttons(p), ["retry"]);
  assert.equal(p.els.help.href, "https://dannex.kavangi.co.ke/help/browser-help.html#too-large");
  plain(p);
  // A reason this version doesn't know: as the helper failing.
  p = await at({ connected: false, why: "something-new" });
  assert.equal(p.els.lead.textContent, english("page_lead_host_failed"));
  // DDM's own Options take nothing from this browser: its one button opens them in DDM.
  p = await at({ connected: true, captureOff: "integration-off", app: "0.6.5" });
  assert.equal(p.els.headline.textContent, english("status_off_in_app"));
  assert.equal(p.els.lead.textContent, english("declined_integration_off"));
  assert.deepEqual(buttons(p), ["app-options"]);
  assert.ok(p.els["toggle-row"].hidden, "this switch can't turn DDM's on");
  assert.equal(p.els.help.href, "https://dannex.kavangi.co.ke/help/browser-help.html#options");
  p.els["app-options"].click();
  await settle();
  assert.ok(p.asked.includes("open-options"));
  plain(p);
  // DDM older than the extension: installed, with how to update it below.
  p = await at({ connected: true, why: "update-app", app: "0.5.0" });
  assert.ok(p.els.hero.classList.contains("ok") && !p.els["toggle-row"].hidden);
  assert.equal(noteText(p.els.notes.children[0]), `${english("status_update_app")} ${english("page_update_app_how")}`);
  // Another DDM chosen: where downloads go, and the switch.
  p = await at({ connected: true, why: null, app: "0.6.5", remote: "https://nas.test:8463/" });
  assert.equal(p.els.headline.textContent, english("page_remote_title"));
  assert.equal(p.els.lead.textContent, english("page_remote_lead", ["https://nas.test:8463/"]));
  assert.ok(!p.els["toggle-row"].hidden && p.els.hero.classList.contains("ok"));
  // Two copies: this one stands aside; Remove this copy asks the browser to remove it.
  p = await at({ connected: true, duplicate: "store", app: "0.6.5" });
  assert.equal(p.els.headline.textContent, english("page_duplicate_title"));
  assert.deepEqual(buttons(p), ["remove", "extensions"]);
  assert.ok(p.els["toggle-row"].hidden);
  assert.equal(p.els.help.href, "https://dannex.kavangi.co.ke/help/browser-help.html#two-copies");
  p.els.remove.click();
  await settle();
  assert.deepEqual(p.opened.at(-1), ["uninstall", { showConfirmDialog: true }]);
  p.els.extensions.click();
  assert.equal(p.opened.at(-1), "chrome://extensions/?id=ours");
  plain(p);
  ok("the status page: not running, blocked, too old, too large, off in DDM, update DDM, another DDM, two copies");
}

// The status page's notes: DDM newer (the store's copy checks for updates, the unpacked one
// reloads), the Chrome Web Store's listing for the unpacked copy, Firefox's temporary add-on,
// limited site access (Allow on all sites asks the browser), private windows, and the last
// download the browser kept, with why (#208).
{
  const notes = async (s, nav) => {
    const page = runPage("install.js", { answer: () => ({ connected: true, app: "0.7.0", version: "0.6.5", browser: "chromium", ...s }), nav });
    await settle();
    return { page, texts: page.els.notes.children.map((li) => noteText(li)), buttons: page.els.notes.children.flatMap((li) => li.children.filter((c) => c.children && c.children.length).flatMap((row) => row.children)), links: page.els.notes.children.flatMap((li) => li.children.filter((c) => c.tag === "a")) };
  };
  let n = await notes({ behind: true, copy: "store" });
  assert.deepEqual(n.texts, [`${english("page_behind", ["0.7.0"])} ${english("page_behind_store")}`]);
  // Asked of the store once however often it is pressed, the button busy until it answers.
  {
    const checks = [];
    const answers = [];
    const runtime = { requestUpdateCheck: () => (checks.push(1), new Promise((done) => answers.push(done))) };
    const page = runPage("install.js", { answer: () => ({ connected: true, app: "0.7.0", version: "0.6.5", browser: "chromium", behind: true, copy: "store" }), runtime });
    await settle();
    const li = page.els.notes.children[0];
    const b = li.children.find((c) => c.children.length).children[0];
    b.click();
    b.click();
    assert.equal(checks.length, 1, "asked once");
    assert.ok(b.classList.contains("busy"));
    answers[0]({ status: "no_update" });
    await settle();
    assert.ok(!b.classList.contains("busy"));
    assert.ok(li.children.some((c) => c.textContent === english("page_up_to_date")));
  }
  n = await notes({ behind: true, copy: "unpacked" });
  assert.equal(n.buttons[0].textContent, english("page_reload"));
  n.buttons[0].click();
  assert.ok(n.page.opened.includes("reload"));
  n = await notes({ store: "https://chromewebstore.google.com/detail/dannex-download-manager/plmckdlgphkcfkifahbkonbibfedckih", copy: "unpacked" });
  assert.deepEqual(n.texts, [english("page_store")]);
  n.buttons[0].click();
  assert.equal(n.page.opened.at(-1), "https://chromewebstore.google.com/detail/dannex-download-manager/plmckdlgphkcfkifahbkonbibfedckih");
  n = await notes({ temporary: true, browser: "firefox" }, { platform: "Win32", userAgent: "Firefox/145.0" });
  assert.deepEqual(n.texts, [english("page_temporary")]);
  assert.deepEqual([n.links[0].textContent, n.links[0].href], [english("page_learn_more"), "https://dannex.kavangi.co.ke/help/browser-help.html#firefox-temporary"]);
  n = await notes({ allSites: false });
  n.buttons[0].click();
  assert.deepEqual(n.page.opened.at(-1), ["request", { origins: ["<all_urls>"] }]);
  n = await notes({ incognito: false });
  assert.deepEqual(n.texts, [`${english("page_private")} ${english("page_private_chromium")}`]);
  n = await notes({ incognito: false, browser: "firefox" }, { platform: "Win32", userAgent: "Firefox/145.0" });
  assert.deepEqual([n.texts[0], n.buttons.length], [`${english("page_private")} ${english("page_private_firefox")}`, 0], "Firefox: no page to open");
  n = await notes({ declined: { why: "file-type", name: "report.xyz", site: "x.test", at: 1 } });
  assert.deepEqual(n.texts, [`${english("popup_declined", ["report.xyz"])} ${english("declined_file_type")}`]);
  n = await notes({ declined: { why: "site-access", name: "", site: "", at: 1 } });
  assert.deepEqual(n.texts, [`${english("popup_declined_unnamed")} ${english("declined_site_access")}`]);
  n = await notes({ declined: { why: "a-reason-from-later", name: "a.zip", site: "x.test", at: 1 } });
  assert.deepEqual(n.texts, [], "a reason this version can't name: nothing");
  n = await notes({ captureOff: "browser", declined: { why: "browser", name: "a.zip", site: "x.test", at: 1 } });
  assert.deepEqual(n.texts, [], "off in DDM: the headline says it already");
  n = await notes({ connected: false, why: "not-installed", allSites: false, incognito: false, declined: { why: "small", name: "a.zip", at: 1 } });
  assert.deepEqual(n.texts, [], "DDM not there: the one thing to do, nothing else");
  n = await notes({});
  assert.deepEqual(n.texts, [], "nothing more to say");
  ok("the status page's notes: an update, the store's copy, temporary, site access, private windows, the last download kept");
}

// The options page, as small as it can be: the switch follows the toolbar button's (`paused`); a
// line only when something is wrong (with the way to the status page) or downloads go to another
// DDM; under More, the proxy switch and Send downloads to; the Chrome Web Store's page offered to
// the unpacked copy once listed, never otherwise; nothing that opens DDM, no keys hint, no media
// names.
{
  const page = runPage("options.js", { answer: (m) => (m.type === "state" ? { connected: true, app: "0.6.5", version: "0.6.5", paused: true, copy: "unpacked", store: "https://chromewebstore.google.com/detail/dannex-download-manager/plmckdlgphkcfkifahbkonbibfedckih" } : { ok: true }) });
  await settle();
  assert.equal(page.els.take.checked, false);
  assert.ok(!page.els.store.hidden);
  assert.ok(page.els.status.hidden, "all well: no line");
  for (const gone of ["open", "app-options", "panel", "keys-hint", "media-title-name", "credit"]) assert.equal(page.els[gone], undefined, `no #${gone}`);
  const plain = runPage("options.js", { answer: (m) => (m.type === "state" ? { connected: true, app: "0.6.5", version: "0.6.5", paused: false } : { ok: true }) });
  await settle();
  assert.ok(plain.els.take.checked && plain.els.store.hidden && plain.els.status.hidden);
  assert.ok(!(plain.els.more && plain.els.more.open), "More closed");
  assert.equal(plain.els.version.textContent, "Dannex Download Manager 0.6.5");
  assert.deepEqual([plain.els.help.href, plain.els.support.href], ["https://dannex.kavangi.co.ke/help/browser-help.html", "https://github.com/sponsors/Riskraptor"]);
  // Pair: busy until the other DDM answers (it may take seconds), asked once, then what it said.
  {
    let reply;
    const page = runPage("options.js", { answer: (m) => (m.type === "state" ? { connected: true, version: "0.6.5", paused: false } : m.type === "remote-pair" ? { ok: false, why: "wrong-code" } : { ok: true }) });
    const real = page.api.runtime.sendMessage;
    page.api.runtime.sendMessage = async (m) => {
      if (m.type === "remote-pair") await new Promise((done) => (reply = done));
      return real(m);
    };
    await settle();
    const pair = page.els["remote-pair"];
    pair.click();
    pair.click();
    await settle();
    assert.ok(pair.classList.contains("busy") && page.els["remote-said"].hidden);
    reply();
    await settle();
    assert.equal(page.asked.filter((x) => x === "remote-pair").length, 1, "asked once");
    assert.ok(!pair.classList.contains("busy") && !page.els["remote-said"].hidden);
    assert.equal(page.els["remote-said"].textContent, english("remote_wrong_code"));
  }
  // Turned off here: the toolbar button's switch.
  plain.els.take.checked = false;
  await plain.els.take.fire("change", { target: { checked: false } });
  await settle();
  assert.deepEqual(plain.sent.find((m) => m.type === "pause"), { type: "pause", paused: true });
  // Turned off by the toolbar button meanwhile (a change in storage): the page follows from the
  // change itself, without asking DDM again; only a new status asks.
  const states = () => plain.asked.filter((t) => t === "state").length;
  const asked = states();
  await plain.changed({ paused: { oldValue: false, newValue: true } });
  assert.equal(plain.els.take.checked, false);
  await plain.changed({ paused: { oldValue: true, newValue: false } });
  assert.ok(plain.els.take.checked && plain.els.status.hidden);
  await plain.changed({ menus: { newValue: "x" }, declined: { newValue: null } });
  assert.equal(states(), asked, "nothing asked of DDM for those");
  await plain.changed({ status: { oldValue: { why: null }, newValue: { why: "not-installed" } } });
  assert.equal(states(), asked + 1, "a new status: asked");
  await plain.changed({ remote: { oldValue: null, newValue: { url: "https://nas.test:8463/", token: "t" } } });
  assert.equal(states(), asked + 2, "another DDM paired: asked");
  // DDM not reached: a line says so, with the way to the status page.
  const missing = runPage("options.js", { answer: () => ({ connected: false, why: "not-installed", version: "0.6.5", paused: false }) });
  await settle();
  assert.ok(!missing.els.status.hidden && missing.els.status.classList.contains("bad"));
  assert.equal(missing.els["status-text"].textContent, "Dannex Download Manager isn't installed");
  assert.ok(!missing.els["status-page"].hidden);
  // Another DDM: where downloads go, More open on it.
  const remote = runPage("options.js", { answer: () => ({ connected: true, why: null, version: "0.6.5", paused: false, remote: "https://nas.test:8463/" }) });
  await settle();
  assert.ok(!remote.els.status.hidden && remote.els.status.classList.contains("ok") && remote.els["status-page"].hidden);
  assert.equal(remote.els["status-text"].textContent, english("status_remote", ["https://nas.test:8463/"]));
  assert.ok(remote.els.more.open && remote.els["to-remote"].checked);
  ok("the options page: the switch, a line only when needed, More; the store's page for the unpacked copy only");
}

// The options page's own words, as a person reads them: plain, no developer's words.
{
  const read = (f) => readFileSync(new URL(`../../../extension/${f}`, import.meta.url), "utf8");
  for (const page of ["options.html", "install.html"]) {
    for (const [, k] of read(page).matchAll(/data-i18n(?:-placeholder)?="(\w+)"/g)) {
      assert.ok(!TECHNICAL.test(k === "name" ? "" : english(k)), `${page}: ${k}: ${english(k)}`);
    }
  }
  for (const k of Object.keys(pageEnglish).filter((k) => /^(status|page|tip|click|toolbar|options|declined|popup)_/.test(k))) {
    assert.ok(!TECHNICAL.test(english(k, ["https://nas.test/", "x"])), `${k}: ${english(k)}`);
  }
  ok("the extension's words: plain, no developer's words");
}
