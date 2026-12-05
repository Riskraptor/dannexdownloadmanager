// The case: the quality menu as fast as the page allows (timed, before and after a change). The
// click on the button over the lab's stream player shows the qualities the stream itself names
// at once; a row clicked the moment rows show (before DDM listed its own, when DDM is slower
// than the page) opens Download File Info at once, which then gets the address and its Start
// Download. Timed closely: the menu read without pauses, and Download File Info's appearance
// watched by a program of its own started before the row's click (each look at the windows
// from here starts PowerShell, a second or so).
import fs from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";
import { LAB, WIN, until, Skip } from "../base.mjs";
import { data, appExe, mdmList, stopApp } from "../app.mjs";
import { NO_UIA, appWindows, VIDEO_WINDOW, FILE_INFO_WINDOW, fileInfoReady, appPid } from "../windows.mjs";
import { rect, hover } from "../button.mjs";

// Prints READY once watching, then the time (ms since 1970) a visible window of process `pid`
// titled `title` shows.
const watcher = (pid, title) => `
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class Wt {
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(P f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public static bool Has(uint pid, string title) {
    bool found = false;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid && IsWindowVisible(h)) { var sb = new StringBuilder(256); GetWindowText(h, sb, 256); if (sb.ToString() == title) found = true; }
      return true; }, IntPtr.Zero);
    return found;
  }
}
"@
[Console]::Out.WriteLine('READY'); [Console]::Out.Flush()
$end = [DateTime]::UtcNow.AddSeconds(60)
while ([DateTime]::UtcNow -lt $end) {
  if ([Wt]::Has(${pid}, '${title.replace(/'/g, "''")}')) { [Console]::Out.WriteLine([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()); break }
  Start-Sleep -Milliseconds 10
}`;

export const INSTANT_CASES = {
  async instant(t) {
    if (!WIN) throw new Skip(NO_UIA);
    await stopApp();
    fs.rmSync(path.join(data, "ipc.json"), { force: true });
    spawn(appExe, ["/startup"], { env: process.env, stdio: "ignore", detached: false });
    let watch = null;
    try {
      await until("the test instance, in the notification area", 20000, () => mdmList().then(() => true, () => false));
      const pid = appPid();
      await t.session.navigate(`${LAB}/page?hls=1`);
      const state = await until("the stream player", 15000, () => t.session.evaluate("document.body.dataset.stream || ''"));
      if (state !== "done") throw new Error(`the page's player: ${state}`);
      // Download File Info's watcher, ready before the click.
      watch = spawn("powershell", ["-NoProfile", "-Command", watcher(pid, FILE_INFO_WINDOW)], { stdio: ["ignore", "pipe", "ignore"] });
      let out = "";
      watch.stdout.on("data", (d) => (out += d));
      await until("the window watcher", 30000, () => out.includes("READY"));
      const v = await rect(t.session, "#player");
      const b = await hover(t.session, v);
      if (!b) throw new Error("no button over the stream's player");
      await t.session.mouse(b.l + 14, (b.t + b.b) / 2, "click");
      const clicked = Date.now();
      // The menu and its first rows, whoever's (the page's own while DDM looks, or DDM's), read
      // without pauses.
      let menuMs = 0;
      let first = null;
      while (!first) {
        if (Date.now() - clicked > 30000) throw new Error("timed out: the first rows");
        const p = await t.session.picks("row");
        if (p && !menuMs) menuMs = Date.now() - clicked;
        if (p && p.rows.length) first = p;
      }
      const firstRowsMs = Date.now() - clicked;
      if (appWindows(pid).includes(VIDEO_WINDOW)) throw new Error("the click opened the Download video window, not the menu");
      // Rows that just came take no click in their first 300 ms (video.js): clicked right after.
      await new Promise((r) => setTimeout(r, 320));
      const now = (await t.session.picks("row")) || first;
      const row = now.rows.find((r) => /\b720p\b/.test(r.name)) || now.rows[0];
      const picked = Date.now();
      await t.session.mouse(row.x, row.y, "click");
      const shown = Number(await until("the Download File Info window", 30000, () => out.split(/\r?\n/).find((l) => /^\d{12,}$/.test(l.trim()))));
      const openMs = shown - picked;
      await until("its Start Download enabled", 30000, () => fileInfoReady(pid) === true);
      const readyMs = Date.now() - picked;
      return `click to the menu ${menuMs} ms, to first rows ${firstRowsMs} ms (${first.busy ? "the page's own, DDM still looking" : "DDM's"}); "${row.name}" clicked ${now.busy ? "before DDM's list" : "from DDM's list"}: Download File Info shown ${openMs} ms after, Start Download seen enabled within ${readyMs} ms (read through UI Automation, about a second each look)`;
    } finally {
      if (watch) watch.kill();
      await stopApp();
    }
  },
};
