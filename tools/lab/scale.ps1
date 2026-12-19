# How DDM holds up with a long list: the time from its start to its main window, its memory, and
# the processor time it takes while nothing happens, for lists of several lengths. Each run is an
# instance of its own (MDM_DATA_DIR, a made-up list of finished and stopped downloads, nothing
# reaching out), on a Windows desktop of its own: nothing shows on the person's, nothing takes
# their focus.
#
#   tools\lab\scale.ps1 -Exe target\release\dannexdownloadmanager.exe [-Items 0,1000,10000]
#       [-Runs 3] [-Idle 30] [-Renderer d3d] [-Hidden] [-Work <folder, emptied>]
#
# -Hidden: started in the notification area (/startup), as with Windows. The numbers are the runs'
# medians. Measure on a computer with nothing else to do.
param(
  [Parameter(Mandatory)][string]$Exe,
  [int[]]$Items = @(0, 1000, 10000),
  [int]$Runs = 3,
  [int]$Idle = 30,
  [string]$Renderer = "d3d",
  [switch]$Hidden,
  [string]$Work = "$env:TEMP\ddm-scale",
  [switch]$OnDesktop
)
$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path

if (-not $OnDesktop) {
  Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class OwnDesktop {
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
  public static void Run(string desktop, string line) {
    IntPtr d = CreateDesktopW(desktop, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
    if (d == IntPtr.Zero) throw new Exception("CreateDesktop failed: " + Marshal.GetLastWin32Error());
    try {
      var si = new SI(); si.cb = Marshal.SizeOf(si); si.desktop = desktop; PI pi;
      // CREATE_NO_WINDOW.
      if (!CreateProcessW(null, new StringBuilder(line), IntPtr.Zero, IntPtr.Zero, false, 0x08000000,
          IntPtr.Zero, null, ref si, out pi))
        throw new Exception("CreateProcess failed: " + Marshal.GetLastWin32Error());
      WaitForSingleObject(pi.process, 0xFFFFFFFF);
    } finally { CloseDesktop(d); }
  }
}
"@
  New-Item -ItemType Directory -Force $Work | Out-Null
  $out = "$Work.out.txt"
  $line = "pwsh -NoProfile -ExecutionPolicy Bypass -Command `"& '$PSCommandPath' -OnDesktop -Exe '$Exe' " +
    "-Items $($Items -join ',') -Runs $Runs -Idle $Idle -Renderer $Renderer -Work '$Work'$(if ($Hidden) { ' -Hidden' }) *> '$out'`""
  [OwnDesktop]::Run("ddm-scale-$PID", $line)
  Get-Content $out
  Remove-Item $out
  return
}

Add-Type @"
using System; using System.Text; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading;
public static class SC {
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(P f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint ms, out IntPtr r);
  static IntPtr Main(uint pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid && IsWindowVisible(h)) { var sb = new StringBuilder(256); GetWindowText(h, sb, 256);
        if (sb.ToString().StartsWith("Dannex Download Manager") && !sb.ToString().EndsWith("drop target")) { found = h; return false; } }
      return true; }, IntPtr.Zero);
    return found;
  }
  // Milliseconds from the process's start until its main window shows and answers; -1: never.
  public static double Ready(Process p, int wait) {
    var until = DateTime.UtcNow.AddMilliseconds(wait);
    while (DateTime.UtcNow < until && !p.HasExited) {
      var h = Main((uint)p.Id); IntPtr r;
      if (h != IntPtr.Zero && SendMessageTimeoutW(h, 0, IntPtr.Zero, IntPtr.Zero, 2, 10000, out r) != IntPtr.Zero)
        return (DateTime.Now - p.StartTime).TotalMilliseconds;
      Thread.Sleep(2);
    }
    return -1;
  }
}
"@
function Median($n) { $s = @($n | Sort-Object); $s[[int][math]::Floor($s.Count / 2)] }

