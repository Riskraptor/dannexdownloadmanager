// Dannex Download Manager: what a site's own API answers name for its videos, taken from the
// answers pagedata/hook.js reads in the page (a content script in the extension's world, at the
// page's start, in every frame; registered with the hook, on the sites the app lists only:
// background/page-data.js).
//
// The site's patterns (the app's, kept with its rules) go to the hook as the page starts; each
// answer it passes on is checked against them again here (the page could say anything on that
// event), read as JSON (pagedata/find.js: the addresses on the site's own media servers, the
// manifests held whole), and what names a video goes to the background, a moment's worth at a
// time. The background keeps it with the tab, in memory, until a click hands it to the app.
(() => {
  if (globalThis.__ddmPageRead) return;
  globalThis.__ddmPageRead = true;
  const ext = globalThis.browser ?? globalThis.chrome;
  const find = globalThis.__ddmPageFind;
  if (!ext || !ext.storage || !find) return;
  const TEXT_MAX = 2 << 20;
  const SEND_MS = 300;
  const host = location.hostname.toLowerCase();
  // {answers: [RegExp], media: [RegExp]} of this page's site, once read.
  let site = null;
  let queue = [];
  let timer = 0;

  const sayRules = () => {
    if (site) dispatchEvent(new CustomEvent("ddm-page-data-rules", { detail: JSON.stringify(site.answers.map((r) => r.source)) }));
  };
  addEventListener("ddm-page-data-hello", sayRules);
  ext.storage.local
    .get({ rules: null })
    .then(({ rules }) => {
      const list = rules && Array.isArray(rules.pageData) ? rules.pageData : [];
      const s = list.find((x) => x && Array.isArray(x.hosts) && x.hosts.some((h) => host === h || host.endsWith(`.${h}`)));
      if (!s) return;
      site = { answers: s.answers.map((p) => new RegExp(p)), media: s.media.map((p) => new RegExp(p)) };
      sayRules();
    })
    .catch(() => {});

  const send = () => {
    timer = 0;
    const streams = queue;
    queue = [];
    if (streams.length) Promise.resolve(ext.runtime.sendMessage({ type: "page-streams", streams })).catch(() => {});
  };

  addEventListener("ddm-page-data", (e) => {
    if (!site || typeof e.detail !== "string" || e.detail.length > TEXT_MAX * 2) return;
    let d;
    try {
      d = JSON.parse(e.detail);
    } catch {
      return;
    }
    if (!d || typeof d.url !== "string" || typeof d.text !== "string" || d.text.length > TEXT_MAX) return;
    if (!site.answers.some((r) => r.test(d.url))) return;
    const found = find.streamsIn(find.parseAnswer(d.text), site, location.href, d.url);
    if (!found.length) return;
    queue.push(...found);
    if (!timer) timer = setTimeout(send, SEND_MS);
  });
})();
