// Dannex Download Manager: the answers a page's own scripts get from its site's API, read beside
// them (a content script in the page's own world, at its start, in every frame; registered only
// on the sites the app lists, mdm_ipc::page::sites, by background/page-data.js).
//
// Of what the page fetches (fetch, XMLHttpRequest), only the answers whose address the site's
// patterns name are read (pagedata/read.js says them as the page starts; until then, the first few
// answers of its first seconds are held, then read or dropped by them): only JSON, only a
// successful one, only up to READ_MAX. A fetch's answer is a copy (its body teed: Response.clone,
// taken before the page reads it), the page's own answer untouched and handed to it as it came,
// no later; an XMLHttpRequest's is read once it has loaded, as the page reads it. What is read
// goes to pagedata/read.js as a "ddm-page-data" event on the window (its detail a JSON string),
// which takes what names a video and passes it to the background. Nothing is sent anywhere else,
// and nothing is kept here.
(() => {
  const MARK = Symbol.for("ddm.pageData");
  if (globalThis[MARK]) return;
  try {
    Object.defineProperty(globalThis, MARK, { value: true });
  } catch {
    return;
  }
  const READ_MAX = 2 << 20;
  const EARLY_MAX = 8;
  const EARLY_BYTES = 8 << 20;
  const EARLY_MS = 10000;
  const started = Date.now();
  // The answers' patterns, once read.js has said them; until then, the answers held.
  let patterns = null;
  let early = [];
  let earlyBytes = 0;

  const named = (url) => patterns.some((r) => r.test(url));
  const tell = (url, text) => {
    try {
      dispatchEvent(new CustomEvent("ddm-page-data", { detail: JSON.stringify({ url, text }) }));
    } catch {
      // Too large to pass on: dropped.
    }
  };
  // An answer read: passed on when its address is named, held while the patterns aren't known.
  const got = (url, text) => {
    if (!/^\s*(for \(;;\);|[{[])/.test(text)) return;
    if (patterns) {
      if (named(url)) tell(url, text);
      return;
    }
    if (Date.now() - started > EARLY_MS || early.length >= EARLY_MAX || earlyBytes + text.length > EARLY_BYTES) return;
    early.push({ url, text });
    earlyBytes += text.length;
  };
  // Whether an answer to `url` may be read: named, or (patterns not known yet) one of the first.
  const wanted = (url) => (patterns ? named(url) : Date.now() - started <= EARLY_MS && early.length < EARLY_MAX);
  // Not JSON by its type: never read.
  const skipType = (type) => /^(image|video|audio|font)\/|octet-stream|protobuf|grpc|multipart|event-stream|form-urlencoded/i.test(type || "");

  addEventListener("ddm-page-data-rules", (e) => {
    try {
      const list = JSON.parse(typeof e.detail === "string" ? e.detail : "[]");
      if (!Array.isArray(list)) return;
      patterns = list.filter((p) => typeof p === "string" && p.length <= 500).map((p) => new RegExp(p));
    } catch {
      return;
    }
    const held = early;
    early = [];
    earlyBytes = 0;
    for (const a of held) if (named(a.url)) tell(a.url, a.text);
  });

  // A copy of a fetch's answer, read to its end or READ_MAX (past it: dropped, the copy's reading
  // called off, which leaves the page's own untouched).
  async function readCopy(url, r) {
    if (!r.body) return;
    // Not read: the copy let go at once (its branch of the body would else hold what comes).
    if (!r.ok || skipType(r.headers.get("content-type")) || Number(r.headers.get("content-length")) > READ_MAX) {
      r.body.cancel().catch(() => {});
      return;
    }
    const reader = r.body.getReader();
    const parts = [];
    let size = 0;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      size += value.length;
      if (size > READ_MAX) {
        reader.cancel().catch(() => {});
        return;
      }
      parts.push(value);
    }
    const all = new Uint8Array(size);
    let at = 0;
    for (const p of parts) {
      all.set(p, at);
      at += p.length;
    }
    got(url, new TextDecoder().decode(all));
  }

  const absolute = (u) => {
    try {
      return new URL(u, location.href).href;
    } catch {
      return "";
    }
  };

  const fetch0 = globalThis.fetch;
  if (typeof fetch0 === "function") {
    const fetch = function fetch(input, init) {
      const answer = fetch0.apply(this, arguments);
      try {
        const url = absolute(typeof input === "string" ? input : input && typeof input.url === "string" ? input.url : String(input));
        // Its copy taken as the answer comes, before the page's own handlers run (they were
        // added after this one): the page gets its answer as it came, at the same moment.
        if (url && wanted(url)) {
          answer.then(
            (r) => {
              try {
                readCopy(url, r.clone()).catch(() => {});
              } catch {
                // A body already read or locked: not read.
              }
            },
            () => {},
          );
        }
      } catch {
        // Whatever happens here, the page's fetch is the page's.
      }
      return answer;
    };
    try {
      Object.defineProperty(globalThis, "fetch", { value: fetch, writable: true, configurable: true, enumerable: true });
    } catch {
      // A page that froze fetch: its answers aren't read.
    }
  }

  const X = globalThis.XMLHttpRequest && globalThis.XMLHttpRequest.prototype;
  if (X && typeof X.open === "function" && typeof X.send === "function") {
    const urls = new WeakMap();
    // One listener for each request object, whatever it is sent again for (a page that polls with
    // one object): it reads the address it was last opened with as each answer comes.
    const heard = new WeakSet();
    const loaded = function () {
      try {
        const url = urls.get(this);
        if (!url || !wanted(url)) return;
        if (this.status < 200 || this.status > 299 || skipType(this.getResponseHeader("content-type"))) return;
        const t = this.responseType;
        const text = t === "" || t === "text" ? this.responseText : t === "json" && this.response ? JSON.stringify(this.response) : "";
        if (text && text.length <= READ_MAX) got(url, text);
      } catch {
        // Not readable: not read.
      }
    };
    const open0 = X.open;
    const send0 = X.send;
    X.open = function open(method, url) {
      try {
        urls.set(this, absolute(String(url)));
      } catch {
        // The page's open is the page's.
      }
      return open0.apply(this, arguments);
    };
    X.send = function send() {
      try {
        const url = urls.get(this);
        if (url && wanted(url) && !heard.has(this)) {
          heard.add(this);
          this.addEventListener("load", loaded);
        }
      } catch {
        // The page's send is the page's.
      }
      return send0.apply(this, arguments);
    };
  }
  // read.js may have started first: it says the patterns again when asked.
  dispatchEvent(new CustomEvent("ddm-page-data-hello"));
})();
