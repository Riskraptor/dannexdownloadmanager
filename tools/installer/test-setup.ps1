# The Windows setup installed and removed for real, every choice and path, without touching the
# installed Dannex Download Manager: tools/installer/mdm.iss's test build (/DTestBuild=<work>) has
# its own AppId, name, install, Start menu and desktop folders, registry names, browser host name,
# keychain entries and data folder, all under or named for the work folder. It runs on a Windows
# desktop of its own (CreateDesktop), with DDM off the screens (MDM_OFFSCREEN): nothing shows on
# the person's desktop, nothing takes its focus or what they type.
#
#   tools\installer\test-setup.ps1 -Bin <release programs> [-OldBin <older release's programs>]
#       [-OldVersion 2.0.1] [-Tools <a tools folder with ffmpeg and yt-dlp>] [-Work <folder>]
#       [-Helpers <the helpers to ship>] [-Only fresh,upgrade-old,...] [-NoBuild]
#       [-Shots <folder> [-Langs en,de,ar]]
#
# -Bin: this checkout's release programs (cargo build --release -p mdm-app -p mdm-nmhost -p mdm-cli
# -p mdm-mcp, as tools\installer\build.ps1 builds them; the extension packed by
# tools\extension\pack.ps1). -OldBin: an earlier release's four programs (its x64 zip, or copied
# from an installed copy) for the upgrade over a running older DDM; its setup registers no browser
# host (/DOldPrograms: those programs don't know the test's host name). -Tools: copied into the
# test's data folder so the helpers step has nothing (or only yt-dlp) to download. -Helpers: the
# folder the built program's --ship-helpers filled (build.ps1's <target>\ship-helpers), for the
# "shipped" scenario; the other test setups are built without helpers, to test the setup's step
# that gets them (a copy without them: an update program run on its own). -Work (default
# C:\ddm-setup-test\run) is emptied first; its name must contain "setup-test".
#
# Run it as a program of your own session: started from a packaged (MSIX) app's terminal, Windows
# keeps that terminal's AppData and HKCU writes apart from everyone else's, and what this checks
# (registry, a DDM started elsewhere) reads differently there.
#
# Scenarios (each prints PASS or FAIL; the script exits with 1 when one fails):
#   fresh           first install, silent, every choice: programs, Start menu and desktop
#                   shortcuts, start with Windows, .torrent and magnet classes, the browser host,
#                   the installer's language; a silent uninstall removes them and keeps the list
#   none            silent, no choice ticked: none of them is written
#   upgrade-old     (-OldBin) over a running older DDM: a download added while it runs is in the
#                   saved list, it quits before its files are replaced, no Restart Manager, exit 0
#   upgrade-new     the same over a running DDM of this build (its exit event; same version: a
#                   repair)
#   relaunch        Update now's way: /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /relaunch=1, with
#                   the copy's folder and install mode, while DDM quits by itself: installed, DDM
#                   started again with /updated, list kept
#   downgrade       (-OldBin) the older setup over this build: the older programs and version, the
#                   list kept; then this build's again over it
#   wizard          interactive, DDM running, every choice: "Closing applications..." then no
#                   Restart Manager page; the helpers step runs with --player and gets what is
#                   missing (online: yt-dlp when -Tools has only ffmpeg); Finished without the
#                   offline note
#   wizard-noplayer interactive, Dannex Player unticked: --install-helpers alone
#   offline         interactive, the network unreachable (a proxy that answers nothing): the
#                   Finished page says some parts finish once online; DDM, started online, gets
#                   the missing helper by itself
#   uninstall-running  silent uninstall while DDM runs: it quits first, files go, list kept
#   uninstall-remove   interactive uninstall, "Also delete your download list" answered Yes: the
#                   data folder and the test's keychain entries go, the user's stay
#   shipped         (-Helpers) interactive and offline, the helpers inside the setup: installed
#                   beside DDM, nothing to get and no offline note; the update program (/DUpdateOnly)
#                   over it keeps them; the uninstall removes them
#   pictures        (-Shots) each wizard page in each of -Langs, light and dark: a first install,
#                   the same setup over a running DDM, and (light) the uninstaller's questions
# Each installs into a folder with spaces and accents in its name, and Windows' list of installed
# apps must name the version just installed.
# After all: the installed DDM's processes, files and registry values are as they were.
param(
  [Parameter(Mandatory)][string]$Bin,
  [string]$OldBin = "",
  [string]$OldVersion = "2.0.1",
  [string]$Tools = "",
  [string]$Work = "C:\ddm-setup-test\run",
  [string]$Helpers = "",
  [string[]]$Only = @(),
  [switch]$NoBuild,
  [string]$Shots = "",
  [string]$Langs = "en",
  # Set by the script itself: this run is the one on its own desktop.
  [switch]$OnDesktop
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)

