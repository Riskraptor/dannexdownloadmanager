// Dannex Download Manager: a stream's AES-128 keys, as its page gets them. A part of the
// background: background.js loads the parts in order, into one scope.

// An HLS stream locked with AES-128 (a plain key, not DRM) has its key on a server that may answer
// only the page's own requests: behind the site's session, its bot check's cookie, a header its
// player's script adds, a key address signed for a moment, or one that answers once. A player may
// even ask for its key at another address than its playlist names (Boomplay's: its playlist names
// one address for every song, its player asks another, for each song's own key). The keys are
// taken as the player got them (keys.js kept its answers), else asked for in the player's own
// frame, as its player asks for them (the page's origin, its cookies, the headers its player's
// requests carried, the browser's cache), and each is told by the stream's first piece it
// decrypts (`pageKeyCheck`): a key that doesn't is never handed over. They go to the app with the
// stream (`streamKeys`), each with the playlist it locks, and the app then needs to ask no key
// server. Bounded: the master playlist's first STREAM_VARIANTS variants and renditions,
// STREAM_KEYS keys, KEYS_TRIED keys tried on a piece of at most KEY_PIECE_MAX bytes.
const STREAM_VARIANTS = 6;
const STREAM_KEYS = 8;
const KEYS_TRIED = 32;
const KEY_PIECE_MAX = 16 << 20;
const streamKeysKept = new Map(); // stream address -> {at, urls, probes}
const KEYS_KEPT_MS = 60000;

