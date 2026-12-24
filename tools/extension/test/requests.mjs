// Forms, Alt and excluded sites, the options page, older apps, opened types, Download all links,
// the context menus.
import assert from "node:assert/strict";
import { fakeApi, load, settle, natives, notices, ok } from "./harness.mjs";

// A form's download: posted again by the app with the same body (it can't be a GET).
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  listeners.beforeRequest({ method: "POST", url: "https://x/form", requestId: "9", requestBody: { formData: { token: ["abc"], note: ["hello world"] } } });
  listeners.beforeSendHeaders({ method: "POST", url: "https://x/form", requestId: "9", requestHeaders: [{ name: "Content-Type", value: "application/x-www-form-urlencoded" }] });
  listeners.determining({ id: 40, url: "https://x/form", filename: "invoice.pdf" }, () => {});
  await settle();
  const [m] = natives(calls);
  assert.deepEqual([m.post, m.postType], ["token=abc&note=hello+world", "application/x-www-form-urlencoded"]);
  // A form with a file in it can't be posted again: the browser keeps its download.
  listeners.beforeRequest({ method: "POST", url: "https://x/upload", requestId: "10", requestBody: { raw: [{ file: "C:\\a.txt" }] } });
  let suggested = false;
  listeners.determining({ id: 41, url: "https://x/upload", filename: "out.zip" }, () => (suggested = true));
  await settle();
  assert.ok(suggested);
  assert.equal(natives(calls).length, 1);
  // A multipart form: the browser gives its fields without their files, so it stays there too.
  listeners.beforeRequest({ method: "POST", url: "https://x/multi", requestId: "11", requestBody: { formData: { a: ["1"] } } });
  listeners.beforeSendHeaders({ method: "POST", url: "https://x/multi", requestId: "11", requestHeaders: [{ name: "Content-Type", value: "multipart/form-data; boundary=xyz" }] });
  let kept = false;
  listeners.determining({ id: 42, url: "https://x/multi", filename: "out.zip" }, () => (kept = true));
  await settle();
  assert.ok(kept);
  assert.equal(natives(calls).length, 1);
  ok("forms: posted again with their body, or left to the browser");
}

// Alt held on a link, a site the extension may not read, an excluded site, a blob: address:
// each stays with the browser without asking the app.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const send = (m, sender) => new Promise((r) => listeners.message(m, sender, r));
  await send({ type: "bypass", url: "https://x/alt.zip" }, { id: "ours", url: "https://x/", tab: { url: "https://x/" } });
  const keep = async (item) => {
    let suggested = false;
    listeners.determining(item, () => (suggested = true));
    await settle();
    return suggested;
  };
  assert.ok(await keep({ id: 50, url: "https://x/alt.zip", filename: "alt.zip" }), "Alt");
  assert.ok(await keep({ id: 51, url: "https://dl.update.microsoft.com/kb.exe", filename: "kb.exe" }), "excluded site");
  assert.ok(await keep({ id: 52, url: "blob:https://x/1234", filename: "a.zip" }), "blob:");
  assert.deepEqual(natives(calls), []);
  // The Alt-click was that download's only: the same link clicked plainly afterwards is DDM's.
  listeners.determining({ id: 53, url: "https://x/alt.zip", filename: "alt.zip" }, () => {});
  await settle();
  assert.ok(natives(calls).some((m) => m.url === "https://x/alt.zip"), "the next click asks DDM");
  // Alt and blob: are the user's and the browser's own: nothing to say. An excluded site is.
  assert.deepEqual(notices(calls), [{ why: "site", name: "kb.exe", site: "dl.update.microsoft.com" }]);
  const limited = fakeApi({ firefox: false, access: false });
  load(limited.api, false);
  let suggested = false;
  limited.listeners.determining({ id: 53, url: "https://x/a.zip", filename: "a.zip" }, () => (suggested = true));
  await settle();
  assert.ok(suggested && natives(limited.calls).length === 0, "site access withdrawn");
  assert.deepEqual(notices(limited.calls).map((n) => n.why), ["site-access"]);
  ok("Alt, excluded sites, blob: and withdrawn site access stay with the browser");
}

// Turned off from the options page (the same switch as a click on the toolbar button): nothing
// is taken until it is on again.
{
  const { api, calls, listeners, store } = fakeApi({ firefox: false });
  load(api, false);
  const send = (m) => new Promise((r) => listeners.message(m, { id: "ours" }, (v) => r(JSON.parse(JSON.stringify(v)))));
  const state = await send({ type: "state" });
  assert.deepEqual([state.connected, state.app, state.paused], [true, "0.2.5", false]);
  await send({ type: "pause", paused: true });
  assert.equal(store.paused, true);
  let suggested = false;
  listeners.determining({ id: 60, url: "https://x/a.zip", filename: "a.zip" }, () => (suggested = true));
  await settle();
  assert.ok(suggested && natives(calls).length === 0);
  assert.ok(calls.some((c) => c[0] === "badge" && c[1] === "badge_off"));
  ok("the options page: state, off");
}

