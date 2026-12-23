// ---- the download button over videos ----------------------------------------------------------
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { root, LAB, sleep, until } from "./base.mjs";
import { data } from "./app.mjs";
import { appWindows, videoAddress, VIDEO_WINDOW, POST_WINDOW, appPid } from "./windows.mjs";

// The window a click opened: Download video, or Download a post for a post; "" while neither is.
const openedWindow = (pid) => {
  const w = appWindows(pid);
  return w.includes(VIDEO_WINDOW) ? VIDEO_WINDOW : w.includes(POST_WINDOW) ? POST_WINDOW : "";
};

export const near = (a, b, what) => {
  if (Math.abs(a - b) > 6) throw new Error(`${what}: ${Math.round(a)} instead of ${Math.round(b)}`);
};

// An element's rectangle (the button's only while shown).
export const rect = (session, sel) =>
  session.evaluate(`(() => { const e = document.querySelector(${JSON.stringify(sel)});
    if (!e || (e.localName === "ddm-video-button" && e.style.display !== "block")) return null;
    const r = e.getBoundingClientRect(); return { l: r.left, t: r.top, r: r.right, b: r.bottom }; })()`);

// #480: a mouse-focused player must still fade, including after entering fullscreen. Run
// against a local player so YouTube's network, sign-in and changing layout aren't involved.
export async function videoFocus(session) {
  await session.navigate(`${LAB}/page?video=${encodeURIComponent("/gen/1M/clip.mp4")}`);
  await session.evaluate(`(() => {
    const v = document.querySelector("#video");
    const player = document.createElement("div");
    player.id = "focus-player";
    player.tabIndex = 0;
    player.style.cssText = "width:640px;height:360px;background:#18212d";
    v.before(player);
    player.append(v);
    v.controls = false;
    v.tabIndex = -1;
    v.style.cssText = "width:100%;height:100%;pointer-events:none";
    const after = document.createElement("button");
    after.id = "after-player";
    after.textContent = "After the player";
    player.after(after);
  })()`);
  const focused = (id) => session.evaluate(`document.activeElement?.id === ${JSON.stringify(id)}`);
  const keyboard = () => session.evaluate('document.querySelector("#focus-player").matches(":focus-visible")');
  const shown = () => rect(session, "ddm-video-button");
  const idle = () => sleep(3100); // 2600 ms idle + the 180 ms fade, with room for a slow frame.
  const v = await rect(session, "#video");
  await session.mouse((v.l + v.r) / 2, (v.t + v.b) / 2, "click");
  if (!(await focused("focus-player")) || await keyboard()) throw new Error("player did not receive mouse focus");
  await until("the video button", 5000, shown);
  await idle();
  if (await shown()) throw new Error("#480: mouse focus keeps the video button visible after idle");

  await session.evaluate('document.querySelector("#focus-player").requestFullscreen()');
  if (!(await session.evaluate('document.fullscreenElement?.id === "focus-player"'))) throw new Error("player did not enter fullscreen");
  const fs = await rect(session, "#video");
  await session.mouse((fs.l + fs.r) / 2, (fs.t + fs.b) / 2);
  await until("the fullscreen video button", 5000, shown);
  if (!(await session.evaluate('document.querySelector("ddm-video-button").parentNode === document.fullscreenElement'))) throw new Error("button is outside fullscreen player");
  await idle();
  if (await shown()) throw new Error("#480: mouse focus keeps the fullscreen video button visible after idle");
  await session.evaluate("document.exitFullscreen()");

  // Tab into the player from a preceding control, without a pointer over the video.
  await session.evaluate(`(() => {
    const before = document.createElement("button");
    before.textContent = "Before the player";
    document.querySelector("#focus-player").before(before);
    before.focus();
  })()`);
  await session.mouse(1, 1);
  await session.key("Tab");
  if (!(await focused("focus-player")) || !(await keyboard())) throw new Error("Tab did not give the player keyboard focus");
  await until("the keyboard video button", 5000, shown);
  await idle();
  if (!(await shown())) throw new Error("keyboard-focused player lost its video button");
  await session.key("Tab");
  if (!(await session.evaluate('document.activeElement?.localName === "ddm-video-button"'))) throw new Error("Tab skipped the video button");
  await idle();
  if (!(await shown())) throw new Error("keyboard-focused video button faded");
  await session.key("Tab"); // Back through the player to the next page control.
  if (!(await focused("after-player"))) throw new Error("Tab could not leave the video button");
  await until("the video button hidden after focus leaves", 5000, async () => !(await shown()));

  // Return to the player by mouse after using the keyboard.
  await session.mouse((v.l + v.r) / 2, (v.t + v.b) / 2, "click");
  if (await keyboard()) throw new Error("mouse click did not clear keyboard focus");
  await until("the player button again", 5000, shown);
  await idle();
  if (await shown()) throw new Error("switching to the mouse kept the button visible");
  // Hover shows it again; Tab from a clicked player must still reach the button.
  await session.mouse((v.l + v.r) / 2 + 1, (v.t + v.b) / 2);
  await until("the hovered video button", 5000, shown);
  await session.key("Tab");
  if (!(await session.evaluate('document.activeElement?.localName === "ddm-video-button"'))) throw new Error("Tab from a mouse-focused player skipped the video button");
  return "mouse focus fades in normal view and fullscreen; keyboard focus stays, Tab enters and leaves, switching to the mouse fades again";
}

