// ---- #689: a video in a feed sends its post ----------------------------------------------------
import fs from "node:fs";
import path from "node:path";
import { root, sleep, until } from "./base.mjs";
import { appWindows, VIDEO_WINDOW, appPid } from "./windows.mjs";
import { rect, mainPart, clickButton } from "./button.mjs";

// The sample feeds (our own pages, reduced to what names a post on each site), served at their
// sites' own addresses by the browser's protocol (nothing reaches those sites).
const FEEDS = path.join(root, "tools", "extension", "feeds");
// What the button says when nothing names the video, in the browser's language (English, or
// Chromium's --lang in E2E_CHROMIUM_ARGS).
const OPEN_POST = (t) => {
  const lang = (t.kind === "chromium" && /--lang=([\w-]+)/.exec(process.env.E2E_CHROMIUM_ARGS || "")) || [];
  const file = (l) => path.join(root, "extension", "_locales", l, "messages.json");
  const at = lang[1] && fs.existsSync(file(lang[1].replace("-", "_"))) ? file(lang[1].replace("-", "_")) : file("en");
  return JSON.parse(fs.readFileSync(at, "utf8")).video_open_post.message;
};
// The page's videos in the sample pages' order (test.mjs's): into open shadow roots too.
const VIDEOS = `(() => { const all = []; const walk = (n) => { for (const c of n.children) { if (c.localName === "video") all.push(c);
  if (c.shadowRoot) walk(c.shadowRoot); walk(c); } }; walk(document); return all; })()`;
// What the button says now (its label, and whether that is an error), in its closed shadow root.
export const PILL_LABEL = `function () {
  const p = this.querySelector(".pill");
  const l = this.querySelector(".label");
  return JSON.stringify({ text: l ? l.textContent : "", err: Boolean(p && p.classList.contains("err")) });
}`;

// Point at the video (rectangle `v`) until the button shows over it (not over the last one); its
// rectangle, or null.
async function buttonOver(session, v) {
  for (let i = 0; i < 40; i++) {
    await session.mouse((v.l + v.r) / 2 + (i % 2), (v.t + v.b) / 2);
    const b = await rect(session, "ddm-video-button");
    if (b && b.t >= v.t - 1 && b.b <= v.b + 1 && b.l >= v.l - 1 && b.r <= v.r + 1) {
      // Settled there (it fades in and follows the video).
      await sleep(400);
      const again = await rect(session, "ddm-video-button");
      if (again && Math.abs(again.l - b.l) < 2 && Math.abs(again.t - b.t) < 2) return again;
    }
    await sleep(200);
  }
  return null;
}

