// ---- Firefox for Android: DDM runs on computers, Dannex for Android is the phone's -------------
import assert from "node:assert/strict";
import { fakeApi, load, settle, ok } from "./harness.mjs";
import { button } from "./helpers.mjs";
import { runPage, english, shown } from "./status-page.mjs";

const ANDROID_PAGE = "https://dannex.kavangi.co.ke/android.html";

// Installed on Firefox for Android: the status page opens once and says so; no host asked (none
// can be there), no right-click menus, no rules; the toolbar button (the add-on's menu item) is
// grey with no badge, its tooltip says DDM runs on computers, its click opens the status page; a
// video's question "may the button show" is answered no, so no button shows over videos.
{
  const { api, calls, listeners } = fakeApi({ firefox: true, os: "android" });
  load(api, true);
  await listeners.installed({ reason: "install" });
  await settle();
  assert.deepEqual(calls.filter((c) => c[0] === "openTab").map((c) => c[1]), ["chrome-extension://ours/install.html"]);
  assert.ok(!calls.some((c) => c[0] === "menu-item"), "no right-click menus");
  const look = button(calls);
  assert.equal(look.title, "status_android\npage_lead_android");
  assert.match(look.icon, /icon-off/);
  assert.equal(look.badge, "");
  await listeners.toolbar({ id: 5, url: "https://x.test/" });
  await settle();
  assert.equal(calls.filter((c) => c[0] === "openTab").length, 2, "a click: the status page");
  const answer = await new Promise((r) =>
    listeners.message({ type: "panel" }, { id: "ours", url: "https://x.test/", frameId: 0, tab: { id: 9, url: "https://x.test/" } }, (v) => r(JSON.parse(JSON.stringify(v)))),
  );
  assert.equal(answer.on, false, "no button over videos");
  // A link clicked: left to the browser (nothing to send it to).
  listeners.created && listeners.created({ id: 8, url: "https://x.test/b.zip", filename: "/sdcard/Download/b.zip", totalBytes: 10, mime: "application/zip" });
  await settle();
  assert.ok(!calls.some((c) => c[0] === "native" || c[0] === "rules"), "no host asked");
  assert.ok(!calls.some((c) => c[0] === "cancel" || c[0] === "erase"), "the browser's download stays");
  // An update: nothing opens.
  const later = fakeApi({ firefox: true, os: "android" });
  load(later.api, true);
  await later.listeners.installed({ reason: "update" });
  await settle();
  assert.ok(!later.calls.some((c) => c[0] === "openTab" || c[0] === "native" || c[0] === "rules"));
  // Firefox on a computer: as before (the host asked).
  const desktop = fakeApi({ firefox: true, os: "linux" });
  load(desktop.api, true);
  await desktop.listeners.installed({ reason: "install" });
  await settle();
  assert.ok(desktop.calls.some((c) => c[0] === "rules") && desktop.calls.some((c) => c[0] === "menu-item"));
  ok("Firefox for Android: the status page once, no host, no menus, no button over videos");
}

// Dannex for Android on the same phone, once switched on: a file Firefox would download opens as
// a link only that app takes (Firefox asks first), with its address and name; never a private
// tab's or a form's (only the address goes), never several within Firefox's two seconds; the
// toolbar button says so. Off (as installed): everything stays in Firefox.
{
  const { api, calls, listeners } = fakeApi({ firefox: true, os: "android" });
  load(api, true);
  await settle();
  const own = { id: "ours", url: "chrome-extension://ours/options.html" };
  const ask = (m) => new Promise((r) => listeners.message(m, own, (v) => r(JSON.parse(JSON.stringify(v)))));
  const file = (url, more = {}) => ({
    requestId: `r-${url}`,
    method: "GET",
    url,
    type: "main_frame",
    tabId: 3,
    statusCode: 200,
    responseHeaders: [
      { name: "Content-Type", value: "application/zip" },
      { name: "Content-Disposition", value: 'attachment; filename="Lab file.zip"' },
      { name: "Content-Length", value: "4096" },
    ],
    ...more,
  });
  const caught = async (d) => JSON.parse(JSON.stringify((await listeners.headersReceived(d)) || {}));
  const opened = () => calls.filter((c) => c[0] === "openTab" && c[1].startsWith("intent:")).map((c) => c[1]);
  assert.deepEqual(await caught(file("https://dl.test/one.zip")), {}, "off: Firefox keeps it");
  assert.equal((await ask({ type: "status" })).phoneApp, false);
  await ask({ type: "phone-app", on: true });
  assert.equal((await ask({ type: "status" })).phoneApp, true);
  const look = button(calls);
  assert.equal(look.title, "status_phone\npage_lead_phone");
  assert.doesNotMatch(look.icon, /icon-off/, "in colour: working");
  assert.deepEqual(await caught(file("https://dl.test/a%20b/two.zip?x=1&y=2")), { cancel: true });
  const [link] = opened();
  assert.equal(
    link,
    "intent://add?url=https%3A%2F%2Fdl.test%2Fa%2520b%2Ftwo.zip%3Fx%3D1%26y%3D2&title=Lab%20file.zip#Intent;scheme=dannex;package=ke.co.kavangi.dannex;S.browser_fallback_url=https%3A%2F%2Fdannex.kavangi.co.ke%2Fandroid.html;end",
  );
  assert.ok(!calls.some((c) => c[0] === "native"), "no host asked");
  // A private tab's: Firefox keeps it.
  assert.deepEqual(await caught(file("https://dl.test/three.zip", { incognito: true })), {});
  // A form's (POST): its body can't go, so Firefox keeps it.
  listeners.beforeRequest && listeners.beforeRequest({ requestId: "r-https://dl.test/four.zip", method: "POST", url: "https://dl.test/four.zip", requestBody: { formData: { a: ["1"] } }, type: "main_frame", tabId: 3 });
  assert.deepEqual(await caught(file("https://dl.test/four.zip", { method: "POST" })), {});
  assert.equal(opened().length, 1);
  // Two at once: the second waits Firefox's two seconds.
  const at = Date.now();
  // (The script's timers of a second or more don't keep these tests running: this one does.)
  const alive = setInterval(() => {}, 100);
  await Promise.all([caught(file("https://dl.test/five.zip")), caught(file("https://dl.test/six.zip"))]);
  clearInterval(alive);
  assert.equal(opened().length, 3);
  assert.ok(Date.now() - at >= 2000, `one after the other (${Date.now() - at} ms)`);
  // Off again: Firefox keeps them.
  await ask({ type: "phone-app", on: false });
  assert.deepEqual(await caught(file("https://dl.test/seven.zip")), {});
  assert.equal(button(calls).title, "status_android\npage_lead_android");
  ok("Firefox for Android: downloads go to Dannex on this phone once switched on, never a private tab's");
}

