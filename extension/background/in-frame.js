// A stream's manifest and playlists as the player's own frame reads them. A part of the
// background: background.js loads the parts in order, into one scope.
//
// A player's frame asks for its playlists with its page's origin and cookies, and the browser
// keeps what it got in its cache. A server may answer a playlist only once (an address signed for
// one request), only that page's requests, or only from its own network: asked again from here,
// it refuses. So each is read in the frame that loaded it, the browser's cache first (what the
// player just got, as it got it), and from here only when the frame can't (no script of ours
// there, the frame gone). The texts serve the button's qualities, length and keys, and go to the
// app with the stream (`manifests`: the app reads them rather than ask their server again).
// Kept FRAME_TEXTS_MS per stream: the look-up ahead, the menu and the click read once (a read
// that got nothing isn't kept).

const FRAME_TEXTS_MS = 60000;
// What one hand-over carries at most (a native message is 1 MB): the master and its variants'
// playlists, the first of them, up to this many characters in all.
const FRAME_TEXTS_MAX = 400 * 1024;
const frameTextsKept = new Map(); // stream address -> {at, texts: Promise<[{url, at, text}]>}

// Run in the player's frame (or here): each address's text as the page gets it, the cache first,
// [{url, at: where it ended up, text}] of those that answered. A text over `max` characters is
// left out, or with `head`, its first `max` read (the rest never fetched). `extra`: by address,
// the headers the page's own request for it carried ([name, value]: sent.js pageHeaders), asked
// with them first (a server that answers its player's requests alone).
async function pageTexts(urls, max, head, extra) {
  // With the page's cookies; a server that lets any origin read it ("*") refuses a read with
  // cookies, as it would the player's: read without them then, as most players read (hls.js).
  const plain = (url, headers) =>
    fetch(url, { credentials: "include", cache: "force-cache", headers }).catch(() => fetch(url, { credentials: "same-origin", cache: "force-cache", headers }));
  const get = async (url) => {
    const headers = (extra && extra[url]) || [];
    if (!headers.length) return plain(url, []);
    // Its server refusing them (its answer to the browser's question first), without.
    const r = await plain(url, headers).catch(() => null);
    return r && r.ok ? r : plain(url, []).catch((e) => r || Promise.reject(e));
  };
  const one = async (url) => {
    let reader = null;
    try {
      const r = await get(url);
      if (!r.ok) return null;
      if (!head && Number(r.headers.get("content-length")) > max) return null;
      let text = "";
      if (r.body && r.body.getReader) {
        reader = r.body.getReader();
        const dec = new TextDecoder();
        for (;;) {
          const { done, value } = await reader.read();
          if (done) break;
          text += dec.decode(value, { stream: true });
          if (head ? text.length >= max : text.length > max) {
            if (!head) return null;
            break;
          }
        }
      } else {
        text = await r.text();
        if (text.length > max && !head) return null;
      }
      return { url, at: r.url || url, text: text.slice(0, max) };
    } catch {
      return null;
    } finally {
      if (reader) reader.cancel().catch(() => {});
    }
  };
  return (await Promise.all(urls.map(one))).filter(Boolean);
}

// The texts at `urls` as frame `frameId` of tab `tabId` reads them; those it couldn't, from here.
// `ms`: how long each side may take; `max`, `head`: as pageTexts; `src`: the stream they are of
// (its player's request's headers repeated at its origin: sent.js pageHeaders).
async function frameRead(urls, tabId, frameId, { ms = 3000, max = MANIFEST_MAX, head = false, src = "" } = {}) {
  const wanted = urls.filter((u, i) => /^https?:/i.test(u || "") && urls.indexOf(u) === i);
  if (!wanted.length) return [];
  const extra = pageHeadersOf(wanted, src);
  let got = [];
  if (tabId >= 0 && ext.scripting && ext.scripting.executeScript) {
    try {
      const [res] = await withTimeout(ext.scripting.executeScript({ target: { tabId, frameIds: [frameId || 0] }, func: pageTexts, args: [wanted, max, head, extra] }), ms);
      got = (res && Array.isArray(res.result) && res.result) || [];
    } catch {
      got = [];
    }
  }
  got = got.filter((g) => g && wanted.includes(g.url) && typeof g.text === "string" && typeof g.at === "string");
  const missing = wanted.filter((u) => !got.some((g) => g.url === u));
  if (missing.length) got.push(...(await withTimeout(pageTexts(missing, max, head, extra), ms).catch(() => [])));
  return got;
}

