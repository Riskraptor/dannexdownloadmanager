// The case: whole playlists at one click. Sample pages served at YouTube's own addresses by the
// browser's protocol (nothing reaches the site): a video played from a playlist has the button
// in two halves, "This video" and "Whole playlist (6)"; the playlist's own page, with no player,
// a button of its own, "Download this playlist (3 videos)". Each opens DDM's window for the list.
// Nothing need reach the site from the app either: E2E_YTDLP may be a copy of the video helper's
// fake (crates/tools/tests/fake_ytdlp, named fake-ytdlp.exe), which knows the sample playlist.
import fs from "node:fs";
import path from "node:path";
import { root, sleep, until, Skip, WIN } from "../base.mjs";
import { appWindows, appPid, videoAddress, NO_UIA, VIDEO_WINDOW } from "../windows.mjs";
import { hover, rect } from "../button.mjs";

const LISTS = path.join(root, "tools", "extension", "lists");
const LIST = "https://www.youtube.com/playlist?list=PLsampleSAMPLEsample0001";
const WATCH = "https://www.youtube.com/watch?v=SAMPLEfilm2&list=PLsampleSAMPLEsample0001&index=2";
// The button as it shows: its words, the list's half's, and where each is.
const HALVES = `function () {
  const at = (e) => { const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, w: r.width, l: r.left, r: r.right }; };
  const go = this.querySelector(".go");
  const whole = this.querySelector(".whole");
  const shown = whole && getComputedStyle(whole).display !== "none";
  return JSON.stringify({ text: this.querySelector(".label").textContent, go: at(go), whole: shown ? { text: whole.textContent, ...at(whole) } : null });
}`;

async function listOpened(what) {
  const pid = appPid();
  const address = await until(`${what}: DDM's window`, 20000, () => appWindows(pid).includes(VIDEO_WINDOW) && videoAddress(pid));
  appWindows(pid, VIDEO_WINDOW);
  if (address !== LIST) throw new Error(`${what}: the window got ${address}`);
}

export const LIST_CASES = {
  async lists(t) {
    if (!WIN) throw new Skip(NO_UIA);
    const s = t.session;
    const html = (name) => fs.readFileSync(path.join(LISTS, name), "utf8");
    await s.serve(["www.youtube.com"], (url) => {
      const { pathname } = new URL(url);
      const body = pathname === "/watch" ? html("watch.html") : pathname === "/playlist" ? html("playlist.html") : "";
      return body ? { status: 200, type: "text/html; charset=utf-8", body } : { status: 404, type: "text/plain", body: "not a sample page" };
    });
    // E2E_LISTS_SHOT: a folder for a PR's pictures of both.
    const shots = process.env.E2E_LISTS_SHOT || "";
    const shoot = async (what) => {
      if (shots && s.screenshot) await s.screenshot(path.join(shots, `${t.name}-${what}.png`));
    };
    if (shots) fs.mkdirSync(shots, { recursive: true });
    const pid = appPid();
    appWindows(pid, VIDEO_WINDOW);

    await s.navigate(WATCH);
    const b = await hover(s, await rect(s, "#movie_player"));
    if (!b) throw new Error("no button over the video");
    const halves = await until("the button's two halves", 5000, async () => {
      const h = await s.pill(HALVES);
      return h && h.whole ? h : null;
    });
    if (halves.text !== "This video" || halves.whole.text !== "Whole playlist (6)") throw new Error(`the button says "${halves.text}" and "${halves.whole.text}"`);
    if (halves.whole.l < halves.go.r - 1 || halves.whole.w < 40) throw new Error(`its halves overlap: ${JSON.stringify(halves)}`);
    await shoot("watch");
    await s.mouse(halves.whole.x, halves.whole.y, "click");
    await listOpened("Whole playlist");

    await s.navigate(LIST);
    const own = await until("the playlist page's button", 10000, async () => {
      const h = (await rect(s, "ddm-video-button")) && (await s.pill(HALVES));
      return h && /\(3 videos\)/.test(h.text) ? h : null;
    });
    if (own.text !== "Download this playlist (3 videos)" || own.whole) throw new Error(`the playlist's page says "${own.text}"`);
    await sleep(300);
    await shoot("playlist");
    await s.mouse(own.go.x, own.go.y, "click");
    await listOpened("the playlist's page");
    return `"${halves.text} | ${halves.whole.text}" over the video, "${own.text}" on the playlist's page; both open the list`;
  },
};