// The status page on a phone: says DDM runs on Windows, Linux and macOS, offers Dannex for
// Android (the website's page), and nothing else: no download for a computer, no steps, no
// switch. Downloads sent to another DDM (#157) work from a phone: that page then.
{
  const page = runPage("install.js", { os: "android", answer: () => ({ connected: false, why: "not-installed", version: "0.6.5", browser: "firefox" }), nav: { platform: "Linux armv81", userAgent: "Mozilla/5.0 (Android 15; Mobile; rv:142.0) Gecko/142.0 Firefox/142.0" } });
  await settle();
  assert.equal(page.els.headline.textContent, english("status_android"));
  assert.equal(page.els.lead.textContent, english("page_lead_android"));
  assert.ok(!page.els.android.hidden);
  assert.equal(page.els["android-get"].href, ANDROID_PAGE);
  for (const id of ["toggle-row", "get", "steps", "retry", "remove"]) assert.ok(page.els[id].hidden, `#${id} hidden`);
  assert.equal(shown(page.els), `${english("status_android")} | ${english("page_lead_android")}`, "nothing else shown");
  const remote = runPage("install.js", { os: "android", answer: () => ({ connected: true, why: null, version: "0.6.5", browser: "firefox", remote: "https://nas.test:8463/", paused: false }) });
  await settle();
  assert.ok(remote.els.android.hidden, "another DDM: its page");
  assert.notEqual(remote.els.headline.textContent, english("status_android"));
  // A computer: no Android card.
  const desktop = runPage("install.js", { os: "win", answer: () => ({ connected: false, why: "not-installed", version: "0.6.5", browser: "firefox" }) });
  await settle();
  assert.ok(desktop.els.android.hidden && desktop.els["phone-row"].hidden);
  // Downloads handed to the phone's app: said, the switch on; switched there.
  const handing = runPage("install.js", { os: "android", answer: () => ({ connected: false, why: "not-installed", version: "0.6.5", browser: "firefox", phoneApp: true }) });
  await settle();
  assert.equal(handing.els.headline.textContent, english("status_phone"));
  assert.ok(!handing.els["phone-row"].hidden && handing.els["phone-app"].checked);
  await handing.els["phone-app"].fire("change", { target: { checked: false } });
  await settle();
  assert.deepEqual(handing.sent.find((m) => m.type === "phone-app"), { type: "phone-app", on: false });
  ok("the status page on Firefox for Android: Dannex for Android, its switch, nothing else");
}

// The options page on a phone: the same card instead of the "isn't installed" line.
{
  const page = runPage("options.js", { os: "android", answer: () => ({ connected: false, why: "not-installed", version: "0.6.5", paused: false }) });
  await settle();
  assert.ok(!page.els.android.hidden);
  assert.equal(page.els["android-get"].href, ANDROID_PAGE);
  assert.ok(page.els.status.hidden, "no line saying DDM isn't installed");
  const remote = runPage("options.js", { os: "android", answer: () => ({ connected: true, why: null, version: "0.6.5", paused: false, remote: "https://nas.test:8463/" }) });
  await settle();
  assert.ok(remote.els.android.hidden && !remote.els.status.hidden);
  const desktop = runPage("options.js", { answer: () => ({ connected: false, why: "not-installed", version: "0.6.5", paused: false }) });
  await settle();
  assert.ok(desktop.els.android.hidden && !desktop.els.status.hidden);
  ok("the options page on Firefox for Android: the card, not the missing line");
}