# Everything runs on a desktop of its own (CreateDesktop), not the one the person at the
# computer uses: a wizard off the screens still took the keyboard's focus there, and what was
# typed went into it. Windows of another desktop never show nor take the focus.
if (-not $OnDesktop) {
  Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class TestDesktop {
  [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
  static extern IntPtr CreateDesktopW(string name, IntPtr dev, IntPtr mode, uint flags, uint access, IntPtr sa);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr h);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
  struct SI { public int cb; public string r; public string desktop; public string title;
    public int x, y, w, h, cx, cy, fill, flags; public short show, r2; public IntPtr r3, i, o, e; }
  [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr process, thread; public int pid, tid; }
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
  static extern bool CreateProcessW(string app, StringBuilder cmd, IntPtr pa, IntPtr ta, bool inherit,
    uint flags, IntPtr env, string dir, ref SI si, out PI pi);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr h, out uint code);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  public static int Run(string desktop, string cmdline) {
    IntPtr d = CreateDesktopW(desktop, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
    if (d == IntPtr.Zero) throw new Exception("CreateDesktop failed: " + Marshal.GetLastWin32Error());
    try {
      var si = new SI(); si.cb = Marshal.SizeOf(si); si.desktop = desktop;
      PI pi;
      // CREATE_NO_WINDOW: no console either.
      if (!CreateProcessW(null, new StringBuilder(cmdline), IntPtr.Zero, IntPtr.Zero, false, 0x08000000,
          IntPtr.Zero, null, ref si, out pi))
        throw new Exception("CreateProcess failed: " + Marshal.GetLastWin32Error());
      WaitForSingleObject(pi.process, 0xFFFFFFFF);
      uint code; GetExitCodeProcess(pi.process, out code);
      CloseHandle(pi.process); CloseHandle(pi.thread);
      return (int)code;
    } finally { CloseDesktop(d); }
  }
}
"@
  $line = "pwsh -NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -OnDesktop"
  foreach ($k in $PSBoundParameters.Keys) {
    $v = $PSBoundParameters[$k]
    if ($v -is [switch]) { if ($v) { $line += " -$k" } }
    elseif ($v -is [array]) { $line += " -$k `"$($v -join ',')`"" }
    else { $line += " -$k `"$v`"" }
  }
  # What it prints (an error that stops it before its log is there too), beside the work folder.
  $out = "$Work.out.txt"
  # A first run: the folder that holds it (the output can't be written where nothing is).
  New-Item -ItemType Directory -Force (Split-Path -Parent $Work) | Out-Null
  $code = [TestDesktop]::Run("ddm-setup-test-$PID", "cmd /c `"$line > `"$out`" 2>&1`"")
  Get-Content (Join-Path $Work "log.txt") -ErrorAction SilentlyContinue
  if ($code) { Get-Content $out -Tail 20 -ErrorAction SilentlyContinue }
  exit $code
}
# "a,b" as one argument (pwsh -File) as well as a list.
$Only = @($Only | ForEach-Object { $_ -split "," } | Where-Object { $_ })
if ((Split-Path -Leaf $Work) -notmatch "setup-test" -and $Work -notmatch "setup-test") {
  throw "-Work must be a folder of its own, named *setup-test*: it is emptied"
}
foreach ($real in $env:APPDATA, $env:LOCALAPPDATA, $env:ProgramFiles) {
  if ($Work.StartsWith($real, [StringComparison]::OrdinalIgnoreCase)) { throw "-Work can't be under $real" }
}
$cargo = Get-Content (Join-Path $root "Cargo.toml") -Raw
$Version = [regex]::Match($cargo, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value

# ---- The test build's names (mdm.iss, #ifdef TestBuild) ------------------------------------------
$App = Join-Path $Work "app é ñ 1"
$Data = Join-Path $Work "data"
$Programs = Join-Path $Work "programs"
$Desktop = Join-Path $Work "desktop"
$Logs = Join-Path $Work "logs"
$Setups = Join-Path $Work "setups"
$Exe = Join-Path $App "dannexdownloadmanager.exe"
$AppName = "Dannex Download Manager Setup Test"
$Uninstall = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{8E0D5A51-3C1B-4B8E-9F60-2D5B0C7A9E14}_is1"
$RunKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$RunValue = "DannexDownloadManagerTestSetup"
$LangKey = "HKCU:\Software\DannexDownloadManagerTestSetup"
$TorrentClass = "HKCU:\Software\Classes\DannexDownloadManagerTestSetup.torrent"
$TorrentExt = "HKCU:\Software\Classes\.ddmtestsetuptorrent"
$MagnetClass = "HKCU:\Software\Classes\ddmtestsetupmagnet"
# DDM in Default apps for torrents (the test build's names, mdm.iss TorrentCaps and the rest).
$MagnetProgId = "HKCU:\Software\Classes\DannexDownloadManagerTestSetup.Magnet"
$TorrentCaps = "HKCU:\Software\DannexDownloadManagerTestSetup\Torrents"
$RegisteredApps = "HKCU:\Software\RegisteredApplications"
$HostName = "com.dannexdownloadmanager.testsetup"
$HostKeys = @("Software\Google\Chrome\NativeMessagingHosts", "Software\Chromium\NativeMessagingHosts",
  "Software\Microsoft\Edge\NativeMessagingHosts", "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts",
  "Software\Mozilla\NativeMessagingHosts")
$KeychainService = "DDM-test-setup"

# Every program this script starts (setups, uninstallers, DDM) inherits these: the test build sets
# them too, for the programs it starts itself.
$env:DDM_DATA_DIR = $Data
$env:MDM_OFFSCREEN = "1"
$env:MDM_KEYCHAIN_SERVICE = $KeychainService
$env:MDM_TEST_RUN_VALUE = $RunValue
$env:MDM_TEST_INSTALL_KEY = "Software\DannexDownloadManagerTestSetup"
$env:MDM_TEST_HOST_NAME = $HostName

# ---- The installed DDM, read before and compared after ---------------------------------------
function Get-RealState {
  $vals = [ordered]@{}
  $read = {
    param($key, $name)
    try { (Get-ItemProperty -LiteralPath $key -ErrorAction Stop).$name } catch { $null }
  }
  $vals["run"] = & $read $RunKey "DannexDownloadManager"
  $vals["magnet"] = & $read "HKCU:\Software\Classes\magnet\shell\open\command" "(default)"
  $vals["torrent-ext"] = & $read "HKCU:\Software\Classes\.torrent" "(default)"
  $vals["torrent-class"] = & $read "HKCU:\Software\Classes\DannexDownloadManager.torrent\shell\open\command" "(default)"
  $vals["install-language"] = & $read "HKCU:\Software\DannexDownloadManager" "InstallLanguage"
  foreach ($k in $HostKeys) { $vals["host $k"] = & $read "HKCU:\$k\com.dannexdownloadmanager.host" "(default)" }
  $vals["chrome-offer"] = (Get-ChildItem "HKCU:\Software\Google\Chrome\Extensions" -ErrorAction SilentlyContinue | ForEach-Object PSChildName) -join ","
  $real = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{CF4A5FBF-E3D1-463D-9E89-4E26D222BC75}_is1"
  $vals["installed-version"] = & $read $real "DisplayVersion"
  $loc = & $read $real "InstallLocation"
  if ($loc -and (Test-Path -LiteralPath $loc)) {
    foreach ($f in Get-ChildItem -LiteralPath $loc -File -Filter *.exe) { $vals["file $($f.Name)"] = "$($f.Length) $($f.LastWriteTimeUtc.Ticks)" }
    # The installed DDM's own processes (DDM and its crash monitor): running as they were, or not
    # running as they weren't. (The person may start or quit it meanwhile: that shows here too.)
    $installed = Join-Path $loc "dannexdownloadmanager.exe"
    $vals["processes"] = (Get-CimInstance Win32_Process -Filter "Name='dannexdownloadmanager.exe'" |
        Where-Object { $_.ExecutablePath -ieq $installed } | ForEach-Object { "$($_.ProcessId)" } | Sort-Object) -join ","
  }
  $vals["sign-ins"] = @(cmdkey /list | Select-String -SimpleMatch "Dannex Download Manager/").Count
  return $vals
}

# ---- Helpers ---------------------------------------------------------------------------------
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class SetupWin {
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(P f, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, P f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h);
  [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  public static string Text(IntPtr h) { var s = new StringBuilder(1024); GetWindowText(h, s, 1024); return s.ToString(); }
  public static string Class(IntPtr h) { var s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
  public static int Id(IntPtr h) { return GetDlgCtrlID(h); }
  public static int Pid(IntPtr h) { uint p; GetWindowThreadProcessId(h, out p); return (int)p; }
  // The visible top-level windows of these processes.
  public static IntPtr[] Tops(int[] pids) {
    var list = new List<IntPtr>(); var set = new HashSet<int>(pids);
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p);
      if (set.Contains((int)p) && IsWindowVisible(h)) list.Add(h); return true; }, IntPtr.Zero);
    return list.ToArray();
  }
  public static IntPtr[] Kids(IntPtr top) {
    var list = new List<IntPtr>();
    EnumChildWindows(top, (h, l) => { list.Add(h); return true; }, IntPtr.Zero);
    return list.ToArray();
  }
  // A button clicked as its parent hears a click (BN_CLICKED), whether or not the window is active.
  public static void Click(IntPtr b) { PostMessage(GetParent(b), 0x0111, (IntPtr)(GetDlgCtrlID(b) & 0xFFFF), b); }
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint f);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out RECT r, int n);
  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  // The window's rectangle and, inside it, what shows of it (without the invisible resize border
  // and Windows 11's 1 px border): L, T, R, B, then the visible part's offset and size.
  public static int[] Bounds(IntPtr h) {
    SetThreadDpiAwarenessContext((IntPtr)(-4));
    RECT w; GetWindowRect(h, out w);
    RECT v; if (DwmGetWindowAttribute(h, 9, out v, 16) != 0) v = w;
    v.L += 1; v.T += 1; v.R -= 1; v.B -= 1;
    return new int[] { w.L, w.T, w.R, w.B, v.L - w.L, v.T - w.T, v.R - v.L, v.B - v.T };
  }
}
"@
Add-Type -AssemblyName System.Drawing

