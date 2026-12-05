"""DDM against other downloaders, black-box from outside: the lab server's scenarios and real servers.

    python tools/bench/others.py detect
    python tools/bench/others.py lab [--runs N] [--only fast-1g,...] [--clients ddm,curl,aria2c] [--out DIR]
    python tools/bench/others.py internet [--seconds 15] [--url URL ...] [--clients ...] [--out DIR]
    python tools/bench/others.py report DIR

Each client is driven the way a person would script it, never from inside:
  ddm      DDM's command line: `dannexdownloadmanager --cli --json get URL -o FILE -c 8` (its own
           data folder, MDM_DATA_DIR, so the user's copy is untouched); `ddm-16`: 16 connections;
           `ddm-before`: another build of DDM (--ddm-before), to time a change against the build
           before it on the same runs.
  curl     one connection: `curl -sS -o FILE URL`.
  aria2c   aria2's own RPC (aria2c --enable-rpc, a private instance on 127.0.0.1): addUri with
           split=16, max-connection-per-server=16, min-split-size=1M (aria2's default 20M would
           cap a 100 MiB file at 5 connections); `aria2c-8`: 8 of each.
  motrix   Motrix is aria2 inside: the same RPC on the port and secret its settings show
           (--motrix-rpc, --motrix-secret). Only when it is running and answers; never started or
           installed by this script.
  fdm      Free Download Manager has no documented command line or API that starts a download
           into a given folder and says when it is done, so it can't be timed from outside: it is
           detected and skipped, with the note in the report.
  idm      Internet Download Manager (Windows), the copy installed and running in the tray: its
           documented command line `IDMan.exe /d URL /p DIR /f NAME /n`, started one at a time by
           tools/bench/idm-launcher.ps1, itself started once through `explorer.exe` (a program
           started from a service's or an agent's shell may not reach the desktop IDM runs on;
           --idm-launch direct runs IDMan.exe directly). Done when the file has its full size and
           IDM has let go of it; its "Download complete" boxes and its error boxes about these
           files are closed from outside, and a trial copy's reminder to register, which holds
           every download handed over, is answered No. Its files go to C:'s temp folder
           (`ddm-bench-dl`), and every name starts with `ddm-bench-`: IDM keeps them in its list,
           from where they can be deleted. Never started, set up or changed by this script.
           What IDM does on the wire: docs/bench/idm-behaviour.md.
Download managers that aren't installed are skipped with a note, never installed.

`lab`: every scenario of bench.py on the lab server (one server, faults per URL), clients in a
rotating order per run, one warm-up run per client and scenario discarded. A run's time is end to
end (the command issued -> the file complete: the process's exit, or aria2's status `complete`),
checked against the expected size; the lab server's log gives each run's phases (startup:
command -> first request; transfer: first request -> last byte sent; finish: last byte -> done),
connections (distinct TCP ports), requests and bytes sent over the file size.

`internet`: each client downloads each real address for at most --seconds, then is stopped; the
result is the bytes it had after 2 s, 5 s and at the end, and its average speed. Clients take
turns per address, so a line that changes speed over minutes hits them alike. Keep it short: these
are other people's servers.

Raw results go to DIR/runs.json (lab) or DIR/internet.json, the machine to DIR/environment.json;
`report` writes DIR/REPORT.md. A run published in docs/bench/ keeps its JSON files there, and its
report is folded into the dated speed write-up (docs/bench/speed-<date>.md, an appendix of it, as
docs/bench/others-2026-11-27/'s are) rather than committed as a REPORT.md of its own.
"""

import argparse
import datetime as dt
import json
import os
import platform
import shutil
import subprocess
import sys
import threading
import time
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).parent))

PORT = 8098
EXE = ".exe" if os.name == "nt" else ""

# The lab scenarios: bench.py's (IDM vs DDM), plus those only a command-line client can run in
# reasonable time.  id, title, size, faults, runs, timeout s
EXTRA_SCENARIOS = [
    ("stall-32m", "32 MiB, every 3rd response goes silent after 1 MiB, 4 MB/s", "32M",
     "rate=4M&stall_every=3&stall_after=1M", 5, 300),
    ("highlat-50m", "50 MiB, 300 ms latency, 1 MB/s per connection", "50M",
     "rate=1M&latency_ms=300", 5, 300),
    ("slowanswer-1m", "1.3 MiB, every answer 1.3 s late (a CDN slow to answer), 4 MB/s", "1300K",
     "rate=4M&latency_ms=1300", 5, 120),
    # From the black-box study of IDM (docs/bench/idm-behaviour.md).
    ("slowanswer-20m", "20 MiB, every answer 1.3 s late, 4 MB/s per connection", "20M",
     "rate=4M&latency_ms=1300", 5, 120),
    ("lat300-8m", "8 MiB, 300 ms latency, fast link", "8M", "latency_ms=300", 5, 60),
    ("flaky-50m", "50 MiB, every 3rd request answered 503, 4 MB/s per connection", "50M",
     "rate=4M&fail_every=3", 5, 120),
    ("busy-32m", "32 MiB, the first 3 requests answered 503 (busy at the start), 4 MB/s", "32M",
     "rate=4M&fail_first=3", 5, 120),
    ("cdn-64m", "64 MiB behind a redirect to a signed link that lives 3 s, 2 MB/s per connection",
     "64M", "rate=2M", 5, 120),
    ("crawl-64m", "64 MiB, 1 MB/s per connection, every 2nd connection crawls at 64 KB/s", "64M",
     "rate=1M&slow_every=2&slow_rate=64K", 5, 300),
    ("small-16x256k", "16 files of 256 KiB at once, fast local link", "256K", "", 5, 60),
]

# Behaviour only (the black-box study): run when --only names them, never by default.
STUDY_SCENARIOS = [
    ("norange-32m", "32 MiB from a server without ranges, 4 MB/s", "32M", "rate=4M&no_range=1", 1, 60),
    ("forbidden-1m", "1 MiB whose every request is answered 403", "1M", "refuse=403", 1, 20),
]

# Scenarios whose address isn't the file's own: a redirect to it (`/redirect`), signed to expire
# (`ttl_ms`), as CDNs hand out download links. The address the client is given -> what it asks.
REDIRECTED = {"cdn-64m": "ttl_ms=3000"}

# Scenarios that are several files at once: how many.
BATCH = {"small-16x256k": 16}

