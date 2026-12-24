// ---- the links of every open tab (open-tabs.js) ------------------------------------------------
// One message for each tab, in the tabs' order, the tabs without a link too; only web pages, only
// of the sites chosen in DDM, private windows apart; a sleeping tab woken and put back; a file a
// tab shows; the tabs taken from closed, never another.
import assert from "node:assert/strict";
import { fakeApi, load, settle, natives, serve, ok, remoteAsked } from "./harness.mjs";
import { button, toolbarItems } from "./helpers.mjs";

// A browser with `open` tabs, each `{id, url, title, page: {links, texts}, type, ...}` (`page`
// a function: read when asked; none: a page extensions may not read). `rules`: what DDM says.
function browser(open, rules = { tabSites: "" }, more = {}) {
  const menu = ["link", "selected", "all", "images", "media", ...("tabSites" in rules ? ["tabs"] : [])];
  const made = fakeApi({ firefox: false, rules: { menu, ...rules }, tabs: Object.fromEntries(open.map((t) => [t.id, t])), ...more });
  const { api, calls, listeners } = made;
  api.tabs.query = async () => open.map(({ page, type, ...t }) => ({ incognito: false, ...t }));
  // Plain copies: what the sandbox makes has its own prototypes.
  const note = (...c) => calls.push(JSON.parse(JSON.stringify(c)));
  api.tabs.remove = async (ids) => note("close", ids);
  api.tabs.create = async (t) => note("new-tab", t);
  api.tabs.reload = async (id) => {
    note("reload", id);
    setTimeout(() => listeners.tabUpdated(id, { status: "complete" }, open.find((t) => t.id === id)), 0);
  };
  api.tabs.discard = async (id) => {
    note("discard", id);
    return { id: id + 100 };
  };
  const other = api.scripting.executeScript;
  api.scripting.executeScript = async (q) => {
    const tab = open.find((t) => t.id === q.target.tabId);
    if (q.func.name === "shownType") {
      if (!tab.page) throw new Error("Cannot access contents of the page");
      return [{ result: tab.type || "text/html" }];
    }
    if (q.func.name === "pageLinks") return [{ result: typeof tab.page === "function" ? await tab.page() : tab.page }];
    return other(q);
  };
  return made;
}
const page = (...links) => ({ links, texts: links.map((_, i) => `Link ${i + 1}`) });
const tabsSent = (calls) => natives(calls).filter((m) => m.tab);
const start = async (made) => {
  const g = load(made.api, false);
  made.listeners.startup();
  await settle();
  return g;
};
const gather = async (made, tab = { id: 1, url: "https://a.test/", incognito: false }) => {
  await made.listeners.menu({ menuItemId: "mdm-tabs", pageUrl: tab.url }, tab);
  await settle();
};

// The two menus have it once DDM says it takes the tabs' links; an older DDM's don't.
{
  const made = browser([]);
  await start(made);
  assert.ok(toolbarItems(made.calls).includes("mdm-toolbar-tabs"));
  assert.ok(made.calls.some((c) => c[0] === "menu-item" && c[1].id === "mdm-tabs"));
  assert.ok(toolbarItems(made.calls).length <= 6, "Chromium shows six at most");
  const older = browser([], {});
  await start(older);
  assert.ok(!older.calls.some((c) => c[0] === "menu-item" && /-tabs$/.test(c[1].id)), "an older DDM");
  ok("open tabs: in both menus, for a DDM that takes them");
}

// A message for each tab, in their order; the browser's own pages and private windows are left
// out; a page the extension may not read counts, without links.
{
  const made = browser([
    { id: 1, url: "https://a.test/files", title: "A", page: page("https://a.test/1.zip", "https://a.test/2.zip") },
    { id: 2, url: "chrome://settings", title: "Settings" },
    { id: 3, url: "https://secret.test/", title: "Private", incognito: true, page: page("https://secret.test/x.zip") },
    { id: 4, url: "https://b.test/", title: "B", page: { links: [], texts: [] } },
    { id: 5, url: "https://store.test/", title: "Store" },
  ]);
  await start(made);
  await gather(made);
  const sent = tabsSent(made.calls);
  assert.deepEqual(
    sent.map((m) => [m.tab.id, m.tab.title, m.tab.done, m.tab.of, m.referrer, m.links.length, m.private]),
    [
      [1, "A", 1, 3, "https://a.test/files", 2, false],
      [4, "B", 2, 3, "https://b.test/", 0, false],
      [5, "Store", 3, 3, "https://store.test/", 0, false],
    ],
  );
  assert.deepEqual(sent[0].texts, ["Link 1", "Link 2"]);
  assert.equal(new Set(sent.map((m) => m.tab.batch)).size, 1);
  assert.equal(button(made.calls).title, "tip_on", "the button is itself again");
  // Asked in a private window: that window's tabs alone.
  await gather(made, { id: 3, url: "https://secret.test/", incognito: true });
  const secret = tabsSent(made.calls).slice(3);
  assert.deepEqual(secret.map((m) => [m.tab.id, m.tab.of, m.private]), [[3, 1, true]]);
  ok("open tabs: one message a tab, in order; private windows apart");
}