$env:MDM_OFFSCREEN = "1"
$env:MDM_RENDERER = $Renderer
$rows = foreach ($n in $Items) {
  $ready = @(); $mem = @(); $cpu = @()
  for ($run = 0; $run -lt $Runs; $run++) {
    $data = Join-Path $Work "data"
    if (Test-Path $data) { Remove-Item $data -Recurse -Force }
    New-Item -ItemType Directory -Force $data | Out-Null
    $env:MDM_DATA_DIR = $data
    $w = [IO.StreamWriter]::new("$data\downloads.json", $false, [Text.UTF8Encoding]::new($false))
    $w.Write("{`"next_id`":$($n + 1),`"version`":2,`"items`":[")
    $kinds = @("mp4", "Video"), @("zip", "Compressed"), @("pdf", "Documents"), @("mp3", "Music"), @("exe", "Programs")
    for ($i = 1; $i -le $n; $i++) {
      $ext, $cat = $kinds[$i % 5]
      $name = "file-{0:d5} of a long list.{1}" -f $i, $ext
      $done = $i % 10 -ne 0
      $at = 1780000000 + $i * 60
      $w.Write($(if ($i -gt 1) { "," } else { "" }) +
        "{`"id`":$i,`"url`":`"https://files.example/$i/$ext`",`"file_name`":`"$name`",`"dest`":" +
        (ConvertTo-Json (Join-Path $data "files\$name")) + ",`"size`":$(1000000 + $i),`"downloaded`":$(if ($done) { 1000000 + $i } else { 1000 })," +
        "`"status`":`"$(if ($done) { 'Complete' } else { 'Stopped' })`",`"category`":`"$cat`",`"description`":`"`",`"last_try`":null," +
        "`"error`":null,`"resumable`":null,`"log`":[[$at,`"Added`"]]}")
    }
    $w.Write('],"settings":{"language":"en","language_asked":true,"helpers_asked":true,"extension_never_ask":true,' +
      '"phone_card_shown":true,"update_check":false,"torrent_incoming":false,"torrent_upnp":false,"torrent_dht":false,' +
      '"torrent_lsd":false,"clipboard_autostart":false}}')
    $w.Dispose()
    # What DDM gets by itself when it is missing counts as there (a program the person chose), so
    # its download isn't measured.
    New-Item -ItemType Directory -Force "$data\tools\mpv" | Out-Null
    Set-Content "$data\tools\mpv\wanted" "off"
    $there = @{ version = "given"; exe = "$env:SystemRoot\System32\where.exe" }
    @{ "yt-dlp" = $there; ffmpeg = $there } | ConvertTo-Json | Set-Content "$data\tools\programs.json"
    $p = if ($Hidden) { Start-Process -PassThru $Exe "/startup" } else { Start-Process -PassThru $Exe }
    try {
      if ($Hidden) { Start-Sleep 5 } else { $ready += [SC]::Ready($p, 120000) }
      Start-Sleep 15
      $p.Refresh(); $before = $p.TotalProcessorTime
      Start-Sleep $Idle
      $p.Refresh()
      if ($p.HasExited) { throw "DDM ended (code $($p.ExitCode))" }
      $cpu += ($p.TotalProcessorTime - $before).TotalMilliseconds / ($Idle * 10)
      $mem += $p.PrivateMemorySize64 / 1MB
    } finally {
      & $Exe /exit | Out-Null
      if (-not $p.WaitForExit(20000)) { Stop-Process -Id $p.Id -Force }
    }
  }
  [pscustomobject]@{
    Downloads = $n
    "Window (ms)" = $(if ($ready.Count) { [int](Median $ready) } else { "-" })
    "Memory (MB)" = [int](Median $mem)
    "Idle CPU (% of a core)" = [math]::Round((Median $cpu), 2)
  }
}
$rows | Format-Table -AutoSize | Out-String -Width 120
Remove-Item (Join-Path $Work "data") -Recurse -Force