// Is `src` a stream (HLS, DASH): its address says so, or tab `tabId` loaded it as one. A plain
// file is never read whole.
function streamLike(tabId, src) {
  if (!/^https?:/i.test(src || "")) return false;
  if (/\.(m3u8|mpd)(?:[?#]|$)/i.test(src)) return true;
  const tab = media.get(tabId);
  return Boolean(tab && tab.items.some((it) => it.url === src && isStream(it)));
}

// Stream `src`'s texts as its frame reads them: its manifest and, an HLS master playlist's, its
// first STREAM_VARIANTS variants' and renditions' playlists. [] when it isn't one (or refused).
function streamTexts(src, tabId, frameId) {
  if (!streamLike(tabId, src)) return Promise.resolve([]);
  const kept = frameTextsKept.get(src);
  if (kept && Date.now() - kept.at < FRAME_TEXTS_MS) return kept.texts;
  const texts = (async () => {
    const [top] = await frameRead([src], tabId, frameId, { src });
    if (!top || !manifestKind(top.text)) return [];
    const out = [top];
    if (manifestKind(top.text) === "hls") {
      const lists = hlsNames(top.text, top.at).lists.slice(0, STREAM_VARIANTS);
      for (const l of await frameRead(lists, tabId, frameId, { src })) if (manifestKind(l.text) === "hls") out.push(l);
    }
    return out;
  })().catch(() => []);
  frameTextsKept.delete(src);
  const entry = { at: Date.now(), texts };
  frameTextsKept.set(src, entry);
  // Nothing read (the frame too slow, or gone): not kept, the next question reads again.
  texts.then((t) => {
    if (!t.length && frameTextsKept.get(src) === entry) frameTextsKept.delete(src);
  });
  forget(frameTextsKept, FRAME_TEXTS_MS);
  for (const k of frameTextsKept.keys()) {
    if (frameTextsKept.size <= 30) break;
    frameTextsKept.delete(k);
  }
  return texts;
}

// The texts as the app takes them (`mdm_ipc::StreamManifest`), up to FRAME_TEXTS_MAX in all: never
// a copy-protected stream's (DDM downloads none).
function manifestsOf(texts) {
  const out = [];
  let size = 0;
  for (const t of texts || []) {
    if (manifestProtected(t.text)) return [];
    if (size + t.text.length > FRAME_TEXTS_MAX) break;
    size += t.text.length;
    out.push({ url: t.url, ...(t.at && t.at !== t.url ? { base: t.at } : {}), text: t.text });
  }
  return out;
}

// Stream `src`'s texts for a hand-over, read in the frame of tab `tabId` that loaded it (else
// `frameId`'s), waited for `ms` at most ([] past that: the app reads the stream itself).
async function manifestsFor(src, tabId, frameId, ms) {
  if (!src || !(tabId >= 0)) return [];
  // A player's own address that may be its playlist (the browser's own HLS player): read first,
  // so its texts and its keys go with it.
  await withTimeout(playedStream(tabId, frameId, src), ms).catch(() => false);
  const item = ((media.get(tabId) || { items: [] }).items || []).find((it) => it.url === src);
  return manifestsOf(await withTimeout(streamTexts(src, tabId, item ? item.frameId : frameId), ms).catch(() => []));
}
