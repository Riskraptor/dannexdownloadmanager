// What the download button asks the app about, and asking ahead of a click (the qualities and
// the files the player played): a part of video.js, made once with its context.
(() => {
  const parts = (globalThis.__ddmVideoParts = globalThis.__ddmVideoParts || {});
  parts.ahead = (ctx) => {
    const { AHEAD_KEEP_MS, AHEAD_RETRY_MS, AHEAD_TRIES, SETTLE_S, boxOf, describe, landedAt, listRows, picks, privateWindow, send, tWith } = ctx;
    const { FEED_PATH, inFeed } = parts.address;
    const { asksAhead, bestTitle, fileRows, pageChoices } = parts.qualities;
    // ---- acting ---------------------------------------------------------------------------------
    // The middle of the video: where the background asks the page's own player what it plays.
    function middle(v) {
      const box = boxOf(v);
      return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
    }

    // A promise's answer, or {late: true} once `ms` is up.
    const within = (promise, ms) => {
      let timer = 0;
      const late = new Promise((done) => (timer = setTimeout(() => done({ late: true }), Math.max(0, ms))));
      return Promise.race([promise, late]).finally(() => clearTimeout(timer));
    };

    // A sound's own name ("" for a video, or when nothing says it): what its player says it plays
    // (its Media Session), which names it best on a music site, whose page is often a list or the
    // site's home. Else what its player's bar names it (the track's own link there), for a sound
    // on a bar.
    const trackOf = (v) => (v && ctx.isAudio(v) ? ctx.sessionTitle() || (v === ctx.DOCK ? ctx.barTitle() : "") : "");

    // What the button asks the app about, for video `v` as `describe` found it (`d`): the video's
    // file or stream, its page and where it is, the page's title (a page that moved in place keeps
    // its first page's og:title; its document title follows), and the player's length (an HLS
    // stream's master playlist has none, for the page's own qualities).
    // With them, what ties the player to what the page loaded: its poster (X's names the video's id,
    // as its stream's address does), its own file, its picture's size, whether it is a sound player,
    // and the other players' own files (never this one's: TikTok's hidden placeholder clip).
    function askedOf(d, v) {
      const og = location.href === landedAt ? document.querySelector('meta[property="og:title"]')?.content : "";
      const track = trackOf(v);
      // The first that names the video (bestTitle: never "(3) Facebook" or a bare number when a
      // real title is there): a video's player's Media Session and the page's main heading after
      // the page's own titles.
      const session = v && !ctx.isAudio(v) ? ctx.sessionTitle() : "";
      const h1 = document.querySelector("h1");
      const title = bestTitle([track, og, document.title, session, h1 ? h1.textContent : ""], location.hostname);
      const duration = v && Number.isFinite(v.duration) && v.duration > 0 ? v.duration : 0;
      const poster = v && /^https?:/i.test(v.poster || "") ? v.poster : "";
      const self = v === ctx.DOCK ? ctx.dock && ctx.dock.el : v;
      const others = v
        ? [...document.querySelectorAll("video, audio")].filter((o) => o !== self && /^https?:/i.test(o.currentSrc || "")).map((o) => o.currentSrc).slice(0, 20)
        : [];
      return {
        src: d.src,
        title,
        url: d.url,
        at: d.at,
        ...(track ? { track } : {}),
        ...(duration ? { duration } : {}),
        ...(d.played ? { played: d.played } : {}),
        ...(poster ? { poster } : {}),
        ...(others.length ? { others } : {}),
        ...(v && v.videoWidth > 0 ? { width: v.videoWidth, height: v.videoHeight } : {}),
        ...(v && v.localName === "audio" ? { kind: "audio" } : {}),
      };
    }

    // The lookup's question to the app, the click's or one asked ahead (`prefetch`: true, or
    // "stream": only when the player plays a stream the tab loaded, which the app reads itself,
    // with no yt-dlp): the one place it is asked.
    const askLookup = (asked, prefetch) =>
      send({ type: "video-lookup", ...asked, ...(prefetch ? { prefetch: prefetch === "stream" ? "stream" : true } : {}) });

    // What a lookup asked ahead is for: the page, what the player plays, and what is asked about it.
    // What the player plays counts only when the app is asked about it: one asked about its page
    // alone (YouTube's) stays the same lookup when the player moves from an ad to the video.
    const playedFor = (v, asked) => (asked.url && !asked.src ? "" : v.currentSrc || "");
    const aheadKey = (v, asked) => JSON.stringify([location.href, playedFor(v, asked), asked.url, asked.src, asked.track]);

    // The sound's rows' names in the page's own list, as the app names them.
    const audioLabel = (kind, type) => tWith(kind === "original" ? "video_audio_original" : "video_audio_only", type);

    // The files a player played, asked when the pointer reaches the button (reading a file's
    // header takes the site's server a moment): {v, key, at, promise}. Nothing goes to the app.
    let filesAhead = null;
    const FILES_AHEAD_MS = 30000;
    const filesKey = (v) => `${location.href}\n${v.currentSrc}`;
    function askFilesAhead(v, d) {
      if (!v || !d || d.drm || ctx.allowed !== true || ctx.never) return;
      if (filesAhead && filesAhead.v === v && filesAhead.key === filesKey(v) && Date.now() - filesAhead.at < FILES_AHEAD_MS) return;
      filesAhead = { v, key: filesKey(v), at: Date.now(), promise: within(send({ type: "video-files", ...askedOf(d, v) }), 8000) };
    }

    // The files the page's player played (the background's videoFiles), asked as the menu opens
    // (or taken from the pointer reaching the button, when they were found then): their rows go
    // first, at once, while the app looks or whatever it found.
    async function askFiles(j) {
      const a = filesAhead;
      filesAhead = null;
      const early = a && a.v === j.video && a.key === filesKey(j.video) && Date.now() - a.at < FILES_AHEAD_MS ? await a.promise : null;
      const found = early && Array.isArray(early.files) && early.files.length;
      const r = found ? early : await within(send({ type: "video-files", ...j.asked }), 8000);
      if (!r || typeof r.token !== "string" || !Array.isArray(r.files) || !r.files.length) return;
      j.fileToken = r.token;
      j.direct = fileRows(r.files, (type) => audioLabel("original", type));
      if (!ctx.current(j) || j.picked || !ctx.menuOpen || ctx.panel !== picks || !j.direct.length) return;
      // Still looking: the rows in the message's place, the line along the top edge says it.
      if (picks.getAttribute("aria-busy") === "true") {
        ctx.said("");
        picks.classList.add("refining");
      }
      listRows(j, j.base);
      ctx.position();
    }

    // The qualities the page itself names (the background's videoPage: YouTube's player response,
    // the stream the player loaded), asked as the click opens the menu, beside the app's lookup:
    // listed the moment they are read (the menu opened for them if it isn't yet), as the app will
    // list them (pageChoices, with `merge` as the app said, else as the background last heard),
    // until the app's own list takes their place. Nothing once the app's list or its last word
    // came, or the menu closed.
    async function askPage(j) {
      const r = await within(send({ type: "video-page", ...j.asked }), 3000);
      if (!r || !r.page || typeof r.page !== "object") return;
      j.page = r.page;
      j.pageMerge = typeof r.merge === "boolean" ? r.merge : true;
      if (typeof r.title === "string" && r.title) j.pageTitle = r.title.slice(0, 300);
      if (!ctx.current(j) || j.picked || j.count || j.ended) return;
      const list = pageChoices(r.page, typeof j.merge === "boolean" ? j.merge : j.pageMerge, audioLabel);
      if (!list.length) return;
      ctx.openPicks(j);
      ctx.offerPage(j, list);
    }

    // ---- asking ahead -----------------------------------------------------------------------------
    // The app's lookup takes seconds (yt-dlp reads the page), so it is asked before the click: when
    // the pointer reaches the button ("hover", anywhere), or rests over the video on that video's own
    // page ("rest": a watch page, never a feed). A player playing a stream the tab loaded (an HLS or
    // DASH manifest, which the app reads itself in a fraction of a second, no yt-dlp) is asked about
    // as soon as it shows the button or plays ("stream", anywhere; the background asks the app only
    // when there is such a stream). One at a time; called off when the page or the video changes
    // (the app then stops it, while nothing else holds it), never from a private window, and the app
    // starts one only while no other lookup runs. The click takes it (takeAhead).
    // A video asked about as a stream that plays none: not asked so again for a while.
    let streamless = { key: "", at: 0 };
    const STREAMLESS_MS = 15000;
    function askAhead(v, why, tries = 0) {
      if (ctx.aheadOff || privateWindow || ctx.never || ctx.allowed !== true || !v || !v.isConnected || (ctx.menuOpen && ctx.panel === picks)) return;
      checkAhead();
      // Still waiting for the last one's answer.
      if (ctx.aheadJob && !ctx.aheadJob.reply) return;
      const d = describe(v, boxOf(v));
      if (d.drm || (!d.url && !d.src)) return;
      const own = {
        many: document.querySelectorAll("video").length > 1,
        // YouTube's main player: a watch page's, a Short's.
        main: Boolean(v.closest && v.closest("#movie_player, #shorts-player")),
        feed: inFeed(v) || FEED_PATH.test(location.pathname),
        settled: !v.paused && v.currentTime >= SETTLE_S,
      };
      // YouTube's own player: what it plays is never a stream of the tab's (the app reads the
      // video's page), so its stream coming (or its first data) asks for the page's video at once,
      // as resting over it would a moment later (the click's wait was the rest's moment).
      if (why === "stream" && own.main && asksAhead(location.href, d.url, own)) why = "rest";
      if (why === "rest" && !asksAhead(location.href, d.url, own)) return;
      const asked = askedOf(d, v);
      const key = aheadKey(v, asked);
      if (why === "stream" && streamless.key === key && Date.now() - streamless.at < STREAMLESS_MS) return;
      // Asked already: taken while fresh; one the app didn't take (busy) asked again after a while.
      if (ctx.aheadJob && ctx.aheadJob.key === key && Date.now() - ctx.aheadJob.at < (ctx.aheadJob.usable ? AHEAD_KEEP_MS : 15000)) return;
      // Clicked already: the app has it (a click shares it), nothing to ask ahead.
      if (ctx.clicked && ctx.clicked.key === key && Date.now() - ctx.clicked.at < AHEAD_KEEP_MS) return;
      dropAhead();
      const a = { v, src: playedFor(v, asked), href: location.href, asked, key, at: Date.now(), reply: null, token: "", usable: false, taken: false };
      a.promise = askLookup(asked, why === "stream" ? "stream" : true).then((r) => {
        a.reply = r || {};
        // No stream of its own to read: nothing asked; another kind of asking ahead may ask.
        if (why === "stream" && r && r.skipped) {
          streamless = { key, at: Date.now() };
          if (ctx.aheadJob === a) ctx.aheadJob = null;
          return r;
        }
        // No lookups here: not asked ahead again on this page.
        if (!r || r.fallback || r.gone) ctx.aheadOff = true;
        const s = r && r.lookup && typeof r.lookup === "object" ? r.lookup : {};
        a.token = typeof s.token === "string" ? s.token : "";
        a.usable = Boolean(a.token) && (s.state === "pending" || s.state === "ready");
        // Called off while it was asked (another page, another video): its lookup too.
        if (ctx.aheadJob !== a && !a.taken && a.token) send({ type: "video-cancel", token: a.token });
        // DDM busy (it asks ahead only while it looks nothing else up: the last video's lookup,
        // called off a moment ago as YouTube moved to the next, may still be ending): asked again
        // shortly, a few times, while it is still this video on this page.
        if (ctx.aheadJob === a && s.state === "busy" && tries < AHEAD_TRIES) {
          setTimeout(() => {
            if (ctx.aheadJob !== a || location.href !== a.href || !v.isConnected) return;
            ctx.aheadJob = null;
            askAhead(v, why, tries + 1);
          }, AHEAD_RETRY_MS);
        }
        return r;
      });
      ctx.aheadJob = a;
      watchAhead();
    }

    // The lookup asked ahead is no longer wanted (its page or its video changed, the button went):
    // called off, unless a click took it. One still being asked is called off as its answer comes.
    function dropAhead() {
      const a = ctx.aheadJob;
      ctx.aheadJob = null;
      clearTimeout(ctx.aheadTimer);
      if (a && !a.taken && a.token) send({ type: "video-cancel", token: a.token });
    }

    // Still the page, the video and the time it was asked for? Else called off.
    function checkAhead() {
      const a = ctx.aheadJob;
      if (a && (location.href !== a.href || !a.v.isConnected || (a.src && a.v.currentSrc !== a.src) || Date.now() - a.at > AHEAD_KEEP_MS)) dropAhead();
    }

    // Looked at every second while one is asked ahead: a page that moves in place says nothing.
    function watchAhead() {
      clearTimeout(ctx.aheadTimer);
      ctx.aheadTimer = setTimeout(() => {
        checkAhead();
        if (ctx.aheadJob) watchAhead();
      }, 1000);
    }

    // The lookup asked ahead for the clicked video, if any, and still the same video on the same
    // page: {reply} when the app took it (`pending` or `ready`, with its token). It is the click's
    // from now on.
    async function takeAhead(j) {
      const a = ctx.aheadJob;
      if (!a || a.v !== j.video || a.src !== playedFor(j.video, j.asked) || a.href !== j.href || a.asked.url !== j.asked.url || a.asked.src !== j.asked.src || Date.now() - a.at > AHEAD_KEEP_MS) return {};
      a.taken = true;
      ctx.aheadJob = null;
      clearTimeout(ctx.aheadTimer);
      const r = await a.promise;
      const s = r && r.lookup && typeof r.lookup === "object" ? r.lookup : {};
      j.ahead = Boolean(typeof s.token === "string" && s.token && (s.state === "pending" || s.state === "ready"));
      return { reply: j.ahead ? r : null };
    }

    return {
      middle,
      within,
      askedOf,
      trackOf,
      askLookup,
      playedFor,
      aheadKey,
      audioLabel,
      askFilesAhead,
      askFiles,
      askPage,
      askAhead,
      dropAhead,
      checkAhead,
      takeAhead,
    };
  };
})();
