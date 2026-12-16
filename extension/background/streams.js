// Every stream of a page at once: "Download all" in the menu of the button over videos. A part of
// the background: background.js loads the parts in order, into one scope.

// ---- every stream of the page -----------------------------------------------------------------
// A page with several players (a lesson's parts, an episode and its trailer) loads a stream for
// each. The menu of the button over any of them offers them all (`video-streams` says how many
// there are as it opens), and "Download all" (`video-all`) has the app download each as a video,
// as a row picked in the menu would be: looked up (the stream's playlists as its frame read them,
// its cookies, the page as Referer), its first choice taken, its AES-128 keys handed over, no
// window. Each named after the page's title: DDM numbers a name already taken ("<title> (1)").
const ALL_MAX = 20;
// How long one stream's look-up may take before it is left (the app reads a stream itself: a
// second or two).
const ALL_LOOKUP_MS = 30000;

// The streams of tab `tabId`'s page as it is now, one per video, in the order loaded: each DASH
// manifest, each HLS playlist no other one names (tab-media.js mastersOf). Never a copy-protected
// one, nor a live one (it has no end to download).
async function pageStreams(tabId) {
  await mediaBack;
  const tab = media.get(tabId) || { items: [] };
  const list = (tab.items || []).filter((it) => isStream(it) && isHere(tab, it) && !it.drm && !it.live);
  for (const it of list.filter((x) => x.kind === "hls")) {
    const [top] = await withTimeout(streamTexts(it.url, tabId, it.frameId), 3000).catch(() => []);
    if (top && manifestProtected(top.text)) it.drm = true;
  }
  return (await mastersOf(list.filter((it) => !it.drm), tabId)).slice(0, ALL_MAX);
}

// video.js, as its menu opens: how many streams the page has ({count}); 0 where "Download all"
// can't be offered (downloads go to another DDM, or to one that doesn't look videos up).
async function videoStreams(sender) {
  const tab = sender.tab || {};
  if (tab.id === undefined || tab.id === null || (await remoteTarget()) || !(await readStatus()).videoLookup) return { count: 0 };
  return { count: (await pageStreams(tab.id)).length };
}

// The app's look-up of stream `s` of tab `tab` (the page `page`), followed until it ends: its
// token when it found the video's choices, else "".
async function lookUpStream(s, tab, page, title) {
  const ctx = { incognito: tab.incognito, storeId: tab.cookieStoreId };
  const manifests = await manifestsFor(s.url, tab.id, s.frameId, LOOKUP_TEXTS_MS);
  const asked = withSent(await videoCookies(s.url, ctx, [tab.url || page]), s.url, storeOf({ cookieStoreId: tab.cookieStoreId, incognito: tab.incognito }));
  const reply = await native({
    videoLookup: {
      page,
      src: s.url,
      ...(title ? { title } : {}),
      ...(tab.url && tab.url !== page ? { referrer: tab.url } : {}),
      ...(tab.cookieStoreId ? { storeId: tab.cookieStoreId } : {}),
    },
    cookies: asked.cookies,
    cookieJar: asked.cookieJar,
    ...headersOf(streamHeaders(asked.headers, s.url, manifests)),
    ...(manifests.length ? { manifests } : {}),
    private: Boolean(tab.incognito),
  });
  let s1 = reply.lookup && typeof reply.lookup === "object" ? reply.lookup : null;
  if (!s1 || !lookupToken(s1.token)) return "";
  const token = s1.token;
  const end = Date.now() + ALL_LOOKUP_MS;
  while (s1.state === "pending" && Date.now() < end) {
    await new Promise((wake) => setTimeout(wake, 250));
    const r = await native({ videoPoll: { token } });
    s1 = r.lookup && typeof r.lookup === "object" ? r.lookup : { state: "gone" };
  }
  if (s1.state === "ready" && Array.isArray(s1.choices) && s1.choices.length) return token;
  if (s1.state === "pending") native({ videoCancel: { token } }).catch(() => {});
  return "";
}

// "Download all": each of the page's streams downloaded by the app as a video, one after the
// other (pageStreams). {ok, sent: how many the app took}.
async function videoAll(m, page, sender) {
  const tab = sender.tab || {};
  if (tab.id === undefined || tab.id === null || (await remoteTarget()) || !(await readStatus()).videoLookup) return { ok: false, why: "gone" };
  const streams = await pageStreams(tab.id);
  if (!streams.length) return { ok: false, why: "gone" };
  const given = typeof m.title === "string" ? m.title.replace(/\s+/g, " ").trim().slice(0, 280) : "";
  const title = given || String(tab.title || "").replace(/\s+/g, " ").trim().slice(0, 280);
  let sent = 0;
  for (const s of streams) {
    const token = await lookUpStream(s, tab, page, title).catch(() => "");
    if (!token) continue;
    const keys = hlsStream(tab.id, s.url) ? await withTimeout(streamKeys(s.url, tab.id, s.frameId), 5000).catch(() => []) : [];
    const reply = await native({
      // `now`: added at once, no window (the app's Download video stays closed).
      videoPick: { token, choice: 0, now: true, ...(tab.cookieStoreId ? { storeId: tab.cookieStoreId } : {}) },
      ...(keys.length ? { streamKeys: keys } : {}),
      private: Boolean(tab.incognito),
    });
    const state = reply.lookup && typeof reply.lookup === "object" ? reply.lookup.state : "";
    if (state === "started" || state === "sent" || state === "queued") sent += 1;
  }
  return { ok: sent > 0, sent };
}