// Each video of each sample page hovered and its button clicked: the app's Download video window
// opens on what the page names for it (its post, or the page when it is the video's own), or on
// its own plain file when nothing names it; with neither, no window, and the button says to open
// the post. Never the feed.
export async function feedVideos(t) {
  const s = t.session;
  // E2E_FEEDS: only these sample pages (comma separated names, "linkedin,x").
  const only = (process.env.E2E_FEEDS || "").split(",").filter(Boolean);
  const pages = fs
    .readdirSync(FEEDS)
    .filter((f) => f.endsWith(".html") && (!only.length || only.includes(f.replace(/\.html$/, ""))))
    .map((f) => {
      const html = fs.readFileSync(path.join(FEEDS, f), "utf8");
      return { f, html, page: /<meta name="mdm-page" content="([^"]+)"/.exec(html)[1].replaceAll("&amp;", "&") };
    });
  const css = fs.readFileSync(path.join(FEEDS, "feeds.css"), "utf8");
  // media.example.test: a video's own plain file (social.html), never fetched from a network
  // either (another download manager there would take it).
  await s.serve([...new Set(pages.map((p) => new URL(p.page).hostname)), "media.example.test"], (url) => {
    const u = new URL(url);
    if (u.pathname.endsWith("/feeds.css")) return { status: 200, type: "text/css", body: css };
    if (u.hostname === "media.example.test") return { status: 200, type: "video/mp4", body: "" };
    const p = pages.find((x) => new URL(x.page).host === u.host && new URL(x.page).pathname === u.pathname);
    return p ? { status: 200, type: "text/html; charset=utf-8", body: p.html } : { status: 404, type: "text/plain", body: "not a sample page" };
  });
  const pid = appPid();
  const openPost = OPEN_POST(t);
  const done = [];
  let again = 0;
  let hidden = 0;
  // E2E_FEEDS_SHOT: a folder for a PR's pictures, from the LinkedIn sample: the app's window for
  // its first video, the button's answer for one nothing names.
  const shots = process.env.E2E_FEEDS_SHOT || "";
  const shot = (f, i, what) => (shots && f === "linkedin.html" && (what === "told" || i === 0) ? path.join(shots, `${t.name}-${what}.png`) : "");
  if (shots) fs.mkdirSync(shots, { recursive: true });
  for (const { f, page } of pages) {
    await s.navigate(page);
    const count = await s.evaluate(`${VIDEOS}.length`);
    if (!count) throw new Error(`${f}: no video on the page (served?)`);
    let posts = 0;
    let files = 0;
    let told = 0;
    for (let i = 0; i < count; i++) {
      const want = await s.evaluate(`(() => { const v = ${VIDEOS}[${i}]; v.scrollIntoView({ block: "center", behavior: "instant" });
        const e = v.getAttribute("data-expect");
        return e === "page" ? location.href : e === "none" ? (/^https?:/.test(v.currentSrc) ? v.currentSrc : null) : e.replaceAll("{origin}", location.origin); })()`);
      await sleep(150);
      let v = await s.evaluate(`(() => { const r = ${VIDEOS}[${i}].getBoundingClientRect(); return { l: r.left, t: r.top, r: r.right, b: r.bottom }; })()`);
      // Hidden by the browser (Brave's ad blocking hides the sample's promoted post once its lists
      // are loaded): nothing to point at, so nothing to check.
      if (v.r - v.l < 1 || v.b - v.t < 1) {
        hidden += 1;
        continue;
      }
      let b = await buttonOver(s, v);
      if (!b) throw new Error(`${f}: no button over video ${i + 1}`);
      if (want) {
        // What the button says meanwhile, for the report when no window opens.
        // A click the button never took (it said nothing: headless Firefox now and then drops
        // one) is made once more, and counted; one it answered without a window fails.
        let got = "";
        for (let attempt = 0; !got; attempt++) {
          const said = new Set();
          const end = Date.now() + 5000;
          const watching = (async () => {
            while (Date.now() < end) {
              const l = await s.pill(PILL_LABEL).catch(() => null);
              if (l) said.add(l.text);
              await sleep(100);
            }
          })();
          got = await clickButton(s, b, shot(f, i, "window")).catch(async (e) => {
            await watching;
            if (attempt === 0 && said.size <= 1) return "";
            throw new Error(`${f}: video ${i + 1} (${want}): ${e.message} (the button said: ${[...said].join(" | ")})`);
          });
          if (!got) {
            again += 1;
            await s.mouse(2, 2);
            // A click that missed the button landed on the page: under a link (TikTok's grid), it
            // went there. Back to the sample, the video in view again.
            if ((await s.evaluate("location.href")) !== page) {
              await s.navigate(page);
              await s.evaluate(`${VIDEOS}[${i}].scrollIntoView({ block: "center", behavior: "instant" })`);
              await sleep(150);
              v = await s.evaluate(`(() => { const r = ${VIDEOS}[${i}].getBoundingClientRect(); return { l: r.left, t: r.top, r: r.right, b: r.bottom }; })()`);
            }
            b = await buttonOver(s, v);
            if (!b) throw new Error(`${f}: no button over video ${i + 1} again`);
          }
        }
        if (got !== want) throw new Error(`${f}: video ${i + 1} sent ${got}, not ${want}`);
        /^http:\/\/media\.example\.test\//.test(got) ? (files += 1) : (posts += 1);
      } else {
        appWindows(pid, VIDEO_WINDOW);
        await s.mouse(await mainPart(s, b), (b.t + b.b) / 2, "click");
        const said = await until(`${f}: video ${i + 1}'s answer on the button`, 10000, async () => {
          const l = await s.pill(PILL_LABEL);
          return l && l.err ? l.text : "";
        });
        if (shot(f, i, "told") && s.screenshot) await s.screenshot(shot(f, i, "told"));
        if (said !== openPost) throw new Error(`${f}: video ${i + 1} said "${said}"`);
        await sleep(1000);
        if (appWindows(pid).includes(VIDEO_WINDOW)) throw new Error(`${f}: video ${i + 1} opened the video window`);
        told += 1;
        // Its answer shown to the end (video.js flash), as a person would see it.
        await sleep(1500);
      }
      await s.mouse(2, 2);
    }
    done.push(`${f.replace(/\.html$/, "")} ${[posts && `${posts} named`, files && `${files} file`, told && `${told} told`].filter(Boolean).join("/")}`);
  }
  return `each video's own address, its file, or "${openPost}": ${done.join(", ")}${again ? ` (${again} click(s) the button never took, made again)` : ""}${hidden ? ` (${hidden} video(s) the browser hid)` : ""}`;
}
