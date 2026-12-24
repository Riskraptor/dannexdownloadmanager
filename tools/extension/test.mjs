// Runs extension/background.js against fake Firefox and Chrome APIs (no browser needed):
//   node tools/extension/test.mjs
// The checks are in test/, one module per area, each running its checks as it is imported: here
// one after another, in this order (they share test/harness.mjs's fake browser and its servers).
import assert from "node:assert/strict";
import { complaints, passed } from "./test/harness.mjs";

const AREAS = [
  "parts",
  "capture",
  "toolbar",
  "copies",
  "requests",
  "asked",
  "opened",
  "find",
  "links",
  "open-tabs",
  "magnets",
  "players",
  "video-messages",
  "tab-media",
  "catching",
  "stream-keys",
  "video-page",
  "video-menu",
  "video-titles",
  "page-data",
  "proxy",
  "refusals",
  "port",
  "page-scripts",
  "options-general",
  "status-page",
  "android",
];
for (const area of AREAS) await import(`./test/${area}.mjs`);

assert.deepEqual(complaints, [], "nothing written to the console as an error or warning");

console.log(`extension: ${passed} checks passed`);