# A picture of one window (PrintWindow: it draws itself, on this desktop nobody sees).
function Save-Window([IntPtr]$h, [string]$out) {
  $b = [SetupWin]::Bounds($h)
  $w = $b[2] - $b[0]; $hh = $b[3] - $b[1]
  if ($w -le 8 -or $hh -le 8) { return }
  foreach ($flag in 2, 0) {
    $bmp = New-Object System.Drawing.Bitmap $w, $hh
    $g = [System.Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
    [SetupWin]::PrintWindow($h, $dc, $flag) | Out-Null
    $g.ReleaseHdc($dc); $g.Dispose()
    # All one colour: drawn by the compositor, which this desktop may not have; drawn by the window then.
    $px = @($bmp.GetPixel([int]($w / 2), [int]($hh / 2)), $bmp.GetPixel([int]($w / 3), 40), $bmp.GetPixel($w - 30, $hh - 30))
    $blank = ($px[0] -eq $px[1]) -and ($px[1] -eq $px[2])
    if (-not $blank -or $flag -eq 0) {
      $rect = New-Object System.Drawing.Rectangle $b[4], $b[5], $b[6], $b[7]
      $crop = $bmp.Clone($rect, $bmp.PixelFormat)
      $crop.Save($out); $crop.Dispose(); $bmp.Dispose()
      return
    }
    $bmp.Dispose()
  }
}

$script:Failures = @()
$script:Results = @()
$script:Scenario = ""
function Check([bool]$ok, [string]$what) {
  if ($ok) { Log "    ok   $what" } else { Log "    FAIL $what"; $script:Failures += "${script:Scenario}: $what" }
}
function Log([string]$s) { $s | Tee-Object -FilePath (Join-Path $Work "log.txt") -Append | Write-Host }

function Test-Value($key, $name) {
  try { $null -ne (Get-ItemProperty -LiteralPath $key -ErrorAction Stop).$name } catch { $false }
}
function Get-Value($key, $name) {
  try { (Get-ItemProperty -LiteralPath $key -ErrorAction Stop).$name } catch { $null }
}

# Programs running from the test's install folder (DDM and its crash monitor).
function Get-TestProcs {
  @(Get-CimInstance Win32_Process -Filter "Name='dannexdownloadmanager.exe'" |
      Where-Object { $_.ExecutablePath -and ($_.ExecutablePath -ieq $Exe) })
}

function Wait-Until([scriptblock]$cond, [int]$seconds) {
  $until = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $until) { if (& $cond) { return $true }; Start-Sleep -Milliseconds 250 }
  return [bool](& $cond)
}

function Get-AppLog { (Get-ChildItem (Join-Path $Data "logs") -File -ErrorAction SilentlyContinue | ForEach-Object { Get-Content -Raw $_.FullName }) -join "`n" }

# A data folder as DDM finds it after its first start (no first-start questions, no update check,
# no clipboard watch, no torrent network) and, with -Tools, the helpers already there.
function Initialize-Data([switch]$Offline, [string[]]$Helpers = @("ffmpeg", "yt-dlp")) {
  if (Test-Path $Data) { Remove-Item -LiteralPath $Data -Recurse -Force }
  New-Item -ItemType Directory -Force $Data | Out-Null
  $settings = [ordered]@{ language = "en"; language_asked = $true; helpers_asked = $true;
    extension_never_ask = $true; update_check = $false; clipboard_autostart = $false;
    minimize_to_tray = $false; torrent_dht = $false; torrent_lsd = $false; torrent_upnp = $false;
    torrent_incoming = $false }
  if ($Offline) {
    # A proxy where nothing answers: every download fails at once, as offline.
    $settings.proxy_mode = 3; $settings.proxy_host = "127.0.0.1"; $settings.proxy_port = "9"
    $settings.proxy_http = $true; $settings.proxy_https = $true
  }
  $list = [ordered]@{ version = 2; next_id = 1; items = @();
    queues = @(@{ name = "Main download queue"; files_at_once = 1; items = @(); sync = $false },
      @{ name = "Synchronization queue"; files_at_once = 4; items = @(); sync = $true });
    settings = $settings }
  $list | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 (Join-Path $Data "downloads.json")
  if ($Tools) {
    New-Item -ItemType Directory -Force (Join-Path $Data "tools") | Out-Null
    foreach ($h in $Helpers) {
      $from = Join-Path $Tools $h
      if (Test-Path $from) { Copy-Item -Recurse $from (Join-Path $Data "tools\$h") }
    }
  }
}

# Nothing of an earlier run's test install left: uninstalled if it is there, then its folders and
# names removed.
function Reset-Test {
  foreach ($p in @(Get-TestProcs) + @(Get-UninstallerProcs)) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
  $unins = Join-Path $App "unins000.exe"
  if (Test-Path $unins) {
    Start-Process $unins -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART" | Out-Null
    Wait-Until { -not (Test-Path $unins) } 60 | Out-Null
  }
  foreach ($d in $App, $Data, $Programs, $Desktop) {
    if (Test-Path $d) { Remove-Item -LiteralPath $d -Recurse -Force -ErrorAction SilentlyContinue }
  }
  foreach ($k in $Uninstall, $LangKey, $TorrentClass, $TorrentExt, $MagnetClass, $MagnetProgId, $TorrentCaps) {
    if (Test-Path -LiteralPath $k) { Remove-Item -LiteralPath $k -Recurse -Force }
  }
  Remove-ItemProperty -LiteralPath $RegisteredApps -Name $AppName -ErrorAction SilentlyContinue
  Remove-ItemProperty -LiteralPath $RunKey -Name $RunValue -ErrorAction SilentlyContinue
  foreach ($k in $HostKeys) {
    $key = "HKCU:\$k\$HostName"
    if (Test-Path -LiteralPath $key) { Remove-Item -LiteralPath $key -Recurse -Force }
  }
  cmdkey /delete:"$KeychainService/probe" 2>&1 | Out-Null
}