// An app older than the extension: still connected, with a nudge to update it.
{
  const { api, store, listeners } = fakeApi({ firefox: false, rules: { version: "0.1.0" } });
  load(api, false);
  listeners.startup();
  await settle();
  assert.equal(store.status && store.status.why, "update-app");
  assert.equal(store.status.app, "0.1.0");
  ok("an older app: update-app");
}

// Only a bug-fix version apart (the store publishing the add-on first): no nudge, no update exists.
{
  const { api, store, listeners } = fakeApi({ firefox: false, rules: { version: "0.2.4" } });
  load(api, false);
  listeners.startup();
  await settle();
  assert.notEqual(store.status && store.status.why, "update-app");
  ok("a bug-fix version behind: no update-app");
}

// Files the browser would open (a PDF): a session rule makes them downloads, for the listed types
// only; none when the app says not to.
{
  const { api, calls } = fakeApi({ firefox: false, types: "PDF MP3 ZIP" });
  load(api, false);
  await settle();
  const rule = calls.filter((c) => c[0] === "dnr").pop()[1];
  const values = rule.addRules[0].condition.responseHeaders[0].values;
  assert.ok(values.includes("application/pdf*") && values.includes("audio/mpeg*"));
  assert.ok(!values.some((v) => v.startsWith("video/mp4")), "MP4 not listed");
  // Options' excluded sites keep opening in the browser, with their subdomains, and so do the
  // files their pages lead to on another server; one with a `*` inside is an allow rule.
  const ex = fakeApi({ firefox: false, types: "PDF", rules: { excludedSites: "*.docs.test files.test:8080 *. www.Dot.test. * cdn*.wild.test" } });
  load(ex.api, false);
  await settle();
  const added = ex.calls.filter((c) => c[0] === "dnr").pop()[1].addRules;
  assert.deepEqual(added[0].condition.excludedRequestDomains, ["docs.test", "files.test", "www.dot.test"]);
  assert.deepEqual(added[0].condition.excludedInitiatorDomains, ["docs.test", "files.test", "www.dot.test"]);
  const wild = added.slice(1).map((r) => r.condition.regexFilter).find((f) => f.includes("wild"));
  assert.ok(added.slice(1).every((r) => r.action.type === "allow"));
  // `*.` and `*` alone name no site: `*.` left every one to the browser.
  assert.equal(added.filter((r) => (r.condition.regexFilter || "").includes("wild")).length, 1);
  assert.ok(!added.slice(1).some((r) => r.condition.regexFilter && new RegExp(r.condition.regexFilter, "i").test("https://other.test/a.pdf")));
  for (const [url, left] of [
    ["https://cdn7.wild.test/a.pdf", true],
    ["https://eu.cdn7.wild.test:8443/a.pdf", true],
    ["https://wild.test/a.pdf", false],
    ["https://x.test/cdn7.wild.test/a.pdf", false],
  ]) {
    assert.equal(new RegExp(wild, "i").test(url), left, url);
  }
  // Options' excluded addresses too, as addressMatches reads them (left to the browser, a PDF there
  // was saved instead of shown).
  const addr = fakeApi({ firefox: false, types: "PDF", rules: { excludedAddresses: ["example.test/private/*", "https://a.test/x.pdf"] } });
  load(addr.api, false);
  await settle();
  const allowed = addr.calls
    .filter((c) => c[0] === "dnr")
    .pop()[1]
    .addRules.filter((r) => r.action.type === "allow")
    .map((r) => r.condition.regexFilter)
    // Without those of the files only their page can use (opened.mjs).
    .filter((f) => !/apps-viewer|colab|telegram/.test(f));
  assert.deepEqual(allowed, ["^[a-z][a-z0-9+.-]*://example\\.test/private/.*$", "^https://a\\.test/x\\.pdf$"]);
  for (const [url, re] of [
    ["https://example.test/private/doc.pdf", allowed[0]],
    ["https://a.test/x.pdf", allowed[1]],
  ]) {
    assert.ok(new RegExp(re, "i").test(url), url);
  }
  assert.ok(!new RegExp(allowed[0], "i").test("https://example.test/public/doc.pdf"));
  const off = fakeApi({ firefox: false, rules: { opened: false } });
  load(off.api, false);
  await settle();
  assert.deepEqual(off.calls.filter((c) => c[0] === "dnr").pop()[1].addRules, []);
  ok("opened types: the session rule follows the app's list");
}

