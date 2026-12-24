// Many links at once (background/links.js): in parts when one message can't hold them, ticked in
// the browser for another DDM (links.html).
import assert from "node:assert/strict";
import { fakeApi, load, natives, ok, remoteAsked, serve, settle } from "./harness.mjs";
import { button, ownAsk } from "./helpers.mjs";
import { runPage } from "./status-page.mjs";

const PAGE = "https://big.test/list";
// "Download all links" on a page that has `links` (and `texts`).
async function downloadAll({ links, texts = links.map(() => ""), private: incognito = false, remote = null, reply, firefox = false }) {
  const tabs = { 9: { id: 9, url: PAGE, title: "List", incognito } };
  const { api, calls, listeners, store } = fakeApi({ firefox, tabs, ...(reply ? { reply } : {}) });
  const inPage = api.scripting.executeScript;
  api.scripting.executeScript = async (q) => (q.func && q.func.name === "pageLinks" ? [{ result: { links, texts } }] : inPage(q));
  load(api, firefox);
  await settle();
  store.remote = remote;
  await listeners.menu({ menuItemId: "mdm-all", pageUrl: PAGE, frameId: 0 }, tabs[9]);
  await settle();
  return { calls, listeners, store, sent: natives(calls).filter((m) => m.links) };
}

// A very big page: more than one message holds comes in parts the host reads (1 MB each), every
// link once, in the page's order, with its own text.
{
  const links = Array.from({ length: 20000 }, (_, i) => `https://big.test/files/${"x".repeat(60)}/${i}.zip`);
  const texts = links.map((_, i) => `Größe ${i}`);
  const { sent } = await downloadAll({ links, texts });
  assert.ok(sent.length > 1);
  for (const m of sent) {
    assert.ok(Buffer.byteLength(JSON.stringify(m)) < 1 << 20, "the host reads it");
    assert.equal(m.links.length, m.texts.length);
    assert.equal(m.referrer, PAGE);
  }
  assert.deepEqual(sent.flatMap((m) => m.links), links);
  assert.deepEqual(sent.flatMap((m) => m.texts), texts);
  // An everyday page: one message, as ever.
  assert.equal((await downloadAll({ links: links.slice(0, 50) })).sent.length, 1);
  // DDM says no to the first: the rest isn't sent, and the person is told once.
  const refused = await downloadAll({ links, reply: { ok: false, why: "not-running" } });
  assert.equal(refused.sent.length, 1);
  assert.equal(refused.calls.filter((c) => c[0] === "openTab").length, 1);
  ok("Download all links on a very big page: in parts, every link once, in order");
}

// Another DDM chosen: the page's links are ticked in the browser and added there, into its main
// queue, which is started; nothing goes to this computer's DDM. A private window's only where the
// browser opens the page in a private window (Firefox): Chromium would show them in a normal one.
{
  const remote = { url: "https://nas.test:8463/", token: "k" };
  serve({
    "https://nas.test:8463/api/add": { body: '{"id":1,"pending":false}' },
    "https://nas.test:8463/api/list": { body: '{"queues":[{"name":"Main download queue","running":false,"ids":[]}]}' },
    "https://nas.test:8463/api/queue": { body: "{}" },
  });
  const links = ["https://big.test/a.zip", "https://big.test/about", "https://big.test/b.iso?x=1"];
  const chromium = await downloadAll({ links, private: true, remote });
  assert.equal(chromium.sent.length + chromium.calls.filter((c) => c[0] === "openTab").length, 0, "nothing listed, nowhere");
  assert.equal(button(chromium.calls).title, "toolbar_private_links");
  const { calls, listeners, sent } = await downloadAll({ links, texts: ["A", "About", ""], private: true, remote, firefox: true });
  assert.equal(sent.length, 0, "not this computer's");
  const opened = calls.filter((c) => c[0] === "openTab").map((c) => c[1]);
  assert.equal(opened.length, 1);
  const id = /\/links\.html#([\w-]+)$/.exec(opened[0])[1];
  const list = await ownAsk(listeners, { type: "links-list", id }, "links.html");
  assert.equal(list.to, "nas.test:8463");
  assert.equal(list.private, true);
  assert.deepEqual(list.links.map((l) => [l.url, l.text, l.on]), [[links[0], "A", true], [links[1], "About", false], [links[2], "", true]], "the files DDM takes are ticked");
  assert.equal((await ownAsk(listeners, { type: "links-list", id: "gone" }, "links.html")).ok, false);
  remoteAsked.length = 0;
  assert.equal((await ownAsk(listeners, { type: "links-add", url: links[0], private: true }, "links.html")).ok, true);
  assert.equal((await ownAsk(listeners, { type: "links-start" }, "links.html")).ok, true);
  assert.deepEqual(
    remoteAsked.map((r) => [r.method, new URL(r.url).pathname, r.body]),
    [
      ["POST", "/api/add", { url: links[0], start: false, private: true }],
      ["GET", "/api/list", null],
      ["POST", "/api/queue", { name: "Main download queue", start: true }],
    ],
  );
  // A web page can't have anything added there.
  const before = remoteAsked.length;
  await new Promise((r) => listeners.message({ type: "links-add", url: links[0] }, { id: "ours", url: PAGE, frameId: 0, tab: { id: 9, url: PAGE } }, r));
  assert.equal(remoteAsked.length, before);
  ok("another DDM: a page's links ticked in the browser, added there and started");
}

// links.html: the ticked ones sent, those refused still ticked to try again.
{
  const links = [
    { url: "https://big.test/a.zip", text: "Film one", on: true },
    { url: "https://big.test/b.zip", text: "Film two", on: true },
    { url: "https://big.test/about", text: "", on: false },
  ];
  let refuse = "b.zip";
  const answer = (m) => (m.type === "links-list" ? { ok: true, links, private: true, to: "nas.test:8463" } : { ok: !(m.type === "links-add" && m.url.endsWith(refuse)) });
  const page = runPage("links.js", { answer, hash: "#abc" });
  await settle();
  const rows = page.els.list.children;
  assert.equal(rows.length, 3);
  assert.equal(page.els.title.textContent, "Links for nas.test:8463");
  assert.equal(page.els.count.textContent, "Ticked: 2 of 3.");
  await page.els.add.click();
  await settle();
  const added = () => page.sent.filter((m) => m.type === "links-add").map((m) => [m.url, m.private]);
  assert.deepEqual(added(), [["https://big.test/a.zip", true], ["https://big.test/b.zip", true]]);
  assert.equal(page.sent.at(-1).type, "links-start");
  assert.equal(page.els.count.textContent, "Ticked: 1 of 2. Added there: 1. Not added: 1. They are still ticked: try again.");
  refuse = "none";
  await page.els.add.click();
  await settle();
  assert.deepEqual(added().slice(2), [["https://big.test/b.zip", true]], "only that one again");
  // The box narrows what "All links shown" ticks.
  page.els.search.value = "ABOUT";
  await page.els.search.fire("input");
  assert.deepEqual(rows.map((r) => Boolean(r.hidden)), [true, true, false]);
  page.els.all.checked = true;
  await page.els.all.fire("change");
  assert.equal(page.els.count.textContent, "Ticked: 1 of 1. Added there: 2.");
  // Opened again after the browser forgot them.
  const gone = runPage("links.js", { answer: () => ({ ok: false }), hash: "#abc" });
  await settle();
  assert.deepEqual([gone.els.gone.hidden, gone.els.pick.hidden], [false, true]);
  ok("links.html: ticks, sends, keeps the refused ones ticked");
}
