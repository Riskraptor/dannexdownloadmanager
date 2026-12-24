// The fake browser the extension's checks run in (tools/extension/test.mjs runs the areas in
// this folder, in order): the background as each browser loads it, a fake extension API, the
// servers it fetches from, what it writes to the console, and the count of checks passed.
import { readFileSync } from "node:fs";
import vm from "node:vm";

// The background as each browser runs it: Chromium's service worker is background.js, which
// imports its parts (`importScripts`: given to it below, each file run in the same context);
// Firefox and Safari run the parts their manifests list, one after another in one scope. The
// three lists are the same (checked below). `code` is the whole background, for the checks that
// read it.
export const extensionText = (f) => readFileSync(new URL(`../../../extension/${f}`, import.meta.url), "utf8");
const loader = extensionText("background.js");
export const BACKGROUND_PARTS = [...loader.matchAll(/"(background\/[\w.-]+\.js)"/g)].map((m) => m[1]);
export const FIREFOX_PARTS = JSON.parse(extensionText("manifest.firefox.json")).background.scripts;
export const SAFARI_PARTS = JSON.parse(extensionText("manifest.safari.json")).background.scripts;
export const partText = new Map(BACKGROUND_PARTS.map((f) => [f, extensionText(f)]));
const runPart = (f, context) => vm.runInContext(partText.get(f) ?? extensionText(f), context, { filename: f });
export const code = [loader, ...partText.values()].join("\n");
// The video button as the browsers load it: its parts (video/) and video.js, in the manifest's
// order (the same in the three: checked below), as one text for the checks that read it.
export const videoScripts = (manifest) => JSON.parse(extensionText(manifest)).content_scripts.find((c) => c.js.includes("video.js")).js;
export const VIDEO_PARTS = videoScripts("manifest.json");
export const videoSource = () => VIDEO_PARTS.map(extensionText).join("\n");

export const DEFAULT_TYPES = "3GP 7Z AAC EXE ISO MP3 MP4 MSI PDF R0* RAR ZIP";

