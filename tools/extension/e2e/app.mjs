// ---- the test instance of Dannex Download Manager ----------------------------------------------
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import path from "node:path";
import { exe, work, LAB, WIN, sleep, until, killPid, killTree } from "./base.mjs";

export let data = "";
export let downloads = "";
// The yt-dlp the test instance uses (the streams case), or "" (none found).
export let ytdlp = "";
// The ffmpeg the qualities case needs (E2E_FFMPEG, else one on PATH).
export let ffmpeg = "";

// run() sets them as it starts (a module can't assign another's bindings).
export const setData = (v) => (data = v);
export const setDownloads = (v) => (downloads = v);
export const setYtdlp = (v) => (ytdlp = v);
export const setFfmpeg = (v) => (ffmpeg = v);

export const appExe = exe("dannexdownloadmanager");

// One command to the instance over its channel (ipc.json), its one-line answer.
export function ipc(cmd, dir = data) {
  return new Promise((resolve, reject) => {
    let ep;
    try {
      ep = JSON.parse(fs.readFileSync(path.join(dir, "ipc.json"), "utf8"));
    } catch (e) {
      return reject(e);
    }
    const s = net.connect(ep.port, "127.0.0.1", () => s.write(JSON.stringify({ token: ep.token, ...cmd }) + "\n"));
    let answer = "";
    s.setTimeout(5000, () => s.destroy(new Error("no answer")));
    s.on("data", (d) => (answer += d));
    s.on("end", () => resolve(answer.trim()));
    s.on("error", reject);
  });
}

// The instance's list (the automation API, on in the test settings).
export async function mdmList() {
  const a = JSON.parse(await ipc({ query: "list" }));
  if (!a.downloads) throw new Error(`the automation API: ${JSON.stringify(a)}`);
  return a.downloads;
}

