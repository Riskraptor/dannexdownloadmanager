// Dannex Download Manager: a stream's key as its player got it (a content script in the page's own
// world, at its start, in every frame).
//
// An HLS stream locked with AES-128 (a plain key, not DRM: copy-protected media never comes here)
// has its player ask a key server for 16 bytes. Many such servers answer the player's request
// alone: a header its script adds, a key given once, or only just after the playlist was read.
// Asked again by anyone (the extension in the page's frame, DDM), they refuse, and the stream
// can't be downloaded. So the 16-byte answers the page's own requests get are kept here, by their
// address, the last KEYS_MAX of them, in this page's memory only: the extension asks for them by
// the addresses a stream's playlist names, or, for a player that asks for its key at another
// address than its playlist names, takes the one that decrypts the stream's first piece, when
// that stream is downloaded (background/tab-media.js keptKeys, pageKeyCheck). Nothing is sent
// anywhere, and nothing else is read.
//
// XMLHttpRequest's open and send and the window's fetch are wrapped (as proxies of the browser's
// own), each doing what it did, with the same `this`, arguments and result. Of their answers only
// these are read: an XMLHttpRequest's that asked for an ArrayBuffer and got 16 bytes, once it has
// loaded, as the page reads it; a fetch's whose answer says Content-Length: 16, as a copy taken
// before the page reads it. Nothing in the page's way, never later.
(() => {
  const MARK = Symbol.for("ddm.keys");
  if (globalThis[MARK]) return;
  const KEYS_MAX = 32;
  const kept = new Map(); // address -> 16 bytes in hex
  // What the extension asks (keptKeys): the keys kept for those addresses, and every key kept,
  // newest first (`recent`). The map itself stays here: a page can't change what was kept, only
  // ask.
  const asked = (urls) => (Array.isArray(urls) ? urls : []).filter((u) => kept.has(u)).map((url) => ({ url, key: kept.get(url) }));
  const recent = () => [...kept].reverse().map(([url, key]) => ({ url, key }));
  try {
    Object.defineProperty(globalThis, MARK, { value: Object.freeze({ asked, recent }) });
  } catch {
    return;
  }
  const hex = (b) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
  const absolute = (u) => {
    try {
      const a = new URL(String(u), location.href);
      return /^https?:$/.test(a.protocol) ? a.href : "";
    } catch {
      return "";
    }
  };
  const keep = (urls, buffer) => {
    if (!buffer || buffer.byteLength !== 16) return;
    const key = hex(new Uint8Array(buffer));
    for (const u of urls) {
      const url = absolute(u || "");
      if (!url || url.length > 8192) continue;
      kept.delete(url);
      kept.set(url, key);
    }
    for (const k of kept.keys()) {
      if (kept.size <= KEYS_MAX) break;
      kept.delete(k);
    }
  };
  // A proxy of the browser's own function: called as it would be, `around` seeing the call.
  const wrapped = (own, around) => new Proxy(own, { apply: (target, self, args) => around(() => Reflect.apply(target, self, args), self, args) });

  const X = globalThis.XMLHttpRequest && globalThis.XMLHttpRequest.prototype;
  if (X && typeof X.open === "function" && typeof X.send === "function") {
    const opened = new WeakMap();
    const loaded = function loaded() {
      try {
        const b = this.status >= 200 && this.status < 300 ? this.response : null;
        if (b && Object.prototype.toString.call(b) === "[object ArrayBuffer]") keep([this.responseURL, opened.get(this)], b);
      } catch {
        // Not readable: not read.
      }
    };
    try {
      X.open = wrapped(X.open, (call, self, args) => {
        try {
          opened.set(self, String(args[1]));
        } catch {
          // The page's open is the page's.
        }
        return call();
      });
      X.send = wrapped(X.send, (call, self) => {
        try {
          if (self.responseType === "arraybuffer") self.addEventListener("load", loaded, { once: true });
        } catch {
          // The page's send is the page's.
        }
        return call();
      });
    } catch {
      // A page that froze them: its requests aren't read.
    }
  }

  if (typeof globalThis.fetch === "function") {
    const fetch = wrapped(globalThis.fetch, (call) => {
      const answer = call();
      try {
        Promise.resolve(answer).then(
          (r) => {
            try {
              if (r && r.ok && Number(r.headers.get("content-length")) === 16 && !r.bodyUsed) {
                r.clone()
                  .arrayBuffer()
                  .then((b) => keep([r.url], b), () => {});
              }
            } catch {
              // Whatever happens here, the page's fetch is the page's.
            }
          },
          () => {},
        );
      } catch {
        // As above.
      }
      return answer;
    });
    try {
      Object.defineProperty(globalThis, "fetch", { value: fetch, writable: true, configurable: true, enumerable: true });
    } catch {
      // A page that froze fetch: its answers aren't read.
    }
  }
})();
