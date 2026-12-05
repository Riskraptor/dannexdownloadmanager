# Every action instant, measured (2.3, item 21; docs/dev/instant.md has the table): how long
# each of a person's actions takes in a real Dannex Download Manager, from the action to its
# result on the screen. A DDM of its own (MDM_DATA_DIR, MDM_OFFSCREEN: its windows open far off
# the screens and never take the keyboard), its own lab server, and its own native host. Each
# action runs -Runs times after one that warms up (the first open of a window reads its code
# and fonts from the disk), and the table gives each one's median, its slowest, and the longest
# pass of the main window meanwhile (a pass that long is a window that doesn't answer).
#
# Two clocks: the app's own (MDM_INSTANT=1: its "instant:" lines, from the action as the app
# sees it: a key in its pass, a command as its channel took it) and this script's (from the
# moment it acted until the window was on the screen, polled every millisecond).
#
#   cargo build --profile profiling -p mdm-app -p mdm-nmhost -p mdm-labserver
#   tools\lab\instant.ps1 -Bin D:\ddm-targets\instant\profiling
#   tools\lab\instant.ps1 -Bin ... -Only windows,addurl -Runs 7
#   tools\lab\instant.ps1 -Bin ... -Only library -Library 5000
#   tools\lab\instant.ps1 -Bin ... -Only search -Index D:\scratch\index.sqlite
#
# The search index (-Index) is the search crate's own measurement's (crates/search/src/index/
# bench.rs: MDM_BENCH_DB=<file> MDM_BENCH_ROWS=1000000 cargo test -p mdm-search --profile
# profiling bench -- --ignored); it is copied, never written.
param(
  [string]$Bin = "target\profiling",
  [int]$Runs = 5,
  # start, windows, addurl, cmdline, host, library, search (all when empty).
  [string[]]$Only = @(),
  # Made-up rows in the list (MDM_SYNTHETIC_LIST) for every run but the Library's.
  [int]$Items = 0,
  # The Library's media files (finished videos and songs, files of their own).
  [int]$Library = 5000,
  # A search index to copy in (search).
  [string]$Index = "",
  # The run's folder; default target\instant in this checkout.
  [string]$Work = "",
  # The results as JSON too.
  [string]$Out = "",
  [switch]$Keep
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$bin = (Resolve-Path $(if ([IO.Path]::IsPathRooted($Bin)) { $Bin } else { Join-Path $root $Bin })).Path
$exe = Join-Path $bin "dannexdownloadmanager.exe"
$hostExe = Join-Path $bin "dannexdownloadmanager-nmhost.exe"
$work = if ($Work) { $Work } else { Join-Path $root "target\instant" }
$Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
function Wanted([string]$what) { (-not $Only.Count) -or ($Only -contains $what) }

Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
using System.Threading; using System.Net.Sockets; using System.IO;
public static class IN {
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(P f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint type);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  // The app's windows on the screen. Not winit's own: its thread's event window is "visible" too
  // (a disabled, transparent 5 px one), and closing it would leave the app's channel unanswered.
  public static List<IntPtr> Visible(uint pid) {
    var o = new List<IntPtr>();
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p != pid || !IsWindowVisible(h)) return true;
      var c = new StringBuilder(256); GetClassName(h, c, 256);
      if (!c.ToString().StartsWith("Winit Thread Event Target")) o.Add(h);
      return true;
    }, IntPtr.Zero);
    return o;
  }
  public static string Title(IntPtr h) { var sb = new StringBuilder(256); GetWindowText(h, sb, 256); return sb.ToString(); }
  // A visible window of `pid` that isn't in `known` (and not a menu), polled every millisecond:
  // the window and the moment (UTC ticks) it was seen; Zero when none comes within `ms`.
  public static IntPtr WaitNew(uint pid, HashSet<IntPtr> known, int ms, out long at) {
    var until = DateTime.UtcNow.AddMilliseconds(ms);
    while (DateTime.UtcNow < until) {
      foreach (var h in Visible(pid)) {
        if (!known.Contains(h) && !Title(h).StartsWith("dannexdownloadmanager menu")) { at = DateTime.UtcNow.Ticks; return h; }
      }
      Thread.Sleep(1);
    }
    at = 0; return IntPtr.Zero;
  }
  public static IntPtr WaitTitled(uint pid, string title, int ms, out long at) {
    var until = DateTime.UtcNow.AddMilliseconds(ms);
    while (DateTime.UtcNow < until) {
      foreach (var h in Visible(pid)) { if (Title(h).StartsWith(title)) { at = DateTime.UtcNow.Ticks; return h; } }
      Thread.Sleep(1);
    }
    at = 0; return IntPtr.Zero;
  }
  public static bool WaitGone(IntPtr h, uint pid, int ms) {
    var until = DateTime.UtcNow.AddMilliseconds(ms);
    while (DateTime.UtcNow < until) { if (!Visible(pid).Contains(h)) return true; Thread.Sleep(5); }
    return false;
  }
  public static void Close(IntPtr h) { PostMessage(h, 0x0010, IntPtr.Zero, IntPtr.Zero); }
  // A key pressed and let go in window `h` (posted: the real keyboard and focus stay the person's).
  public static void Key(IntPtr h, uint vk) {
    uint scan = MapVirtualKey(vk, 0);
    PostMessage(h, 0x0100, (IntPtr)vk, (IntPtr)(1 | (scan << 16)));
    PostMessage(h, 0x0101, (IntPtr)vk, (IntPtr)(unchecked((int)(1 | (scan << 16) | (3u << 30)))));
  }
  // One line to the app's command channel, its answer back.
  public static string Ipc(int port, string line) {
    using (var c = new TcpClient()) {
      c.Connect("127.0.0.1", port);
      var s = c.GetStream();
      var b = Encoding.UTF8.GetBytes(line + "\n");
      s.Write(b, 0, b.Length);
      s.ReadTimeout = 5000;
      return new StreamReader(s, Encoding.UTF8).ReadLine();
    }
  }
}
"@

