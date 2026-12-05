// labserver's pages for what a browser's extension must catch (/catch/...): a page whose player's
// requests go through its service worker (data-worker: the worker, data-stream: its manifest;
// <body data-worker> is "on" once it controls the page), and a button that starts a download by
// script, no link naming it (data-file).
"use strict";
(() => {
  const script = document.currentScript;
  const { worker, stream, file } = script.dataset;
  if (file) {
    document.getElementById("get").addEventListener("click", () => {
      location.href = file;
    });
  }
  if (worker) {
    (async () => {
      await navigator.serviceWorker.register(worker, { scope: "/catch/" });
      if (!navigator.serviceWorker.controller) {
        await new Promise((r) => navigator.serviceWorker.addEventListener("controllerchange", r, { once: true }));
      }
      document.body.dataset.worker = "on";
      const s = document.createElement("script");
      s.src = "/assets/stream.js";
      Object.assign(s.dataset, { manifest: stream, kind: "hls", player: "player" });
      document.body.append(s);
    })().catch((e) => {
      document.body.dataset.stream = "error";
      document.body.dataset.streamError = String(e && e.message);
    });
  }
})();
