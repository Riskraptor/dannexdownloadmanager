// Dannex Download Manager's remote page as an installed app: its files kept on the phone, so
// the app (and a link shared to it) opens while the computer can't be reached; the page then
// keeps the link and sends it once DDM answers (js/share.js). Nothing else is kept: the list,
// the API and the files DDM sends always come from DDM.
'use strict';

const CACHE = 'ddm-page-v1';
const PAGE = ['./', 'app.css', 'js/core.js', 'js/pair.js', 'js/list.js', 'js/add.js', 'js/share.js', 'js/sent.js', 'js/install.js', 'js/main.js', 'icon-192.png', 'manifest.webmanifest'];

self.addEventListener('install', (ev) => {
  ev.waitUntil(caches.open(CACHE).then((c) => c.addAll(PAGE)).then(() => self.skipWaiting()));
});

self.addEventListener('activate', (ev) => {
  ev.waitUntil(caches.keys()
    .then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
    .then(() => self.clients.claim()));
});

self.addEventListener('fetch', (ev) => {
  const req = ev.request;
  const url = new URL(req.url);
  if (req.method !== 'GET' || url.origin !== self.location.origin) return;
  if (url.pathname.startsWith('/api/') || url.pathname.startsWith('/get/') || url.pathname === '/ca.crt') return;
  // DDM's own copy first (always the current one); the kept one when DDM can't be reached. A
  // shared link's page (/share?...) is the page itself.
  const key = url.pathname === '/share' ? './' : req;
  ev.respondWith(fetch(req).then((res) => {
    if (res.ok && url.pathname !== '/share') {
      const copy = res.clone();
      caches.open(CACHE).then((c) => c.put(req, copy)).catch(() => {});
    }
    return res;
  }).catch(() => caches.match(key, { ignoreSearch: true }).then((hit) => hit || caches.match('./'))));
});