# Real servers, for `internet` (big files; each client stops after --seconds). Tele2's
# speedtest.tele2.net is left out: unreachable from some networks (2026-11-27: its TCP connections
# timed out on the measuring line), which says nothing about the downloaders.
# Cloudflare's speed test answers 403 above 100 MB a request and serves no ranges (one connection
# for everyone), so it is asked for 25 MB. proof.ovh.net answers 429 beyond a few connections from
# one address and stops answering it for minutes after a burst: keep it last, run it once.
INTERNET_URLS = [
    "https://dl.google.com/chrome/install/googlechromestandaloneenterprise64.msi",
    "https://github.com/git-for-windows/git/releases/download/v2.47.1.windows.1/Git-2.47.1-64-bit.exe",
    "https://fsn1-speed.hetzner.com/100MB.bin",
    "https://ash-speed.hetzner.com/100MB.bin",
    "https://speed.cloudflare.com/__down?bytes=25000000",
    "https://proof.ovh.net/files/100Mb.dat",
]

# Runs that can't say anything: (scenario, client) -> why, in the report.
SKIP = {
    ("stall-32m", "curl"): "curl has one connection and no stall recovery of its own: a response "
                           "that goes silent hangs it until it is killed",
}


def scenarios():
    from bench import SCENARIOS  # noqa: PLC0415 (bench.py is Windows-only: imported when needed)
    return SCENARIOS + EXTRA_SCENARIOS


def scenarios_portable():
    """bench.py's scenarios without importing it (it loads Win32 at import)."""
    if os.name == "nt":
        return scenarios()
    import ast
    tree = ast.parse((Path(__file__).parent / "bench.py").read_text(encoding="utf-8"))
    for node in tree.body:
        if isinstance(node, ast.Assign) and getattr(node.targets[0], "id", "") == "SCENARIOS":
            return ast.literal_eval(node.value) + EXTRA_SCENARIOS
    return EXTRA_SCENARIOS


def size_bytes(s):
    n, u = s[:-1], s[-1].upper()
    return int(float(n) * {"K": 2**10, "M": 2**20, "G": 2**30}[u])


# ---- the process: CPU time and peak memory ----------------------------------------------------
if os.name == "nt":
    import ctypes
    import ctypes.wintypes as wt

    _k32 = ctypes.windll.kernel32
    _k32.OpenProcess.restype = wt.HANDLE

    class _PMC(ctypes.Structure):
        _fields_ = [("cb", wt.DWORD), ("PageFaultCount", wt.DWORD), ("PeakWorkingSetSize", ctypes.c_size_t),
                    ("WorkingSetSize", ctypes.c_size_t), ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
                    ("QuotaPagedPoolUsage", ctypes.c_size_t), ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
                    ("QuotaNonPagedPoolUsage", ctypes.c_size_t), ("PagefileUsage", ctypes.c_size_t),
                    ("PeakPagefileUsage", ctypes.c_size_t)]

    def process_usage(pid):
        """(CPU seconds, peak working set MB) of a process, read while its handle is open."""
        h = _k32.OpenProcess(0x1000 | 0x0010, False, pid)
        if not h:
            return None
        return h

    def read_usage(h):
        c, e, k, u = wt.FILETIME(), wt.FILETIME(), wt.FILETIME(), wt.FILETIME()
        _k32.GetProcessTimes(h, ctypes.byref(c), ctypes.byref(e), ctypes.byref(k), ctypes.byref(u))
        t = lambda f: (f.dwHighDateTime << 32 | f.dwLowDateTime) / 1e7  # noqa: E731
        m = _PMC()
        m.cb = ctypes.sizeof(_PMC)
        ctypes.windll.psapi.GetProcessMemoryInfo(h, ctypes.byref(m), m.cb)
        return t(k) + t(u), m.PeakWorkingSetSize / 2**20
    _u32 = ctypes.windll.user32
    _WNDENUMPROC = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    _u32.GetWindowTextW.argtypes = [wt.HWND, wt.LPWSTR, ctypes.c_int]
    _u32.GetWindowThreadProcessId.argtypes = [wt.HWND, ctypes.POINTER(wt.DWORD)]
    _u32.PostMessageW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]
    _k32.CreateFileW.restype = wt.HANDLE
    _k32.CreateFileW.argtypes = [wt.LPCWSTR, wt.DWORD, wt.DWORD, ctypes.c_void_p, wt.DWORD, wt.DWORD,
                                 wt.HANDLE]

    def released(path):
        """Whether no program holds `path` open any more (it opens with no sharing at all)."""
        h = _k32.CreateFileW(str(path), 0x80000000, 0, None, 3, 0, None)  # GENERIC_READ, OPEN_EXISTING
        if h in (None, wt.HANDLE(-1).value):
            return False
        _k32.CloseHandle(h)
        return True

    def windows_of(pid):
        out = []

        def cb(hwnd, _):
            if _u32.IsWindowVisible(hwnd):
                p = wt.DWORD()
                _u32.GetWindowThreadProcessId(hwnd, ctypes.byref(p))
                if p.value == pid:
                    buf = ctypes.create_unicode_buffer(256)
                    _u32.GetWindowTextW(hwnd, buf, 256)
                    out.append((hwnd, buf.value))
            return True

        _u32.EnumWindows(_WNDENUMPROC(cb), 0)
        return out

    def trial_reminder(hwnd):
        """Whether the dialog `hwnd` is IDM's reminder that the trial ends ("days left")."""
        texts = []

        def cb(child, _):
            buf = ctypes.create_unicode_buffer(512)
            _u32.GetWindowTextW(child, buf, 512)
            texts.append(buf.value)
            return True

        _u32.EnumChildWindows(hwnd, _WNDENUMPROC(cb), 0)
        return any("days left" in t and "register" in t for t in texts)

    class IdmTidy(threading.Thread):
        """Closes IDM's "Download complete" boxes (WM_CLOSE, as its title bar's X) while the runs
        last: nothing the timing depends on, only the owner's screen. Its titles, as seen.
        A trial copy's reminder to register ("You have N days left...", a modal box titled as
        IDM itself) holds every download handed to IDM until it is answered: it is answered No,
        as a person using the trial does (the trial goes on counting; nothing is registered)."""

        def __init__(self, pid):
            super().__init__(daemon=True)
            self.pid, self.stop, self.titles = pid, False, set()

        def run(self):
            while not self.stop:
                for hwnd, title in windows_of(self.pid):
                    self.titles.add(title)
                    if title.startswith("Download complete"):
                        _u32.PostMessageW(hwnd, 0x0010, 0, 0)
                    elif title.startswith("ddm-bench-") and (ok := _u32.FindWindowExW(hwnd, 0, "Button", "OK")):
                        # Its error box about one of these downloads (a 403, a file it couldn't
                        # write): OK, as its owner would.
                        _u32.PostMessageW(hwnd, 0x0111, _u32.GetDlgCtrlID(ok), ok)
                    elif title.startswith("Internet Download Manager") and trial_reminder(hwnd):
                        no = _u32.FindWindowExW(hwnd, 0, "Button", "&No")
                        if no:
                            # WM_COMMAND with the button's id: a click, without the mouse.
                            _u32.PostMessageW(hwnd, 0x0111, _u32.GetDlgCtrlID(no), no)
                            self.titles.add("(trial reminder answered No)")
                time.sleep(0.05)
