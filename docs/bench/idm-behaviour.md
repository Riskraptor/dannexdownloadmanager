# How IDM downloads, seen from the server — 2026-12-05

What Internet Download Manager does on the wire, learned only from outside (rule 1): the owner's
installed copy (6.43 build 19, a trial copy, its own settings: 8 connections) was given downloads
by its documented command line (`IDMan.exe /d URL /p DIR /f NAME /n`), and the lab server
(`crates/labserver`) logged every request it received. No IDM file was read, unpacked or
debugged. The October numbers are IDM 6.42 build 25 on another PC
([run5/REPORT.md](run5/REPORT.md)); everything else is this run.

Machine: AMD Ryzen AI 7 350, Windows 11 26300, other builds running at the same time (times are
for the shape of what IDM does, not its best speed; DDM's in the same hours are in
[speed-2026-12-05.md](speed-2026-12-05.md)). Scenarios as in `tools/bench/bench.py` and
`tools/bench/others.py` (`python tools/bench/others.py lab --clients idm`); `c0`, `c1`... are
TCP connections in the order they opened, times from IDM's first request.

## What it does

| | What IDM does | Numbers |
|---|---|---|
| Who it says it is | `User-Agent: Mozilla/5.0 (Windows NT 6.1; Trident/7.0; rv:11.0) like Gecko` (Internet Explorer 11 on Windows 7) on every request; no cookie, referer or `If-Range` from the command line | every request |
| First request | A plain `GET` of the whole file, dropped once the size is known | dropped after 128-512 KiB, 50-160 ms |
| Range check | An open-ended `Range: bytes=N-` from just after the first answer's bytes, on a new connection | N = 116 800 or 233 600 (also 235 840), 11-26 ms after the first request |
| First wave | 4 connections at once: the file cut at 1/2, 3/4 and 1/4, the last two open-ended (`bytes=N-`) | within 50-160 ms |
| Second wave | 4 more, each halving one of the 4 parts | 1.1-1.9 s after the first (1.6 s at 2 MB/s, 1.7 s on a fast link, 1.9 s behind a 3 s link) |
| Overlap | Each range starts 64 bytes before the next part's start | `13389463-26348782` then `26348719-` |
| Split points | Not aligned to any block | e.g. 26 348 719, 39 388 759 |
| Keep-alive | Never: one request per TCP connection, a part done closes it | `conn_req` always 1 |
| Ends of parts | A connection reading into the next part is dropped there | "aborted" at the next part's start |
| Free connection | Halves the largest part left, down to about 230 KiB | 20 requests for 32 MiB with a slow connection; tail pieces 228-237 KB |
| Server slow to answer (1.3 s) | One more connection per answer: 3 connections for 20 MiB, the second 1.35 s after the first, the third 2.7 s | slowanswer-20m: 4.6 s |
| 150 ms latency | Connection 1 at 240 ms, 2-3 at 440 ms, 4-7 at 1.68 s | latency-100m: 4.4 s |
| 300 ms latency, 1 MB/s | Connection 1 at 490 ms, 2-3 at 880 ms, 4-7 at 2.29 s | highlat-50m: 8.3 s |
| Small file (256 KiB) | The first GET brings the whole file, yet 3 range requests follow (137 022-, 211 345-, 91 986-) | 4 requests, about 1.6× the file's bytes |
| Dropped connection | A new request for the rest | 10-20 ms after the drop |
| Silent connection (stall) | Waited out: about 10 s of silence before it asks again; meanwhile the others halve its part around it, down to 230 KB, and wait | stall-32m: 11.3 s (DDM: 4.6 s) |
| Crawling connection (64 KB/s among 1 MB/s) | Never dropped: its part is halved around it, and it crawls to the end of what it keeps | crawl-64m: 46-48 s (DDM: 12 s) |
| 503 now and then (every 3rd request) | Of the first two parts refused, one was asked again at once, the other 5.4 s later; IDM went on with 3 connections, then 4, for 9.4 s before it split again | flaky-50m: 10.2 s (DDM: 2.2 s) |
| Connection limit (2 per client, 503 beyond) | Refused connections retried about every 3.1 s, one request each time; 6.43 sent 20 requests | maxconns-50m: 12.8 s, the link's limit (6.42 in October: 480 requests, about 250 retries a second) |
| Server without ranges | The first GET is kept to the end; the 2 range attempts (answered 200) are dropped at once | norange-32m: 8.0 s on one connection |
| 403 Forbidden | 2 requests 4 ms apart, then an error box ("The server replies that you don't have permissions") waiting for OK | forbidden-1m |
| Signed link that expires in 3 s behind a redirect | All its requests came within 2 s, so it never asked again | cdn-64m: 4.6-5.0 s |
| Several files at once | Its command line takes one at a time: 16 started together, 12 never arrived; handed over one after another, each came with 4 requests | small-16x256k: 6.4-7.2 s for the 16 (DDM: 0.1 s) |
| End of a download | A "Download complete" box, and IDM still writes the file after its last byte arrives ("assembling"); taking the file then makes IDM report it can't open it | fast-1g: 3.3-5.4 s from last byte to done here, 0.5 s in October |