// A fake extension API; `firefox` picks which download event exists. `reply` is the app's
// answer to a download; `types` its Options -> File types when the rules are asked (`host: false`:
// the host isn't registered and every native message fails, as the browser says then).
// `appName`: what runtime.getBrowserInfo says (Firefox's family only; "Zen").
// `session`: storage.session's contents (shared between two loads: the browser stopped the
// script and started it again); `tabs`: tabs.get's answers by id. `proxyPerm`: how the manifest has the "proxy" permission
// ("optional": Firefox's; "required"; none: Chrome's, it can't be optional there), `proxyGranted`
// whether it is granted (a required one always is), `proxyAnswer` what permissions.request says.
export function fakeApi({
  firefox,
  // Safari: no downloads API at all (nor proxy and declarativeNetRequest).
  safari,
  reply = { ok: true },
  // What the page's own player says it plays (video.js's button on YouTube); undefined: it can't be read.
  playing,
  types = DEFAULT_TYPES,
  host = true,
  // What the browser says when the host can't be reached (with `host: false`).
  hostError,
  finished,
  panelOn,
  access = true,
  rules = {},
  rulesReply,
  appName,
  proxy,
  session,
  tabs = {},
  proxyPerm = firefox ? "optional" : undefined,
  proxyGranted = false,
  proxyAnswer = true,
  proxyOn = false,
  noticeReply,
  // The host's answer to the video button's lookups (`videoLookup`, `videoPoll`, `videoPick`): a
  // function of the message; none: `reply`.
  lookup,
  // What the page's pictures, videos and sounds are (pageMedia's result in the page).
  pageMediaResult = ["https://x.test/a.jpg"],
  // The keys the page's player got itself, as keys.js kept them in its world ({url, key} hex).
  playerKeys = [],
  // Download panels' settings with the app's yes to "may it show here" (`panel`); none: an app
  // before them.
  panelLookReply,
  // This copy's ID (the Chrome Web Store's, the one loaded from DDM's folder; "ours": a build of
  // its own), and the other copies of ours in the browser by ID, as each answers another's
  // question ({why}; none: not installed). A function of (id, message): the answer itself.
  id = "ours",
  copies = {},
  // How long the other copy takes to answer (ms): a worker it has to wake.
  copyDelay = 0,
  // What the browser says of this extension: its install's kind (management.getSelf), whether it
  // may run in private windows, whether it may read every site.
  installType = "normal",
  incognitoAllowed = true,
  allSites,
  // What runtime.getPlatformInfo says the system is ("android": Firefox for Android); none: a
  // browser without it (Chromium's worker has it, but nothing here needs another answer).
  os,
}) {
  const raw = [];
  // Objects made inside the sandbox have its prototypes: compare plain copies.
  const calls = { push: (c) => raw.push(JSON.parse(JSON.stringify(c))) };
  const listeners = {};
  // Every listener of an event is called (background.js has two for some); the answer is the
  // last one given.
  const event = (name) => {
    const fns = [];
    return {
      addListener: (f) => {
        fns.push(f);
        listeners[name] = (...a) => fns.reduce((r, g) => g(...a) ?? r, undefined);
      },
      removeListener: (f) => {
        const at = fns.indexOf(f);
        if (at >= 0) fns.splice(at, 1);
      },
    };
  };
  // `proxyOn`: Chromium's proxy switch (#42), stored by the options page.
  const store = proxyOn ? { proxyOn: true } : {};
  const granted = { proxy: proxyGranted };
  const downloads = {
    pause: async (id) => calls.push(["pause", id]),
    cancel: async (id) => calls.push(["cancel", id]),
    erase: async (q) => calls.push(["erase", q.id]),
    resume: async (id) => calls.push(["resume", id]),
    // `finished`: the download completed before the extension could stop it (a small file).
    search: async ({ id }) => [{ id, state: finished ? "complete" : "interrupted", exists: true }],
    removeFile: async (id) => calls.push(["removeFile", id]),
  };
  if (firefox) downloads.onCreated = event("created");
  else downloads.onDeterminingFilename = event("determining");
  downloads.onChanged = event("changed");
  const api = {
    downloads,
    storage: {
      local: {
        get: async (defaults) => ({ ...defaults, ...JSON.parse(JSON.stringify(store)) }),
        set: async (v) => {
          const changes = Object.fromEntries(Object.entries(v).map(([k, n]) => [k, { oldValue: store[k], newValue: n }]));
          Object.assign(store, JSON.parse(JSON.stringify(v)));
          listeners.storageChanged && listeners.storageChanged(changes, "local");
        },
        remove: async (k) => [k].flat().forEach((key) => delete store[key]),
      },
      onChanged: event("storageChanged"),
      ...(session
        ? {
            session: {
              get: async (defaults) => ({ ...defaults, ...JSON.parse(JSON.stringify(session)) }),
              set: async (v) => Object.assign(session, JSON.parse(JSON.stringify(v))),
            },
          }
        : {}),
    },
    cookies: {
      getAll: async (q) => {
        calls.push(["cookies", q]);
        // As Chrome gives one: its other fields aren't sent.
        return [{ name: "sid", value: "1", domain: ".tube.test", hostOnly: false, path: "/", secure: true, httpOnly: true, sameSite: "lax", session: false, expirationDate: 1893456000.5, storeId: "0" }];
      },
    },
    permissions: {
      // The "proxy" permission (#42), every site (the status page), else a site's access.
      contains: async (q) => {
        if ((q.origins || []).includes("<all_urls>")) return allSites ?? access;
        if (!(q.permissions || []).includes("proxy")) return access;
        calls.push(["contains-proxy"]);
        return proxyPerm === "required" || (proxyPerm === "optional" && granted.proxy);
      },
      request: async (q) => {
        calls.push(["request", q.permissions]);
        if (proxyPerm !== "optional" || !proxyAnswer) return false;
        granted.proxy = true;
        listeners.permAdded && listeners.permAdded(q);
        return true;
      },
      remove: async (q) => {
        calls.push(["remove", q.permissions]);
        granted.proxy = false;
        listeners.permRemoved && listeners.permRemoved(q);
        return true;
      },
      onAdded: event("permAdded"),
      onRemoved: event("permRemoved"),
    },
    runtime: {
      sendNativeMessage: async (name, m) => {
        if (!host) throw new Error(hostError || "Specified native messaging host not found.");
        if (m.rules) {
          calls.push(["rules", m]);
          // `rulesReply`: the whole answer, as an older app's host gives it.
          if (rulesReply) return rulesReply;
          return { ok: true, version: "0.2.5", types, capture: true, excludedSites: "*.update.microsoft.com", excludedAddresses: [], opened: true, ...rules };
        }
        calls.push(["native", name, m]);
        // The video button: "may it show" follows `panelOn` (a function: the app's answer now).
        if (m.panel) return { ok: typeof panelOn === "function" ? panelOn(m) : panelOn !== false, ...(panelLookReply ? { panel: panelLookReply } : {}) };
        // A notice of a download left alone (#208): an older host, which knows none, takes it
        // for an address it can't download (`noticeReply`).
        if (m.declined) return noticeReply || { ok: true };
        if (lookup && (m.videoLookup || m.videoPoll || m.videoPick)) return lookup(m);
        return reply;
      },
      getManifest: () => ({
        version: "0.2.5",
        content_scripts: [{ js: ["video.js"] }, { js: ["page.js"] }],
        permissions: [...(safari ? [] : ["downloads"]), ...(proxyPerm === "required" ? ["proxy"] : [])],
        ...(safari ? { browser_specific_settings: { safari: {} } } : {}),
        ...(proxyPerm === "optional" ? { optional_permissions: ["proxy"] } : {}),
      }),
      onInstalled: event("installed"),
      onStartup: event("startup"),
      onMessage: event("message"),
      onMessageExternal: event("external"),
      // Another extension asked by ID: a copy of ours answers as it would (`copies`).
      sendMessage: async (to, m) => {
        if (copyDelay) await new Promise((r) => setTimeout(r, copyDelay));
        calls.push(["ask-copy", to, m.type]);
        const there = typeof copies === "function" ? copies(to, m) : copies[to];
        if (there === undefined) throw new Error("Could not establish connection. Receiving end does not exist.");
        return m.type === "ddm-copy" ? { ddmCopy: true, version: "0.2.5", why: null, reached: true, paused: false, ...there } : undefined;
      },
      openOptionsPage: async () => calls.push(["options-page"]),
      id,
      getURL: (p) => `chrome-extension://${id}/${p}`,
    },
    management: { getSelf: async () => ({ id, installType }) },
    extension: { isAllowedIncognitoAccess: async () => incognitoAllowed },
    tabs: {
      onCreated: event("tabCreated"),
      onRemoved: event("tabRemoved"),
      onUpdated: event("tabUpdated"),
      onActivated: event("tabActivated"),
      get: async (id) => tabs[id] || { id, url: "about:blank", status: "complete" },
      remove: async (id) => calls.push(["closeTab", id]),
      query: async () => [],
      create: async (t) => calls.push(["openTab", t.url]),
      update: async (tabId, u) => calls.push(["tab-update", tabId, u]),
      // A message to the content scripts of one frame of a tab (the audible notice, #audio).
      sendMessage: async (tabId, m, o) => calls.push(["tab-message", tabId, m, o && o.frameId]),
    },
    webRequest: {
      onBeforeRequest: event("beforeRequest"),
      onBeforeRedirect: event("beforeRedirect"),
      onBeforeSendHeaders: event("beforeSendHeaders"),
      onHeadersReceived: event("headersReceived"),
      onResponseStarted: event("responseStarted"),
      onAuthRequired: event("authRequired"),
      onSendHeaders: event("sendHeaders"),
      onErrorOccurred: event("errorOccurred"),
    },
    scripting: {
      executeScript: async ({ func, args, target, world }) => {
        if (func && func.name === "playingAt") {
          if (playing === undefined) throw new Error("Cannot access contents of the page");
          return [{ result: playing }];
        }
        if (func && func.name === "pageMedia") {
          calls.push(["pageMedia", args]);
          return [{ result: pageMediaResult }];
        }
        // The files' headers, read by the extension's own function (as in the page) from `served`.
        if (func && func.name === "mediaHead") {
          calls.push(["mediaHead", args[0]]);
          return [{ result: await func(...args) }];
        }
        // The keys the player got itself (keys.js, in the page's own world, every frame): by the
        // addresses asked, and all of them newest first.
        if (func && func.name === "keptKeys") {
          calls.push(["keptKeys", args[0], target, world]);
          return [{ result: { exact: playerKeys.filter((k) => args[0].includes(k.url)), recent: [...playerKeys].reverse().map((k) => k.key) } }, { result: { exact: [], recent: [] } }];
        }
        // A stream's pieces decrypted with the keys at hand, in its frame (from `served`).
        if (func && func.name === "pageKeyCheck") {
          calls.push(["pageKeyCheck", args[0].map((p) => p.uri), args[1].length, target]);
          return [{ result: await func(...args) }];
        }
        // A stream's keys, asked for in the player's frame (`target`), from `served`.
        if (func && func.name === "pageKeys") {
          calls.push(["pageKeys", args[0], target]);
          return [{ result: await func(...args) }];
        }
        // A stream's playlists read in its frame (in-frame.js), from `served` (`frameServed`: what
        // only the frame gets, a playlist its server answers the page alone or once).
        if (func && func.name === "pageTexts") {
          calls.push(["pageTexts", args[0], target]);
          const own = Object.keys(frameServed);
          if (!own.length) return [{ result: await func(...args) }];
          const before = served;
          served = { ...served, ...frameServed };
          try {
            return [{ result: await func(...args) }];
          } finally {
            served = before;
          }
        }
        return func ? [{ result: ["https://x/1.zip", "https://x/2.zip"] }] : [];
      },
    },
    action: {
      setBadgeText: async (b) => calls.push(["badge", b.text]),
      setBadgeBackgroundColor: async (b) => calls.push(["badge-color", b.color]),
      setTitle: async (b) => calls.push(["title", b.title]),
      setIcon: async (b) => calls.push(["icon", b.path[16]]),
      onClicked: event("toolbar"),
    },
    contextMenus: {
      create: (item, done) => {
        calls.push(["menu-item", item]);
        if (done) done();
      },
      update: (id, changes, done) => {
        calls.push(["menu-update", id, changes]);
        if (done) done();
      },
      removeAll: (done) => {
        calls.push(["menu-clear"]);
        done();
      },
      onClicked: event("menu"),
    },
    // The browser's windows: one getting the focus (-1: none has it), one made, one brought up.
    windows: {
      WINDOW_ID_NONE: -1,
      onFocusChanged: event("focus"),
      create: async (w) => calls.push(["window", w.url, w.type]),
      update: async (windowId, u) => calls.push(["window-update", windowId, u]),
    },
    // The browser's language: German here.
    i18n: { getMessage: (key) => ({ menu: "Mit Dannex Download Manager herunterladen" })[key] ?? "" },
  };
  if (safari) delete api.downloads;
  // The session's rules, kept as the browser keeps them (ids removed, then rules added).
  const sessionRules = new Map();
  if (!firefox && !safari) {
    api.declarativeNetRequest = {
      getSessionRules: async () => [...sessionRules.values()],
      updateSessionRules: async (r) => {
        calls.push(["dnr", r]);
        for (const id of r.removeRuleIds || []) sessionRules.delete(id);
        for (const rule of r.addRules || []) sessionRules.set(rule.id, rule);
      },
    };
  }
  if (os) api.runtime.getPlatformInfo = async () => ({ os, arch: "aarch64" });
  // Firefox for Android has no right-click menus at all: no `contextMenus` (nor `menus`).
  if (os === "android") delete api.contextMenus;
  if (appName) api.runtime.getBrowserInfo = async () => ({ name: appName, vendor: "Mozilla", version: "1.0" });
  // `proxy`: what proxy.settings.get says (#42; Chromium {mode, rules, pacScript}, Firefox {proxyType, …}).
  if (proxy) api.proxy = { settings: { get: async () => ({ value: proxy, levelOfControl: "controlled_by_other_extensions" }) } };
  return { api, calls: raw, listeners, store };
}

