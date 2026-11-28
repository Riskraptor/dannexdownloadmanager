// The cases: the button following Options, its focus, feeds and clicks; DDM started by the host;
// the toolbar button; Another DDM.
import fs from "node:fs";
import path from "node:path";
import { LAB, WIN, sleep, until, Skip } from "../base.mjs";
import { mdmList, ourApps, stopApp, arrived, requests, clickLink, remoteServer, findFile, keptNothing } from "../app.mjs";
import { NO_UIA, appWindows } from "../windows.mjs";
import { near, rect, videoFocus, hover, videoButton } from "../button.mjs";
import { feedVideos } from "../feeds.mjs";
import { PANEL_KEPT_MS, panelSettings, videoButtonFollowsOptions, silence } from "../options.mjs";

export const EXTENSION_CASES = {
  // Before `video`, which ends with "Never on this site" for the lab in the last browser.
  async panelOptions(t) {
    return videoButtonFollowsOptions(t.session);
  },

  // Download panels beyond on and off (before `video` too): Over videos unticked, no button over
  // a video while the page's sound player keeps its own; Options' first corner; and none over a
  // video shorter than Options' least length (a real 2-second sound in a <video>, served by the
  // browser's protocol, so its length is known), one when the length allows it. Put back after.
  async panelLook(t) {
    const s = t.session;
    const page = `${LAB}/page?video=${encodeURIComponent("/gen/1M/clip.mp4")}&audio=1`;
    const done = [];
    // The page again once the extension's answer for the site is old (PANEL_KEPT_MS).
    const reload = async (url = page) => {
      await s.mouse(5, 5);
      await sleep(PANEL_KEPT_MS);
      await s.navigate(url);
    };
    try {
      await panelSettings({ video_panel_video: false });
      await reload();
      const v = await rect(s, "#video");
      const a = await rect(s, "#audio");
      if (await hover(s, v)) throw new Error("Over videos unticked: the button still shows over the video");
      if (!(await hover(s, a))) throw new Error("Over videos unticked: no button over the sound player");
      done.push("over videos off: none over the video, one over the sound player");
      await panelSettings({ video_panel_video: true, video_panel_corner: "bottom-left" });
      await reload();
      const b = await hover(s, v);
      if (!b) throw new Error("bottom left: no button");
      near(b.l, v.l + 10, "bottom left: its left");
      near(b.b, v.b - 10, "bottom left: its bottom");
      done.push("first corner bottom left: there");
      if (!s.serve) throw new Skip(`${done.join("; ")}; the least length needs the browser's protocol to serve a sound`);
      const tone = "http://media.e2e.test/clip";
      await s.serve(["media.e2e.test"], (url) =>
        new URL(url).pathname === "/tone.wav"
          ? { status: 200, type: "audio/wav", body: silence(2) }
          : { status: 200, type: "text/html; charset=utf-8", body: "<!doctype html><title>clip</title><video id=video src=/tone.wav width=640 height=360 controls preload=auto></video>" },
      );
      const longEnough = async (min) => {
        await panelSettings({ video_panel_min_s: min });
        await reload(tone);
        await until("the clip's length", 10000, () => s.evaluate("document.getElementById('video').duration > 0"));
        return Boolean(await hover(s, await rect(s, "#video")));
      };
      if (await longEnough(30)) throw new Error("a 2-second clip, 30 s at least: the button shows");
      if (!(await longEnough(1))) throw new Error("a 2-second clip, 1 s at least: no button");
      done.push("a 2-second clip: none at 30 s at least, one at 1 s");
    } finally {
      await s.mouse(5, 5);
      await panelSettings({ video_panel_video: true, video_panel_audio: true, video_panel_min_s: 0, video_panel_corner: "top-right" });
    }
    return done.join("; ");
  },

  // Before `video`: its last step turns the button off for the lab's site in the last browser.
  async videoFocus(t) {
    // Headless Firefox refuses the player's fullscreen request and Tab's focus on it here.
    if (t.kind === "firefox") throw new Skip("headless Firefox denies fullscreen and keyboard focus to the test page");
    return videoFocus(t.session);
  },

  // #689: the sample feeds at their sites' addresses (served by the browser's protocol).
  async feeds(t) {
    if (!WIN) throw new Skip(NO_UIA);
    return feedVideos(t);
  },

  async video(t) {
    return videoButton(t.session, t.last);
  },

  // DDM not running: the host starts it (off the screens, with the test's data folder: both
  // reach it through the browser's environment) and hands the download over.
  async start(t) {
    await stopApp();
    const file = `e2e-start-${t.name}.zip`;
    await clickLink(t, `/gen/1M/${file}`);
    await arrived(file, 1 << 20, "Compressed", 60000);
    const pids = ourApps();
    if (pids.length !== 1) throw new Error(`${pids.length} instances run after the download`);
    // Off the screens: read on Windows only (NO_UIA).
    const shown = WIN ? pids.flatMap((p) => appWindows(p, "", true)) : [];
    await keptNothing(t.dl);
    await stopApp();
    if (shown.length) throw new Error(`the instance the host started shows on the screen: ${shown.join(", ")}`);
    return `started by the host (pid ${pids[0]})${WIN ? ", off the screens" : ""}, stopped`;
  },

  // #157: Send downloads to → Another Dannex Download Manager. The options page pairs with a
  // server (its address and a code); a link clicked then downloads there, into the server's
  // folders, the browser's cookies not sent: neither the browser nor this computer's DDM keeps it.
  // The options page goes back to This computer at the end.
  // The toolbar button: its panel (popup.html), whose switch turns taking downloads from this
  // browser off and on. The button can't be clicked from here: the panel opens as a page of its
  // own, and the button's badge and title are read from the browser. The status page says "Dannex Download Manager is installed" first (no version in it);
  // off, a .zip link stays with the browser (DDM untouched); on again, DDM takes the next one.
  async toolbar(t) {
    const s = t.session;
    const ext = "(globalThis.browser ?? chrome)";
    const page = await s.tab(`${s.base}install.html`);
    try {
      const head = await until("the status page, installed", 20000, () =>
        page.evaluate(`document.getElementById("hero").classList.contains("ok") && document.getElementById("headline").textContent`).catch(() => ""),
      );
      const installed = await page.evaluate(`${ext}.i18n.getMessage("status_installed")`);
      if (head !== installed || /\d+\.\d+/.test(head)) throw new Error(`the status page says "${head}", not "${installed}"`);
      const titleOn = await page.evaluate(`${ext}.action.getTitle({})`);
      const tipOn = await page.evaluate(`${ext}.i18n.getMessage("tip_on")`);
      if (titleOn !== tipOn) throw new Error(`the button's tooltip, on: "${titleOn}", not "${tipOn}"`);
      if ((await page.evaluate(`${ext}.action.getBadgeText({})`)) !== "") throw new Error("a badge while on");
      const popup = await page.evaluate(`${ext}.action.getPopup({})`);
      if (!String(popup).endsWith("/popup.html")) throw new Error(`the toolbar button's panel: ${popup}`);
      const panel = await s.tab(`${s.base}popup.html`);
      try {
        const drawn = await until("the panel, on", 10000, () =>
          panel.evaluate(`document.getElementById("hero").classList.contains("ok") && !document.getElementById("toggle-row").hidden && document.getElementById("toggle").checked && document.getElementById("headline").textContent`).catch(() => ""),
        );
        if (drawn !== tipOn) throw new Error(`the panel says "${drawn}", not "${tipOn}"`);
        await panel.evaluate(`(document.getElementById("toggle").click(), true)`);
        await until("the panel, off", 5000, () => panel.evaluate(`document.getElementById("hero").classList.contains("off")`).catch(() => false));
      } finally {
        await panel.close();
      }
      const off = await page.evaluate(`${ext}.i18n.getMessage("badge_off")`);
      await until("OFF on the toolbar button", 5000, async () => (await page.evaluate(`${ext}.action.getBadgeText({})`)) === off);
      const title = await page.evaluate(`${ext}.action.getTitle({})`);
      const kept = `e2e-toolbar-${t.name}-off.zip`;
      const at = path.join(t.dl, kept);
      await clickLink(t, `/gen/1M/${kept}`);
      await until(`${kept} in the browser's folder`, 20000, () => fs.existsSync(at) && fs.statSync(at).size === 1 << 20);
      await sleep(1500);
      if ((await mdmList().catch(() => [])).some((d) => d.file === kept)) throw new Error("DDM took it while the button was off");
      fs.rmSync(at);
      await page.evaluate(`(document.getElementById("toggle").click(), true)`);
      await until("the toolbar button on again", 5000, async () => (await page.evaluate(`${ext}.action.getBadgeText({})`)) !== off);
      const taken = `e2e-toolbar-${t.name}-on.zip`;
      await clickLink(t, `/gen/1M/${taken}`);
      await arrived(taken, 1 << 20);
      await keptNothing(t.dl);
      return `${head}; its panel, its switch off; on: no badge, title ${JSON.stringify(titleOn)}; off: badge ${JSON.stringify(off)}, title ${JSON.stringify(title)}, a link kept by the browser; on again: DDM took the next`;
    } finally {
      await page.evaluate(`${ext}.storage.local.set({ paused: false })`).catch(() => {});
      await page.close();
    }
  },

  async remote(t) {
    const r = await remoteServer();
    const s = t.session;
    const file = `e2e-remote-${t.name}.zip`;
    const popup = await s.tab(`${s.base}options.html`);
    try {
      await until("the popup", 10000, () => popup.evaluate(`document.readyState === "complete" && Boolean(document.getElementById("to-remote"))`).catch(() => false));
      await sleep(300);
      // Another DDM chosen: its address and code boxes show (the page's script may still be
      // starting: chosen again until they do).
      await until("the address and code boxes", 10000, () =>
        popup.evaluate(`(document.getElementById("remote-form").hidden && document.getElementById("to-remote").click(), !document.getElementById("remote-form").hidden)`),
      );
      const code = await r.code();
      await popup.evaluate(`(() => {
        document.getElementById("remote-url").value = ${JSON.stringify(r.url)};
        document.getElementById("remote-code").value = ${JSON.stringify(code)};
        document.getElementById("remote-pair").click();
        return true; })()`);
      // Paired: the boxes close and the status names the server.
      const host = new URL(r.url).host;
      const said = await until("paired", 15000, () =>
        popup.evaluate(`(() => {
          const bad = document.getElementById("remote-said");
          if (!bad.hidden && bad.textContent) return "refused: " + bad.textContent;
          const text = document.getElementById("status-text").textContent;
          const ok = document.getElementById("remote-form").hidden && document.getElementById("status").classList.contains("ok");
          return ok && text.includes(${JSON.stringify(host)}) ? text : ""; })()`),
      ).catch(async (e) => {
        e.message += ` (the popup: ${await popup.evaluate(`document.getElementById("status-text").textContent`).catch(() => "?")})`;
        throw e;
      });
      if (said.startsWith("refused")) throw new Error(`pairing ${said}`);
      await clickLink(t, `/gen/1M/${file}`);
      const at = await until(`${file} in the server's folder`, 45000, () => findFile(r.downloads, file, 1 << 20));
      // The server's requests (not the browser's own first one, which it cancels): none with the
      // browser's cookies.
      const theirs = (await requests(`/gen/1M/${file}`)).filter((e) => e.user_agent !== t.ua);
      if (!theirs.length) throw new Error("no request from the server");
      if (theirs.some((e) => (e.cookie || "").length)) throw new Error(`a cookie went to the server's download: ${theirs.map((e) => e.cookie).join("; ")}`);
      if ((await mdmList().catch(() => [])).some((d) => d.file === file)) throw new Error("this computer's DDM got it too");
      await keptNothing(t.dl);
      return `paired (${said}); ${file} downloaded by the server into ${path.relative(r.downloads, at)} (${theirs.length} request(s), no cookie), not by this computer`;
    } finally {
      await popup.evaluate(`(document.getElementById("to-here").click(), true)`).catch(() => {});
      await sleep(500);
      await popup.close();
    }
  },
};
