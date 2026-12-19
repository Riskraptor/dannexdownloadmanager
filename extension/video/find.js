// Which videos and sound players the page shows, where each stands, and what the page wrote of one
// not played yet: a part of the download button over videos (video.js), made once with its context.
(() => {
  const parts = (globalThis.__ddmVideoParts = globalThis.__ddmVideoParts || {});
  parts.find = (ctx) => {
    const { MIN_AUDIO_H, MIN_H, MIN_W, SITES, audios, ext, root, siteName, videos } = ctx;

    // The shadow tree of `n`, closed ones too: the browser hands those to extensions (Chromium by
    // a call, Firefox as a property), so a player built as a web component is found either way.
    // A closed one doesn't say it is there: asked of elements of a page's own making, and of empty
    // boxes, not of every word on the page.
    const BOXES = new Set(["article", "div", "main", "section", "span"]);
    function treeOf(n) {
      if (n.shadowRoot) return n.shadowRoot;
      if (n === root || (!n.localName.includes("-") && (n.firstChild || !BOXES.has(n.localName)))) return null;
      try {
        return n.openOrClosedShadowRoot ?? ext.dom?.openOrClosedShadowRoot?.(n) ?? null;
      } catch {
        return null;
      }
    }

    // Videos and sound players inside shadow trees, looked for again every few seconds at most
    // (`now`: at once, for a player media.js says plays there).
    let shadowed = [];
    let shadowedAt = 0;
    function shadowVideos(now = false) {
      if (!now && Date.now() - shadowedAt < 3000) return shadowed;
      shadowedAt = Date.now();
      const found = [];
      const walk = (from, depth) => {
        if (depth > 4) return;
        const w = document.createTreeWalker(from, NodeFilter.SHOW_ELEMENT);
        for (let n = w.nextNode(), seen = 0; n && seen < 20000; n = w.nextNode(), seen++) {
          const tree = treeOf(n);
          if (tree) {
            found.push(...tree.querySelectorAll("video, audio"));
            walk(tree, depth + 1);
          }
        }
      };
      walk(document.documentElement, 0);
      shadowed = found;
      return found;
    }

    // A video's box on the page: its own; or, while YouTube's player hasn't given it one (nothing
    // played yet: autoplay held back, "Sign in to confirm you're not a bot" or another message in
    // its place, a player waiting for its click) or keeps it out of sight beside itself (a player
    // in another site's page, showing the picture before the video), its player's, when that player
    // is on the page to be seen (what is at its middle is its own): the button shows over the
    // video all the same.
    function boxOf(v) {
      const r = v.getBoundingClientRect();
      const p = v !== ctx.DOCK && v instanceof HTMLVideoElement && v.closest(".html5-video-player");
      if (!p) return r;
      const box = p.getBoundingClientRect();
      const apart = r.bottom <= box.top || r.top >= box.bottom || r.right <= box.left || r.left >= box.right;
      if (!apart && r.width >= MIN_W && r.height >= MIN_H) return r;
      if (box.width < MIN_W || box.height < MIN_H) return r;
      const x = box.left + box.width / 2;
      const y = box.top + box.height / 2;
      if (x < 0 || y < 0 || x > innerWidth || y > innerHeight) return box;
      const at = document.elementFromPoint(x, y);
      return at && (p.contains(at) || at === root) ? box : r;
    }

    // Is `v`, itself see-through, drawn by the page on a canvas of its size (TikTok's player)?
    // Only one that plays or played: a page's backdrop isn't a video to save.
    function drawn(v, r) {
      if (!(v.currentTime > 0)) return false;
      const near = (a, b) => Math.abs(a - b) <= 8;
      for (let n = v.parentNode, i = 0; n && i < 4; n = n.parentNode || n.host, i += 1) {
        for (const c of n.querySelectorAll?.("canvas") || []) {
          const b = c.getBoundingClientRect();
          if (!near(b.left, r.left) || !near(b.top, r.top) || !near(b.right, r.right) || !near(b.bottom, r.bottom)) continue;
          const s = getComputedStyle(c);
          if (s.visibility !== "hidden" && s.display !== "none" && Number(s.opacity) > 0.05) return true;
        }
      }
      return false;
    }

    // Does the page show `v` as a player one can point at: a video big enough to be content, a
    // sound player with its own controls, visible?
    function showsAsPlayer(v) {
      const r = boxOf(v);
      const audio = v instanceof HTMLAudioElement;
      // A smaller one, its frame's stream known: video/soon.js.
      if (audio ? !v.controls || r.width < MIN_W || r.height < MIN_AUDIO_H : (r.width < MIN_W || r.height < MIN_H) && !ctx.small(v, r)) {
        return false;
      }
      const s = getComputedStyle(v);
      return s.visibility !== "hidden" && s.display !== "none" && (Number(s.opacity) > 0.05 || drawn(v, r));
    }

    // The topmost eligible video under (x, y): players lay their controls over the video, so the
    // video itself rarely gets the pointer's events.
    function videoAt(x, y) {
      let best = null;
      for (const v of [...videos, ...audios, ...shadowVideos()]) {
        const r = boxOf(v);
        if (x < r.left || x > r.right || y < r.top || y > r.bottom || !ctx.eligible(v)) continue;
        if (!best || r.width * r.height < best.r.width * best.r.height) best = { v, r };
      }
      return best && best.v;
    }

    // Where the button must be to show over `v`: in what the browser draws above the page (the
    // element in fullscreen, an open modal dialog or popover: a player that pops up) when `v` is
    // in one, else in the page. Null over a fullscreen video, which holds nothing, and over one
    // the fullscreen element hides.
    const is = (n, state) => {
      try {
        return Boolean(n.matches?.(state));
      } catch {
        return false; // a browser that doesn't know the word has no such thing
      }
    };
    function layerOf(v) {
      let full = document.fullscreenElement;
      // Inside a shadow tree the document names its host only.
      for (let t = full && treeOf(full); t && t.fullscreenElement; t = treeOf(full)) full = t.fullscreenElement;
      if (full === v) return null;
      let top = null;
      for (let n = v.parentNode; n; n = n.parentNode || n.host) {
        if (n === full) return full;
        if (!top && (is(n, "dialog:modal") || is(n, ":popover-open"))) top = n;
      }
      return full ? null : top || document.documentElement;
    }

    // ---- what the page wrote ---------------------------------------------------------------
    // A player waiting for its click has loaded nothing, but its page often names the stream it
    // will play already: in a script's settings, in the player's own attributes. Read from the page
    // as it stands, and only when the button is clicked; no site is asked for anything before.
    const WRITTEN_MAX = 5;
    const ADDRESS_MAX = 4096;
    const TEXT_MAX = 4 << 20;
    const SAID_IN = "video, source, [data-src], [data-hls], [data-stream], [data-file], [data-video], [data-url], [data-setup], [data-config], [data-options]";

    // The streams' playlists `text` names (.m3u8, .mpd), as full addresses, in its order.
    function streamsIn(text, base) {
      const found = new Set();
      const edge = /["'`\s<>()]/;
      for (const m of text.matchAll(/\.(?:m3u8|mpd)(?![a-z0-9])/gi)) {
        let from = m.index;
        while (from > 0 && m.index - from < ADDRESS_MAX && !edge.test(text[from - 1])) from -= 1;
        let to = m.index + m[0].length;
        while (to < text.length && to - from < ADDRESS_MAX && !edge.test(text[to])) to += 1;
        // As scripts and attributes write an address ("\/", "\u0026", "&amp;"), undone once.
        const said = text
          .slice(from, to)
          .replace(/\\\/|\\u0026|&amp;/gi, (e) => (e === "\\/" ? "/" : "&"))
          .replace(/[\\,;]+$/, "");
        // A pattern, a piece of code, an ending alone (`".m3u8"`): no address.
        if (/[{}$*|\\^]/.test(said) || /(?:^|\/)\.(?:m3u8|mpd)/i.test(said)) continue;
        try {
          const u = new URL(said, base);
          if (/^https?:$/.test(u.protocol)) found.add(u.href);
        } catch {
          continue;
        }
        if (found.size >= WRITTEN_MAX) break;
      }
      return [...found];
    }

    // Those the page wrote for `v`: one that hasn't loaded anything, the page's only video (on a
    // list, a stream may be another one's), on no site whose videos DDM knows by their page.
    function written(v) {
      if (!(v instanceof HTMLVideoElement) || v.readyState > 0) return [];
      const site = siteName(location.hostname);
      if (/(?:^|\.)youtube(?:-nocookie)?\.com$/.test(site) || SITES.some((s) => s.hosts.test(site))) return [];
      if ([...videos, ...shadowVideos()].filter((o) => o instanceof HTMLVideoElement && ctx.eligible(o)).length > 1) return [];
      const said = [];
      let size = 0;
      const add = (s) => {
        if (!s || size + s.length > TEXT_MAX) return;
        size += s.length;
        said.push(s);
      };
      // The player's own first, then its page's scripts.
      for (const e of [...document.querySelectorAll(SAID_IN)].slice(0, 500)) for (const a of e.attributes) add(a.value);
      for (const s of document.scripts) if (!s.src) add(s.textContent);
      return streamsIn(said.join("\n"), document.baseURI);
    }

    return { boxOf, layerOf, shadowVideos, showsAsPlayer, streamsIn, videoAt, written };
  };
})();
