// Dannex Download Manager's download button over videos (a content script, in every page and
// frame). Our own design: a small pill at the video's edge that appears while the pointer is
// over the video (or it has the keyboard's focus) and fades when the pointer rests or leaves.
// Clicking it has the app look the video up (an embedded player's own address, which yt-dlp
// understands, with the video's own address when it has a plain one) and lists its qualities in a
// menu over the page; the one picked downloads without the app's window. An app that can't look
// up (an older one, another DDM chosen) opens its Download video window for this page instead,
// as does the menu's last command. It can be dragged along the video's edge, and stays where
// it was put on that site. Its menu hides it on this video, keeps it off the site (the app's
// Options → General → Download panels lists those sites), or opens those settings. The app
// decides where it may show at all (the native host: integration on, this browser captured,
// the button on, the site not excluded), and Download panels what over (videos, sound players,
// from what length) and in which corner first.
//
// Its parts, in video/, which the manifests load before it in this order (each a closure of its
// own that puts its names in globalThis.__ddmVideoParts, so a copy injected again declares
// nothing twice): address (the video's own address), qualities (the menu's plain logic), look
// (icon, texts, style, markup); then, made once below with the button's context (`ctx`: its
// state through accessors, its functions and elements), dock (#audio, #drm), place (where it
// sits, the drag), ahead (asking the app, ahead of a click too), picks (the qualities' menu),
// soon (the button as soon as the tab has the frame's stream) and whole (a whole playlist).
(() => {
  // One button per page: a copy cut off from the extension (after an update) gives way to the
  // new one.
  const prev = globalThis.__mdmVideoButton;
  if (prev && typeof prev === "object" && prev.alive()) return;
  if (prev && typeof prev.teardown === "function") prev.teardown();
  const ext = globalThis.browser ?? globalThis.chrome;
  const parts = globalThis.__ddmVideoParts || {};
  const { SITES, siteName, videoPage } = parts.address;
  const { LOOKUP_MS, longEnough, lookupAction, pageChoices, panelLook, pointerTarget, replyState } = parts.qualities;
  const { CSS, FALLBACK, LOGO, MARKUP } = parts.look;

  // A video worth a button: big enough to be content, not a short muted looping clip (an
  // animated picture or a background). A sound player (<audio> with controls) gets one too.
  const MIN_W = 200;
  const MIN_H = 112;
  const MIN_AUDIO_H = 24;
  const CLIP_S = 15;
  // Shown this long after the pointer last moved over the video, kept while it is on the button.
  const IDLE_MS = 2600;
  // The pointer this near the video still counts as over it, and just gone from it the button
  // stays a moment: a player whose controls or a page whose layout leave the pointer a little
  // outside the frame (YouTube's) on its way to the button shouldn't lose it.
  const NEAR_PX = 48;
  const LINGER_MS = 1600;
  const INSET = 10;
  const DRAG_PX = 4;
  // Our app icon (extension/icons/icon-48.png, as data: no extension file is exposed to pages).

  // A text with its parts put in ($1, $2 in the fallback).
  const t = (key, ...subs) => ext.i18n.getMessage(key, subs) || (FALLBACK[key] || key).replace(/\$(\d)/g, (x, n) => (subs[n - 1] === undefined ? x : subs[n - 1]));
  // A text with its one part put in ($1 in the fallback).
  const tWith = (key, part) => ext.i18n.getMessage(key, [part]) || (FALLBACK[key] || key).replace("$1", part);
  // Sizes as the browser's language writes them.
  const lang = ext.i18n.getUILanguage?.() || undefined;
  // To the background. After the extension was updated or removed, this page's copy of the script
  // is cut off from it (calls throw at once): then it takes itself away.
  const send = (m) => {
    try {
      if (!ext.runtime?.id) throw new Error("gone");
      return ext.runtime.sendMessage(m).catch(() => ({ ok: false }));
    } catch {
      teardown();
      return Promise.resolve({ ok: false, gone: true });
    }
  };
  const host = location.hostname;

  // The address this page first loaded at (`download`: a page that moves in place keeps its first
  // page's og:title).
  const landedAt = location.href;
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;

  // "Hide on this video": what the element was playing, and on which page. Players reuse one
  // element for the next video (YouTube's, as the page moves in place), so the element alone
  // would hide the button on every video after it. A `blob:` source tells nothing (YouTube's ad
  // and the video after it have two): the page's address does.
  const dismissed = new WeakMap(); // element → what it played when hidden
  const dismissedSrc = new Set(); // real addresses hidden, wherever they play again
  const playing = (v) => `${location.href}\n${v.currentSrc && !v.currentSrc.startsWith("blob:") ? v.currentSrc : ""}`;
  const isDismissed = (v) => dismissed.get(v) === playing(v) || (v.currentSrc && !v.currentSrc.startsWith("blob:") && dismissedSrc.has(v.currentSrc));
  // May it show here? The app's answer (Options: the button on, the site not listed), asked
  // again when older than ASK_MS, so a change in Options reaches a page already open (#532: one
  // that never reloads, as YouTube's, kept the button for good). `never`: this page's own
  // "Never on this site".
  let allowed = null;
  let askedAt = 0;
  let asking = null;
  let never = false;
  let placed = false;
  const ASK_MS = 5000;
  const answered = () => allowed !== null && Date.now() - askedAt < ASK_MS;
  // The corners Options → Download panels names, as spots on the video's edge (fractions of the
  // room, below), the default first.
  const CORNER_SPOTS = { "top-right": { x: 1, y: 0 }, "top-left": { x: 0, y: 0 }, "bottom-left": { x: 0, y: 1 }, "bottom-right": { x: 1, y: 1 } };
  // Download panels' settings, with the app's answer (`panelLook`): over videos, over sound
  // players, the least length (seconds, 0: any), the corner it shows in first.
  let panelOpts = panelLook(null);
  let place = CORNER_SPOTS["top-right"]; // where on the edge: Options' corner, or where it was dragged on this site
  let chosen = false; // the user put it where it is (dragged it, on this site): theirs, never moved for a page's control
  let auto = { v: null, at: null, t: 0 }; // the spot found for this video, kept for a moment
  const AUTO_MS = 400;
  // Where it is on the screen, while the pointer is on it (#560): { v, left, top }.
  let pinned = null;
  let video = null; // the video it is over
  // A video gone from under its button (#503): a hover-to-play preview (YouTube's thumbnails)
  // stops as soon as the pointer leaves it for the button, since the page sees the pointer go.
  // The button stays where it was, for that video, while the pointer is on it (or its menu is
  // open), or for HOLD_MS while the pointer is still over where the video was, on its way to it;
  // a click downloads what the video was playing.
  let held = null; // { r: the video's last rectangle, at: the button's spot, d: what download sends, since }
  const HOLD_MS = 1500;
  let lastRect = null; // the video's rectangle when the button was last placed over it
  let entered = null; // what download would send, taken as the pointer reached the button: { v, d, t }
  let lastMove = 0;
  // When the pointer was last near the shown video (NEAR_PX, LINGER_MS).
  let nearAt = 0;
  let pointer = { x: -1, y: -1 };
  let menuOpen = false;
  let dragging = null;
  let busy = false;
  // The lookup the qualities menu is for (one at a time), until the menu closes.
  let job = null;
  // The lookup asked ahead of a click (askAhead), one at a time: {v, src, href, asked, key, at,
  // promise, reply, token, taken}. `aheadOff`: no lookups here (an older app, another DDM): never
  // asked ahead again on this page. Never from a private window.
  let aheadJob = null;
  let aheadOff = false;
  // The video clicked last ({key, at}): not asked ahead again (the app has it).
  let clicked = null;
  // What the person used last, "key" or "pointer": the keyboard's focus follows the keyboard only.
  let lastInput = "pointer";
  let aheadTimer = 0;
  const privateWindow = Boolean(ext.extension?.inIncognitoContext);
  // How long the pointer rests over a video on its own page before it is asked ahead, and how long
  // an answer asked ahead is taken (the app keeps a lookup ten minutes).
  const AHEAD_DWELL_MS = 800;
  const AHEAD_KEEP_MS = 9 * 60000;
  // DDM too busy to ask ahead: asked again this much later, this many times at most.
  const AHEAD_RETRY_MS = 1200;
  const AHEAD_TRIES = 4;
  // A Short counts as watched (asksAhead's `settled`) once it has played this long.
  const SETTLE_S = 1;
  let dwell = { v: null, key: "", since: 0, done: false };
  let flashing = false;
  // The Short waited for (eager).
  let settleTimer = 0;
  let raf = 0;
  let scan = 0;
  // Kept on screen while the keyboard is on it (not after a mouse click: that leaves focus too),
  // or on the video's player (its own controls).
  const keyboardOn = () =>
    Boolean(shadow.activeElement && shadow.activeElement.matches(":focus-visible")) || playerFocused();
  let focusedPlayer = null;
  const playerFocused = () =>
    Boolean(video && focusedPlayer && document.activeElement === focusedPlayer &&
      focusedPlayer.contains(video) && focusedPlayer.matches(":focus-visible"));

  // ---- the button: a closed shadow tree the page's styles and scripts can't reach ----------
  const root = document.createElement("ddm-video-button");
  // Each with !important: a page's own rules can't hide or move it.
  for (const [k, v] of Object.entries({
    all: "initial", position: "fixed", "z-index": "2147483647", left: "0", top: "0", display: "none",
    contain: "layout style", opacity: "1", visibility: "visible", "pointer-events": "auto",
  })) root.style.setProperty(k, v, "important");
  const shadow = root.attachShadow({ mode: "closed" });
  // A constructed sheet: a page whose Content-Security-Policy refuses inline styles can't strip
  // it (Firefox applies the page's policy to what a content script adds).
  try {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(CSS);
    shadow.adoptedStyleSheets = [sheet];
  } catch {
    const style = document.createElement("style");
    style.textContent = CSS;
    shadow.appendChild(style);
  }
  // Parsed and added, never assigned as HTML: the markup is a constant (video/look.js), and
  // addons.mozilla.org's review accepts innerHTML of a literal only.
  shadow.append(...new DOMParser().parseFromString(MARKUP, "text/html").body.childNodes);
  shadow.querySelector(".go img").src = LOGO;
  const pill = shadow.querySelector(".pill");
  const go = shadow.querySelector(".go");
  const label = shadow.querySelector(".label");
  const more = shadow.querySelector(".more");
  const closeBtn = shadow.querySelector(".close");
  const menu = shadow.querySelector(".menu");
  const item = (act) => menu.querySelector(`[data-act="${act}"]`);
  // The qualities' menu: its message, its rows, "Open in…".
  const picks = shadow.querySelector(".picks");
  const note = picks.querySelector(".note");
  const rows = picks.querySelector(".rows");
  const tabs = picks.querySelector(".tabs");
  const tabList = [...tabs.querySelectorAll("[data-tab]")];
  const qualities = picks.querySelector(".qualities");
  const openRow = picks.querySelector('[data-act="window"]');
  // "Whole playlist…", on a YouTube watch page played from a playlist (listPage).
  const listRow = picks.querySelector('[data-act="list"]');
  // "Download all N videos", on a page with several streams (its players').
  const allRow = picks.querySelector('[data-act="all"]');
  // Said to a screen reader only (a row picked before the app's list came).
  const live = picks.querySelector(".live");
  // Options' size and look (`panelOpts`) on the button and its two menus: classes the sheet
  // (video/look.js) knows; "auto" follows the system's light or dark scheme.
  function dress() {
    for (const el of [pill, menu, picks]) {
      for (const s of ["small", "large"]) el.classList.toggle(s, panelOpts.size === s);
      for (const l of ["auto", "light", "dark"]) el.classList.toggle(l, panelOpts.look === l);
    }
  }
  dress();
  // Which of the two menus is open (`menuOpen`).
  let panel = menu;
  pill.dir = ext.i18n.getMessage("@@bidi_dir") || "ltr";
  menu.dir = pill.dir;
  picks.dir = pill.dir;
  const idleLabel = t("video_download");
  label.textContent = idleLabel;
  go.title = `${idleLabel} — ${t("video_drag")}`;
  go.setAttribute("aria-label", idleLabel);
  more.title = t("video_more");
  more.setAttribute("aria-label", t("video_more"));
  closeBtn.title = `${t("video_close")} — ${t("video_hide_here")}`;
  closeBtn.setAttribute("aria-label", t("video_close"));
  item("download").textContent = idleLabel;
  item("hide").textContent = t("video_hide_here");
  // The site without its www.: the app's list takes a name's subdomains too (background.js
  // sends it so), so it stays off www., m. and the bare name alike.
  const site = host.replace(/^www\./i, "");
  item("never").textContent = ext.i18n.getMessage("video_never_site", [site]) || `Never on ${site}`;
  item("settings").textContent = t("video_settings");
  picks.setAttribute("aria-label", idleLabel);
  rows.setAttribute("aria-label", idleLabel);
  tabs.setAttribute("aria-label", idleLabel);
  tabs.dir = pill.dir;
  for (const b of tabList) b.textContent = t(b.dataset.tab === "audio" ? "video_tab_audio" : "video_tab_video");
  openRow.textContent = t("video_open_mdm");
  listRow.textContent = t("video_whole_list");

  // ---- which video ----------------------------------------------------------------------------
  const videos = document.getElementsByTagName("video");
  const audios = document.getElementsByTagName("audio");

  // Videos and sound players inside open shadow roots (players built as web components), looked
  // for again every few seconds at most (`now`: at once, for a player media.js says plays there).
  let shadowed = [];
  let shadowedAt = 0;
  function shadowVideos(now = false) {
    if (!now && Date.now() - shadowedAt < 3000) return shadowed;
    shadowedAt = Date.now();
    const found = [];
    const walk = (root, depth) => {
      if (depth > 4) return;
      const w = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);
      for (let n = w.nextNode(), seen = 0; n && seen < 20000; n = w.nextNode(), seen++) {
        if (n.shadowRoot) {
          found.push(...n.shadowRoot.querySelectorAll("video, audio"));
          walk(n.shadowRoot, depth + 1);
        }
      }
    };
    walk(document.documentElement, 0);
    shadowed = found;
    return found;
  }

  // A video's box on the page: its own; or, while YouTube's player hasn't given it one (nothing
  // played yet: autoplay held back, "Sign in to confirm you're not a bot" or another message in
  // its place, a player waiting for its click), its player's, when that player is on the page
  // to be seen (what is at its middle is its own): the button shows over the video all the same.
  function boxOf(v) {
    const r = v.getBoundingClientRect();
    if (v === DOCK || !(v instanceof HTMLVideoElement) || (r.width >= MIN_W && r.height >= MIN_H)) return r;
    const p = v.closest(".html5-video-player");
    if (!p) return r;
    const box = p.getBoundingClientRect();
    if (box.width < MIN_W || box.height < MIN_H) return r;
    const x = box.left + box.width / 2;
    const y = box.top + box.height / 2;
    if (x < 0 || y < 0 || x > innerWidth || y > innerHeight) return box;
    const at = document.elementFromPoint(x, y);
    return at && (p.contains(at) || at === root) ? box : r;
  }

  function eligible(v) {
    // The sound with nothing to point at, on its player's bar (#audio): while it is there.
    if (v === DOCK) return dockLive();
    if (!v.isConnected || isDismissed(v)) return false;
    const audio = v instanceof HTMLAudioElement;
    // Options → Download panels: over videos, over sound players, or one of them.
    if (!(audio ? panelOpts.audio : panelOpts.video)) return false;
    if (!showsAsPlayer(v)) return false;
    // A short muted loop without controls: a moving picture, not something to save.
    if (v.muted && v.loop && !v.controls && !(v.duration > CLIP_S)) return false;
    // Shorter than Options' least length (known once the player has loaded it; a live stream's is
    // endless): no button.
    return longEnough(v.duration, panelOpts.minSeconds);
  }

  // Does the page show `v` as a player one can point at: a video big enough to be content, a sound
  // player with its own controls, visible?
  function showsAsPlayer(v) {
    const r = boxOf(v);
    const audio = v instanceof HTMLAudioElement;
    // A smaller one, its frame's stream known: video/soon.js.
    if (audio ? !v.controls || r.width < MIN_W || r.height < MIN_AUDIO_H : (r.width < MIN_W || r.height < MIN_H) && !ctx.small(v, r)) {
      return false;
    }
    const s = getComputedStyle(v);
    return s.visibility !== "hidden" && s.display !== "none" && Number(s.opacity) > 0.05;
  }

  // The topmost eligible video under (x, y): players lay their controls over the video, so the
  // video itself rarely gets the pointer's events.
  function videoAt(x, y) {
    let best = null;
    for (const v of [...videos, ...audios, ...shadowVideos()]) {
      const r = boxOf(v);
      if (x < r.left || x > r.right || y < r.top || y > r.bottom || !eligible(v)) continue;
      if (!best || r.width * r.height < best.r.width * best.r.height) best = { v, r };
    }
    return best && best.v;
  }

  // ---- showing and hiding ---------------------------------------------------------------------
  function attach() {
    // Over the video in fullscreen: inside the fullscreen element (a fullscreen <video> itself
    // can't hold it: then it hides). The dock hides in fullscreen.
    const fs = document.fullscreenElement;
    if (video === DOCK) {
      if (root.parentNode !== document.documentElement) document.documentElement.appendChild(root);
      return !fs;
    }
    const parent = fs && fs !== video && fs.contains(video) ? fs : document.documentElement;
    if (root.parentNode !== parent) parent.appendChild(root);
    return !(fs && (fs === video || !fs.contains(video)));
  }

  function show(v) {
    if (video !== v) {
      video = v;
      held = null;
      closeMenu();
    }
    if (!attach()) return hide(true);
    if (!flashing) setIdle(v);
    root.style.setProperty("display", "block", "important");
    position();
    if (!pill.classList.contains("shown")) requestAnimationFrame(() => pill.classList.add("shown"));
    if (!raf) raf = requestAnimationFrame(tick);
    // A stream the player plays, which the app reads itself: its qualities asked as the button
    // shows, so they are there when the menu opens.
    askAhead(v, "stream");
  }

  // `now`: at once and whatever has the focus (dismissed, the video gone).
  function hide(now) {
    if (!now && (menuOpen || dragging || keyboardOn())) return;
    pinned = null;
    if (now) {
      held = null;
      closeMenu();
      shadow.activeElement?.blur();
    }
    pill.classList.remove("shown", "resting");
    cancelAnimationFrame(raf);
    raf = 0;
    const was = video;
    setTimeout(() => {
      if (!pill.classList.contains("shown") && video === was) root.style.setProperty("display", "none", "important");
    }, now || reduced ? 0 : 180);
  }

  // What the button sends for `v` (its rectangle `r`): see `download`.
  function describe(v, r) {
    const url = v === DOCK ? dockAddress() : videoPage(v);
    // Its own plain file (not a stream the page assembles, blob:). Not beside a post a big site's
    // reader knows (#689): the app would take the file over the post, its title and qualities.
    const file = /^https?:/i.test(v.currentSrc || "") ? v.currentSrc : "";
    const post = Boolean(url) && url !== location.href && SITES.some((s) => s.hosts.test(siteName(host)));
    return {
      drm: isProtected(v),
      src: post ? "" : file,
      // Its own file all the same, for the menu's files the page played (the background's
      // videoFiles): the very file the player plays, whatever names the post.
      played: file,
      url,
      // The middle of the video: where the background asks the page's own player what it plays.
      at: { x: r.left + r.width / 2, y: r.top + r.height / 2 },
    };
  }

  // The video just went from under the button (#503): what it was, kept. What was taken as the
  // pointer reached the button, when that was a moment ago; else the video as it is now.
  function hold() {
    const now = Date.now();
    const d = entered && entered.v === video && now - entered.t < 1000 ? entered.d : describe(video, lastRect);
    return { r: lastRect, at: chosen ? place : (auto.v === video && auto.at) || place, d, since: now };
  }

  // While shown: follow the video (scrolling, layout) and fade when the pointer rests.
  function tick() {
    raf = 0;
    if (!video) return hide(true);
    const onButton = root.matches(":hover");
    if (!video.isConnected || !eligible(video)) {
      if (!held && lastRect && !isDismissed(video)) held = hold();
      const r = held && held.r;
      const over =
        r && pointer.x >= r.left && pointer.x <= r.right && pointer.y >= r.top && pointer.y <= r.bottom;
      if (!held || !(onButton || menuOpen || dragging || keyboardOn() || (over && Date.now() - held.since < HOLD_MS))) {
        const was = held;
        held = null;
        video = null;
        if (backToDock()) return;
        // Left after it was held: it fades, as when the pointer leaves a video.
        return was ? hide() : hide(true);
      }
      position();
      raf = requestAnimationFrame(tick);
      return;
    }
    held = null;
    const r = boxOf(video);
    const over =
      pointer.x >= r.left && pointer.x <= r.right && pointer.y >= r.top && pointer.y <= r.bottom;
    // The qualities' menu for a video this element no longer plays, or a page left: it goes.
    if (menuOpen && panel === picks && !(job && current(job))) closeMenu();
    // What was asked ahead, for another page or video: called off. The pointer resting over the
    // video a moment: its qualities asked ahead (on the video's own page only, askAhead).
    checkAhead();
    const resting = `${location.href}\n${video.currentSrc}`;
    if (dwell.v !== video || dwell.key !== resting) dwell = { v: video, key: resting, since: Date.now(), done: false };
    else if (!dwell.done && over && Date.now() - dwell.since >= AHEAD_DWELL_MS) {
      dwell.done = true;
      askAhead(video, "rest");
    }
    const near =
      pointer.x >= r.left - NEAR_PX && pointer.x <= r.right + NEAR_PX &&
      pointer.y >= r.top - NEAR_PX && pointer.y <= r.bottom + NEAR_PX;
    const now = Date.now();
    if (near || onButton) nearAt = now;
    const stays = near || now - nearAt < LINGER_MS;
    // Shown because it started playing (autoShow): it stays, faded, while it plays in view.
    const auto = autoplayed === video && !video.paused && inView(video);
    const inUse = onButton || menuOpen || dragging || keyboardOn();
    pill.classList.toggle("resting", auto && !inUse && !(stays && now - lastMove <= IDLE_MS));
    if (!auto && !inUse && (!stays || now - lastMove > IDLE_MS)) {
      if (backToDock()) return;
      return hide();
    }
    position();
    raf = requestAnimationFrame(tick);
  }

  // The pointer left another video while the page's sound plays on (the dock): back on its bar.
  function backToDock() {
    if (video === DOCK || !dockLive() || DOCK.paused || menuOpen || dragging) return false;
    autoplayed = DOCK;
    show(DOCK);
    return true;
  }

  // At least half of `v` in the window.
  function inView(v) {
    const r = boxOf(v);
    const w = Math.max(0, Math.min(r.right, innerWidth) - Math.max(r.left, 0));
    const h = Math.max(0, Math.min(r.bottom, innerHeight) - Math.max(r.top, 0));
    return r.width > 0 && r.height > 0 && (w * h) / (r.width * r.height) >= 0.5;
  }

  // A video that starts playing in view (a feed's autoplay, a page's own player) gets the button
  // at once, faded until the pointer comes (`resting`), as the media the page plays is ready to
  // save. The pointer's own video keeps it; one played automatically gives it to the next.
  // A sound playing with nothing to point at gets it on its player's bar (dockOn). What the player
  // plays, and its qualities, are asked for once it has played a second in view (FILES_PLAY_MS),
  // so the menu has them.
  let autoplayed = null;
  let filesTimer = 0;
  const FILES_PLAY_MS = 1000;
  const HIDDEN_VIDEO_MS = 700;
  function autoShow(v) {
    if (never || dragging || menuOpen || document.hidden || !(v instanceof HTMLMediaElement)) return;
    ask().then(() => {
      if (allowed !== true || menuOpen || dragging || v.paused) return;
      // A sound: on its bar. A video hidden as it starts (a player fading its picture in, as
      // TikTok's does) only if it stays so a moment: else it gets the button itself.
      if (hiddenSound(v) && !(v instanceof HTMLVideoElement)) return dockOn({ el: v });
      if (hiddenSound(v)) {
        return void setTimeout(() => {
          if (!v.paused && hiddenSound(v)) dockOn({ el: v });
          else if (!v.paused) autoShow(v);
        }, HIDDEN_VIDEO_MS);
      }
      if (!eligible(v) || !inView(v)) return;
      if (video && video !== v && pill.classList.contains("shown") && autoplayed !== video) return;
      autoplayed = v;
      show(v);
      clearTimeout(filesTimer);
      filesTimer = setTimeout(() => {
        if (video !== v || autoplayed !== v || v.paused || !eligible(v)) return;
        askFilesAhead(v, describe(v, boxOf(v)));
        // Its qualities too, as a pointer resting on it would ask them (its own page only): the
        // menu has them when it opens, not a wait.
        askAhead(v, "rest");
      }, FILES_PLAY_MS);
    });
  }

  // At most one look per frame, however fast the pointer moves.
  function onMove(e) {
    pointer = { x: e.clientX, y: e.clientY };
    lastMove = Date.now();
    if (!scan) scan = requestAnimationFrame(look);
  }

  function look() {
    scan = 0;
    if (dragging || never || (allowed === false && answered())) return;
    // Kept on its video while the qualities' menu is open (pointerTarget).
    const v = pointerTarget(videoAt(pointer.x, pointer.y), video, menuOpen && panel === picks);
    if (!v) return;
    if (!answered()) return void ask().then(() => allowed && look());
    show(v);
  }

  // One question at a time; while it is out, the button waits for its answer.
  function ask() {
    if (never) {
      allowed = false;
      return Promise.resolve();
    }
    if (answered()) return Promise.resolve();
    asking = asking || send({ type: "panel" }).then(async (r) => {
      allowed = !never && Boolean(r && r.on);
      askedAt = Date.now();
      if (allowed) {
        panelOpts = panelLook(r);
        // Options' corner, unless it was dragged somewhere on this site (below).
        if (!chosen) place = CORNER_SPOTS[panelOpts.corner];
        dress();
      }
      // Switched off meanwhile: gone now, unless the menu or a drag has it in hand.
      if (!allowed && video && !menuOpen && !dragging) {
        video = null;
        hide(true);
      }
      if (allowed && !placed) {
        placed = true;
        try {
          const { positions } = await ext.storage.local.get({ positions: {} });
          if (positions[host]) {
            place = snap(positions[host]);
            chosen = true;
          }
        } catch {
          // Default spot.
        }
      }
    }).finally(() => (asking = null));
    return asking;
  }

  // The click: the app looks the video up and its qualities open in a menu here. An app that can't
  // (an older one, another DDM chosen) gets the click as it always was: its Download video window.
  async function download() {
    // The button again while its qualities are open: they close.
    if (menuOpen && panel === picks) return closeMenu();
    if (busy || !video) return;
    busy = true;
    try {
      closeMenu();
      // Asked now, not kept: one <video> plays many videos at the same address (a feed's
      // previews). A video gone from under the button: what it played then (#503).
      const d = held ? held.d : describe(video, boxOf(video));
      // Encrypted (DRM): no tool can save it; say so rather than send it.
      if (d.drm) return flash("err", protectedText(video));
      const asked = askedOf(d, video);
      // A sound (the dock, a sound player) or YouTube Music: the menu opens on its Audio tab.
      const audioFirst = isAudio(video) || /^music\.youtube\.com$/i.test(location.hostname);
      const j = { video, src: playedFor(video, asked), href: location.href, asked, started: Date.now(), token: "", count: 0, direct: [], base: [], audioFirst };
      job = j;
      clicked = { key: aheadKey(video, j.asked), at: j.started };
      // The files the page played, asked beside the app's lookup: their rows come in a moment,
      // whatever the app takes.
      j.filesAsked = askFiles(j);
      // The qualities the page itself names: their rows the moment they are read, never waiting
      // for the app (askPage).
      j.pageAsked = askPage(j);
      // The menu opens at once, saying it is looking; an answer that needs none and comes first
      // (no lookups here: the window) shows none.
      const opening = setTimeout(() => openPicks(j), 40);
      // Asked ahead already (the pointer rested on the button, or over the video on its page):
      // that answer, as soon as it is there; else asked now.
      const early = await takeAhead(j);
      const r = early.reply || (await within(askLookup(j.asked), LOOKUP_MS));
      // A lookup the background kept for this video (asked ahead, or a click before): followed as
      // one asked ahead (asked again once if the app forgot it).
      if (r && r.kept) j.ahead = true;
      clearTimeout(opening);
      await firstAnswer(j, r);
    } finally {
      busy = false;
    }
  }

  // What the lookup's first answer `r` comes to (the click's own, or the one asked ahead): the
  // menu follows it, the page's own qualities (askPage) listed as the app says it will list them
  // (`merge`), and a row of theirs picked meanwhile sent now by what it is, to an app that takes
  // one so (`early`: sendWanted).
  async function firstAnswer(j, r) {
    const s = replyState(r);
    if (!s || !current(j)) return;
    const a = lookupAction(s, t);
    // No lookups here, or an answer that isn't one: the click as it was, once.
    if (a.act === "window") return await useWindow(j);
    // A video it can't tell, or the button off here: a word on the button, no menu. In a feed,
    // or where nothing names the video, the files its player played still are its own: they
    // alone are offered.
    if (a.act === "flash") {
      if (s.state !== "off") await j.filesAsked;
      if (s.state !== "off" && current(j) && j.direct.length) {
        openPicks(j);
        picks.setAttribute("aria-busy", "false");
        picks.classList.remove("refining");
        said("");
        return void listRows(j, []);
      }
      closeMenu();
      dropLookup();
      return flash(a.kind, a.text);
    }
    openPicks(j);
    if (a.act === "follow") {
      if (typeof s.token === "string") j.token = s.token;
      j.early = s.early === true;
      const merge = typeof s.merge === "boolean" ? s.merge : j.pageMerge;
      // Listed already as the background guessed (DDM's last word): again only if it said otherwise.
      if (j.page && (merge !== j.pageMerge || !j.provisional)) offerPage(j, pageChoices(j.page, merge, audioLabel));
      j.merge = merge;
      sendWanted(j);
    }
    follow(j, s);
  }

  // The menu's rows: the page's files (those the app's own video rows don't stand for, `own`),
  // then `base` (the page's qualities, the app's, or none).
  function listRows(j, base) {
    j.base = base;
    const files = j.direct.filter((r) => !(r.own && base.some((b) => b.choice >= 0 && (r.audio ? b.key === "audio" : !b.audio))));
    return applyRows(j, [...files, ...base]);
  }

  // The app forgot the lookup asked ahead (it restarted, or kept it past its ten minutes): asked
  // again now, once.
  async function relook(j) {
    j.retried = true;
    j.ahead = false;
    const r = await within(askLookup(j.asked), Math.max(0, j.started + LOOKUP_MS - Date.now()));
    return firstAnswer(j, r);
  }

  // A short confirmation on the button itself, then back to normal.
  function flash(kind, text) {
    flashing = true;
    pill.classList.remove("ok", "err");
    pill.classList.add(kind);
    label.textContent = text;
    lastMove = Date.now();
    position();
    setTimeout(() => {
      flashing = false;
      pill.classList.remove(kind);
      if (video) {
        setIdle(video);
        position();
      } else {
        label.textContent = idleLabel;
      }
    }, 2200);
  }

  function openMenu() {
    closeMenu();
    panel = menu;
    menuOpen = true;
    menu.classList.add("open");
    more.setAttribute("aria-expanded", "true");
    position();
    menu.querySelector("button").focus();
  }

  // Closes whichever menu is open; the qualities' takes its lookup with it.
  function closeMenu() {
    if (!menuOpen) return;
    const back = panel === picks && picks.contains(shadow.activeElement);
    menuOpen = false;
    panel.classList.remove("open");
    more.setAttribute("aria-expanded", "false");
    if (panel !== picks) return;
    go.setAttribute("aria-expanded", "false");
    picks.setAttribute("aria-busy", "false");
    picks.style.height = "";
    dropLookup();
    // The keyboard's focus back on the button, not lost with the menu (the mouse's goes with it).
    if (back && lastInput === "key") go.focus();
    else if (back) shadow.activeElement.blur();
  }

  menu.addEventListener("click", (e) => {
    if (!e.isTrusted) return;
    const act = e.target.closest("[data-act]")?.dataset.act;
    if (act) run(act);
  });

  async function run(act) {
    if (act === "download") return download();
    closeMenu();
    if (act === "hide") {
      held = null;
      dismissed.set(video, playing(video));
      if (video.currentSrc && !video.currentSrc.startsWith("blob:")) dismissedSrc.add(video.currentSrc);
      video = null;
      return hide(true);
    }
    if (act === "never") {
      never = true;
      allowed = false;
      video = null;
      hide(true);
      ctx.wholeGone();
      return send({ type: "hide-site" });
    }
    if (act === "settings") {
      // Options open in DDM; when it can't be reached, the button says so (nothing opened).
      const r = await send({ type: "options" });
      if (!r.ok && !r.gone && video) flash("err", t("video_failed"));
    }
  }

  more.addEventListener("click", () => (menuOpen && panel === menu ? closeMenu() : openMenu()));
  // X: gone from this video (as the menu's "Hide on this video"); the next video gets it again.
  closeBtn.addEventListener("click", (e) => {
    if (e.isTrusted && video) run("hide");
  });

  // The qualities' rows: only the user's own clicks.
  picks.addEventListener("click", (e) => {
    if (!e.isTrusted) return;
    choosePick(e.target.closest("button"));
  });
  // The pointer off the menu: it may take the height its rows need again (applyRows held it).
  picks.addEventListener("pointerleave", () => {
    if (!picks.style.height) return;
    picks.style.height = "";
    position();
  });

  // The pointer reached the button: what the video plays now, kept in case the page stops it for
  // that (a hover-to-play preview, #503); and its qualities asked ahead, for the click.
  root.addEventListener("pointerenter", () => {
    if (video && !held && video.isConnected && eligible(video)) {
      entered = { v: video, d: describe(video, boxOf(video)), t: Date.now() };
      askAhead(video, "hover");
      askFilesAhead(video, entered.d);
    }
  });

  // Keyboard: Enter / Space (a real button's click without a pointer).
  go.addEventListener("click", (e) => {
    if (e.detail === 0 && e.isTrusted) download();
  });

  // The button's context, for its parts in video/ (each made once, below): its state read and
  // written through accessors, its functions, constants and elements.
  const ctx = {
    get aheadJob() { return aheadJob; }, set aheadJob(v) { aheadJob = v; },
    get aheadOff() { return aheadOff; }, set aheadOff(v) { aheadOff = v; },
    get aheadTimer() { return aheadTimer; }, set aheadTimer(v) { aheadTimer = v; },
    get allowed() { return allowed; }, set allowed(v) { allowed = v; },
    get auto() { return auto; }, set auto(v) { auto = v; },
    get autoplayed() { return autoplayed; }, set autoplayed(v) { autoplayed = v; },
    get busy() { return busy; }, set busy(v) { busy = v; },
    get chosen() { return chosen; }, set chosen(v) { chosen = v; },
    get clicked() { return clicked; }, set clicked(v) { clicked = v; },
    get dragging() { return dragging; }, set dragging(v) { dragging = v; },
    get held() { return held; }, set held(v) { held = v; },
    get job() { return job; }, set job(v) { job = v; },
    get lastInput() { return lastInput; }, set lastInput(v) { lastInput = v; },
    get lastMove() { return lastMove; }, set lastMove(v) { lastMove = v; },
    get lastRect() { return lastRect; }, set lastRect(v) { lastRect = v; },
    get menuOpen() { return menuOpen; }, set menuOpen(v) { menuOpen = v; },
    get never() { return never; }, set never(v) { never = v; },
    get panel() { return panel; }, set panel(v) { panel = v; },
    get panelOpts() { return panelOpts; }, set panelOpts(v) { panelOpts = v; },
    get pinned() { return pinned; }, set pinned(v) { pinned = v; },
    get place() { return place; }, set place(v) { place = v; },
    get video() { return video; }, set video(v) { video = v; },
    AHEAD_KEEP_MS, AHEAD_RETRY_MS, AHEAD_TRIES, AUTO_MS, CLIP_S, CORNER_SPOTS, DRAG_PX, INSET,
    MIN_AUDIO_H, MIN_W, SETTLE_S, ask, audios, autoShow, boxOf, closeMenu, describe, download, ext,
    allRow, flash, go, host, idleLabel, inView, isDismissed, label, landedAt, lang, listRow, listRows, live,
    menu, more, note, openRow, picks, pill, privateWindow, qualities, relook, root, rows, run, send,
    shadow, shadowVideos, show, showsAsPlayer, t, tWith, tabList, tabs, teardown, videos,
  };
  for (const p of ["dock", "place", "ahead", "picks", "soon", "whole"]) Object.defineProperties(ctx, Object.getOwnPropertyDescriptors(parts[p](ctx)));
  const {
    DOCK, aheadKey, applyRows, askAhead, askFiles, askFilesAhead, askLookup, askPage, askedOf, audioLabel,
    checkAhead, choosePick, current, dockAddress, dockLive, dockOn, dropAhead, dropLookup, follow,
    heard, hiddenSound, isAudio, isProtected, looseNews, offerPage, openPicks, playedFor, position,
    protectedText, said, sendWanted, setIdle, snap, takeAhead, useWindow, within,
  } = ctx;

  // ---- wiring -----------------------------------------------------------------------------------
  // The extension updated or removed under this page: the button and its listeners go (a fresh
  // copy of this script comes with the new extension).
  function teardown() {
    dropLookup();
    // Cut off from the extension: nothing more can be said to the app (dropAhead's message goes
    // nowhere), and the background calls it off with the tab's next page.
    aheadJob = null;
    clearTimeout(aheadTimer);
    clearTimeout(filesTimer);
    clearTimeout(settleTimer);
    cancelAnimationFrame(raf);
    cancelAnimationFrame(scan);
    removeEventListener("pointermove", onMove, true);
    removeEventListener("keydown", onTab, true);
    removeEventListener("ddm-media", looseNews, true);
    root.remove();
    ctx.wholeGone?.();
    never = true;
    allowed = false;
    video = null;
    ctx.dock = null;
  }
  globalThis.__mdmVideoButton = { alive: () => Boolean(ext.runtime?.id), teardown };
  // Players out of reach (media.js, in the page's own world), and the background's word that the
  // tab makes sound: the dock (#audio).
  addEventListener("ddm-media", looseNews, true);
  try {
    ext.runtime.onMessage.addListener((m) => {
      if (m && m.type === "ddm-audible") heard(m.on === true, m.media === true);
      // The tab loaded a stream for this frame: the button at once (video/soon.js).
      if (m && m.type === "ddm-stream") ctx.streamSeen();
      // DDM turned off or on from the toolbar button: asked again now (off: the button goes).
      if (m && m.type === "ddm-switch") {
        askedAt = 0;
        ask().then(ctx.wholeMoved);
      }
    });
  } catch {
    // Cut off from the extension already.
  }
  addEventListener("pointermove", onMove, { capture: true, passive: true });
  addEventListener("pointerdown", (e) => {
    if (e.isTrusted) lastInput = "pointer";
    if (menuOpen && !e.composedPath().includes(root)) closeMenu();
  }, { capture: true, passive: true });
  // The keyboard in use (any key, in the page or the button's menu): see focusHere.
  addEventListener("keydown", (e) => {
    if (e.isTrusted) lastInput = "key";
  }, { capture: true, passive: true });
  // A video with the keyboard's focus, or a player around one (its controls), gets the button
  // too, kept while the focus stays there; Tab goes from there to the button.
  addEventListener("focusin", (e) => {
    if (!(e.target instanceof Element) || e.composedPath().includes(root)) return;
    const t = e.target;
    const v =
      t instanceof HTMLMediaElement ? t : [...t.querySelectorAll("video, audio")].find(eligible) || null;
    if (!v || !eligible(v)) return;
    focusedPlayer = t;
    ask().then(() => {
      if (!allowed) return;
      lastMove = Date.now();
      show(v);
    });
  }, true);
  // Tab on the focused player moves into the button first; Tab from the button goes back to
  // the player and on from there (its own controls next), as if the button sat at its start.
  let tabOn = 0;
  function onTab(e) {
    if (e.key !== "Tab" || e.shiftKey) return;
    // The Tab that just left the button: on from the player, as the browser goes.
    if (Date.now() - tabOn < 100) {
      tabOn = 0;
      return;
    }
    if (video && playerFocused() && root.style.getPropertyValue("display") === "block") {
      go.focus();
      e.preventDefault();
    }
  }
  addEventListener("keydown", onTab, true);
  go.addEventListener("keydown", (e) => {
    if (e.key === "Tab" && !e.shiftKey && focusedPlayer && focusedPlayer.isConnected) {
      tabOn = Date.now();
      focusedPlayer.focus();
    }
  });
  document.addEventListener("fullscreenchange", () => video && show(video));
  // Not on the window's blur: a page in a window without the focus (a popup player beside
  // another window, another browser's window in front) still gets the pointer, and the button
  // with it. A hidden page (another tab, minimised) has it go.
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) return void (video && hide(true));
    // Back to a tab whose sound played on meanwhile: its button on its bar again.
    if (ctx.heardOn) heard(true, ctx.heardMedia);
  });
  // The pointer out of the window: no longer over any video (the button lingers, then fades).
  document.addEventListener("pointerout", (e) => {
    if (!e.relatedTarget && e.isTrusted) pointer = { x: -1e6, y: -1e6 };
  }, { passive: true });
  // The page left: what was asked ahead for it is called off (the background does it too, with
  // the tab's next page).
  addEventListener("pagehide", () => dropAhead());
  // The page's own video (a watch page: askAhead's "rest" asks only there) asked about as soon as
  // it loads or plays, the pointer anywhere: its qualities are ready by the time of the click. A
  // page that moves in place (YouTube's next video) loads its next one in the same element.
  const eager = (v) => {
    // A sound player too: the app's answer is then here when it plays (the button on its bar at once).
    if (never || !(v instanceof HTMLMediaElement)) return;
    // Options' settings (eligible goes by them) as the app's answer says.
    ask().then(() => {
      if (!(v instanceof HTMLVideoElement) || allowed !== true || !eligible(v)) return;
      // A stream it plays (anywhere, a feed's too: the app reads it itself, no yt-dlp), else its
      // own page's video.
      askAhead(v, "stream");
      askAhead(v, "rest");
      // A Short: asked once it has played a moment (asksAhead's `settled`), not as it is swiped past.
      if (/^\/shorts\//.test(location.pathname) && !v.paused) {
        clearTimeout(settleTimer);
        const href = location.href;
        settleTimer = setTimeout(() => {
          if (location.href === href && !v.paused && v.isConnected) askAhead(v, "rest");
        }, SETTLE_S * 1000 + 250);
      }
    });
  };
  for (const kind of ["loadedmetadata", "playing"]) {
    addEventListener(kind, (e) => e.isTrusted && eager(e.target), { capture: true, passive: true });
  }
  for (const v of document.querySelectorAll("video")) if (v.readyState >= 1) eager(v);
  // A page that moves in place (YouTube's next video, a Short swiped to, a playlist's next; other
  // sites' too): its player often loads the next video before the address changes, and then
  // `loadedmetadata` and `playing` came while the address was the last video's. As the address
  // changes, what was asked ahead for the page left is called off, and the page's video is asked
  // about anew at once; the button over it says what it does now (its menu, for the last video,
  // closes by itself: tick). YouTube says so (yt-navigate-finish), the browser's history does
  // (popstate, and the Navigation API's current entry for history.pushState, where there is one);
  // nothing looks on a timer of its own.
  let lastHref = location.href;
  function moved() {
    if (location.href === lastHref) return;
    lastHref = location.href;
    checkAhead();
    ctx.wholeMoved();
    entered = null;
    if (never) return;
    for (const v of videos) if (v.readyState >= 1) eager(v);
    if (video && video !== DOCK && !flashing) setIdle(video);
  }
  addEventListener("yt-navigate-finish", () => moved(), true);
  addEventListener("popstate", () => setTimeout(moved, 0));
  try {
    globalThis.navigation?.addEventListener("currententrychange", () => setTimeout(moved, 0));
  } catch {
    // No Navigation API here: YouTube's own word and the history's.
  }
  // A video starting to play: the button over it, faded (autoShow); a sound with nothing to point
  // at, on its bar (#audio); one playing already too.
  addEventListener("playing", (e) => e.isTrusted && autoShow(e.target), { capture: true, passive: true });
  for (const v of document.querySelectorAll("video, audio")) if (!v.paused) autoShow(v);
  // A playlist's own page: its button, with no player to point at (video/whole.js).
  ctx.wholeMoved();
  // The keyboard on the button: as the pointer reaching it.
  go.addEventListener("focus", () => {
    if (video && !held && go.matches(":focus-visible")) askAhead(video, "hover");
  });
})();
