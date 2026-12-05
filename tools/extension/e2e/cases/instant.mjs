// The case: the quality menu as fast as the page allows (timed, before and after a change). The
// click on the button over the lab's stream player shows the qualities the stream itself names
// at once; a row clicked the moment rows show (before DDM listed its own, when it is that fast)
// opens Download File Info at once, which then gets the address and its Start Download.
import fs from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";
import { LAB, WIN, until, Skip } from "../base.mjs";
import { data, appExe, mdmList, stopApp } from "../app.mjs";
import { NO_UIA, appWindows, VIDEO_WINDOW, FILE_INFO_WINDOW, fileInfoReady, appPid } from "../windows.mjs";
import { rect, hover } from "../button.mjs";

export const INSTANT_CASES = {
  async instant(t) {
    if (!WIN) throw new Skip(NO_UIA);
    await stopApp();
    fs.rmSync(path.join(data, "ipc.json"), { force: true });
    spawn(appExe, ["/startup"], { env: process.env, stdio: "ignore", detached: false });
    try {
      await until("the test instance, in the notification area", 20000, () => mdmList().then(() => true, () => false));
      const pid = appPid();
      await t.session.navigate(`${LAB}/page?hls=1`);
      const state = await until("the stream player", 15000, () => t.session.evaluate("document.body.dataset.stream || ''"));
      if (state !== "done") throw new Error(`the page's player: ${state}`);
      const v = await rect(t.session, "#player");
      const b = await hover(t.session, v);
      if (!b) throw new Error("no button over the stream's player");
      await t.session.mouse(b.l + 14, (b.t + b.b) / 2, "click");
      const clicked = Date.now();
      // The first rows, whoever's (the page's own while DDM looks, or DDM's): as soon as they show.
      let busyAtFirst = false;
      const first = await until("the first rows", 30000, async () => {
        if (appWindows(pid).includes(VIDEO_WINDOW)) throw new Error("the click opened the Download video window, not the menu");
        const p = await t.session.picks("row");
        if (p && p.rows.length) busyAtFirst = p.busy;
        return p && p.rows.length ? p : null;
      });
      const firstRowsMs = Date.now() - clicked;
      // Rows that just came take no click in their first 300 ms (video.js): clicked right after.
      await new Promise((r) => setTimeout(r, 320));
      const now = (await t.session.picks("row")) || first;
      const row = now.rows.find((r) => /\b720p\b/.test(r.name)) || now.rows[0];
      const busyAtPick = now.busy;
      const picked = Date.now();
      await t.session.mouse(row.x, row.y, "click");
      await until("the Download File Info window", 30000, () => appWindows(pid).includes(FILE_INFO_WINDOW));
      const openMs = Date.now() - picked;
      await until("its Start Download enabled", 30000, () => fileInfoReady(pid) === true);
      const readyMs = Date.now() - picked;
      return `click to first rows ${firstRowsMs} ms (${busyAtFirst ? "the page's own, DDM still looking" : "DDM's"}); "${row.name}" clicked ${busyAtPick ? "before DDM's list" : "from DDM's list"}: Download File Info open ${openMs} ms after, Start Download enabled ${readyMs} ms after`;
    } finally {
      await stopApp();
    }
  },
};
