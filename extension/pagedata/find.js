// Dannex Download Manager: the streams a site's own API answer names, read from its JSON (the
// answers pagedata/hook.js passes on, on the sites the app lists: mdm_ipc::page::sites). In the
// extension's own world (pagedata/read.js uses it) and in tools/extension's checks; it only reads.
//
// An answer is walked whole (within limits), and what names a video's or a sound's file or stream
// is taken: an address on the site's own media servers (the site's `media` patterns) under a name
// that says it plays (a file's ending, or a name the sites give their players' addresses), or a
// DASH manifest the answer holds whole (Facebook's and Instagram's posts carry theirs). Each is
// tied to the nearest object around it that has an id (the post's, the video's), with that
// object's title, picture and length, and the ids of the objects around it (which a post's
// address names), so a click can tell which video of a feed it is about.
(() => {
  if (globalThis.__ddmPageFind) return;

  const MAX_NODES = 200000;
  const MAX_DEPTH = 60;
  const MAX_STREAMS = 200;
  const MANIFEST_MAX = 256 << 10;
  const URL_MAX = 8192;
  const MEDIA_EXT = /\.(mp4|m4v|webm|mov|m4a|mp3|aac|ogg|opus)$/i;
  const AUDIO_EXT = /\.(m4a|mp3|aac|ogg|opus)$/i;
  // The names sites give their players' addresses when the address itself doesn't say (TikTok's
  // carry no file ending).
  const PLAY_KEYS = /^(playable_url(_quality_hd)?|browser_native_(sd|hd)_url|playAddr|downloadAddr|play_addr|download_addr|PlayAddr|DownloadAddr|stream_url|playback_url|hls_url|dash_url|video_url|audio_url)$/;
  const HD_KEYS = /(_hd|hd_url|quality_hd)$/i;
  const ID_KEYS = ["id", "pk", "id_str", "rest_id", "media_key", "videoId", "video_id", "code", "shortcode", "aweme_id", "urn"];
  const DURATION_KEYS = { playable_duration_in_ms: 1000, duration_millis: 1000, duration_ms: 1000, length_in_second: 1, video_duration: 1, duration: 1, length_seconds: 1 };

  // An answer's text as JSON: a JSON document, or Facebook's (a guard first, then JSON lines).
  function parseAnswer(text) {
    let t = String(text || "").replace(/^﻿/, "");
    if (t.startsWith("for (;;);")) t = t.slice(9);
    t = t.trimStart();
    if (!t.startsWith("{") && !t.startsWith("[")) return [];
    try {
      return [JSON.parse(t)];
    } catch {
      // Several JSON documents, one a line (Facebook's streamed GraphQL answers).
      const out = [];
      for (const line of t.split(/\r?\n/)) {
        const l = line.trim();
        if (!l.startsWith("{")) continue;
        try {
          out.push(JSON.parse(l));
        } catch {
          // A line that isn't a document of its own.
        }
      }
      return out;
    }
  }

  const str = (v) => (typeof v === "string" ? v : typeof v === "number" && Number.isFinite(v) ? String(v) : "");
  const https = (v) => (typeof v === "string" && /^https:\/\/[^\s"<>]+$/i.test(v) && v.length <= URL_MAX ? v : "");
  // A stream's address: http too (a site's media patterns say which servers; the lab's is http).
  const web = (v) => (typeof v === "string" && /^https?:\/\/[^\s"<>]+$/i.test(v) && v.length <= URL_MAX ? v : "");
  const positive = (v) => {
    const n = Number(v);
    return Number.isFinite(n) && n > 0 ? n : 0;
  };

  // What an object says of itself: its id (and its other ids: a post's code beside its number),
  // title, picture, length (seconds), width and height; what its `video` says where it doesn't
  // (Vimeo's player configuration, TikTok's post).
  function about(o) {
    // A format's own entry (an address with its size: Instagram's video_versions) is not a video
    // of its own: its id is no video's.
    const format = ["url", "src"].some((k) => typeof o[k] === "string" && /^https?:/i.test(o[k]));
    const ids = format ? [] : ID_KEYS.map((k) => str(o[k])).filter((v) => v && v.length <= 100);
    const v = o.video && typeof o.video === "object" && !Array.isArray(o.video) ? o.video : {};
    if (!ids.length && !format && str(v.id)) ids.push(str(v.id));
    const title = [o.title, o.name, o.caption && o.caption.text, o.full_text, o.desc, o.message && o.message.text, v.title].find((t) => typeof t === "string" && t.trim());
    const thumb =
      https(o.thumbnail_url) ||
      https(o.media_url_https) ||
      https(typeof o.cover === "string" ? o.cover : "") ||
      https(o.preferred_thumbnail && o.preferred_thumbnail.image && o.preferred_thumbnail.image.uri) ||
      https(o.image_versions2 && Array.isArray(o.image_versions2.candidates) && o.image_versions2.candidates[0] && o.image_versions2.candidates[0].url) ||
      https(o.thumbs && o.thumbs.base) ||
      https(o.artwork_url) ||
      https(v.thumbs && v.thumbs.base);
    let duration = 0;
    for (const x of [o, v]) {
      for (const [k, per] of Object.entries(DURATION_KEYS)) {
        if (!duration && positive(x[k])) duration = positive(x[k]) / per;
      }
    }
    const size = { width: positive(o.width) || positive(o.Width), height: positive(o.height) || positive(o.Height) };
    return { id: ids[0] || "", ids, title: title ? title.trim().slice(0, 300) : "", thumb, duration, ...size };
  }

  // The size a video file's address names (X's …/vid/avc1/720x1280/…), else 0×0.
  function sizeIn(url) {
    const m = /\/(\d{2,5})x(\d{2,5})\//.exec(url);
    return m ? { width: Number(m[1]), height: Number(m[2]) } : { width: 0, height: 0 };
  }

  // The streams `answer` (the address it came from) names, as JSON documents `docs`, under the
  // site `site` ({media: [RegExp]}); `page` is the page's address (a manifest held whole is named
  // under it).
  function streamsIn(docs, site, page, answer) {
    const media = (url) => site.media.some((r) => r.test(url));
    const out = [];
    const seen = new Set();
    let nodes = 0;
    // The objects around the one walked: [{id, title, thumb, duration, width, height}].
    const stack = [];
    const near = (key) => {
      for (let i = stack.length - 1; i >= 0; i--) if (stack[i][key]) return stack[i][key];
      return key === "duration" ? 0 : "";
    };
    const ids = () => [...new Set(stack.flatMap((s) => s.ids).filter((id) => id.length >= 5))].slice(-8);
    const add = (s) => {
      if (out.length >= MAX_STREAMS || seen.has(s.url)) return;
      seen.add(s.url);
      const own = stack.length ? stack[stack.length - 1] : {};
      out.push({
        url: s.url,
        kind: s.kind,
        ...(near("id") ? { video: near("id") } : {}),
        audio: Boolean(s.audio),
        ...(s.mime ? { mime: s.mime } : {}),
        ...(s.width || own.width ? { width: Math.round(s.width || own.width) } : {}),
        ...(s.height || own.height ? { height: Math.round(s.height || own.height) } : {}),
        ...(s.bitrate ? { bitrate: Math.round(s.bitrate) } : {}),
        ...(near("duration") ? { duration: near("duration") } : {}),
        ...(near("title") ? { title: near("title") } : {}),
        ...(near("thumb") ? { thumbnail: near("thumb") } : {}),
        keys: ids(),
        ...(s.manifest ? { manifest: s.manifest } : {}),
      });
    };
    // An address under `key` in object `o`: a stream or a file, when it is on the site's media
    // servers and says it plays.
    const consider = (url, key, o) => {
      if (!url || !media(url)) return;
      const path = url.split(/[?#]/)[0];
      const named = PLAY_KEYS.test(key) || (/^(url|src)$/.test(key) && o && (o.content_type || o.mime_type || o.mimeType || o.mime || o.type || o.Bitrate || o.bitrate));
      const typed = o && (o.content_type || o.mime_type || o.mimeType || o.mime || (typeof o.type === "string" && o.type.includes("/") ? o.type : ""));
      const mime = str(typed).toLowerCase().slice(0, 100);
      let kind = "";
      if (/\.m3u8$/i.test(path) || /mpegurl/.test(mime)) kind = "hls";
      else if (/\.mpd$/i.test(path) || /dash\+xml/.test(mime)) kind = "dash";
      else if (MEDIA_EXT.test(path) || named || /^(video|audio)\//.test(mime)) kind = "file";
      if (!kind || /\.(json|jpe?g|png|webp|gif|heic|avif|js|css)$/i.test(path) || /^image\//.test(mime)) return;
      const dims = sizeIn(url);
      add({
        url,
        kind,
        audio: /^audio\//.test(mime) || AUDIO_EXT.test(path) || /^audio_url$/.test(key),
        mime: kind === "file" ? mime : "",
        width: dims.width || positive(o && (o.width || o.Width)),
        height: dims.height || positive(o && (o.height || o.Height)),
        bitrate: positive(o && (o.bitrate || o.Bitrate || o.bandwidth)),
      });
    };
    const walk = (v, key, parent, depth) => {
      if (++nodes > MAX_NODES || depth > MAX_DEPTH || out.length >= MAX_STREAMS) return;
      if (typeof v === "string") {
        if (/^https?:\/\//i.test(v)) consider(web(v), key, parent);
        // A DASH manifest held whole: named under the page, its text handed over with it.
        else if (v.length <= MANIFEST_MAX && /^\s*(<\?xml[^>]*\?>\s*)?<MPD[\s>]/.test(v) && !/<ContentProtection\b/.test(v)) {
          const id = near("id") || String(out.length);
          add({ url: `${page.split("#")[0]}#ddm-dash-${encodeURIComponent(id).slice(0, 100)}`, kind: "dash", manifest: v });
        }
        return;
      }
      if (!v || typeof v !== "object") return;
      if (Array.isArray(v)) {
        // TikTok's UrlList: the same file on several servers, the first one taken.
        if (key === "UrlList" || key === "url_list") {
          const first = v.find((u) => web(u) && media(u));
          if (first) consider(first, "PlayAddr", parent);
          return;
        }
        for (const x of v) walk(x, key, parent, depth + 1);
        return;
      }
      stack.push(about(v));
      // An address's quality (Facebook's HD before its SD): the HD ones first.
      const keys = Object.keys(v).sort((a, b) => Number(HD_KEYS.test(b)) - Number(HD_KEYS.test(a)));
      for (const k of keys) {
        const x = v[k];
        if (x && typeof x === "object" && !Array.isArray(x) && (k === "PlayAddr" || k === "playAddr" || k === "DownloadAddr")) {
          // TikTok's addresses as objects: their own size, their list of servers.
          const list = Array.isArray(x.UrlList) ? x.UrlList : Array.isArray(x.url_list) ? x.url_list : [];
          const first = list.find((u) => web(u) && media(u));
          if (first) consider(first, k, { ...x, Bitrate: v.Bitrate || x.Bitrate, width: x.Width || x.width, height: x.Height || x.height });
          continue;
        }
        walk(x, k, v, depth + 1);
      }
      stack.pop();
    };
    for (const d of docs) walk(d, "", null, 0);
    // An answer that is the address of one stream ({url}: SoundCloud's), tied to what its own
    // address names (soundcloud:tracks:<id>).
    if (answer) {
      const id = (/(?:tracks[:/]|\/)(\d{5,})(?:[/?]|$)/.exec(decodeURIComponent(answer)) || [])[1];
      if (id) for (const s of out) if (!s.video) s.video = id;
    }
    return out;
  }

  globalThis.__ddmPageFind = { parseAnswer, streamsIn };
})();
