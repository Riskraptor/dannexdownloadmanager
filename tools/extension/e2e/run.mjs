// The run: the test instance set up, each browser started with the extension, every case run in
// it, the registration put back, the results.
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { exe, work, PORT, LAB, setChromiumExtension, setFirefoxExtension, WIN, BROWSERS, sleep, until, killPid, killTree, Skip, idmRunning, setIdmRunning } from "./base.mjs";
import { chromium } from "./chromium.mjs";
import { firefox } from "./firefox.mjs";
import { data, downloads, setData, setDownloads, setYtdlp, setFfmpeg, appExe, appProcesses, setBefore, ourPids, startApp, stopApp, clearLog, stopRemote } from "./app.mjs";
import { startProxy } from "./proxy.mjs";
import { DOWNLOAD_CASES } from "./cases/downloads.mjs";
import { PLAYER_CASES } from "./cases/players.mjs";
import { MEDIA_CASES } from "./cases/media.mjs";
import { EXTENSION_CASES } from "./cases/extension.mjs";
import { STREAM_CASES } from "./cases/streams.mjs";
import { CATCH_CASES } from "./cases/catching.mjs";
import { LINE_CASES } from "./cases/line.mjs";
import { PAGEDATA_CASES } from "./cases/pagedata.mjs";
import { PLAYERS_LAB_CASES } from "./cases/playerslab.mjs";
import { INSTANT_CASES } from "./cases/instant.mjs";
import { LIST_CASES } from "./cases/lists.mjs";
import { TAB_CASES } from "./cases/tabs.mjs";
import { HOST, regSnapshot, regRestore, testHost } from "./host.mjs";

// Known product bugs: a case listed here still runs, and its failure is reported as BUG (with
// what was found) instead of FAILED. Key: "case" or "browser:case".
// A product failure known and not fixed yet, by case ("browser:case" or "case"): listed as BUG
// (still failing the run) rather than FAILED.
const KNOWN_BUGS = {};

// Every case, in the order they run.
const CASES = { ...DOWNLOAD_CASES, ...PLAYER_CASES, ...MEDIA_CASES, ...STREAM_CASES, ...CATCH_CASES, ...LINE_CASES, ...PAGEDATA_CASES, ...INSTANT_CASES, ...LIST_CASES, ...TAB_CASES, ...PLAYERS_LAB_CASES, ...EXTENSION_CASES };

