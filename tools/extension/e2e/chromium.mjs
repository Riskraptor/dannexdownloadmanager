// The browsers' drivers: Chromium's (Chrome, Brave, Edge, Helium) over DevTools' pipe, and what
// both read in the video button's closed shadow root.
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { chromiumExtension, WIN, sleep, until, killTree, killProfile, Pipe } from "./base.mjs";

// What the button's pill looks like (in its closed shadow root, which only the browser's own
// protocol reaches): its size and background, where it is in its frame, whether it is shown.
export const PILL_STYLE = `function () {
  const p = this.querySelector ? this.querySelector(".pill") : this;
  if (!p) return null;
  const r = p.getBoundingClientRect();
  const s = getComputedStyle(p);
  const shown = !this.host || this.host.style.display === "block";
  return JSON.stringify({ h: r.height, w: r.width, l: r.left, t: r.top, shown, image: s.backgroundImage, color: s.backgroundColor });
}`;

// The qualities' menu the button's click opens (video.js), in the same closed shadow root: null
// while closed; else whether it is still looking, its message, its tabs (none when the video has one
// kind of quality only: name, selected), its rows (name, size; the selected tab's) and "Open
// in…", each with its middle on the page (where a click lands). `reveal` ("row": the first row,
// "open": "Open in…", "all": "Download all…") scrolls that into the menu's view first (the menu
// scrolls past 300 px).
export const PICKS = (reveal = "") => `function () {
  const m = this.querySelector ? this.querySelector(".picks") : null;
  if (!m || !m.classList.contains("open")) return null;
  const open = m.querySelector('[data-act="window"]');
  const every = m.querySelector('[data-act="all"]');
  const shown = ${JSON.stringify(reveal)} === "open" ? open : ${JSON.stringify(reveal)} === "all" ? every : ${JSON.stringify(reveal)} === "row" ? m.querySelector(".rows .pick") : null;
  if (shown) shown.scrollIntoView({ block: "nearest" });
  const at = (e) => { const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; };
  const note = m.querySelector(".note");
  const box = m.getBoundingClientRect();
  return JSON.stringify({
    box: { l: box.left, t: box.top, r: box.right, b: box.bottom },
    busy: m.getAttribute("aria-busy") === "true",
    note: note.hidden ? "" : note.textContent,
    tabs: m.querySelector(".tabs").hidden ? [] : [...m.querySelectorAll(".tabs [data-tab]")].map((b) => ({ tab: b.dataset.tab, name: b.textContent, selected: b.getAttribute("aria-selected") === "true", ...at(b) })),
    // key: what the row is to video.js (file-N: a file the page played, which reads as any row).
    rows: [...m.querySelectorAll(".rows .pick")].map((b) => ({ name: b.querySelector(".name").textContent, size: (b.querySelector(".size") || {}).textContent || "", key: b.dataset.key || "", ...at(b) })),
    open: { text: open.textContent, ...at(open) },
    // "Whole playlist…", when shown (a watch page played from a playlist): drawn, not only unhidden.
    list: (() => { const l = m.querySelector('[data-act="list"]'); return l && l.getClientRects().length ? l.textContent : ""; })(),
    // "Download all N videos", when shown (a page whose players play several streams).
    all: every && every.getClientRects().length ? { text: every.textContent, ...at(every) } : null,
  });
}`;