function Build-Setup([string]$name, [string]$bin, [string]$version, [string[]]$defines) {
  $iscc = @($env:ISCC, (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source,
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe") |
    Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
  if (-not $iscc) { throw "Inno Setup 6 (ISCC.exe) not found" }
  # Without helpers unless a define says where they are (mdm.iss's default may exist).
  if (-not ($defines | Where-Object { $_ -like "Helpers=*" })) { $defines += "Helpers=$Work\no-helpers" }
  $isccArgs = @("/Q", "/O$Setups", "/F$name", "/DAppVersion=$version", "/DBin=$bin", "/DTestBuild=$Work") +
    ($defines | ForEach-Object { "/D$_" })
  & $iscc @isccArgs (Join-Path $PSScriptRoot "mdm.iss")
  if ($LASTEXITCODE) { throw "ISCC failed for $name" }
  return (Join-Path $Setups "$name.exe")
}

# Run a setup without a window and wait for it; its exit code.
function Invoke-Silent([string]$setup, [string]$tasks, [string]$log, [string[]]$more = @()) {
  $a = @("/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER", "/LANG=lang_en", "/DIR=`"$App`"",
    "/TASKS=`"$tasks`"", "/LOG=`"$(Join-Path $Logs $log)`"") + $more
  $p = Start-Process $setup -ArgumentList $a -PassThru -Wait
  return $p.ExitCode
}

function Invoke-SilentUninstall([string]$log) {
  $unins = Join-Path $App "unins000.exe"
  Start-Process $unins -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/LOG=`"$(Join-Path $Logs $log)`"" | Out-Null
  # The uninstaller runs from a copy of itself in TEMP: done once its program is gone.
  return (Wait-Until { -not (Test-Path $unins) -and -not (Test-Path -LiteralPath $Uninstall) } 120)
}

# The test's DDM, started as a user starts it, ready once its command channel listens.
function Start-TestDDM([string[]]$arguments = @()) {
  $p = if ($arguments.Count) { Start-Process $Exe -ArgumentList $arguments -PassThru } else { Start-Process $Exe -PassThru }
  $ready = Wait-Until {
    $ipc = Join-Path $Data "ipc.json"
    (Test-Path $ipc) -and ((Get-Content -Raw $ipc | ConvertFrom-Json).pid -eq $p.Id)
  } 60
  Start-Sleep -Seconds 2
  Check $ready "DDM started and listening (process $($p.Id))"
  return $p
}

# A download added to the running DDM's list (the main queue, not started): DDM has it in memory
# until it saves.
function Add-TestDownload([string]$name) {
  $url = "http://127.0.0.1:9/$name"
  Start-Process $Exe -ArgumentList "/d", $url, "/a", "/n" -Wait | Out-Null
  Start-Sleep -Milliseconds 800
  return $url
}

function Test-ListHas([string]$url) {
  $f = Join-Path $Data "downloads.json"
  (Test-Path $f) -and ((Get-Content -Raw $f) -match [regex]::Escape($url))
}

# The setup's log says DDM quit before the files were replaced, and Restart Manager had nothing
# to close.
function Check-ClosedFirst([string]$log, [bool]$wasRunning = $true) {
  $text = Get-Content -Raw (Join-Path $Logs $log)
  if ($wasRunning) { Check ($text -match "Dannex Download Manager has quit") "the setup closed the running DDM itself" }
  # Its words when it finds one: "RestartManager found an application using one of our files".
  Check ($text -notmatch "RestartManager found an application|Defaulting to Abort") "Restart Manager found nothing to close"
  Check ($text -notmatch "is still running") "DDM didn't stay running"
}

function Get-InnoMessages([string]$code) {
  $line = Select-String -Path (Join-Path $PSScriptRoot "languages.iss") -Pattern "lang_$($code.Replace('-', '_'))`";" | Select-Object -First 1
  $files = [regex]::Match($line.Line, 'MessagesFile: "([^"]+)"').Groups[1].Value -split ","
  $inno = Split-Path -Parent ((Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source ?? "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe")
  $msgs = @{}
  foreach ($f in $files) {
    $path = if ($f.StartsWith("compiler:")) { Join-Path $inno $f.Substring(9) } else { Join-Path $PSScriptRoot $f }
    $inside = $false
    foreach ($l in Get-Content -Encoding utf8 $path) {
      if ($l -match '^\s*\[') { $inside = $l -match '^\s*\[(Messages|CustomMessages)\]' ; continue }
      if ($inside -and $l -match '^([A-Za-z0-9]+)=(.*)$') { $msgs[$Matches[1]] = $Matches[2] }
    }
  }
  return $msgs
}

# Click a wizard through: every page's Next, then Install, then Finish, answering
# message boxes with $answers (by their text: "Yes" / "No" button ids 6 and 7), taking each page's
# picture into $shots. Returns the texts seen on the wizard's pages.
function Invoke-Wizard([System.Diagnostics.Process]$proc, [hashtable]$msgs, [string]$shots = "", [string]$answer = "yes", [int]$seconds = 900) {
  # A button's words without its access key and arrow ("&Next >" is "&Next" on the modern wizard).
  $norm = { param($s) ($s -replace "\(&.\)", "" -replace "&", "" -replace "[<>]", "").Trim() }
  $next = & $norm $msgs["ButtonNext"]; $install = & $norm $msgs["ButtonInstall"]; $finish = & $norm $msgs["ButtonFinish"]
  $seen = New-Object System.Collections.ArrayList
  $shot = 0; $last = @{}
  $until = (Get-Date).AddSeconds($seconds)
  while (-not $proc.HasExited -and (Get-Date) -lt $until) {
    $pids = @($proc.Id) + @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($proc.Id)" | ForEach-Object { [int]$_.ProcessId })
    foreach ($top in [SetupWin]::Tops($pids)) {
      $kids = [SetupWin]::Kids($top)
      $texts = ($kids | Where-Object { [SetupWin]::IsWindowVisible($_) } | ForEach-Object { [SetupWin]::Text($_) } | Where-Object { $_ }) -join " | "
      $state = "$([SetupWin]::Text($top)) || $texts"
      if ($state -ne $last["$top"]) {
        $last["$top"] = $state; [void]$seen.Add($state)
        if ($shots) {
          # The page drawn first (a picture taken as it changes shows it empty).
          Start-Sleep -Milliseconds 900
          $shot++
          $out = Join-Path $shots ("{0:D2}.png" -f $shot)
          try { Save-Window $top $out } catch { Log "    (no picture: $_)" }
        }
      }
      # A message box (Windows' own): Yes is 6, No is 7.
      $yes = $kids | Where-Object { [SetupWin]::Id($_) -eq 6 -and [SetupWin]::Class($_) -eq "Button" } | Select-Object -First 1
      $no = $kids | Where-Object { [SetupWin]::Id($_) -eq 7 -and [SetupWin]::Class($_) -eq "Button" } | Select-Object -First 1
      if ($yes -and $no) {
        Start-Sleep -Milliseconds 400
        [SetupWin]::Click($(if ($answer -eq "yes") { $yes } else { $no }))
        Start-Sleep -Milliseconds 800
        continue
      }
      # Any other message box (an error): seen above, then closed with its OK.
      if ([SetupWin]::Class($top) -eq "#32770") {
        $ok = $kids | Where-Object { [SetupWin]::Class($_) -eq "Button" -and [SetupWin]::Id($_) -in 1, 2 } | Select-Object -First 1
        if ($ok) { Start-Sleep -Milliseconds 400; [SetupWin]::Click($ok); Start-Sleep -Milliseconds 800; continue }
      }
      foreach ($k in $kids) {
        $t = & $norm ([SetupWin]::Text($k))
        if (($t -eq $next -or $t -eq $install -or $t -eq $finish) -and [SetupWin]::IsWindowVisible($k) -and [SetupWin]::IsWindowEnabled($k)) {
          Start-Sleep -Milliseconds 600
          [SetupWin]::Click($k)
          Start-Sleep -Milliseconds 900
          break
        }
      }
    }
    Start-Sleep -Milliseconds 250
  }
  return $seen
}

# The test install's uninstaller, clicked through: its Yes/No questions (are you sure; also delete
# the list) answered in turn from $answers, its last box ("... was removed", OK) closed, and
# waited for until it has quit (it runs from a copy of itself in TEMP). Each window pictured into
# $shots when given. Returns the texts seen.
function Invoke-Uninstaller([string[]]$answers, [string]$log, [string]$shots = "") {
  $unins = Join-Path $App "unins000.exe"
  $u = Start-Process $unins -ArgumentList "/LOG=`"$(Join-Path $Logs $log)`"" -PassThru
  $pids = @($u.Id); $seen = New-Object System.Collections.ArrayList; $last = @{}; $asked = 0; $n = 0
  $until = (Get-Date).AddSeconds(180)
  while ((Get-Date) -lt $until) {
    $pids = @(@($pids) + @(Get-UninstallerProcs | ForEach-Object { [int]$_.ProcessId }) +
      @(Get-CimInstance Win32_Process | Where-Object { $pids -contains [int]$_.ParentProcessId } | ForEach-Object { [int]$_.ProcessId }) |
      Select-Object -Unique)
    $alive = @($pids | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue })
    if (-not $alive.Count -and -not (Test-Path $unins)) { break }
    foreach ($top in [SetupWin]::Tops($alive)) {
      $ks = [SetupWin]::Kids($top)
      $state = ($ks | ForEach-Object { [SetupWin]::Text($_) }) -join " | "
      if ($state -ne $last["$top"]) {
        $last["$top"] = $state; [void]$seen.Add($state)
        if ($shots) { Start-Sleep -Milliseconds 700; $n++; Save-Window $top (Join-Path $shots ("{0:D2}.png" -f $n)) }
      }
      $button = { param($id) $ks | Where-Object { [SetupWin]::Id($_) -eq $id -and [SetupWin]::Class($_) -eq "Button" } | Select-Object -First 1 }
      $yes = & $button 6; $no = & $button 7; $ok = (& $button 1) ?? (& $button 2)
      if ($yes -and $no) {
        $say = if ($asked -lt $answers.Count) { $answers[$asked] } else { "yes" }
        $asked++
        [SetupWin]::Click($(if ($say -eq "no") { $no } else { $yes })); Start-Sleep -Milliseconds 800
      } elseif ($ok -and [SetupWin]::Class($top) -eq "#32770") {
        [SetupWin]::Click($ok); Start-Sleep -Milliseconds 800
      }
    }
    Start-Sleep -Milliseconds 100
  }
  return $seen
}

# The test install's uninstaller copies (in TEMP, named for Inno's two phases): they name its
# program on their command line.
function Get-UninstallerProcs {
  @(Get-CimInstance Win32_Process | Where-Object {
      ($_.Name -like "_unins*.tmp" -or $_.Name -like "_iu*.tmp") -and $_.CommandLine -and
      $_.CommandLine.IndexOf($App, [StringComparison]::OrdinalIgnoreCase) -ge 0 })
}

function Invoke-Interactive([string]$setup, [string]$tasks, [string]$log, [string]$lang = "en", [string]$shots = "") {
  # The language by its [Languages] name (languages.py inno_name), or Setup asks for one.
  $a = @("/CURRENTUSER", "/LANG=lang_$($lang.Replace('-', '_'))","/DIR=`"$App`"", "/TASKS=`"$tasks`"", "/LOG=`"$(Join-Path $Logs $log)`"")
  $p = Start-Process $setup -ArgumentList $a -PassThru
  $seen = Invoke-Wizard $p (Get-InnoMessages $lang) $shots
  $p.WaitForExit(30000) | Out-Null
  return @{ code = $p.ExitCode; seen = $seen }
}

function Stop-TestDDM {
  if ((Get-TestProcs).Count -and (Test-Path $Exe)) { Start-Process $Exe -ArgumentList "/exit" -Wait | Out-Null }
  Wait-Until { (Get-TestProcs).Count -eq 0 } 60 | Out-Null
  foreach ($p in Get-TestProcs) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
}

function Check-Installed([string]$from, [string]$wanted = $script:Version) {
  $listed = Get-Value $Uninstall "DisplayVersion"
  Check ($listed -eq $wanted) "Installed apps names version $wanted ($listed)"
  foreach ($f in "dannexdownloadmanager.exe", "dannexdownloadmanager-nmhost.exe", "dannexdownloadmanager-cli.exe", "dannexdownloadmanager-mcp.exe") {
    $a = Join-Path $App $f; $b = Join-Path $from $f
    Check ((Test-Path $a) -and ((Get-FileHash $a).Hash -eq (Get-FileHash $b).Hash)) "$f is the one from $from"
  }
}

function Check-Choices([string[]]$on, [switch]$Started) {
  $all = "browser", "torrents", "startup", "desktopicon"
  foreach ($t in $all) {
    $want = $on -contains $t
    switch ($t) {
      "browser" {
        $got = @($HostKeys | Where-Object { Test-Path -LiteralPath "HKCU:\$_\$HostName" }).Count
        Check ($want -eq ($got -eq $HostKeys.Count)) "browser host registered for every browser: $want ($got of $($HostKeys.Count))"
        if ($want) { Check (Test-Path (Join-Path $App "$HostName.json")) "the host's manifest beside the programs" }
      }
      "torrents" {
        $cmd = Get-Value "$TorrentClass\shell\open\command" "(default)"
        $mag = Get-Value "$MagnetClass\shell\open\command" "(default)"
        $ext = Get-Value $TorrentExt "(default)"
        $ok = ($cmd -like "*$Exe*") -and ($mag -like "*$Exe*") -and ($ext -eq "DannexDownloadManagerTestSetup.torrent")
        Check ($want -eq $ok) ".torrent files and magnet links open with the test's DDM: $want"
        # Listed in Default apps for both: its capabilities, named in RegisteredApplications.
        $caps = Get-Value $RegisteredApps $AppName
        $assoc = (Get-Value "$TorrentCaps\Capabilities\FileAssociations" ".ddmtestsetuptorrent") -eq "DannexDownloadManagerTestSetup.torrent" -and
          (Get-Value "$TorrentCaps\Capabilities\URLAssociations" "ddmtestsetupmagnet") -eq "DannexDownloadManagerTestSetup.Magnet" -and
          ((Get-Value "$MagnetProgId\shell\open\command" "(default)") -like "*$Exe*")
        Check ($want -eq (($caps -eq "Software\DannexDownloadManagerTestSetup\Torrents\Capabilities") -and $assoc)) "in Default apps for .torrent files and magnet links: $want"
      }
      "startup" {
        $v = Get-Value $RunKey $RunValue
        Check ($want -eq ($v -eq "`"$Exe`" /startup")) "starts with Windows (in the notification area): $want"
      }
      "desktopicon" {
        Check ($want -eq (Test-Path (Join-Path $Desktop "$AppName.lnk"))) "desktop shortcut: $want"
      }
    }
  }
  Check (Test-Path (Join-Path $Programs "$AppName.lnk")) "Start menu shortcut"
  if ($Started) {
    # The Finished page started DDM: it took the language (from the test's key, never the user's).
    Check ($null -eq (Get-Value $LangKey "InstallLanguage")) "the wizard's language taken by DDM's start"
  } else {
    Check ((Get-Value $LangKey "InstallLanguage") -eq "lang_en") "the wizard's language left for DDM's first start"
  }
  Check ((Get-Value $Uninstall "DisplayName") -eq $AppName) "in Installed apps under the test's name"
}

