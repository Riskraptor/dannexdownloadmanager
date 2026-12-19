// The qualities' menu: its rows, the lookup it follows, the choice sent, its keys: a part of the
// download button over videos (video.js), made once with its context.
(() => {
  const parts = (globalThis.__ddmVideoParts = globalThis.__ddmVideoParts || {});
  parts.picks = (ctx) => {
    const { allRow, closeMenu, flash, go, lang, listRow, listRows, live, more, note, openRow, picks, pill, qualities, relook, rows, run, send, shadow, t, tabList, tabs } = ctx;
    const { LOOKUP_MS, appRows, bestTitle, firstWindow, followLookup, groupChoices, lengthText, listPage, lookupAction, replyState, rowKind, rowText, titleSays } = parts.qualities;
    // Still the lookup the menu is for: the menu open on the same video (the same element playing
    // the same thing) on the same page. Whatever answers a lookup after that is dropped.
    const current = (j) => ctx.job === j && ctx.video === j.video && location.href === j.href && samePlayed(j);

    // The player still plays what the menu is for. A song keeps its menu when its player asks for
    // it again at another address (the Internet Archive's, on a slow line: another server, another
    // try), for as long as it has the same name: looked at twice a second, as a page may change
    // the address first and the name a moment later, and this is asked at every frame.
    function samePlayed(j) {
      const now = j.src ? ctx.playedFor(ctx.video, j.asked) : "";
      if (now === j.src) return true;
      if (!j.asked.track) return false;
      const n = j.named;
      if (!n || n.src !== now || Date.now() - n.at > 500) j.named = { src: now, at: Date.now(), same: ctx.trackOf(ctx.video) === j.asked.track };
      return j.named.same;
    }

    function openPicks(j) {
      if (!current(j) || (ctx.menuOpen && ctx.panel === picks)) return;
      closeMenu();
      ctx.panel = picks;
      ctx.menuOpen = true;
      clearRows();
      said(t("video_looking"));
      picks.setAttribute("aria-busy", "true");
      picks.classList.add("open");
      listRow.hidden = !listPage(location.href);
      offerAll(j);
      go.setAttribute("aria-expanded", "true");
      // The files the page played, found before the menu opened (asked ahead): at once, the line
      // along the top edge saying the rest is coming.
      if (j.direct.length) {
        said("");
        picks.classList.add("refining");
        listRows(j, j.base);
      }
      ctx.lastMove = Date.now();
      ctx.position();
      picks.focus({ preventScroll: true });
    }

    // No rows, no tabs, nothing being checked.
    function clearRows() {
      rows.replaceChildren();
      tabs.hidden = true;
      qualities.setAttribute("role", "none");
      qualities.removeAttribute("aria-labelledby");
      picks.classList.remove("refining");
      live.textContent = "";
    }

    // The menu's message (plain text), with the app's own words under it.
    function said(text, detail) {
      note.textContent = text;
      if (detail) {
        const why = document.createElement("span");
        why.className = "why";
        why.textContent = String(detail).slice(0, 400);
        note.append(why);
      }
      note.hidden = !text;
    }

    // The keyboard's focus goes to the menu's new rows while it is in the menu or on the button
    // (not when it was taken elsewhere meanwhile), and only for someone using the keyboard: moved
    // there after a mouse click, it made the button look keyboard-focused once the menu closed, and
    // the button then stayed after the pointer left (an answer that came before the click, asked
    // ahead, showed it).
    const focusHere = () => {
      const a = shadow.activeElement;
      return ctx.lastInput === "key" && Boolean(a) && (a === go || picks.contains(a));
    };

    // A message instead of qualities, "Open in…" under it; the files the page played stay under the
    // message (the app's lookup failing, TikTok refusing it, takes nothing from them). A row picked
    // from the page's own list meanwhile is not sent.
    function say(j, text, detail) {
      if (!current(j)) return;
      picks.setAttribute("aria-busy", "false");
      j.provisional = false;
      j.ended = true;
      j.wanted = null;
      clearRows();
      said(text, detail);
      if (j.direct.length) listRows(j, []);
      ctx.position();
      if (focusHere()) (rows.firstElementChild || openRow).focus();
    }

    // The lookup's end, in the menu (lookupAction).
    function settle(j, s) {
      if (!current(j)) return;
      if (s && s.state === "gone" && j.ahead && !j.retried) return void relook(j);
      const a = lookupAction(s, t);
      if (a.act === "offer") return offer(j, s);
      if (a.act === "say") return say(j, a.text, a.detail);
      if (a.act === "flash") {
        closeMenu();
        dropLookup();
        return flash(a.kind, a.text);
      }
      // "use-window", "gone" (the app forgot it: restarted) and anything newer: the window.
      return useWindow(j);
    }

    // The rows for these qualities (their numbers in the menu's list, `j.rows`), a row each, as a
    // download's file is told: the video's title (the app's once it found the video, else what the
    // page says), what the row is (rowKind: "MP4 file, quality 1080p"; else the app's name for it)
    // and its size, as text. A row already there for the same quality (`key`) stays where it is
    // and is only brought up to date (the app's list taking the page's place): the one under the
    // pointer or with the keyboard's focus is never moved nor made anew.
    function showRows(j, numbers) {
      const old = new Map([...rows.children].map((b) => [b.dataset.key, b]));
      // "joined" only where it tells one video from another: on YouTube nearly every quality's
      // picture and sound come apart, and a tag on every row said nothing (its tooltip stays).
      const videos = numbers.map((i) => j.rows[i]).filter((row) => !row.audio);
      const tagJoins = videos.some((row) => row.joins) && videos.some((row) => !row.joins);
      const title = rowTitle(j);
      const length = lengthText((j.page && j.page.duration) || j.asked.duration, t);
      const els = numbers.map((i) => {
        const row = j.rows[i];
        const text = rowText(row, lang);
        const size = text.size;
        const name = rowKind(row, t, length) || text.name;
        let b = old.get(row.key);
        if (b) {
          old.delete(row.key);
        } else {
          b = document.createElement("button");
          b.type = "button";
          b.className = "pick";
          b.setAttribute("role", "menuitem");
          const n = document.createElement("span");
          n.className = "name";
          b.append(n);
        }
        b.dataset.row = String(i);
        b.dataset.key = row.key;
        b.querySelector(".name").textContent = name;
        let named = b.querySelector(".title");
        if (title && !named) {
          named = document.createElement("span");
          named.className = "title";
          b.prepend(named);
        }
        if (named && title) named.textContent = title;
        else if (named) named.remove();
        // Its picture and its sound come apart: ffmpeg joins them (said on the row, and why in
        // its tooltip).
        let joins = b.querySelector(".joins");
        if (row.joins && tagJoins && !joins) {
          joins = document.createElement("span");
          joins.className = "joins";
          joins.textContent = t("video_joins");
          b.querySelector(".name").after(joins);
        } else if (!(row.joins && tagJoins) && joins) {
          joins.remove();
        }
        if (row.joins) b.title = t("video_joins_title");
        else b.removeAttribute("title");
        let z = b.querySelector(".size");
        if (size && !z) {
          z = document.createElement("span");
          z.className = "size";
          b.append(z);
        }
        if (z && size) z.textContent = size;
        else if (z) z.remove();
        const waiting = Boolean(j.wanted) && j.wanted === row.key;
        b.classList.toggle("waiting", waiting);
        if (waiting) b.setAttribute("aria-busy", "true");
        else b.removeAttribute("aria-busy");
        return b;
      });
      for (const b of old.values()) b.remove();
      els.forEach((b, k) => {
        if (rows.children[k] !== b) rows.insertBefore(b, rows.children[k] || null);
      });
    }

    // One of the two tabs shown: it is the selected one (the only one in the tab order), its
    // qualities are the rows.
    function showTab(j, kind) {
      for (const b of tabList) {
        const on = b.dataset.tab === kind;
        b.setAttribute("aria-selected", String(on));
        b.tabIndex = on ? 0 : -1;
      }
      qualities.setAttribute("aria-labelledby", `tab-${kind}`);
      j.tab = kind;
      showRows(j, j.groups[kind]);
      ctx.position();
    }

    // The menu's rows become `list` (pageChoices, then appRows): in one list, or in the Video and
    // Audio tabs when there are both (the tab shown stays). What is under the pointer (a row, a tab,
    // "Open in…"), else what has the keyboard's focus where it can be seen, else the first thing
    // seen in the menu's scrolled view, keeps its place on the screen; while the pointer is on the
    // menu, the menu keeps its height (rows that came scroll), so nothing moves under it. True when
    // what is under the pointer stayed put; else a click waits a moment (`armed`), so it never lands
    // on what just came under it.
    function applyRows(j, list) {
      const focused = shadow.activeElement;
      const view = picks.getBoundingClientRect();
      const seen = (b) => {
        const r = b.getBoundingClientRect();
        return r.height > 0 && r.top >= view.top - 1 && r.bottom <= view.bottom + 1;
      };
      const inMenu = (b) => Boolean(b) && b !== picks && picks.contains(b) && seen(b);
      const hovered = picks.querySelector("button:hover");
      const anchor = inMenu(hovered) ? hovered : inMenu(focused) ? focused : [...picks.querySelectorAll("button")].find((b) => !b.closest("[hidden]") && seen(b)) || null;
      // A row by its quality (it may be made anew in another tab), anything else by itself.
      const key = anchor && anchor.dataset.key;
      const find = () => (key ? [...rows.children].find((b) => b.dataset.key === key) : anchor && anchor.isConnected ? anchor : null);
      const before = anchor ? anchor.getBoundingClientRect().top : 0;
      const pointed = picks.matches(":hover");
      if (pointed) picks.style.height = `${picks.offsetHeight}px`;
      j.rows = list;
      j.groups = groupChoices(list, list.length);
      if (j.groups.tabbed) {
        tabs.hidden = false;
        qualities.setAttribute("role", "tabpanel");
        const start = j.audioFirst && j.groups.audio.length ? "audio" : j.groups.start;
        showTab(j, j.groups[j.tab] && j.groups[j.tab].length ? j.tab : start);
      } else {
        tabs.hidden = true;
        qualities.setAttribute("role", "none");
        qualities.removeAttribute("aria-labelledby");
        j.tab = "";
        showRows(j, j.groups.all);
      }
      const kept = find();
      if (kept) picks.scrollTop += kept.getBoundingClientRect().top - before;
      const steady = Boolean(kept) && pointed && Math.abs(kept.getBoundingClientRect().top - before) < 1;
      if (!steady) j.armed = Date.now() + 300;
      // The row with the keyboard's focus gone (the app doesn't have that quality): the first one.
      if (focused && focused.classList && focused.classList.contains("pick") && !focused.isConnected) (rows.firstElementChild || openRow).focus();
      return steady;
    }

    // What a row's file is named after: the video's title as the app found it, else as the page's
    // player names it, else the page's (titleSays: one that only names its site, a bare number, a
    // stream's word, says nothing of the video); none when none names it.
    function rowTitle(j) {
      const all = [j.title, j.pageTitle, j.asked && j.asked.title];
      return all.some((x) => titleSays(x, location.hostname)) ? bestTitle(all, location.hostname) : "";
    }

    // The page's own qualities (pageChoices), shown at once while the app looks, a line moving along
    // the menu's top edge: a row picked meanwhile goes by what it is to an app that takes one so
    // (sendWant), else waits for the app's list (wantRow).
    function offerPage(j, list) {
      if (!current(j) || !list.length || j.count || j.ended) return;
      j.provisional = true;
      picks.classList.add("refining");
      // The message goes first: the rows take its place where applyRows measures them.
      said("");
      listRows(j, list);
      ctx.position();
      if (focusHere()) (rows.firstElementChild || openRow).focus();
    }

    // The app's qualities, in the page's own rows' place or in an empty menu. A row picked from the
    // page's list meanwhile is sent now when the app has that quality; else the menu says so.
    function offer(j, s) {
      j.count = Math.min(s.choices.length, 100);
      j.token = s.token;
      // The video's title as the app found it: a file the page played is named after it.
      j.title = typeof s.title === "string" ? s.title.slice(0, 300) : "";
      const was = Boolean(j.provisional);
      j.provisional = false;
      picks.classList.remove("refining");
      said("");
      listRows(j, appRows(s.choices, j.count));
      picks.setAttribute("aria-busy", "false");
      if (j.wanted) {
        const row = j.rows.find((r) => r.key === j.wanted);
        j.wanted = null;
        live.textContent = "";
        if (row) return void sendPick(j, row.choice);
        said(t("video_pick_gone"));
        j.armed = Date.now() + 300;
      }
      // Rows that just pushed "Open in…" down under the pointer aren't picked by a click meant for
      // it: applyRows holds clicks a moment unless what is under the pointer stayed put.
      ctx.position();
      if (!was && focusHere()) (rows.firstElementChild || openRow).focus();
    }

    // A row of the page's own list picked before the app's first answer said it takes one by what
    // it is: sent then (sendWanted); else it waits, marked, for the app's list (offer). Another row
    // picked meanwhile takes its place.
    function wantRow(j, key) {
      j.wanted = key;
      for (const b of rows.children) {
        const on = b.dataset.key === key;
        b.classList.toggle("waiting", on);
        if (on) b.setAttribute("aria-busy", "true");
        else b.removeAttribute("aria-busy");
      }
      live.textContent = t("video_pick_waiting");
    }

    // Asks how the lookup is going until it ends (followLookup), then shows what it came to.
    async function follow(j, first) {
      const s = await followLookup(first, {
        ask: (token, ms) => ctx.within(send({ type: "video-poll", token }), ms),
        alive: () => current(j),
        // One asked ahead has likely found the video by the click: asked again at once.
        sleep: (ms) =>
          new Promise((wake) => {
            j.wake = wake;
            j.timer = setTimeout(wake, j.ahead && !j.polled ? 0 : ms);
            j.polled = true;
          }),
        now: Date.now,
        end: j.started + LOOKUP_MS,
      });
      if (!s || !current(j)) return;
      settle(j, s);
    }

    // The lookup is no longer wanted (its menu closed): no more questions about it.
    function dropLookup() {
      const j = ctx.job;
      ctx.job = null;
      if (!j) return;
      clearTimeout(j.timer);
      if (j.wake) j.wake();
    }

    // A row picked (its number in the menu's list): a quality of the app's list is sent; one of the
    // page's own list goes at once by what it is to an app that takes one so (sendWant), else waits
    // for the app's (wantRow).
    function pick(j, n) {
      if (!current(j) || j.picked || Date.now() < j.armed) return;
      const row = j.rows && j.rows[n];
      if (!row) return;
      if (Number.isInteger(row.file)) return sendFile(j, row.file);
      if (row.choice < 0) return j.early && j.token ? sendWant(j, row.key) : wantRow(j, row.key);
      return sendPick(j, row.choice);
    }

    // The app's first answer came, saying it takes a choice by what it is: the row picked while it
    // was asked goes now.
    function sendWanted(j) {
      if (j.wanted && j.early && j.token) sendWant(j, j.wanted);
    }

    // A row of the page's own list, sent by what it is (the app's key for it) while the app still
    // looks: the app opens its download at once and takes its own choice of that kind when its
    // look-up ends. Only the token and the key go.
    async function sendWant(j, key) {
      if (!current(j) || j.picked || !j.token || !/^[\w-]{1,24}$/.test(key)) return;
      j.picked = true;
      j.wanted = null;
      closeMenu();
      ctx.busy = true;
      try {
        const s = replyState(await send({ type: "video-pick", token: j.token, want: key }));
        if (!s) return;
        const a = lookupAction(s, t, true);
        if (a.act === "flash") return flash(a.kind, a.text);
        return await useWindow(j);
      } finally {
        ctx.busy = false;
      }
    }

    // A file the page played, picked: the app downloads it as a file (its Download File Info),
    // named after the video's title when the app's lookup gave one. Only its number in the
    // background's offer goes.
    async function sendFile(j, n) {
      if (!current(j) || j.picked || !j.fileToken) return;
      j.picked = true;
      closeMenu();
      ctx.busy = true;
      try {
        const r = await send({ type: "video-file", token: j.fileToken, file: n, ...(j.title ? { title: j.title } : {}) });
        if (r.gone) return;
        flash(r.ok ? "ok" : "err", t(r.ok ? "video_sent" : r.why === "options" ? "video_off" : "video_failed"));
      } finally {
        ctx.busy = false;
      }
    }

    // A quality picked: the app downloads it (its own choice of it, with what it looked the video
    // up with) without its window. Only the token and its place in the app's list go.
    async function sendPick(j, i) {
      if (!current(j) || !j.count || j.picked || !(i >= 0 && i < j.count)) return;
      j.picked = true;
      closeMenu();
      ctx.busy = true;
      try {
        const s = replyState(await send({ type: "video-pick", token: j.token, choice: i }));
        if (!s) return;
        // Downloading, queued, or handed to the app ("sent"): a word on the button. Anything else
        // (the lookup forgotten or another window's, an older app): the window.
        const a = lookupAction(s, t, true);
        if (a.act === "flash") return flash(a.kind, a.text);
        return await useWindow(j);
      } finally {
        ctx.busy = false;
      }
    }

    // The click as it always was: the app's Download video window for this video. Once per click.
    // `list`: "Whole playlist…", the window for the list the page plays from (the background
    // reads it from the tab's own address), where its videos are chosen, saved into a folder of the
    // list's name in its order.
    async function useWindow(j, list = false) {
      if (ctx.job === j) {
        closeMenu();
        dropLookup();
      }
      if (!firstWindow(j)) return;
      // Where the video is now, for the background to ask the page's player there.
      const r = await send({ type: "video", ...j.asked, ...(list ? { list: true } : j.video.isConnected ? { at: ctx.middle(j.video) } : {}) });
      if (r.gone) return;
      const why = { options: "video_off", unnamed: "video_unnamed", feed: "video_open_post" }[r.why];
      flash(r.ok ? "ok" : "err", t(r.ok ? "video_sent" : why || "video_failed"));
    }

    // "Download all N videos" under the rows, on a page whose players loaded several streams (the
    // background counts them as the menu opens).
    async function offerAll(j) {
      allRow.hidden = true;
      const r = await ctx.within(send({ type: "video-streams" }), 5000).catch(() => null);
      const n = r && Number.isInteger(r.count) ? r.count : 0;
      if (!current(j) || !ctx.menuOpen || ctx.panel !== picks || n < 2) return;
      allRow.textContent = t("video_all", String(n));
      allRow.hidden = false;
      ctx.position();
    }

    // "Download all": the app downloads every stream of the page as a video, no window (the
    // background looks each up and takes its first choice), named after the page's title.
    async function sendAll(j) {
      if (!current(j) || j.picked || Date.now() < j.armed) return;
      j.picked = true;
      closeMenu();
      ctx.busy = true;
      try {
        const r = await send({ type: "video-all", title: rowTitle(j) || document.title });
        if (r.gone) return;
        flash(r.ok ? "ok" : "err", r.ok ? (r.sent > 1 ? t("video_all_sent", String(r.sent)) : t("video_sent")) : t(r.why === "options" ? "video_off" : "video_failed"));
      } finally {
        ctx.busy = false;
      }
    }

    // A row of the qualities' menu, clicked or by key.
    function choosePick(b) {
      const j = ctx.job;
      if (!j || !b) return;
      if (b.dataset.act === "all") return sendAll(j);
      if (b.dataset.act === "window") return useWindow(j);
      if (b.dataset.act === "list") return useWindow(j, true);
      // A tab: its qualities are the rows now (the keyboard stays on the tab).
      if (b.dataset.tab !== undefined) {
        if (j.groups && j.groups.tabbed && j.groups[b.dataset.tab] && j.rows) showTab(j, b.dataset.tab);
        return;
      }
      if (b.dataset.row !== undefined) return pick(j, Number(b.dataset.row));
    }

    // Keys (only the user's own, never ones a page script makes up): Escape closes the open menu
    // (the keyboard's focus back on its button), arrows move through it, Enter and Space run the
    // focused command. Each stops there: a key the open menu used is not the page's too (a player's
    // Space and arrows would pause it and change its volume behind the menu).
    shadow.addEventListener("keydown", (e) => {
      if (!e.isTrusted) return;
      const focused = shadow.activeElement;
      if (e.key === "Escape" && ctx.menuOpen) {
        const opener = ctx.panel === picks ? go : more;
        closeMenu();
        opener.focus();
        e.stopPropagation();
      } else if (ctx.menuOpen && (e.key === "Enter" || e.key === " ") && focused && focused !== ctx.panel && ctx.panel.contains(focused)) {
        // The focused command, whatever the browser does with a key on a button.
        if (ctx.panel === picks) choosePick(focused);
        else run(focused.dataset.act);
        e.preventDefault();
        e.stopPropagation();
      } else if (ctx.menuOpen && ctx.panel === picks && !tabs.hidden && focused && focused.dataset.tab !== undefined && ["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) {
        // Between the tabs (not on to the rows); the arrows follow the reading direction.
        const i = tabList.indexOf(focused);
        const step = (e.key === "ArrowRight") === (pill.dir !== "rtl") ? 1 : -1;
        const next = e.key === "Home" ? 0 : e.key === "End" ? tabList.length - 1 : (i + step + tabList.length) % tabList.length;
        tabList[next].focus();
        e.preventDefault();
        e.stopPropagation();
      } else if (ctx.menuOpen && ctx.panel === picks && !tabs.hidden && focused && (e.key === "ArrowDown" || e.key === "ArrowUp") && (focused.dataset.tab !== undefined || (e.key === "ArrowUp" && focused === rows.firstElementChild))) {
        // From a tab down to the rows; up from the first row to the selected tab.
        if (focused.dataset.tab !== undefined) {
          if (e.key === "ArrowDown") (rows.firstElementChild || openRow).focus();
        } else {
          (tabList.find((b) => b.tabIndex === 0) || tabList[0]).focus();
        }
        e.preventDefault();
        e.stopPropagation();
      } else if (ctx.menuOpen && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
        // The rows (and "Open in…"), never the tabs.
        const items = [...ctx.panel.querySelectorAll("button:not([data-tab]):not([hidden])")];
        const i = items.indexOf(focused);
        const down = e.key === "ArrowDown";
        // From the menu itself (the qualities' while it looks): the first, or the last.
        const next = i < 0 ? (down ? 0 : items.length - 1) : (i + (down ? 1 : items.length - 1)) % items.length;
        items[next]?.focus();
        e.preventDefault();
        e.stopPropagation();
      }
    });

    return {
      current,
      openPicks,
      said,
      applyRows,
      offerPage,
      sendWanted,
      follow,
      dropLookup,
      useWindow,
      choosePick,
    };
  };
})();
