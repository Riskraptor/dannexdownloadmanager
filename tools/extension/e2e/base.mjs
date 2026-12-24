// What every part of the browser e2e run (tools/extension/e2e.mjs) shares: where things are,
// the lab's ports, the browsers looked for, waiting and stopping processes, the browsers'
// protocols (DevTools' pipe, WebDriver BiDi), a case skipped.
import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
export const release = process.env.E2E_BIN
  ? path.resolve(process.env.E2E_BIN)
  : path.join(process.env.CARGO_TARGET_DIR ? path.resolve(process.env.CARGO_TARGET_DIR) : path.join(root, "target"), "release");
export const exe = (name) => path.join(release, process.platform === "win32" ? `${name}.exe` : name);
// E2E_WORK: the run's own folder instead (its profiles, the instance's data and downloads).
export const work = process.env.E2E_WORK ? path.resolve(process.env.E2E_WORK) : path.join(root, "target", "e2e");
// The lab's port (E2E_PORT: another, for a run beside one already using 8101), the proxy's next.
export const PORT = Number(process.env.E2E_PORT) || 8101;
export const LAB = `http://127.0.0.1:${PORT}`;
// The proxy case (#42): a proxy on 127.0.0.1 that alone knows the name lab.mdm.test (the lab
// server), standing for a VPN extension's proxy.
export const PROXY_PORT = PORT + 1;
export const PROXY_HOST = "lab.mdm.test";
export const proxyLog = [];
// The same proxy as a PAC script (Chromium's case: inline, or by its address on that proxy).
export const PAC = `function FindProxyForURL(url, host) { return host === "${PROXY_HOST}" ? "PROXY 127.0.0.1:${PROXY_PORT}" : "DIRECT"; }`;
// The extension's own address in Firefox (moz-extension://UUID/), fixed in the test profile so
// its pages (the status and options pages) can be opened in a tab.
export const FIREFOX_ID = "integration@dannexdownloadmanager.com";
// The extensions the browsers load: pack.ps1's, or their copies for E2E_HOST_NAME (testHost).
export let chromiumExtension = path.join(root, "target", "extension", "chromium");
export let firefoxExtension = { type: "archivePath", path: path.join(root, "target", "extension", "ddm-firefox.xpi") };
// run() sets them for E2E_HOST_NAME's copies (a module can't assign another's bindings).
export const setChromiumExtension = (v) => (chromiumExtension = v);
export const setFirefoxExtension = (v) => (firefoxExtension = v);
export const FIREFOX_UUID = "5d0c3b8e-7a51-4c1e-9f0a-38e2c4a1d7b6";