// Only the sites chosen in DDM, their subdomains with them; none of them open: said on the button.
{
  const open = [
    { id: 1, url: "https://mail.test/", title: "Mail", page: page("https://mail.test/logout") },
    { id: 2, url: "https://www.files.test/a", title: "Files", page: page("https://files.test/a.zip") },
    { id: 3, url: "https://notfiles.test/", title: "Other", page: page("https://notfiles.test/b.zip") },
  ];
  const made = browser(open, { tabSites: "files.test *.host.test" });
  await start(made);
  await gather(made);
  assert.deepEqual(tabsSent(made.calls).map((m) => m.tab.id), [2]);
  const none = browser(open, { tabSites: "nowhere.test" });
  await start(none);
  await gather(none);
  assert.equal(tabsSent(none.calls).length, 0);
  assert.deepEqual([button(none.calls).badge, button(none.calls).title], ["–", "toolbar_no_tabs"]);
  ok("open tabs: only of the sites chosen in DDM");
}

// A tab showing a file is that file's link; so is one that can't be read whose address names a
// file DDM takes. A sleeping tab comes last: loaded, read, put back to sleep, and named by the
// number it has then.
{
  const made = browser([
    { id: 1, url: "https://a.test/asleep", title: "Asleep", discarded: true, page: page("https://a.test/late.zip") },
    { id: 2, url: "https://a.test/manual", title: "Manual", type: "application/pdf", page: page() },
    { id: 3, url: "https://a.test/book.pdf", title: "Book" },
  ]);
  await start(made);
  await gather(made);
  assert.deepEqual(tabsSent(made.calls).map((m) => [m.tab.id, m.links]), [
    [2, ["https://a.test/manual"]],
    [3, ["https://a.test/book.pdf"]],
    [101, ["https://a.test/late.zip"]],
  ]);
  const woken = made.calls.filter((c) => c[0] === "reload" || c[0] === "discard");
  assert.deepEqual(woken, [["reload", 1], ["discard", 1]]);
  // A sleeping tab whose address names a file DDM takes: that file's link, never loaded again (it
  // would be a download of its own), in Firefox neither (no tab of ours for it).
  for (const firefox of [false, true]) {
    const sleeper = browser([{ id: 5, url: "https://a.test/report.pdf?v=2", title: "Report", discarded: true, page: page() }], { tabSites: "" }, { firefox });
    sleeper.api.tabs.update = async (...a) => sleeper.calls.push(["go", ...a]);
    await start(sleeper);
    await gather(sleeper);
    assert.deepEqual(tabsSent(sleeper.calls).map((m) => [m.tab.id, m.links]), [[5, ["https://a.test/report.pdf?v=2"]]]);
    assert.ok(!sleeper.calls.some((c) => ["reload", "discard", "new-tab", "go"].includes(c[0])), firefox ? "Firefox" : "Chromium");
  }
  ok("open tabs: a file's tab, and a sleeping one put back to sleep; a sleeping file sleeps on");
}

// Firefox leaves a sleeping tab an extension reloads at an empty page: there it sleeps on, never
// touched, and its page is read in one silent tab beside it, which goes without a trace.
{
  const open = [
    { id: 1, windowId: 7, url: "https://a.test/one", title: "One", discarded: true, page: page("https://a.test/1.zip") },
    { id: 2, windowId: 7, url: "https://a.test/two", title: "Two", discarded: true, page: page("https://a.test/2.zip") },
    { id: 3, windowId: 7, url: "https://a.test/three", title: "Three", discarded: true, page: page("https://a.test/3.zip") },
    { id: 4, windowId: 7, url: "https://a.test/work", title: "Work", discarded: true, cookieStoreId: "firefox-container-2", page: page("https://a.test/4.zip") },
  ];
  const made = browser(open, { tabSites: "" }, { firefox: true });
  const { api, calls, listeners } = made;
  let next = 50;
  const ours = [];
  api.tabs.create = async (t) => {
    const tab = { ...t, id: next++, incognito: false };
    ours.push(tab);
    open.push(tab);
    calls.push(["new-tab", { ...t }]);
    return tab;
  };
  api.tabs.update = async (id, change) => {
    calls.push(["go", id, { ...change }]);
    const tab = open.find((t) => t.id === id);
    const from = open.find((t) => t.url === change.url && t.id !== id);
    Object.assign(tab, { url: change.url, page: from && from.page });
    setTimeout(() => {
      // The empty page a new tab begins with is ready first: its address isn't an extension's to see.
      listeners.tabUpdated(id, { status: "complete" }, { id, status: "complete" });
      if (change.url !== "about:blank") listeners.tabUpdated(id, { status: "complete" }, { ...tab });
    }, 0);
  };
  await start(made);
  await gather(made);
  for (let i = 0; i < 20; i++) await settle();
  assert.deepEqual(tabsSent(calls).map((m) => [m.tab.id, m.links]), [
    [1, ["https://a.test/1.zip"]],
    [2, ["https://a.test/2.zip"]],
    [3, ["https://a.test/3.zip"]],
    [4, ["https://a.test/4.zip"]],
  ]);
  assert.ok(!calls.some((c) => c[0] === "reload" || c[0] === "discard"), "the sleeping tabs are left alone");
  const went = calls.filter((c) => c[0] === "go");
  assert.ok(went.every((c) => c[1] >= 50 && c[2].loadReplace), "only our own tab goes anywhere");
  assert.ok(went.filter((c) => c[2].url !== "about:blank").every((c) => c[2].muted), "and says nothing");
  assert.ok(ours.length <= 3, "a tab of ours is used again");
  assert.ok(ours.every((t) => !t.active && t.windowId === 7), "behind the person's, in their window");
  assert.equal(ours.filter((t) => t.cookieStoreId === "firefox-container-2").length, 1, "a container's page in its container");
  const last = (id) => went.filter((c) => c[1] === id).pop()[2].url;
  assert.ok(ours.every((t) => last(t.id) === "about:blank"), "empty before it is closed: not in the tabs closed lately");
  assert.deepEqual(calls.filter((c) => c[0] === "close").flatMap((c) => c[1]).sort(), ours.map((t) => t.id).sort());
  ok("open tabs: in Firefox a sleeping tab sleeps on, its page read beside it");
}