// Point at the video (rectangle `v`) until the button shows; its rectangle, or null.
export async function hover(session, v) {
  for (let i = 0; i < 40; i++) {
    await session.mouse((v.l + v.r) / 2 + (i % 2), (v.t + v.b) / 2);
    const b = await rect(session, "ddm-video-button");
    if (b) return b;
    await sleep(200);
  }
  return null;
}

// After a click on the button's main part: its qualities' menu opens (DDM looks the video up),
// and its "Open in Dannex Download Manager…" is clicked, as a user does, which opens the app's
// Download video window, as the click itself did before the menu. A click the app leaves to the
// window (an older app, a Drive file, no lookups) opens it without the menu: nothing to choose.
// "menu" or "window", whichever opened it.
export async function openInMdm(session, pid) {
  for (let i = 0; i < 5; i += 1) {
    const m = await until("the qualities' menu or the Download video window", 15000, async () =>
      (openedWindow(pid) && "window") || (await session.picks("open")),
    );
    if (m === "window") return i ? "menu" : "window";
    await session.mouse(m.open.x, m.open.y, "click");
    // The qualities that came just then pushed "Open in…" down: the click landed on a row, which
    // takes no click in its first 300 ms (video.js). Read where it is now, and again.
    const opened = await until("the Download video window", 3000, () => Boolean(openedWindow(pid))).catch(() => false);
    if (opened) return "menu";
  }
  throw new Error(`"Open in Dannex Download Manager…" opened no window`);
}

// Where the button's main part is (its .go, read through its closed shadow root: at its left
// end, at its right end in a right-to-left language); its left end when it can't be read.
const GO_AT = `function () {
  const g = this.querySelector(".go");
  const r = g && g.getBoundingClientRect();
  return JSON.stringify(r ? { x: r.left + Math.min(14, r.width / 2), w: r.width } : null);
}`;
export const mainPart = async (session, b) => {
  const go = session.pill ? await session.pill(GO_AT).catch(() => null) : null;
  return go && go.w ? go.x : b.l + 14;
};
// The middle of its ⋯ (the menu), left of its ✕.
const MORE_AT = `function () {
  const m = this.querySelector(".more");
  const r = m && m.getBoundingClientRect();
  return JSON.stringify(r ? { x: r.left + r.width / 2, w: r.width } : null);
}`;
const morePart = async (session, b) => {
  const more = session.pill ? await session.pill(MORE_AT).catch(() => null) : null;
  return more && more.w ? more.x : b.r - 12;
};

// Click the button's main part (`x`: where it is, when the caller read it), the pointer on it first
// as a person's is. The button goes while the pointer rests (video.js, IDLE_MS), and since it was
// found DDM's windows may have been looked at, for seconds on a busy computer: a click in the same
// instant as the move that brings it back met the video under it. `shown`: where the button is now,
// null while it isn't (one in a frame isn't in the page's own document).
export async function clickMain(session, b, x, shown = () => rect(session, "ddm-video-button")) {
  let i = 0;
  const now = await until("the button, the pointer on it", 5000, async () => {
    await session.mouse((x ?? (await mainPart(session, b))) + (i++ % 2), (b.t + b.b) / 2);
    return shown();
  });
  await session.mouse(x ?? (await mainPart(session, now)), (now.t + now.b) / 2, "click");
}