// Each driver opens `page` in the browser with the extension loaded and returns `evaluate`
// (an expression in the page, run as a user's action), `onNewDocument` (a script in every new
// document, before the page's own), `mouse` (move or click at page coordinates, Alt held with
// `{alt: true}`), `navigate` (`{download: true}`: the address becomes a download, the page
// stays), `key`, `pill`, `picks` (PICKS), `major` (the browser's version) and `close`. `ready`
// resolves once the extension reached the native host.
export async function chromium(bin, profile, dl, page, ready) {
  // The browser's own download folder, without asking, set as a user would: the profile's
  // preferences. (DevTools' Browser.setDownloadBehavior would take downloads past extensions.)
  fs.mkdirSync(path.join(profile, "Default"), { recursive: true });
  fs.writeFileSync(
    path.join(profile, "Default", "Preferences"),
    JSON.stringify({
      download: { default_directory: dl, prompt_for_download: false, directory_upgrade: true },
      ...(process.env.E2E_LANG ? { intl: { accept_languages: process.env.E2E_LANG } } : {}),
    }),
  );
  const proc = spawn(
    bin,
    [
      // E2E_HEADED=1: a window on the screen (real sites: some refuse a headless browser, and the
      // tab's sound is heard only there), never throttled when covered.
      ...(process.env.E2E_HEADED === "1" ? ["--disable-backgrounding-occluded-windows", "--disable-renderer-backgrounding", "--autoplay-policy=no-user-gesture-required"] : ["--headless"]),
      "--remote-debugging-pipe",
      "--enable-unsafe-extension-debugging",
      `--user-data-dir=${profile}`,
      "--no-first-run",
      "--no-default-browser-check",
      "--window-size=1280,900",
      ...(process.env.E2E_LANG ? [`--lang=${process.env.E2E_LANG}`] : []),
      // The remote case's server has its own certificate (in real use the options page's "Open it" lets
      // the person accept it once); the lab's pages are plain http.
      "--ignore-certificate-errors",
      // Linux: no keyring prompt for the test profile.
      ...(WIN ? [] : ["--password-store=basic"]),
      // E2E_CHROMIUM_ARGS: more switches, space separated (screenshots: --lang=de, --force-dark-mode).
      ...(process.env.E2E_CHROMIUM_ARGS || "").split(" ").filter(Boolean),
      "about:blank",
    ],
    { env: process.env, stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"], windowsHide: true },
  );
  const cdp = new Pipe(proc);
  try {
    const { product } = await cdp.send("Browser.getVersion");
    const major = Number((/\/(\d+)\./.exec(product) || [])[1]) || 0;
    const { id } = await cdp.send("Extensions.loadUnpacked", { path: chromiumExtension });
    // Its service worker runs, and has asked the host for the rules.
    const sw = await until("the extension's service worker", 15000, async () =>
      (await cdp.send("Target.getTargets")).targetInfos.find((t) => t.type === "service_worker" && t.url.includes(id)),
    );
    await ready();
    let trace = async () => "";
    if (process.env.E2E_DEBUG) {
      // Every downloads / host call the extension makes, with its result (E2E_DEBUG).
      const { sessionId: s } = await cdp.send("Target.attachToTarget", { targetId: sw.targetId, flatten: true });
      await cdp.send("Runtime.evaluate", { expression: `
        globalThis.trace = []; const t0 = Date.now();
        for (const [obj, names] of [[chrome.downloads, ["pause", "resume", "cancel", "erase"]], [chrome.runtime, ["sendNativeMessage"]]]) {
          for (const n of names) {
            const orig = obj[n].bind(obj);
            obj[n] = (...a) => { trace.push([Date.now() - t0, n, JSON.stringify(a).slice(0, 300)]);
              return orig(...a).then(r => { trace.push([Date.now() - t0, n + " ok", JSON.stringify(r).slice(0, 80)]); return r; },
                                     e => { trace.push([Date.now() - t0, n + " err", e.message]); throw e; }); };
          }
        }
        // The host's messages on the open port too (port.js), what it says by itself, and the
        // port closing.
        if (typeof hostMessage === "function") {
          const hostAsk = hostMessage;
          hostMessage = (sent, ms) => { trace.push([Date.now() - t0, "host", JSON.stringify(sent).slice(0, 300)]);
            return hostAsk(sent, ms).then(r => { trace.push([Date.now() - t0, "host ok", JSON.stringify(r).slice(0, 80)]); return r; },
                                          e => { trace.push([Date.now() - t0, "host err", e.message]); throw e; }); };
          const heard = portMessage;
          portMessage = (m) => { if (m && m.push) trace.push([Date.now() - t0, "push", JSON.stringify(m).slice(0, 140)]); return heard(m); };
          const dropped = portDropped;
          portDropped = (p, e) => { trace.push([Date.now() - t0, "port closed", (e && e.message) || "", portBye]); return dropped(p, e); };
        }
        // What the pages (video.js, page.js) ask the background.
        chrome.runtime.onMessage.addListener((m, from) => void trace.push([Date.now() - t0, "page", JSON.stringify(m).slice(0, 160), from.frameId]));
        chrome.downloads.onCreated.addListener(d => trace.push([Date.now() - t0, "created", d.url, d.filename]));
        chrome.downloads.onChanged.addListener(d => trace.push([Date.now() - t0, "changed", JSON.stringify(d).slice(0, 140)]));
        "ok"` }, s);
      // With the browser's downloads, the session rules and what the extension stored.
      trace = async () =>
        (
          await cdp.send(
            "Runtime.evaluate",
            {
              expression: `(async () => JSON.stringify({ trace, downloads: (await chrome.downloads.search({})).map(d => [d.url, d.filename, d.state, d.error, d.mime]),
                rules: await chrome.declarativeNetRequest.getSessionRules(), stored: await chrome.storage.local.get(null) }))()`,
              awaitPromise: true,
            },
            s,
          )
        ).result.value;
    }
    const { targetId } = await cdp.send("Target.createTarget", { url: "about:blank" });
    const { sessionId } = await cdp.send("Target.attachToTarget", { targetId, flatten: true });
    await cdp.send("Page.enable", {}, sessionId);
    // E2E_PAGE_ERRORS=1: what the page's scripts throw, the content scripts' too (their own world).
    if (process.env.E2E_PAGE_ERRORS) {
      cdp.on((m) => {
        if (m.sessionId === sessionId && m.method === "Runtime.exceptionThrown") {
          const d = m.params.exceptionDetails;
          console.error(`  page error: ${(d.exception && d.exception.description) || d.text} (${d.url || ""}:${d.lineNumber})`);
        }
      });
      await cdp.send("Runtime.enable", {}, sessionId);
    }
    // A real site asking "Leave site?" as the test goes on to the next (the sites case): left.
    cdp.on((m) => {
      if (m.sessionId === sessionId && m.method === "Page.javascriptDialogOpening" && m.params.type === "beforeunload") {
        cdp.send("Page.handleJavaScriptDialog", { accept: true }, sessionId).catch(() => {});
      }
    });
    const evaluate = async (expression) => {
      const r = await cdp.send("Runtime.evaluate", { expression, userGesture: true, awaitPromise: true, returnByValue: true }, sessionId);
      if (r.exceptionDetails) throw new Error(`evaluate: ${r.exceptionDetails.text} ${expression}`);
      return r.result.value;
    };
    // `source` run in every new document of the tab before its own scripts (the page's world);
    // a function that stops it.
    const onNewDocument = async (source) => {
      const { identifier } = await cdp.send("Page.addScriptToEvaluateOnNewDocument", { source }, sessionId);
      return () => cdp.send("Page.removeScriptToEvaluateOnNewDocument", { identifier }, sessionId).catch(() => {});
    };
    const navigate = async (url, { download = false, loose = false } = {}) => {
      // `loose` (a real site, the sites case): wherever it went, once its new document can be
      // read (the old one is marked, so its address isn't taken for the new one's).
      if (loose) await evaluate("window.__ddmLeft = 1").catch(() => {});
      await cdp.send("Page.navigate", { url }, sessionId);
      // A download leaves the page that was there; else the new page, loaded.
      const want = new URL(url).href;
      if (loose) {
        // A heavy page still "loading" after 20 s is taken as it is.
        const since = Date.now();
        return until(`the page ${url}`, 45000, () =>
          evaluate("[location.href, document.readyState, typeof window.__ddmLeft]")
            .then(([at, state, left]) => left === "undefined" && (state !== "loading" || Date.now() - since > 20000) && /^https?:/.test(at) && at)
            .catch(() => false),
        );
      }
      await until(`the page ${url}`, 15000, () =>
        evaluate("[location.href, document.readyState]")
          .then(([at, state]) => state === "complete" && (download || at === want))
          .catch(() => false),
      );
    };
    await navigate(page);
    // `act`: "move" (the default), "click", or "down" / "up" for a drag; with Alt, Ctrl or Shift
    // held (DevTools' modifier bits).
    let held = false;
    const mouse = async (x, y, act = "move", { alt = false, ctrl = false, shift = false } = {}) => {
      const at = { x, y, button: "left", buttons: held ? 1 : 0, modifiers: (alt ? 1 : 0) | (ctrl ? 2 : 0) | (shift ? 8 : 0) };
      await cdp.send("Input.dispatchMouseEvent", { type: "mouseMoved", ...at }, sessionId);
      if (act === "click" || act === "down") {
        held = true;
        await cdp.send("Input.dispatchMouseEvent", { type: "mousePressed", ...at, buttons: 1, clickCount: 1 }, sessionId);
      }
      if (act === "click" || act === "up") {
        held = false;
        await cdp.send("Input.dispatchMouseEvent", { type: "mouseReleased", ...at, buttons: 0, clickCount: 1 }, sessionId);
      }
    };
    // A PNG of a page rectangle (CSS pixels, the device's own pixel ratio) in `file`.
    const shot = async (file, box) => {
      const x = Math.max(0, Math.floor(box.l));
      const y = Math.max(0, Math.floor(box.t));
      const clip = { x, y, width: Math.ceil(box.r) - x, height: Math.ceil(box.b) - y, scale: 1 };
      const { data } = await cdp.send("Page.captureScreenshot", { format: "png", clip }, sessionId);
      fs.mkdirSync(path.dirname(file), { recursive: true });
      fs.writeFileSync(file, Buffer.from(data, "base64"));
    };
    const KEYS = { ArrowDown: 40, ArrowUp: 38, Enter: 13, Tab: 9 };
    const key = async (k) => {
      for (const type of ["keyDown", "keyUp"]) {
        // Enter carries its text, as a real key press does.
        const text = type === "keyDown" && k === "Enter" ? { text: "\r" } : {};
        await cdp.send("Input.dispatchKeyEvent", { type, key: k, code: k, windowsVirtualKeyCode: KEYS[k], ...text }, sessionId);
      }
    };
    // A function (PILL_STYLE, PICKS) run on the button's closed shadow root (DevTools sees
    // through it): its JSON answer, parsed; null without the button. One at a time: each asks
    // for the document anew, which makes the node ids of one still running stale ("No node with
    // given id found"; the feeds case reads the button's word while it clicks).
    let shadowTurn = Promise.resolve();
    const inShadow = (fn) => {
      const mine = shadowTurn.then(() => inShadowNow(fn));
      shadowTurn = mine.catch(() => {});
      return mine;
    };
    // The page's own document first, then its frames in other processes (a cross-origin
    // player's frame: a target of its own, which the page's document doesn't reach).
    const inShadowNow = async (fn) => {
      const own = await inShadowIn(fn, sessionId);
      if (own) return own;
      const frames = (await cdp.send("Target.getTargets")).targetInfos.filter((x) => x.type === "iframe");
      for (const f of frames) {
        if (!frameSessions.has(f.targetId)) {
          const s = await cdp.send("Target.attachToTarget", { targetId: f.targetId, flatten: true }).catch(() => null);
          if (!s) continue;
          frameSessions.set(f.targetId, s.sessionId);
        }
        const got = await inShadowIn(fn, frameSessions.get(f.targetId)).catch(() => null);
        if (got) return got;
      }
      return null;
    };
    const frameSessions = new Map(); // frame target id -> its session
    const inShadowIn = async (fn, sessionId) => {
      const { root: doc } = await cdp.send("DOM.getDocument", { depth: -1, pierce: true }, sessionId);
      const find = (n) => {
        if (n.nodeName === "DDM-VIDEO-BUTTON") return n;
        for (const c of [...(n.children || []), ...(n.shadowRoots || []), ...(n.contentDocument ? [n.contentDocument] : [])]) {
          const f = find(c);
          if (f) return f;
        }
        return null;
      };
      const host = find(doc);
      const shadow = host && (host.shadowRoots || [])[0];
      if (!shadow) return null;
      const { object } = await cdp.send("DOM.resolveNode", { nodeId: shadow.nodeId }, sessionId);
      const r = await cdp.send("Runtime.callFunctionOn", { objectId: object.objectId, functionDeclaration: fn, returnByValue: true }, sessionId);
      return r.result.value ? JSON.parse(r.result.value) : null;
    };
    const pill = (fn = PILL_STYLE) => inShadow(fn);
    const picks = (reveal) => inShadow(PICKS(reveal));
    // Another tab at `url` (the extension's own pages too): its `evaluate` and `close`.
    const tab = async (url) => {
      const { targetId: tid } = await cdp.send("Target.createTarget", { url });
      const { sessionId: s } = await cdp.send("Target.attachToTarget", { targetId: tid, flatten: true });
      const ev = async (expression) => {
        const r = await cdp.send("Runtime.evaluate", { expression, userGesture: true, awaitPromise: true, returnByValue: true }, s);
        if (r.exceptionDetails) throw new Error(`evaluate: ${r.exceptionDetails.text} ${expression}`);
        return r.result.value;
      };
      // Closed once the browser no longer lists it: `pages` right after (keys counts the tabs
      // before a click) doesn't count a tab still closing.
      const close = async () => {
        await cdp.send("Target.closeTarget", { targetId: tid }).catch(() => {});
        await until("the tab closed", 5000, async () => !(await cdp.send("Target.getTargets")).targetInfos.some((x) => x.targetId === tid)).catch(() => {});
      };
      return { evaluate: ev, close };
    };
    // The tab's requests to `hosts` (http and https) answered here, never by the network:
    // `respond(url)` gives { status, type, body }, or null for the network's own answer.
    let respond = () => null;
    const serve = async (hosts, answer) => {
      respond = answer;
      cdp.on((m) => {
        if (m.sessionId !== sessionId || m.method !== "Fetch.requestPaused") return;
        const r = respond(m.params.request.url);
        const { requestId } = m.params;
        if (!r) return cdp.send("Fetch.continueRequest", { requestId }, sessionId).catch(() => {});
        const headers = [{ name: "Content-Type", value: r.type }];
        cdp.send("Fetch.fulfillRequest", { requestId, responseCode: r.status, responseHeaders: headers, body: Buffer.from(r.body).toString("base64") }, sessionId).catch(() => {});
      });
      const patterns = hosts.flatMap((h) => [`http://${h}/*`, `https://${h}/*`]).map((urlPattern) => ({ urlPattern, requestStage: "Request" }));
      await cdp.send("Fetch.enable", { patterns }, sessionId);
    };
    return {
      extension: id,
      base: `chrome-extension://${id}/`,
      serve,
      major,
      evaluate,
      onNewDocument,
      mouse,
      screenshot: async (file) => {
        const { data } = await cdp.send("Page.captureScreenshot", { format: "png" }, sessionId);
        fs.writeFileSync(file, Buffer.from(data, "base64"));
      },
      navigate,
      key,
      shot,
      pill,
      picks,
      tab,
      trace,
      // The errors in the extension's service worker's console so far (#42: none), Runtime.enable
      // replaying those logged before it.
      workerErrors: async () => {
        const s = (await cdp.send("Target.attachToTarget", { targetId: sw.targetId, flatten: true })).sessionId;
        const seen = [];
        cdp.on((m) => {
          if (m.sessionId !== s) return;
          if (m.method === "Runtime.exceptionThrown") seen.push(`exception: ${m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text}`);
          if (m.method === "Runtime.consoleAPICalled" && (m.params.type === "error" || m.params.type === "warning")) {
            seen.push(`${m.params.type}: ${m.params.args.map((a) => a.value ?? a.description).join(" ")}`);
          }
          if (m.method === "Log.entryAdded" && m.params.entry.level === "error") seen.push(`log: ${m.params.entry.text}`);
        });
        await cdp.send("Runtime.enable", {}, s);
        await cdp.send("Log.enable", {}, s);
        await sleep(500);
        return seen;
      },
      // The tabs and windows open (pages, their addresses): a click that opened one more shows here.
      pages: async () => (await cdp.send("Target.getTargets")).targetInfos.filter((x) => x.type === "page").map((x) => x.url),
      // Run `expression` in the extension's service worker.
      inExtension: async (expression) => {
        const s = (await cdp.send("Target.attachToTarget", { targetId: sw.targetId, flatten: true })).sessionId;
        const r = await cdp.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }, s);
        if (r.exceptionDetails) throw new Error(`in the extension: ${r.exceptionDetails.text} ${expression}`);
        return r.result.value;
      },
      // Another extension (the folder `dir`), loaded beside ours, and its page `page` open in a tab:
      // that tab's `evaluate` and `close` (the proxy case's stand-in VPN extension sets the
      // browser's proxy there, as one does). A page, not its service worker: the browser may
      // stop an idle worker, a page keeps its extension API while open.
      loadExtension: async (dir, page, api = "proxy") => {
        const { id: other } = await cdp.send("Extensions.loadUnpacked", { path: dir });
        const t = await tab(`chrome-extension://${other}/${page}`);
        await until("the other extension's page", 10000, () => t.evaluate(`document.readyState === 'complete' && typeof chrome === 'object' && Boolean(chrome.${api})`).catch(() => false));
        return t;
      },
      close: () => {
        killTree(proc);
        killProfile(profile);
      },
    };
  } catch (e) {
    killTree(proc);
    killProfile(profile);
    throw e;
  }
}
