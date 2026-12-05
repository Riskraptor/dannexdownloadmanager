// The case: a page's own API answers, read beside the page (extension/pagedata) on a site the
// app lists: the lab's social post (crates/labserver/src/pagedata.rs), listed by the host because
// the run sets MDM_PAGE_DATA_LAB.
import fs from "node:fs";
import path from "node:path";
import { LAB, WIN, sleep, until } from "../base.mjs";
import { downloads, ytdlp, mdmList } from "../app.mjs";
import { appWindows, fileInfoReady, appPid } from "../windows.mjs";
import { rect, hover, mainPart } from "../button.mjs";
import { logFrom, labLog } from "./catching.mjs";

// The feed's other post (crates/labserver/src/pagedata.rs OTHER_POST).
const OTHER_POST = "5151515151";

export const PAGEDATA_CASES = {
  // The post's player plays from a blob: and has no address of its own. Its page asks the site's
  // API for the post (fetch) and for the feed's next post (XMLHttpRequest), and gets both
  // answers as served. The extension reads them beside the page. The button's menu offers the
  // files the post's answer names (not the other post's) as soon as it opens. DDM reads the
  // stream the answer names beside yt-dlp's look-up, and the file picked downloads.
  async pagedata(t) {
    const s = t.session;
    const id = String(4200000000 + (Date.now() % 100000000));
    const logAt = logFrom().length;
    await s.navigate(`${LAB}/page-data/post?id=${id}`);
    const state = await until("the post's answers, read by its page", 15000, () => s.evaluate("document.body.dataset.pagedata || ''"));
    if (state !== "done") throw new Error(`the page's own reading: ${state} ${await s.evaluate("document.body.dataset.pagedataError || ''")}`);
    const v = await rect(s, "#player");
    const b = await hover(s, v);
    if (!b) throw new Error("no button over the post's player");
    await s.mouse(await mainPart(s, b), (b.t + b.b) / 2, "click");
    const clicked = Date.now();
    let filesMs = 0;
    const m = await until("the menu's rows", 30000, async () => {
      const p = await s.picks("row");
      if (p && !filesMs && p.rows.some((r) => r.key.startsWith("file-"))) filesMs = Date.now() - clicked;
      if (p && !p.busy && !p.rows.length) throw new Error(`the menu shows nothing: "${p.note}"`);
      return p && !p.busy && p.rows.length ? p : null;
    });
    const rowsMs = Date.now() - clicked;
    if (m.list) throw new Error(`the menu offers "${m.list}" on a page played from no playlist`);
    const files = m.rows.filter((r) => r.key.startsWith("file-"));
    const names = m.rows.map((r) => r.name).join(", ");
    if (files.length !== 2 || !files.some((r) => /MP4/.test(r.name)) || !files.some((r) => /WEBM/.test(r.name))) {
      throw new Error(`the menu's file rows aren't the post's MP4 and WebM: ${names}`);
    }
    // Pictures for a pull request (E2E_SHOTS, Chromium): the player and the menu together.
    if (process.env.E2E_SHOTS && s.shot) {
      const box = { l: Math.min(v.l, m.box.l) - 10, t: Math.min(v.t, m.box.t) - 10, r: Math.max(v.r, m.box.r) + 10, b: Math.max(v.b, m.box.b) + 10 };
      await s.shot(path.join(path.resolve(process.env.E2E_SHOTS), `${process.env.E2E_LANG || "en"}-pagedata-menu.png`), box);
    }
    const read = /the page's own data names its stream, read beside yt-dlp/.test(logFrom(logAt));
    if (ytdlp && !read) throw new Error("DDM didn't read the stream the page's data named (its log line is missing)");
    // The MP4 picked: DDM's (Download File Info, or at once), downloaded.
    const row = files.find((r) => /MP4/.test(r.name));
    const pid = appPid();
    const before = new Set((await mdmList()).map((d) => d.id));
    await sleep(400); // rows that just came take no click in their first 300 ms
    await s.mouse(row.x, row.y, "click");
    fs.mkdirSync(path.join(downloads, "Video"), { recursive: true });
    const got = await until("Download File Info, or the download", 15000, async () =>
      WIN && fileInfoReady(pid) === true ? "window" : (await mdmList()).some((d) => !before.has(d.id)) ? "list" : null,
    ).catch((e) => {
      e.message += ` (DDM's windows: ${WIN ? appWindows(pid).join(", ") : "?"})`;
      throw e;
    });
    if (got === "window" && !fileInfoReady(pid, true)) throw new Error("Start Download couldn't be pressed");
    const item = await until("the file in DDM's list", 15000, async () => (await mdmList()).find((d) => !before.has(d.id)));
    const done = await until("the file downloaded", 30000, async () => {
      const d = (await mdmList()).find((x) => x.id === item.id);
      if (d && d.status === "Error") throw new Error(`failed: ${d.error}`);
      return d && d.status === "Complete" ? d : null;
    });
    // DDM's own requests (a program's: no Sec-Fetch-Mode): the post's file, never the other post's.
    const asked = (await labLog()).filter((e) => e.path === "/media/clip.mp4" && !e.sec_fetch_mode);
    if (!asked.some((e) => (e.query || "").includes(`named=hd&post=${id}`))) throw new Error(`DDM didn't ask for the post's file: ${asked.map((e) => e.query).join(", ") || "nothing"}`);
    if (asked.some((e) => (e.query || "").includes(`post=${OTHER_POST}`))) throw new Error("DDM asked for the feed's other post's file");
    // Named after the post's page, not the stream's address (`master`).
    if (!done.file.startsWith(`Lab post ${id}`)) throw new Error(`the file is named ${done.file}, not after the post`);
    return `the page got its answers as served; the menu's file rows ${filesMs} ms after the click, all rows ${rowsMs} ms (${names})${read ? "; DDM read the named HLS stream beside yt-dlp" : ""}; ${done.file} downloaded`;
  },
};
