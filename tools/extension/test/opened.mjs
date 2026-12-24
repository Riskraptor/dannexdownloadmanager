// Files the browser would open (a PDF, a song), made downloads: from which browser on, in which
// loads, for which types, under which name.
import assert from "node:assert/strict";
import { fakeApi, load, settle, natives, ok } from "./harness.mjs";

const added = (calls) => calls.filter((c) => c[0] === "dnr").flatMap((c) => c[1].addRules);

// Chromium 123 to 127 takes a rule that goes by an answer's headers and leaves the condition out:
// every page opened became a download. None for those; one left from before goes.
{
  for (const [chromium, rules] of [["116", false], ["127", false], ["128", true], ["", false]]) {
    const { api, calls, listeners } = fakeApi({ firefox: false });
    await api.declarativeNetRequest.updateSessionRules({ addRules: [{ id: 1 }, { id: 900 }] });
    calls.length = 0;
    load(api, false, { chromium });
    await settle();
    await new Promise((r) => listeners.message({ type: "take", url: "https://x.test/f" }, { id: "ours", url: "https://x.test/", tab: { id: 7, url: "https://x.test/" } }, r));
    await settle();
    assert.equal(added(calls).length > 0, rules, `Chromium ${chromium || "unnamed"}`);
    const left = (await api.declarativeNetRequest.getSessionRules()).map((r) => r.id);
    assert.equal(left.includes(900), rules, "the take keys' rule too");
    if (!rules) assert.deepEqual(left, [], "an earlier one is cleared");
    // What the browser downloads itself is DDM's all the same.
    listeners.determining({ id: 1, url: "https://x.test/a.zip", filename: "a.zip" }, () => {});
    await settle();
    assert.equal(natives(calls).length, 1);
  }
  // A browser that names its version in the User-Agent only.
  const ua = fakeApi({ firefox: false });
  load(ua.api, false, { navigator: { userAgent: "Mozilla/5.0 (X11; Linux x86_64) Chrome/127.0.0.0 Safari/537.36" } });
  await settle();
  assert.deepEqual(added(ua.calls), []);
  ok("rules that go by an answer's headers only from Chromium 128 on");
}

// A file shown in a frame, or in an <embed> or <object>, as one the tab goes to; never one that is
// a download already (its header names it); `MP*` and `*` as in Options.
{
  const { api, calls } = fakeApi({ firefox: false, types: "MP*" });
  load(api, false);
  await settle();
  const { condition } = added(calls).find((r) => r.id === 1);
  assert.deepEqual(condition.resourceTypes, ["main_frame", "sub_frame", "object"]);
  assert.deepEqual(condition.excludedResponseHeaders, [{ header: "content-disposition", values: ["attachment*"] }]);
  const types = condition.responseHeaders[0].values;
  assert.ok(types.includes("video/mp4*") && types.includes("audio/mpeg*") && !types.includes("application/pdf*"), "MP*");
  const all = fakeApi({ firefox: false, types: "*" });
  load(all.api, false);
  await settle();
  assert.ok(added(all.calls).find((r) => r.id === 1).condition.responseHeaders[0].values.includes("application/pdf*"), "*");
  // The files only their page can use keep opening, in a frame too: made downloads, the extension
  // would leave them to the browser, which would then save what the page meant to show.
  const allowed = (url) =>
    added(all.calls).some((r) => r.action.type === "allow" && r.condition.resourceTypes.includes("sub_frame") && new RegExp(r.condition.regexFilter, "i").test(url));
  for (const url of [
    "https://us-west1-colab.googleusercontent.com/files/out.pdf?colab-runtime-proxy-token=secret",
    "https://8080-m-s-1.us-west1.prod.r.colab.dev/files/out.pdf?a=1&colab-runtime-proxy-token=x",
    "https://web.telegram.org/a/progressive/document123",
    "https://doc-0s-4k-apps-viewer.googleusercontent.com/viewer/secure/pdf/a/b.pdf",
  ]) {
    assert.ok(allowed(url), url);
  }
  for (const url of ["https://downloads.example/out.pdf?colab-runtime-proxy-token=x", "https://colab.googleusercontent.com.example/x.pdf?colab-runtime-proxy-token=x", "https://prod.r.colab.dev/files/out.pdf", "https://telegram.org/file.pdf"]) {
    assert.ok(!allowed(url), url);
  }
  ok("opened files: frames too, patterns in File types, never a download's own header nor a file only its page can use");
}

