// What the background keeps of the browser's own requests, by address: forms, the way a link went
// (its redirects and their sites' cookies), the page it was started from, Alt+click.
import assert from "node:assert/strict";
import { fakeApi, load, settle, natives, notices, steps, ok } from "./harness.mjs";

const FORM = { formData: { item: ["7"], pay: ["yes"] } };
const last = (calls) => natives(calls).at(-1);
// A download as Chromium offers it, once the file's name is known.
async function offered(listeners, item) {
  let name;
  listeners.determining({ id: 1, filename: "a.zip", ...item }, (s) => (name = s));
  await settle();
  return name;
}

// A form is posted again for the file it was answered with, and for nothing else: not for a plain
// link to the same address, a right-clicked one, the next download, nor once it was answered with
// a page.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const url = "https://shop.test/order";
  const post = (id) => listeners.beforeRequest({ method: "POST", type: "main_frame", url, requestId: id, tabId: 4, requestBody: FORM });
  const get = (id, type = "main_frame") => listeners.beforeRequest({ method: "GET", type, url, requestId: id, tabId: 4 });
  post("1");
  await offered(listeners, { url });
  assert.equal(last(calls).post, "item=7&pay=yes", "the form's own file");
  await offered(listeners, { url });
  assert.equal(last(calls).post, undefined, "one form, one download");
  post("2");
  get("3");
  await offered(listeners, { url });
  assert.equal(last(calls).post, undefined, "the same address opened by a plain link");
  post("4");
  get("5", "other");
  await offered(listeners, { url });
  assert.equal(last(calls).post, undefined, "the same address saved by a link's own download");
  post("6");
  await listeners.menu({ menuItemId: "mdm-link", linkUrl: url, pageUrl: "https://shop.test/" }, { incognito: false });
  await settle();
  assert.deepEqual([last(calls).explicit, last(calls).post], [true, undefined], "the same address from the right-click menu");
  post("7");
  listeners.responseStarted({ requestId: "7", type: "main_frame", tabId: 4, frameId: 0, statusCode: 200, url, responseHeaders: [{ name: "Content-Type", value: "text/html" }] });
  await offered(listeners, { url });
  assert.equal(last(calls).post, undefined, "answered with a page: done");
  ok("a form is posted again for its own file only, once");
}

// A form whose answer leads on to the file ("303 See Other"): the file is asked for there, the
// form is not sent again. One sent on with its body (307) is posted where it started.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const form = "https://shop.test/export";
  const file = "https://shop.test/files/9.zip";
  const cdn = "https://cdn.test/9.zip";
  const step = (method, url, id, from) => {
    if (from) listeners.beforeRedirect({ requestId: id, url: from, redirectUrl: url, type: "main_frame", tabId: 4 });
    listeners.beforeRequest({ method, type: "main_frame", url, requestId: id, tabId: 4, ...(method === "POST" ? { requestBody: FORM } : {}) });
  };
  step("POST", form, "1");
  step("GET", file, "1", form);
  step("GET", cdn, "1", file);
  await offered(listeners, { url: form, finalUrl: cdn });
  assert.deepEqual([last(calls).url, last(calls).finalUrl, last(calls).post], [file, cdn, undefined]);
  step("POST", form, "2");
  step("POST", file, "2", form);
  await offered(listeners, { url: form, finalUrl: file });
  assert.deepEqual([last(calls).url, last(calls).finalUrl, last(calls).post], [form, file, "item=7&pay=yes"]);
  // Firefox names the last address only, and the request the answer is of.
  const ff = fakeApi({ firefox: true });
  load(ff.api, true);
  await settle();
  const go = (method, url, id, from) => {
    if (from) ff.listeners.beforeRedirect({ requestId: id, url: from, redirectUrl: url, type: "main_frame", tabId: 4 });
    ff.listeners.beforeRequest({ method, type: "main_frame", url, requestId: id, tabId: 4, ...(method === "POST" ? { requestBody: FORM } : {}) });
  };
  const answered = (method, url, id) =>
    ff.listeners.headersReceived({
      method,
      type: "main_frame",
      url,
      requestId: id,
      tabId: 4,
      statusCode: 200,
      responseHeaders: [
        { name: "Content-Type", value: "application/zip" },
        { name: "Content-Disposition", value: "attachment; filename=a.zip" },
      ],
    });
  go("POST", form, "1");
  go("GET", file, "1", form);
  go("GET", cdn, "1", file);
  assert.deepEqual(JSON.parse(JSON.stringify(await answered("GET", cdn, "1"))), { cancel: true });
  assert.deepEqual([last(ff.calls).url, last(ff.calls).finalUrl, last(ff.calls).post], [file, cdn, undefined]);
  go("POST", form, "2");
  await answered("POST", form, "2");
  assert.deepEqual([last(ff.calls).url, last(ff.calls).post], [form, "item=7&pay=yes"]);
  ok("a form that led on to its file isn't sent again");
}