$results = New-Object System.Collections.ArrayList
# One measurement's runs: the median and the slowest, the app's clock and this script's.
function Add-Result([string]$what, [double[]]$app, [double[]]$ext, [double[]]$pass) {
  $med = { param($xs) $xs = @($xs | Where-Object { $_ -ge 0 } | Sort-Object); if (-not $xs.Count) { $null } else { $m = [int][Math]::Floor($xs.Count / 2); if ($xs.Count % 2) { $xs[$m] } else { ($xs[$m - 1] + $xs[$m]) / 2 } } }
  $max = { param($xs) $xs = @($xs | Where-Object { $_ -ge 0 }); if ($xs.Count) { ($xs | Measure-Object -Maximum).Maximum } else { $null } }
  $row = [pscustomobject][ordered]@{
    what = $what; app_ms = & $med $app; app_max = & $max $app
    screen_ms = & $med $ext; screen_max = & $max $ext; longest_pass_ms = & $max $pass; runs = @($app + $ext | Where-Object { $_ -ge 0 }).Count
  }
  [void]$results.Add($row)
  $row | Format-Table -AutoSize | Out-String -Width 200 | Write-Host
}

# The log's lines since `from` (UTC ticks) matching `pattern`, as (ticks, text).
function Get-Lines([string]$log, [long]$from, [string]$pattern) {
  if (-not (Test-Path $log)) { return @() }
  $fs = [IO.File]::Open($log, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
  try { $lines = (New-Object IO.StreamReader($fs)).ReadToEnd() -split "`r?`n" } finally { $fs.Dispose() }
  foreach ($l in $lines) {
    if ($l -notmatch '^(\S+Z)\s+\w+\s.*?(\S.*)$') { continue }
    if ($l -notmatch $pattern) { continue }
    $t = [DateTime]::Parse(($l -split '\s+')[0], $null, [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal).Ticks
    if ($t -ge $from) { , @($t, $l) }
  }
}
# The first "instant:" line since `from` naming `what`: (ms after the action, longest pass ms).
function Get-Instant([string]$log, [long]$from, [string]$what, [int]$waitMs = 3000) {
  $until = (Get-Date).AddMilliseconds($waitMs)
  do {
    $l = @(Get-Lines $log $from ("instant: " + $what))
    if ($l.Count -and $l[0][1] -match '(\d+) ms after the action.*longest pass (\d+) ms') { return @([double]$Matches[1], [double]$Matches[2]) }
    Start-Sleep -Milliseconds 50
  } while ((Get-Date) -lt $until)
  @(-1, -1)
}

$ms = { param($a, $b) [Math]::Round(($b - $a) / 1e4, 1) }

function New-Data([string]$data, [hashtable]$more = @{}) {
  if (Test-Path $data) { Remove-Item $data -Recurse -Force }
  New-Item -ItemType Directory -Force $data | Out-Null
  $downloads = Join-Path (Split-Path -Parent $data) "Downloads"
  New-Item -ItemType Directory -Force $downloads | Out-Null
  $dirs = @("General", "Compressed", "Documents", "Music", "Programs", "Video", "Torrents") |
    ForEach-Object { , @($_, $(if ($_ -eq "General") { $downloads } else { "$downloads\$_" })) }
  $version = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
  $settings = [ordered]@{
    language = "en"; language_asked = $true; helpers_asked = $true; extension_never_ask = $true
    update_check = $false; notes_seen = $version; category_dirs = $dirs
  }
  foreach ($k in $more.Keys) { $settings[$k] = $more[$k] }
  $list = [ordered]@{ next_id = 1; version = 2; items = @(); settings = $settings }
  [IO.File]::WriteAllText("$data\downloads.json", ($list | ConvertTo-Json -Depth 8))
  # The video helpers and the player as if there: a run never downloads them (they aren't used).
  foreach ($t in @("yt-dlp", "ffmpeg")) {
    New-Item -ItemType Directory -Force "$data\tools\$t\given" | Out-Null
    $fake = "$data\tools\$t\given\$t.exe"
    [IO.File]::WriteAllBytes($fake, [byte[]]@())
    [IO.File]::WriteAllText("$data\tools\$t\current.json", (@{ version = "given"; exe = $fake } | ConvertTo-Json))
  }
  New-Item -ItemType Directory -Force "$data\tools\mpv" | Out-Null
  [IO.File]::WriteAllText("$data\tools\mpv\wanted", "off")
  $downloads
}

$app = $null; $srv = $null
function Start-App([string]$data, [string[]]$appArgs = @(), [switch]$NoWait) {
  $ipc = Join-Path $data "ipc.json"
  if (Test-Path $ipc) { Remove-Item $ipc -Force }
  $env:MDM_DATA_DIR = $data
  for ($try = 0; $try -lt 3; $try++) {
    $a = if ($appArgs.Count) { Start-Process -PassThru $exe -ArgumentList $appArgs } else { Start-Process -PassThru $exe }
    for ($i = 0; $i -lt 600 -and -not (Test-Path $ipc) -and -not $a.HasExited; $i++) { Start-Sleep -Milliseconds 50 }
    if (Test-Path $ipc) { break }
    # The last run's DDM still closing took it (one DDM per data folder): again in a moment.
    if ($a.HasExited) { Start-Sleep 3 } else { break }
  }
  if (-not (Test-Path $ipc)) { throw "DDM didn't open its channel" }
  if (-not $NoWait) {
    # Its main window on the screen (a busy computer's graphics driver can take seconds), then
    # a moment for the start's own work to settle.
    $at = 0
    [IN]::WaitTitled([uint32]$a.Id, "Dannex Download Manager", 60000, [ref]$at) | Out-Null
    Start-Sleep 3
  }
  $a
}
function Get-Endpoint([string]$data) { Get-Content (Join-Path $data "ipc.json") -Raw | ConvertFrom-Json }
function Send-App([string]$data, [hashtable]$cmd) {
  $ep = Get-Endpoint $data
  $cmd.token = $ep.token
  [IN]::Ipc($ep.port, ($cmd | ConvertTo-Json -Compress -Depth 4))
}
function Stop-App([string]$data) {
  if (-not $script:app) { return }
  try { Send-App $data @{ exit = $true } | Out-Null } catch {}
  if (-not $script:app.WaitForExit(15000)) { Stop-Process -Id $script:app.Id -Force -ErrorAction SilentlyContinue }
  $script:app = $null
}
# Every window but the main one closed (what a run left open).
function Close-Others([uint32]$id) {
  foreach ($h in [IN]::Visible($id)) {
    if (-not [IN]::Title($h).StartsWith("Dannex Download Manager")) { [IN]::Close($h) }
  }
  Start-Sleep -Milliseconds 300
}

# One message to the native host as the browser sends it (a fresh host each time, as
# sendNativeMessage starts one): its time from being started to its answer, and the answer.
function Send-ToHost([hashtable]$message) {
  $psi = New-Object System.Diagnostics.ProcessStartInfo $hostExe
  $psi.Arguments = "chrome-extension://nphkobgebehllokfnmfdchmcbolllkif/"
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
  $t0 = [DateTime]::UtcNow.Ticks
  $p = [System.Diagnostics.Process]::Start($psi)
  $json = [Text.Encoding]::UTF8.GetBytes(($message | ConvertTo-Json -Compress -Depth 4))
  $in = $p.StandardInput.BaseStream
  $in.Write([BitConverter]::GetBytes([uint32]$json.Length), 0, 4); $in.Write($json, 0, $json.Length); $in.Flush()
  $out = $p.StandardOutput.BaseStream
  $len = New-Object byte[] 4; $got = 0
  while ($got -lt 4) { $n = $out.Read($len, $got, 4 - $got); if ($n -le 0) { break }; $got += $n }
  $t1 = [DateTime]::UtcNow.Ticks
  $reply = ""
  if ($got -eq 4) {
    $size = [BitConverter]::ToUInt32($len, 0); $buf = New-Object byte[] $size; $got = 0
    while ($got -lt $size) { $n = $out.Read($buf, $got, $size - $got); if ($n -le 0) { break }; $got += $n }
    $reply = [Text.Encoding]::UTF8.GetString($buf, 0, $got)
  }
  $in.Close(); $p.WaitForExit(5000) | Out-Null
  @{ ms = (& $ms $t0 $t1); reply = $reply }
}
$browser = @{ v = "2.0.0"; brands = @("Chromium", "Google Chrome")
  userAgent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36" }

# The extension's questions, each to a host of its own: its hello, the video button's (shown
# here?), the quality menu's look-up (its first poll after it). `$what`: the list it runs with.
function Measure-Host([string]$what) {
  $page = "http://127.0.0.1:$port/page?video=" + [Uri]::EscapeDataString("/gen/4M/clip.mp4")
  $asks = [ordered]@{
    "host: the extension's hello" = @{ hello = $true }
    "host: the video button's question" = @{ panel = $true; url = $page }
    "host: the menu's look-up" = @{ videoLookup = @{ page = $page } }
  }
  foreach ($k in $asks.Keys) {
    $times = @()
    for ($r = 0; $r -le $Runs; $r++) {
      $m = $browser.Clone(); foreach ($x in $asks[$k].Keys) { $m[$x] = $asks[$k][$x] }
      $h = Send-ToHost $m
      if ($r -gt 0) { $times += $h.ms }
      if ($k -match "look-up" -and $h.reply -match '"token":"([^"]+)"') {
        $p = $browser.Clone(); $p.videoPoll = @{ token = $Matches[1] }
        $null = Send-ToHost $p
      }
    }
    Add-Result ($k + $what) @() $times @()
  }
}

try {
  New-Item -ItemType Directory -Force $work | Out-Null
  $port = Get-Random -Minimum 18200 -Maximum 18900
  $srv = Start-Process -PassThru -WindowStyle Hidden (Join-Path $bin "labserver.exe") -ArgumentList @("--bind", "127.0.0.1:$port")
  $env:MDM_OFFSCREEN = "1"
  $env:MDM_INSTANT = "1"
  # Direct3D as chosen, not watched: on a computer busy with builds its first frame can take
  # past the watch's time, and DDM starting again with OpenGL would leave the run's process.
  $env:MDM_RENDERER = "direct3d"
  if ($Items) { $env:MDM_SYNTHETIC_LIST = "$Items" } else { Remove-Item Env:MDM_SYNTHETIC_LIST -ErrorAction SilentlyContinue }
  $data = Join-Path $work "data"
  $log = Join-Path $data "logs\ddm.log"

  if (Wanted "start") {
    # The process started to its first frame (the app's line), and to its window on the screen.
    New-Data $data | Out-Null
    $first = @(); $shown = @(); $own = @()
    for ($r = 0; $r -le $Runs; $r++) {
      $t0 = [DateTime]::UtcNow.Ticks
      $script:app = Start-App $data -NoWait
      $at = 0
      [IN]::WaitTitled([uint32]$script:app.Id, "Dannex Download Manager", 60000, [ref]$at) | Out-Null
      $line = $null
      for ($i = 0; $i -lt 100 -and -not $line; $i++) {
        $line = @(Get-Lines $log $t0 'first frame drawn, (\d+) ms after start')[0]
        if (-not $line) { Start-Sleep -Milliseconds 50 }
      }
      if ($r -gt 0) {
        $first += $(if ($line -and $line[1] -match 'drawn, (\d+) ms') { [double]$Matches[1] } else { -1 })
        $shown += $(if ($at) { & $ms $t0 $at } else { -1 })
        # DDM's own share (the rest is the graphics driver's start and the system's).
        $own += $(if ($line -and $line[1] -match "DDM's own work (\d+) ms") { [double]$Matches[1] } else { -1 })
      }
      Start-Sleep 2
      Stop-App $data
    }
    $rows = $(if ($Items) { " ($Items rows)" } else { "" })
    Add-Result ("start to first frame" + $rows) $first $shown @()
    if (($own | Where-Object { $_ -ge 0 }).Count) { Add-Result ("start: DDM's own work in it" + $rows) $own @() @() }
  }

  if ((Wanted "windows") -or (Wanted "addurl") -or (Wanted "cmdline") -or (Wanted "host")) {
    New-Data $data | Out-Null
    $script:app = Start-App $data
    $id = [uint32]$script:app.Id
    # A download in the list, for the windows of one (Properties, Checksum) and the host's
    # questions about a list.
    Send-App $data @{ url = "http://127.0.0.1:$port/gen/1M/first.bin"; later = $true; silent = $true } | Out-Null
    Start-Sleep 1

    if (Wanted "windows") {
      $windows = @(
        "options", "options:types", "options:saveto", "options:downloads", "options:connection",
        "options:proxy", "options:logins", "options:accounts", "options:sounds", "options:regional",
        "options:archives", "options:remote", "addurl", "scheduler", "scheduler:files", "properties",
        "speedlimit", "statistics", "about", "find", "columns", "batch", "rss", "subscriptions",
        "torrent-settings", "video-page", "theme-picker", "language", "shortcuts", "move-rename",
        "gallery", "checksum", "grabber-many:5000", "site-grabber", "metalink", "extension",
        "post", "post:looking"
      )
      foreach ($w in $windows) {
        $appMs = @(); $extMs = @(); $passMs = @(); $title = ""
        for ($r = 0; $r -le $Runs; $r++) {
          $known = New-Object 'System.Collections.Generic.HashSet[IntPtr]'
          foreach ($h in [IN]::Visible($id)) { [void]$known.Add($h) }
          $t0 = [DateTime]::UtcNow.Ticks
          Send-App $data @{ show = $w } | Out-Null
          $at = 0
          $h = [IN]::WaitNew($id, $known, 10000, [ref]$at)
          if ($h -eq [IntPtr]::Zero) { Write-Host "  $w : no window"; break }
          $title = [IN]::Title($h)
          $inApp = Get-Instant $log $t0 ('window "' + [regex]::Escape($title) + '" shown')
          if ($r -gt 0) { $appMs += $inApp[0]; $extMs += (& $ms $t0 $at); $passMs += $inApp[1] }
          [IN]::Close($h); [IN]::WaitGone($h, $id, 3000) | Out-Null
          Close-Others $id
        }
        Add-Result "window: $w ($title)" $appMs $extMs $passMs
      }
    }

    if (Wanted "addurl") {
      # Add URL → OK (Enter) → Download File Info; Start Download (Enter) → its row.
      $okMs = @(); $okExt = @(); $okPass = @(); $rowMs = @(); $rowPass = @()
      for ($r = 0; $r -le $Runs; $r++) {
        $known = New-Object 'System.Collections.Generic.HashSet[IntPtr]'
        foreach ($h in [IN]::Visible($id)) { [void]$known.Add($h) }
        Send-App $data @{ show = "addurl:http://127.0.0.1:$port/gen/64M/addurl-$r.bin?rate=4M&seed=$r" } | Out-Null
        $at = 0
        $add = [IN]::WaitNew($id, $known, 10000, [ref]$at)
        if ($add -eq [IntPtr]::Zero) { throw "no Add URL" }
        [void]$known.Add($add)
        Start-Sleep -Milliseconds 400
        $t0 = [DateTime]::UtcNow.Ticks
        [IN]::Key($add, 0x0D)
        $fi = [IN]::WaitNew($id, $known, 10000, [ref]$at)
        if ($fi -eq [IntPtr]::Zero) { throw "no Download File Info" }
        $inApp = Get-Instant $log $t0 'window "Download File Info" shown'
        if ($r -gt 0) { $okMs += $inApp[0]; $okExt += (& $ms $t0 $at); $okPass += $inApp[1] }
        Start-Sleep -Milliseconds 600
        $t1 = [DateTime]::UtcNow.Ticks
        [IN]::Key($fi, 0x0D)
        $row = Get-Instant $log $t1 'its row drawn'
        if ($r -gt 0) { $rowMs += $row[0]; $rowPass += $row[1] }
        Start-Sleep -Milliseconds 500
        Close-Others $id
      }
      Add-Result "Add URL: OK to Download File Info" $okMs $okExt $okPass
      Add-Result "Download File Info: Start Download to its row" $rowMs @() $rowPass
    }

    if (Wanted "cmdline") {
      # dannexdownloadmanager.exe /d <url> while DDM runs: the launch hands it over.
      $appMs = @(); $extMs = @(); $passMs = @()
      for ($r = 0; $r -le $Runs; $r++) {
        $t0 = [DateTime]::UtcNow.Ticks
        Start-Process $exe -ArgumentList @("/d", "http://127.0.0.1:$port/gen/64M/cmd-$r.bin?rate=4M&seed=$r") | Out-Null
        $at = 0
        $fi = [IN]::WaitTitled($id, "Download File Info", 15000, [ref]$at)
        if ($fi -eq [IntPtr]::Zero) { throw "no Download File Info" }
        $inApp = Get-Instant $log $t0 'window "Download File Info" shown'
        if ($r -gt 0) { $appMs += $inApp[0]; $extMs += (& $ms $t0 $at); $passMs += $inApp[1] }
        [IN]::Close($fi); [IN]::WaitGone($fi, $id, 3000) | Out-Null
        Close-Others $id
      }
      Add-Result "/d <url> to Download File Info (app: from its channel; screen: from the launch)" $appMs $extMs $passMs
    }

    if (Wanted "host") { Measure-Host "" }
    Stop-App $data
  }

  if (Wanted "library") {
    # The Library with -Library finished videos and songs (files of their own, a few bytes each).
    $downloads = New-Data $data
    $media = Join-Path $downloads "Video"
    New-Item -ItemType Directory -Force $media | Out-Null
    # (Not $items: that is -Items, an int, PowerShell's names being one whatever their case.)
    $media_rows = New-Object System.Collections.ArrayList
    $stamp = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    for ($k = 1; $k -le $Library; $k++) {
      $ext = if ($k % 4 -eq 0) { "mp3" } else { "mp4" }
      $name = if ($ext -eq "mp3") { "Artist $($k % 97) - Track $k.mp3" } else { "Show $($k % 211) S0$($k % 7 + 1)E$('{0:d2}' -f ($k % 24 + 1)) Episode $k.mp4" }
      $file = Join-Path $media $name
      [IO.File]::WriteAllBytes($file, [byte[]](1..64))
      [void]$media_rows.Add([ordered]@{ id = $k; url = "http://127.0.0.1:$port/gen/64/$k.$ext"; dest = $file; file_name = $name
        category = $(if ($ext -eq "mp3") { "Music" } else { "Video" }); status = "Complete"; size = 64; downloaded = 64; description = ""; last_try = $stamp })
    }
    $list = Get-Content "$data\downloads.json" -Raw | ConvertFrom-Json
    $list.items = $media_rows; $list.next_id = $Library + 1
    [IO.File]::WriteAllText("$data\downloads.json", ($list | ConvertTo-Json -Depth 8))
    Remove-Item Env:MDM_SYNTHETIC_LIST -ErrorAction SilentlyContinue
    $script:app = Start-App $data
    $id = [uint32]$script:app.Id
    $appMs = @(); $passMs = @(); $backMs = @(); $backPass = @()
    for ($r = 0; $r -le $Runs; $r++) {
      $t0 = [DateTime]::UtcNow.Ticks
      Send-App $data @{ show = "library" } | Out-Null
      $l = Get-Instant $log $t0 "the Library's tiles drawn" 30000
      # The first: the Library's look at the downloads (cold); the others: it again.
      if ($r -eq 0) { Add-Result "Library: first open ($Library files, cold)" @($l[0]) @() @($l[1]) }
      else { $appMs += $l[0]; $passMs += $l[1] }
      # Away to the search's page and back.
      Send-App $data @{ show = "search" } | Out-Null
      Start-Sleep -Milliseconds 700
    }
    Add-Result "Library: open again ($Library files)" $appMs @() $passMs
    # The host reads the list's file for the capture rules: with this long one too.
    if (Wanted "host") { Measure-Host " ($Library downloads in the list)" }
    Stop-App $data
    if ($Items) { $env:MDM_SYNTHETIC_LIST = "$Items" }
  }

  if ((Wanted "search") -and $Index) {
    # The search's view on a big index (copied in; the crawl stays off): a word typed, its
    # answer drawn.
    New-Data $data | Out-Null
    New-Item -ItemType Directory -Force "$data\search" | Out-Null
    Copy-Item $Index "$data\search\index.sqlite"
    $script:app = Start-App $data
    $id = [uint32]$script:app.Id
    Send-App $data @{ show = "search" } | Out-Null
    Start-Sleep 3
    # Words of the made-up index (the bench's: the most frequent, a frequent one, a rare one,
    # release tags).
    $words = @("kaka", "kami", "lobelnu", "1080p", "bluray", "velmarn")
    $appMs = @(); $passMs = @()
    for ($r = 0; $r -le $Runs; $r++) {
      # The word but its last letter, then the whole word, timed from that last letter. The
      # letters go in through the app's channel (search:type, 2.3): a window that never has the
      # keyboard (off the screens) takes no key posted to it as typing.
      $w = $words[$r % $words.Count]
      Send-App $data @{ show = "search:type:" + $w.Substring(0, $w.Length - 1) } | Out-Null
      Start-Sleep -Milliseconds 400
      $t0 = [DateTime]::UtcNow.Ticks
      Send-App $data @{ show = "search:type:$w" } | Out-Null
      $l = Get-Instant $log $t0 "the search's answer drawn" 10000
      if ($r -gt 0) { $appMs += $l[0]; $passMs += $l[1] }
      Start-Sleep -Milliseconds 500
    }
    Add-Result "search: a word typed to its results drawn" $appMs @() $passMs
    Stop-App $data
  }

  ""
  "Summary (ms; app = the app's clock from the action, screen = this script's until on the screen):"
  $results | Format-Table -AutoSize | Out-String -Width 250
} finally {
  # What was measured, kept when a phase failed.
  if ($Out) { $results | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 $Out }
  if ($script:app) { Stop-Process -Id $script:app.Id -Force -ErrorAction SilentlyContinue }
  if ($srv) { Stop-Process -Id $srv.Id -Force -ErrorAction SilentlyContinue }
  Remove-Item Env:MDM_DATA_DIR, Env:MDM_OFFSCREEN, Env:MDM_INSTANT, Env:MDM_SYNTHETIC_LIST, Env:MDM_RENDERER -ErrorAction SilentlyContinue
  Start-Sleep 1
  if (-not $Keep) { Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue }
}