// The servers the extension reads manifests from (#38): address -> {status, body}.
export let served = {};
// An area sets them with serve() (a module can't assign another's binding).
export const serve = (v) => (served = v);
// What a page's frame alone gets (in-frame.js pageTexts there): address -> as `served`.
export let frameServed = {};
export const serveFrame = (v) => (frameServed = v);
export const fetched = [];
// The headers each fetch asked with, [address, [[name, value]...]] (a page's own, repeated).
export const fetchedHeaders = [];
// The requests to another DDM's remote control (#157): {url, method, body, auth}.
export const remoteAsked = [];
async function fakeFetch(url, opts) {
  fetched.push([String(url), opts && opts.credentials]);
  if (opts && opts.headers && opts.headers.Authorization) {
    remoteAsked.push({ url: String(url), method: opts.method, body: opts.body ? JSON.parse(opts.body) : null, auth: opts.headers.Authorization });
  }
  const asked = Array.isArray(opts && opts.headers) ? opts.headers : [];
  if (asked.length) fetchedHeaders.push([String(url), asked]);
  const r = served[url];
  if (!r) throw new TypeError("Failed to fetch");
  // `wants`: [name, value] its server answers only a request with (403 to any other).
  if (r.wants && !asked.some(([n, v]) => n.toLowerCase() === r.wants[0].toLowerCase() && v === r.wants[1])) {
    return { ok: false, status: 403, url: String(url), headers: { get: () => null }, text: async () => "", arrayBuffer: async () => new ArrayBuffer(0) };
  }
  // `anyOrigin`: its server lets any origin read it ("*"), which a read with cookies is refused.
  if (r.anyOrigin && opts && opts.credentials === "include") throw new TypeError("Failed to fetch");
  // Its body as a stream too, 1 KB a chunk: `r.read` counts what was pulled (#171 reads 4 KB).
  // `bytes`: a binary body (an MP4's header) instead of text.
  const bytes = r.bytes || new TextEncoder().encode(r.body);
  r.read = 0;
  const body = new ReadableStream({
    pull(c) {
      if (r.read >= bytes.length) return c.close();
      c.enqueue(bytes.slice(r.read, r.read + 1024));
      r.read += 1024;
    },
  });
  return { ok: (r.status || 200) < 300, status: r.status || 200, url: r.url || String(url), headers: { get: () => null }, body, text: async () => r.body, json: async () => JSON.parse(r.body), arrayBuffer: async () => bytes.slice().buffer };
}

