// A whole playlist at one click, a part of the download button over videos (video.js), made once
// with its context. On a video YouTube plays from a playlist the button itself says both:
// "This video" and "Whole playlist (6)". On the playlist's own page, which has no player to put a
// button on, a button of the same look stands in the window's corner: "Download this playlist
// (6 videos)". Either one opens DDM's window for the list: which videos, one quality, subtitles.
(() => {
  const parts = (globalThis.__ddmVideoParts = globalThis.__ddmVideoParts || {});

  // A playlist's own page, as the app is given it; null for any other page, and for a list that
  // is YouTube's as it plays or the person's own (Watch later), which nobody else can open.
  function ownListPage(href) {
    try {
      const url = new URL(href);
      if (!/^(?:(?:www|m|music)\.)?youtube\.com$/.test(url.hostname) || !/^\/playlist\/?$/.test(url.pathname)) return null;
      const id = url.searchParams.get("list") || "";
      return /^[\w-]{10,64}$/.test(id) && !/^(?:RD|TLPQ|TLGG|UL)/.test(id) ? `https://www.youtube.com/playlist?list=${id}` : null;
    } catch {
      return null;
    }
  }

  // How many videos the list `id` has, 0 when the page doesn't say: what its panel beside the
  // player says (`place`: "2 / 6"), else the page's links to its videos (`hrefs`), while they are
  // fewer than a page shows at first (a longer list comes as one scrolls).
  const SHOWN_AT_FIRST = 100;
  function listSize(id, hrefs, place) {
    const of = /^\s*\d[\d.,\s]*\/\s*(\d[\d.,\s]*)$/.exec(String(place || ""));
    const said = of ? Number(of[1].replace(/\D/g, "")) : 0;
    if (said > 0) return said;
    const videos = new Set();
    for (const href of hrefs) {
      try {
        const url = new URL(href, "https://www.youtube.com/");
        const v = url.searchParams.get("v");
        if (v && url.searchParams.get("list") === id) videos.add(v);
      } catch {
        // No address.
      }
    }
    return videos.size < SHOWN_AT_FIRST ? videos.size : 0;
  }

  // The button's words for a list of `n` videos (0: how many isn't known).
  function wholeText(n, page, t, lang) {
    const count = n > 1 ? n.toLocaleString(lang) : "";
    if (page) return count ? t("video_list_page_count", count) : t("video_list_page");
    return count ? t("video_whole_count", count) : t("video_whole");
  }

  parts.lists = { ownListPage, listSize, wholeText };

  parts.whole = (ctx) => {
    const { ask, boxOf, lang, pill, root, send, shadow, t } = ctx;
    const { CSS, LOGO } = parts.look;
    const { listPage } = parts.qualities;
    const button = shadow.querySelector(".whole");
    // The tab's own page only, never a frame in it.
    const onTop = () => window === window.top;
    // A video narrower than this has the list in its menu only: both halves would cover it.
    const BOTH_W = 480;

    // The size read from the page, kept a moment (the button is placed on every frame).
    let read = { list: "", n: 0, at: 0 };
    function sizeOf(list) {
      const now = Date.now();
      if (read.list !== list || now - read.at > 1500) {
        const id = new URL(list).searchParams.get("list");
        const hrefs = [...document.querySelectorAll('a[href*="list="]')].map((a) => a.getAttribute("href"));
        const place = document.querySelector("ytd-playlist-panel-renderer .index-message, ytd-playlist-panel-renderer .index-message-wrapper");
        read = { list, n: listSize(id, hrefs, place && place.textContent), at: now };
      }
      return read.n;
    }

    // ---- on the video: "This video | Whole playlist (6)" ------------------------------------------
    // Over the page's main player only: a preview of another video is no part of the list. True
    // while the list's half shows.
    function offerWhole(v) {
      const main = v instanceof HTMLVideoElement && onTop() && v.closest("#movie_player") && boxOf(v).width >= BOTH_W;
      const list = main ? listPage(location.href) : null;
      button.hidden = !list;
      if (!list) return false;
      const text = wholeText(sizeOf(list), false, t, lang);
      if (button.textContent !== text) button.textContent = text;
      button.title = t("video_list_page");
      return true;
    }
    button.addEventListener("click", (e) => {
      if (!e.isTrusted || ctx.busy || !ctx.video) return;
      ctx.closeMenu();
      sendList(listPage(location.href), (kind, text) => ctx.flash(kind, text));
    });

    // The app's window for the list at `url`; `said`: what came of it, in words.
    async function sendList(url, said) {
      if (!url) return;
      const r = await send({ type: "video", url, list: true });
      if (r.gone) return;
      said(r.ok ? "ok" : "err", t(r.ok ? "video_sent" : r.why === "options" ? "video_off" : "video_failed"));
    }

    // ---- on the playlist's own page ---------------------------------------------------------------
    let page = null; // {list, root, label, timers}
    let closed = ""; // the page its X was pressed on

    function makePage(list) {
      const el = document.createElement("ddm-video-button");
      for (const k of root.style) el.style.setProperty(k, root.style.getPropertyValue(k), "important");
      const tree = el.attachShadow({ mode: "closed" });
      if (shadow.adoptedStyleSheets && shadow.adoptedStyleSheets.length) tree.adoptedStyleSheets = [...shadow.adoptedStyleSheets];
      else {
        const style = document.createElement("style");
        style.textContent = CSS;
        tree.append(style);
      }
      // Made node by node: no page text ever goes in as markup.
      const bar = document.createElement("div");
      bar.className = pill.className.replace(/\b(?:shown|resting|compact|dragging|drm|ok|err)\b/g, "").trim();
      bar.classList.add("page");
      bar.dir = pill.dir;
      const go = document.createElement("button");
      go.type = "button";
      go.className = "go";
      const logo = document.createElement("img");
      logo.alt = "";
      logo.draggable = false;
      logo.src = LOGO;
      const label = document.createElement("span");
      label.className = "label";
      go.append(logo, label);
      const x = shadow.querySelector(".close").cloneNode(true);
      x.title = t("video_close");
      bar.append(go, x);
      tree.append(bar);
      const made = { list, root: el, bar, label, timers: [], busy: false };
      go.addEventListener("click", (e) => {
        if (!e.isTrusted || made.busy) return;
        made.busy = true;
        sendList(made.list, (kind, text) => {
          bar.classList.add(kind);
          label.textContent = text;
          made.timers.push(setTimeout(() => {
            bar.classList.remove(kind);
            made.busy = false;
            nameIt(made);
          }, 2200));
        });
      });
      x.addEventListener("click", (e) => {
        if (!e.isTrusted) return;
        closed = made.list;
        dropPage();
      });
      return made;
    }

    function nameIt(p) {
      if (p.busy) return;
      const text = wholeText(sizeOf(p.list), true, t, lang);
      if (p.label.textContent !== text) p.label.textContent = text;
    }

    // In the corner Options → Download panels names, under the site's own bar at the top.
    function placeIt(p) {
      const at = ctx.CORNER_SPOTS[ctx.panelOpts.corner] || { x: 1, y: 0 };
      const set = (k, v) => p.root.style.setProperty(k, v, "important");
      set("display", "block");
      set("transform", "none");
      set("left", at.x ? "auto" : "24px");
      set("right", at.x ? "24px" : "auto");
      set("top", at.y ? "auto" : "72px");
      set("bottom", at.y ? "24px" : "auto");
    }

    function dropPage() {
      if (!page) return;
      for (const timer of page.timers) clearTimeout(timer);
      page.root.remove();
      page = null;
    }

    // The page as it is now (asked as it loads, moves in place, and when DDM is turned off or
    // on): its button made, named again as its videos come, or gone with it.
    function wholeMoved() {
      const list = onTop() ? ownListPage(location.href) : null;
      if (!list || list === closed) return dropPage();
      ask().then(() => {
        // Off in Options or on this site; or the page left meanwhile.
        if (ctx.never || ctx.allowed !== true || !ctx.panelOpts.video) return dropPage();
        if (ownListPage(location.href) !== list || !document.documentElement) return;
        if (page && page.list === list) return nameIt(page);
        dropPage();
        const p = (page = makePage(list));
        nameIt(p);
        placeIt(p);
        document.documentElement.append(p.root);
        requestAnimationFrame(() => p.bar.classList.add("shown"));
        for (const ms of [400, 1200, 3000, 7000]) p.timers.push(setTimeout(() => page === p && ((read.at = 0), nameIt(p)), ms));
      });
    }

    return { offerWhole, wholeGone: dropPage, wholeMoved };
  };
})();
