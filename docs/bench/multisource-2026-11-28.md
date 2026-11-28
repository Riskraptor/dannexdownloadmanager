# Other servers with the same file: multi-source downloads (2026-11-28)

A download now looks for other servers that have its file while it runs (never delaying its
start), proves each one is the same file, and fetches parts from them beside its main address
(`crates/engine/src/sources/`, `download/multi.rs`; Options → Connection, "Use other servers with
the same file", on by default). How it finds them, what proves them and how the parts are spread
are in [ARCHITECTURE.md](../ARCHITECTURE.md#engine). This file is what it brings, measured.

## Lab: before and after

`cargo test -p mdm-engine --test multisource_bench -- --ignored --nocapture`: lab servers
(`crates/labserver`) as a main server and its mirrors, each its own server on 127.0.0.1 under a
name of its own (`main.test`, `m1.test`...), faults per server (`rate` per answer, `max_conns`
per client, `latency_ms`, `die_after`, another `seed` for another file). Each scenario downloaded
with the switch off (before: the main address alone, as DDM did) and on (after), 3 runs each,
the order alternating; end to end (the start to the complete file, checked byte for byte), the
test profile (unoptimised: every scenario is limited by its servers' rates, not by the CPU).
The machine was busy with other builds during the runs: single slow runs (in brackets) are that.

| scenario | before (main address alone), median ms (runs) | after (other servers), median ms (runs) | before / after | other servers joined after, ms (runs) | MiB from each server, after (main first) |
|---|---|---|---|---|---|
| 32 MiB, main server: 2 connections at 1 MB/s; 3 mirrors: 4 connections at 4 MB/s | 16224 (16273, 16224, 16174) | 2136 (2155, 2135, 2136) | 7.60x | 584, 100, 79 | 1.7 / 16.2 / 4.1 / 10.4 |
| the same, one mirror with another file of the same size | 16164 (16097, 16164, 17371) | 2235 (2235, 2105, 2379) | 7.23x | 80, 73, 66 | 1.8 / 0.0 / 18.2 / 12.3 |
| the same, one mirror dead after 8 MiB | 16120 (16188, 16099, 16120) | 2123 (2120, 2123, 2128) | 7.59x | 556, 70, 73 | 1.6 / 0.0 / 18.3 / 12.5 |
| 64 MiB, a fast main server (4 MB/s a connection), 3 slow mirrors (256 KB/s) | 5432 (2074, 5432, 7884) | 2096 (2064, 2096, 9382) | (see below) | 165, 165, 162 | 62.4 / 0.3 / 2.3 / 0.4 |
| 16 MiB via a redirector (hash on the redirect): one connection at 512 KB/s, 2 mirrors at 4 MB/s | 32030 (32989, 32030, 32025) | 712 (712, 709, 770) | 44.93x | 47, 44, 48 | 0.0 / 0.3 / 6.8 / 9.2 |
| 64 MiB, every answer 300 ms late, 1 MB/s a connection; 2 mirrors 30 ms late, 2 MB/s | 9184 (8724, 9184, 9466) | 6525 (6266, 6525, 9685) | 1.41x | 1082, 1063, 1052 | 19.5 / 28.2 / 17.1 |

Read with it:

- **A slow main server, fast mirrors** (the first three rows): the main server allows 2
  connections at 1 MB/s, 2 MB/s in all; the mirrors take most of the file at 4 MB/s a connection,
  4 connections each. The 2 MiB from the main server are its own two connections' first parts
  and the comparison's bytes.
- **A mirror with another file of the same size** never got a part: its two 16 KiB samples
  differed from the main server's ("it has another file (its bytes differ)"); 0.1 MiB is its
  probe.
- **A mirror dead after 8 MiB**: in the first "after" run it dies under way (answers cut, then
  503) and is left out; in the later runs its server, the same one, is already dead and is
  refused at its probe. The engine test `a_mirror_that_dies_midway_is_left_out` checks the
  first case on every `cargo test`. The others carry on.
- **A fast main server, slow mirrors**: the case where other servers must cost nothing. The
  machine was busiest during this row (both columns have runs of 5 to 9 s); the quiet runs,
  2074 against 2064 ms, are the same, as were the medians of the run before this one (2245 and
  2389 ms, mirrors given nothing but their probes). The mirrors' probes say they are far slower
  than the main server's connections (less than an eighth), so no connection moves to them; a
  connection that tries one anyway (here 2.3 MiB, when the busy machine made the main server's
  connections look slower) is moved back or the mirror left out as far slower than the others.
- **A redirector with the hash on its redirect** (MirrorBrain and mirrorbits send `Link:
  rel=duplicate` and `Digest`): the download is sent to a mirror that allows one connection at
  512 KB/s; the redirect, walked again with HEAD, names the others and the file's SHA-256, so they
  are proven by hash (no comparison to wait for: they join within 50 ms) and the file is checked
  against it at the end ("Checksum verified (SHA-256)").
- **When they join**: the first "after" run of a scenario is the process's first download of it
  (its servers' first connections); 70 to 100 ms later on. Without a hash, a server joins once
  its samples have been compared with the main server's bytes, read from the disk as soon as
  the main server has sent 64 KiB in pieces of 16 KiB (a main server that allows few
  connections has none free to answer them).
- **Answers 300 ms late on the main server**: mirrors joined after about a second (the first
  answer itself takes 300 ms, and the comparison waits until the main server has sent enough to
  read its samples from the disk); connections moved to them one at a time (at most one each
  100 ms) as they proved half as fast again per connection.

## Real servers

`cargo test -p mdm-engine --test multisource_bench a_mirrorcache_file -- --ignored
--nocapture`: an 18 MB openSUSE package through `download.opensuse.org` (MirrorCache), on the
measuring line (0.1 to 2.7 MiB/s from minute to minute, a round trip of about 200 ms to European
servers). One run (2026-11-28), before samples were 16 KiB and servers joined one by one:

```
  2059 ms  Connected to opensuse.mirror.liquidtelecom.com (redirected): 200 OK, size 17.3 MB
 10852 ms  Looking at 6 other server(s) with this file
 10852 ms  Also downloading from 4 other server(s): opensuse.mirror.net.za, mirror.latigo.net, mirror.tech.africa, mirrors.gigenet.com
 16591 ms  Other server opensuse.mirror.net.za: too slow; not used for the rest of this download
 16591 ms  Other server mirror.africloud.com used instead
 18326 ms  Other server mirror.latigo.net: too slow; not used for the rest of this download
 18326 ms  Other server mirror.randhost.com used instead
 19903 ms  Checksum verified (SHA-512)
```

The Metalink beside the file (`FILE.meta4`, on the redirector's own last address) named the
mirrors, the file's SHA-512 and 19 piece hashes; six were looked at, four used, two left out as
too slow and replaced by spares, and the file verified against the SHA-512. That run waited for
its slowest probes (up to 8 s) before any server joined; they now join one by one as each is
proven.

The search alone, without downloading (`cargo test -p mdm-engine --lib real_searches --
--ignored --nocapture`), the same day:

| address | found | hash | proven (of those looked at) |
|---|---|---|---|
| openSUSE package via `download.opensuse.org` (MirrorCache) | 8 from its Metalink | SHA-512 and 19 piece hashes | 4 of 8 (the others no answer within the probe time) |
| VLC 3.0.21 via `download.videolan.org` (mirrorbits behind `get.videolan.org`) | 94 from `?mirrorlist` | SHA-256 from `?sha256` | 0 of 8: none answered two ranges within 4 s on that hour's line (since: 8 s, 16 KiB samples, 6 at a time) |

## Not verified

- The app was not run (the owner's rule: nothing on the screen): the progress window's "From N
  servers" and each connection's server, and the Options checkbox, are built and type-checked,
  not seen. Screenshots are still to take, off screen.
- The mirror networks' lists were read from each network once (2026-11-28) and their parsers
  tested on samples of those formats; only MirrorCache's Metalink and mirrorbits' list and hash
  were exercised end to end against the real servers. SourceForge, Apache, Fedora, Debian,
  Ubuntu, Arch, GNU and kernel.org were not downloaded from through DDM.
- macOS and Linux: built and tested on Windows only (portable Rust, no system calls added).
- A lossy mobile or satellite line.