// A player's own request with a body, led on to an address asked for without it: no body there.
{
  const { api, listeners } = fakeApi({ firefox: false });
  const g = load(api, false);
  const ask = "https://api.test/play";
  const song = "https://cdn.test/s.mp3";
  const sent = (method, url) => listeners.sendHeaders({ requestId: "1", method, type: "media", url, tabId: 4, requestHeaders: [{ name: "X-Site", value: "1" }] });
  listeners.beforeRequest({ requestId: "1", method: "POST", type: "media", url: ask, tabId: 4, requestBody: FORM });
  sent("POST", ask);
  sent("GET", song);
  listeners.responseStarted({ requestId: "1", type: "media", tabId: 4, frameId: 0, statusCode: 200, url: song, responseHeaders: [{ name: "Content-Type", value: "audio/mpeg" }] });
  await settle();
  assert.equal(g.sentFor(song).post, undefined);
  assert.equal(g.sentFor(ask).post.body, "item=7&pay=yes");
  ok("a player's request led on without its body is kept without it");
}

// A link that goes by a sign-in to a file server: the cookies of every site on the way go along,
// each under its own domain, with those a request carried. A link that stays on its site sends its
// Cookie header alone.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  api.cookies.getAll = async ({ url }) => {
    const host = new URL(url).hostname;
    return [{ name: "c", value: host.split(".")[0], domain: host, hostOnly: true, path: "/", secure: true }];
  };
  load(api, false);
  const way = ["https://site.test/get?id=1", "https://login.test/check", "https://files.test/1.zip"];
  listeners.beforeRequest({ method: "GET", type: "main_frame", url: way[0], requestId: "1", tabId: 4 });
  for (const i of [1, 2]) {
    listeners.beforeRedirect({ requestId: "1", url: way[i - 1], redirectUrl: way[i], type: "main_frame", tabId: 4 });
    listeners.beforeRequest({ method: "GET", type: "main_frame", url: way[i], requestId: "1", tabId: 4 });
  }
  listeners.sendHeaders({ requestId: "1", url: way[2], tabId: 4, frameId: 0, type: "main_frame", requestHeaders: [{ name: "Cookie", value: "c=files; part=p1" }] });
  listeners.responseStarted({ requestId: "1", type: "main_frame", tabId: 4, frameId: 0, statusCode: 200, url: way[2], responseHeaders: [{ name: "Content-Type", value: "application/zip" }] });
  await offered(listeners, { url: way[0], finalUrl: way[2] });
  const m = last(calls);
  assert.deepEqual([m.url, m.finalUrl, m.cookies], [way[0], way[2], "c=site"]);
  assert.deepEqual(
    m.cookieJar.map((c) => `${c.domain} ${c.name}=${c.value}`).sort(),
    ["files.test c=files", "files.test part=p1", "login.test c=login", "site.test c=site"],
  );
  await offered(listeners, { url: "https://site.test/b.zip", finalUrl: "https://site.test/files/b.zip", filename: "b.zip" });
  assert.deepEqual([last(calls).cookies, last(calls).cookieJar], ["c=site", undefined]);
  ok("the cookies of every site a link goes through are handed over");
}

// The page a download was started from goes with it (for a new address later), never a private
// window's, nor the page the tab showed when an address was typed.
{
  const page = "https://site.test/software/tool.html";
  const tabs = { 4: { id: 4, url: page }, 5: { id: 5, url: "", openerTabId: 4 } };
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs });
  load(api, false);
  const url = "https://cdn.test/tool.zip";
  const from = async (d, item = {}) => {
    listeners.beforeRequest({ method: "GET", type: "main_frame", url, requestId: String(Math.random()), tabId: 4, ...d });
    await offered(listeners, { url, filename: "tool.zip", referrer: "https://site.test/", ...item });
    return last(calls).pageUrl;
  };
  assert.equal(await from({ initiator: "https://site.test" }), page);
  assert.equal(await from({ initiator: "https://site.test", tabId: 5 }), page, "a link opened in a new tab");
  assert.equal(await from({}), undefined, "an address typed");
  assert.equal(await from({ initiator: "https://site.test" }, { incognito: true }), undefined, "a private window's");
  ok("a download goes with the page it was started from");
}

