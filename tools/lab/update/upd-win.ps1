# Update now, end to end: Help -> Check for updates -> Update now, checked the way a user's update
# goes. This header is the guide to tools/lab/update/; this script is the Windows runner (the
# setup, the portable zip and the plain zip), upd-lin.sh the Linux one. The runners:
#   1. find a newer release;
#   2. download it and check its signed checksum list;
#   3. show "Installing the update...";
#   4. put it in place (all or nothing: a file held by another program puts every old file back);
#   5. start the new copy (/updated) while the old one closes, and continue its downloads.
# They also check that DDM refuses a release whose checksum is wrong or whose list is signed by
# another key, that closing the window while it downloads or unpacks stops it, and that closing it
# once the new files go in doesn't (that can't stop half-way: it finishes out of sight).
#
# Nothing here touches the installed DDM, its data or the real releases:
# - The test copies: each run starts a copy of the given build in a folder of its own,
#   off-screen (MDM_OFFSCREEN=1), with its own data folder: the portable copy's data\ beside it,
#   the others' MDM_DATA_DIR (the script refuses to start one without it).
# - The releases: fake 9.9.9 ones made by mkrel.py, served by the lab server on 127.0.0.1
#   (--files). Their latest.json is the release feed (MDM_UPDATE_FEED), their CHANGELOG.md beside
#   it the notes across versions.
# - The keys: the checksum lists are signed with two throwaway Ed25519 keys made for each run in
#   its work folder, "test" and "other". DDM's release key is never read or needed.
# - The setup: fakesetup.cs (compiled here with the .NET Framework's csc.exe), which keeps the
#   setup's contract (its switches, /relaunch=1 starting the new copy, its exit code) and installs
#   only into the test copy's folder it is given. The real setup is never built or run: it
#   installs where the registry says DDM is.
#
# The build: these checks need the `test-update` cargo feature. It is off by default, and no
# release build turns it on. It adds:
# - MDM_TEST_UPDATE_KEY: a public key the release's checksum list may be signed with, besides
#   DDM's own;
# - /show update-now: Update now pressed, with no clicks, in the window /show updates opens (that
#   one every build has); /show update-demo:<state>: the window in a state of its own (pictures);
# - MDM_TEST_UPDATE_HOLD=N: holds "Installing the update..." (past the point of no return) N
#   seconds; MDM_TEST_UPDATE_PREPARE_HOLD=N: holds "Preparing the update..." (Cancel still works);
# - a copy beside a NEW-COPY.txt marker ("NEW-COPY 9.9.9") counts as that version after the
#   restart (the fake release carries the same program).
# The build must be release mode. A debug build is "built from source" (Install::detect), and
# those never update.
#   cargo build --release -p mdm-app --features test-update -p mdm-labserver          # Windows
#   cargo build --profile vmtest -p mdm-app --features test-update -p mdm-labserver   # Linux (mdm-lab)
#
# Windows:
#   tools\lab\update\upd-win.ps1 -Exe target\release\dannexdownloadmanager.exe -Server target\release\labserver.exe
#   ... -Only good,setup-good       some scenarios
#   ... -Shots -ShotDir <folder>    also the window's states in en, de, ar, light and dark (after
#                                   the scenarios), with PrintWindow (tools\lab\cap-own.ps1)
# Needs Python 3, gpg (Git for Windows has one) and csc.exe (.NET Framework 4, in Windows). The
# work folder is target\update-e2e (or -Work), emptied first: the copies, releases, keys and
# log.txt are there. The windows open off the screens and nothing is clicked: closing a window is
# its title bar's WM_CLOSE.
#
# Linux, the .tar.gz and the AppImage: upd-lin.sh (its header says how). macOS (the .dmg:
# hdiutil, ditto) has no runner yet: build, clippy and the unit tests of its commands only.
#
# Scenarios and what each must show. Each runner prints PASS or FAIL per scenario and exits with
# 1 when any fails. Windows' names (Linux's in brackets):
#   good (targz-good, appimage-good)          the portable zip: downloaded, checked, put in place;
#                                             the new copy started with /updated; the old ended
#   plain-good                                the same for the plain zip (its data elsewhere)
#   setup-good                                the setup: run silently through its shell, DDM
#                                             closed, files in, the new copy started by the setup
#   setup-fails                               the setup ends without installing (code 2, its
#                                             password prompt declined): the shell starts the old
#                                             copy again, which says the update didn't finish
#   bad-hash (targz-bad-hash)                 refused (not genuine); nothing replaced or started
#   other-key (appimage-other-key)            refused (list signed by another key); likewise
#   close-download (targz-close-download)     the window closed while it downloads (the asset at
#                                             1 MB/s by slowserve.py): nothing replaced or started
#   cancel-prepare                            the window closed while it unpacks (held 8 s):
#                                             stopped, nothing replaced or started, no stage left
#   close-install (appimage-close-install)    the window closed during "Installing the update..."
#                                             (held 6 s): it can't stop, so it finishes out of
#                                             sight: replaced, the new copy started, the old ended
#   locked                                    a file of the release held open by another program:
#                                             every file put back, nothing started, no .old left,
#                                             the window says which file
#   resume                                    a download running at Update now continues in the
#                                             new copy
#
# The files:
# - mkrel.py: makes a fake release (the asset, SHA256SUMS.txt and its signature, latest.json,
#   CHANGELOG.md). On its first use in a work folder it also makes the throwaway keys there.
# - slowserve.py: serves a folder slowly (the cancel-while-downloading scenario).
# - fakesetup.cs: the setup's stand-in (above).
# - upd-win.ps1, upd-lin.sh: the runners.
param(
  [Parameter(Mandatory)][string]$Exe,
  [Parameter(Mandatory)][string]$Server,
  [string]$Work = "",
  [string[]]$Only = @(),
  [switch]$Shots,
  [string]$ShotDir = "",
  [int]$Port = 8298,
  [int]$SlowPort = 8297
)
$ErrorActionPreference = "Stop"
$Only = @($Only | ForEach-Object { $_ -split "," } | Where-Object { $_ })
$root = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
$Exe = (Resolve-Path $Exe).Path
$Server = (Resolve-Path $Server).Path
if (-not $Work) { $Work = Join-Path $root "target\update-e2e" }
if (Test-Path $Work) { Remove-Item -Recurse -Force $Work }
New-Item -ItemType Directory -Force $Work | Out-Null
if ($Shots -and -not $ShotDir) { $ShotDir = Join-Path $Work "shots" }
if ($ShotDir) { New-Item -ItemType Directory -Force $ShotDir | Out-Null }
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class UW {
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(P f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static List<KeyValuePair<IntPtr,string>> Of(uint pid) {
    var r = new List<KeyValuePair<IntPtr,string>>();
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid && IsWindowVisible(h)) {
        var sb = new StringBuilder(512); GetWindowText(h, sb, 512);
        r.Add(new KeyValuePair<IntPtr,string>(h, sb.ToString()));
      }
      return true;
    }, IntPtr.Zero);
    return r;
  }
}
"@
$t0 = Get-Date
# To the console and log.txt, never to the pipeline (a function's output is its result).
function Log([string]$m) {
  $l = "[{0,6:N1}s] {1}" -f ((Get-Date) - $t0).TotalSeconds, $m
  Write-Host $l
  Add-Content -Encoding utf8 -Path "$Work\log.txt" -Value $l
}
$WM_CLOSE = 0x10

