// ---- the test instance's windows (Windows) ----------------------------------------------------
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { root, work, LAB, WIN, until, Skip } from "./base.mjs";
import { ourApps, clearLog, data } from "./app.mjs";

// Elsewhere they are not read (Win32 and UI Automation): the cases that need them are skipped.
export const NO_UIA = "the app's windows are read through UI Automation (Windows only)";

// Its windows: titles, closing the one titled `close`, and those that show on a screen. Collected
// in C#: what a PowerShell callback prints is lost.
export function appWindows(pid, close = "", onScreen = false) {
  if (!WIN) throw new Skip(NO_UIA);
  const script = `
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class W {
  public delegate bool P(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] static extern bool EnumWindows(P f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  public static List<string> Of(uint pid, string close, bool onScreen) {
    var r = new List<string>();
    int sx = GetSystemMetrics(76), sy = GetSystemMetrics(77), sw = GetSystemMetrics(78), sh = GetSystemMetrics(79);
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid && IsWindowVisible(h)) { var sb = new StringBuilder(256); GetWindowText(h, sb, 256);
        var t = sb.ToString(); R rc; GetWindowRect(h, out rc);
        bool seen = rc.Rt > sx && rc.L < sx + sw && rc.B > sy && rc.T < sy + sh && rc.Rt > rc.L && rc.B > rc.T;
        if (t.Length > 0 && (!onScreen || seen)) { r.Add(t); if (t == close) PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero); } }
      return true; }, IntPtr.Zero);
    return r;
  }
}
"@
[W]::Of(${pid}, '${close.replace(/'/g, "''")}', $${onScreen})`;
  return spawnSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).stdout.split(/\r?\n/).filter(Boolean);
}

// The address in the Download video window's "Page address" box, read through UI Automation
// (the app's windows have AccessKit adapters, also off the screens); null while it isn't open.
export function videoAddress(pid, field = "Page address") {
  if (!WIN) throw new Skip(NO_UIA);
  const script = `
Add-Type -AssemblyName UIAutomationClient; Add-Type -AssemblyName UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]
$pid_ = New-Object System.Windows.Automation.PropertyCondition($A::ProcessIdProperty, ${pid})
$edit = New-Object System.Windows.Automation.AndCondition(
  (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, [System.Windows.Automation.ControlType]::Edit)),
  (New-Object System.Windows.Automation.PropertyCondition($A::NameProperty, '${psq(appText(field))}')))
foreach ($w in $A::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, $pid_)) {
  $e = $w.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $edit)
  if ($e) { 'ADDRESS ' + $e.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value; break }
}`;
  const out = spawnSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).stdout;
  const m = /^ADDRESS (.*)$/m.exec(out);
  return m ? m[1].trim() : null;
}

// DDM's text in the app's language (E2E_LANG): its catalog's row for the English, which window
// titles and UI Automation names are made of; the English when the catalog lacks it.
let appCatalog;
function appText(en) {
  if (!appCatalog) {
    appCatalog = new Map();
    const lang = (process.env.E2E_LANG || "en").toLowerCase();
    const file = path.join(root, "i18n", `${lang}.tsv`);
    if (lang !== "en" && fs.existsSync(file)) {
      for (const line of fs.readFileSync(file, "utf8").split(/\r?\n/)) {
        const [ctx, source, text] = line.split("\t");
        if (!line.startsWith("#") && !ctx && source && text) appCatalog.set(source, text);
      }
    }
  }
  return appCatalog.get(en) || en;
}
const psq = (s) => s.replace(/'/g, "''");
// A window's title: right to left, in an embedding (i18n::window_title).
const appTitle = (en) => (/^(ar|he|fa|ur)\b/i.test(process.env.E2E_LANG || "") ? `\u202b${appText(en)}\u202c` : appText(en));
export const VIDEO_WINDOW = appTitle("Download video from a page");
// Where a social site's post goes instead (one that may hold several photos and videos: DDM
// looks for each there), its address in "Post address".
export const POST_WINDOW = appTitle("Download a post");

// Whether the Download video window's "Download Now" is enabled: yt-dlp looked the address up
// and offered something to download (#155). null while the window isn't open. With `press`, it is
// pressed once enabled: whether it was.
function videoReady(pid, press = false) {
  return windowReady(pid, "Page address", "Download Now", press);
}

// The Download File Info window a quality picked in the browser opens: whether its Start Download
// is enabled (the window with a "File name" box); null while it isn't open. With `press`, as above.
export const FILE_INFO_WINDOW = appTitle("Download File Info");
export function fileInfoReady(pid, press = false) {
  return windowReady(pid, "File name", "Start Download", press);
}

// The window of DDM's with a text box named `box`: whether its `button` is enabled.
function windowReady(pid, box, button, press) {
  if (!WIN) throw new Skip(NO_UIA);
  const script = `
Add-Type -AssemblyName UIAutomationClient; Add-Type -AssemblyName UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]
$pid_ = New-Object System.Windows.Automation.PropertyCondition($A::ProcessIdProperty, ${pid})
$now = New-Object System.Windows.Automation.AndCondition(
  (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)),
  (New-Object System.Windows.Automation.PropertyCondition($A::NameProperty, '${psq(appText(button))}')))
$edit = New-Object System.Windows.Automation.AndCondition(
  (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, [System.Windows.Automation.ControlType]::Edit)),
  (New-Object System.Windows.Automation.PropertyCondition($A::NameProperty, '${psq(appText(box))}')))
# The window's accessible root is named after the app, not its title: the one with that box.
foreach ($w in $A::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, $pid_)) {
  if (-not $w.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $edit)) { continue }
  $b = $w.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $now)
  if ($b) { 'READY ' + $b.Current.IsEnabled; ${press ? "if ($b.Current.IsEnabled) { $b.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke(); 'PRESSED' }; " : ""}break }
}`;
  const out = spawnSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).stdout;
  if (press) return /^PRESSED$/m.test(out);
  const m = /^READY (\w+)$/m.exec(out);
  return m ? m[1] === "True" : null;
}