// A site left to the browser is left alone for the files its pages lead to on another server too,
// however the browser says where they come from; the status page hears which rule it was.
{
  const tabs = { 4: { id: 4, url: "https://www.left.test/files" } };
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs, rules: { excludedSites: "left.test other.test. *. * cdn*.wild.test" } });
  load(api, false);
  const url = "https://files.cdn.test/a.zip";
  await offered(listeners, { url, referrer: "https://www.left.test/" });
  assert.deepEqual(notices(calls).at(-1), { why: "page-site", name: "a.zip", site: "www.left.test" }, "by its referrer");
  listeners.beforeRequest({ method: "GET", type: "main_frame", url, requestId: "1", tabId: 9, initiator: "https://left.test" });
  await offered(listeners, { url });
  listeners.beforeRequest({ method: "GET", type: "main_frame", url, requestId: "2", tabId: 4, initiator: "https://frame.test" });
  await offered(listeners, { url });
  assert.deepEqual(natives(calls), [], "by who asked for it, by its tab's page");
  for (const own of ["https://left.test/a.zip", "https://dl.left.test/a.zip", "https://other.test/a.zip", "https://other.test./a.zip", "https://cdn12.wild.test/a.zip"]) {
    await offered(listeners, { url: own });
    assert.equal(notices(calls).at(-1).why, "site", own);
  }
  assert.deepEqual(natives(calls), []);
  for (const other of ["https://notleft.test/a.zip", "https://wild.test/a.zip"]) await offered(listeners, { url: other });
  assert.equal(natives(calls).length, 2);
  // The app's own refusal, by the rule it names.
  const app = fakeApi({ firefox: false, reply: { ok: false, why: "options", declined: "page-site" } });
  load(app.api, false);
  await offered(app.listeners, { url, referrer: "https://left.test/x" });
  assert.deepEqual([app.store.declined.why, app.store.declined.site], ["page-site", "left.test"]);
  ok("an excluded site counts for its files on other servers and for its subdomains");
}

// Alt+click: the download is the browser's under the link's own address, or once from the page it
// opened (a bot check's script) or in its tab; a later plain click is DDM's.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const alt = (url) => new Promise((r) => listeners.message({ type: "bypass", url }, { id: "ours", url: "https://site.test/", tab: { id: 4, url: "https://site.test/" } }, r));
  const link = "https://site.test/get/5";
  await alt(link);
  await offered(listeners, { url: "https://files.test/5.zip?token=1", referrer: `${link}?check=ok` });
  assert.equal(natives(calls).length, 0, "from the page the link opened");
  await offered(listeners, { url: "https://files.test/5.zip?token=1", referrer: link });
  assert.equal(natives(calls).length, 1, "that download only");
  await alt(link);
  listeners.beforeRequest({ method: "GET", type: "main_frame", url: "https://files.test/6.zip", requestId: "1", tabId: 4 });
  await offered(listeners, { url: "https://files.test/6.zip" });
  assert.equal(natives(calls).length, 1, "in the link's tab");
  await alt(link);
  listeners.beforeRequest({ method: "GET", type: "main_frame", url: "https://files.test/7.zip", requestId: "2", tabId: 8 });
  await offered(listeners, { url: "https://files.test/7.zip" });
  assert.equal(natives(calls).length, 2, "another tab's is DDM's");
  ok("Alt+click: the file behind a site's check is the browser's too");
}

// Files only their page can fetch stay the browser's.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  for (const url of ["https://web.telegram.org/k/stream/%7B%22dcId%22%3A2%7D.zip", "https://doc-0s-4k-apps-viewer.googleusercontent.com/viewer/secure/pdf/abc/def.zip"]) await offered(listeners, { url });
  assert.deepEqual(natives(calls), []);
  await offered(listeners, { url: "https://telegram.org/dl/app.zip" });
  assert.equal(natives(calls).length, 1);
  ok("Telegram Web's files and Drive's print preview stay the browser's");
}

// Chromium: a download another extension started is offered once the browser has its name, under
// that name; taken, the browser's is gone, refused it goes on.
{
  const other = { id: 5, url: "https://img.test/raw?id=1", filename: "raw.zip", byExtensionId: "other" };
  const run = async (reply) => {
    const { api, calls, listeners } = fakeApi({ firefox: false, reply });
    load(api, false);
    let answered = false;
    listeners.determining(other, () => (answered = true));
    assert.ok(answered, "answered at once: the browser names it");
    listeners.changed({ id: 5, filename: { previous: "", current: "C:\\dl\\Sets\\Holiday 2026.zip" } });
    await settle();
    return calls;
  };
  const taken = await run({ ok: true });
  assert.deepEqual(natives(taken).map((m) => m.filename), ["Holiday 2026.zip"]);
  assert.deepEqual(steps(taken), ["pause", "cancel", "erase"]);
  assert.deepEqual(steps(await run({ ok: false, why: "refused" })), ["pause", "resume"]);
  ok("a file another extension saves keeps the name it gave");
}