function Check-Removed {
  Check (-not (Test-Path $Exe)) "programs removed"
  Check (-not (Test-Path -LiteralPath $Uninstall)) "gone from Installed apps"
  Check (-not (Test-Value $RunKey $RunValue)) "startup entry removed"
  Check (-not (Test-Path -LiteralPath $TorrentClass) -and -not (Test-Path -LiteralPath $MagnetClass)) "torrent and magnet classes removed"
  Check ($null -eq (Get-Value $TorrentExt "(default)")) ".torrent extension no longer points at the test's DDM"
  Check (-not (Test-Path -LiteralPath $MagnetProgId) -and -not (Test-Path -LiteralPath $TorrentCaps) -and -not (Test-Value $RegisteredApps $AppName)) "gone from Default apps"
  Check (@($HostKeys | Where-Object { Test-Path -LiteralPath "HKCU:\$_\$HostName" }).Count -eq 0) "browser host unregistered"
  Check (-not (Test-Path (Join-Path $Programs "$AppName.lnk")) -and -not (Test-Path (Join-Path $Desktop "$AppName.lnk"))) "shortcuts removed"
  Check (-not (Test-Path -LiteralPath $LangKey)) "installer language key removed"
  Check ((Get-TestProcs).Count -eq 0) "no test DDM running"
}