const pf = process.env.ProgramFiles || "C:\\Program Files";
const pf86 = process.env["ProgramFiles(x86)"] || "C:\\Program Files (x86)";
const local = process.env.LOCALAPPDATA || "";
export const WIN = process.platform === "win32";
export const BROWSERS = WIN
  ? {
      chrome: ["chromium", [`${pf}\\Google\\Chrome\\Application\\chrome.exe`, `${local}\\Google\\Chrome\\Application\\chrome.exe`]],
      brave: ["chromium", [`${pf}\\BraveSoftware\\Brave-Browser\\Application\\brave.exe`, `${local}\\BraveSoftware\\Brave-Browser\\Application\\brave.exe`]],
      edge: ["chromium", [`${pf86}\\Microsoft\\Edge\\Application\\msedge.exe`, `${pf}\\Microsoft\\Edge\\Application\\msedge.exe`]],
      // Helium (#685): installed for the user by its setup, or its zip unpacked anywhere (E2E_HELIUM).
      helium: ["chromium", [process.env.E2E_HELIUM || "", `${local}\\imput\\Helium\\Application\\chrome.exe`].filter(Boolean)],
      firefox: ["firefox", [`${pf}\\Mozilla Firefox\\firefox.exe`, `${pf86}\\Mozilla Firefox\\firefox.exe`]],
      // Firefox's family: the same driver (E2E_WATERFOX: a copy unpacked elsewhere).
      waterfox: ["firefox", [process.env.E2E_WATERFOX || "", `${pf}\\Waterfox\\waterfox.exe`].filter(Boolean)],
    }
  : // Linux (the lab's VM: tools/lab/linux-vm).
    {
      chrome: ["chromium", ["/usr/bin/google-chrome", "/opt/google/chrome/chrome"]],
      brave: ["chromium", ["/usr/bin/brave-browser"]],
      edge: ["chromium", ["/usr/bin/microsoft-edge"]],
      // Helium's .deb (helium-bin), else its tarball or AppImage unpacked anywhere (E2E_HELIUM).
      helium: ["chromium", [process.env.E2E_HELIUM || "", "/usr/bin/helium", "/opt/helium/helium"].filter(Boolean)],
      // A .deb or tarball Firefox; else Ubuntu's Snap.
      firefox: ["firefox", ["/usr/lib/firefox/firefox", "/opt/firefox/firefox", "/snap/bin/firefox"]],
      waterfox: ["firefox", [process.env.E2E_WATERFOX || "", "/usr/lib/waterfox/waterfox", "/opt/waterfox/waterfox"].filter(Boolean)],
    };

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export async function until(what, ms, test) {
  const end = Date.now() + ms;
  for (;;) {
    const v = await test();
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out: ${what}`);
    await sleep(250);
  }
}
// A process and its children, stopped.
export function killPid(pid) {
  if (WIN) return spawnSync("taskkill", ["/T", "/F", "/PID", String(pid)]);
  spawnSync("pkill", ["-KILL", "-P", String(pid)]);
  try {
    process.kill(pid, "SIGKILL");
  } catch {
    // Gone already.
  }
}
export const killTree = (p) => p && p.exitCode === null && killPid(p.pid);
// Every process using a test profile: a browser's launcher may exit and leave the browser (Firefox),
// so its tree is not enough. Only processes naming that folder are stopped.
export function killProfile(profile) {
  if (!WIN) return spawnSync("pkill", ["-KILL", "-f", profile]);
  const folder = profile.replace(/'/g, "''");
  spawnSync("powershell", [
    "-NoProfile",
    "-Command",
    `Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -ne $PID -and $_.CommandLine -and $_.CommandLine.Contains('${folder}') } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`,
  ]);
}

// How long a question to the browser may stay unanswered.
const ANSWER_MS = 180000;

// What was asked of a browser and isn't answered yet, and who hears its events.
class Asked {
  constructor() {
    this.next = 1;
    this.waiting = new Map();
    // Event listeners (`on`): each gets every event {method, params} (Chromium's: sessionId too).
    this.listeners = [];
    this.closed = false;
  }
  on(f) {
    this.listeners.push(f);
  }
  // The browser gone (a case closed it, or it fell over): what was asked and what is asked after
  // that fails, never the run (a write to its closed pipe was an unhandled EPIPE that ended the
  // run before its cleanup; a question it never answered kept the run waiting for ever).
  gone() {
    this.closed = true;
    for (const w of this.waiting.values()) w.reject(new Error(`${w.method}: the browser is gone`));
    this.waiting.clear();
  }
  // The question `write(id)` puts to it, answered through `waiting`.
  ask(method, write) {
    if (this.closed) return Promise.reject(new Error(`${method}: the browser is gone`));
    const id = this.next++;
    write(id);
    return new Promise((resolve, reject) => {
      // A page that hangs (a real site's) answers nothing: its case fails, the run goes on.
      const late = setTimeout(() => this.waiting.delete(id) && reject(new Error(`${method}: no answer in ${ANSWER_MS / 1000} s`)), ANSWER_MS);
      const end = (f) => (x) => (clearTimeout(late), f(x));
      this.waiting.set(id, { resolve: end(resolve), reject: end(reject), method });
    });
  }
}

// Chromium's DevTools protocol over --remote-debugging-pipe (needed to load an extension).
export class Pipe extends Asked {
  constructor(proc) {
    super();
    this.out = proc.stdio[3];
    this.out.on("error", () => this.gone());
    proc.on("exit", () => this.gone());
    let buf = "";
    proc.stdio[4].on("data", (d) => {
      buf += d.toString("utf8");
      let i;
      while ((i = buf.indexOf("\0")) >= 0) {
        const m = JSON.parse(buf.slice(0, i));
        buf = buf.slice(i + 1);
        if (process.env.E2E_DEBUG && m.method) console.error("cdp", m.method, JSON.stringify(m.params).slice(0, 300));
        const w = m.id && this.waiting.get(m.id);
        if (w) {
          this.waiting.delete(m.id);
          m.error ? w.reject(new Error(`${w.method}: ${m.error.message}`)) : w.resolve(m.result);
        } else if (m.method) {
          for (const f of this.listeners) f(m);
        }
      }
    });
  }
  send(method, params = {}, sessionId) {
    return this.ask(method, (id) => this.out.write(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }) + "\0"));
  }
}

// Firefox's WebDriver BiDi over its remote-debugging WebSocket.
export class Bidi extends Asked {
  constructor(ws) {
    super();
    this.ws = ws;
    ws.addEventListener("close", () => this.gone());
    ws.addEventListener("message", (e) => {
      const m = JSON.parse(e.data);
      const w = m.id && this.waiting.get(m.id);
      if (w) {
        this.waiting.delete(m.id);
        m.type === "error" ? w.reject(new Error(`${w.method}: ${m.error} ${m.message}`)) : w.resolve(m.result);
      } else if (m.type === "event") {
        for (const f of this.listeners) f(m);
      }
    });
  }
  send(method, params = {}) {
    return this.ask(method, (id) => this.ws.send(JSON.stringify({ id, method, params })));
  }
}

export class Skip extends Error {}

// Is Internet Download Manager running (E2E_IDM_OK=1)? Even with its 127.0.0.1 exception it takes
// a PDF sent "inline; filename=..." at the network level (the browser gets "204 No Content",
// IDM downloads the file itself), so that case is left out while it runs.
export let idmRunning = false;
export const setIdmRunning = (v) => (idmRunning = v);