# --- The setup's stand-in, compiled here.
$csc = Join-Path $env:WINDIR "Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if (-not (Test-Path $csc)) { throw "csc.exe (.NET Framework 4) not found: $csc" }
$fakeSetup = "$Work\fakesetup.exe"
& $csc /nologo /target:winexe "/out:$fakeSetup" "$PSScriptRoot\fakesetup.cs" | ForEach-Object { Log "  csc: $_" }
if ($LASTEXITCODE) { throw "fakesetup.cs didn't compile" }

# --- The releases: one folder each, signed with this run's throwaway keys.
$keys = "$Work\keys"
$base = "http://127.0.0.1:$Port/files"
$assets = @{
  portable = "DannexDownloadManager-9.9.9-portable.zip"
  plain = "DannexDownloadManager-9.9.9-x64.zip"
  setup = "DannexDownloadManager-9.9.9-setup.exe"
}
function Release([string]$name, [string]$kind, [string[]]$more) {
  $out = "$Work\rel-$name"
  $type = if ($kind -eq "setup") { "file" } else { "zip" }
  $program = if ($kind -eq "setup") { $fakeSetup } else { $Exe }
  & python "$PSScriptRoot\mkrel.py" --keys $keys --out $out --base $base --asset $assets[$kind] --kind $type `
    --program $program --program-name dannexdownloadmanager.exe @more | ForEach-Object { Log "  $_" }
  if ($LASTEXITCODE) { throw "mkrel.py failed" }
  $out
}
Log "making the fake releases (throwaway keys in $keys)"
$rel = @{
  "portable-good" = Release "portable-good" portable @()
  "portable-pad" = Release "portable-pad" portable @("--pad", "1")
  "plain-good" = Release "plain-good" plain @()
  "setup-good" = Release "setup-good" setup @()
  "bad-hash" = Release "bad-hash" portable @("--sums", "bad")
  "other-key" = Release "other-key" portable @("--signer", "other")
  "slow" = Release "slow" portable @("--pad", "30", "--asset-base", "http://127.0.0.1:$SlowPort")
}
$key = "$keys\test-key.asc"

# The settings every run starts from (docs-shots.ps1's), written by Python: exact JSON, no BOM.
function Settings([string]$path, [string]$lang, [bool]$dark, [string]$downloads) {
  @'
import json, sys
path, lang, dark, dl = sys.argv[1:5]
dark = dark == "1"
cats = ["General", "Compressed", "Documents", "Music", "Programs", "Video", "Torrents"]
s = dict(language=lang, language_asked=True, helpers_asked=True, extension_never_ask=True,
         update_check=False, torrent_incoming=False, torrent_upnp=False, torrent_dht=False,
         torrent_lsd=False, dark_mode_support=dark, always_dark=dark, notes_seen="2.0.1",
         category_dirs=[[c, dl] for c in cats])
json.dump({"next_id": 1, "items": [], "version": 2, "settings": s}, open(path, "w"))
'@ | python - $path $lang $(if ($dark) { "1" } else { "0" }) $downloads
}

function Hash([string]$p) { if (Test-Path $p) { (Get-FileHash -Algorithm SHA256 $p).Hash } else { "" } }

# A window of process $id that wasn't in $before, waited for up to $secs. Never the main window
# ("Dannex Download Manager 2.0.1" in every language): it can turn visible again meanwhile, and a
# WM_CLOSE meant for a dialog would quit the copy.
function NewWindow([int]$id, $before, [double]$secs = 15) {
  $until = (Get-Date).AddSeconds($secs)
  while ((Get-Date) -lt $until) {
    $w = [UW]::Of([uint32]$id) | Where-Object { $before -notcontains $_.Key -and $_.Value -notlike "Dannex Download Manager*" } | Select-Object -First 1
    if ($w) { return $w }
    Start-Sleep -Milliseconds 100
  }
  $null
}

# --- One run: a copy in its own folder and data folder, its update window, Update now.
function Run([string]$name, [hashtable]$s, [string]$lang = "en", [bool]$dark = $false, [string]$shots = "") {
  $kind = $s.kind
  # Its folder's name has a space, an accent and an apostrophe, as people's folders have.
  $w = "$Work\$name"; $copy = "$w\Zoë K's copy"
  New-Item -ItemType Directory -Force $copy, "$w\Downloads" | Out-Null
  Copy-Item $Exe "$copy\dannexdownloadmanager.exe"
  $data = if ($kind -eq "portable") { "$copy\data" } else { "$w\data" }
  New-Item -ItemType Directory -Force $data | Out-Null
  # The setup's copy: its uninstaller beside the program (Install::detect).
  if ($kind -eq "setup") { Set-Content -Path "$copy\unins000.exe" -Value "" }
  Settings "$data\downloads.json" $lang $dark "$w\Downloads"
  $suffix = "$lang-" + $(if ($dark) { "dark" } else { "light" })
  $srv = Start-Process -PassThru -WindowStyle Hidden $Server -ArgumentList "--bind", "127.0.0.1:$Port", "--files", $rel[$s.rel]
  $slow = $null
  if ($s.rel -eq "slow") {
    $slow = Start-Process -PassThru -WindowStyle Hidden python -ArgumentList "`"$PSScriptRoot\slowserve.py`"", "`"$($rel[$s.rel])`"", "$SlowPort", "1000000"
  }
  $env:MDM_OFFSCREEN = "1"
  $env:MDM_UPDATE_FEED = "$base/latest.json"
  $env:MDM_TEST_UPDATE_KEY = $key
  Remove-Item Env:MDM_TEST_UPDATE_HOLD, Env:MDM_TEST_UPDATE_PREPARE_HOLD, Env:MDM_DATA_DIR, Env:DDM_DATA_DIR -ErrorAction SilentlyContinue
  if ($s.hold) { $env:MDM_TEST_UPDATE_HOLD = "$($s.hold)" }
  if ($s.prepareHold) { $env:MDM_TEST_UPDATE_PREPARE_HOLD = "$($s.prepareHold)" }
  if ($kind -ne "portable") { $env:MDM_DATA_DIR = $data }
  if ($kind -eq "setup") {
    New-Item -ItemType Directory -Force "$w\payload" | Out-Null
    Copy-Item $Exe "$w\payload\dannexdownloadmanager.exe"
    [IO.File]::WriteAllText("$w\payload\NEW-COPY.txt", "NEW-COPY 9.9.9`n")
    $env:MDM_FAKE_SETUP_TO = $copy
    $env:MDM_FAKE_SETUP_FROM = "$w\payload"
    $env:MDM_FAKE_SETUP_EXIT = "$(if ($s.setupExit) { $s.setupExit } else { 0 })"
    $env:MDM_FAKE_SETUP_LOG = "$w\setup-log.txt"
  }
  # Never a copy that would share the installed DDM's data folder.
  if ($kind -ne "portable" -and -not $env:MDM_DATA_DIR) { throw "no MDM_DATA_DIR for $name" }
  $held = $null
  if ($s.lock) {
    # A file the release has, held open by another program (no sharing at all).
    [IO.File]::WriteAllText("$copy\$($s.lock)", "the old file")
    $held = [IO.File]::Open("$copy\$($s.lock)", "Open", "Read", "None")
  }
  $r = @{ started = $false; oldEnded = $false; marker = $false; intact = $true; resumed = $false; failWindow = $false; status = "" }
  $exeHash = Hash "$copy\dannexdownloadmanager.exe"
  try {
    $app = Start-Process -PassThru "$copy\dannexdownloadmanager.exe"
    $main = $null
    for ($i = 0; $i -lt 200 -and -not $main; $i++) { Start-Sleep -Milliseconds 100; $main = [UW]::Of([uint32]$app.Id) | Select-Object -First 1 }
    if (-not $main) { throw "$name`: DDM showed no window" }
    Start-Sleep 2
    if ($s.resume) {
      & "$copy\dannexdownloadmanager.exe" /d "http://127.0.0.1:$Port/gen/80M/movie.bin?rate=300K" /p "$w\Downloads" /n | Out-Null
      Start-Sleep 4
      # Its part and its resume state are in the data folder's temp until it is done.
      Log "  a download is running: $(@(Get-ChildItem "$data\temp" -Filter "*.ddm.part").Count) part file"
    }
    $before = [UW]::Of([uint32]$app.Id) | ForEach-Object { $_.Key }
    & "$copy\dannexdownloadmanager.exe" /show updates | Out-Null
    $upd = NewWindow $app.Id $before 45
    if (-not $upd) { throw "$name`: no update window" }
    Start-Sleep 2
    if ($shots) {
      & "$root\tools\lab\cap-own.ps1" -ProcessId $app.Id -Title $upd.Value -Out "$ShotDir\update-found-$suffix.png" | Out-Null
      Log "  shot update-found-$suffix.png"
    }
    & "$copy\dannexdownloadmanager.exe" /show update-now | Out-Null
    Log "  Update now pressed ($($upd.Value))"
    if ($shots) {
      Start-Sleep 4
      & "$root\tools\lab\cap-own.ps1" -ProcessId $app.Id -Title $upd.Value -Out "$ShotDir\update-downloading-$suffix.png" | Out-Null
      Log "  shot update-downloading-$suffix.png"
      # The rest of the file at 1 MB/s, then the hold keeps "Installing the update..." (the
      # log names the phase once it is there).
      $until = (Get-Date).AddSeconds(180)
      while ((Get-Date) -lt $until -and -not ((Test-Path "$data\logs\ddm.log") -and
             (Select-String -Quiet -Path "$data\logs\ddm.log" -Pattern "update: phase Replacing"))) { Start-Sleep -Milliseconds 250 }
      Start-Sleep 2
      & "$root\tools\lab\cap-own.ps1" -ProcessId $app.Id -Title $upd.Value -Out "$ShotDir\update-installing-$suffix.png" | Out-Null
      Log "  shot update-installing-$suffix.png"
      return $r
    }
    # Closed in the phase the scenario is about: the log names each phase as the update enters it
    # (a busy machine unpacks slower than any fixed delay assumes).
    $closeAt = [bool]$s.close
    if ($closeAt) {
      $phase = @{ download = "Downloading"; prepare = "Preparing"; install = "Replacing" }[$s.close]
      $until = (Get-Date).AddSeconds(60)
      while ((Get-Date) -lt $until -and -not ((Test-Path "$data\logs\ddm.log") -and
             (Select-String -Quiet -Path "$data\logs\ddm.log" -Pattern "update: phase $phase"))) { Start-Sleep -Milliseconds 100 }
      Start-Sleep -Milliseconds 1500
      [UW]::PostMessage($upd.Key, $WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
      Log "  the update window closed ($($s.close): phase $phase)"
    }
    # Long enough for a restart; a scenario where nothing may start watches a while for one.
    $wait = if ($s.want.started) { 35 } elseif ($closeAt) { 12 } else { 30 }
    $deadline = (Get-Date).AddSeconds($wait + $s.hold + $s.prepareHold)
    $newProc = $null
    while ((Get-Date) -lt $deadline) {
      if (-not $r.oldEnded -and $app.HasExited) { $r.oldEnded = $true; Log "  the old copy ended" }
      if (-not $r.started) {
        $newProc = Get-CimInstance Win32_Process -Filter "Name='dannexdownloadmanager.exe'" | Where-Object { $_.CommandLine -like "*$copy*" -and $_.CommandLine -like "*/updated*" } | Select-Object -First 1
        if ($newProc) { $r.started = $true; Log "  a new copy started: $($newProc.CommandLine)" }
      }
      if ($r.oldEnded -and $r.started) { break }
      # Nothing more to wait for once the log says it failed (no restart comes after that).
      if (-not $s.want.started -and -not $closeAt -and (Test-Path "$data\logs\ddm.log") -and
          (Select-String -Quiet -Path "$data\logs\ddm.log" -Pattern "update: not installed")) { Start-Sleep 2; break }
      Start-Sleep -Milliseconds 250
    }
    if ($s.resume -and $r.started) {
      # The part file has its full size from the start: the download's progress is its resume
      # state (saved every 2 s while it runs), which only the new copy can write now.
      $state = { (Get-ChildItem "$data\temp" -Filter "*.ddm.json" | ForEach-Object { (Get-FileHash $_.FullName).Hash }) -join "," }
      Start-Sleep 6
      $a = & $state
      Start-Sleep 5
      $b = & $state
      $said = (Test-Path "$data\logs\ddm.log") -and (Select-String -Quiet -Path "$data\logs\ddm.log" -Pattern "after the restart.*resume: \[\d")
      $r.resumed = $said -and $a -and ($b -ne $a)
      Log "  after the restart: the download's resume state $(if ($b -ne $a) { 'moves on' } else { 'stands still' }); the log names the download: $said"
    }
    if ($kind -eq "setup" -and $r.started -and $newProc) {
      Start-Sleep 4
      $r.failWindow = [bool]([UW]::Of([uint32]$newProc.ProcessId) | Where-Object { $_.Value -like "Check for updates*" })
      if (Test-Path "$w\setup-log.txt") { Get-Content "$w\setup-log.txt" | ForEach-Object { Log "  setup: $_" } }
    }
    if (-not $r.started) {
      $still = [UW]::Of([uint32]$app.Id) | Where-Object { $_.Key -eq $upd.Key }
      if ($still) { & "$root\tools\lab\cap-own.ps1" -ProcessId $app.Id -Title $upd.Value -Out "$w\update-window.png" | Out-Null; Log "  window left: $w\update-window.png" }
    }
    if (Test-Path "$data\logs\ddm.log") {
      $r.status = (Select-String -Path "$data\logs\ddm.log" -Pattern "update: not installed: (.*)" | Select-Object -Last 1 | ForEach-Object { $_.Matches[0].Groups[1].Value })
      if ($r.status) { Log "  the log: not installed: $($r.status)" }
    }
    $r.marker = Test-Path "$copy\NEW-COPY.txt"
    # The new copy removes the old programs as soon as nothing runs them (the old copy's crash
    # monitor ends a moment after it): within its 35 s of tries.
    $leftover = { @(Get-ChildItem $copy -Name -Force | Where-Object { $_ -like "*.old" -or $_ -like ".ddm-update*" }) }
    $until = (Get-Date).AddSeconds($(if ($r.started) { 40 } else { 0 }))
    while (((& $leftover).Count) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 500 }
    $left = @(& $leftover)
    $r.intact = ($left.Count -eq 0) -and ((Hash "$copy\dannexdownloadmanager.exe") -eq $exeHash)
    Log "  folder: $((Get-ChildItem $copy -Name -Force) -join ', ')"
    return $r
  } finally {
    if ($held) { $held.Close() }
    Get-CimInstance Win32_Process -Filter "Name='dannexdownloadmanager.exe'" | Where-Object { $_.CommandLine -like "*$copy*" } |
      ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    if ($app -and -not $app.HasExited) { Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue }
    Stop-Process -Id $srv.Id -Force -ErrorAction SilentlyContinue
    if ($slow) { Stop-Process -Id $slow.Id -Force -ErrorAction SilentlyContinue }
    Remove-Item Env:MDM_OFFSCREEN, Env:MDM_UPDATE_FEED, Env:MDM_TEST_UPDATE_KEY, Env:MDM_TEST_UPDATE_HOLD, Env:MDM_TEST_UPDATE_PREPARE_HOLD, Env:MDM_DATA_DIR, Env:MDM_FAKE_SETUP_TO, Env:MDM_FAKE_SETUP_FROM, Env:MDM_FAKE_SETUP_EXIT, Env:MDM_FAKE_SETUP_LOG -ErrorAction SilentlyContinue
    Start-Sleep 1
  }
}

