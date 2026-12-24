// The qualities' menu in plain functions (a part of the download button over videos, video.js):
// the page's own qualities and the app's as rows, how a lookup is followed and what its answers
// come to, when a video is asked about before a click. Pure: they keep nothing.
(() => {
  const parts = (globalThis.__ddmVideoParts = globalThis.__ddmVideoParts || {});
  // ---- the qualities: the app looks the video up (yt-dlp), the user picks one here ------------
  // How long a lookup is followed, from the click.
  const LOOKUP_MS = 60000;

  // The wait before asking how a lookup is going: 20 ms before the first question. An app that
  // held the last question while it looked (a newer one, up to ~1.5 s: `took` ms of HELD_MS or
  // more) is asked again at once (10 ms), so the answer reaches the page as soon as it is ready.
  // One that answers at once (an older one) is asked as seldom as ever: the old backoff's target
  // (1 s, a little longer each time, 2 s at most) less the time the question took, 50 ms at least.
  function pollDelay(n, took) {
    const HELD_MS = 1000;
    if (n <= 0) return 20;
    const spent = Number.isFinite(took) ? Math.max(0, took) : 0;
    if (spent >= HELD_MS) return 10;
    const target = Math.min(2000, Math.round(1000 * 1.25 ** n));
    return Math.max(50, Math.round(target - spent));
  }

  // A size as the browser's language writes it ("178.8 MB"); "" when unknown. An estimate (a
  // bitrate times the length, the page's own numbers before DDM's) as one: "~178.8 MB".
  function sizeText(bytes, lang, approx) {
    const n = Number(bytes);
    if (!Number.isFinite(n) || n <= 0) return "";
    const units = [["gigabyte", 2 ** 30], ["megabyte", 2 ** 20], ["kilobyte", 2 ** 10]];
    const [unit, per] = units.find(([, u]) => n >= u) || ["byte", 1];
    let text;
    try {
      text = new Intl.NumberFormat(lang, { style: "unit", unit, unitDisplay: "short", maximumFractionDigits: 1 }).format(n / per);
    } catch {
      text = `${(n / per).toFixed(1)} ${unit}`;
    }
    return approx === true ? `~${text}` : text;
  }

  // What a quality's row says: the app's name for it (in the app's language) and its size (an
  // estimate written as one). Only ever set as text, never as markup.
  function rowText(choice, lang) {
    const c = choice && typeof choice === "object" ? choice : {};
    return { name: String(c.label ?? "").slice(0, 200), size: sizeText(c.size, lang, c.approx === true) };
  }

  // A sound row's name in the Audio tab, which already says "audio": what it is, by the app's key
  // for it (`Choice::key`), as "Original M4A", "MP3 320 kbps", "OPUS". `original(type)` words the
  // site's own file. Null for a row the key doesn't name (the row keeps the app's own words).
  function audioName(row, original) {
    const r = row && typeof row === "object" ? row : {};
    const key = typeof r.key === "string" ? r.key : "";
    const ltr = (text) => `\u2066${text}\u2069`;
    // The site's own file (the app's "audio"), or the sound file the page played (`file-N`).
    if (key === "audio" || (/^file-\d$/.test(key) && r.audio === true)) {
      const ext = typeof r.ext === "string" ? r.ext.replace(/\W/g, "").slice(0, 12).toUpperCase() : "";
      return ext ? original(ltr(ext)) : null;
    }
    if (key === "mp3-0") return ltr("MP3 VBR");
    const kbps = /^mp3-(\d{2,4})$/.exec(key);
    if (kbps) return ltr(`MP3 ${kbps[1]} kbps`);
    if (key === "opus" || key === "flac") return ltr(key.toUpperCase());
    return null;
  }

  // Which of the app's qualities go in which tab: `choice.audio === true` is sound only, anything
  // else (an app that doesn't say, an older one) is video. Tabs only when both kinds are there;
  // otherwise one list (`all`) in the app's order. Every number is the quality's place in the
  // app's own list (what a pick sends), never its place in a tab.
  function groupChoices(choices, max) {
    const list = Array.isArray(choices) ? choices.slice(0, Math.max(0, Number.isFinite(max) ? max : 100)) : [];
    const video = [];
    const audio = [];
    list.forEach((c, i) => (c && typeof c === "object" && c.audio === true ? audio : video).push(i));
    return {
      tabbed: video.length > 0 && audio.length > 0,
      video,
      audio,
      all: list.map((_, i) => i),
      start: video.length || !audio.length ? "video" : "audio",
    };
  }

  // The qualities the page itself names (the background's `page`, in yt-dlp's terms: {duration,
  // formats: [{width, height, fps, video, audio, ext, size, hls, vcodec, acodec, quality, channels,
  // lang}]}), listed as the app will list them (mdm_tools::resolve::choices, the same steps in the
  // same order): a row per height, best first, sized as the format of that height yt-dlp would
  // download plus the sound it would join to it when it has none (`merge`: ffmpeg joins them;
  // without it, only the formats that carry their sound); the sound as the site has it; with
  // ffmpeg the MP3, Opus and FLAC conversions, sized from the length. yt-dlp's "best" is the last
  // in its sorted list (the app takes that one): here, as its sorter ranks them (`ytdlpRank`). The
  // page's sizes are only a preview of the app's (yt-dlp may see other formats than the page's
  // player), so each row's size is an estimate (`approx`), written "~178.8 MB" until the app's row
  // takes its place. Each row has the app's key for it (`Choice::key`), and `choice` -1: it isn't a
  // place in the app's list yet. `audioLabel(kind, type)`: the sound's rows' names ("original" or
  // "only", and the type). [] when the page names nothing usable, or a video the app would list by
  // its format alone (no height): the menu then waits for the app's list.
  function pageChoices(page, merge, audioLabel) {
    const p = page && typeof page === "object" ? page : {};
    const num = (x) => (typeof x === "number" && Number.isFinite(x) && x > 0 ? x : null);
    const word = (x) => (typeof x === "string" ? x.toLowerCase().slice(0, 40) : "");
    const fs = (Array.isArray(p.formats) ? p.formats.slice(0, 300) : [])
      .filter((f) => f && typeof f === "object")
      .map((f) => ({
        width: num(f.width) ? Math.round(f.width) : null,
        height: num(f.height) ? Math.round(f.height) : null,
        fps: num(f.fps),
        video: f.video === true,
        audio: f.audio === true,
        ext: typeof f.ext === "string" ? f.ext.replace(/\W/g, "").slice(0, 12) : "",
        size: num(f.size) ? Math.floor(f.size) : null,
        tbr: num(f.tbr),
        hls: f.hls === true,
        vcodec: word(f.vcodec),
        acodec: word(f.acodec),
        quality: typeof f.quality === "number" && Number.isFinite(f.quality) ? f.quality : 0,
        channels: num(f.channels),
        lang: typeof f.lang === "number" && Number.isFinite(f.lang) ? f.lang : 0,
      }));
    const soundOnly = (ext) => /^(m4a|mp3|opus|aac|flac|wav|weba|oga|mka)$/i.test(ext);
    if (typeof merge !== "boolean" || !fs.some((f) => f.video)) return [];
    if (fs.some((f) => f.video && f.audio && !f.height && !soundOnly(f.ext))) return [];
    const duration = num(p.duration);
    // Read left to right in every language, as the app writes them (a left-to-right isolate).
    const ltr = (text) => `\u2066${text}\u2069`;
    // yt-dlp's format sorter in short, for formats of one height or sound alone (its YouTube
    // reader's fields, then its own): without ffmpeg a format that comes as a file first (the
    // download's selector asks for one), the sound's track (original, default) and quality, the
    // frame rate, the codecs (AV1, VP9, H.265, H.264; FLAC, Opus, Vorbis, AAC), the channels, the
    // size, the bitrate. The best is the last of equals, as yt-dlp's list ends with it.
    const VCODECS = [/^theora/, /^(mp4v|h263)/, /^vp0?8/, /^([hx]264|avc)/, /^([hx]265|hevc?|hvc1|hev1|dvh)/, /^vp0?9/, /^vp0?9\.0?2/, /^av0?1/];
    const ACODECS = [/^dts/, /^ac-?3/, /^e-?a?c-?3/, /^ac-?4/, /^mp3/, /^mp4a/, /^aac/, /^(vorbis|ogg)/, /^opus/, /^(wav|aiff)/, /^[af]lac/];
    const codecRank = (list, c) => list.reduce((r, re, i) => (c && re.test(c) ? i + 1 : r), 0);
    const ytdlpRank = (f) => [
      merge || !f.hls ? 1 : 0,
      f.lang,
      f.quality,
      f.fps || 0,
      codecRank(VCODECS, f.vcodec),
      f.channels || 0,
      codecRank(ACODECS, f.acodec),
      f.size || 0,
      f.tbr || 0,
    ];
    const ahead = (a, b) => {
      for (let i = 0; i < a.length; i += 1) if (a[i] !== b[i]) return a[i] > b[i];
      return true;
    };
    const ytdlpBest = (list) => list.reduce((best, f) => (!best || ahead(ytdlpRank(f), ytdlpRank(best)) ? f : best), null);
    const heights = [...new Set(fs.filter((f) => f.video && (merge || f.audio) && f.height).map((f) => f.height))].sort((a, b) => b - a);
    // Without ffmpeg, a sound that comes as a file: an HLS one stays its raw pieces. A surround copy
    // (more than two channels) only while there is no other: YouTube's page player has them
    // (itags 256, 258, AC-3, E-AC-3), yt-dlp's look-up doesn't (2026.11.23, Big Buck Bunny), and
    // ranked by its channels it stood for a sound three times the size of the one that came.
    const sounds = fs.filter((f) => f.audio && !f.video);
    const stereo = sounds.filter((f) => !(f.channels > 2));
    const bestAudio = ytdlpBest(stereo.length ? stereo : sounds);
    const rows = heights.map((h) => {
      const best = ytdlpBest(fs.filter((f) => f.video && f.height === h && (merge || f.audio)));
      const fps = best && best.fps > 31 ? ` ${Math.round(best.fps)}fps` : "";
      // Called by its shorter side, as the app does (an upright 1080 × 1920 is 1080p too).
      const lines = Math.min(h, ...fs.filter((f) => f.video && f.height === h && f.width).map((f) => f.width));
      const ext = merge ? "mp4" : (best && best.ext) || "mp4";
      const sound = merge && best && !best.audio && bestAudio ? bestAudio.size || 0 : 0;
      const size = best && best.size ? best.size + sound : null;
      return { key: `v${h}`, label: ltr(`${lines}p${fps} ${ext.toUpperCase()}`), ext, size, approx: true, audio: false, choice: -1 };
    });
    if (bestAudio) rows.push({ key: "audio", label: audioLabel("original", ltr(bestAudio.ext.toUpperCase())), ext: bestAudio.ext, size: bestAudio.size, approx: true, audio: true, choice: -1 });
    if (merge && fs.some((f) => f.audio)) {
      const at = (kbps) => (duration ? Math.floor(duration * kbps * 125) : null);
      const row = (key, type, ext, size) => rows.push({ key, label: audioLabel("only", ltr(type)), ext, size, approx: true, audio: true, choice: -1 });
      row("mp3-0", "MP3 VBR", "mp3", at(245));
      for (const kbps of [320, 256, 192, 128]) row(`mp3-${kbps}`, `MP3 ${kbps} kbps`, "mp3", at(kbps));
      row("opus", "OPUS", "opus", bestAudio && /^(webm|opus)$/i.test(bestAudio.ext) && bestAudio.size ? bestAudio.size : at(160));
      row("flac", "FLAC", "flac", at(900));
    }
    return rows;
  }

  // The app's qualities as the menu's rows: each with its place in the app's list (`choice`, what a
  // pick sends) and what it is (`key`: the app's, else its place, so it never matches a page's).
  function appRows(choices, max) {
    const list = Array.isArray(choices) ? choices.slice(0, Math.max(0, Number.isFinite(max) ? max : 100)) : [];
    return list.map((c, i) => {
      const o = c && typeof c === "object" ? c : {};
      const key = typeof o.key === "string" && /^[\w-]{1,24}$/.test(o.key) ? o.key : `#${i}`;
      return { key, label: o.label, ext: o.ext, size: o.size, approx: o.approx === true, audio: o.audio === true, joins: o.joins === true, choice: i };
    });
  }

  // The files the page's player played (the background's videoFiles: [{n, ext, size, height,
  // audio, own}]) as the menu's rows, before the app's qualities, worded as any other quality:
  // a picture's height and type ("1024p MP4"), a sound as its original (`original(type)`:
  // "Audio only, original MP3"); its size; `file` its number (what a pick sends), `choice` -1 (no
  // place in the app's list). `own`: the player's own address, which the app looks up too: its row
  // gives way to the app's row for the same file when that comes.
  function fileRows(files, original) {
    const ltr = (text) => `⁦${text}⁩`;
    const num = (x) => (typeof x === "number" && Number.isFinite(x) && x > 0 ? x : null);
    return (Array.isArray(files) ? files.slice(0, 8) : [])
      .filter((f) => f && typeof f === "object" && Number.isInteger(f.n) && f.n >= 0 && f.n < 8)
      .map((f) => {
        const ext = typeof f.ext === "string" ? f.ext.replace(/\W/g, "").slice(0, 8) : "";
        const height = num(f.height) ? `${Math.round(f.height)}p ` : "";
        const audio = f.audio === true;
        const type = (ext || (audio ? "m4a" : "mp4")).toUpperCase();
        const label = audio ? original(ltr(type)) : ltr(`${height}${type}`);
        return { key: `file-${f.n}`, label, ext, size: num(f.size), height: num(f.height) ? Math.round(f.height) : null, audio, choice: -1, file: f.n, own: f.own === true };
      });
  }

  // Whether the video named `named` on the page at `href` is that page's own, worth asking about
  // before a click while the pointer rests over it: YouTube's main player on a watch, embed or
  // live page, and a Short once it has played a moment (`settled`: Shorts are an endless feed, one
  // swiped past isn't asked about); elsewhere the page that is the video's own address, with no
  // other video (`many`), not a feed (`feed`: role="feed", or a feed's, a home's or a search's
  // address).
  function asksAhead(href, named, { many, main, feed, settled }) {
    let url;
    try {
      url = new URL(href);
    } catch {
      return false;
    }
    const name = url.hostname.replace(/^(www|m|music)\./, "");
    if (name === "youtube.com" || name === "youtube-nocookie.com") {
      if (!main || !named) return false;
      if (/^\/shorts\//.test(url.pathname)) return Boolean(settled);
      return /^\/(?:watch|embed\/|live\/)/.test(url.pathname);
    }
    if (name === "youtu.be") return false;
    return Boolean(named) && named === href && !many && !feed;
  }

  // The whole list a YouTube watch page plays its video from (…&list=<id>), as its own page
  // (/playlist?list=<id>), which DDM's window lists; null for none, or for a list only YouTube
  // makes as it plays (a mix, RD…; the queue, TLPQ…), which has no page of its own.
  function listPage(href) {
    try {
      const url = new URL(href);
      if (!/^(?:(?:www|m|music)\.)?youtube\.com$/.test(url.hostname) || !/^\/watch\/?$/.test(url.pathname)) return null;
      const id = url.searchParams.get("list") || "";
      return /^[\w-]{10,64}$/.test(id) && !/^(?:RD|TLPQ|TLGG|UL)/.test(id) ? `https://www.youtube.com/playlist?list=${id}` : null;
    } catch {
      return null;
    }
  }

  // Options → General → Download panels, from the app's answer to "may it show here" (the
  // background's `panelLook`): over videos, over sound players, the least length in seconds (0:
  // any), the corner it shows in first, its size and look. What an app before them says
  // (nothing): as it always was.
  function panelLook(r) {
    const p = r && typeof r === "object" ? r : {};
    const corners = ["top-right", "top-left", "bottom-left", "bottom-right"];
    const sizes = ["small", "normal", "large"];
    const looks = ["auto", "light", "dark"];
    return {
      video: p.video !== false,
      audio: p.audio !== false,
      minSeconds: Number.isFinite(p.minSeconds) && p.minSeconds > 0 ? p.minSeconds : 0,
      corner: corners.includes(p.corner) ? p.corner : corners[0],
      size: sizes.includes(p.size) ? p.size : "normal",
      look: looks.includes(p.look) ? p.look : "auto",
    };
  }

  // Is a video or sound of `duration` seconds long enough for the button (Options' least length,
  // `min`; 0: any)? One whose length isn't known yet (NaN: its player hasn't loaded it) or has
  // none (a live stream's is endless) is.
  function longEnough(duration, min) {
    return !(min > 0) || !Number.isFinite(duration) || duration >= min;
  }

  // Follows a lookup the app is running, from its first answer: asks again only once the last
  // question was answered (never on a timer of its own), pollDelay later, until it is no longer
  // pending (that answer, with its token), the minute is up ({state: "late"}) or it is no longer
  // wanted (null: the menu closed, the video or the page changed). `ask(token, ms)`: the
  // background's answer, or {late: true} after `ms`; `sleep(ms)` may end early when dropped.
  async function followLookup(first, { ask, alive, sleep, now, end }) {
    let s = first;
    let token = "";
    let took = 0;
    for (let n = 0; ; n += 1) {
      if (!alive()) return null;
      if (!s || typeof s !== "object") return { state: "gone" };
      if (typeof s.token === "string" && s.token) token = s.token;
      if (s.state !== "pending") return { ...s, token };
      if (!token) return { state: "gone" };
      const left = end - now();
      if (left <= 0) return { state: "late" };
      await sleep(Math.min(pollDelay(n, took), left));
      if (!alive()) return null;
      if (end - now() <= 0) return { state: "late" };
      const asked = now();
      const r = await ask(token, end - asked);
      took = now() - asked;
      if (!alive() || !r || r.gone) return null;
      if (r.late) return { state: "late" };
      // Another DDM chosen meanwhile: the window, as for a click.
      s = r.fallback ? { state: "use-window" } : r.lookup;
    }
  }

  // The background's answer to a lookup or to a choice, as a lookup's state: null when there is
  // nothing to show (the extension gone); "late" past the minute, "unnamed" for a video it can't
  // tell, "feed" for a video in a feed no post names (#689), and "use-window" for no lookups here
  // (another DDM, an older one) or an answer that isn't one.
  function replyState(r) {
    if (r && r.gone) return null;
    if (r && r.late) return { state: "late" };
    if (r && (r.why === "unnamed" || r.why === "feed")) return { state: r.why };
    if (!r || r.fallback || !r.lookup || typeof r.lookup !== "object") return { state: "use-window" };
    return r.lookup;
  }

  // What a lookup's state (or replyState's) comes to, as the menu does it: "follow" it while the
  // app looks, "offer" its qualities, "say" a message in the menu (with the app's own words under
  // it), "flash" a word on the button (the menu closed), or "window": the click as it always was,
  // the app's Download video window. `t`: the texts. `picked`: the answer to a choice, which only
  // a download confirms; anything else there is the window's.
  function lookupAction(s, t, picked) {
    const state = s && typeof s === "object" && typeof s.state === "string" ? s.state : "";
    // A choice taken: downloading, in the queue, or handed to the app, which didn't say in time
    // what became of it ("sent": it will download it; the window would download it again).
    if (state === "started" || state === "sent") return { act: "flash", kind: "ok", text: t("video_sent") };
    if (state === "queued") return { act: "flash", kind: "ok", text: t("video_queued") };
    if (!picked) {
      if (state === "pending") return { act: "follow" };
      if (state === "ready" && Array.isArray(s.choices) && s.choices.length) return { act: "offer" };
      if (state === "ready" || (state === "failed" && s.reason === "no-choices")) return { act: "say", text: t("video_no_choices") };
      if (state === "failed" && s.reason === "no-ytdlp") return { act: "say", text: t("video_no_ytdlp") };
      if (state === "failed") return { act: "say", text: t("video_failed_lookup"), detail: typeof s.message === "string" ? s.message : "" };
      if (state === "late") return { act: "say", text: t("video_too_long") };
      if (state === "list") return { act: "say", text: t("video_playlist") };
      if (state === "busy") return { act: "say", text: t("video_busy") };
      if (state === "off") return { act: "flash", kind: "err", text: t("video_off") };
      if (state === "unnamed") return { act: "flash", kind: "err", text: t("video_unnamed") };
      if (state === "feed") return { act: "flash", kind: "err", text: t("video_open_post") };
    }
    // "use-window", "gone" (the app forgot it: restarted), a choice the app didn't take, and
    // anything newer: the window.
    return { act: "window" };
  }

  // The click's window at most once, whichever way the click comes to it (an answer that isn't a
  // lookup, the lookup's end, a choice the app didn't take, "Open in…"): true the first time for
  // `j`, the click's lookup.
  function firstWindow(j) {
    if (!j || j.windowed) return false;
    j.windowed = true;
    return true;
  }

  // The video the pointer takes the button to: the one under it (`found`), but not another than
  // its own (`shown`) while the qualities' menu is open (`picking`): the menu reaches over the
  // videos around its own (a feed's), and the pointer crosses them on its way to a row. The menu
  // still closes when its video plays something else or the page changes (tick), or on a click
  // elsewhere.
  function pointerTarget(found, shown, picking) {
    if (!found || (picking && found !== shown)) return null;
    return found;
  }

  // A length as the rows say it ("42 min 37 sec", "1 h 05 min", "45 sec"); "" for none (a live
  // stream's, one not known). `t(key, ...parts)`: the texts.
  function lengthText(seconds, t) {
    const s = Math.round(Number(seconds));
    if (!Number.isFinite(s) || s <= 0) return "";
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const two = (n) => String(n).padStart(2, "0");
    if (h) return t("video_length_hm", String(h), two(m));
    if (m) return t("video_length_ms", String(m), two(s % 60));
    return t("video_length_s", String(s));
  }

  // What a row is, in the words a download's file is told by: its type and its quality ("MP4 file,
  // quality 1080p", "MP4 file, quality 1080p60"), the sound's ("M4A file, original audio", "MP3
  // file, 320 kbps"), or a file of its type with the video's length when it has no quality of its
  // own (a stream of one quality: "TS file, 42 min 37 sec"). From the app's key for the row
  // (`Choice::key`), its type and its own words (a frame rate over 31); `length`: lengthText's.
  // Null for a row its key doesn't name (a format the app offers by its bitrate): the app's own
  // words stay. Types read left to right in every language (an isolate), as the app writes them.
  function rowKind(row, t, length) {
    const r = row && typeof row === "object" ? row : {};
    const key = typeof r.key === "string" ? r.key : "";
    const label = typeof r.label === "string" ? r.label : "";
    const EXT = typeof r.ext === "string" ? r.ext.replace(/\W/g, "").slice(0, 12).toUpperCase() : "";
    const ltr = (text) => `⁦${text}⁩`;
    const file = /^file-\d$/.test(key);
    const sized = /^v(\d{2,4})$/.exec(key);
    const height = (sized && ((/(\d{2,4})p\b/.exec(label) || [])[1] || sized[1])) || (file && !r.audio && Number.isFinite(r.height) && r.height > 0 ? String(Math.round(r.height)) : "");
    if (height && EXT) {
      const fps = Number((/(\d{2,3})\s*fps\b/i.exec(label) || [])[1]);
      return t("video_kind_quality", ltr(EXT), ltr(`${height}p${fps > 31 ? fps : ""}`));
    }
    if ((key === "audio" || (file && r.audio)) && EXT) return t("video_kind_audio", ltr(EXT));
    if (key === "mp3-0") return t("video_kind_vbr", ltr("MP3"));
    const kbps = (/^mp3-(\d{2,4})$/.exec(key) || [])[1];
    if (kbps) return t("video_kind_rate", ltr("MP3"), kbps);
    // A stream of one quality (the app offers it by its type alone), a file the page played with no
    // height, a conversion with no rate.
    const plain = key === "opus" || key === "flac" || file || (/^#\d+$/.test(key) && label.replace(/[⁦-⁩]/g, "").trim().toUpperCase() === EXT);
    if (plain && EXT) return length && !(key === "opus" || key === "flac") ? t("video_kind_length", ltr(EXT), length) : t("video_kind_file", ltr(EXT));
    return null;
  }

  // `base` without the rows that read just as one of the page's `files` does (the same type, quality
  // and size: TikTok's player and DDM's look-up name one file), so no line stands there twice. One
  // whose size isn't known stays, and so does the one a person picked already (`wanted`, its key).
  function withoutTwins(base, files, wanted, lang) {
    const says = (row) => {
      const size = sizeText(row.size, lang);
      const kind = size && rowKind(row, (...words) => words.join(" "), "");
      return kind ? `${kind} ${size}` : "";
    };
    const said = new Set(files.map(says).filter(Boolean));
    return base.filter((row) => row.key === wanted || !said.has(says(row)));
  }

  // Whether `title` names the video on site `host` (as the app's naming::says_nothing): something
  // other than the site's own name (a count of unread items before it, "(3) Facebook"), a bare
  // number or id ("1459196862990387"), or a server's word for a stream ("videoplayback",
  // "master.m3u8"). The file is named after the first title that does.
  const STREAM_WORDS = new Set("videoplayback playback master index playlist manifest chunklist media video audio stream live file download output default source embed player watch play hls dash untitled unknown blob".split(" "));
  function titleSays(title, host) {
    const s = String(title || "").replace(/\s+/g, " ").trim().replace(/^\(\d{1,3}\+?\)\s*(?=\S)/, "");
    if (!/[\p{L}\p{N}]/u.test(s)) return false;
    const letters = (x) => x.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
    const site = letters(String(host || "").toLowerCase().replace(/^(www|m|web|mobile)\./, "").split(".")[0] || "");
    const pieces = s.split(/\s[|\-–—·•»«:]+\s/).map(letters).filter(Boolean);
    if (site.length >= 3 && pieces.every((p) => p.startsWith(site) && p.length <= site.length + 6)) return false;
    const words = s
      .replace(/\.[a-z0-9]{2,4}$/i, "")
      .split(/[\s_.+-]+/)
      .filter(Boolean);
    const id = (w) => /^\d{5,}$/.test(w) || (/^[a-z0-9]+$/i.test(w) && ((w.length >= 8 && (w.match(/\d/g) || []).length >= 3) || (w.length >= 16 && /^[0-9a-f]+$/i.test(w))));
    return words.some((w) => w.length > 1 && !id(w) && !STREAM_WORDS.has(w.toLowerCase()));
  }

  // The first of `titles` that names the video (titleSays), its count of unread items off; else
  // the first one at all ("" for none).
  function bestTitle(titles, host) {
    const all = titles.map((x) => (typeof x === "string" ? x.replace(/\s+/g, " ").trim() : "")).filter(Boolean);
    const says = all.find((x) => titleSays(x, host));
    return (says || all[0] || "").replace(/^\(\d{1,3}\+?\)\s*(?=\S)/, "").slice(0, 300);
  }

  parts.qualities = { titleSays, bestTitle, LOOKUP_MS, rowText, audioName, groupChoices, pageChoices, appRows, fileRows, asksAhead, listPage, panelLook, longEnough, followLookup, replyState, lookupAction, firstWindow, pointerTarget, lengthText, rowKind, withoutTwins };
})();
