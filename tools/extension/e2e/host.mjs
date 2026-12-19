// The native host's registration while the run lasts: the registry (Windows) or the manifests
// (Linux, macOS) saved first and put back byte for byte; E2E_HOST_NAME's test host.
import { spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { root, work, FIREFOX_ID, WIN, BROWSERS } from "./base.mjs";

// The registry keys `nmhost --register` and `--unregister` touch (crates/nmhost REGISTRY_KEYS,
// FIREFOX_KEY, CHROME_EXTERNAL_KEY): each browser's host entry and Chrome's external extension,
// per user and for everyone (the latter only read: an installed copy's). [key, 32-bit view].
export const HOST = "com.dannexdownloadmanager.host";
const REG_KEYS = ["HKCU", "HKLM"].flatMap((root) => [
  ...[
    "Software\\Google\\Chrome\\NativeMessagingHosts",
    "Software\\Chromium\\NativeMessagingHosts",
    "Software\\Microsoft\\Edge\\NativeMessagingHosts",
    "Software\\BraveSoftware\\Brave-Browser\\NativeMessagingHosts",
    "Software\\Mozilla\\NativeMessagingHosts",
  ].map((k) => [`${root}\\${k}\\${HOST}`, false]),
  [`${root}\\Software\\Google\\Chrome\\Extensions`, true],
]);

// Linux and macOS: the host's manifests (`<HOST>.json`) in the home folder's browser folders,
// found by a walk (each browser family has its own places: crates/ipc browsers.rs host_dirs),
// as {key: path, bytes}. The walk skips build and package folders.
function manifestFiles() {
  const home = process.env.HOME || "";
  const skip = new Set(["target", "node_modules", ".cargo", ".rustup", ".git", ".cache"]);
  const found = [];
  const walk = (dir, depth) => {
    let entries = [];
    try {
      entries = fs.readdirSync(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const e of entries) {
      const p = path.join(dir, e.name);
      if (e.isDirectory() && !e.isSymbolicLink() && depth < 6 && !skip.has(e.name)) walk(p, depth + 1);
      else if (e.name === `${HOST}.json`) found.push(p);
    }
  };
  walk(home, 0);
  return found;
}
function unixSnapshot(extra = []) {
  return [...new Set([...manifestFiles(), ...extra])].map((key) => ({ key, bytes: fs.existsSync(key) ? fs.readFileSync(key) : null }));
}
// The manifests as they were before the run: each one written since is put back or removed.
function unixRestore(before, written) {
  const was = new Map(before.map((b) => [b.key, b.bytes]));
  const changed = [];
  for (const a of unixSnapshot(written)) {
    const b = was.get(a.key) ?? null;
    if ((a.bytes === null && b === null) || (a.bytes && b && a.bytes.equals(b))) continue;
    changed.push(a.key);
    if (b) fs.writeFileSync(a.key, b);
    else fs.rmSync(a.key, { force: true });
  }
  const again = new Map(unixSnapshot(written).map((a) => [a.key, a.bytes]));
  const differ = [...new Set([...was.keys(), ...again.keys()])].filter((k) => {
    const [x, y] = [was.get(k) ?? null, again.get(k) ?? null];
    return !((x === null && y === null) || (x && y && x.equals(y)));
  });
  return { changed, differ };
}

// Each key's export (reg export: its values, byte for byte), or null when it isn't there.
export function regSnapshot(dir) {
  if (!WIN) return unixSnapshot();
  fs.mkdirSync(dir, { recursive: true });
  return REG_KEYS.map(([key, wow32], i) => {
    const file = path.join(dir, `key${i}.reg`);
    fs.rmSync(file, { force: true });
    const view = wow32 ? ["/reg:32"] : [];
    const r = spawnSync("reg", ["export", key, file, "/y", ...view], { stdio: "ignore" });
    return { key, view, file, bytes: r.status === 0 ? fs.readFileSync(file) : null };
  });
}

// The keys as they were before the run: compared byte for byte; one that differs (per user only,
// never HKLM) is removed and imported again from its copy. With `putBack` false (E2E_HOST_NAME's
// run, which never writes the real name: what differs is an installed copy's own doing, such as its
// update) they are only compared. What was found, for the summary.
export function regRestore(before, dir, written = [], putBack = true) {
  if (!WIN) return unixRestore(before, written);
  const after = regSnapshot(dir);
  const changed = [];
  for (const [i, b] of before.entries()) {
    const a = after[i];
    const same = (a.bytes === null && b.bytes === null) || (a.bytes && b.bytes && a.bytes.equals(b.bytes));
    if (same) continue;
    changed.push(b.key);
    if (!putBack || !b.key.startsWith("HKCU")) continue;
    spawnSync("reg", ["delete", b.key, "/f", ...b.view], { stdio: "ignore" });
    if (b.bytes) spawnSync("reg", ["import", b.file, ...b.view], { stdio: "ignore" });
  }
  const again = changed.length ? regSnapshot(path.join(dir, "again")) : after;
  const differ = before.filter((b, i) => !((again[i].bytes === null && b.bytes === null) || (again[i].bytes && b.bytes && again[i].bytes.equals(b.bytes))));
  return { changed, differ: differ.map((b) => b.key) };
}

// E2E_HOST_NAME=com.mdm.sometest (Windows): the host is registered under that test name only, for
// this run's browsers only (per user), instead of `nmhost --register`'s every browser under the
// real name: a browser you have open never reaches the test's host. The extensions loaded are
// pack.ps1's with that name for their HOST constant (in whichever of their scripts holds it;
// Firefox's family: its folder, as a temporary add-on, with the same add-on ID). Its keys are
// removed at the end. tools/readme/browser-shots.mjs registers its host the same way.
const TEST_HOST_KEYS = {
  chrome: ["Software\\Google\\Chrome\\NativeMessagingHosts"],
  // Brave is built with Chromium's branding: it reads Chromium's key, then Chrome's, as
  // nmhost's REGISTRY_KEYS say; its own key for a build that reads that.
  brave: ["Software\\Chromium\\NativeMessagingHosts", "Software\\Google\\Chrome\\NativeMessagingHosts", "Software\\BraveSoftware\\Brave-Browser\\NativeMessagingHosts"],
  edge: ["Software\\Microsoft\\Edge\\NativeMessagingHosts"],
  // Helium is built with Chromium's branding: it reads Chromium's key, then Chrome's (#685).
  helium: ["Software\\Chromium\\NativeMessagingHosts"],
  // Firefox's forks read Mozilla's key too.
  firefox: ["Software\\Mozilla\\NativeMessagingHosts"],
  waterfox: ["Software\\Mozilla\\NativeMessagingHosts"],
};
// The host registered as `name` for `browsers` (TEST_HOST_KEYS' names), its manifests and the
// extensions' copies in `dir`. Returns the copies to load ({chromium, firefox}: a folder, or null
// for a family not asked for), the keys written, and `remove`, which deletes them and returns the
// ones still there (none).
export function testHost(name, browsers, nmhost, dir = work) {
  if (!WIN) throw new Error("test host: Windows only");
  if (!/^[a-z0-9_]+(\.[a-z0-9_]+)+$/.test(name) || name === HOST) throw new Error(`test host: ${name} isn't a test host name`);
  const other = browsers.filter((b) => !TEST_HOST_KEYS[b]);
  if (other.length) throw new Error(`test host: not for ${other.join(", ")}`);
  // pack.ps1's folder for `kind`, copied with the test host's name for its HOST constant, in
  // every script that holds it (background/core.js today; any of them, wherever it moves).
  const renamedCopy = (kind) => {
    const copy = path.join(dir, `extension-${kind}`);
    fs.rmSync(copy, { recursive: true, force: true });
    fs.cpSync(path.join(root, "target", "extension", kind), copy, { recursive: true });
    const constant = new RegExp(`\\bconst HOST = "${HOST.replace(/\./g, "\\.")}";`, "g");
    let found = 0;
    const walk = (folder) => {
      for (const e of fs.readdirSync(folder, { withFileTypes: true })) {
        const p = path.join(folder, e.name);
        if (e.isDirectory()) walk(p);
        else if (/\.m?js$/.test(e.name)) {
          const code = fs.readFileSync(p, "utf8");
          const renamed = code.replace(constant, () => (found++, `const HOST = ${JSON.stringify(name)};`));
          if (renamed !== code) fs.writeFileSync(p, renamed);
        }
      }
    };
    walk(copy);
    if (!found) throw new Error(`${kind} extension: no script holds its host's name (const HOST = "${HOST}";)`);
    return copy;
  };
  const kinds = new Set(browsers.map((b) => BROWSERS[b][0]));
  const manifests = {};
  const copies = { chromium: null, firefox: null };
  const write = (kind, more) => {
    const file = path.join(dir, "host", `${name}.${kind}.json`);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, JSON.stringify({ name, description: "Dannex Download Manager (test)", path: nmhost, type: "stdio", ...more }, null, 2));
    manifests[kind] = file;
  };
  if (kinds.has("chromium")) {
    const copy = renamedCopy("chromium");
    // The unpacked extension's ID, from its manifest's key (as Chromium makes it).
    const key = JSON.parse(fs.readFileSync(path.join(copy, "manifest.json"), "utf8")).key;
    const hex = crypto.createHash("sha256").update(Buffer.from(key, "base64")).digest("hex").slice(0, 32);
    const id = [...hex].map((c) => String.fromCharCode(97 + parseInt(c, 16))).join("");
    write("chromium", { allowed_origins: [`chrome-extension://${id}/`] });
    copies.chromium = copy;
  }
  if (kinds.has("firefox")) {
    const copy = renamedCopy("firefox");
    const id = JSON.parse(fs.readFileSync(path.join(copy, "manifest.json"), "utf8")).browser_specific_settings.gecko.id;
    if (id !== FIREFOX_ID) throw new Error(`the Firefox add-on's ID is ${id}, not ${FIREFOX_ID}`);
    write("firefox", { allowed_extensions: [id] });
    copies.firefox = copy;
  }
  // One key per registry place the run's browsers read (Firefox and its forks share one).
  const entries = [...new Map(browsers.flatMap((b) => TEST_HOST_KEYS[b].map((k) => [`HKCU\\${k}\\${name}`, manifests[BROWSERS[b][0]]]))).entries()];
  const keys = entries.map(([k]) => k);
  const there = (k) => spawnSync("reg", ["query", k], { stdio: "ignore" }).status === 0;
  for (const k of keys) if (there(k)) throw new Error(`${k} is there already: not touching it`);
  for (const [k, file] of entries) {
    if (spawnSync("reg", ["add", k, "/ve", "/t", "REG_SZ", "/d", file, "/f"], { stdio: "ignore" }).status !== 0) {
      for (const [added] of entries) spawnSync("reg", ["delete", added, "/f"], { stdio: "ignore" });
      throw new Error(`reg add ${k}`);
    }
  }
  return {
    keys,
    ...copies,
    // Removed; the ones still there after (none).
    remove: () => {
      for (const k of keys) spawnSync("reg", ["delete", k, "/f"], { stdio: "ignore" });
      return keys.filter(there);
    },
  };
}