# ---- The scenarios ---------------------------------------------------------------------------
$scenarios = [ordered]@{}

$scenarios["fresh"] = {
  Initialize-Data
  $code = Invoke-Silent $NewSetup "browser,torrents,player,startup,desktopicon" "fresh-install.log"
  Check ($code -eq 0) "setup exit code 0 ($code)"
  Check-Installed $Bin
  Check-Choices @("browser", "torrents", "startup", "desktopicon")
  Check (Invoke-SilentUninstall "fresh-uninstall.log") "silent uninstall finished"
  Check-Removed
  Check (Test-Path (Join-Path $Data "downloads.json")) "a silent uninstall keeps the list and settings"
}

$scenarios["none"] = {
  Initialize-Data
  $code = Invoke-Silent $NewSetup "" "none-install.log"
  Check ($code -eq 0) "setup exit code 0 ($code)"
  Check-Choices @()
  Check (Invoke-SilentUninstall "none-uninstall.log") "silent uninstall finished"
  Check-Removed
}

$scenarios["upgrade-old"] = {
  if (-not $OldSetup) { Log "    (skipped: no -OldBin)"; return }
  Initialize-Data
  $code = Invoke-Silent $OldSetup "torrents,player,startup" "upgrade-old-install.log"
  Check ($code -eq 0) "the older setup installed ($code)"
  $p = Start-TestDDM
  $url = Add-TestDownload "while-running-old.zip"
  Check (-not (Test-ListHas $url)) "the download added while it runs isn't saved yet"
  $code = Invoke-Silent $NewSetup "browser,torrents,player,startup" "upgrade-old.log"
  Check ($code -eq 0) "the upgrade's exit code 0 ($code)"
  Check-ClosedFirst "upgrade-old.log"
  Check $p.HasExited "the older DDM quit"
  Check (Test-ListHas $url) "it saved its list first (the download added while it ran is there)"
  Check-Installed $Bin
  Check-Choices @("browser", "torrents", "startup")
  Check (Invoke-SilentUninstall "upgrade-old-uninstall.log") "silent uninstall finished"
  Check-Removed
}

$scenarios["upgrade-new"] = {
  Initialize-Data
  $code = Invoke-Silent $NewSetup "torrents,player" "upgrade-new-install.log"
  Check ($code -eq 0) "installed ($code)"
  $p = Start-TestDDM
  $url = Add-TestDownload "while-running-new.zip"
  $code = Invoke-Silent $NewSetup "torrents,player" "upgrade-new.log"
  Check ($code -eq 0) "the repair's exit code 0 ($code)"
  Check-ClosedFirst "upgrade-new.log"
  Check $p.HasExited "DDM quit"
  Check ((Get-AppLog) -match "exit asked by its signal") "it heard its exit event"
  Check (Test-ListHas $url) "it saved its list first"
  Check ((Get-TestProcs).Count -eq 0) "crash monitor gone too"
  Check (Invoke-SilentUninstall "upgrade-new-uninstall.log") "silent uninstall finished"
  Check-Removed
}

