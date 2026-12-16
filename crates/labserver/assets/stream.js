// labserver's adaptive-stream "player" (/page?hls=1, ?dash=1, ?drm=1; one script per stream):
// fetches the manifest given in its data-manifest, the first video variant's and the audio's
// playlists and every segment, as a real player would, so a browser extension watching the
// network sees them. It decodes nothing; its <video> (data-player, else #player) gets a
// MediaSource (a blob: address) like a real player's. When every player on the page is done,
// <body data-stream> is "done" (or "error", with the reason in data-stream-error). data-buffer=N:
// only each playlist's first N segments, as a player buffers ahead (/tube's pages). data-auth=T:
// its requests to the page's own host carry `Authorization: Bearer T` (a site's token). A media
// playlist's AES-128 key is asked for once, by XMLHttpRequest, as hls.js asks;
// data-player-header=V: with `X-Tube-Player: V` (a header a music site's player adds to its key
// requests alone); data-key-at=ADDRESS: at that address instead of the playlist's (a player
// that asks each song's key at its own address). In an
// inline frame (srcdoc), addresses are its page's (document.baseURI). data-before=PLAYLIST: an
// advert's short stream (a media playlist) and its pieces fetched first, as a pre-roll plays.
"use strict";
(() => {
  const script = document.currentScript;
  const manifest = new URL(script.dataset.manifest, document.baseURI);
  const video = document.getElementById(script.dataset.player || "player");
  const players = document.querySelectorAll("script[data-manifest]").length;
  const buffer = Number(script.dataset.buffer) > 0 ? Number(script.dataset.buffer) : Infinity;
  const auth = script.dataset.auth || "";
  const playerHeader = script.dataset.playerHeader || "";
  const keyAt = script.dataset.keyAt ? new URL(script.dataset.keyAt, document.baseURI) : null;

  // The headers its requests to the page's own host carry.
  const ownHeaders = (url) => {
    const h = {};
    if (new URL(url, document.baseURI).origin !== new URL(document.baseURI).origin) return h;
    if (auth) h.Authorization = `Bearer ${auth}`;
    return h;
  };
  const fetchOk = async (url) => {
    const r = await fetch(url, { headers: ownHeaders(url) });
    if (!r.ok) throw new Error(`${url}: ${r.status}`);
    return r;
  };
  // A key, as hls.js asks for it: XMLHttpRequest, an ArrayBuffer. It decodes nothing, so a
  // refused key stops nothing (the lab's refused keys: nokey.bin, key_refuse).
  const keysAsked = new Set();
  const key = (url) =>
    new Promise((done) => {
      if (keysAsked.has(url.href)) return done();
      keysAsked.add(url.href);
      const x = new XMLHttpRequest();
      x.open("GET", url.href);
      x.responseType = "arraybuffer";
      for (const [k, v] of Object.entries(ownHeaders(url))) x.setRequestHeader(k, v);
      if (playerHeader) x.setRequestHeader("X-Tube-Player", playerHeader);
      x.onloadend = () => done();
      x.send();
    });
  const text = async (url) => (await fetchOk(url)).text();
  const bytes = async (url) => (await fetchOk(url)).arrayBuffer();
  const lines = (s) => s.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);

  async function hls(master) {
    const l = lines(await text(master));
    const variant = l.find((_, i) => i > 0 && l[i - 1].startsWith("#EXT-X-STREAM-INF"));
    const audio = /URI="([^"]+)"/.exec(l.find((x) => x.startsWith("#EXT-X-MEDIA:TYPE=AUDIO")) || "");
    for (const p of [variant, audio && audio[1]].filter(Boolean)) {
      const playlist = new URL(p, master);
      const pl = lines(await text(playlist));
      const k = /^#EXT-X-KEY:.*METHOD=AES-128.*URI="([^"]+)"/.exec(pl.find((x) => x.startsWith("#EXT-X-KEY")) || "");
      if (k) await key(keyAt || new URL(k[1], playlist));
      for (const seg of pl.filter((x) => !x.startsWith("#")).slice(0, buffer)) {
        await bytes(new URL(seg, playlist));
      }
    }
  }

  // Seconds of an ISO 8601 duration such as PT12S or PT1M30.5S.
  const seconds = (d) => {
    const m = /PT(?:(\d+)H)?(?:(\d+)M)?(?:([\d.]+)S)?/.exec(d || "") || [];
    return (+m[1] || 0) * 3600 + (+m[2] || 0) * 60 + (+m[3] || 0);
  };

  async function dash(mpd) {
    const doc = new DOMParser().parseFromString(await text(mpd), "application/xml");
    const total = seconds(doc.documentElement.getAttribute("mediaPresentationDuration"));
    for (const set of doc.getElementsByTagName("AdaptationSet")) {
      const tpl = set.getElementsByTagName("SegmentTemplate")[0];
      const rep = set.getElementsByTagName("Representation")[0];
      if (!tpl || !rep) continue;
      const fill = (s, n) => s.replace("$RepresentationID$", rep.getAttribute("id")).replace("$Number$", n);
      const start = +(tpl.getAttribute("startNumber") || 1);
      const each = +tpl.getAttribute("duration") / +(tpl.getAttribute("timescale") || 1);
      await bytes(new URL(fill(tpl.getAttribute("initialization")), mpd));
      for (let n = start; n < start + Math.ceil(total / each); n++) {
        await bytes(new URL(fill(tpl.getAttribute("media"), n), mpd));
      }
    }
  }

  if (video && window.MediaSource) {
    try {
      video.src = URL.createObjectURL(new MediaSource());
    } catch {}
  }
  // HLS or DASH: data-kind, else the address's ending (#171's have none).
  const kind = script.dataset.kind || (manifest.pathname.endsWith(".mpd") ? "dash" : "hls");
  const run = kind === "dash" ? dash : hls;
  // A player's other text first (data-decoy): no manifest, never to be listed.
  const decoy = script.dataset.decoy ? fetch(new URL(script.dataset.decoy, document.baseURI)).then((r) => r.text()) : Promise.resolve();
  const advert = async () => {
    if (!script.dataset.before) return;
    const playlist = new URL(script.dataset.before, document.baseURI);
    for (const seg of lines(await text(playlist)).filter((x) => !x.startsWith("#"))) await bytes(new URL(seg, playlist));
  };
  decoy
    .then(advert)
    .then(() => run(manifest))
    .then(
      () => {
        const done = Number(document.body.dataset.streamsDone || 0) + 1;
        document.body.dataset.streamsDone = String(done);
        if (done >= players && document.body.dataset.stream !== "error") document.body.dataset.stream = "done";
      },
      (e) => {
        document.body.dataset.stream = "error";
        document.body.dataset.streamError = String(e && e.message);
      },
    );
})();
