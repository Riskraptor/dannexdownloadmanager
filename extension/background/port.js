// The open port to the native host (`runtime.connectNative`): one host for the browser's session,
// kept as long as the browser keeps this script, instead of one started for each message
// (`sendNativeMessage`), which every check of the video button and every hand-off paid. Each
// message carries an `id`, which its answer brings back (in any order: a download waiting for DDM
// to start holds up nothing else); the host also says things by itself (`push`): `rules` (Options
// changed in DDM: asked again at once, never on a timer), `ask` (DDM wants this browser's cookies
// for an address, its session having run out mid-download), `bye` (the host ends: DDM quit, or
// nothing was asked while DDM wasn't running). A host from before ports answers without an `id`:
// each message then goes by itself, as before, as it does where the browser has no ports (Safari).
// crates/nmhost/src/port.rs is the host's side. A part of the background: background.js loads the
// parts in order, into one scope.

// ---- the open port -------------------------------------------------------------------------

// The version of the port's messages this extension speaks (the host's PORT_VERSION).
const PORT_VERSION = 1;
// How long the host may take to answer the port's first message: one that says nothing by then
// can't keep a port.
const PORT_OPEN_MS = 5000;
// The largest message the host reads (mdm_ipc::MAX_MESSAGE): a larger one goes by itself, and the
// host says it is too large (on the port it couldn't say which message it was).
const PORT_MAX = 1 << 20;
// The port opened again after it dropped by itself (the host failed): after a second, then twice
// as long each time it drops again soon, up to a minute; one that stayed open a while starts over.
const PORT_RETRY_MS = 1000;
const PORT_RETRY_MAX_MS = 60000;
const PORT_STEADY_MS = 30000;

let port = null; // the port once its first answer came
let portOpening = null; // the promise of it meanwhile
let portIds = 0;
// The messages sent on the port and not yet answered: id -> {resolve, reject, timer, sent, until}.
const portWaiting = new Map();
// This computer's host keeps no port (a DDM from before them): known until the browser stops this
// script, which asks again when it starts.
let portRefused = false;
let portOpenedAt = 0;
let portRetry = PORT_RETRY_MS;
let portRetryTimer = null;
// Why the host said it ends (`bye`), until its port closes.
let portBye = null;
const portPushes = new Map();
const portOpens = [];
const portCloses = [];

// `fn(message)` hears the host's pushes of `kind` (`rules`, `ask`); `fn()` hears the port open
// (again: what changed while it was closed is asked then), and close (DDM quit or the host ended:
// nothing says what changes until a port is open again).
function onPortPush(kind, fn) {
  portPushes.set(kind, [...(portPushes.get(kind) || []), fn]);
}
function onPortOpen(fn) {
  portOpens.push(fn);
}
function onPortClose(fn) {
  portCloses.push(fn);
}

// Whether messages may go on a port: the browser has them, and this computer's host keeps one.
// Safari's extension sends through its own app extension, which keeps none.
function portUsable() {
  return !SAFARI && !portRefused && typeof ext.runtime.connectNative === "function";
}

// Whether Options reach this browser by themselves now (an open port to a host that pushes them):
// nothing need be asked again on a timer meanwhile.
function rulesLive() {
  return port !== null;
}

// The port, opened if need be: resolves once the host answered its first message with the port's
// version. Rejects as `sendNativeMessage` would when the host can't be started, and with
// `portless` when it keeps no port (each message then goes by itself).
function openPort() {
  if (port) return Promise.resolve(port);
  if (portOpening) return portOpening;
  portOpening = new Promise((resolve, reject) => {
    let p;
    try {
      p = ext.runtime.connectNative(HOST);
    } catch (e) {
      portOpening = null;
      reject(e);
      return;
    }
    const id = ++portIds;
    let settled = false;
    // Pushes that came before its first answer (a host sends none then; in case one does): heard
    // once it is open.
    const early = [];
    const fail = (error) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      portOpening = null;
      reject(error);
    };
    const timer = setTimeout(() => {
      // Silent: taken for a host that can't keep a port.
      portRefused = true;
      try {
        p.disconnect();
      } catch {}
      fail(Object.assign(new Error("no answer"), { portless: true }));
    }, PORT_OPEN_MS);
    p.onMessage.addListener((msg) => {
      if (!settled) {
        if (msg && msg.id === id && Number(msg.port) >= 1) {
          settled = true;
          clearTimeout(timer);
          port = p;
          portOpening = null;
          portOpenedAt = Date.now();
          resolve(p);
          for (const fn of portOpens) Promise.resolve().then(fn).catch(() => {});
          for (const m of early.splice(0)) portMessage(m);
          return;
        }
        if (msg && typeof msg.push === "string") return void early.push(msg);
        // An older host answers its first message as any other, without the id.
        if (!msg || msg.id === undefined) {
          portRefused = true;
          try {
            p.disconnect();
          } catch {}
          fail(Object.assign(new Error("the host keeps no port"), { portless: true }));
        }
        return;
      }
      portMessage(msg);
    });
    p.onDisconnect.addListener(() => {
      const error = ext.runtime.lastError || p.error || null;
      // Ended on purpose before it answered (DDM quitting just then: `bye`): not a host that
      // failed, a new one is asked (portAsk).
      const bye = early.some((m) => m.push === "bye");
      if (!settled) fail(Object.assign(new Error((error && error.message) || "Native host has exited."), bye ? { bye: true } : {}));
      else portDropped(p, error);
    });
    // Its first message asks for the rules (an older host answers it as it always has), saying
    // which browser this is as every message does (native()).
    const first = (app) => {
      try {
        p.postMessage({ userAgent: navigator.userAgent, brands: app ? [...BRANDS, app] : BRANDS, v: VERSION, id, port: PORT_VERSION, rules: true });
      } catch {}
    };
    APP_NAME.then(first, () => first(null));
  });
  return portOpening;
}

