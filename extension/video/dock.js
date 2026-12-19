// A sound with nothing to point at (#audio), and copy-protected media (#drm): a part of the
// download button over videos (video.js), made once with its context.
(() => {
  const parts = (globalThis.__ddmVideoParts = globalThis.__ddmVideoParts || {});
  parts.dock = (ctx) => {
    const { CLIP_S, INSET, MIN_AUDIO_H, MIN_W, ask, audios, autoShow, describe, go, idleLabel, inView, isDismissed, label, pill, root, send, shadowVideos, show, showsAsPlayer, t, videos } = ctx;
    const { siteName, upFrom, videoPage } = parts.address;
    const { longEnough } = parts.qualities;
    // ---- a sound with nothing to point at (#audio) ----------------------------------------------
    // Music and podcast sites and radio stations play their sound from a player they keep out of
    // sight, behind controls of their own (often a bar along the window's edge): an <audio> without
    // controls, a hidden <video> (a song's), or one outside the document altogether (`new Audio()`),
    // which media.js reports from the page's own world. With nothing there to point at, the button
    // stands on that bar instead (the "dock"): over its top edge at its end, else over the player's
    // own box, else at the window's corner; faded while the sound plays, as over a video playing by
    // itself, and it acts for that sound. `DOCK` stands in for the element wherever a video goes: its
    // box is the dock's, its address and length the sound's.
    const loose = new Map(); // media.js's players out of reach: id -> {src, duration, paused, muted, keys, shadow, at}
    const LOOSE_MAX = 20;
    // {el: a hidden player in the document | null, id: a loose player's | 0, heard: only the tab's
    // sound known (the background's word, `heard`), anchor: what it stands on, anchorAt}
    let dock = null;
    let dockBox = null;
    // A player of this page was given MediaKeys (media.js: it decrypts copy-protected media).
    let emeSeen = false;
    // The tab makes sound, and this frame loaded media, as the background last said (`heard`).
    let heardOn = false;
    let heardMedia = false;
    const dockPlayer = () => (dock && dock.el) || (dock && dock.id && loose.get(dock.id)) || null;
    const DOCK = {
      localName: "audio",
      controls: true,
      loop: false,
      poster: "",
      volume: 1,
      videoWidth: 0,
      videoHeight: 0,
      get isConnected() {
        return Boolean(dock);
      },
      get currentSrc() {
        const p = dockPlayer();
        return String((p && (p.currentSrc || p.src)) || "");
      },
      get paused() {
        const p = dockPlayer();
        return p ? Boolean(p.paused) : !(dock && dock.heard);
      },
      get muted() {
        const p = dockPlayer();
        return Boolean(p && p.muted);
      },
      // Seconds; a loose player's -1 is a live stream's (endless), 0 not known.
      get duration() {
        const p = dockPlayer();
        const d = p ? Number(p.duration) : NaN;
        return d === -1 ? Infinity : d > 0 ? d : NaN;
      },
      getBoundingClientRect: () => dockRect(),
    };
    const isAudio = (v) => v === DOCK || v instanceof HTMLAudioElement;
    // Not once its own player shows as one (a video whose picture came in): that has the button.
    const dockLive = () =>
      Boolean(dock) && !(dock.el && dock.el.isConnected && dock.el instanceof HTMLVideoElement && showsAsPlayer(dock.el)) &&
      ctx.panelOpts.audio && !isDismissed(DOCK) && !document.fullscreenElement;

    // A player playing sound that the page doesn't show as one (hidden, a sound without controls,
    // a video too small to point at), long enough to be what one came for (not a sound effect), as
    // Options' least length allows.
    function hiddenSound(v) {
      if (v.paused || v.muted || v.volume === 0) return false;
      if (v instanceof HTMLVideoElement) {
        const r = v.getBoundingClientRect();
        const s = getComputedStyle(v);
        const hidden = r.width < 50 || r.height < 50 || s.visibility === "hidden" || s.display === "none" || Number(s.opacity) <= 0.05;
        if (!hidden) return false;
      } else if (showsAsPlayer(v)) {
        return false;
      }
      const d = v.duration;
      return !(d > 0 && d < CLIP_S) && longEnough(d, ctx.panelOpts.minSeconds);
    }

    // The button on the bar of the sound `spec` plays ({el}, {id}, or {heard}), faded while it plays.
    // A video under the pointer keeps it (it comes back here when that one is left).
    function dockOn(spec) {
      if (ctx.never || document.hidden) return;
      const same = dock && (spec.el ? dock.el === spec.el : spec.id ? dock.id === spec.id : !dock.el && !dock.id);
      if (!same) dock = { el: spec.el || null, id: spec.id || 0, heard: Boolean(spec.heard), anchor: null, anchorAt: 0 };
      else if (spec.heard) dock.heard = true;
      ask().then(() => {
        if (ctx.allowed !== true || !dockLive() || DOCK.paused || ctx.menuOpen || ctx.dragging || ctx.busy) return;
        // A video playing in view keeps it too (a page's own hidden clip playing beside it, as
        // TikTok's, never takes it away, nor the click being made on it).
        const kept = ctx.video && ctx.video !== DOCK && pill.classList.contains("shown");
        if (kept && (ctx.autoplayed !== ctx.video || (!ctx.video.paused && inView(ctx.video)))) return;
        ctx.autoplayed = DOCK;
        show(DOCK);
        ctx.askFilesAhead(DOCK, describe(DOCK, DOCK.getBoundingClientRect()));
      });
    }

    // Copy-protected: the dock's player was given MediaKeys or met encrypted data; with only the
    // tab's sound known, this page decrypting media at all.
    function dockProtected() {
      if (!dock) return false;
      if (dock.el) return Boolean(dock.el.mediaKeys) || encryptedEls.has(dock.el);
      const p = dock.id && loose.get(dock.id);
      return p ? Boolean(p.keys) : emeSeen;
    }

    // Where the dock is: a strip as high as the button (with its insets) over the top edge of what it
    // stands on (under its bottom edge when that is the window's top), else along the window's
    // bottom right. What it stands on is looked for again every second at most.
    function dockRect() {
      if (!dock) return dockBox || new DOMRect(-1e4, -1e4, 0, 0);
      const now = Date.now();
      if (!dock.anchor || !dock.anchor.isConnected || now - dock.anchorAt > 1000) {
        dock.anchor = findAnchor();
        dock.anchorAt = now;
      }
      const h = (pill.offsetHeight || 34) + 2 * INSET;
      const a = dock.anchor && dock.anchor.getBoundingClientRect();
      if (a && a.width > 0 && a.height > 0) {
        const top = a.top - h >= 0 ? a.top - h : Math.min(a.bottom, innerHeight - h);
        dockBox = new DOMRect(Math.max(0, a.left), top, Math.min(a.width, innerWidth), h);
      } else {
        const w = Math.min(420, innerWidth);
        dockBox = new DOMRect(innerWidth - w, innerHeight - h, w, h);
      }
      return dockBox;
    }

    // Controls of a player in `n`: two buttons or sliders at least.
    const controlsIn = (n) => n.querySelectorAll('button, [role="button"], [role="slider"], input[type="range"]').length >= 2;

    // What the page shows for the sound: the hidden player's nearest box with controls (a podcast
    // page's player around its <audio>), else a bar fixed along the window's bottom or top edge
    // with controls (a music site's, a radio's), else nothing.
    function findAnchor() {
      const el = dock && dock.el;
      if (el && el.isConnected) {
        for (let n = upFrom(el), i = 0; n && i < 8; n = upFrom(n), i += 1) {
          if (!(n instanceof Element) || n === document.body || n === document.documentElement) break;
          const r = n.getBoundingClientRect();
          if (r.width >= MIN_W && r.height >= MIN_AUDIO_H && r.height <= innerHeight / 2 && controlsIn(n)) return n;
        }
      }
      for (const y of [innerHeight - 3, 3]) {
        for (const x of [innerWidth / 2, innerWidth / 4, (innerWidth * 3) / 4]) {
          const at = document.elementsFromPoint(x, y).find((e) => e !== root);
          for (let n = at, i = 0; n && i < 12; n = n.parentElement, i += 1) {
            if (n === document.body || n === document.documentElement) break;
            const s = getComputedStyle(n);
            if (s.position !== "fixed" && s.position !== "sticky") continue;
            const r = n.getBoundingClientRect();
            if (r.width >= innerWidth / 2 && r.height >= 32 && r.height <= 220 && controlsIn(n)) return n;
            break;
          }
        }
      }
      return null;
    }

    // The address of the sound the dock is for: on YouTube (Music), what its player plays (the
    // background asks it); else the one most specific link of this site on the bar (the track's own
    // page: SoundCloud's /artist/track beside /artist), unless that is the page; else as for a video.
    function dockAddress() {
      const name = siteName(location.hostname);
      if (/^(youtube\.com|youtube-nocookie\.com|youtu\.be)$/.test(name)) return videoPage(DOCK);
      const track = barTrack();
      return track.address || videoPage(DOCK);
    }

    // Addresses that name a track and a person: a site's own words for them in its links.
    const TRACK_PATH = /\/(songs?|tracks?|episodes?|audio|music|play|listen|clip|recording)s?\b/i;
    const ARTIST_PATH = /\/(artists?|singers?|users?|profiles?|channels?|authors?|people|creators?|podcasts?|shows?)\b/i;

    // Whether link `l` is one the person sees on the bar (its box `box`): shown (not hidden, nor
    // see-through), with its middle inside the bar. A music site's bar holds its play queue too
    // (Boomplay's: every song of it, hidden, or opened above the bar), whose songs are not the
    // one playing. A bar whose own box is empty (its parts placed on their own) is judged by
    // what is shown alone.
    function seenOnBar(l, box) {
      try {
        if (typeof l.checkVisibility === "function" && !l.checkVisibility({ visibilityProperty: true, opacityProperty: true })) return false;
      } catch {
        // An older browser: its box alone.
      }
      const r = l.getBoundingClientRect();
      if (r.width < 1 || r.height < 1) return false;
      if (box.width < 1 || box.height < 1) return true;
      const x = r.left + r.width / 2;
      const y = r.top + r.height / 2;
      return x >= box.left - 1 && x <= box.right + 1 && y >= box.top - 1 && y <= box.bottom + 1;
    }

    // The track the bar is for: the one most specific link of this site on it, its address and its
    // text (SoundCloud's /artist/track beside /artist); of links as specific (a music site's
    // /songs/12 beside /artists/34), the one whose address says track. Its title "Artist - Title"
    // when the artist's link is there too. Only links seen on the bar count (`seenOnBar`: never
    // its play queue's). {} when it names none, or only the page itself.
    function barTrack() {
      const a = dock && dock.anchor;
      if (!a || !a.isConnected) return {};
      const name = siteName(location.hostname);
      const here = `${location.origin}${location.pathname}`;
      const box = a.getBoundingClientRect();
      const found = [];
      for (const l of [...(a.localName === "a" ? [a] : []), ...a.querySelectorAll("a[href]")]) {
        if (!seenOnBar(l, box)) continue;
        let u;
        try {
          u = new URL(l.getAttribute("href"), location.href);
        } catch {
          continue;
        }
        if (!/^https?:$/.test(u.protocol) || siteName(u.hostname) !== name) continue;
        const address = `${u.origin}${u.pathname}${u.search}`;
        const text = String(l.textContent || l.getAttribute("title") || "").replace(/\s+/g, " ").trim().slice(0, 200);
        if (!found.some((f) => f.address === address)) found.push({ address, text, own: `${u.origin}${u.pathname}` === here, depth: u.pathname.split("/").filter(Boolean).length });
      }
      const others = found.filter((f) => !f.own && f.depth >= 1);
      const depth = Math.max(0, ...others.map((f) => f.depth));
      let best = others.filter((f) => f.depth === depth);
      if (best.length > 1) best = best.filter((f) => TRACK_PATH.test(new URL(f.address).pathname));
      // The track's own page is the page itself: its title is the page's (og:title), not the bar's.
      const track = best.length === 1 ? best[0] : null;
      if (!track) return {};
      const artist = found.find((f) => f !== track && f.text && ARTIST_PATH.test(new URL(f.address).pathname));
      const title = track.text && artist && !track.text.toLowerCase().includes(artist.text.toLowerCase()) ? `${artist.text} - ${track.text}` : track.text;
      return { address: track.address, title };
    }

    // What the bar names the sound playing (its track's own link, barTrack), when its player says
    // nothing (no Media Session): never the page's title, which on a list or an artist's page is
    // every song's. "" when it names none.
    function barTitle() {
      return barTrack().title || "";
    }

    // What the page's player says it plays (its Media Session: what the system's media keys and
    // lock screen show), as "Artist - Title"; "" when it says nothing.
    function sessionTitle() {
      try {
        const m = navigator.mediaSession && navigator.mediaSession.metadata;
        const title = String((m && m.title) || "").trim();
        const artist = String((m && m.artist) || "").trim();
        if (!title) return "";
        return (artist && !title.toLowerCase().includes(artist.toLowerCase()) ? `${artist} - ${title}` : title).slice(0, 300);
      } catch {
        return "";
      }
    }

    // media.js's word on a player out of reach (or one given MediaKeys), as a "ddm-media" event: a
    // page could send one too, so only what it says of itself is taken (its address only to offer,
    // which the background checks against what the tab really loaded).
    function looseNews(e) {
      let d;
      try {
        d = JSON.parse(String(e.detail));
      } catch {
        return;
      }
      if (!d || typeof d !== "object" || !Number.isInteger(d.id) || d.id < 1) return;
      const was = loose.get(d.id) || {};
      if (d.what === "keys") {
        emeSeen = true;
        // Keys are set before it plays: not playing until it says so.
        if (d.own !== true) loose.set(d.id, { paused: true, ...was, keys: true, at: Date.now() });
        tellDrm();
        if (ctx.video) setIdle(ctx.video);
        return;
      }
      if (d.what !== "state") return;
      const src = typeof d.src === "string" && /^https?:/i.test(d.src) && d.src.length <= 8192 ? d.src : "";
      const p = {
        src,
        duration: typeof d.duration === "number" && Number.isFinite(d.duration) ? d.duration : 0,
        paused: d.paused !== false,
        muted: d.muted === true,
        keys: Boolean(was.keys),
        shadow: d.shadow === true,
        at: Date.now(),
      };
      loose.delete(d.id);
      loose.set(d.id, p);
      for (const k of loose.keys()) {
        if (loose.size <= LOOSE_MAX) break;
        loose.delete(k);
      }
      // Not playing yet (media.js tells as it starts): the app's answer asked meanwhile.
      if (p.paused || p.muted) return void ask();
      // In a shadow root: the element itself, when the page shows it as a player.
      if (p.shadow) {
        const v = shadowVideos(true).find((x) => !x.paused && (!src || x.currentSrc === src));
        if (v && !hiddenSound(v)) return autoShow(v);
      }
      if (p.duration > 0 && p.duration < CLIP_S) return;
      dockOn({ id: d.id });
    }

    // The background's word: the tab started (`on`) or stopped making sound; `mediaHere`: this frame
    // loaded media on this page. Started, with nothing shown for it yet: the player playing it, or
    // a loose one, or (this frame's media, a player out of every reach) the dock for the tab's sound.
    function heard(on, mediaHere) {
      heardOn = on;
      heardMedia = mediaHere;
      if (!on) {
        if (dock && !dock.el && !dock.id) dock.heard = false;
        return;
      }
      if (ctx.never || document.hidden) return;
      if (dock && !DOCK.paused) return dockOn(dock.el ? { el: dock.el } : dock.id ? { id: dock.id } : { heard: true });
      if (ctx.video && ctx.video !== DOCK && !ctx.video.paused && pill.classList.contains("shown")) return;
      const el = [...videos, ...audios, ...shadowVideos(true)].find((v) => !v.paused && !v.muted && v.volume > 0);
      if (el) return autoShow(el);
      const l = [...loose].reverse().find(([, p]) => !p.paused && !p.muted);
      if (l) return dockOn({ id: l[0] });
      if (mediaHere) dockOn({ heard: true });
    }

    // ---- copy-protected media (#drm) ------------------------------------------------------------
    // A player decrypting what it plays (EME: Widevine, PlayReady, FairPlay, as paid streaming
    // services use): its MediaKeys set, or its `encrypted` event (it met encrypted data); for one out
    // of reach, what media.js saw. No tool may break that protection and DDM doesn't try: the button
    // says "Protected" over it, and its click says why and sends nothing.
    const encryptedEls = new WeakSet();
    const isProtected = (v) => Boolean(v) && (v === DOCK ? dockProtected() : Boolean(v.mediaKeys) || encryptedEls.has(v));
    const protectedText = (v) => t(isAudio(v) ? "video_drm_audio" : "video_drm");
    // Told once to the background: the toolbar panel's Download video says so for the tab.
    let drmTold = false;
    function tellDrm() {
      if (drmTold) return;
      drmTold = true;
      send({ type: "drm" });
    }
    addEventListener("encrypted", (e) => {
      if (!e.isTrusted || !(e.target instanceof HTMLMediaElement)) return;
      encryptedEls.add(e.target);
      tellDrm();
      if (e.target === ctx.video || (ctx.video === DOCK && dock && dock.el === e.target)) setIdle(ctx.video);
    }, { capture: true, passive: true });

    // What the button says while nothing is flashing: "Download video", "Download audio" over a
    // sound, "Protected" (with why, on hover) over copy-protected media.
    function setIdle(v) {
      const locked = isProtected(v);
      if (locked) tellDrm();
      pill.classList.toggle("drm", locked);
      const text = locked ? t("video_protected") : isAudio(v) ? t("video_download_audio") : idleLabel;
      // Played from a playlist: "This video", the whole playlist beside it (video/whole.js).
      const whole = ctx.offerWhole(locked || isAudio(v) ? null : v);
      label.textContent = whole ? t("video_this") : text;
      go.title = locked ? protectedText(v) : `${text} — ${t("video_drag")}`;
      go.setAttribute("aria-label", locked ? protectedText(v) : text);
    }

    return {
      get dock() { return dock; }, set dock(v) { dock = v; },
      get heardOn() { return heardOn; }, set heardOn(v) { heardOn = v; },
      get heardMedia() { return heardMedia; }, set heardMedia(v) { heardMedia = v; },
      DOCK,
      isAudio,
      dockLive,
      hiddenSound,
      dockOn,
      dockAddress,
      sessionTitle,
      barTitle,
      looseNews,
      heard,
      isProtected,
      protectedText,
      setIdle,
    };
  };
})();
