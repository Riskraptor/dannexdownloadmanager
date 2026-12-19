// The cases: the video button over a page's players, their streams handed over and read.
import { LAB, sleep, until, Skip } from "../base.mjs";
import { ytdlp, clearLog, keptNothing } from "../app.mjs";
import { streamLookedUp, appPid } from "../windows.mjs";
import { near, rect, hover, openInMdm, clickButton } from "../button.mjs";

export const PLAYER_CASES = {
  // The video button on a page whose Content-Security-Policy allows no inline style.
  async csp(t) {
    await t.session.navigate(`${LAB}/page?csp=strict`);
    const v = await rect(t.session, "#video");
    const b = await hover(t.session, v);
    if (!b) throw new Error("no button over the video under csp=strict");
    near(b.b - b.t, 34, "the button's height");
    const pill = await t.session.pill();
    if (!pill) throw new Error("the button's pill wasn't found");
    if (Math.abs(pill.h - 34) > 2 || !/gradient/.test(pill.image)) throw new Error(`the pill isn't styled: ${JSON.stringify(pill)}`);
    const address = await clickButton(t.session, b);
    const want = `${LAB}/gen/1M/clip.mp4?inline=1`;
    if (address !== want) throw new Error(`the video window got ${address}, not ${want}`);
    return `styled (${Math.round(pill.h)}px, ${pill.image.slice(0, 15)}...), sent ${address.replace(LAB, "")}`;
  },

  // The button doesn't sit on a control of the page (#421: a thumbnail's watch-later button at
  // the top right): it moves to a free corner.
  async spot(t) {
    // E2E_SPOT_SHOT: a screenshot of the page with the button shown, for a PR's body.
    const shoot = async () => {
      if (process.env.E2E_SPOT_SHOT && t.session.screenshot) await t.session.screenshot(process.env.E2E_SPOT_SHOT);
    };
    await t.session.navigate(`${LAB}/page?video=${encodeURIComponent("/gen/1M/clip.mp4")}`);
    await t.session.evaluate(`(() => {
      const r = document.querySelector("#video").getBoundingClientRect();
      const c = document.createElement("button");
      c.id = "page-control";
      c.textContent = "x";
      c.style.cssText = "position:fixed;left:" + (r.right - 44) + "px;top:" + (r.top + 4) + "px;width:40px;height:40px;z-index:9";
      document.body.appendChild(c);
      return true;
    })()`);
    const v = await rect(t.session, "#video");
    const b = await hover(t.session, v);
    if (!b) throw new Error("no button over the video");
    await shoot();
    const c = await rect(t.session, "#page-control");
    const overlaps = b.l < c.r && b.r > c.l && b.t < c.b && b.b > c.t;
    if (overlaps) throw new Error(`the button covers the page's control: ${JSON.stringify({ b, c })}`);
    return `at ${Math.round(b.l - v.l)},${Math.round(b.t - v.t)}, clear of the page's control`;
  },

  // #503: a hover-to-play preview (YouTube's thumbnails) stops as soon as the pointer leaves the
  // video for the button, the page seeing the pointer go: hidden, or taken out of the page. The
  // button stays where it was while the pointer is on it, a click sends the video it was over,
  // and it fades once the pointer leaves.
  async preview(t) {
    // E2E_PREVIEW_SHOT: screenshots of the page with the preview stopped, for a PR's body.
    const shoot = async (name) => {
      if (process.env.E2E_PREVIEW_SHOT && t.session.screenshot) await t.session.screenshot(`${process.env.E2E_PREVIEW_SHOT}-${name}.png`);
    };
    const done = [];
    for (const stop of ["hidden", "removed"]) {
      await t.session.navigate(`${LAB}/page?video=${encodeURIComponent("/gen/1M/clip.mp4")}`);
      await t.session.evaluate(`(() => {
        const v = document.querySelector("#video");
        v.addEventListener("mouseleave", () => {
          if (${JSON.stringify(stop)} === "hidden") v.style.display = "none"; else v.remove();
          document.body.dataset.preview = "stopped";
        });
        return true;
      })()`);
      const v = await rect(t.session, "#video");
      const b = await hover(t.session, v);
      if (!b) throw new Error(`${stop}: no button over the video`);
      // Onto the button: the page stops its preview.
      await t.session.mouse(b.l + 14, (b.t + b.b) / 2);
      await until(`${stop}: the page's preview stopped`, 3000, () => t.session.evaluate(`document.body.dataset.preview === "stopped"`));
      await sleep(500);
      await shoot(stop);
      const kept = await rect(t.session, "ddm-video-button");
      if (!kept) throw new Error(`${stop}: the button went with the preview`);
      near(kept.l, b.l, `${stop}: kept, left edge`);
      near(kept.t, b.t, `${stop}: kept, top`);
      // Still there with the pointer resting on it, past the time the pointer is given to reach it.
      await sleep(2000);
      if (!(await rect(t.session, "ddm-video-button"))) throw new Error(`${stop}: the button went while the pointer rested on it`);
      const address = await clickButton(t.session, kept);
      if (address !== `${LAB}/gen/1M/clip.mp4`) throw new Error(`${stop}: the video window got ${address}`);
      // The pointer leaves: it fades, as over any video.
      await t.session.mouse(5, 5);
      await until(`${stop}: the button gone after the pointer left`, 3000, async () => !(await rect(t.session, "ddm-video-button")));
      done.push(`${stop}: kept, sent ${address.replace(LAB, "")}, gone after`);
    }
    return done.join("; ");
  },

  // #560: YouTube's thumbnail previews grow while the pointer is over them and show their own
  // sound button at the top right, and shrink back and hide it once the pointer leaves for the
  // button. The button keeps one place as the pointer goes to it and rests on it, and a click
  // sends the video.
  async steady(t) {
    // From outside the video: one already under the pointer isn't entered by it.
    await t.session.mouse(5, 5);
    await t.session.navigate(`${LAB}/page?video=${encodeURIComponent("/gen/1M/clip.mp4")}`);
    await t.session.evaluate(`(() => {
      const v = document.querySelector("#video");
      v.style.transition = "transform 150ms linear";
      let timer = 0;
      v.addEventListener("mouseenter", () => {
        v.style.transform = "scale(1.08)";
        clearTimeout(timer);
        timer = setTimeout(() => {
          const r = v.getBoundingClientRect();
          const c = document.createElement("button");
          c.id = "preview-sound";
          c.textContent = "sound";
          c.style.cssText = "position:fixed;left:" + (r.right - 48) + "px;top:" + (r.top + 6) + "px;width:40px;height:40px;z-index:9";
          document.body.appendChild(c);
        }, 300);
      });
      v.addEventListener("mouseleave", () => {
        clearTimeout(timer);
        v.style.transform = "";
        document.getElementById("preview-sound")?.remove();
        document.body.dataset.left = String(Number(document.body.dataset.left || 0) + 1);
      });
      return true;
    })()`);
    const v0 = await rect(t.session, "#video");
    const first = await hover(t.session, v0);
    if (!first) throw new Error("no button over the preview");
    // The preview grown, its sound button shown: the button takes a free corner.
    await until("the preview's sound button", 3000, () => t.session.evaluate(`Boolean(document.getElementById("preview-sound"))`));
    await sleep(900);
    const c = await rect(t.session, "#preview-sound");
    const b = await rect(t.session, "ddm-video-button");
    if (!b) throw new Error("the button went as the preview started");
    if (b.l < c.r && b.r > c.l && b.t < c.b && b.b > c.t) throw new Error(`the button covers the preview's sound button: ${JSON.stringify({ b, c })}`);
    // The pointer goes to it in steps, then rests on it: the page shrinks the preview and hides
    // its sound button. Where the button is, every step and every 100 ms while it rests.
    const v = await rect(t.session, "#video");
    const from = [(v.l + v.r) / 2, (v.t + v.b) / 2];
    const to = [b.l + 14, (b.t + b.b) / 2];
    const seen = [];
    const at = async (what) => {
      const r = await rect(t.session, "ddm-video-button");
      seen.push(r ? `${what} ${Math.round(r.l)},${Math.round(r.t)}` : `${what} gone`);
      return r;
    };
    for (let i = 1; i <= 8; i++) {
      await t.session.mouse(from[0] + ((to[0] - from[0]) * i) / 8, from[1] + ((to[1] - from[1]) * i) / 8);
      await sleep(60);
      await at(`step ${i}`);
    }
    await until("the page saw the pointer leave the preview", 3000, () => t.session.evaluate(`Number(document.body.dataset.left || 0) > 0`));
    const landed = await at("on it");
    for (let i = 0; i < 25; i++) {
      await sleep(100);
      await at(`rest ${i}`);
    }
    // E2E_STEADY_SHOT: a screenshot after the pointer rested on it, for a PR's body.
    if (process.env.E2E_STEADY_SHOT && t.session.screenshot) await t.session.screenshot(process.env.E2E_STEADY_SHOT);
    const moved = seen.filter((x) => {
      const m = /(-?\d+),(-?\d+)$/.exec(x);
      return !m || !landed || Math.abs(m[1] - landed.l) > 2 || Math.abs(m[2] - landed.t) > 2;
    });
    if (!landed || moved.length) throw new Error(`the button moved: ${seen.join("; ")} (landed at ${landed ? `${Math.round(landed.l)},${Math.round(landed.t)}` : "none"})`);
    const address = await clickButton(t.session, landed);
    if (address !== `${LAB}/gen/1M/clip.mp4`) throw new Error(`the video window got ${address}`);
    await t.session.mouse(5, 5);
    return `${Math.abs(first.l - b.l) > 2 || Math.abs(first.t - b.t) > 2 ? "moved" : "stayed"} off the preview's sound button, at ${Math.round(b.l - v.l)},${Math.round(b.t - v.t)}; then still for ${seen.length} looks (8 steps there, 2.5 s on it while the preview shrank and hid its button), sent ${address.replace(LAB, "")}`;
  },

  // A page's style on its root element (a transform, `will-change`, `contain`, `zoom`, a scale)
  // makes that element, not the window, what the button is placed against: it showed away from
  // the video, half outside a player's frame where it couldn't be clicked. It sits at the video's
  // top right under each, scrolled, and a click on it (its menu, under a zoom too) sends the video.
  async placed(t) {
    const styles = [
      ["transform", "transform = 'translateZ(0)'"],
      ["will-change", "willChange = 'transform'"],
      ["contain", "contain = 'paint'"],
      ["zoom .8", "zoom = '0.8'"],
      ["zoom 1.25", "zoom = '1.25'"],
      ["scale", "transform = 'scale(1.1)'"],
    ];
    const done = [];
    for (const [name, style] of styles) {
      await t.session.navigate(`${LAB}/page?video=${encodeURIComponent("/gen/1M/clip.mp4")}`);
      await t.session.evaluate(`(() => {
        document.body.style.cssText += ";padding-bottom:2000px;width:2400px";
        const v = document.querySelector("#video");
        v.style.margin = "200px 0 0 300px";
        document.documentElement.style.${style};
        scrollTo(60, 150);
        return true;
      })()`);
      await sleep(300);
      const v = await rect(t.session, "#video");
      const b = await hover(t.session, v);
      if (!b) throw new Error(`${name}: no button over the video`);
      // 10 px in from the video's right and from its top (or the window's, for a video scaled
      // past it: the button stays in view).
      const off = `${name}: the button at ${Math.round(b.l)},${Math.round(b.t)}-${Math.round(b.r)},${Math.round(b.b)}, the video ${Math.round(v.l)},${Math.round(v.t)}-${Math.round(v.r)},${Math.round(v.b)}`;
      if (Math.abs(v.r - b.r - 10) > 3 || Math.abs(b.t - Math.max(v.t, 0) - 10) > 3) throw new Error(`${off} (not at its top right)`);
      done.push(`${name} ${Math.round(b.l - v.l)},${Math.round(b.t - v.t)}`);
      // A click opens its menu (placed and scaled with it) and sends the video.
      if (name === "transform" || name === "zoom .8") {
        const address = await clickButton(t.session, b);
        if (address !== `${LAB}/gen/1M/clip.mp4`) throw new Error(`${name}: the video window got ${address}`);
        done.push("sent");
      }
      await t.session.mouse(2, 2);
    }
    return `at the video's top right under its root's ${done.join(", ")}`;
  },

  // A player playing a stream (a blob: in the page): the button sends the manifest it loaded.
  async hls(t) {
    await t.session.navigate(`${LAB}/page?hls=1`);
    const state = await until("the stream player", 15000, () => t.session.evaluate("document.body.dataset.stream || ''"));
    if (state !== "done") throw new Error(`the page's player: ${state}`);
    const v = await rect(t.session, "#player");
    const b = await hover(t.session, v);
    if (!b) throw new Error("no button over the stream's player");
    const address = await clickButton(t.session, b);
    const want = `${LAB}/hls/master.m3u8`;
    if (address !== want) throw new Error(`the video window got ${address}, not ${want}`);
    return `sent ${address.replace(LAB, "")}`;
  },

  // #155: an HLS or DASH player (playing from a blob:) handed to DDM, by the button over it and the
  // right-click menu: the Download video window gets the stream's manifest and reads it, with the
  // cookie and the page as referrer: DDM itself, no yt-dlp (the report says which read it). Needs
  // a yt-dlp (E2E_YTDLP, else one on PATH) for what DDM doesn't read: the test instance uses it as
  // the person's own copy (Helpers).
  async streams(t) {
    if (!ytdlp) throw new Skip("no yt-dlp (E2E_YTDLP or PATH)");
    const cookie = `sid155=${t.name}`;
    await t.session.navigate(`${LAB}/cookie?set=${encodeURIComponent(cookie)}`);
    const done = [];
    // Each path's failure names it.
    const named = async (what, f) => {
      try {
        return `${what}: ${await f()}`;
      } catch (e) {
        e.message = `${what}: ${e.message}${done.length ? ` (passed: ${done.join("; ")})` : ""}`;
        throw e;
      }
    };
    // #171: the same with no .m3u8 or .mpd and served as text/plain or octet-stream, after a
    // text answer that is no manifest (the player's settings, never sent).
    const kinds = [
      ["hls", "/hls/master.m3u8"],
      ["dash", "/dash/manifest.mpd"],
      ["hls2", "/hls2/playlist?id=lab"],
      ["dash2", "/dash2/manifest?id=lab"],
    ];
    for (const [kind, manifest] of kinds) {
      await t.session.navigate(`${LAB}/page?${kind}=1`);
      const state = await until("the stream player", 15000, () => t.session.evaluate("document.body.dataset.stream || ''"));
      if (state !== "done") throw new Error(`the page's ${kind} player: ${state}`);
      const page = await t.session.evaluate("location.href");
      const v = await rect(t.session, "#player");
      // The button over the player: its qualities' menu, then "Open in…" (openInMdm).
      done.push(await named(`${kind} button`, async () => {
        const read = await streamLookedUp(async () => {
          const b = await hover(t.session, v);
          if (!b) throw new Error("no button over the stream's player");
          await t.session.mouse(b.l + 14, (b.t + b.b) / 2, "click");
          await openInMdm(t.session, appPid());
        }, manifest, page, cookie);
        // The player's own stream, whatever its address: DDM's to read, no yt-dlp.
        if (!read.includes("read by DDM itself")) throw new Error(`${read}: not read by DDM itself`);
        return read;
      }));
      // The right-click menu on the player (Firefox: its menu can be driven headless).
      if (t.session.menu) {
        done.push(await named(`${kind} menu`, () => streamLookedUp(async () => {
          const r = await t.session.menu((v.l + v.r) / 2, (v.t + v.b) / 2, "Download with DDM");
          if (!String(r).startsWith("chosen")) throw new Error(`the right-click menu: ${r}`);
          if (process.env.E2E_DEBUG) console.error("menu:", r);
        }, manifest, page, cookie)));
      }
    }
    if (!t.session.menu) done.push("right-click menu: not drivable in Chromium (tools/extension/test.mjs)");
    return done.join("; ");
  },

  // #main: a player that loads an advert's short stream before the film's (a pre-roll, in the same
  // player and frame: `/page?preroll=1`) hands DDM the film's, the page's main stream (the
  // longest), not the one loaded first: by the button (its player, fed from a blob:, says no
  // length) and by the right-click menu (Firefox's can be driven headless). The Download video
  // window gets the film's master playlist and reads it (streamLookedUp), not the advert's
  // (/hls/360p/ad.m3u8).
  async preroll(t) {
    if (!ytdlp) throw new Skip("no yt-dlp (E2E_YTDLP or PATH)");
    await t.session.navigate(`${LAB}/page?hls=1&preroll=1`);
    const state = await until("the stream player", 15000, () => t.session.evaluate("document.body.dataset.stream || ''"));
    if (state !== "done") throw new Error(`the page's player: ${state}`);
    const page = await t.session.evaluate("location.href");
    const v = await rect(t.session, "#player");
    const manifest = "/hls/master.m3u8";
    const film = async (what, trigger) => {
      const read = await streamLookedUp(trigger, manifest, page, "");
      if (!read.startsWith(`${manifest} `)) throw new Error(`${what}: the window got ${read}, not the film's ${manifest}`);
      return `${what}: ${read}`;
    };
    const done = [
      await film("button", async () => {
        const b = await hover(t.session, v);
        if (!b) throw new Error("no button over the stream's player");
        await t.session.mouse(b.l + 14, (b.t + b.b) / 2, "click");
        await openInMdm(t.session, appPid());
      }),
    ];
    if (t.session.menu) {
      done.push(
        await film("menu", async () => {
          const r = await t.session.menu((v.l + v.r) / 2, (v.t + v.b) / 2, "Download with DDM");
          if (!String(r).startsWith("chosen")) throw new Error(`the right-click menu: ${r}`);
        }),
      );
    } else done.push("right-click menu: not drivable in Chromium (tools/extension/test.mjs)");
    return done.join("; ");
  },

  // #171: a page whose players load streams with no .m3u8 or .mpd in any address, served as
  // text/plain (HLS) and application/octet-stream (DASH), each after a text answer that is no
  // manifest. Nothing is read while the page plays; the button over each player sends its own:
  // the HLS master, the DASH manifest (read to be known), never the settings.
  async sniffed(t) {
    const play = async (q) => {
      await clearLog();
      await t.session.navigate(`${LAB}/page?${q}`);
      const state = await until("the stream players", 20000, () => t.session.evaluate("document.body.dataset.stream || ''"));
      if (state !== "done") throw new Error(`the page's players: ${state}`);
      return t.session.evaluate("location.href");
    };
    const masters = async () => (await (await fetch(`${LAB}/_log`)).json()).filter((x) => x.path === "/hls2/playlist" && x.query === "id=lab");
    // The HLS player alone (two players race: either manifest could come first).
    await play("hls2=1");
    await sleep(500);
    const before = (await masters()).length;
    if (before !== 1) throw new Error(`the master was asked for ${before} times while the page played (the player's once)`);
    // The button over the HLS player: no stream known, the frame's possible manifests are read.
    const v = await rect(t.session, "#player");
    const b = await hover(t.session, v);
    if (!b) throw new Error("no button over the stream's player");
    const address = await clickButton(t.session, b);
    const want = `${LAB}/hls2/playlist?id=lab`;
    if (address !== want) throw new Error(`the video window got ${address}, not ${want}`);
    const read = (await masters()).length - before;
    // The DASH player alone: its manifest, served as a file, found by the button too.
    await play("dash2=1");
    const d = await rect(t.session, "#player");
    const db = await hover(t.session, d);
    if (!db) throw new Error("no button over the DASH player");
    const dash = await clickButton(t.session, db);
    const wantDash = `${LAB}/dash2/manifest?id=lab`;
    if (dash !== wantDash) throw new Error(`the video window got ${dash}, not ${wantDash}`);
    await keptNothing(t.dl);
    return `nothing read while playing; the button sent ${address.replace(LAB, "")} (then the master was asked for ${read} more times, the extension's read among them) and ${dash.replace(LAB, "")}, never the settings`;
  },

  // A page that moves in place (history.pushState, as YouTube does between videos): the button
  // hands the app the address it is at now, not the one the document loaded at.
  async inplace(t) {
    await t.session.navigate(`${LAB}/page?video=${encodeURIComponent("/gen/1M/clip.mp4")}`);
    // A blob: source, as a site's own player has (there's no file of its own to send).
    await t.session.evaluate(`(() => { const v = document.querySelector("#video"); v.src = URL.createObjectURL(new MediaSource()); history.pushState({}, "", "/page?video=moved"); return true; })()`);
    const v = await rect(t.session, "#video");
    const b = await hover(t.session, v);
    if (!b) throw new Error("no button over the player");
    const address = await clickButton(t.session, b);
    const want = `${LAB}/page?video=moved`;
    if (address !== want) throw new Error(`the video window got ${address}, not ${want}`);
    return `sent ${address.replace(LAB, "")}`;
  },
};