// Whether `sent` fits what the host reads, with the id the port adds: its size in UTF-8, as it
// goes, counted only for a message that may not (a form's large body).
function fitsPort(sent) {
  const s = JSON.stringify(sent);
  if (s.length * 3 + 64 <= PORT_MAX) return true;
  let bytes = 64;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    bytes += c < 0x80 ? 1 : c < 0x800 ? 2 : c >= 0xd800 && c < 0xdc00 ? (i++, 4) : 3;
  }
  return bytes <= PORT_MAX;
}

// A message to the host, its answer within `ms`: on the port when it can, else by itself.
async function hostMessage(sent, ms) {
  if (portUsable() && fitsPort(sent)) {
    try {
      return await portAsk(sent, Date.now() + ms);
    } catch (e) {
      if (!(e && e.portless)) throw e;
    }
  }
  return withTimeout(ext.runtime.sendNativeMessage(HOST, sent), ms);
}

// `sent` on the port, answered by `until` (a time) or rejected "no answer".
async function portAsk(sent, until) {
  let p;
  try {
    p = await openPort();
  } catch (e) {
    // Its host ended as it opened, saying why (DDM quitting): once more, on a new one.
    if (!(e && e.bye)) throw e;
    p = await openPort();
  }
  return new Promise((resolve, reject) => {
    const id = ++portIds;
    const timer = setTimeout(() => {
      portWaiting.delete(id);
      reject(new Error("no answer"));
    }, Math.max(0, until - Date.now()));
    portWaiting.set(id, { resolve, reject, timer, sent, until });
    try {
      p.postMessage({ ...sent, id });
    } catch (e) {
      clearTimeout(timer);
      portWaiting.delete(id);
      reject(e);
    }
  });
}

// One message from the host on the open port: an answer (to the message with its id, which it
// then no longer carries), or a push.
function portMessage(msg) {
  if (!msg || typeof msg !== "object") return;
  if (typeof msg.push === "string") {
    if (msg.push === "bye") portBye = typeof msg.why === "string" ? msg.why : "bye";
    for (const fn of portPushes.get(msg.push) || []) Promise.resolve(msg).then(fn).catch(() => {});
    return;
  }
  const waiting = portWaiting.get(msg.id);
  if (!waiting) return;
  portWaiting.delete(msg.id);
  clearTimeout(waiting.timer);
  const { id, port: version, ...reply } = msg;
  waiting.resolve(reply);
}

// A message of the extension's own on the port (an answer to the host's ask); none when it's
// closed.
function portSend(message) {
  if (!port) return false;
  try {
    port.postMessage(message);
    return true;
  } catch {
    return false;
  }
}

// The port closed after it opened. Ended by the host on purpose (`bye`): what it hadn't answered
// goes again on a new port, and otherwise the next message opens one (DDM quit: its setup may be
// replacing the host's program now, which a host started meanwhile would hold). Dropped by
// itself: what waited fails as a host that exited does, and the port opens again after a while.
function portDropped(p, error) {
  if (port !== p) return;
  port = null;
  for (const fn of portCloses) Promise.resolve().then(fn).catch(() => {});
  const bye = portBye;
  portBye = null;
  const waiting = [...portWaiting.values()];
  portWaiting.clear();
  for (const w of waiting) clearTimeout(w.timer);
  clearTimeout(portRetryTimer);
  if (bye) {
    for (const w of waiting) portAsk(w.sent, w.until).then(w.resolve, w.reject);
    return;
  }
  for (const w of waiting) w.reject(new Error((error && error.message) || "Native host has exited."));
  if (Date.now() - portOpenedAt > PORT_STEADY_MS) portRetry = PORT_RETRY_MS;
  portRetryTimer = setTimeout(reopenPort, portRetry);
  portRetry = Math.min(portRetry * 2, PORT_RETRY_MAX_MS);
}

function reopenPort() {
  if (portUsable() && !port) openPort().catch(() => {});
}

// DDM asks for this browser's cookies for an address now (Refresh download address, a session run
// out mid-download): from the store of the window it came from, never another; none when the
// extension may not read that site.
onPortPush("ask", async (msg) => {
  const ask = msg.cookies;
  if (!ask || typeof ask.url !== "string") return;
  if (!/^https?:/i.test(ask.url) || !(await siteAccess(ask.url))) return void portSend({ re: msg.ask, error: "site-access" });
  const ctx = ask.private ? { incognito: true, storeId: FIREFOX ? "firefox-private" : undefined } : {};
  const { cookies, cookieJar } = await videoCookies(ask.url, ctx);
  portSend({ re: msg.ask, cookies, cookieJar });
});