// Click the button's main part, then "Open in…" in its menu (openInMdm): the app's Download
// video window opens; the address it shows.
// `shot`: a picture of that window first (PrintWindow: off the screens too), for a PR's body.
export async function clickButton(session, b, shot = "") {
  const pid = appPid();
  appWindows(pid, VIDEO_WINDOW);
  appWindows(pid, POST_WINDOW);
  await until("the Download video window closed", 5000, () => !openedWindow(pid));
  await clickMain(session, b);
  await openInMdm(session, pid);
  const win = await until("the Download video window", 15000, () => openedWindow(pid));
  const address = await until("the Download video window's address", 10000, () => videoAddress(pid, win === POST_WINDOW ? "Post address" : "Page address"));
  if (shot) {
    await sleep(1500);
    spawnSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(root, "tools", "lab", "cap-own.ps1"), "-ProcessId", String(pid), "-Title", win, "-Out", shot]);
  }
  appWindows(pid, win);
  return address;
}

// Point at a video, see the button at its top right, click it (its qualities' menu, then "Open
// in…": the app's video window opens), drag it to the bottom left (it stays there after a
// reload; a drag opens neither); `never`: its menu's "Never on this site" by keyboard, then it no
// longer shows and the app lists the site.
export async function videoButton(session, never) {
  const page = `${LAB}/page?video=${encodeURIComponent("/gen/1M/clip.mp4")}`;
  await session.navigate(page);
  const v = await rect(session, "#video");
  let b = await hover(session, v);
  if (!b) throw new Error("no button over the video");
  near(b.r, v.r - 10, "button's right edge");
  near(b.t, v.t + 10, "button's top");
  // Click its main part: the app's Download video window opens for the video's own file.
  const address = await clickButton(session, b);
  if (address !== `${LAB}/gen/1M/clip.mp4`) throw new Error(`the video window got ${address}`);
  // Drag it to the bottom left: it snaps to that corner. From where it is now: its word on the
  // click ("Sent to DDM") is narrower, and an answer DDM had ready (asked ahead) gets here while
  // the word still shows. The click went through its menu and DDM's window, read and closed
  // meanwhile, seconds with the pointer resting: the button faded as it does then (IDLE_MS), and
  // the pointer moved over the video brings it back, as a person's does.
  b = await hover(session, v);
  if (!b) throw new Error("no button over the video after its click");
  const grab = await mainPart(session, b);
  await session.mouse(grab, (b.t + b.b) / 2, "down");
  await session.mouse(grab + 16, (b.t + b.b) / 2 + 20);
  await session.mouse(v.l + 40, v.b - 30);
  await session.mouse(v.l + 40, v.b - 30, "up");
  await sleep(300);
  b = await rect(session, "ddm-video-button");
  near(b.l, v.l + 10, "dragged: left edge");
  near(b.b, v.b - 10, "dragged: bottom");
  if (appWindows(appPid()).includes(VIDEO_WINDOW)) throw new Error("a drag opened the video window");
  if (await session.picks()) throw new Error("a drag opened the qualities' menu");
  // Remembered for the site.
  await session.mouse(5, 5);
  await session.navigate(page);
  b = await hover(session, v);
  if (!b) throw new Error("no button after a reload");
  near(b.l, v.l + 10, "after a reload: left edge");
  near(b.b, v.b - 10, "after a reload: bottom");
  if (!never) return "shown, clicked (the video's file), dragged, kept";
  // Its menu by keyboard: open, down to "Never on 127.0.0.1", Enter.
  await session.mouse(await morePart(session, b), (b.t + b.b) / 2, "click");
  await sleep(200);
  await session.key("ArrowDown");
  await session.key("ArrowDown");
  await session.key("Enter");
  await sleep(500);
  if (await rect(session, "ddm-video-button")) throw new Error("Never on the site: the button is still shown after the menu command");
  await until("the site in the app's list", 15000, () => {
    try {
      const s = JSON.parse(fs.readFileSync(path.join(data, "downloads.json"), "utf8").replace(/^\uFEFF/, "")).settings;
      return (s.video_panel_sites || "").split(" ").includes("127.0.0.1");
    } catch {
      return false;
    }
  });
  await session.mouse(5, 5);
  await session.navigate(page);
  if (await hover(session, v)) throw new Error("the button still shows on a site it should never show on");
  return "shown, clicked (the video's file), dragged, kept, never on the site";
}
