// labserver's players lab (/players/..., crates/labserver/src/players.rs): one script per player,
// each told by its data what it plays and how, as the players of real sites do it:
// - data-mode=file: the <video>'s own file (progressive);
// - data-mode=fetch: an HLS player that fetches the master playlist, its first variant, the key
//   it names and the pieces (hls.js's way; its <video> gets a MediaSource, a blob: address, and
//   nothing is decoded: the pieces are MPEG-TS, which a MediaSource doesn't take);
// - data-mode=mse: an fMP4 (CMAF) HLS stream or a DASH manifest, its init and pieces fed to a
//   MediaSource, so the <video> really plays (hls.js and dash.js with fMP4);
// - data-mode=native: the browser plays the HLS stream itself (<video src=playlist>), where it
//   can (Chrome, Safari), else as data-mode=fetch does (Firefox);
// - data-mode=live: data-mode=fetch on a live playlist, asked again as a live player does.
// data-video: the <video>'s id (else #player); data-root: the id of the element whose open
// shadow root holds it; data-swap: another stream played in its place once this one is done;
// data-worker: the page's service worker, which then carries the player's requests.
// <body data-stream> is "done" when every player is (or "error", data-stream-error saying why).
"use strict";
(() => {
  const script = document.currentScript;
  const d = script.dataset;
  const players = document.querySelectorAll("script[data-mode]").length;
  const root = d.root ? document.getElementById(d.root) : null;
  const scope = root ? root.shadowRoot || root.attachShadow({ mode: "open" }) : document;
  let video = scope.getElementById ? scope.getElementById(d.video || "player") : null;
  if (!video && root) {
    video = document.createElement("video");
    video.id = d.video || "player";
    video.width = 640;
    video.height = 360;
    video.controls = true;
    scope.append(video);
  }
  const lines = (s) => s.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  const ok = async (url, init) => {
    const r = await fetch(url, init);
    if (!r.ok) throw new Error(`${url}: ${r.status}`);
    return r;
  };
  const text = async (url) => (await ok(url)).text();
  const bytes = async (url) => (await ok(url)).arrayBuffer();
  const attrs = (s) => Object.fromEntries([...s.matchAll(/([A-Z0-9-]+)=("[^"]*"|[^,]*)/g)].map(([, k, v]) => [k, v.replace(/^"|"$/g, "")]));

  // A master playlist's first variant (or the playlist itself when it is a media one): its
  // pieces' addresses, its key's and its init's.
  async function playlist(src) {
    let at = new URL(src, document.baseURI);
    let l = lines(await text(at));
    const inf = l.findIndex((x) => x.startsWith("#EXT-X-STREAM-INF"));
    if (inf >= 0) {
      at = new URL(l[inf + 1], at);
      l = lines(await text(at));
    }
    const key = l.find((x) => x.startsWith("#EXT-X-KEY:"));
    const map = l.find((x) => x.startsWith("#EXT-X-MAP:"));
    return {
      at,
      lines: l,
      key: key && attrs(key.slice(11)).URI ? new URL(attrs(key.slice(11)).URI, at) : null,
      init: map ? new URL(attrs(map.slice(11)).URI, at) : null,
      pieces: l.filter((x) => !x.startsWith("#")).map((x) => new URL(x, at)),
      live: !l.includes("#EXT-X-ENDLIST"),
    };
  }

  // hls.js's way with MPEG-TS: the key (with the page's cookies), then each piece.
  async function fetchHls(src, live) {
    if (video && window.MediaSource) video.src = URL.createObjectURL(new MediaSource());
    const p = await playlist(src);
    if (p.key) await (await ok(p.key, { credentials: "include" })).arrayBuffer();
    for (const piece of p.pieces.slice(0, 3)) await bytes(piece);
    if (live || p.live) {
      // A live player asks again for what came since.
      await new Promise((r) => setTimeout(r, 1500));
      await playlist(src);
    }
  }

  // An fMP4 stream fed to a MediaSource: it plays.
  async function mse(init, pieces) {
    const ms = new MediaSource();
    video.src = URL.createObjectURL(ms);
    await new Promise((r) => ms.addEventListener("sourceopen", r, { once: true }));
    const sb = ms.addSourceBuffer('video/mp4; codecs="avc1.42c00b,mp4a.40.2"');
    const append = (b) => new Promise((r, j) => {
      sb.addEventListener("updateend", r, { once: true });
      sb.addEventListener("error", () => j(new Error("the MediaSource refused a piece")), { once: true });
      sb.appendBuffer(b);
    });
    await append(await bytes(init));
    for (const piece of pieces) await append(await bytes(piece));
    ms.endOfStream();
  }

  async function dash(src) {
    const at = new URL(src, document.baseURI);
    const doc = new DOMParser().parseFromString(await text(at), "application/xml");
    const tpl = doc.getElementsByTagName("SegmentTemplate")[0];
    const id = doc.getElementsByTagName("Representation")[0].getAttribute("id");
    const fill = (s, n) => s.replace("$RepresentationID$", id).replace("$Number$", String(n));
    const start = Number(tpl.getAttribute("startNumber") || 1);
    const count = Number(d.pieces || 4);
    const pieces = [...Array(count).keys()].map((i) => new URL(fill(tpl.getAttribute("media"), start + i), at));
    await mse(new URL(fill(tpl.getAttribute("initialization"), 0), at), pieces);
  }

  async function play(src, mode) {
    if (mode === "file") {
      video.src = src;
      await new Promise((r, j) => {
        video.addEventListener("loadedmetadata", r, { once: true });
        video.addEventListener("error", () => j(new Error("the file didn't load")), { once: true });
      });
    } else if (mode === "native" && video.canPlayType("application/vnd.apple.mpegurl")) {
      video.src = src;
      await new Promise((r, j) => {
        video.addEventListener("loadedmetadata", r, { once: true });
        video.addEventListener("error", () => j(new Error("the browser's player refused the stream")), { once: true });
      });
    } else if (mode === "mse") {
      if (/\.mpd(\?|$)/.test(src) || d.kind === "dash") return dash(src);
      const p = await playlist(src);
      await mse(p.init, p.pieces);
    } else {
      await fetchHls(src, mode === "live");
    }
  }

  async function worker() {
    if (!d.worker) return;
    await navigator.serviceWorker.register(d.worker, { scope: "/players/" });
    if (!navigator.serviceWorker.controller) {
      await new Promise((r) => navigator.serviceWorker.addEventListener("controllerchange", r, { once: true }));
    }
    document.body.dataset.worker = "on";
  }

  const done = () => {
    const n = Number(document.body.dataset.streamsDone || 0) + 1;
    document.body.dataset.streamsDone = String(n);
    if (n >= players && document.body.dataset.stream !== "error") document.body.dataset.stream = "done";
  };
  worker()
    .then(() => play(d.src, d.mode))
    .then(async () => {
      if (!d.swap) return;
      // The page swaps the source once it played a moment: the new stream is the one to take.
      await new Promise((r) => setTimeout(r, 500));
      video.removeAttribute("src");
      video.load();
      await play(d.swap, d.swapMode || d.mode);
      document.body.dataset.swapped = "yes";
    })
    .then(done, (e) => {
      document.body.dataset.stream = "error";
      document.body.dataset.streamError = String((e && e.message) || e);
    });
})();