// The rule's header takes the place of the server's own: the name it gave is kept, for DDM and for
// the browser when DDM doesn't take the file.
{
  const url = "https://media.test/stream/main.mkv";
  const run = async (disposition, reply, filename = "main.mkv") => {
    const { api, calls, listeners } = fakeApi({ firefox: false, types: "MKV PDF", reply });
    load(api, false);
    await settle();
    listeners.headersReceived({ requestId: "1", type: "main_frame", url, tabId: 4, statusCode: 200, responseHeaders: [{ name: "Content-Type", value: "video/x-matroska" }, { name: "Content-Disposition", value: disposition }] });
    let suggested;
    listeners.determining({ id: 1, url, filename }, (s) => (suggested = s));
    await settle();
    return { name: natives(calls)[0]?.filename, suggested };
  };
  assert.equal((await run('inline; filename="Big Buck Bunny.mkv"', { ok: true })).name, "Big Buck Bunny.mkv");
  assert.equal((await run("inline; filename*=UTF-8''L%C3%A9a.mkv", { ok: true })).name, "Léa.mkv");
  assert.equal((await run('inline; filename="..\\\\x/ep: 1?"', { ok: true })).name, "ep_ 1_.mkv", "only what a file may be called, with its type");
  assert.equal((await run("inline", { ok: true })).name, "main.mkv", "none given: the browser's");
  assert.equal((await run('attachment; filename="other.mkv"', { ok: true }, "browser.mkv")).name, "browser.mkv", "a download already: the browser read it");
  const kept = await run('inline; filename="Big Buck Bunny.mkv"', { ok: false, why: "refused" });
  assert.equal(kept.suggested.filename, "Big Buck Bunny.mkv", "the browser's copy");
  ok("an opened file keeps the name its server gave");
}

// Firefox: the size of an answer sent as it is ("identity"), names in ISO-8859-1, a PDF in an
// <embed>, and a file only its page can use.
{
  const ask = async (headers, more = {}, rules = {}) => {
    const { api, calls, listeners } = fakeApi({ firefox: true, rules, types: "PDF ZIP" });
    load(api, true);
    await settle();
    const res = await listeners.headersReceived({
      requestId: "1",
      method: "GET",
      type: "main_frame",
      url: "https://dl.test/a.zip",
      tabId: 4,
      statusCode: 200,
      responseHeaders: Object.entries(headers).map(([name, value]) => ({ name, value })),
      ...more,
    });
    return { took: Boolean(res && res.cancel), sent: natives(calls)[0] };
  };
  const zip = { "Content-Type": "application/zip", "Content-Disposition": "attachment", "Content-Length": "2048" };
  assert.equal((await ask({ ...zip, "Content-Encoding": "identity" }, {}, { minKb: 100 })).took, false, "identity: its size counts");
  assert.equal((await ask({ ...zip, "Content-Encoding": "gzip" }, {}, { minKb: 100 })).took, true, "gzip: the size isn't known");
  assert.equal((await ask({ ...zip, "Content-Disposition": "attachment; filename*=ISO-8859-1''caf%E9.zip" })).sent.filename, "café.zip");
  assert.equal((await ask({ ...zip, "Content-Disposition": "attachment; filename=\"ok.zip\"; filename*=KOI8-R''%C1.zip" })).sent.filename, "ok.zip", "characters it can't read: the plain name");
  const pdf = { "Content-Type": "application/pdf" };
  assert.equal((await ask(pdf, { type: "object", url: "https://dl.test/a.pdf" })).took, true);
  assert.equal((await ask(pdf, { type: "sub_frame", url: "https://doc-0s-4k-apps-viewer.googleusercontent.com/viewer/secure/pdf/a/b.pdf" })).took, false);
  ok("Firefox: identity, older names, a PDF in an <embed>, Drive's print preview");
}