// The running copies of target/release's app (each with its crash monitor, the same program with
// --crash-monitor): [pid, is the monitor]. A headless one (the remote case's server) isn't one.
export function appProcesses() {
  if (!WIN) {
    // /proc: each process's program and arguments.
    const found = [];
    for (const pid of fs.readdirSync("/proc").filter((d) => /^\d+$/.test(d))) {
      try {
        if (fs.readlinkSync(`/proc/${pid}/exe`).replace(/ \(deleted\)$/, "") !== appExe) continue;
        const args = fs.readFileSync(`/proc/${pid}/cmdline`, "utf8").split("\0");
        if (!args.includes("--headless")) found.push([Number(pid), args.includes("--crash-monitor")]);
      } catch {
        // Gone, or another user's.
      }
    }
    return found;
  }
  const p = appExe.replace(/'/g, "''");
  const out = spawnSync(
    "powershell",
    [
      "-NoProfile",
      "-Command",
      `Get-CimInstance Win32_Process -Filter "Name='dannexdownloadmanager.exe'" | Where-Object { $_.ExecutablePath -eq '${p}' -and $_.CommandLine -notlike '*--headless*' } | ForEach-Object { "$($_.ProcessId) $($_.CommandLine -like '*--crash-monitor*')" }`,
    ],
    { encoding: "utf8" },
  ).stdout;
  return out
    .split(/\r?\n/)
    .filter(Boolean)
    .map((l) => l.trim().split(" "))
    .map(([pid, monitor]) => [Number(pid), monitor === "True"]);
}
// Copies that ran before the test (never touched), and so ours.
let before = new Set();
export const setBefore = (v) => (before = v);
export const ourPids = () => appProcesses().map(([pid]) => pid).filter((p) => !before.has(p));
// Our app itself, without its monitor.
export const ourApps = () => appProcesses().filter(([pid, monitor]) => !monitor && !before.has(pid)).map(([pid]) => pid);

export async function startApp() {
  if (ourPids().length) return;
  fs.rmSync(path.join(data, "ipc.json"), { force: true });
  // Real sites need DDM's video helper, which a test copy gets only when told to.
  const env = process.env.E2E_SITES ? { ...process.env, MDM_TEST_FETCH: "1" } : process.env;
  spawn(appExe, [], { env, stdio: "ignore", detached: false });
  // A computer short of memory takes most of a minute (DDM starts again with another renderer).
  await until("the test instance", 90000, () => mdmList().then(() => true, () => false));
}

// Saved and quit through its channel; stopped if it doesn't.
export async function stopApp() {
  if (!ourPids().length) return;
  await ipc({ exit: true }).catch(() => {});
  try {
    await until("the test instance to quit", 15000, () => !ourPids().length);
  } catch {
    for (const pid of ourPids()) killPid(pid);
  }
}

// The download named `file` in DDM's `sub` folder (under the test's Downloads), complete in its
// list and on disk with `size` bytes; its list entry.
export async function arrived(file, size, sub = "Compressed", ms = 45000) {
  const want = path.join(downloads, sub, file);
  let last = null;
  try {
    return await until(`${file} in Dannex Download Manager`, ms, async () => {
      const item = (await mdmList().catch(() => [])).find((d) => d.file === file);
      last = item || last;
      if (item && item.status === "Error") throw new Error(`${file}: DDM's download failed: ${item.error}`);
      if (!item || item.status !== "Complete") return null;
      if (path.resolve(item.path) !== path.resolve(want)) throw new Error(`${file} saved as ${item.path}, not ${want}`);
      return fs.existsSync(want) && fs.statSync(want).size === size && item;
    });
  } catch (e) {
    if (last && !/DDM's download failed|saved as/.test(e.message)) e.message += ` (DDM: ${last.status} ${last.downloaded}/${last.size} ${last.path})`;
    if (!last) {
      const list = await mdmList().catch(() => []);
      e.message += ` (DDM's latest: ${list.slice(-2).map((d) => `${d.file} ${d.status} ${d.path}`).join("; ") || "none"})`;
    }
    throw e;
  }
}

// The lab server's request log for `p` (a path), oldest first.
export async function requests(p) {
  const log = await (await fetch(`${LAB}/_log`)).json();
  return log.filter((e) => e.path === p).sort((a, b) => a.req - b.req);
}
export const clearLog = () => fetch(`${LAB}/_log`, { method: "DELETE" });
export const brief = (e) => `${e.method} ${e.status} ${e.outcome} ${e.range || "-"}`;

// A link on a page, clicked as a user does.
export async function clickLink(t, link) {
  await t.session.navigate(`${LAB}/page?link=${encodeURIComponent(link)}`);
  await t.session.evaluate("document.getElementById('link').click()");
}

// The requests DDM made for `p`: all but the browser's own first one.
export async function mdmRequests(p) {
  const all = await requests(p);
  if (all.length < 2) throw new Error(`${p}: only the browser's request reached the server (${all.map(brief).join("; ")})`);
  return all.slice(1);
}

// ---- another Dannex Download Manager (the remote case, #157) -------------------------------------

// The server the remote case sends downloads to: E2E_REMOTE_URL names one already running (the
// Docker image: E2E_REMOTE_PAIR is a command printing a pairing code, `docker exec mdm
// dannexdownloadmanager-cli pair`, and E2E_REMOTE_DOWNLOADS the folder its downloads land in, as
// seen from here); else target/release's app runs headless here, on 127.0.0.1, with its own data
// and download folders under target/e2e.
const REMOTE_PORT = 18463;
let remote = null;
export async function remoteServer() {
  if (remote) return remote;
  if (process.env.E2E_REMOTE_URL) {
    const cmd = process.env.E2E_REMOTE_PAIR;
    const downloads = process.env.E2E_REMOTE_DOWNLOADS;
    if (!cmd || !downloads) throw new Error("E2E_REMOTE_URL needs E2E_REMOTE_PAIR and E2E_REMOTE_DOWNLOADS");
    const code = async () => {
      const out = spawnSync(cmd, { shell: true, encoding: "utf8" });
      const m = [...String(out.stdout).matchAll(/code (\d{4}) (\d{4})/g)].pop();
      if (!m) throw new Error(`no pairing code from ${cmd}: ${out.stdout}${out.stderr}`);
      return m[1] + m[2];
    };
    remote = { url: process.env.E2E_REMOTE_URL, downloads, code };
    return remote;
  }
  const dir = path.join(work, "remote");
  const rdata = path.join(dir, "data");
  const downloads = path.join(dir, "Downloads");
  fs.mkdirSync(rdata, { recursive: true });
  const args = ["--headless", "--data", rdata, "--downloads", downloads, "--listen", "127.0.0.1", "--port", String(REMOTE_PORT)];
  const proc = spawn(appExe, args, { env: { ...process.env, MDM_DATA_DIR: rdata }, stdio: "ignore", windowsHide: true });
  const code = async () => {
    const a = JSON.parse(await ipc({ pair: true }, rdata));
    if (!a.code) throw new Error(`no pairing code: ${JSON.stringify(a)}`);
    return a.code;
  };
  remote = { url: `https://127.0.0.1:${REMOTE_PORT}/`, downloads, code, proc, data: rdata };
  await until("the headless DDM", 20000, () => code().then(() => true, () => false));
  return remote;
}
export async function stopRemote() {
  if (!remote || !remote.proc) return;
  await ipc({ exit: true }, remote.data).catch(() => {});
  await until("the headless DDM to quit", 15000, () => remote.proc.exitCode !== null).catch(() => killTree(remote.proc));
}
// The file `name` of `size` bytes somewhere in `dir` (a category's folder): its path.
export function findFile(dir, name, size) {
  let entries = [];
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return null;
  }
  for (const e of entries) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) {
      const f = findFile(p, name, size);
      if (f) return f;
    } else if (e.name === name && fs.statSync(p).size === size) return p;
  }
  return null;
}
export const sizeOf = async (url) => Number((await fetch(url, { method: "HEAD" })).headers.get("content-length"));

// The browser kept nothing: its download folder is empty (no .part, no .crdownload, no
// "Unconfirmed", no placeholder). Chromium deletes its working file (`<uuid>.tmp`) on its own
// after the extension cancels its copy, sometimes a second or two later on a busy computer or
// with an older app's host (seen past 5 s while other builds ran): a file still there after 10 s is kept.
export async function keptNothing(dl) {
  await sleep(1000);
  let left = fs.readdirSync(dl);
  for (const end = Date.now() + 9000; left.length && Date.now() < end; left = fs.readdirSync(dl)) await sleep(250);
  if (left.length) throw new Error(`the browser kept: ${left.join(", ")}`);
}
