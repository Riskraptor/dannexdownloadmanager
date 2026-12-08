# The checks your work needs, and only those: what changed since origin/main (committed, staged,
# unstaged and new files; tools/dev/changes.py decides, as for CI) picks them.
#   - Rust: format, the English catalog, clippy and the tests of the crates changed and every
#     crate depending on them (all of them when a shared file changed: Cargo.lock, i18n/...);
#     cargo-nextest runs the tests when installed (`cargo install cargo-nextest --locked`), else
#     cargo test. Unix or macOS code changed: tools/dev/check-cross.ps1 too, when Zig is there.
#   - the browser extension: node tools/extension/test.mjs;
#   - the phone app: gradlew testDebugUnitTest; its tunnel: cargo test in android/tunnel;
#   - the website: an English build (MDM_SITE_PREVIEW=1); the help pictures: make.py check.
#   - always: no code file over 1,000 lines.
#
#   tools\dev\check.ps1 [-Base origin/main] [-All] [-Cross] [-Plan]
#     -All    everything CI checks on this system, the whole workspace
#     -Cross  check-cross.ps1 (Linux and macOS clippy) whatever changed
#     -Plan   say what would run, run nothing
param([string]$Base = "origin/main", [switch]$All, [switch]$Cross, [switch]$Plan)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location $root

# Fast builds, as CI's (and the same artifacts every run, so nothing rebuilds for a setting):
# no debug info, Rust's own linker. Set them yourself to choose otherwise.
foreach ($v in @{
    CARGO_PROFILE_DEV_DEBUG = "0"; CARGO_PROFILE_TEST_DEBUG = "0"
    CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = "rust-lld.exe"
  }.GetEnumerator()) {
  if (-not (Test-Path "Env:$($v.Key)")) { Set-Item "Env:$($v.Key)" $v.Value }
}

$what = if ($All) {
  [pscustomobject]@{ rust = $true; extension = $true; android = $true; tunnel = $true
    website = $true; pictures = $true; crates = @("all"); files = @() }
} else {
  python tools/dev/changes.py --base $Base --json | ConvertFrom-Json
}
if ($LASTEXITCODE) { throw "tools/dev/changes.py failed" }
$crates = @($what.crates)
# Always a list: a single "--workspace" left as a string would be splatted letter by letter.
$pkgs = @(if ($crates -contains "all") { "--workspace" } else { $crates | ForEach-Object { "-p", $_ } })
$unixy = @($what.files | Where-Object { $_ -match '\.rs$' -and $_ -match 'unix|macos|linux' })
$runCross = $Cross -or ($what.rust -and $unixy.Count -gt 0)
$nextest = [bool](Get-Command cargo-nextest -ErrorAction SilentlyContinue)

$steps = [System.Collections.Generic.List[object]]::new()
function Add-Step([string]$Name, [scriptblock]$Run) { $steps.Add([pscustomobject]@{ Name = $Name; Run = $Run }) }

Add-Step "no code file over 1,000 lines" { python tools/dev/file_sizes.py }
if ($what.rust -and $crates.Count) {
  Add-Step "cargo fmt" { cargo fmt --all --check }
  Add-Step "English catalog matches the code" { python tools/i18n/extract.py --check }
  Add-Step "clippy ($($crates -join ', '))" { cargo clippy @pkgs --all-targets -- -D warnings }
  if ($nextest) {
    Add-Step "tests, nextest ($($crates -join ', '))" { cargo nextest run @pkgs }
    Add-Step "doc tests" { cargo test @pkgs --doc }
  } else {
    Add-Step "tests ($($crates -join ', '))" { cargo test @pkgs }
  }
}
if ($runCross) {
  $zig = $env:ZIG -or (Get-ChildItem "$env:USERPROFILE\.mdm-dev\zig-*\zig.exe" -ErrorAction SilentlyContinue)
  # In a process of its own: it sets the C compilers for its targets in its environment.
  if ($zig) { Add-Step "Linux and macOS clippy (check-cross.ps1)" { pwsh -NoProfile -File "$PSScriptRoot\check-cross.ps1" } }
  else { Write-Warning "Unix or macOS code changed, but Zig isn't installed: check-cross.ps1 skipped (CI lints them)." }
}
if ($what.extension) { Add-Step "browser extension" { node tools/extension/test.mjs } }
if ($what.android) {
  Add-Step "phone app (gradlew testDebugUnitTest)" {
    Push-Location android
    try { & .\gradlew.bat testDebugUnitTest } finally { Pop-Location }
  }
}
if ($what.tunnel) {
  Add-Step "phone tunnel (cargo test)" {
    Push-Location android\tunnel
    try { cargo test } finally { Pop-Location }
  }
}
if ($what.website) {
  Add-Step "website, English pages (MDM_SITE_PREVIEW=1)" {
    $env:MDM_SITE_PREVIEW = "1"
    try { python tools/website/build.py } finally { Remove-Item Env:MDM_SITE_PREVIEW }
  }
}
if ($what.pictures) { Add-Step "help pictures (make.py check)" { python tools/shots/make.py check } }

if ($what.files.Count) { "Changed since ${Base}: $($what.files.Count) files" }
$steps | ForEach-Object { "  - $($_.Name)" }
if ($Plan) { return }

# cargo, gradle and node report on stderr: not errors (their exit codes are).
$ErrorActionPreference = "Continue"
$failed = @()
$clock = [Diagnostics.Stopwatch]::StartNew()
foreach ($s in $steps) {
  "== $($s.Name)"
  $t = [Diagnostics.Stopwatch]::StartNew()
  $global:LASTEXITCODE = 0
  try { & $s.Run; $ok = $LASTEXITCODE -eq 0 } catch { Write-Warning "$_"; $ok = $false }
  "   $(if ($ok) { 'ok' } else { 'FAILED' }) in $([int]$t.Elapsed.TotalSeconds) s"
  if (-not $ok) { $failed += $s.Name }
}
""
if ($failed) {
  "Failed: $($failed -join '; ') ($([int]$clock.Elapsed.TotalSeconds) s)"
  exit 1
}
"All $($steps.Count) checks passed in $([int]$clock.Elapsed.TotalSeconds) s."
