// The extension's scripts as each browser loads them: the video button's parts and the
// background's, the same in every manifest.
import { readdirSync } from "node:fs";
import vm from "node:vm";
import assert from "node:assert/strict";
import { extensionText, BACKGROUND_PARTS, FIREFOX_PARTS, SAFARI_PARTS, videoScripts, VIDEO_PARTS, ok } from "./harness.mjs";

assert.deepEqual(videoScripts("manifest.firefox.json"), VIDEO_PARTS, "Firefox loads the video button's parts as Chromium does");
assert.deepEqual(videoScripts("manifest.safari.json"), VIDEO_PARTS, "Safari loads the video button's parts as Chromium does");
assert.ok(VIDEO_PARTS.every((f) => extensionText(f).split("\n").length <= 1000), "no part of the video button over 1,000 lines");
// The parts made as video.js makes them: each file runs in a page's world (its own closure, its
// names in __ddmVideoParts), each part with state is made with the button's context (here a
// stand-in answering any name), and together they give every name video.js takes from them.
{
  const stub = new Proxy(function () {}, { get: (_, k) => (k === Symbol.toPrimitive ? () => "" : stub), apply: () => stub, construct: () => stub });
  const ctx = new Proxy({}, { get: () => stub });
  const world = vm.createContext({ addEventListener: () => {}, removeEventListener: () => {} });
  vm.runInContext("globalThis.globalThis = globalThis;", world);
  for (const f of VIDEO_PARTS.filter((f) => f !== "video.js")) vm.runInContext(extensionText(f), world, { filename: f });
  // Twice, as an injection into a page that has them already: nothing declared twice.
  for (const f of VIDEO_PARTS.filter((f) => f !== "video.js")) vm.runInContext(extensionText(f), world, { filename: f });
  const parts = vm.runInContext("globalThis.__ddmVideoParts", world);
  const given = new Set();
  for (const [name, part] of Object.entries(parts)) {
    const api = typeof part === "function" ? part(ctx) : part;
    for (const k of Object.keys(api)) given.add(k);
    assert.ok(Object.keys(api).length, `video/${name}.js gives its names`);
  }
  const button = extensionText("video.js");
  const taken = [...button.matchAll(/const \{([^}]*)\} = (?:ctx|parts\.\w+);/g)].flatMap((m) => m[1].split(",").map((s) => s.trim()).filter(Boolean));
  for (const n of taken) assert.ok(given.has(n), `video.js takes ${n}, which a part gives`);
  for (const p of ["find", "dock", "place", "ahead", "picks", "soon", "whole"]) assert.match(extensionText(`video/${p}.js`), new RegExp(`parts\\.${p} = \\(ctx\\) => \\{`), `video/${p}.js is made with the button's context`);
}

// The background's parts: the same scripts in the same order for every browser, and every script
// in extension/background/ among them.
{
  assert.ok(BACKGROUND_PARTS.length > 1, "background.js imports its parts");
  assert.deepEqual(FIREFOX_PARTS, BACKGROUND_PARTS, "Firefox's manifest lists them as background.js imports them");
  assert.deepEqual(SAFARI_PARTS, BACKGROUND_PARTS, "Safari's manifest lists them as background.js imports them");
  const onDisk = readdirSync(new URL("../../../extension/background/", import.meta.url)).filter((f) => f.endsWith(".js"));
  assert.deepEqual([...BACKGROUND_PARTS].sort(), onDisk.map((f) => `background/${f}`).sort(), "every part is loaded");
  ok("the background's parts: the same scripts in the same order for Chromium, Firefox and Safari");
}