// DDM asks: read them (nothing open: it is told so), stop, close. Closed: only tabs read here,
// still at their address, not pinned; the last ones after a new tab.
{
  const open = [
    { id: 1, url: "https://a.test/1", title: "1", page: page("https://a.test/1.zip") },
    { id: 2, url: "https://a.test/2", title: "2", page: page("https://a.test/2.zip"), pinned: true },
    { id: 3, url: "https://a.test/3", title: "3", page: page("https://a.test/3.zip") },
    { id: 4, url: "chrome://newtab/", title: "New tab" },
  ];
  const made = browser(open);
  const g = await start(made);
  const push = async (tabs) => {
    g.portMessage({ push: "tabs", tabs });
    await settle();
  };
  await push({ do: "gather" });
  const sent = tabsSent(made.calls);
  assert.equal(sent.length, 3);
  const { batch } = sent[0].tab;
  await push({ do: "close", batch: "another", tabs: [1] });
  assert.ok(!made.calls.some((c) => c[0] === "close"), "a reading it never made");
  open[2].url = "https://a.test/elsewhere";
  await push({ do: "close", batch, tabs: [1, 2, 3, 4] });
  assert.deepEqual(made.calls.filter((c) => c[0] === "close"), [["close", [1]]]);
  assert.ok(!made.calls.some((c) => c[0] === "new-tab"));
  open.splice(1, 3);
  await push({ do: "close", batch, tabs: [1] });
  assert.deepEqual(made.calls.filter((c) => ["close", "new-tab"].includes(c[0])).slice(-2), [["new-tab", {}], ["close", [1]]]);
  open.length = 0;
  await push({ do: "gather" });
  const last = tabsSent(made.calls).at(-1).tab;
  assert.deepEqual([last.done, last.of], [0, 0], "no tab: DDM waits for nothing");
  // Stopped: no message more.
  let go;
  open.push({ id: 7, url: "https://a.test/7", title: "7", page: page("https://a.test/7.zip") });
  open.push({ id: 8, url: "https://a.test/8", title: "8", page: () => new Promise((r) => (go = r)) });
  const before = tabsSent(made.calls).length;
  await push({ do: "gather" });
  const now = tabsSent(made.calls);
  assert.equal(now.length, before + 1);
  await push({ do: "stop", batch: now.at(-1).tab.batch });
  go(page("https://a.test/8.zip"));
  await settle();
  assert.equal(tabsSent(made.calls).length, before + 1);
  ok("open tabs: read, stopped and closed as DDM asks");
}

// Downloads going to another DDM: its links are ticked here, one page for all the tabs.
{
  serve({});
  const made = browser([
    { id: 1, url: "https://a.test/1", title: "1", page: page("https://a.test/1.zip") },
    { id: 2, url: "https://a.test/2", title: "2", page: page("https://a.test/2.zip") },
  ]);
  made.store.remote = { url: "https://server.test:8463/", token: "t" };
  await start(made);
  const asked = remoteAsked.length;
  await gather(made);
  const opened = made.calls.filter((c) => c[0] === "new-tab");
  assert.equal(opened.length, 1);
  assert.match(opened[0][1].url, /links\.html#/);
  assert.equal(tabsSent(made.calls).length, 0);
  assert.equal(remoteAsked.length, asked, "nothing sent before it is ticked");
  ok("open tabs: for another DDM, one list in the browser");
}