# --- The scenarios: (kind, release, holds, close, setup's exit) and what each must show.
$none = @{ started = $false; oldEnded = $false; marker = $false; intact = $true }
$done = @{ started = $true; oldEnded = $true; marker = $true }
$scenarios = [ordered]@{
  "good"           = @{ kind = "portable"; rel = "portable-good"; hold = 2; want = $done }
  "plain-good"     = @{ kind = "plain"; rel = "plain-good"; want = $done }
  "setup-good"     = @{ kind = "setup"; rel = "setup-good"; want = @{ started = $true; oldEnded = $true; marker = $true; failWindow = $false } }
  "setup-fails"    = @{ kind = "setup"; rel = "setup-good"; setupExit = 2; want = @{ started = $true; oldEnded = $true; marker = $false; failWindow = $true } }
  "bad-hash"       = @{ kind = "portable"; rel = "bad-hash"; want = $none }
  "other-key"      = @{ kind = "portable"; rel = "other-key"; want = $none }
  "close-download" = @{ kind = "portable"; rel = "slow"; close = "download"; want = $none }
  "cancel-prepare" = @{ kind = "portable"; rel = "portable-good"; prepareHold = 8; close = "prepare"; want = $none }
  "close-install"  = @{ kind = "portable"; rel = "portable-good"; hold = 6; close = "install"; want = $done }
  "locked"         = @{ kind = "portable"; rel = "portable-pad"; lock = "padding.bin"; want = $none }
  "resume"         = @{ kind = "portable"; rel = "portable-good"; resume = $true; want = @{ started = $true; oldEnded = $true; marker = $true; resumed = $true } }
}
$failed = @()
foreach ($name in $scenarios.Keys) {
  if ($Only.Count -and $Only -notcontains $name) { continue }
  $s = $scenarios[$name]
  foreach ($k in "hold", "prepareHold") { if (-not $s[$k]) { $s[$k] = 0 } }
  Log "=== $name ($($s.kind))"
  $got = Run $name $s
  $bad = @($s.want.Keys | Where-Object { $got[$_] -ne $s.want[$_] })
  $line = "started=$($got.started) old-ended=$($got.oldEnded) replaced=$($got.marker) intact=$($got.intact) resumed=$($got.resumed) fail-window=$($got.failWindow)"
  if ($bad.Count) { $failed += $name; Log "FAIL $name`: $line (expected $(($bad | ForEach-Object { "$_=$($s.want[$_])" }) -join ' '))" }
  else { Log "PASS $name`: $line" }
}

