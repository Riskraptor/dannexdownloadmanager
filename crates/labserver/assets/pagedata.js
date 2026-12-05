// labserver's social post (/page-data/post): its player plays from a blob: (a MediaSource with
// nothing in it yet, as a site's player is before its first piece), and it asks the site's API
// for the post (fetch, POST, as Facebook's GraphQL is asked) and for the feed's next post
// (XMLHttpRequest, its answer read as JSON). It reads each answer whole and checks it is the one
// served. <body data-pagedata> is "done" once both were read as served (the extension's reading
// must leave them so), else "error", with the reason in data-pagedata-error.
"use strict";
(() => {
  const script = document.currentScript;
  const { id, api, feed } = script.dataset;
  const video = document.getElementById("player");
  video.src = URL.createObjectURL(new MediaSource());
  const post = fetch(`${api}?id=${id}`, {
    method: "POST",
    headers: { "content-type": "application/x-www-form-urlencoded" },
    body: `doc_id=42&variables=${encodeURIComponent(JSON.stringify({ id }))}`,
  })
    .then((r) => r.text())
    .then((t) => {
      if (!t.startsWith("for (;;);")) throw new Error("the post's answer lost its guard");
      const j = JSON.parse(t.slice(9));
      if (!j.data || !j.data.video || j.data.video.id !== id) throw new Error("the post's answer was changed");
    });
  const next = new Promise((resolve, reject) => {
    const x = new XMLHttpRequest();
    x.open("GET", `${feed}?after=${id}`);
    x.responseType = "json";
    x.addEventListener("load", () => (x.response && x.response.data && Array.isArray(x.response.data.feed) ? resolve() : reject(new Error("the feed's answer was changed"))));
    x.addEventListener("error", () => reject(new Error("the feed's answer failed")));
    x.send();
  });
  Promise.all([post, next]).then(
    () => {
      document.body.dataset.pagedata = "done";
    },
    (e) => {
      document.body.dataset.pagedata = "error";
      document.body.dataset.pagedataError = String(e && e.message);
    },
  );
})();