// #155: a stream handed over by `trigger` (the button over the player, the right-click menu)
// reaches the Download video window as its manifest, which is read (Download Now enabled) with
// the page's cookie and the page as referrer, or from the playlists the extension handed over:
// by DDM itself (its log says so), else by yt-dlp. Before, a player playing from a blob: sent
// the page itself, and yt-dlp, not knowing the site, answered "Unsupported URL". The window's
// address, and who read it.
export async function streamLookedUp(trigger, manifest, page, cookie) {
  const pid = appPid();
  const logged = () => {
    try {
      return fs.readFileSync(path.join(data, "logs", "ddm.log"), "utf8");
    } catch {
      return "";
    }
  };
  const logAt = logged().length;
  appWindows(pid, VIDEO_WINDOW);
  await until("the Download video window closed", 5000, () => !appWindows(pid).includes(VIDEO_WINDOW));
  await clearLog();
  await trigger();
  await until("the Download video window", 15000, () => appWindows(pid).includes(VIDEO_WINDOW)).catch(async (e) => {
    const asked = (await (await fetch(`${LAB}/_log`)).json()).map((x) => `${x.path} ${x.status}`);
    throw new Error(`${e.message} (the lab saw: ${asked.join(", ") || "nothing"})`);
  });
  const address = await until("the Download video window's address", 20000, () => videoAddress(pid)).catch((e) => {
    // What the window showed, for the report (PrintWindow: off the screens too).
    const shot = path.join(work, `video-window-${Date.now()}.png`);
    spawnSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(root, "tools", "lab", "cap-own.ps1"), "-ProcessId", String(pid), "-Title", VIDEO_WINDOW, "-Out", shot]);
    e.message += fs.existsSync(shot) ? ` (the window: ${shot})` : " (no capture)";
    throw e;
  });
  // The reader's requests (DDM's or yt-dlp's) carry the page as referrer (the extension's own
  // fetch of a manifest, to know a stream served without its type, doesn't).
  const asked = async () => (await (await fetch(`${LAB}/_log`)).json()).filter((e) => e.referer === page);
  let ready = false;
  try {
    ready = await until("the stream read (Download Now enabled)", 45000, () => videoReady(pid));
  } catch (e) {
    const got = await asked();
    throw new Error(`${e.message}; the window got ${address}; the lab was asked for ${got.map((x) => `${x.path} ${x.status}`).join(", ") || "nothing"}`);
  } finally {
    appWindows(pid, VIDEO_WINDOW);
  }
  const got = await asked();
  // The address with its query: #171's master and variants share one path.
  const full = (x) => `${x.path}${x.query ? `?${x.query}` : ""}`;
  const first = got.find((x) => full(x) === manifest);
  const log = logged().slice(logAt);
  // The playlists the page's player read, handed over by the extension (read again in the
  // player's frame): DDM reads those and asks the server for none. Handed over earlier in the
  // run (the button before the menu, the same stream), the app still has them: no new line.
  const handed = /The browser handed over [1-9]\d* stream playlist/.test(logged());
  if (!first && !handed) throw new Error(`nothing asked for ${manifest} as the page, nor handed over: ${got.map(full).join(", ")}`);
  if (got.some((x) => x.path === "/page")) throw new Error("the page was read too");
  if (first && !(first.cookie || "").includes(cookie)) throw new Error(`${manifest} without the cookie ${cookie}: ${first.cookie}`);
  const by = /Download video: read by DDM in \d+ ms, no yt-dlp/.test(log) ? "DDM itself" : "yt-dlp";
  return `${address.replace(LAB, "")} read by ${by}${ready ? "" : "?"} (${first ? "cookie, referrer" : "the playlists the browser handed over"})`;
}
export const appPid = () => {
  const [pid] = ourApps();
  if (!pid) throw new Error("the test instance isn't running");
  return pid;
};