// What background.js wrote to the console as an error or a warning (#42: none, granted or not).
export const complaints = [];
const quietConsole = { ...console, error: (...a) => complaints.push(["error", ...a]), warn: (...a) => complaints.push(["warn", ...a]) };

// `extra`: more of the script's globals (a `Date` whose clock the test moves, a `setTimeout`).
// Its timers of a second or more (a host's time to answer, a copy's question) don't keep these
// tests running once they are done. `chromium`: the Chromium version the browser says it is.
// Returns the script's globals.
export function load(api, firefox, { chromium = "140", ...extra } = {}) {
  const ctx = {
    fetch: fakeFetch,
    crypto: globalThis.crypto,
    navigator: { userAgent: "UA", userAgentData: { brands: [{ brand: "Chromium", version: chromium }, { brand: "Brave", version: chromium }] } },
    console: quietConsole,
    URL,
    URLSearchParams,
    TextDecoder,
    TextEncoder,
    AbortController,
    setTimeout: (f, ms, ...a) => {
      const timer = setTimeout(f, ms, ...a);
      if (ms >= 1000) timer.unref();
      return timer;
    },
    clearTimeout,
    Promise,
  };
  if (firefox) ctx.browser = api;
  else ctx.chrome = api;
  Object.assign(ctx, extra);
  if (firefox) {
    // Firefox and Safari: the manifest's scripts (the same list in both, checked below).
    const context = vm.createContext(ctx);
    for (const f of FIREFOX_PARTS) runPart(f, context);
  } else {
    // Chromium's service worker: background.js, importing its parts.
    ctx.importScripts = (...files) => files.forEach((f) => runPart(f, ctx));
    vm.runInNewContext(loader, ctx, { filename: "background.js" });
  }
  return ctx;
}

export const settle = () => new Promise((r) => setTimeout(r, 30));
// The messages to the host about downloads, and apart, the notices of downloads the extension
// left to the browser by Options (#208).
export const natives = (calls) => calls.filter((c) => c[0] === "native" && !c[2].declined).map((c) => c[2]);
export const notices = (calls) => calls.filter((c) => c[0] === "native" && c[2].declined).map((c) => c[2].declined);
export const steps = (calls) => calls.filter((c) => ["pause", "cancel", "erase", "resume", "removeFile"].includes(c[0])).map((c) => c[0]);
export let passed = 0;
export const ok = (what) => {
  passed++;
  console.log(`ok - ${what}`);
};