# --- Pictures: the window's states, in each language and mode.
function DemoShots([string]$lang, [bool]$dark) {
  $suffix = "$lang-" + $(if ($dark) { "dark" } else { "light" })
  $w = "$Work\demo-$suffix"; $copy = "$w\copy"
  New-Item -ItemType Directory -Force "$copy\data", "$w\Downloads" | Out-Null
  Copy-Item $Exe "$copy\dannexdownloadmanager.exe"
  Settings "$copy\data\downloads.json" $lang $dark "$w\Downloads"
  $env:MDM_OFFSCREEN = "1"
  try {
    $app = Start-Process -PassThru "$copy\dannexdownloadmanager.exe"
    $main = $null
    for ($i = 0; $i -lt 200 -and -not $main; $i++) { Start-Sleep -Milliseconds 100; $main = [UW]::Of([uint32]$app.Id) | Select-Object -First 1 }
    Start-Sleep 2
    foreach ($state in "failed", "not-installed", "offline", "latest", "whats-new") {
      $before = [UW]::Of([uint32]$app.Id) | ForEach-Object { $_.Key }
      $show = if ($state -eq "whats-new") { "whats-new:2.0.0" } else { "update-demo:$state" }
      & "$copy\dannexdownloadmanager.exe" /show $show | Out-Null
      $win = NewWindow $app.Id $before 30
      if (-not $win) { Log "  no window for $state"; continue }
      Start-Sleep 2
      $file = if ($state -eq "whats-new") { "whats-new-$suffix.png" } else { "update-$state-$suffix.png" }
      & "$root\tools\lab\cap-own.ps1" -ProcessId $app.Id -Title $win.Value -Out "$ShotDir\$file" | Out-Null
      Log "  shot $file"
      [UW]::PostMessage($win.Key, $WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
      Start-Sleep 1
    }
  } finally {
    if ($app -and -not $app.HasExited) { Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue }
    Remove-Item Env:MDM_OFFSCREEN -ErrorAction SilentlyContinue
    Start-Sleep 1
  }
}
if ($Shots) {
  foreach ($lang in "en", "de", "ar") {
    foreach ($dark in $false, $true) {
      Log "=== shots $lang $(if ($dark) { 'dark' } else { 'light' })"
      Run "shots-$lang-$dark" @{ kind = "portable"; rel = "slow"; hold = 300; prepareHold = 0 } $lang $dark "yes" | Out-Null
      DemoShots $lang $dark
    }
  }
  Log "shots in $ShotDir"
}
if ($failed.Count) { Log "failed: $($failed -join ', ')"; exit 1 }
Log "all passed"
