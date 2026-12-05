# Hands downloads to Internet Download Manager by its documented command line
# (`IDMan.exe /d URL /p DIR /f NAME /n`) from the desktop's own session, for tools/bench/others.py.
#
# A program started from an agent's or a service's shell may not reach the desktop IDM runs on
# (IDMan.exe then hands nothing over), and opening a .cmd through explorer.exe for each download
# took 5 to 45 s on a busy machine. So this runs once, started through explorer.exe (others.py
# does it), and then starts IDMan.exe itself, one at a time, for every request file that appears
# in -Dir: one line per download, "URL<TAB>FOLDER<TAB>NAME". A request file is deleted once its
# commands are started. It stops when the file "stop" appears in -Dir, or after an hour without
# requests. (A trial copy's reminder to register holds every address handed over until it is
# answered: others.py answers it.)
param([Parameter(Mandatory)][string]$Dir)
$idm = Join-Path ${env:ProgramFiles(x86)} "Internet Download Manager\IDMan.exe"
New-Item -ItemType Directory -Force $Dir | Out-Null
Set-Content (Join-Path $Dir "ready") $PID
$idle = [Diagnostics.Stopwatch]::StartNew()
while ($idle.Elapsed.TotalHours -lt 1) {
    if (Test-Path (Join-Path $Dir "stop")) { break }
    foreach ($f in Get-ChildItem $Dir -Filter *.req -ErrorAction SilentlyContinue) {
        foreach ($line in Get-Content $f.FullName) {
            $url, $folder, $name = $line -split "`t"
            if ($url) {
                $p = Start-Process -FilePath $idm -PassThru -ArgumentList "/d", "`"$url`"", "/p", "`"$folder`"", "/f", "`"$name`"", "/n"
                Add-Content (Join-Path $Dir "launcher.log") "$(Get-Date -Format o) started $($p.Id) for $name"
                # One at a time: IDMan.exe started again before the last one handed its address
                # over lost it (12 of 16 files given at once never reached IDM, 2026-12-05).
                $p.WaitForExit(20000) | Out-Null
            }
        }
        Remove-Item $f.FullName
        $idle.Restart()
    }
    Start-Sleep -Milliseconds 10
}
Remove-Item (Join-Path $Dir "ready") -ErrorAction SilentlyContinue
