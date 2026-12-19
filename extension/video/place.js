// Where the download button sits on the video's edge, and dragging it along: a part of the
// download button over videos (video.js), made once with its context.
(() => {
  const parts = (globalThis.__ddmVideoParts = globalThis.__ddmVideoParts || {});
  parts.place = (ctx) => {
    const { AUTO_MS, CORNER_SPOTS, DRAG_PX, INSET, boxOf, closeMenu, download, ext, go, host, menu, pill, root, teardown } = ctx;
    // ---- placing it -------------------------------------------------------------------------
    // `place` is where it sits in the room the video leaves around it: x and y from 0 to 1, one of
    // them 0 or 1 (on an edge).
    // Its size as it shows (a page's zoom scales it too).
    function rects() {
      const r = ctx.held ? ctx.held.r : (ctx.lastRect = boxOf(ctx.video));
      const w = (pill.offsetWidth || 150) * map.kx;
      const h = (pill.offsetHeight || 32) * map.ky;
      return { r, w, h, roomX: Math.max(0, r.width - w - 2 * INSET), roomY: Math.max(0, r.height - h - 2 * INSET) };
    }

    // ---- what the page does to it ---------------------------------------------------------------
    // It is placed against the window (position: fixed), but a page's style on its root element
    // makes that element what it is placed in: a transform, `will-change: transform` or `contain:
    // paint` (it then moves with the page's scrolling), or its `zoom` or a scale (every place
    // multiplied). It then showed away from the video, even past the edge of the player's frame,
    // where half of it couldn't be seen or clicked. So where it lands is looked at, and when that
    // isn't where it was put, how the page moves it is measured anew (two more looks): it shows
    // at x + kx × where it is put across, y + ky × down.
    const IDENTITY = { x: 0, y: 0, kx: 1, ky: 1 };
    let map = IDENTITY;
    const translate = (x, y) => root.style.setProperty("transform", `translate(${x}px, ${y}px)`, "important");
    const to = (v, from, k) => Math.round((v - from) / k);
    // Puts it at `left`, `top` (the window's pixels); true when the page's map was measured anew.
    function put(left, top) {
      translate(to(left, map.x, map.kx), to(top, map.y, map.ky));
      const got = root.getBoundingClientRect();
      // Not drawn, or where it was meant to be: nothing to learn.
      if (!got.width || (Math.abs(got.left - left) <= 1 && Math.abs(got.top - top) <= 1)) return false;
      translate(0, 0);
      const a = root.getBoundingClientRect();
      translate(100, 100);
      const b = root.getBoundingClientRect();
      const kx = (b.left - a.left) / 100;
      const ky = (b.top - a.top) / 100;
      // A rotation or a skew isn't moved this way: the window's own pixels then.
      map = kx > 0.2 && kx < 5 && ky > 0.2 && ky < 5 ? { x: a.left, y: a.top, kx, ky } : IDENTITY;
      translate(to(left, map.x, map.kx), to(top, map.y, map.ky));
      return true;
    }

    // Is a control of the page under this spot (a viewport rectangle)? What counts is something
    // on top of the video that the user clicks and that is much smaller than the video: a button,
    // a small link, a watch-later or menu button on a preview (#421); a link or layer over the
    // whole video isn't one. On the video itself, and below it, is nothing to cover.
    function onControl(b, media, videoRect) {
      const area = (x) => Math.max(0, x.width) * Math.max(0, x.height);
      const small = (el) => area(el.getBoundingClientRect()) < area(videoRect) / 5;
      // Along the whole button, every 24 px across its top, middle and bottom: a page's small
      // button (a preview's 40 px sound button) between its corners and its middle is under it too.
      const points = [];
      const across = Math.max(2, Math.ceil((b.right - b.left - 8) / 24) + 1);
      for (const y of [b.top + 4, (b.top + b.bottom) / 2, b.bottom - 4]) {
        for (let i = 0; i < across; i++) points.push([b.left + 4 + ((b.right - b.left - 8) * i) / (across - 1), y]);
      }
      for (const [x, y] of points) {
        for (const el of document.elementsFromPoint(x, y)) {
          if (el === root) continue;
          if (el === media || el.contains(media)) break;
          const control = el.closest("button, [role=button], a[href], input, select, [onclick]");
          if (control && !control.contains(media) && small(control)) return true;
          if (small(el) && getComputedStyle(el).cursor === "pointer") return true;
        }
      }
      return false;
    }

    // Where it goes now: the place the user gave it, else the default corner, or the next corner
    // free of the page's own controls (a thumbnail's watch-later button at the top right, #421).
    // Over the same video it only ever goes on to the next corner, never back to one it left: a
    // hover-to-play preview (YouTube's thumbnails, #560) shows its sound and captions buttons while
    // the pointer is over the video and hides them as the pointer reaches the button, so going back
    // when they hide, then away again when they show, kept the button jumping from under the pointer.
    const CORNERS = Object.values(CORNER_SPOTS);
    function spot(r, w, h, roomX, roomY) {
      // On a player's bar (the dock) it stays at its corner: the page under it scrolls, and is no
      // control of the bar's.
      if (ctx.chosen || ctx.video === ctx.DOCK) return ctx.place;
      // Still while its menu is open: the player's own controls come and go as the pointer moves
      // over the video, and the menu's rows would move away from under it.
      if (ctx.menuOpen && ctx.auto.v === ctx.video && ctx.auto.at) return ctx.auto.at;
      const now = Date.now();
      const same = ctx.auto.v === ctx.video;
      if (same && now - ctx.auto.t < AUTO_MS) return ctx.auto.at;
      // Options' corner, then the others (top left, bottom left, bottom right).
      const order = [ctx.place, ...CORNERS.filter((c) => c !== ctx.place)];
      const from = same ? Math.max(0, order.indexOf(ctx.auto.at)) : 0;
      let at = same ? ctx.auto.at : ctx.place;
      for (const c of order.slice(from)) {
        const left = r.left + INSET + c.x * roomX;
        const top = r.top + INSET + c.y * roomY;
        if (!onControl({ left, top, right: left + w, bottom: top + h }, ctx.video, r)) {
          at = c;
          break;
        }
      }
      ctx.auto = { v: ctx.video, at, t: now };
      return at;
    }

    // `again`: the page's map was just measured: once more with its size as it shows.
    function position(again = false) {
      if (!ctx.video) return;
      const { r, w, roomX, roomY } = rects();
      // The pointer on it (or its menu open): it stays where it is, whatever the video does
      // meanwhile. A preview that grows while the pointer is over it and shrinks back when the
      // pointer goes (#560) would otherwise take the button from under the pointer.
      if (!ctx.dragging && ctx.pinned && ctx.pinned.v === ctx.video && (ctx.menuOpen || root.matches(":hover"))) {
        if (ctx.menuOpen) placeMenu(ctx.pinned.top, ctx.pinned.left, w);
        return;
      }
      // A narrow video gets the icon only.
      pill.classList.toggle("compact", r.width < 360);
      // Held for a video gone (#503): where it was, not a corner found anew over what the page
      // shows there now.
      const at = ctx.dragging ? ctx.dragging.at : ctx.held && !ctx.chosen ? ctx.held.at : spot(r, w, pill.offsetHeight || 32, roomX, roomY);
      // In the window, however narrow (a popup player) or far the video runs past its side.
      const left = Math.min(
        Math.max(r.left + INSET + at.x * roomX, Math.max(r.left, 0) + 2),
        Math.max(2, Math.min(r.right, innerWidth) - w - 2),
      );
      // In the part of the video on screen: one scrolled half out keeps its button in view.
      const h = (pill.offsetHeight || 32) * map.ky;
      const visTop = Math.max(r.top, 0) + INSET;
      const visBottom = Math.min(r.bottom, innerHeight) - INSET - h;
      const top = Math.min(Math.max(r.top + INSET + at.y * roomY, visTop), Math.max(visTop, visBottom));
      const scale = map.kx;
      if (put(left, top) && !again && map.kx !== scale) return position(true);
      ctx.pinned = { v: ctx.video, left, top };
      if (ctx.menuOpen) placeMenu(top, left, w);
    }

    // The open menu opens below the button, or above it near the bottom of the window; aligned
    // with whichever of its sides is nearer the video's middle.
    // In a small window (a popup player) it fits on the side with more room, scrolling when even
    // that is short, and never runs past the window's left or right edge. Measured in the window's
    // pixels, set in the button's own (a page's zoom scales them, `map`).
    const EDGE = 6;
    function placeMenu(top, left, w) {
      const { kx, ky } = map;
      ctx.panel.style.maxHeight = "";
      let h = ctx.panel.offsetHeight * ky;
      const roomBelow = innerHeight - (top + 36 * ky) - EDGE;
      const roomAbove = top - 4 * ky - EDGE;
      const below = h <= roomBelow || roomBelow >= roomAbove;
      const room = Math.max(80, below ? roomBelow : roomAbove);
      if (h > room) {
        ctx.panel.style.maxHeight = `${Math.round(room / ky)}px`;
        ctx.panel.style.overflowY = "auto";
        h = room;
      } else if (ctx.panel === menu) {
        ctx.panel.style.overflowY = "";
      }
      ctx.panel.style.top = below ? "36px" : `${Math.round(-h / ky) - 4}px`;
      const { r } = rects();
      const rightHalf = left + w / 2 > r.left + r.width / 2;
      ctx.panel.style.left = rightHalf ? "" : "0";
      ctx.panel.style.right = rightHalf ? "0" : "";
      const pw = ctx.panel.offsetWidth * kx;
      const start = rightHalf ? left + w - pw : left;
      const fixed = Math.min(Math.max(start, EDGE), Math.max(EDGE, innerWidth - EDGE - pw));
      if (fixed !== start) {
        ctx.panel.style.left = `${Math.round((fixed - left) / kx)}px`;
        ctx.panel.style.right = "";
      }
    }

    // Snap a free spot (fractions, after a drag) to the nearest edge, in the pixels of the room
    // around it (`roomX`, `roomY`; a place kept from before is on its edge already).
    const CORNER_PX = 24;
    function snap(at, roomX = Infinity, roomY = Infinity) {
      const from = (n, room) => (n > 0 ? n * room : 0);
      const d = { left: from(at.x, roomX), right: from(1 - at.x, roomX), top: from(at.y, roomY), bottom: from(1 - at.y, roomY) };
      const edge = Object.keys(d).reduce((a, b) => (d[a] <= d[b] ? a : b));
      // Along the edge it stays where it was dropped, but right at a corner it goes into it. By
      // pixels: a share of a wide player was a hundred of them.
      const c = (n, room) => (from(n, room) < CORNER_PX ? 0 : from(1 - n, room) < CORNER_PX ? 1 : n);
      if (edge === "left") return { x: 0, y: c(at.y, roomY) };
      if (edge === "right") return { x: 1, y: c(at.y, roomY) };
      if (edge === "top") return { x: c(at.x, roomX), y: 0 };
      return { x: c(at.x, roomX), y: 1 };
    }

    // The main part: a click downloads, a drag moves it (and is not a click).
    // Only the user's own clicks and keys (never events a page script makes up).
    go.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || !ctx.video || !e.isTrusted) return;
      const { r, roomX, roomY } = rects();
      ctx.dragging = {
        id: e.pointerId,
        startX: e.clientX,
        startY: e.clientY,
        // Where in the button it was taken.
        dx: e.clientX - (r.left + INSET + (ctx.chosen ? ctx.place : ctx.auto.at || ctx.place).x * roomX),
        dy: e.clientY - (r.top + INSET + (ctx.chosen ? ctx.place : ctx.auto.at || ctx.place).y * roomY),
        at: ctx.chosen ? ctx.place : ctx.auto.at || ctx.place,
        moved: false,
      };
      go.setPointerCapture(e.pointerId);
      e.preventDefault();
    });
    go.addEventListener("pointermove", (e) => {
      if (!ctx.dragging || e.pointerId !== ctx.dragging.id) return;
      if (!ctx.dragging.moved && Math.hypot(e.clientX - ctx.dragging.startX, e.clientY - ctx.dragging.startY) < DRAG_PX) return;
      if (!ctx.dragging.moved) {
        ctx.dragging.moved = true;
        closeMenu();
        pill.classList.add("dragging");
      }
      const { r, roomX, roomY } = rects();
      const c = (n) => Math.min(1, Math.max(0, n));
      ctx.dragging.at = {
        x: roomX ? c((e.clientX - ctx.dragging.dx - r.left - INSET) / roomX) : 0,
        y: roomY ? c((e.clientY - ctx.dragging.dy - r.top - INSET) / roomY) : 0,
      };
      position();
    });
    const endDrag = (e) => {
      if (!ctx.dragging || e.pointerId !== ctx.dragging.id) return;
      const d = ctx.dragging;
      ctx.dragging = null;
      pill.classList.remove("dragging");
      if (!d.moved) {
        if (e.type === "pointerup") download();
        return;
      }
      const { roomX, roomY } = rects();
      ctx.place = snap(d.at, roomX, roomY);
      ctx.chosen = true;
      // It snaps to its corner although the pointer is still on it (#560's pin is for a video
      // that changes under a still pointer, not for the user's own move).
      ctx.pinned = null;
      position();
      ctx.lastMove = Date.now();
      // Remembered per site, not in a private window (it would keep the site's name), and the
      // 200 sites used last only.
      if (ext.extension?.inIncognitoContext) return;
      try {
        ext.storage.local
          .get({ positions: {} })
          .then(({ positions }) => {
            delete positions[host];
            positions[host] = ctx.place;
            const sites = Object.keys(positions);
            for (const s of sites.slice(0, Math.max(0, sites.length - 200))) delete positions[s];
            return ext.storage.local.set({ positions });
          })
          .catch(() => {});
      } catch {
        teardown();
      }
    };
    go.addEventListener("pointerup", endDrag);
    go.addEventListener("pointercancel", endDrag);
    return {
      position,
      snap,
    };
  };
})();