$scenarios["relaunch"] = {
  Initialize-Data
  $code = Invoke-Silent $NewSetup "torrents,player" "relaunch-install.log"
  $p = Start-TestDDM
  $url = Add-TestDownload "before-update.zip"
  # Update now: DDM starts the setup, then quits (update/apply Install::Installer).
  $a = @("/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/relaunch=1", "/CURRENTUSER", "/DIR=`"$App`"", "/LOG=`"$(Join-Path $Logs 'relaunch.log')`"")
  $setup = Start-Process $NewSetup -ArgumentList $a -PassThru
  Start-Process $Exe -ArgumentList "/exit" | Out-Null
  $setup.WaitForExit(300000) | Out-Null
  Check ($setup.ExitCode -eq 0) "the update's setup exit code 0 ($($setup.ExitCode))"
  Check-ClosedFirst "relaunch.log" $false
  Check-Installed $Bin
  $again = Wait-Until { @(Get-TestProcs | Where-Object { $_.CommandLine -match "/updated" }).Count -gt 0 } 30
  Check $again "DDM started again with /updated"
  Check (Wait-Until { Test-Path (Join-Path $Data "ipc.json") } 30) "and listens"
  Check (Test-ListHas $url) "the list kept"
  Stop-TestDDM
  Check (Invoke-SilentUninstall "relaunch-uninstall.log") "silent uninstall finished"
}

$scenarios["downgrade"] = {
  if (-not $OldSetup) { Log "    (skipped: no -OldBin)"; return }
  Initialize-Data
  $code = Invoke-Silent $NewSetup "torrents" "downgrade-install.log"
  Check ($code -eq 0) "installed ($code)"
  $p = Start-TestDDM
  $url = Add-TestDownload "before-downgrade.zip"
  $code = Invoke-Silent $OldSetup "torrents" "downgrade.log"
  Check ($code -eq 0) "the older setup's exit code 0 ($code)"
  Check-ClosedFirst "downgrade.log"
  Check-Installed $OldBin $OldVersion
  $p = Start-TestDDM
  Stop-TestDDM
  Check (Test-ListHas $url) "the older DDM reads and keeps the list"
  $code = Invoke-Silent $NewSetup "torrents" "downgrade-back.log"
  Check ($code -eq 0) "this build's again ($code)"
  Check-Installed $Bin
  Check (Invoke-SilentUninstall "downgrade-uninstall.log") "silent uninstall finished"
}

$scenarios["wizard"] = {
  Initialize-Data -Helpers @("ffmpeg")
  $code = Invoke-Silent $NewSetup "player" "wizard-install.log"
  $p = Start-TestDDM
  $shots = if ($Shots) { $d = Join-Path $Shots "wizard"; New-Item -ItemType Directory -Force $d | Out-Null; $d } else { "" }
  $r = Invoke-Interactive $NewLightSetup "browser,torrents,player,startup,desktopicon" "wizard.log" "en" $shots
  Check ($r.code -eq 0) "the wizard's exit code 0 ($($r.code))"
  Check-ClosedFirst "wizard.log"
  $text = Get-Content -Raw (Join-Path $Logs "wizard.log")
  Check ($text -match "The video helpers: --install-helpers --player") "the helpers step asked for Dannex Player too"
  Check ($text -match "The video helpers: exit code 0") "and got everything (online)"
  Check (($r.seen -join "`n") -notmatch [regex]::Escape("The following applications are using files")) "no page listing applications to close"
  Check (($r.seen -join "`n") -match "Setup has finished installing") "the Finished page"
  Check (($r.seen -join "`n") -notmatch "next time you're online") "without the offline note"
  Check (Test-Path (Join-Path $Data "tools\yt-dlp\current.json")) "yt-dlp downloaded by the setup"
  Stop-TestDDM
  Check-Choices @("browser", "torrents", "startup", "desktopicon") -Started
  Check (Invoke-SilentUninstall "wizard-uninstall.log") "silent uninstall finished"
  Check-Removed
}

$scenarios["wizard-noplayer"] = {
  Initialize-Data
  $r = Invoke-Interactive $NewLightSetup "torrents" "wizard-noplayer.log"
  Check ($r.code -eq 0) "the wizard's exit code 0 ($($r.code))"
  $text = Get-Content -Raw (Join-Path $Logs "wizard-noplayer.log")
  Check ($text -match "The video helpers: --install-helpers\r?\n") "the helpers step without --player"
  Stop-TestDDM
  Check-Choices @("torrents") -Started
  Check (Invoke-SilentUninstall "wizard-noplayer-uninstall.log") "silent uninstall finished"
}

$scenarios["offline"] = {
  Initialize-Data -Offline -Helpers @("ffmpeg")
  $shots = if ($Shots) { $d = Join-Path $Shots "offline"; New-Item -ItemType Directory -Force $d | Out-Null; $d } else { "" }
  $r = Invoke-Interactive $NewLightSetup "player" "offline.log" "en" $shots
  Check ($r.code -eq 0) "the wizard's exit code 0 ($($r.code))"
  $text = Get-Content -Raw (Join-Path $Logs "offline.log")
  Check ($text -match "The video helpers: failed") "the helpers couldn't be got"
  Check (($r.seen -join "`n") -match "next time you're online") "the Finished page says some parts finish once online"
  Stop-TestDDM
  # Online again: DDM gets what is missing by itself.
  Initialize-Data -Helpers @("ffmpeg")
  $p = Start-TestDDM
  Check (Wait-Until { Test-Path (Join-Path $Data "tools\yt-dlp\current.json") } 600) "DDM got yt-dlp by itself once online"
  Stop-TestDDM
  Check (Invoke-SilentUninstall "offline-uninstall.log") "silent uninstall finished"
}

$scenarios["shipped"] = {
  if (-not $ShippedSetup) { Log "    (skipped: no -Helpers)"; return }
  Initialize-Data -Offline -Helpers @()
  $r = Invoke-Interactive $ShippedSetup "player" "shipped.log"
  Check ($r.code -eq 0) "the wizard's exit code 0 ($($r.code))"
  $text = Get-Content -Raw (Join-Path $Logs "shipped.log")
  Check ($text -match "The video helpers: exit code 0") "the helpers step had nothing to get, offline"
  Check (($r.seen -join "`n") -notmatch "next time you're online") "without the offline note"
  foreach ($h in "yt-dlp", "ffmpeg", "mpv") {
    Check (Test-Path (Join-Path $App "helpers\$h\current.json")) "$h installed beside DDM"
  }
  Check (-not (Test-Path (Join-Path $Data "tools\yt-dlp")) -and -not (Test-Path (Join-Path $Data "tools\ffmpeg"))) "nothing downloaded into the data folder"
  Stop-TestDDM
  # Update now's way, with the update program (no helpers in it): the shipped ones stay.
  $code = Invoke-Silent $UpdateSetup "player" "shipped-update.log"
  Check ($code -eq 0) "the update program's exit code 0 ($code)"
  foreach ($h in "yt-dlp", "ffmpeg", "mpv") {
    Check (Test-Path (Join-Path $App "helpers\$h\current.json")) "$h kept by the update"
  }
  Stop-TestDDM
  Check (Invoke-SilentUninstall "shipped-uninstall.log") "silent uninstall finished"
  Check (-not (Test-Path (Join-Path $App "helpers"))) "the uninstall removed the helpers"
}

$scenarios["uninstall-running"] = {
  Initialize-Data
  $code = Invoke-Silent $NewSetup "torrents,startup" "uninstall-running-install.log"
  $p = Start-TestDDM
  $url = Add-TestDownload "before-uninstall.zip"
  Check (Invoke-SilentUninstall "uninstall-running.log") "silent uninstall finished"
  Check $p.HasExited "DDM quit"
  Check (Test-ListHas $url) "it saved its list first"
  Check-Removed
  Check (Test-Path (Join-Path $Data "downloads.json")) "the list kept"
}

$scenarios["uninstall-remove"] = {
  Initialize-Data
  $code = Invoke-Silent $NewLightSetup "torrents" "uninstall-remove-install.log"
  cmdkey /generic:"$KeychainService/probe" /user:probe /pass:probe | Out-Null
  $p = Start-TestDDM
  $seen = Invoke-Uninstaller @("yes", "yes") "uninstall-remove.log"
  Check (Wait-Until { -not (Test-Path -LiteralPath $Uninstall) } 60) "uninstalled"
  Check $p.HasExited "DDM quit first"
  Check (($seen -join "`n") -match "Also delete your download list") "asked whether to delete the list and settings"
  Check (Wait-Until { -not (Test-Path $Data) } 30) "the data folder removed"
  Check (-not (cmdkey /list | Select-String -SimpleMatch "$KeychainService/probe")) "the test's sign-ins removed from Credential Manager"
  Check-Removed
}

# The wizard's pages, pictured (-Shots), in each of -Langs, light and dark: a first install (its
# helpers offline, so the Finished page shows its note), then the same setup over a running DDM
# ("Closing applications..."), then (light) the uninstaller's two questions.
$scenarios["pictures"] = {
  if (-not $Shots) { Log "    (skipped: no -Shots)"; return }
  foreach ($lang in ($Langs -split ",")) {
    foreach ($mode in "light", "dark") {
      $setup = if ($mode -eq "light") { $NewLightSetup } else { $NewDarkSetup }
      $dir = { param($what) $d = Join-Path $Shots "$lang-$mode-$what"; New-Item -ItemType Directory -Force $d | Out-Null; $d }
      Reset-Test
      # yt-dlp missing and the network unreachable: the Finished page shows its note.
      Initialize-Data -Offline -Helpers @("ffmpeg")
      $r = Invoke-Interactive $setup "browser,torrents,player,startup" "pictures-$lang-$mode.log" $lang (& $dir "install")
      Check ($r.code -eq 0) "$lang $mode first install ($($r.code))"
      Stop-TestDDM
      $p = Start-TestDDM
      $r = Invoke-Interactive $setup "browser,torrents,player,startup" "pictures-$lang-$mode-again.log" $lang (& $dir "over-running")
      Check ($r.code -eq 0) "$lang $mode over a running DDM ($($r.code))"
      Check-ClosedFirst "pictures-$lang-$mode-again.log"
      Stop-TestDDM
      if ($mode -eq "light") {
        Invoke-Uninstaller @("yes", "no") "pictures-$lang-$mode-uninstall.log" (& $dir "uninstall") | Out-Null
      }
      Reset-Test
    }
  }
}

# ---- Run ---------------------------------------------------------------------------------------
if (-not $NoBuild -and (Test-Path $Work)) {
  foreach ($p in Get-TestProcs) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
  if (Test-Path (Join-Path $App "unins000.exe")) { Reset-Test }
  Remove-Item -LiteralPath $Work -Recurse -Force
}
New-Item -ItemType Directory -Force $Work, $Logs, $Setups | Out-Null
$before = Get-RealState
if ($NoBuild) {
  $NewSetup = Join-Path $Setups "new.exe"; $NewLightSetup = Join-Path $Setups "new-light.exe"
  $NewDarkSetup = Join-Path $Setups "new-dark.exe"
  $OldSetup = if ($OldBin) { Join-Path $Setups "old.exe" } else { "" }
  $ShippedSetup = if ($Helpers) { Join-Path $Setups "shipped.exe" } else { "" }
  $UpdateSetup = if ($Helpers) { Join-Path $Setups "update.exe" } else { "" }
} else {
  Log "building the test setups in $Setups"
  $NewSetup = Build-Setup "new" $Bin $Version @()
  # Light: Windows' own message boxes, which this script answers (buttons 6 and 7).
  $NewLightSetup = Build-Setup "new-light" $Bin $Version @("WizardMode=light")
  $NewDarkSetup = if ($Shots) { Build-Setup "new-dark" $Bin $Version @("WizardMode=dark") } else { "" }
  $OldSetup = if ($OldBin) { Build-Setup "old" $OldBin $OldVersion @("OldPrograms") } else { "" }
  $ShippedSetup = if ($Helpers) { Build-Setup "shipped" $Bin $Version @("WizardMode=light", "Helpers=$Helpers") } else { "" }
  $UpdateSetup = if ($Helpers) { Build-Setup "update" $Bin $Version @("UpdateOnly") } else { "" }
}
foreach ($name in $scenarios.Keys) {
  if ($Only.Count -and $Only -notcontains $name) { continue }
  $script:Scenario = $name
  $failedBefore = $script:Failures.Count
  Log "== $name"
  Reset-Test
  try { & $scenarios[$name] } catch { Check $false "error: $_ $($_.ScriptStackTrace)" }
  Stop-TestDDM
  Reset-Test
  $result = if ($script:Failures.Count -eq $failedBefore) { "PASS" } else { "FAIL" }
  $script:Results += "$result $name"
  Log "$result $name"
}
$script:Scenario = "the installed DDM"
Log "== the installed DDM untouched"
$after = Get-RealState
foreach ($k in $before.Keys) { Check ("$($before[$k])" -eq "$($after[$k])") "$k unchanged ($($before[$k]))" }
Log ""
$script:Results | ForEach-Object { Log $_ }
if ($script:Failures.Count) { Log "FAILED: $($script:Failures.Count)"; $script:Failures | ForEach-Object { Log "  $_" }; exit 1 }
Log "all passed"
