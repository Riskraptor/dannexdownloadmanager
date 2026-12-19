// ---- Options → General: Keys..., the right-click items, Download panels --------------------------
import fs from "node:fs";
import path from "node:path";
import { LAB, sleep, until } from "./base.mjs";
import { data, startApp, stopApp } from "./app.mjs";
import { rect, hover } from "./button.mjs";

// How long the page and the extension keep the app's "may it show here" (video.js ASK_MS,
// background/messages.js PANEL_KEEP_MS), with room for the question.
export const PANEL_KEPT_MS = 5000 + 1500;

// Options → General → Download panels, changed as its OK does: the settings saved in
// downloads.json, which the host reads at each question. Changed with the app stopped, so its own
// next save doesn't put them back. Returns what they were.
export async function panelSettings(change) {
  await stopApp();
  const file = path.join(data, "downloads.json");
  const saved = JSON.parse(fs.readFileSync(file, "utf8").replace(/^﻿/, ""));
  const were = Object.fromEntries(Object.keys(change).map((k) => [k, saved.settings[k]]));
  Object.assign(saved.settings, change);
  fs.writeFileSync(file, JSON.stringify(saved));
  await startApp();
  return were;
}

// #532: the button follows Options in a tab already open (no reload: YouTube never reloads),
// switched off, on again, and off on the site; and after a reload.
export async function videoButtonFollowsOptions(session) {
  const page = `${LAB}/page?video=${encodeURIComponent("/gen/1M/clip.mp4")}`;
  await session.navigate(page);
  const v = await rect(session, "#video");
  const away = async () => {
    await session.mouse(5, 5);
    await sleep(PANEL_KEPT_MS);
  };
  const done = [];
  try {
    if (!(await hover(session, v))) throw new Error("no button over the video");
    await panelSettings({ video_panel: false });
    await away();
    if (await hover(session, v)) throw new Error("switched off in Options: the button still shows in the open tab");
    done.push("off: gone in the open tab");
    await session.mouse(5, 5);
    await session.navigate(page);
    if (await hover(session, v)) throw new Error("switched off in Options: the button shows after a reload");
    done.push("and after a reload");
    await panelSettings({ video_panel: true });
    await away();
    if (!(await hover(session, v))) throw new Error("switched on again: no button in the open tab");
    done.push("on again: back in the open tab");
    await panelSettings({ video_panel_sites: "127.0.0.1" });
    await away();
    if (await hover(session, v)) throw new Error("the site listed in Options: the button still shows in the open tab");
    done.push("the site listed: gone in the open tab");
  } finally {
    await session.mouse(5, 5);
    await panelSettings({ video_panel: true, video_panel_sites: "" });
  }
  return done.join("; ");
}

// Options changed as their OK saves them (panelSettings), then the extension's options page opened
// in a tab, which has the rules asked again at once (the browser's window getting the focus back,
// or a page loading, does it in use); until `ready` says the extension's stored copy has them
// ({rules, menus}). `look(popup)`, run in that page before it closes: its answer.
export async function optionsReach(t, change, ready, look) {
  if (change) await panelSettings(change);
  const popup = await t.session.tab(`${t.session.base}options.html`);
  try {
    let got = null;
    await until("the extension's copy of Options", 15000, async () => {
      got = await popup.evaluate(`(globalThis.browser ?? chrome).storage.local.get(["rules", "menus"])`).catch(() => null);
      return got && got.rules && ready(got);
    }).catch((e) => {
      e.message += ` (stored: ${JSON.stringify(got && { keys: got.rules && got.rules.keys, menu: got.rules && got.rules.menu, menus: got.menus })})`;
      throw e;
    });
    return look ? await look(popup) : got;
  } finally {
    await popup.close();
  }
}

// In the extension's page: is the right-click item `id` in the browser's menu? (Updating one the
// menu doesn't have fails: the browser's own answer, read without opening a menu.)
export const MENU_HAS = (id) => `(async () => {
  const id = ${JSON.stringify(id)};
  if (globalThis.browser && browser.runtime.getBrowserInfo) {
    try { await browser.contextMenus.update(id, {}); return true; } catch { return false; }
  }
  return await new Promise((r) => chrome.contextMenus.update(id, {}, () => r(!chrome.runtime.lastError)));
})()`;

// A WAV of `seconds` of silence (8 kHz, 8 bits, mono): a sound every browser plays, its length
// known once its player has loaded it.
export function silence(seconds) {
  const rate = 8000;
  const n = rate * seconds;
  const b = Buffer.alloc(44 + n, 128);
  b.write("RIFF", 0);
  b.writeUInt32LE(36 + n, 4);
  b.write("WAVEfmt ", 8);
  b.writeUInt32LE(16, 16);
  b.writeUInt16LE(1, 20); // PCM
  b.writeUInt16LE(1, 22); // mono
  b.writeUInt32LE(rate, 24);
  b.writeUInt32LE(rate, 28);
  b.writeUInt16LE(1, 32);
  b.writeUInt16LE(8, 34);
  b.write("data", 36);
  b.writeUInt32LE(n, 40);
  return b;
}