// Right-click → Download all links: each link goes with the text the page shows for it (its
// words, else a picture's description), in step with the links; a link met twice keeps its words.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  const a = (href, text, img) => ({
    href,
    textContent: text,
    title: "",
    getAttribute: () => null,
    querySelector: (sel) => (sel === "[title]" ? (img && img.title ? img : null) : img || null),
  });
  const document = {
    querySelectorAll: (sel) =>
      sel === "a[href]"
        ? [
            a("https://x/1.zip", "  First\n\t file "),
            a("mailto:x@y", "Mail us"),
            a("https://x/2.zip", "", { alt: "Poster", title: "" }),
            a("https://x/3.zip", ""),
            a("https://x/3.zip", "Third"),
            // A video's picture says its length: its title is the other link's, or an attribute's.
            a("https://x/watch?v=1", "12:34\n 12:34 Now playing"),
            a("https://x/watch?v=1", "A walk on the Moon"),
            a("https://x/watch?v=2", "1:02:03", { alt: "", title: "The whole landing" }),
            a("https://x/watch?v=3", "0:59"),
          ]
        : [],
  };
  const inPage = api.scripting.executeScript;
  api.scripting.executeScript = async (q) => (q.func && q.func.name === "pageLinks" ? [{ result: q.func(...q.args) }] : inPage(q));
  load(api, false, { document });
  await listeners.menu({ menuItemId: "mdm-all", pageUrl: "https://x/" }, { id: 1, incognito: false });
  await settle();
  const m = natives(calls).pop();
  assert.deepEqual(m.links, ["https://x/1.zip", "https://x/2.zip", "https://x/3.zip", "https://x/watch?v=1", "https://x/watch?v=2", "https://x/watch?v=3"]);
  assert.deepEqual(m.texts, ["First file", "Poster", "Third", "A walk on the Moon", "The whole landing", "0:59"]);
  assert.equal(m.referrer, "https://x/", "the tab's page: the links' referrer");
  // Opened in a frame: its links are the frame's, and so is their referrer.
  await listeners.menu({ menuItemId: "mdm-all", pageUrl: "https://x/", frameId: 3, frameUrl: "https://frame.test/list" }, { id: 1, incognito: false });
  await settle();
  const framed = natives(calls).pop();
  assert.deepEqual([framed.links.length, framed.referrer], [6, "https://frame.test/list"], "a frame's links: the frame as their referrer");
  ok("download all links: each link's text goes with it, the page they came from as their referrer");
}

// Right-click → Download with Dannex Download Manager: handed over as an explicit request, so
// the host takes any link (an .html page here); DDM not reached opens the status page (live),
// anything else the help page's section.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  await listeners.menu({ menuItemId: "mdm-link", linkUrl: "https://x/page.html", pageUrl: "https://x/" }, { incognito: false });
  await settle();
  const [m] = natives(calls);
  assert.deepEqual([m.url, m.explicit, m.referrer], ["https://x/page.html", true, "https://x/"]);
  await listeners.menu({ menuItemId: "mdm-all", pageUrl: "https://x/" }, { id: 1, incognito: false });
  await settle();
  assert.deepEqual(natives(calls)[1].links, ["https://x/1.zip", "https://x/2.zip"]);
  assert.equal(natives(calls)[1].texts, undefined, "no texts: none sent");
  // A magnet link: asked for, it goes to DDM (its Add torrent window); a javascript: link never.
  const magnet = "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel";
  await listeners.menu({ menuItemId: "mdm-link", linkUrl: magnet, pageUrl: "https://x/" }, { incognito: false });
  await listeners.menu({ menuItemId: "mdm-link", linkUrl: "javascript:void(0)", pageUrl: "https://x/" }, { incognito: false });
  await settle();
  assert.equal(natives(calls).length, 3, "the magnet went, the javascript: link didn't");
  assert.deepEqual([natives(calls)[2].url, natives(calls)[2].explicit], [magnet, true]);
  // An eD2k link likewise, its bars given back if the browser wrote them as %7C.
  const ed2k = "ed2k://|file|gpl-3.0.txt|35149|1E28C2C7D2C0B7A1D39BBF6DBA9B6C4A|/";
  await listeners.menu({ menuItemId: "mdm-link", linkUrl: ed2k.replaceAll("|", "%7C"), pageUrl: "https://x/" }, { incognito: false });
  await settle();
  assert.equal(natives(calls).length, 4, "the eD2k link went");
  assert.deepEqual([natives(calls)[3].url, natives(calls)[3].explicit], [ed2k, true]);
  const failing = fakeApi({ firefox: false, reply: { ok: false, why: "not-running" } });
  load(failing.api, false);
  await failing.listeners.menu({ menuItemId: "mdm-link", linkUrl: "https://x/a.zip", pageUrl: "https://x/" }, {});
  await settle();
  assert.ok(failing.calls.some((c) => c[0] === "openTab" && c[1] === "chrome-extension://ours/install.html"));
  const large = fakeApi({ firefox: false, reply: { ok: false, why: "too-large" } });
  load(large.api, false);
  await large.listeners.menu({ menuItemId: "mdm-link", linkUrl: "https://x/a.zip", pageUrl: "https://x/" }, {});
  await settle();
  assert.ok(large.calls.some((c) => c[0] === "openTab" && c[1].endsWith("browser-help.html#too-large")));
  ok("context menus: explicit links, a page's links, failures explained");
}