export async function run() {
  const args = process.argv.slice(2);
  const only = (args.find((a) => a.startsWith("--only=")) || "").slice(7).split(",").filter(Boolean);
  const wanted = args.filter((a) => !a.startsWith("--"));
  const names = (wanted.length ? wanted : Object.keys(BROWSERS)).filter((n) => {
    if (!BROWSERS[n]) throw new Error(`unknown browser ${n}`);
    return wanted.length || BROWSERS[n][1].some((p) => fs.existsSync(p));
  });
  for (const c of only) if (!CASES[c]) throw new Error(`unknown case ${c} (${Object.keys(CASES).join(", ")})`);
  // IDM's browser integration takes browsers' downloads at the network level (the browser gets
  // "204 No Content"): it would take the test's files and show its own windows. E2E_IDM_OK=1 when
  // IDM leaves 127.0.0.1 alone (an exception for it in its options). E2E_IDM_FRESH=1 to run
  // anyway: the browsers here start with new profiles of their own, holding DDM's extension only,
  // so IDM's own extension is in none of them; what IDM still takes without it fails its case.
  if (process.platform === "win32") {
    const idm = spawnSync("tasklist", ["/FI", "IMAGENAME eq IDMan.exe", "/NH"], { encoding: "utf8" }).stdout;
    setIdmRunning(/IDMan\.exe/i.test(idm));
    const allowed = process.env.E2E_IDM_OK === "1" || process.env.E2E_IDM_FRESH === "1";
    if (idmRunning && !allowed) {
      throw new Error(
        "Internet Download Manager is running: quit it first (it takes the browsers' downloads), or set E2E_IDM_OK=1 if it leaves 127.0.0.1 alone, or E2E_IDM_FRESH=1 to run anyway (the test's fresh browser profiles hold no IDM extension; a case IDM still takes fails)",
      );
    }
    if (idmRunning) console.error(`Internet Download Manager runs: going on (${process.env.E2E_IDM_OK === "1" ? "E2E_IDM_OK" : "E2E_IDM_FRESH"}); fresh profiles, no IDM extension in them`);
  }
  for (const p of [appExe, exe("dannexdownloadmanager-nmhost"), exe("labserver")]) {
    if (!fs.existsSync(p)) throw new Error(`build it first: ${p}`);
  }
  const t0 = Date.now();
  fs.rmSync(work, { recursive: true, force: true });
  setData(path.join(work, "data"));
  setDownloads(path.join(work, "Downloads"));
  fs.mkdirSync(data, { recursive: true });
  // Captured downloads start at once (no Download File Info) into folders under target/e2e; the
  // automation API answers what the list holds.
  const dirs = ["General", "Compressed", "Documents", "Music", "Programs", "Video", "Torrents"].map((c) => [
    c,
    c === "General" ? downloads : path.join(downloads, c),
  ]);
  fs.writeFileSync(
    path.join(data, "downloads.json"),
    JSON.stringify({
      next_id: 1,
      items: [],
      version: 2,
      settings: {
        // The app in the browser's language for screenshots (E2E_LANG), dark with E2E_DARK=1.
        language: (process.env.E2E_LANG || "en").toLowerCase(),
        language_asked: true,
        ...(process.env.E2E_DARK === "1" ? { always_dark: true } : process.env.E2E_DARK === "0" ? { dark_mode_support: false } : {}),
        extension_never_ask: true,
        show_start_dialog: false,
        automation_api: true,
        // The default types plus XZ, for the proxy case (a type other download managers leave alone).
        auto_types: "3GP 7Z AAC ACE AIF APK ARJ ASF AVI BIN BZ2 EXE GZ GZIP IMG ISO LZH M4A M4V MKV MOV MP3 MP4 MPA MPE MPEG MPG MSI MSU OGG OGV PDF PLJ PPS PPT QT R0* R1* RA RAR RM RMVB SEA SIT SITX TAR TIF TIFF WAV WMA WMV XZ Z ZIP",
        category_dirs: dirs,
      },
    }),
  );
  // A yt-dlp for the streams case (#155): E2E_YTDLP, else one on PATH, chosen as the person's
  // own copy (Helpers: <data>/tools/programs.json), so nothing is downloaded.
  const found = process.env.E2E_YTDLP || spawnSync(process.platform === "win32" ? "where" : "which", ["yt-dlp"], { encoding: "utf8" }).stdout.split(/\r?\n/)[0];
  const version = found && fs.existsSync(found) ? spawnSync(found, ["--version"], { encoding: "utf8" }).stdout.trim() : "";
  // An ffmpeg for the qualities case (streams with their sound apart are merged): E2E_FFMPEG,
  // else one on PATH, chosen the same way.
  const where = (name) => spawnSync(process.platform === "win32" ? "where" : "which", [name], { encoding: "utf8" }).stdout.split(/\r?\n/)[0];
  const ffFound = process.env.E2E_FFMPEG || where("ffmpeg");
  const ffVersion = ffFound && fs.existsSync(ffFound) ? (/ffmpeg version (\S+)/.exec(spawnSync(ffFound, ["-version"], { encoding: "utf8" }).stdout) || [])[1] || "" : "";
  const programs = {};
  if (version) {
    setYtdlp(found);
    programs["yt-dlp"] = { version, exe: found };
  }
  if (ffVersion) {
    setFfmpeg(ffFound);
    programs.ffmpeg = { version: ffVersion, exe: ffFound };
  }
  if (Object.keys(programs).length) {
    fs.mkdirSync(path.join(data, "tools"), { recursive: true });
    fs.writeFileSync(path.join(data, "tools", "programs.json"), JSON.stringify(programs));
  }
  // The browsers pass these on to the host, and the host to an app it starts.
  process.env.MDM_DATA_DIR = data;
  process.env.MDM_OFFSCREEN = "1";
  // The host lists the lab as a site whose API answers the extension reads (the pagedata case).
  process.env.MDM_PAGE_DATA_LAB = "1";

  setBefore(new Set(appProcesses().map(([pid]) => pid)));
  const server = spawn(exe("labserver"), ["--bind", `127.0.0.1:${PORT}`], { stdio: "ignore", windowsHide: true });
  const proxy = startProxy();
  const nmhost = exe("dannexdownloadmanager-nmhost");
  const results = [];
  let regBefore = null;
  let regCheck = null;
  let written = [];
  // This run ran `nmhost --register` under the real name: only then is it unregistered at the end
  // (a run stopped before, e.g. by an installed copy's registration, must leave that one alone).
  let registered = false;
  // E2E_HOST_NAME's registration (testHost), and what was left of it at the end.
  let test = null;
  let testLeft = [];
  try {
    await until("the lab server", 10000, () => fetch(`${LAB}/`).then((r) => r.ok, () => false));
    // An installed Dannex Download Manager's registration is never replaced or removed.
    // Linux and macOS: its manifests (files) are put back byte for byte at the end, so a lab
    // machine's (E2E_REPLACE_HOST=1) may be replaced while the run lasts. E2E_HOST_NAME never
    // touches the real name (testHost), so it runs beside an installed copy.
    const key = "HKCU\\Software\\Google\\Chrome\\NativeMessagingHosts\\com.dannexdownloadmanager.host";
    const installed = WIN ? spawnSync("reg", ["query", key], { stdio: "ignore" }).status === 0 : regSnapshot().some((m) => m.bytes) && process.env.E2E_REPLACE_HOST !== "1";
    if (installed && !process.env.E2E_HOST_NAME) {
      throw new Error("Dannex Download Manager's host is already registered (an installed copy): not touching it (E2E_HOST_NAME runs beside it)");
    }
    regBefore = regSnapshot(path.join(work, "registry", "before"));
    if (process.env.E2E_HOST_NAME) {
      test = testHost(process.env.E2E_HOST_NAME, names, nmhost);
      if (test.chromium) setChromiumExtension(test.chromium);
      if (test.firefox) setFirefoxExtension({ type: "path", path: test.firefox });
    } else {
      registered = true;
      const reg = spawnSync(nmhost, ["--register"], { encoding: "utf8" });
      // Where it wrote (Linux, macOS), for the restore.
      written = [...(reg.stdout || "").matchAll(/^registered \S+ in (.+)$/gm)].map((m) => path.join(m[1].trim(), `${HOST}.json`));
      if (reg.status !== 0) throw new Error(`nmhost --register: ${reg.stderr || reg.stdout}`);
    }
    for (const name of names) {
      const [kind, candidates] = BROWSERS[name];
      const bin = candidates.find((p) => fs.existsSync(p));
      // A Snap (Ubuntu's Firefox) reads its profile only from its own folder, and starts the host
      // through the desktop portal, without the browser's environment (MDM_DATA_DIR): the host
      // would reach this computer's own DDM, not the test instance, so only the remote case runs.
      const snap = Boolean(bin) && bin.startsWith("/snap/");
      const profile = snap ? path.join(process.env.HOME, "snap", name, "common", "mdm-e2e-profile") : path.join(work, `profile-${name}`);
      const dl = path.join(work, `browser-${name}`);
      fs.rmSync(profile, { recursive: true, force: true });
      fs.mkdirSync(profile, { recursive: true });
      fs.mkdirSync(dl, { recursive: true });
      // Linux: with --user-data-dir, Chromium reads the host's manifest from that folder.
      const chromiumManifest = written.find((w) => !/mozilla/i.test(w));
      if (!WIN && kind === "chromium" && chromiumManifest) {
        fs.mkdirSync(path.join(profile, "NativeMessagingHosts"), { recursive: true });
        fs.copyFileSync(chromiumManifest, path.join(profile, "NativeMessagingHosts", `${HOST}.json`));
      }
      const started = Date.now();
      let session;
      try {
        if (!bin) throw new Error("not installed");
        await startApp();
        // The extension, installed, asked the host for the rules: the host notes the browser in
        // extension-seen (by the name Options gives it).
        const seen = path.join(data, "extension-seen");
        fs.rmSync(seen, { force: true });
        let seenAs = "";
        // E2E_OLD_APP=1: an app older than extension-seen (0.2.4, for the compatibility runs:
        // a new extension with a released app): the extension is given time to reach it instead.
        const ready = () =>
          snap
            ? sleep(3000).then(() => (seenAs = "(a Snap: not this test's instance; only the remote case runs)"))
            : process.env.E2E_OLD_APP
            ? sleep(8000).then(() => (seenAs = "(an older app: not reported)"))
            : until(`${name}'s extension reaching the host`, 20000, () => {
            try {
              seenAs = fs.readFileSync(seen, "utf8").split("\t")[0];
              return seenAs;
            } catch {
              return false;
            }
          }).then(() => sleep(300)); // its answer stored
        session = await (kind === "firefox" ? firefox : chromium)(bin, profile, dl, `${LAB}/page?link=none`, ready);
        const t = { name, kind, session, dl, snap, last: name === names[names.length - 1], ua: await session.evaluate("navigator.userAgent") };
        // Firefox's family: whether it asks what to do with each new type (E2E_FIREFOX_ASK).
        const asks = session.inBrowser
          ? `, asks for new types: ${await session.inBrowser(`Services.prefs.getBoolPref("browser.download.always_ask_before_handling_new_types", false)`)}`
          : "";
        results.push([name, "browser", "ok", `${kind} ${session.major} (to DDM: ${seenAs}), extension ${session.extension}${asks}`, Date.now() - started]);
        for (const [label, fn] of Object.entries(CASES)) {
          if (only.length && !only.includes(label)) continue;
          const at = Date.now();
          try {
            if (snap && label !== "remote") throw new Skip("a Snap browser starts the host without the test's environment");
            await startApp();
            await clearLog();
            const detail = await fn(t);
            results.push([name, label, "ok", detail || "", Date.now() - at]);
          } catch (e) {
            const bug = KNOWN_BUGS[`${name}:${label}`] || KNOWN_BUGS[label];
            const status = e instanceof Skip ? "skipped" : bug ? "BUG" : "FAILED";
            if (process.env.E2E_STACK && !(e instanceof Skip)) console.error(e.stack);
            results.push([name, label, status, bug ? `${bug} -- ${e.message}` : e.message, Date.now() - at]);
            // What the browser kept, so the next case starts clean.
            for (const f of fs.readdirSync(dl)) fs.rmSync(path.join(dl, f), { force: true, recursive: true });
          }
          console.error(`  ${name} ${label}: ${results[results.length - 1][2]}`);
          // E2E_DEBUG: what the extension did (Chromium).
          if (session.trace && process.env.E2E_DEBUG) console.error(`${name} ${label} trace:`, await session.trace());
        }
      } catch (e) {
        results.push([name, "browser", "FAILED", e.message, Date.now() - started]);
      } finally {
        if (session) session.close();
        if (snap) fs.rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
      }
    }
  } finally {
    if (test) testLeft = test.remove();
    else if (registered) spawnSync(nmhost, ["--unregister"]);
    if (regBefore) regCheck = regRestore(regBefore, path.join(work, "registry", "after"), written, !test);
    await stopApp().catch(() => {});
    await stopRemote().catch(() => {});
    for (const pid of ourPids()) killPid(pid);
    killTree(server);
    proxy.close();
  }
  for (const [name, label, status, detail, ms] of results) {
    console.log(`${name.padEnd(8)} ${label.padEnd(9)} ${status.padEnd(8)} ${(ms / 1000).toFixed(1).padStart(5)}s  ${detail}`);
  }
  if (regCheck) {
    const kept = regBefore.filter((b) => b.bytes).map((b) => b.key);
    console.log(
      regCheck.differ.length
        ? `${WIN ? "registry" : "host manifests"}: DIFFERS after the run: ${regCheck.differ.join(", ")}`
        : `${WIN ? "registry" : "host manifests"}: ${regBefore.length} ${WIN ? "keys" : "files"} byte-identical to before the run${regCheck.changed.length ? ` (put back: ${regCheck.changed.join(", ")})` : ""}; present before: ${kept.join(", ") || "none"}`,
    );
  }
  if (test) console.log(testLeft.length ? `test host: STILL REGISTERED: ${testLeft.join(", ")}` : `test host: ${test.keys.join(", ")} registered for the run, removed`);
  console.log(`total ${((Date.now() - t0) / 1000).toFixed(0)}s`);
  if (results.some((r) => r[2] === "FAILED" || r[2] === "BUG") || (regCheck && regCheck.differ.length) || testLeft.length) process.exit(1);
}