else:
    def process_usage(pid):
        return None

    def read_usage(h):
        return None, None

    def released(path):
        return True


IDM_EXE = Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / "Internet Download Manager" / "IDMan.exe"


def idm_pid():
    if os.name != "nt":
        return None
    r = subprocess.run(["tasklist", "/FI", "IMAGENAME eq IDMan.exe", "/FO", "CSV", "/NH"],
                       capture_output=True, text=True)
    pids = [int(line.split('","')[1]) for line in r.stdout.splitlines() if line.startswith('"')]
    return pids[0] if pids else None


# ---- clients -------------------------------------------------------------------------------------
def target_dir():
    return Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))


def find_ddm(given):
    for p in [given, os.environ.get("DDM_EXE"), target_dir() / "release" / f"dannexdownloadmanager{EXE}"]:
        if p and Path(p).is_file():
            return Path(p)
    return None


def find_labserver(given):
    for p in [given, target_dir() / "release" / f"labserver{EXE}"]:
        if p and Path(p).is_file():
            return Path(p)
    return None


def fdm_paths():
    if os.name != "nt":
        return [Path("/opt/freedownloadmanager/fdm"), Path("/Applications/Free Download Manager.app")]
    pf = [os.environ.get("ProgramFiles", r"C:\Program Files"), os.environ.get("ProgramFiles(x86)", "")]
    return [Path(b) / "Softdeluxe" / "Free Download Manager" / "fdm.exe" for b in pf if b] + \
           [Path(b) / "Free Download Manager" / "fdm.exe" for b in pf if b]


def motrix_paths():
    if os.name != "nt":
        return [Path("/Applications/Motrix.app"), Path("/opt/Motrix/motrix")]
    local = os.environ.get("LOCALAPPDATA", "")
    pf = os.environ.get("ProgramFiles", r"C:\Program Files")
    return [Path(local) / "Programs" / "Motrix" / "Motrix.exe", Path(pf) / "Motrix" / "Motrix.exe"]