## Timings (transfer: first request to last byte, as the server saw it)

| scenario | IDM 6.43, the study | IDM 6.43, the same-hour run (3 runs) | DDM in October's run5 / here before this work |
|---|---|---|---|
| fast-1g | 8.9-11.5 s (+3.3-5.4 s finishing) | 3.9-8.6 s | 0.44 s (run5) |
| capped-100m | 7.1 s | 6.9-10.9 s | 6.3 s (run5) |
| latency-100m | 4.4-4.7 s | 4.3-4.7 s | 3.5 s |
| slowconn-32m | 4.2 s | 3.9-4.0 s, once 9.3 s | 3.4-4.1 s |
| maxconns-50m | 12.8 s | 12.5-13.4 s | 12.7-13.6 s |
| drops-50m | 2.3-2.5 s | 2.3-2.6 s | 1.6-1.7 s |
| small-256k | 36-45 ms | 40-71 ms | 7 ms (run5) |
| stall-32m | 5.8 s (+8.4 s waiting), 11.3 s | 5.2-5.7 s | 4.6 s |
| highlat-50m | 8.3-8.6 s | 8.3-8.6 s | 6.9-7.0 s |
| slowanswer-1m | 1.6-1.7 s | 1.63-1.64 s | 1.65 s (one connection each: physics) |
| slowanswer-20m | 4.6 s | 4.6 s | 3.25 s |
| lat300-8m | 0.6-0.7 s | 0.37-0.41 s | 0.38-0.39 s |
| flaky-50m | 10.2-10.3 s | 3.7-8.5 s | 2.2-3.4 s |
| cdn-64m | 4.6-5.0 s | 4.7-5.4 s | 4.0 s |
| crawl-64m | 46-48 s | 43.6-48.6 s | 11.9-12.4 s |
| norange-32m | 8.0 s | (not in that run) | (one connection each) |

The same-hour run is the one in [speed-2026-12-05.md](speed-2026-12-05.md#ddm-against-idm-the-same-hour),
DDM's numbers beside IDM's. Its faults "every 3rd" met other requests of IDM's than in the study,
so stall-32m and flaky-50m came out shorter there.

How long IDM takes to start a download given on its command line isn't in these: on this busy
PC the hand-over took 0.4-4.5 s, once 20 s (IDM's own start in October: 3.1 s each time).

## How the study ran (for the next one)

- `others.py` starts `tools/bench/idm-launcher.ps1` once through `explorer.exe`: IDMan.exe
  started from an agent's shell hands nothing to the IDM on the desktop. The launcher starts
  IDMan.exe for each request file, one at a time.
- A trial copy's reminder to register (a modal box titled "Internet Download Manager 6.43", "You
  have N days left...") holds every download handed over until it is answered: `others.py`
  answers No, as a person using the trial does, and closes the "Download complete" boxes and the
  error boxes of its own test files.
- The test files are named `ddm-bench-*` and saved in `%LOCALAPPDATA%\Temp\ddm-bench-dl`; they
  stay in IDM's list of downloads, and the owner can delete them there (select them, Delete).
- The labserver's "every Nth" and "first N" faults count the server's requests from its start,
  whoever sends them: `busy-32m`'s three refusals meet only the first requests of a server started
  for it (`--only busy-32m`), none in a run of every scenario.
