// Magnet links clicked in a page (page.js, and the background's answer to it).
import { readFileSync } from "node:fs";
import vm from "node:vm";
import assert from "node:assert/strict";
import { fakeApi, load, natives, ok, settle } from "./harness.mjs";

// Magnet links clicked in a page: DDM's while it is the one to open them (Torrent settings); else,
// with a key held, from an excluded site, or with DDM not answering, the browser's.
{
  const MAGNET = "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel";
  const sender = { id: "ours", frameId: 0, url: "https://films.test/1", tab: { id: 3, url: "https://films.test/1", incognito: false } };
  const clicked = async (rules, reply = { ok: true }, from = sender) => {
    const { api, calls, listeners } = fakeApi({ firefox: false, rules, reply });
    load(api, false);
    await settle();
    const r = await new Promise((done) => listeners.message({ type: "magnet", url: MAGNET }, from, done));
    return [r.taken, natives(calls).filter((m) => m.url === MAGNET).length];
  };
  assert.deepEqual(await clicked({ magnets: true }), [true, 1]);
  assert.deepEqual(await clicked({}), [false, 0], "another program opens them");
  assert.deepEqual(await clicked({ magnets: true, capture: false }), [false, 0], "this browser turned off in Options");
  assert.deepEqual(await clicked({ magnets: true, excludedSites: "films.test" }), [false, 0]);
  assert.deepEqual(await clicked({ magnets: true }, { ok: false, why: "not-running" }), [false, 1]);

  const pageCode = readFileSync(new URL("../../../extension/page.js", import.meta.url), "utf8");
  const run = async (rules, taken = true) => {
    const sent = [];
    const handlers = {};
    class Element {
      constructor(href) {
        Object.assign(this, { href, clicks: 0 });
      }
      closest() {
        return this;
      }
      getAttribute() {
        return "";
      }
      dispatchEvent() {
        this.clicks += 1;
      }
    }
    const chrome = {
      runtime: { id: "ours", getManifest: () => ({}), sendMessage: async (m) => (sent.push({ ...m }), { taken }) },
      storage: { local: { get: async () => ({ rules }) }, onChanged: { addListener() {}, removeListener() {} } },
    };
    vm.runInNewContext(pageCode, { chrome, Element, MouseEvent: class {}, URL, Promise, addEventListener: (n, f) => (handlers[n] = f), removeEventListener() {} });
    await settle();
    return async (extra = {}) => {
      const a = new Element(MAGNET);
      const e = { type: "click", button: 0, isTrusted: true, target: a, defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() {}, ...extra };
      const n = sent.length;
      handlers.click(e);
      await settle();
      return [e.defaultPrevented, sent.slice(n).map((m) => m.type), a.clicks];
    };
  };
  const keys = { prevent: "alt", force: "ctrl+alt", take: "" };
  const on = { types: "ZIP", capture: true, magnets: true, keys };
  let click = await run(on);
  assert.deepEqual(await click(), [true, ["magnet"], 0]);
  assert.deepEqual(await click({ shiftKey: true }), [false, [], 0], "a key held: the browser's");
  assert.deepEqual(await click({ altKey: true }), [false, [], 0]);
  assert.deepEqual(await click({ ctrlKey: true, altKey: true }), [true, ["force"], 0], "Options' keys to take any link");
  assert.deepEqual(await click({ button: 1 }), [false, [], 0]);
  click = await run(on, false);
  assert.deepEqual(await click(), [true, ["magnet"], 1], "not taken: the click goes on");
  click = await run({ ...on, magnets: false });
  assert.deepEqual(await click(), [false, [], 0]);
  ok("a magnet link clicked in a page is DDM's while DDM opens them");
}