def aria2_rpc(url, secret, method, *params, timeout=10):
    body = json.dumps({"jsonrpc": "2.0", "id": "bench", "method": method,
                       "params": ([f"token:{secret}"] if secret else []) + list(params)}).encode()
    req = urllib.request.Request(url, body, {"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        out = json.loads(r.read())
    if "error" in out:
        raise RuntimeError(out["error"])
    return out["result"]


class Aria2:
    """An aria2 JSON-RPC endpoint: a private aria2c started here, or Motrix's."""

    def __init__(self, name, url, secret, proc=None, version=None):
        self.name, self.url, self.secret, self.proc, self.version = name, url, secret, proc, version

    @classmethod
    def start_private(cls, exe, port=6899):
        secret = "ddm-bench"
        proc = subprocess.Popen([str(exe), "--enable-rpc", f"--rpc-listen-port={port}", f"--rpc-secret={secret}",
                                 "--rpc-listen-all=false", "--quiet=true", "--check-certificate=true",
                                 "--file-allocation=none", "--auto-file-renaming=false", "--allow-overwrite=true",
                                 "--max-concurrent-downloads=1", "--save-session-interval=0",
                                 "--disk-cache=16M", "--summary-interval=0"],
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        url = f"http://127.0.0.1:{port}/jsonrpc"
        for _ in range(100):
            try:
                v = aria2_rpc(url, secret, "aria2.getVersion", timeout=1)
                return cls("aria2c", url, secret, proc, v.get("version"))
            except OSError:
                time.sleep(0.05)
        proc.kill()
        raise RuntimeError("aria2c's RPC did not come up")

    def add(self, uri, dest, connections):
        opts = {"dir": str(dest.parent), "out": dest.name, "split": str(connections),
                "max-connection-per-server": str(connections), "min-split-size": "1M",
                "allow-overwrite": "true", "auto-file-renaming": "false", "file-allocation": "none"}
        return aria2_rpc(self.url, self.secret, "aria2.addUri", [uri], opts)

    def status(self, gid):
        """aria2's status of `gid`; None when it doesn't answer in time (busy writing to the disk:
        it answers from the same thread that writes)."""
        try:
            return aria2_rpc(self.url, self.secret, "aria2.tellStatus", gid,
                             ["status", "completedLength", "totalLength", "connections", "errorMessage"],
                             timeout=60)
        except TimeoutError:
            return None

    def remove(self, gid):
        for m in ("aria2.forceRemove", "aria2.removeDownloadResult"):
            try:
                aria2_rpc(self.url, self.secret, m, gid)
            except (OSError, RuntimeError):
                pass

    def stop(self):
        if self.proc:
            try:
                aria2_rpc(self.url, self.secret, "aria2.shutdown", timeout=2)
                self.proc.wait(5)
            except (OSError, RuntimeError, subprocess.TimeoutExpired):
                self.proc.kill()


class Clients:
    """What is installed, how to run it, and the notes for what isn't."""

    def __init__(self, args, wanted):
        self.notes = {}
        self.ddm = find_ddm(args.ddm)
        self.ddm_before = Path(args.ddm_before) if args.ddm_before else None
        self.curl = shutil.which(args.curl or "curl")
        self.aria2c = args.aria2c or shutil.which("aria2c")
        self.data = Path(args.out) / "ddm-data"
        self.aria2 = None
        self.motrix = None
        self.idm = None
        self.idm_launch = getattr(args, "idm_launch", "explorer")
        self.cmds = Path(args.out) / "idm-cmd"
        self.wanted = []
        for c in wanted:
            if c == "idm":
                pid = idm_pid()
                if not IDM_EXE.is_file():
                    self.notes[c] = "Internet Download Manager is not installed"
                elif not pid:
                    self.notes[c] = "Internet Download Manager is installed but not running (start it first)"
                else:
                    self.idm = pid
                    self.wanted.append(c)
            elif c == "ddm-before":
                if self.ddm_before and self.ddm_before.is_file():
                    self.wanted.append(c)
                else:
                    self.notes[c] = "no build before the change given (--ddm-before PATH)"
            elif c.startswith("ddm"):
                if self.ddm:
                    self.wanted.append(c)
                else:
                    self.notes[c] = "DDM's program isn't built (cargo build --release -p mdm-app) or given (--ddm)"
            elif c == "curl":
                (self.wanted.append(c) if self.curl else self.notes.__setitem__(c, "curl isn't on PATH"))
            elif c.startswith("aria2c"):
                if self.aria2c and Path(self.aria2c).is_file():
                    self.wanted.append(c)
                else:
                    self.notes[c] = ("aria2c isn't on PATH: download aria2's release from "
                                     "github.com/aria2/aria2/releases and give --aria2c PATH")
            elif c == "motrix":
                installed = [p for p in motrix_paths() if p.exists()]
                try:
                    v = aria2_rpc(args.motrix_rpc, args.motrix_secret, "aria2.getVersion", timeout=2)
                    self.motrix = Aria2("motrix", args.motrix_rpc, args.motrix_secret, None, v.get("version"))
                    self.wanted.append(c)
                except (OSError, RuntimeError) as e:
                    self.notes[c] = (f"Motrix {'is installed but its' if installed else 'is not installed; its'} "
                                     f"aria2 RPC at {args.motrix_rpc} did not answer ({e.__class__.__name__}). "
                                     "Start Motrix, read Settings -> Advanced -> RPC (port, secret) and give "
                                     "--motrix-rpc http://127.0.0.1:PORT/jsonrpc --motrix-secret SECRET")
            elif c == "fdm":
                installed = [p for p in fdm_paths() if p.exists()]
                self.notes[c] = (("Free Download Manager is installed (" + str(installed[0]) + ") but"
                                  if installed else "Free Download Manager is not installed, and")
                                 + " it has no documented command line or API that starts a download into a "
                                   "given folder and reports completion, so it can't be timed from outside. "
                                   "To compare by hand: add each scenario's address in FDM with the same "
                                   "folder and time it against `lab`'s server log (python tools/bench/others.py "
                                   "lab --clients ddm keeps the server's log in DIR/server.jsonl).")
            else:
                self.notes[c] = "unknown client"

    def versions(self):
        v = {}
        if self.ddm:
            head = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--short", "HEAD"],
                                  capture_output=True, text=True).stdout.strip()
            dirty = subprocess.run(["git", "-C", str(ROOT), "status", "--porcelain", "--", "crates"],
                                   capture_output=True, text=True).stdout.strip()
            v["ddm"] = f"{self.ddm} ({head}{' with uncommitted changes' if dirty else ''})"
        if "ddm-before" in self.wanted:
            v["ddm-before"] = str(self.ddm_before)
        if self.curl:
            v["curl"] = subprocess.run([self.curl, "--version"], capture_output=True, text=True).stdout.split("\n")[0]
        if self.aria2c and any(c.startswith("aria2c") for c in self.wanted):
            v["aria2c"] = subprocess.run([self.aria2c, "--version"], capture_output=True,
                                         text=True).stdout.split("\n")[0]
        if self.motrix:
            v["motrix"] = f"aria2 {self.motrix.version} (Motrix's)"
        if self.idm:
            v["idm"] = "Internet Download Manager " + subprocess.run(
                ["powershell", "-NoProfile", "-Command", f"(Get-Item '{IDM_EXE}').VersionInfo.FileVersion"],
                capture_output=True, text=True).stdout.strip() + " (as installed, its own settings)"
        return v

    def start(self):
        if any(c.startswith("aria2c") for c in self.wanted):
            self.aria2 = Aria2.start_private(self.aria2c)
        self.tidy = None
        if self.idm and os.name == "nt":
            self.tidy = IdmTidy(self.idm)
            self.tidy.start()
            if self.idm_launch == "explorer":
                self.start_launcher()

    def stop(self):
        if self.aria2:
            self.aria2.stop()
        if getattr(self, "tidy", None):
            self.tidy.stop = True
        if self.idm and self.idm_launch == "explorer":
            (self.cmds / "stop").touch()

    def idm_start(self, urls, dests):
        """Hands each address to IDM by its command line, saving it as its destination's name.
        Returns when the commands are issued (IDM works on its own)."""
        if self.idm_launch == "direct":
            for url, dest in zip(urls, dests):
                subprocess.Popen([str(IDM_EXE), "/d", url, "/p", str(dest.parent), "/f", dest.name, "/n"])
            return
        # The launcher (idm-launcher.ps1) starts IDMan.exe from the desktop's session; a request
        # file is renamed into place whole, so it never reads half of one.
        tmp = self.cmds / (dests[0].stem + ".tmp")
        tmp.write_text("".join(f"{u}\t{d.parent}\t{d.name}\n" for u, d in zip(urls, dests)), encoding="utf-8")
        tmp.replace(self.cmds / (dests[0].stem + ".req"))

    def start_launcher(self):
        """Starts idm-launcher.ps1 through explorer.exe (once; it serves every run) and waits until
        it is ready."""
        self.cmds.mkdir(parents=True, exist_ok=True)
        for f in ("stop", "ready"):
            (self.cmds / f).unlink(missing_ok=True)
        cmd = self.cmds / "launcher.cmd"
        script = Path(__file__).parent / "idm-launcher.ps1"
        cmd.write_text(f'@start "" /min powershell -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden '
                       f'-File "{script}" -Dir "{self.cmds}"\r\n', encoding="ascii")
        subprocess.Popen(["explorer.exe", str(cmd)])
        a = time.perf_counter()
        while not (self.cmds / "ready").exists():
            if time.perf_counter() - a > 120:
                raise RuntimeError("IDM's launcher did not start (tools/bench/idm-launcher.ps1)")
            time.sleep(0.1)

    def connections(self, client):
        if client.endswith("-16") or client == "aria2c":
            return 16
        if client == "curl":
            return 1
        return 8

    def endpoint(self, client):
        return self.motrix if client == "motrix" else self.aria2

    def command(self, client, url, dest):
        if client.startswith("ddm"):
            exe = self.ddm_before if client == "ddm-before" else self.ddm
            return [str(exe), "--cli", "--json", "get", url, "-o", str(dest),
                    "-c", str(self.connections(client))]
        if client == "curl":
            return [self.curl, "-sS", "--fail", "-L", "-o", str(dest), url]
        return None

    def env(self, client):
        if client.startswith("ddm"):
            self.data.mkdir(parents=True, exist_ok=True)
            return dict(os.environ, MDM_DATA_DIR=str(self.data), DDM_DATA_DIR=str(self.data))
        return None


def clean(dest):
    for p in (dest, Path(str(dest) + ".ddm.part"), Path(str(dest) + ".ddm.json"),
              Path(str(dest) + ".ddm.pieces"), Path(str(dest) + ".aria2")):
        try:
            p.unlink()
        except OSError:
            pass


def run_once(clients, client, url, dest, timeout, expected=None, stop_after=None):
    """One download. Lab: until complete (or `timeout`). Internet: stopped after `stop_after` s.
    Returns the run's record with a timeline of (seconds, bytes) where the client tells it."""
    clean(dest)
    timeline = []
    usage = (None, None)
    t0 = time.perf_counter()
    ok, err = False, None
    if client == "idm":
        return run_idm(clients, [url], [dest], timeout, expected, t0)
    if clients.endpoint(client) is not None and not client.startswith(("ddm", "curl")):
        ep = clients.endpoint(client)
        gid = ep.add(url, dest, clients.connections(client))
        conns = []
        while True:
            now = time.perf_counter() - t0
            s = ep.status(gid)
            if s is None:
                continue
            got = int(s.get("completedLength", 0))
            timeline.append((round(now, 3), got))
            conns.append(int(s.get("connections", 0)))
            if s["status"] == "complete":
                ok = True
                break
            if s["status"] in ("error", "removed"):
                err = s.get("errorMessage", s["status"])
                break
            if (stop_after and now >= stop_after) or now >= timeout:
                err = "stopped" if stop_after else "timeout"
                break
            time.sleep(0.02 if expected else 0.25)
        done = time.perf_counter()
        ep.remove(gid)
        peak_conns = max(conns) if conns else None
    else:
        cmd = clients.command(client, url, dest)
        proc = subprocess.Popen(cmd, env=clients.env(client), stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE, text=True, encoding="utf-8", errors="replace")
        h = process_usage(proc.pid)
        peak_conns = None
        if client.startswith("ddm"):
            def read():
                nonlocal peak_conns
                for line in proc.stdout:
                    try:
                        e = json.loads(line)
                    except ValueError:
                        continue
                    if e.get("event") == "progress":
                        timeline.append((round(time.perf_counter() - t0, 3), int(e.get("downloaded", 0))))
                        peak_conns = max(peak_conns or 0, int(e.get("connections", 0)))
            reader = threading.Thread(target=read, daemon=True)
            reader.start()
        limit = stop_after or timeout
        while proc.poll() is None and time.perf_counter() - t0 < limit:
            if h:
                usage = read_usage(h)
            time.sleep(0.001 if expected else 0.05)
        done = time.perf_counter()
        if h:
            usage = read_usage(h)
        if proc.poll() is None:
            proc.kill()
            err = "stopped" if stop_after else "timeout"
        else:
            ok = proc.returncode == 0
            if not ok:
                err = (proc.stderr.read() or "").strip()[-300:] or f"exit {proc.returncode}"
        proc.wait()
        if client == "curl":
            # curl says nothing while it runs: what it wrote is what it had.
            timeline.append((round(min(done - t0, stop_after or timeout), 3),
                             dest.stat().st_size if dest.exists() else 0))
    size = dest.stat().st_size if dest.exists() else None
    rec = {
        "client": client,
        "ok": ok and (expected is None or size == expected),
        "error": err,
        "e2e_ms": round((done - t0) * 1000, 2),
        "t0_ms": round(t0 * 1000, 3),
        "done_ms": round(done * 1000, 3),
        "file_bytes": size,
        "cpu_ms": round(usage[0] * 1000, 1) if usage[0] is not None else None,
        "peak_ws_mb": round(usage[1], 1) if usage[1] is not None else None,
        "peak_connections": peak_conns,
        "timeline": timeline,
    }
    return rec


def run_idm(clients, urls, dests, timeout, expected, t0=None):
    """IDM's downloads of `urls` into `dests`, started at once; done when every file has its full
    size and IDM has let go of it."""
    h = process_usage(clients.idm)
    cpu0 = read_usage(h)[0] if h else None
    t0 = t0 or time.perf_counter()
    clients.idm_start(urls, dests)
    left = list(dests)
    while left and time.perf_counter() - t0 < timeout:
        for d in list(left):
            try:
                if d.stat().st_size == expected and released(d):
                    left.remove(d)
            except OSError:
                pass
        time.sleep(0.002)
    done = time.perf_counter()
    cpu1 = read_usage(h)[0] if h else None
    ok = not left
    size = dests[0].stat().st_size if dests[0].exists() else None
    return {
        "client": "idm",
        "ok": ok,
        "error": None if ok else f"timeout ({len(left)} of {len(dests)} not complete)",
        "e2e_ms": round((done - t0) * 1000, 2),
        "t0_ms": round(t0 * 1000, 3),
        "done_ms": round(done * 1000, 3),
        "file_bytes": size,
        "cpu_ms": round((cpu1 - cpu0) * 1000, 1) if cpu0 is not None else None,
        "peak_ws_mb": None,
        "peak_connections": None,
        "timeline": [],
    }


def run_batch(clients, client, urls, dests, timeout, expected):
    """Several files at once (`BATCH`): IDM's commands issued together; DDM's command line once per
    file, the processes side by side. Done when all are complete."""
    for d in dests:
        clean(d)
    t0 = time.perf_counter()
    if client == "idm":
        return run_idm(clients, urls, dests, timeout, expected, t0)
    procs = [subprocess.Popen(clients.command(client, u, d), env=clients.env(client),
                              stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
             for u, d in zip(urls, dests)]
    while any(p.poll() is None for p in procs) and time.perf_counter() - t0 < timeout:
        time.sleep(0.001)
    done = time.perf_counter()
    for p in procs:
        if p.poll() is None:
            p.kill()
    good = all(p.returncode == 0 for p in procs) and all(
        d.exists() and d.stat().st_size == expected for d in dests)
    return {
        "client": client, "ok": good, "error": None if good else "a file failed",
        "e2e_ms": round((done - t0) * 1000, 2), "t0_ms": round(t0 * 1000, 3),
        "done_ms": round(done * 1000, 3), "file_bytes": expected if good else None,
        "cpu_ms": None, "peak_ws_mb": None, "peak_connections": None, "timeline": [],
    }


def environment(clients, extra):
    env = {
        "date": dt.datetime.now().isoformat(timespec="seconds"),
        "os": platform.platform(),
        "cpu": platform.processor(),
        "clients": clients.versions(),
        "skipped": clients.notes,
    }
    if os.name == "nt":
        env["cpu"] = subprocess.run(["powershell", "-NoProfile", "-Command", "(Get-CimInstance Win32_Processor).Name"],
                                    capture_output=True, text=True).stdout.strip()
    env.update(extra)
    return env


# ---- lab -----------------------------------------------------------------------------------------
def settle(limit=120):
    """Wait until no closed connection to the lab server lingers in TIME_WAIT (a client that
    retries a refusing server hundreds of times a second leaves thousands, and new connections
    then wait for SYN retries: whoever runs next would be timed on that backlog, bench.py)."""
    if os.name != "nt":
        return
    a = time.perf_counter()
    while time.perf_counter() - a < limit:
        r = subprocess.run(["netstat", "-an", "-p", "TCP"], capture_output=True, text=True)
        if sum(1 for line in r.stdout.splitlines() if "TIME_WAIT" in line and f":{PORT} " in line + " ") <= 20:
            return
        time.sleep(1)


def calibrate(name):
    a = time.perf_counter()
    with urllib.request.urlopen(f"http://127.0.0.1:{PORT}/gen/1/cal-{name}", timeout=5) as r:
        r.read()
    b = time.perf_counter()
    return round((a + b) / 2 * 1000, 3)


def lab(args):
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    clients = Clients(args, args.clients.split(","))
    lab_exe = find_labserver(args.labserver)
    if not lab_exe:
        sys.exit("the lab server isn't built: cargo build --release -p mdm-labserver")
    # IDM keeps its parts in its temporary folder on C: and copies the file to its folder at the
    # end: every client saves on C: then, so none pays a copy across drives.
    dest_dir = Path(args.dest) if args.dest else (
        Path(os.environ["LOCALAPPDATA"]) / "Temp" / "ddm-bench-dl" if "idm" in clients.wanted else out / "dl")
    dest_dir.mkdir(parents=True, exist_ok=True)
    log = out / "server.jsonl"
    server = subprocess.Popen([str(lab_exe), "--bind", f"127.0.0.1:{PORT}", "--log-file", str(log)],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(1)
    clients.start()
    (out / "environment.json").write_text(json.dumps(environment(clients, {
        "server": f"labserver (this repo), 127.0.0.1:{PORT}, generated content",
        "settings": "DDM and curl as installed; aria2c split/connections as named, min-split-size 1M",
    }), indent=1))
    for c, note in clients.notes.items():
        print(f"skipped {c}: {note}", flush=True)
    scen = [s for s in scenarios_portable() if not args.only or s[0] in args.only.split(",")]
    scen += [s for s in STUDY_SCENARIOS if s[0] in args.only.split(",")]
    runs = []
    try:
        for sid, title, size, faults, n, timeout in scen:
            n = args.runs or n
            print(f"== {sid}: {title} ({n} runs + warm-up)", flush=True)
            for i in range(-1, n):
                k = len(clients.wanted)
                order = clients.wanted[(i + 1) % k:] + clients.wanted[:(i + 1) % k]
                for c in order:
                    if (sid, c) in SKIP:
                        continue
                    tag = "w" if i < 0 else f"{i:02d}"
                    # ddm-bench-: IDM keeps every download in its list, from where they can go.
                    name = f"ddm-bench-{sid}-{c}-{tag}.bin"
                    q = f"seed={i + 2}" + (f"&{faults}" if faults else "")
                    count = BATCH.get(sid, 1)
                    names = [name] if count == 1 else [f"ddm-bench-{sid}-{c}-{tag}-{k:02d}.bin" for k in range(count)]
                    urls = [f"http://127.0.0.1:{PORT}/gen/{size}/{n}?{q}" for n in names]
                    if sid in REDIRECTED:
                        urls = [f"http://127.0.0.1:{PORT}/redirect?"
                                + urllib.parse.urlencode({"to": u.split(f":{PORT}", 1)[1]})
                                + f"&{REDIRECTED[sid]}" for u in urls]
                    settle()
                    cal = calibrate(name)
                    if count == 1:
                        r = run_once(clients, c, urls[0], dest_dir / name, timeout, expected=size_bytes(size))
                    else:
                        r = run_batch(clients, c, urls, [dest_dir / n for n in names], timeout, size_bytes(size))
                    r.update(name=name, names=names, cal_ms=cal, scenario=sid, run=i, warmup=i < 0,
                             expected_bytes=size_bytes(size) * count)
                    r.pop("timeline")
                    runs.append(r)
                    print(f"  {tag} {c}: {r['e2e_ms']} ms{'' if r['ok'] else '  FAILED ' + str(r['error'])}",
                          flush=True)
                    for n in names:
                        clean(dest_dir / n)
                    # Let the system write back what the run left in its cache before the next
                    # one starts (four clients writing 1 GiB each in a row saturated the disk:
                    # a run then waited 20 s for its own flush, whichever client it was).
                    time.sleep(0.5 + 6 * size_bytes(size) / 2**30)
                (out / "runs.json").write_text(json.dumps(runs, indent=1))
    finally:
        clients.stop()
        server.terminate()
    report(out)


# ---- internet ------------------------------------------------------------------------------------
def at(timeline, sec):
    """Bytes the client had at `sec` seconds (the last reading at or before it)."""
    got = 0
    for t, b in timeline:
        if t <= sec:
            got = b
    return got


def internet(args):
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    clients = Clients(args, args.clients.split(","))
    clients.start()
    dest_dir = out / "dl"
    dest_dir.mkdir(exist_ok=True)
    urls = args.url or INTERNET_URLS
    (out / "environment.json").write_text(json.dumps(environment(clients, {
        "settings": f"each client stopped after {args.seconds} s per address",
    }), indent=1))
    for c, note in clients.notes.items():
        print(f"skipped {c}: {note}", flush=True)
    results = []
    try:
        for rnd in range(args.rounds):
            for url in urls:
                k = len(clients.wanted)
                order = clients.wanted[rnd % k:] + clients.wanted[:rnd % k]
                for c in order:
                    dest = dest_dir / f"net-{c}.bin"
                    r = run_once(clients, c, url, dest, args.seconds + 30, stop_after=args.seconds)
                    tl = r["timeline"]
                    # Stopped at --seconds: the last reading is what it had then.
                    got = tl[-1][1] if tl else 0
                    first = next((t for t, b in tl if b > 0), None)
                    r.update(url=url, round=rnd, at_2s=at(tl, 2), at_5s=at(tl, 5), bytes=got,
                             first_byte_s=first,
                             seconds=round(r["e2e_ms"] / 1000 if r["ok"] else args.seconds, 2))
                    r["mb_s"] = round(got / 2**20 / max(r["seconds"], 0.001), 3)
                    results.append(r)
                    print(f"  {url.split('/')[2]:<36} {c:<9} {r['mb_s']:7.2f} MiB/s  "
                          f"({got / 2**20:.1f} MiB in {r['seconds']} s, 2 s: {r['at_2s'] / 2**20:.1f} MiB, "
                          f"connections {r['peak_connections']})"
                          f"{'' if r['ok'] or r['error'] == 'stopped' else '  ' + str(r['error'])}", flush=True)
                    clean(dest)
                    (out / "internet.json").write_text(json.dumps(results, indent=1))
                    time.sleep(1)
    finally:
        clients.stop()
    report(out)


# ---- report --------------------------------------------------------------------------------------
def report(out):
    out = Path(out)
    env = json.loads((out / "environment.json").read_text())
    lines = [f"# DDM vs other downloaders — {env['date']}", "",
             f"{env['cpu']}, {env['os']}. {env.get('server', 'real servers')}. {env.get('settings', '')}.", ""]
    lines += [f"- {k}: {v}" for k, v in env.get("clients", {}).items()]
    skipped = [f"- {k}: {v}" for k, v in env.get("skipped", {}).items()]
    if (out / "runs.json").exists():
        ran = {(r["scenario"], r["client"]) for r in json.loads((out / "runs.json").read_text())}
        scen = {s for s, _ in ran}
        who = {c for _, c in ran}
        skipped += [f"- {c} in {s}: {why}" for (s, c), why in SKIP.items()
                    if s in scen and c in who and (s, c) not in ran]
    if skipped:
        lines += ["", "Skipped:", "", *skipped]
    if (out / "runs.json").exists():
        lines += ["", *lab_table(out)]
    if (out / "internet.json").exists():
        lines += ["", *internet_table(out)]
    (out / "REPORT.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("\n".join(lines))


def lab_table(out):
    import statistics as st
    from collections import defaultdict
    runs = json.loads((out / "runs.json").read_text())
    log = []
    if (out / "server.jsonl").exists():
        log = [json.loads(x) for x in (out / "server.jsonl").read_text().splitlines() if x.strip()]
    by_name = defaultdict(list)
    for e in log:
        by_name[e["path"].rsplit("/", 1)[-1]].append(e)
    # Without the server's log (a published run keeps only runs.json), the phases worked out
    # before are kept.
    for r in runs if log else []:
        reqs = [e for n in r.get("names", [r["name"]]) for e in by_name.get(n, []) if e.get("method") == "GET"]
        cal = by_name.get("cal-" + r["name"], [])
        r["requests"] = len(reqs)
        r["connections"] = len({e["peer"] for e in reqs})
        r["sent_ratio"] = round(sum(e["bytes_sent"] for e in reqs) / r["expected_bytes"], 3) if reqs else None
        r["transfer_ms"] = r["startup_ms"] = None
        good = [e for e in reqs if e["status"] in (200, 206)]
        if good and cal and r["ok"]:
            off = r["cal_ms"] - cal[0]["t_start_ms"]
            first = min(e["t_start_ms"] for e in reqs) + off
            last = max(e["t_end_ms"] for e in good) + off
            r["startup_ms"] = round(first - r["t0_ms"], 1)
            r["transfer_ms"] = round(last - first, 1)
    if log:
        (out / "runs.json").write_text(json.dumps(runs, indent=1))
    clients = list(dict.fromkeys(r["client"] for r in runs))
    scen = list(dict.fromkeys(r["scenario"] for r in runs))
    titles = {s[0]: s[1] for s in scenarios_portable() + STUDY_SCENARIOS}
    q = lambda x, p: st.quantiles(x, n=4)[p] if len(x) > 1 else x[0]  # noqa: E731

    def cell(xs):
        if not xs:
            return "—"
        return f"{st.median(xs):.0f} ({q(xs, 0):.0f}–{q(xs, 2):.0f})"

    head = "| scenario | " + " | ".join(f"{c} median ms (IQR)" for c in clients) + " | " + \
           " | ".join(f"{c} / DDM" for c in clients if c != "ddm") + " |"
    lines = ["## Lab server: end to end (command -> complete file)", "", head,
             "|" + "---|" * (1 + len(clients) + len([c for c in clients if c != "ddm"]))]
    phases = ["", "Phases (median ms): startup / transfer; connections, requests, bytes sent / file size", ""]
    for s in scen:
        meas = {c: [r for r in runs if r["scenario"] == s and r["client"] == c and not r["warmup"]] for c in clients}
        ok = {c: [r["e2e_ms"] for r in rs if r["ok"]] for c, rs in meas.items()}
        failed = {c: len(rs) - len(ok[c]) for c, rs in meas.items()}
        base = st.median(ok["ddm"]) if ok.get("ddm") else None
        ratios = []
        for c in clients:
            if c == "ddm":
                continue
            ratios.append(f"{st.median(ok[c]) / base:.2f}×" if base and ok[c] else "—")
        cells = [cell(ok[c]) + (f" ({failed[c]} failed)" if failed[c] else "") for c in clients]
        lines.append(f"| {titles.get(s, s)} | " + " | ".join(cells) + " | " + " | ".join(ratios) + " |")
        for c in clients:
            rs = [r for r in meas[c] if r["ok"]]
            med = lambda k: (lambda v: f"{st.median(v):.0f}" if v else "—")(  # noqa: E731
                [r[k] for r in rs if r.get(k) is not None])
            medf = lambda k: (lambda v: f"{st.median(v):.2f}" if v else "—")(  # noqa: E731
                [r[k] for r in rs if r.get(k) is not None])
            phases.append(f"- {s} {c}: {med('startup_ms')} / {med('transfer_ms')}; connections {med('connections')}, "
                          f"requests {med('requests')}, sent {medf('sent_ratio')}, CPU {med('cpu_ms')} ms, "
                          f"peak memory {med('peak_ws_mb')} MB")
    return lines + phases


def internet_table(out):
    import statistics as st
    res = json.loads((out / "internet.json").read_text())
    clients = list(dict.fromkeys(r["client"] for r in res))
    urls = list(dict.fromkeys(r["url"] for r in res))
    lines = ["## Real servers: average speed over the first seconds (MiB/s, median of rounds)", "",
             "| address | " + " | ".join(clients) + " |", "|" + "---|" * (1 + len(clients))]
    for u in urls:
        cells = []
        for c in clients:
            rs = [r for r in res if r["url"] == u and r["client"] == c]
            good = [r["mb_s"] for r in rs if r["ok"] or r["error"] == "stopped"]
            conns = [r["peak_connections"] for r in rs if r.get("peak_connections")]
            cells.append((f"{st.median(good):.2f}" if good else "failed")
                         + (f" ({max(conns)} conn.)" if conns else ""))
        lines.append(f"| {u} | " + " | ".join(cells) + " |")
    return lines


def timeline(out, flt, most):
    """Every download's requests as the lab server logged them (DIR/server.jsonl): when each began
    and ended (ms from the download's first), on which TCP connection (c0, c1, ... in the order
    they appeared; rN: its Nth request), the range asked, where the answer began, what it sent and
    how it ended."""
    from collections import OrderedDict
    by = OrderedDict()
    for line in (out / "server.jsonl").read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        e = json.loads(line)
        if "/cal-" in e["path"] or flt not in e["path"] + "?" + (e.get("query") or ""):
            continue
        by.setdefault(e["path"], []).append(e)
    for path, es in by.items():
        es.sort(key=lambda e: (e["t_start_ms"], e["req"]))
        t0 = es[0]["t_start_ms"]
        ports = []
        heads = {k: es[0].get(k) for k in ("user_agent", "accept_encoding", "referer", "cookie")}
        print(f"== {path}  requests {len(es)}, connections {len({e['peer'] for e in es})}, "
              f"{max(e['t_end_ms'] for e in es) - t0} ms; {heads}")
        for e in es[:most]:
            port = e["peer"].rsplit(":", 1)[1]
            if port not in ports:
                ports.append(port)
            link = ""
            for part in (e.get("query") or "").split("&"):
                if part.startswith(("link=", "expires=")):
                    link += " " + part
            print(f"  +{e['t_start_ms'] - t0:6d}..{e['t_end_ms'] - t0:6d}  c{ports.index(port):<3d}"
                  f" r{e['conn_req']:<2d} {e['method']:4s} {e['status']} {(e['range'] or '-'):30s}"
                  f" from {e['body_start']:>10d} sent {e['bytes_sent']:>10d} {e['outcome']}{link}"
                  + (f" if-range {e['if_range']}" if e.get("if_range") else ""))
        if len(es) > most:
            print(f"  ... {len(es) - most} more")


def detect(args):
    clients = Clients(args, ["ddm", "curl", "aria2c", "motrix", "fdm"])
    print("found:", ", ".join(clients.wanted) or "nothing")
    for k, v in clients.versions().items():
        print(f"  {k}: {v}")
    for k, v in clients.notes.items():
        print(f"skipped {k}: {v}")


def main():
    global PORT
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    stamp = dt.datetime.now().strftime("%Y%m%d-%H%M")
    for name in ("detect", "lab", "internet"):
        p = sub.add_parser(name)
        p.add_argument("--clients", default="ddm,curl,aria2c,motrix,fdm")
        p.add_argument("--out", default=str(ROOT / ".study" / "bench" / f"others-{name}-{stamp}"))
        p.add_argument("--ddm", help="DDM's program (default: CARGO_TARGET_DIR or target, release)")
        p.add_argument("--ddm-before", help="another build of DDM, run as client `ddm-before`")
        p.add_argument("--labserver")
        p.add_argument("--curl")
        p.add_argument("--aria2c")
        p.add_argument("--motrix-rpc", default="http://127.0.0.1:16800/jsonrpc")
        p.add_argument("--motrix-secret", default="")
        p.add_argument("--idm-launch", choices=["explorer", "direct"], default="explorer",
                       help="how IDM's command line is run (see idm above)")
        if name == "lab":
            p.add_argument("--runs", type=int, default=0, help="override runs per scenario")
            p.add_argument("--only", default="")
            p.add_argument("--dest", help="where the files go (default: C:'s temp folder with idm, else DIR/dl)")
            p.add_argument("--port", type=int, default=PORT)
        if name == "internet":
            p.add_argument("--seconds", type=float, default=15)
            p.add_argument("--rounds", type=int, default=1)
            p.add_argument("--url", action="append")
    p = sub.add_parser("report")
    p.add_argument("dir")
    p = sub.add_parser("timeline", help="each run's requests from the lab server's log, in order")
    p.add_argument("dir")
    p.add_argument("filter", nargs="?", default="")
    p.add_argument("--max", type=int, default=60)
    args = ap.parse_args()
    if args.cmd == "report":
        return report(args.dir)
    if args.cmd == "timeline":
        return timeline(Path(args.dir), args.filter, args.max)
    if getattr(args, "port", None):
        PORT = args.port
    return {"detect": detect, "lab": lab, "internet": internet}[args.cmd](args)


if __name__ == "__main__":
    sys.exit(main())