// Is `src` an HLS stream: its address says so, or the tab loaded it as one (a playlist served
// without .m3u8). A file or a DASH manifest is never read for keys.
function hlsStream(tabId, src) {
  if (!/^https?:/i.test(src || "")) return false;
  if (/\.m3u8(?:[?#]|$)/i.test(src)) return true;
  const tab = media.get(tabId);
  return Boolean(tab && tab.items.some((it) => it.url === src && it.kind === "hls"));
}

// The text of the playlist at `url` and where it ended up (its keys and variants are relative to
// that), or null.
async function playlistAt(url) {
  try {
    const r = await withTimeout(fetch(url, { credentials: "include" }), 3000);
    if (!r.ok || Number(r.headers.get("content-length")) > MANIFEST_MAX) return null;
    const text = await withTimeout(r.text(), 3000);
    return text.length > MANIFEST_MAX || manifestKind(text) !== "hls" ? null : { url, text, at: r.url || url };
  } catch {
    return null;
  }
}

// HLS stream `src`'s playlists read from here (no tab to read them in): the master and its first
// STREAM_VARIANTS variants' and renditions'.
async function playlistsAt(src) {
  const top = /^https?:/i.test(src || "") ? await playlistAt(src) : null;
  if (!top) return [];
  const lists = await Promise.all(hlsNames(top.text, top.at).lists.slice(0, STREAM_VARIANTS).map(playlistAt));
  return [top, ...lists.filter(Boolean)];
}

// What an HLS playlist's text names: its AES-128 keys' addresses (`keys`) and, a master
// playlist's, its variants' and renditions' (`lists`), each resolved against `base`.
function hlsNames(text, base) {
  const keys = [];
  const lists = [];
  const resolve = (u) => {
    try {
      const a = new URL(u, base);
      return /^https?:$/.test(a.protocol) ? a.href : "";
    } catch {
      return "";
    }
  };
  const lines = String(text).split(/\r?\n/).map((l) => l.trim());
  lines.forEach((l, i) => {
    const key = /^#EXT-X-(?:SESSION-)?KEY:(.*)$/.exec(l);
    if (key) {
      const a = hlsAttrs(key[1]);
      if ((a.METHOD || "").toUpperCase() === "AES-128" && !drmKey(a) && a.URI) keys.push(resolve(a.URI));
      return;
    }
    if (l.startsWith("#EXT-X-MEDIA:")) {
      const a = hlsAttrs(l.slice(13));
      if (a.URI) lists.push(resolve(a.URI));
      return;
    }
    if (l.startsWith("#EXT-X-STREAM-INF:")) {
      const next = lines.slice(i + 1).find((x) => x && !x.startsWith("#"));
      if (next) lists.push(resolve(next));
    }
  });
  const unique = (list) => list.filter((u, k) => u && list.indexOf(u) === k);
  return { keys: unique(keys), lists: unique(lists) };
}

// What a media playlist's text (at `base`, asked as `list`) says of each AES-128 key it names: its
// address (`uri`), the first piece it locks (`seg`) and that piece's IV (`iv`, hex: the IV the
// playlist gives, else the piece's sequence number), with `list`. None for a piece given as a part
// of a file (EXT-X-BYTERANGE: the file isn't the piece).
function hlsKeyProbes(text, base, list) {
  const resolve = (u) => {
    try {
      const a = new URL(u, base);
      return /^https?:$/.test(a.protocol) ? a.href : "";
    } catch {
      return "";
    }
  };
  const out = [];
  let seq = 0;
  let key = null;
  let ranged = false;
  for (const l of String(text).split(/\r?\n/).map((x) => x.trim())) {
    const m = /^#EXT-X-MEDIA-SEQUENCE:(\d+)/.exec(l);
    if (m) seq = Number(m[1]);
    const k = /^#EXT-X-KEY:(.*)$/.exec(l);
    if (k) {
      const a = hlsAttrs(k[1]);
      const iv = /^0x[0-9a-f]{32}$/i.test(a.IV || "") ? a.IV.slice(2).toLowerCase() : "";
      key = (a.METHOD || "").toUpperCase() === "AES-128" && !drmKey(a) && a.URI ? { uri: resolve(a.URI), iv } : null;
    }
    if (l.startsWith("#EXT-X-BYTERANGE")) ranged = true;
    if (!l || l.startsWith("#")) continue;
    if (key && key.uri && !ranged && !out.some((p) => p.uri === key.uri)) {
      const seg = resolve(l);
      if (seg) out.push({ uri: key.uri, list, seg, iv: key.iv || seq.toString(16).padStart(32, "0") });
    }
    ranged = false;
    seq += 1;
  }
  return out;
}

// The AES-128 keys' addresses of stream `src` (an HLS playlist, master or media), and a piece each
// locks (`probes`: hlsKeyProbes of each media playlist), kept a minute (the button's look-up ahead
// and its click ask the same). No addresses when it names none, or isn't HLS. Its playlists as
// frame `frameId` of tab `tabId` read them (in-frame.js streamTexts), with no tab as read from
// here.
async function streamKeyFacts(src, tabId, frameId) {
  const kept = streamKeysKept.get(src);
  if (kept && Date.now() - kept.at < KEYS_KEPT_MS) return kept;
  let urls = [];
  const probes = [];
  const texts = tabId >= 0 ? await streamTexts(src, tabId, frameId) : await playlistsAt(src);
  for (const t of texts) {
    if (manifestKind(t.text) !== "hls") continue;
    urls.push(...hlsNames(t.text, t.at).keys);
    probes.push(...hlsKeyProbes(t.text, t.at, t.url));
  }
  urls = urls.filter((u, k) => urls.indexOf(u) === k).slice(0, STREAM_KEYS);
  const facts = { at: Date.now(), urls, probes: probes.slice(0, STREAM_KEYS) };
  // Its playlists unread (the frame too slow): the next question reads them again.
  if (!texts.length) return facts;
  streamKeysKept.set(src, facts);
  for (const k of streamKeysKept.keys()) {
    if (streamKeysKept.size <= 50) break;
    streamKeysKept.delete(k);
  }
  return facts;
}

// The AES-128 keys' addresses of stream `src` (streamKeyFacts).
async function streamKeyUrls(src, tabId, frameId) {
  return (await streamKeyFacts(src, tabId, frameId)).urls;
}

// Run in the page's own world: the keys its player got itself, as keys.js kept them (16 bytes in
// hex): those from `urls` ({url, key}: `exact`) and every one, newest first (`recent`: a player
// that asks for its key at another address); none where keys.js isn't (a page extensions may
// not read).
function keptKeys(urls) {
  const kept = globalThis[Symbol.for("ddm.keys")];
  try {
    if (!kept || typeof kept.asked !== "function") return { exact: [], recent: [] };
    return { exact: kept.asked(urls), recent: typeof kept.recent === "function" ? kept.recent().map((k) => k && k.key) : [] };
  } catch {
    return { exact: [], recent: [] };
  }
}

// Run in the player's frame: each key at `urls` asked for as the page asks (its origin, its
// cookies, the browser's cache first, and `extra`: by address, the headers its player's own request
// for it carried, sent.js pageHeaders), [{url, key}] of those that came as 16 bytes (hex).
async function pageKeys(urls, extra) {
  const hex = (b) => [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
  // Without the cookies where its server lets any origin read it ("*": with them, refused).
  const plain = (url, headers) =>
    fetch(url, { credentials: "include", cache: "force-cache", headers }).catch(() => fetch(url, { credentials: "same-origin", cache: "force-cache", headers }));
  const one = async (url) => {
    try {
      const headers = (extra && extra[url]) || [];
      let r = headers.length ? await plain(url, headers).catch(() => null) : null;
      if (!r || !r.ok) r = await plain(url, []);
      if (!r.ok) return null;
      const b = new Uint8Array(await r.arrayBuffer());
      return b.length === 16 ? { url, key: hex(b) } : null;
    } catch {
      return null;
    }
  };
  return (await Promise.all(urls.map(one))).filter(Boolean);
}

// Run in the player's frame (or here): for each of `probes` (hlsKeyProbes), its piece read as the
// page reads it (the browser's cache first: the player just had it) and the first of `keys` (hex)
// that decrypts it into media, [{uri, list, read, key}] in `probes`' order (`read` false: the piece
// couldn't be read, nothing told; `key` "": none of them decrypts it). Media: MPEG-TS packets, an
// MP4's boxes, an ID3 tag, an AAC or MP3 frame, a picture's or another container's header (a
// piece served as a picture), each behind a valid padding: a wrong key passes about once in
// millions.
async function pageKeyCheck(probes, keys, max) {
  const bytes = (h) => new Uint8Array(h.match(/../g).map((x) => parseInt(x, 16)));
  const ascii = (b, at, n) => String.fromCharCode(...b.subarray(at, at + n));
  const media = (b) =>
    b.length >= 8 &&
    ((b[0] === 0x47 && (b.length <= 188 || b[188] === 0x47)) ||
      /^(ftyp|styp|moof|sidx|moov|free|emsg|prft)$/.test(ascii(b, 4, 4)) ||
      ascii(b, 0, 3) === "ID3" ||
      (b[0] === 0xff && (b[1] & 0xf6) === 0xf0) ||
      (b[0] === 0xff && (b[1] & 0xe0) === 0xe0 && (b[1] & 0x18) !== 0x08 && (b[1] & 0x06) !== 0) ||
      (b[0] === 0x89 && ascii(b, 1, 3) === "PNG") ||
      (b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) ||
      /^(GIF8|OggS|fLaC|RIFF)$/.test(ascii(b, 0, 4)) ||
      (b[0] === 0x1a && b[1] === 0x45 && b[2] === 0xdf && b[3] === 0xa3));
  const read = async (url) => {
    const r = await fetch(url, { credentials: "include", cache: "force-cache" }).catch(() => fetch(url, { credentials: "same-origin", cache: "force-cache" }));
    if (!r.ok || Number(r.headers.get("content-length")) > max) return null;
    const b = new Uint8Array(await r.arrayBuffer());
    return b.length && b.length % 16 === 0 && b.length <= max ? b : null;
  };
  const out = [];
  for (const p of probes) {
    let piece = null;
    try {
      piece = await read(p.seg);
    } catch {
      piece = null;
    }
    let key = "";
    for (const k of piece ? keys : []) {
      try {
        const ck = await crypto.subtle.importKey("raw", bytes(k), { name: "AES-CBC" }, false, ["decrypt"]);
        if (media(new Uint8Array(await crypto.subtle.decrypt({ name: "AES-CBC", iv: bytes(p.iv) }, ck, piece)))) {
          key = k;
          break;
        }
      } catch {
        // Not this key (its padding wrong).
      }
    }
    out.push({ uri: p.uri, list: p.list, read: Boolean(piece), key });
  }
  return out;
}

// pageKeyCheck in frame `frameId` of tab `tabId` (its cache), else here; [] when neither answers.
async function keyCheck(probes, keys, tabId, frameId) {
  if (!probes.length || !keys.length) return probes.map((p) => ({ uri: p.uri, list: p.list, read: false, key: "" }));
  const ok = (list) => Array.isArray(list) && list.length === probes.length && list.every((r) => r && typeof r === "object");
  try {
    const [res] = await withTimeout(
      ext.scripting.executeScript({ target: { tabId, frameIds: [frameId || 0] }, func: pageKeyCheck, args: [probes, keys, KEY_PIECE_MAX] }),
      8000,
    );
    if (ok(res && res.result)) return res.result;
  } catch {
    // The frame gone, or not ours to read: read from here.
  }
  const here = await withTimeout(pageKeyCheck(probes, keys, KEY_PIECE_MAX), 8000).catch(() => null);
  return ok(here) ? here : probes.map((p) => ({ uri: p.uri, list: p.list, read: false, key: "" }));
}

// The keys of stream `src` as the page in frame `frameId` of tab `tabId` gets them: first those its
// player got itself (keys.js, in any of the tab's frames: a key server that answers its player
// alone, once, just after its playlist was read, or at another address than the playlist names),
// then those asked for in the player's frame with what its player's requests carried, then those
// asked from here (the site's cookies, no page around them). Each told by the piece it decrypts,
// and handed over with the playlist it locks ({url, key, list}); where no piece could be read, as
// the addresses gave them ({url, key}). [] for a stream with no AES-128 key.
async function streamKeys(src, tabId, frameId, urls) {
  const facts = urls ? { urls, probes: [] } : await streamKeyFacts(src, tabId, frameId).catch(() => ({ urls: [], probes: [] }));
  const wanted = facts.urls;
  if (!wanted.length || tabId === undefined || tabId === null || tabId < 0) return [];
  const hex32 = (k) => typeof k === "string" && /^[0-9a-f]{32}$/.test(k);
  const valid = (list) => (Array.isArray(list) ? list : []).filter((g) => g && typeof g.url === "string" && wanted.includes(g.url) && hex32(g.key));
  const exact = [];
  const recent = [];
  try {
    const all = await withTimeout(ext.scripting.executeScript({ target: { tabId, allFrames: true }, world: "MAIN", func: keptKeys, args: [wanted] }), 2000);
    for (const r of all || []) {
      const v = r && r.result && typeof r.result === "object" ? r.result : {};
      for (const g of valid(v.exact)) if (!exact.some((o) => o.url === g.url)) exact.push(g);
      for (const k of Array.isArray(v.recent) ? v.recent : []) if (hex32(k) && !recent.includes(k)) recent.push(k);
    }
  } catch {
    // No page world to read: asked for below.
  }
  // The addresses' keys asked for: in the player's frame, then from here.
  const ask = async (list) => {
    if (!list.length) return [];
    const extra = pageHeadersOf(list, src);
    let got = [];
    try {
      const [res] = await withTimeout(ext.scripting.executeScript({ target: { tabId, frameIds: [frameId || 0] }, func: pageKeys, args: [list, extra] }), 4000);
      got = valid(res && res.result);
    } catch {
      // The frame gone, or not ours to read: asked from here.
    }
    const left = list.filter((u) => !got.some((g) => g.url === u));
    if (left.length) got.push(...valid(await withTimeout(pageKeys(left, extra), 4000).catch(() => [])));
    return got;
  };
  const told = [];
  const unread = [];
  if (facts.probes.length) {
    // Each address told once, by its first playlist's piece (a master's variants name one key);
    // the player's own keys first, then, for an address none of them decrypts, its key asked for.
    const firsts = facts.probes.filter((p, i) => facts.probes.findIndex((q) => q.uri === p.uri) === i);
    let checked = await keyCheck(firsts, [...new Set([...exact.map((g) => g.key), ...recent])].slice(0, KEYS_TRIED), tabId, frameId);
    const open = firsts.filter((p, i) => checked[i].read && !checked[i].key);
    if (open.length) {
      const asked = await ask(open.map((p) => p.uri));
      const again = await keyCheck(open, [...new Set(asked.map((g) => g.key))], tabId, frameId);
      checked = checked.map((c) => again.find((a) => a.uri === c.uri && a.key) || c);
    }
    // Handed over for every playlist that names the address.
    for (const p of facts.probes) {
      const c = checked.find((x) => x.uri === p.uri);
      if (c && c.key) told.push({ url: p.uri, key: c.key, list: p.list });
      else if (!c || !c.read) unread.push(p.uri);
    }
  }
  // No piece to tell a key by: as the addresses gave them.
  const untold = facts.probes.length ? wanted.filter((u) => unread.includes(u) && !told.some((t) => t.url === u)) : wanted;
  const plain = exact.filter((g) => untold.includes(g.url));
  plain.push(...(await ask(untold.filter((u) => !plain.some((g) => g.url === u)))));
  return [...told, ...plain.map((g) => ({ url: g.url, key: g.key }))].slice(0, STREAM_KEYS);
}
