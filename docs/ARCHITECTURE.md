# Architecture

How Dannex Download Manager's pieces fit together.

## Crates

| Path | Crate | Role |
|---|---|---|
| `crates/engine` | `mdm-engine` | Downloads one file over HTTP(S) or FTP(S): probe, segment planner, connection workers, resume state, per-host limits, speed limiter, checksums, proxy scripts |
| `crates/app` | `mdm-app` | The desktop app (`dannexdownloadmanager.exe`, egui): list, categories, queues, scheduler, dialogs, tray, settings |
| `crates/cli` | `mdm-cli` | Headless downloads with progress (`get`, `resume`), videos, torrents and the automation API's commands: a library the app's program runs (`dannexdownloadmanager --cli …`), and `dannexdownloadmanager-cli`, a small launcher that starts it with the same arguments, terminal and exit code |
| `crates/mcp` | `mdm-mcp` | The MCP server (`dannexdownloadmanager-mcp`): AI assistants list, add and control the running app's downloads through the automation API |
| `crates/remote` | `mdm-remote` | The remote control (#141): the HTTPS server a paired phone or computer on the local network uses (its page, pairing codes, device tokens, the self-signed certificate); every request becomes an automation API command the app answers. Another service's routes ride on its listener (`Remote::set_guest`: LAN Boost's). While it listens on the local network it says so as `_ddm._tcp` (`advert`: mDNS through `mdm-mdns`), and hears the other DDMs; `/api/file/{id}` streams a download's file to a paired phone (`http/files.rs`: a running one as its bytes come, through `mdm_engine::sharing`); files both ways (`uploads`, `http/uploads.rs`: resumable pieces written as they come; `sent`, `http/outbox.rs`: each device's outbox), `events` (`/api/events`, Server-Sent Events), and the same HTTPS from anywhere over iroh (`reach`: each stream served as a connection, the device's NodeId and token checked: a route added to `http::pages` with the `Paired` extractor, as the search's `/api/search`, is reached from anywhere with no more to do) |
| `crates/reach` | `mdm-reach` | Reach from anywhere: DDM's iroh node (QUIC dialled by public key, hole punching, relays as a fallback), its key kept in the data folder, ALPN `ddm/remote/1`, a connection from a NodeId no paired device has closed after the handshake, each connection's path (direct or relayed) and round trip logged |
| `crates/mdns` | `mdm-mdns` | DDM's own Multicast DNS and DNS-SD (no system service): a responder that probes for its name, announces, answers each network with its own addresses and says goodbye, and a browser whose records are kept for their TTL (`message`: DNS messages read with every length checked, `records`, `cache`, `net`: interfaces and the multicast sockets, `run`: the task); its tests speak it on 127.0.0.1 only |
| `crates/lan` | `mdm-lan` | LAN Boost: paired DDMs on the home network give each other the files in their lists, finished or still downloading, through the engine's multi-source downloads (`finder`: a `sources::Finder`); pairing approved on both (`pair`: an X25519 exchange whose initiator commits to all of its values first, a six-digit code over everything both sent, a lock after three failed tries with a code shown, `limit`: how often a network may try; the keys in the system's keychain through the app), discovery that only paired DDMs can read (`discovery`; over a cable straight between two computers too, 169.254/16, asked first while it answers: `Inner::announced`; beside it `discovery/nearby`: the paired DDMs heard by their name (mDNS), asked directly at their last address when the router drops the rest, all again after sleep), a pairing another DDM asks for while this one's window is closed shown as a prompt (`State::request`), each paired DDM's state (`PeerView`: the cable or another adapter, or why not), the `/lan/` routes on the remote control's listener (`serve`) |
| `crates/nmhost` | `mdm-nmhost` | The browser's native messaging host: takes captured downloads from the extension and hands them to the app |
| `crates/ipc` | `mdm-ipc` | The single-instance channel (a token-protected local socket), the browsers' open lines to the app (`session`), when each browser's extension last reached it (`extension/seen.rs`), the data folder, and the capture rules shared by the app and the host |
| `crates/debrid` | `mdm-debrid` | Debrid accounts (#44): the services' official APIs (Real-Debrid, AllDebrid, Premiumize, TorBox) turn a file host's link into a direct one the engine downloads |
| `crates/extract` | `mdm-extract` | Archive extraction (#37): zip, tar, gz and xz in process; 7z and RAR through an installed 7-Zip, run as its own program. An archive tested without unpacking it and a ZIP's damaged parts replaced (`check`), one file unpacked out of the bytes of a ZIP that hold it (`pick`) |
| `crates/geo` | `mdm-geo` | Where a download's server is (#140): an IP-to-country range table built from DB-IP's Lite data (`tools/geo/build.py`), looked up on this computer only, and the countries' flags |
| `crates/tools` | `mdm-tools` | Streams a browser's player loaded (HLS, DASH) read and downloaded by DDM itself (`direct`, no video helper), video pages through the video helper and the joining and converting helper, image galleries through the gallery helper (run as separate programs), installed from their releases and checked against their publishers' signed checksums (`needed.rs`: the ones DDM can't do without); while a network adapter is chosen, their connections go through a proxy of DDM's on 127.0.0.1 that binds them to it (`relay.rs`) |
| `crates/crash` | `mdm-crash` | Crash and freeze reports: the monitor process, out-of-process minidumps, symbolicated stacks, the report's text and the release logs ([crash-reports.md](crash-reports.md)) |
| `crates/torrent` | `mdm-torrent` | BitTorrent and magnet links through librqbit (`vendor/librqbit` and its crates `vendor/librqbit-*`: the piece a stream waits for from several peers at once, a streamed file's end right after its first piece, a failed peer tried again after 2 s, clashing file names numbered, its `CHANGES.md`; TCP and uTP on one port; uTP from `vendor/librqbit-utp`, whose dispatcher lives through a receive error about one datagram); web seeds (BEP 19 `url-list`, which librqbit 9.1 doesn't read) served to it as a peer of DDM's own on 127.0.0.1 that fetches the pieces asked for by HTTP ranges (`webseed/pieces.rs`), librqbit checking each, DDM too before it offers one (a piece a server has otherwise is no longer offered), a failing seed left alone at most a minute (`webseed.rs`); Internet Archive items known by their files and given the Archive's web seed and trackers, a magnet's file list asked of the Archive's own torrent alongside the peers and taken when it is the same (`archive.rs`); what librqbit doesn't read of a magnet link, its peers, web seeds and selected files (`magnet.rs`); trackers' scrapes over HTTP and UDP (`scrape.rs`, through `http.rs`'s client: the session's proxy and adapter); which addresses a torrent may have asked at all, for every client (`guard.rs`); a removed torrent's files deleted from the disk, also of one that has left the session (`remove.rs`) |
| `crates/ed2k` | `mdm-ed2k` | eD2k links ([ed2k.md](ed2k.md)), clean room: written from the public descriptions of the protocol, no other client's code. Links of files, servers and server lists (`link.rs`), MD4 and eD2k's part and root hashes (`hash.rs`), `server.met` (`servermet.rs`); one `Client` per program: a TCP login to one server at a time, the files it downloads offered and their sources asked (`server.rs`), other clients' hellos, file and part questions, upload queues and blocks, whole or zlib-compressed (`peer/`), incoming connections when allowed, and the checked parts of what it downloads shared within an upload limit; a `Download` per file: several peers at once, each part checked against its hash as it completes and the whole file against the link's at the end (`download/`), in DDM's own part file and resume state (`state.rs`); its `View` read without waiting. A fake network of servers and clients for its tests and the lab server (`fake.rs`, the `lab` feature). Kad, obfuscation and source exchange not done |
| `crates/films` | `mdm-films` | Films and series as people know them: The Movie Database asked for a title, a film's details, a season, what is popular (`service`), its answers read (`read`) and kept on this computer for a while (`kept`), the right film of several told by title and year (`pick`), and the films free to share, which come with DDM (`free`, `free.tsv` built by `tools/films/build.py` from Wikidata and the Internet Archive). It knows nothing of torrents: no film is ever matched to one except those in `free.tsv` |
| `crates/search` | `mdm-search` | Torrent search: a read-only DHT client of its own (BEP 5, 43) that samples the torrents nodes track (BEP 51, `dht/walk.rs`) and looks up their peers and swarm size (BEP 33, `dht/lookup.rs`), each torrent's metadata from a peer, its names only or the whole of it checked against its hash, one peer of a torrent at a time (BEP 9 and 10, `wire.rs`), an SQLite FTS5 index on this computer (`index/`: ranked, filtered, kept to a size), the crawler that joins them within one bandwidth budget (`crawler.rs`, `budget.rs`) |
| `crates/labserver` | `mdm-labserver` | An HTTP Range server with a request log and fault injection, Metalink documents of its files (`/metalink/`), mirrors as MirrorBrain and mirrorbits serve them (`/mirrorbrain/`, `dup=`, `digest=`), lists of videos (`/lists/`, `lists.rs`: a channel with its playlists, their videos, captions whose translations are refused at first), a streaming site as people meet one (`/tube`, `tube.rs`: a page that answers once, pieces named and served as pictures on another host, a stream's subtitles by language (`stream_subs.rs`), the network gone for a while, addresses that expire), a players lab of every kind of web player, each page's media on another origin (`/players/`, `players.rs`: progressive, HLS VOD and live, AES-128 behind Referer, Origin and a cookie, fMP4, DASH, MSE, frames, shadow DOM, a service worker, addresses with no extension; docs/players-checked.md), an FTP/FTPS server with its own faults, and a fake eD2k network (`--ed2k`, `ed2k.rs`: mdm-ed2k's own, a server and two clients with one generated file), for tests and benchmarks |
| `extension/` | — | The Chromium (MV3) and Firefox extension |
| `docs/` | — | The user guide and tutorials, this file, the benchmark data; the website makes the guide its help pages, which Help opens |
| `website/` | — | dannex.kavangi.co.ke's own pages (home, download, features, themes, FAQ); `tools/website/build.py` adds the help from `docs/` and the news from the CHANGELOG, in 22 languages, and GitHub Pages publishes it |

Dependencies point inward: `app`, `cli`, `mcp`, `nmhost` and `remote` use `engine` and `ipc`; the engine knows
nothing of the UI. The app sees the engine only through its events (progress, segment table
snapshots, finished, failed).

## Engine

```
Download
 ├─ probe()              size, resumable?, validators (ETag / Last-Modified), file name
 ├─ Planner (pure)       segment table: when a connection is free, the largest remaining
 │                       part is split in half, unless a half would arrive sooner where it
 │                       is (planner.rs, tested by random simulation)
 ├─ Worker × N           one TCP connection each (its own client, a lane: HTTP/1.1, or
 │                       HTTP/2 when the server offers it), reused across segments; slow
 │                       or stalled ones reconnect for the rest of their part; those that
 │                       end before the download (a blip, a busy server) are opened again
 │    └─ writes at its offset into its part file (created sparse; naming/parts.rs)
 ├─ HostLimits           learns how many connections each server accepts
 ├─ Limiter (shared)     per-download and global token buckets
 ├─ State                segment table saved atomically (craft-atomic) for crash-safe resume
 └─ events → channel     Progress, Done, Failed
```

When every segment is done, the part file is checked against the expected size and put in
place; the file's date can follow the server's.

Where an unfinished download's files wait (`naming/parts.rs`): the app gives the engine DDM's own
temporary folder (the data folder's `temp`, `naming::set_own_temp_dir`), where the part file and
the resume state go, named after the file and a hash of its path (`a.zip.1f2e3d4c.ddm.part`), when
it is on the download's drive; a download to another drive keeps them in a hidden `.ddm` folder
in its own folder, so that finishing is always a rename. Options → Save to → Temporary directory
(`naming::set_temp_dir`) holds the part files instead (the state stays in DDM's place); finishing
from there onto another drive copies the file under its part name beside it, flushes and checks it
(its length and sampled windows against the part's), renames it into place, and only then removes
the part (`naming::place_file`): never a half file under the final name. A resume finds the state
in any of these places (`state::state_path`, also beside the file, where DDM up to 2.1 and the
command line keep it) and goes on where the state says its part is: downloads under way finish
where they started whatever the settings since. The connections ended before the download (their
retries spent in a network blip, a server busy for a while) are opened again by the supervisor
after a short wait (`connections.rs`, `Refill`), above a learned cap by one, then twice as many
each round while they are taken, so a cap learned while the server was busy rises again as it
takes them (a real limit refuses them, and the rounds slow down to one in two minutes); a
connection that timed out or
couldn't resolve the name never counts as the server's refusal (`Error::refused`).

Several internet connections at once (GitHub #12, off by default; `networks.rs`,
`download/nets.rs`): the app keeps one `networks::Board`, the computer's networks with each one's
route, DNS servers, speed limit and where its data allowance ends, set again at every change; a
download with `Options::networks` (a `Choice`: the board and the networks it may use, changed while
it runs) is run by `nets::supervise` instead of the usual supervisor, which every other download
keeps. Each network has lanes of its own over the one planner: it starts one at a time and grows
only while all its connections receive, with a cap learned for that server on that network
(`Board::caps`: a server that allows two per address allows two on each). A connection is held to
its network (`net::Pin`: on Windows the app's per-socket interface index, `win32/adapters.rs`,
checked by a self-test before a network is offered; on Linux the device, on macOS the interface),
asks that network's own DNS servers through it, and tries the server's IPv6 and IPv4 addresses a
quarter of a second apart (`networks/dial.rs`). One that stops answering is asked again by a single
connection every 5 s; its parts go to the others. At the end, with nothing left to hand out, a
much faster network fetches the part a slow one holds and the first to finish is kept
(`download/race.rs`, `planner/race.rs`); only bytes that are kept count as progress. When the disk
falls behind, the connections are halved until it catches up. The resume file is the same as ever:
a download started over two networks goes on over one. A chosen network adapter (the kill switch)
or a VPN carrying the computer's internet turns all this off.

Each connection has its own HTTP client (`Lanes`, `download/clients.rs`): hyper's pool sends every
request to a host over one HTTP/2 connection, so a shared client would turn an HTTP/2 server's
8 connections into 8 streams of one TCP connection, at one connection's speed. On its own
connection, HTTP/2 keeps its gain for a download: a part cut short by a split ends its stream,
and the warm connection serves the next request. The lanes time their own silence, the waits
for the disk left out (reqwest's read timeout runs while a write is held up). A connection that
goes silent while the others receive, or once they are done, reconnects after a few seconds
(`stalled`) instead of waiting out the read timeout. An answer that runs past its part (the first request's, or a range
a split has shortened since) reads on into the next part while nothing of that has arrived
(`Planner::absorb_next`), as far as the answer runs: bytes on their way are never dropped for a
request not yet answered, which a server may ignore or a signed link whose time is up refuse. A
file up to 16 MiB starts on its first connection, and the others open once its pace says they
would finish it sooner (`ramp`: a new connection costs its time to first byte); a Metalink
download's mirrors are asked from the start.

A download's first request (`get`) follows redirects and the pages that lead on to a file by
themselves (a waiting page's refresh). Sites whose links aren't the file's address have a module
in `sites/` (Google Drive: `sites/gdrive.rs`): it turns the link into the file's address, reads
the site's own pages (a confirmation form, an error page) and names its refusals
(`Error::Refused`), with pure functions tested without a network. The answer is looked at before
it counts as the file: a page or a few words of the site's under a name whose files are never text
are an error (`pages.rs`), and what the server compressed on the way is undone as it is written
(`coded.rs`). A file that comes without a length, without ranges or compressed is one connection's
(`single.rs`), which asks the server afterwards whether it came whole; what stays unsure is the
finished download's `Doubt`. A refusal (401, 403) is asked once more over the other of IPv4 and IPv6
(`family.rs`). How many connections a server takes is counted over all downloads (`hosts.rs`), and
one it turns away waits its turn (`download/turns.rs`). A site whose page asks for the
file's address when its button is pressed (WeTransfer: `sites/wetransfer.rs`) is asked the same way,
as a service account is (`Unlocker`), at the start and when that address stops working. The lab server plays such a
site on its real host names for the end-to-end tests (`labserver/src/drive.rs`).

Certificates are checked by the system's own list (`tls.rs`, `tls/`). A person can allow a site
the one certificate it has (`tls/allowed.rs`, `Options::allowed`, from "Why doesn't it connect?"):
by its fingerprint, for that site alone, the server still proving that it holds the key.

FTP and FTPS (`ftp.rs`) go through the same planner, workers and state: a segment is `REST` +
`RETR` on a control session instead of a ranged `GET`, `SIZE` and `MDTM` stand in for the
headers, and sessions are pooled per download and reused between segments. `ftp/folder.rs` lists a
server's folder with the folders in it, on one session (`MLSD`, else `LIST`).

Metalinks (`metalink.rs`: Metalink 3 and RFC 5854's Metalink 4) are read into files, each with
its sources (priority, country), size, strongest whole-file hash and piece hashes, and a name
that may not leave its folder. The app makes each file a download: `Options::mirrors` are its
other sources, used only when `Options::checksum` or `Options::pieces` can verify them. Each
connection takes a source for each part (`Sources::pick`, below); a mirror is asked without the
main address's validators, and one that fails (no answer, a refusal, no ranges, another file) is
left out for the rest of the download (`Error::MirrorDropped`, never a failure of the download).
At the end the file is checked against its hash; with piece hashes, the pieces that fail
(`verify::bad_pieces`) are downloaded again in another round of connections over them alone,
the sources that sent them left out (`Sources::blame`), up to three rounds (`verify_and_repair`).

Other servers with the same file (multi-source, `sources/`, Options → Connection's "Use other
servers with the same file") are looked for beside every download of 2 MiB or more, never
delaying it (`download/multi.rs`, `search`): the first answer's and its redirects' headers
(RFC 6249 `Link: rel=duplicate`, `rel=describedby` Metalinks, `Digest`, `Repr-Digest`,
mirrorbits' `Content-Sha256`: the redirects are walked again with HEAD, `sources/fetch.rs`), a
known mirror network's public list (`sources/networks.rs`: SourceForge, Apache, Fedora, Debian,
Ubuntu's archive, Arch, GNU, kernel.org, mirrorbits and MirrorBrain redirectors; the project's
published hash file beside the file), this DDM's other downloads of a file of that name and size
(`sources/known.rs`) and plugged-in finders (`Options::finders`, `sources::Finder`: another kind
of source, such as another DDM on the home network, names candidates there). The candidates, the
user's country first, are probed together (`sources/probe.rs`: two 16 KiB ranges at random
places, timed) and kept only when proven the same file (`sources/proof.rs`): the same size and,
with no published hash, the same bytes as the main server at those places, over https when the
main address is. Up to four are used at once (`download/mirrors.rs`, `Sources`), the others
spares; their clients carry none of the download's cookies, logins or referrer. A free
connection goes to the server whose connections receive the most (`sources/schedule.rs`), an
untried one first; a connection a much faster server has room for moves there, its part going
on from where it is; the planner splits by time between unequal servers
(`Planner::assign_paced`); a server that fails twice, serves another part or answers with a web
page, or is far slower than the others, is left out, a spare taking its place. Their bytes are
noted by server, kept in the resume state (`ResumeState::foreign`), and checked before the file
is verified (`multi::settle`): by the file's hash (a mismatch fetches every other server's part
again from the main address), by piece hashes (the usual repair), or without a hash against the
main server's own bytes at random windows of what each server sent (one that differs is left out
and its parts come again). The progress window shows the servers (`sources::live::of`, by the
download's file).

A candidate may hold only parts of the file (another DDM still downloading it, `sources::Have`):
it is probed at places inside them, its connections take work only there
(`Planner::assign_within`), and the other servers' connections leave it what it has and fetches,
taking the far half of what is left (`Planner::assign_avoiding`), so that two computers on one
file share the internet's work; one that stops answering is left out. A finder may name candidates
later (`Finder::later`). Each running download offers its own file the same way
(`crate::sharing`: the parts its main server sent, never another server's unchecked bytes). Its
bytes are checked as any other server's, and against the SHA-256 a peer says its finished copy has
(`Candidate::vouched`). LAN Boost is such a finder ([lan-boost.md](lan-boost.md), `crates/lan`):
paired DDMs found by announcements only they can read, asked over the remote control's listener
with a token of their pair's, their certificate authority the only one trusted.

## App

One egui window painted to fixed pixel coordinates, plus one immediate viewport per dialog.
`app.rs` and its modules (`app/`, see [Source layout](#source-layout)) hold the state
(downloads, queues, settings, the list's selection) and turn menu, toolbar, key and IPC commands
into actions. Each dialog is its own module and returns an
`Outcome` (open, closed, done with a value). A window that comes up by itself (Download
complete, a message DDM tells, a question while DDM isn't the program in front) shows above the
others without taking the keyboard from the program being typed in (`dialogs/viewport.rs`, `Kind`); those
the person asked for take it. The dialogs stack as IDM's do (measured from outside, its windows'
styles and order: `viewport::on_top_like_idm`): a question, Download complete (and the other
notices but What's new) and a message stay above every program's windows until answered or
closed, without taking the keyboard; Download File Info is above them for its first five seconds,
then an ordinary window; progress windows and the main window are ordinary windows (Windows:
`win32::keep_above_ddm`; elsewhere winit's window level). When the main window is activated its
progress windows and dialogs on the screen come back above it (`win32::raise_own_windows`;
Linux and macOS leave that to the window manager, which raises an app's windows together).
Each download handed over opens a Download File Info of its own, as IDM's do
(`App::file_infos`, at most `MAX_FILE_INFOS` open, the rest waiting): each window's id, Windows
title (an invisible mark per slot, as Win32 finds a dialog by its title) and place (a little down
and right of the first) are its own (`dialogs::file_info_id`). Add torrent, Download video and
Download complete boxes show one at a time, in one place, the next when one closes. Windows-only calls are confined to `win32.rs` (and its modules in
`win32/`) and their Linux and macOS counterparts to `unix.rs` (and its modules in `unix/`: starting with the session, the browsers' host,
sounds, show in folder, the crash handler); every other file is safe, portable Rust. Fonts come from the system:
Windows' Fonts folder, macOS's system fonts, fontconfig on Linux (`theme.rs`). On Windows, Latin,
Greek and Cyrillic text is drawn by DirectWrite (`win32/text.rs`, through egui's glyph rasterizer hook):
View → Text → Smooth in its natural mode, anti-aliased at the size asked for and placed at quarter
pixels with the font's own advances; Classic (the default) in GDI-classic mode, so each letter's
hinted shape and whole-pixel width come together. Other scripts are shaped and drawn by egui.

### Source layout

A large module is a folder of files by responsibility, its top-level file the module's root:
`app.rs` with `app/`, `winui.rs` with `winui/`. The root keeps the module's imports, what its
parts share and what the rest of the program uses (re-exported, so a path such as
`crate::winui::button` or `mdm_engine::download::Options` is the same as before); each part takes
the root's names with `use super::*`, and what one part gives the others is `pub(super)`. The
catalog's extractor reads a folder with its root as one module (`tools/i18n/sources.py`), so a
text's note says where it shows wherever its code sits.

| Module | Its parts |
|---|---|
| `crates/app/src/app.rs` (the main window) | `state` (the `App` struct, `new`, `Drop`), `frame` (what runs at every frame, saving), `commands` (`Cmd`, `run`); the window drawn: `list_view`, `tree`, `paint`, `menus`, `view_menu`; file downloads: `downloads`, `duplicates`, `disk`, `moves`, `renames`, `removal`, `speed`, `zip_cmds` (some of a ZIP's files, the damaged parts of one fetched again), `carry_cmds` (an unfinished download taken to another computer); `at_start` (what DDM does once with the list it read); `refreshing` and `refresh_card` (Refresh download address and its card in the corner), `after_cmds` (what follows a finished download), `safety` (its checks); videos and posts: `video_cmds`, `video_direct` (a stream DDM reads itself), `video_titles`, `drive_player`, `lists_cmds` (whole playlists and channels), `post_cmds`; torrents: `torrent_cmds`, `torrent_share`, `torrent_help` (trackers, the watched folder), `torrent_cache` (what a debrid service has already), `ed2k_cmds`; `rss_feeds`, `subs` (subscriptions; `items`); the pages in the list's place: `library_cmds`, `movies_cmds`, `search_cmds`, `phones_view` (`layout`, `sections`, `sample`); playing: `player_cmds`, `player_web` and `player_remote` (a download, or a debrid service's torrent, while it comes), `watch_cmds`, `subfind_cmds`; the network: `network`, `networks` (several connections at once), `why_slow`, `lan_boost`; phones: `phone_card`, `phone_files`, `phone_transfers`, `file_answer`; the windows: `windows` (opening them), `answers` (their outcomes, in the order they are taken; by area: `help`, `adding`, `list_windows`, `settings_windows`, `torrent_windows`, `progress_windows`); `import_export`, `incoming` (the command line, the host, the automation API, paired devices; `folders`: where they may put a download, `pages`: addresses that are pages of videos), `beside` (the disk asked beside the window), `browser_link` (Options pushed to the browsers' open lines, DDM's bye), `options_apply`, `queues`, `tray_icon`, `watch`, `sitegrab`; the list: `list_pane` (the details pane), `lengths` (the Length column), `row_drag` (downloads dragged from the list), `panes` (which part of the window has the keys); DDM's windows on the desktop: `desk` (what waits, what is told of together), `when_done` (the end once everything is done, the computer kept awake), `closing` (DDM's end), `small_window`, `show_key`; `settings_file` (settings exported and imported), `siterest.rs` beside `app.rs` (sites whose bot check refused rest), `clipboard_links`, `grab_magnets` (Link grabber's magnet links), `open_tabs` (the links of the browser's open tabs in one Link grabber); `tests/`. Each is an `impl App` block with the types and helpers that go with it |
| `crates/app/src/winui.rs` (the controls) | `fonts`, `surface` (right to left), `paint`, `text`, `paragraph`, `bars`, `rows`, `picks` (several rows chosen and dragged), `flat` (buttons with a drawn sign), `aside` (the keys while a menu is open over a text box), `edit`, `combo`, `buttons`, `checks`, `keys`, `a11y`, `naming` (what a screen reader calls a box: the caption beside it), `wheel`, `pick`, `tabs`, `caption` (`eras`: the era themes' title bars), `tests` (`rtl`, `layout`, `lists`, `controls`, `sentences`, `source`: the checks over the app's source files); the theme's colours stay in `winui.rs` |
| `crates/app/src/chrome.rs` (the main window's chrome) | `icons`, `menu_bar`, `popup` (popup menus: `labels`, `keys`, `window` (a menu's own window, its size and place), `level` (one level drawn and answered), `list` (a drop-down's list, in line with its box)), `toolbar`, `toolbar_keys` (the toolbar from the keyboard), `alt` (Alt alone), `categories`, `tests` |
| `crates/app/src/progress.rs` (a download's progress window) | `window` (the window itself: its viewport, title bar and frame, what its ×, Minimize and Escape do), `body` (under the title bar: the tab page, the bar, the buttons, the details), `tabs` (the tab strip, the tabs hidden and shown again), `glide` (the bar's glide), `status`, `rename` (the deferred rename's state), `limits` (Speed Limiter, on completion), `torrent` (a torrent's tabs), `table` (their tables, rows made only when shown; the Torrent files window's too), `connections`, `networks` (the internet connections it goes over), `share` (a finished torrent's sharing), `tests` |
| `crates/app/src/options.rs` (Options) | one module per page (`general`, `file_types`, `save_to`, `downloads`, `connection`, `proxy`, `logins`, `accounts`, `sounds`, `regional`, `archives`, `remote`, `ed2k`; parts of them: `safety` (Virus checking's), `logins/edit`, `lan` (LAN Boost), `remote_state` (each paired device's state in words)), `sub` (the windows over it), some of them files of their own (`sites`, `networks`, `phones`, `aria2`, `menu_items`), `controls` (the pages' own controls) |
| `crates/app/src/network.rs` (the connection: metered, Leave room for other apps, the data plan, Why is it slow?) | `metered` (the system's connection cost, watched), `probe` (a TCP handshake twice a second to the download's server, else the gateway or DNS server: the round trip and its queueing delay), `backoff` (the delay-based controller of DDM's total speed), `plan` and `usage` (cheap hours, caps, `network.json`), `gate` (which downloads wait, and why), `diagnose` and `sample` (the findings from the engine's measurements, the quick sample connection), `why` and `asks` (their windows), `connect` (Why doesn't it connect?: `look` asks, `words` says, `certificate` allows a server's own certificate), `tests`; the main window's side is `app/network.rs` and `app/why_slow.rs` |
| `crates/app/src/networks.rs` (several internet connections at once) | `adapter` (one adapter as the system lists it: its kind, its stable id, whether it can be used), `watch` (the list read again at each change, the self-test, `MDM_TEST_NETWORKS`' made-up ones on 127.0.0.2 to .4), `saved` (the settings), `plan` (pure: what is used, what isn't and why, the warnings, the colours), `shown` (for the progress window), `words`, `alone` (the command line's `--networks`), `tests`; the adapters are read in `win32/adapters.rs` and `unix/adapters.rs`, the app's side is `app/networks.rs`, its windows `options/networks.rs`, `progress/networks.rs` and `dialogs/file_info/networks.rs` |
| `crates/app/src/scheduler.rs` (the Scheduler) | `schedule` (a queue's Schedule tab), `files` (Files in the queue), `limits` (Download limits), `plan` (Data plan), `naming` (New queue), `pickers` (the time and date pickers, the calendar), `tests` |
| `crates/app/src/dialogs.rs` (the small dialogs) | `viewport` (each dialog's window), `add_url`, `file_info` (`place`: Save As's place on the disk; `lookups`: the probe, a Metalink; `page`: a web page's files for Link grabber; `room`: the drive's room; `networks`: the connections it goes over; `preview` and `zipdir`: a ZIP's list read before it downloads; `dialog`: the window drawn), `complete`, `complete_many` (several finished at once), `places` (where each window was, kept for the next time), `sized` (windows made larger), `taken` (a name another file has), `outside` (windows asked for from another program, to the front on Linux and macOS), `speed`, `turn_off`, `confirm`, `list_trouble` and `list_copies` (a download list that was damaged, its earlier copies), `phone_ask`, `phone_file` and `search_ask` (a paired phone's files and questions), `pair_ask` (another DDM asks to pair), `files`, `folders`, `tests` |
| `crates/app/src/model.rs` (the download list's data) | `category` (the categories, their file types and folders), `item` (`Item`: a row, what the list shows of it, addresses), `job` (`Job`: what runs a download; a video's and a gallery's choices), `live` (`Live`: a running download's speed, what came over the network, `Item::poll`), `request` (a download's own User-Agent and headers), `saved` (what the list writes of it), `format` (times, sizes, speeds, time left), `find` (a row by its number, at once in a list of any length), `tests` |
| `crates/app/src/list.rs` (the download list) | `columns` (the columns' fixed data slots, titles, IDM's defaults, the least widths), `mark` (the State column's picture), `font` (View → Font), `state` (`ListState`: what the list keeps between frames, the columns shown or hidden), `layout` (`Layout`: the part saved with the list, older layouts read back), `rows` (`Row`, `Rows`: each row made only when drawn), `filter` (column filters and their box), `view` (`show`: one frame laid out in `Frame`, then the header, the rows, the scroll bars, the pointer, in order), `header` (resize, move, sort, the funnel; the headers drawn), `body` (the rows scrolled, exposed to screen readers, painted), `keys` (a list view's keys, type-ahead), `mouse` (clicks, the context menu, the selection box), `tests` |
| `crates/app/src/sitegrabdlg.rs` (Site grabber) | `frame` (each page's heading, the buttons, the move from page to page), `setup` (the template, start address and login; where the files go), `explore` (how far to explore and what to collect; the page shown while it explores), `files` (the files found: filters, the list, the queue), `words`, `menu` (what the rest of the app shows: the tree's node, a project's menu, the empty list), `tests` |
| `crates/app/src/grabber/` (Link grabber's links) and `crates/app/src/grabview/` (its window) | the model: `link` (one link), `pages` (pages and folders given to it), `tabs` (the browser's open tabs), `videos` (a page of videos), `named` (names for files whose own say nothing), `lookup` (names and sizes asked of the servers), `disk` (files that are there already), `search`, `shown` (the list, made again only when something changed), `sample`, `tests`; the window: `chips` (a button per kind), `list`, `rows` |
| `crates/app/src/refresh.rs` (Refresh download address) | `expiry` (which failures an expired link explains), `page` (looked for by itself on the page it came from), `matching` (which waiting download a new link is), `probe` (a look at a new link), `ask` (its windows), `tests` |
| `crates/app/src/torrentdlg.rs` (Add torrent) | `lookup` (a torrent looked up), `body` (the window's controls), `tree` (its files), `quick` (each said in a few words, Quick select), `find`, `naming`, `film` (what it is, beside its files), `quiet` (a film of the Movies page), `trackers`, `settings` and `more` (Torrent settings), `tests` |
| `crates/app/src/torrents.rs` (torrents running, crates/torrent) | `host` (the app's one session), `run` (`Run`: one torrent's download), `spec` (`TorrentSpec`: what the list keeps of it), `kept` (the .torrent files), `rest` (its place in the queue given up while nobody sends), `lonely` (trackers for the ones nobody shares), `scrapes`, `blocklist`, `watched` (the watched folder), `tests` |
| `crates/app/src/postdlg.rs` (Download a post) | `look` (looked up beside the window), `list` (the checklist), `add` (one download per item), `tests` |
| `crates/app/src/tray.rs` (the notification-area icon) | `icon` (`Tray`: the icon and its menu, kept up to date, its commands), `picture` (the mark and the running downloads' bar), `words` (the tip, the menu's names), `watch` (Windows' shell asked on a thread of its own), `tests` |
| `crates/app/src/renderer.rs` (what draws the windows) | `plan` (which way is tried first and why; the adapter), `failure` (a start that never drew, remembered), `first_frame` (the first frame's clock), `gpu` (eframe's wgpu for the system's API), `hooks` (what eframe asks and tells of each window), `lost` (the graphics card lost while DDM runs), `tests` |
| `crates/app/src/secrets.rs` (the keychain) | `vault` (references opened, secrets written off the window's thread, confirmed, swept), `memory` (keychains for tests), `tests` |
| `crates/app/src/settings.rs` (the settings, saved with the list) | the root keeps the `Settings` struct whole (one serde type: its fields' order is the file's); `defaults` (IDM's defaults, the browsers Options lists), `migrate` (what an older DDM saved, read as this one means it), `merge` (a dialog's changes put into the live settings), `account` (a debrid account), `disk` (`for_disk`: the secrets to the keychain), `sealed` and `sealed_logins` (secrets sealed on disk), `downloads` (connections, logins, the speed limit, copied links, archives), `categories` (each category's folder), `proxy`, `dns`, `sites` (what one site is asked with), `site_cookies` (a login by cookies), `torrents`, `ed2k`, `own_net` (DDM's own downloads through the user's proxy, DNS and adapter), `history` (the drop lists), `tests` (with `fixtures/`: a settings file as 2.0.1 saved it) |
| `crates/app/src/theme.rs` (the look: the mode, the active theme, egui's visuals) | `fonts` (the system's fonts for each script, smooth or classic text), `faces` (a font collection's plain face), `usable` (whether a font file can be drawn with), `fallback` (fonts for other scripts, loaded on demand), `tests` |
| `crates/app/src/palette.rs` (a theme) | `roles` (`Palette`, `Metrics`, the segment bar), `controls` (`Controls`, `IconStyle`), `tests` |
| `crates/app/src/desk.rs` (DDM's windows on the desktop) | `hold` (windows that open by themselves wait while the person can't use them), `finish` (what finished meanwhile, told of together, and "Later"), `when_done` (what comes once every download is done), `awake` (why the computer stays awake), `back` (a window brought back, until it settles); pure, the app's side in `app/desk.rs` and `app/when_done.rs` |
| `crates/app/src/smallwin.rs` (the small window of the running downloads) | `follow` (which downloads it lists, and how long one that stopped stays), `row` (one download drawn) |
| `crates/app/src/listpane.rs` (the details pane), `linkfile.rs` (link files: `.url`, `.desktop`, `.webloc`), `hotkey.rs` and `hotkeydlg.rs` (the keys that show or hide DDM, the window that takes them), `ending.rs` (the session's end, heard on every system), `ownfiles.rs` (DDM's own programs looked at once at its start: one an antivirus took away is named), `space.rs` (whether a download has room where it is to go, its drive asked off the window's thread), `trash.rs` (the system's bin, for every file DDM sends there) | a file each |
| `crates/app/src/settingsfile.rs` (DDM's settings as a file) | `names` (what each setting is called and where it is, or why it stays out: a test asks it of every one), `joined` (lists taken over entry by entry), `address` (an address without the password or key it carries), `lock` (the passwords, sealed with one the person chooses), `tests`; its windows are `settingsdlg.rs` (export) and `settingsdlg/review.rs` (what would change, to tick) |
| `crates/app/src/store.rs` (the download list on the disk) | `read` (read at the start, a damaged one entry by entry), `copies` (a copy a day), `tests` |
| `crates/app/src/extension.rs` (the browser extension on this computer) | `found` (the browsers and their extension, looked at beside the window), `status` (what is said of each), `words`, `list` (their rows), `setup` (the registration), `test_window` (Test browser integration), `safari` |
| `crates/app/src/launch.rs` (programs started and waited for) | `blocking` (work that may wait, off the window's thread), `line` (jobs a few at a time), `spawner` (threads started by a thread kept for that) |
| `crates/app/src/help/` (the Help menu) | `about`, `check` (is there a newer DDM), `tries` (asked again when no answer comes), `panel` and `marks` (the update window); a version's notes are `crates/app/src/notes/`: `layout`, `view`, `whats_new` |
| `crates/app/src/update/` (updating in place) | `job` (fetched, checked, put in place), `apply` (`windows`, `linux`, `macos`, `admin`), `cut` (one cut off half-way), `restart` (what the next start is told), `installed` (this copy among those Windows lists), `rate`; the files' side is `crates/tools/src/update/`: `download`, `place`, `aside` |
| `crates/app/src/themefile.rs` (theme files) | `parse` (a file's values onto the theme it inherits), `export`, `add` (a file copied into the themes folder), `tests` |
| `crates/app/src/themeicons.rs` (a theme's icons) | `sets` (the built-in sets and a theme folder's own), `recolour` (one-colour icons inked), `tests` |
| `crates/app/src/win32.rs` (Windows' calls) | `own_windows`, `frame`, `caption`, `animate` (Windows' animation for a title bar of ours), `tray`, `icons`, `popup`, `drag_out`, `moved_files` (where files dragged out with Shift went), `bin` (the Recycle Bin, and only it), `system`, `taskbar`, `registry`, `shell`, `shell_open` (a file, folder or address handed to its program), `startup`, `process`, `keychain`, `power`, `look` (the light or dark mode, accent and contrast colours DDM follows, read beside the window), `text`, `ole`, `netcost` (the connection's cost, the gateways and DNS servers), `open_with` (the Dannex Player in Default apps), `torrent_assoc` (who opens .torrent files and magnet links; DDM in Default apps for them), `ed2k_assoc`, `player` (the Dannex Player's window and its line), `installed` (where the setup put DDM), `memory`, `firewall` (its rules, read only), `wifi` (the Wi-Fi's signal and link rate, "Why is it slow?"), `adapters` (every adapter with its addresses, gateways and DNS servers; a socket held to one), `busy` (a program full screen, a presentation, the computer locked), `session` (Windows ending the session), `place` (a window's place in the screen's own pixels), `screens` (the windows brought back when a monitor goes), `sized` (the frame of a window that can be made larger), `hotkey` (the keys that show DDM) |
| `crates/app/src/unix.rs` (Linux's and macOS's calls) | `startup`, `process`, `player`, `browser_host` (the browsers' native host registered), `browsers` (the default one, those installed), `shell`, `files` (where a download came from, the Trash, renames that never replace), `tray`, `own_windows`, `torrent_assoc` (who opens .torrent files and magnet links: xdg-mime), `ed2k_assoc`, `memory`, `proxy` (the system's configuration script), `window_system` (Linux: X11 or Wayland, the libraries they need), `look` (the desktop's dark or light, accent and contrast), `theme_settings` (Linux: the theme settings when the portal can't say), `icons`, `system`, `keychain`, `power`, `netcost`, `wifi` (Linux: the kernel's wireless table), `adapters` (the network adapters, their gateways and DNS servers), `busy`, `session` and `hotkey` as on Windows, `screens` (the screens' places), `dock` (the progress on DDM's icon), `reopen` (macOS: DDM opened again), `open_events` (macOS: files and links handed to DDM) |
| `crates/engine/src/download.rs` (one download) | the API: `options`, `error`, `events`, `handle`, `probing`; how it runs: `clients`, `connections`, `nets` (over several internet connections: `begin`, `net` (one network's state), `lane` (one connection), `room` (how many more), `gain`), `race` (the last parts), `first` (the first request), `plan` (a fresh download to the planner), `mirrors` (its sources), `multi` (other servers: the search, moves, the end's checks), `resume`, `repair` (verification and repair), `transfer` (one connection's work), `number` (how many connections, changed as it runs), `turns` (a server's few connections shared by the downloads), `pace` (how fast each goes), `partial` (servers that hold only parts), `copies` (one file on several servers of a site), `single` (a file that comes on one connection), `coded` (an answer compressed for the way), `held` (what waits for the disk), `beside` (long sums off the runtime's threads), `reading` (a file read while it comes), `pages`, `playlist` (a video stream's playlist where a file was asked for); `tests` |
| `crates/engine/src/net.rs` (the way out) | `system_proxy` (the system's own proxy setting), `sockets` (the sockets that wait for others, held to the chosen network adapter); beside it `dns.rs` with `resolver` (a client's names: its fixed addresses, its DNS, its network, IPv4 or IPv6) |
| `crates/engine/src/planner.rs` (which bytes each connection fetches; no I/O) | `ordered` (a file played while it comes), `race` (the last part, over several networks), `within` (a server that holds only parts), `tests` |
| `crates/engine/src/naming.rs` (a file's name) | `types` (its type in its name), `titles` (a page's title made a name), `bare` (whether a title names anything), `parts` (where an unfinished download keeps its files) |
| `crates/engine/src/dns.rs` (names) and `tls.rs` (certificates) | `dns`: `resolver` (behind each of a download's clients), `tests`; `tls`: `fault` (what is wrong with one), `shown` (one looked at without trusting it), `allowed` (those a person allowed), `tests` |
| `crates/engine/src/sites/` (sites whose links aren't the file's address) | `gdrive`, `gofile`, `wetransfer` |
| `crates/engine/src/remote.rs` (a file on a server read in parts, for a ZIP's list and its single files), `carry.rs` (an unfinished download as one file: what came in and its state, packed and unpacked) and `relocate.rs` (an unfinished download moved to another folder or drive with its state) | no submodules; the app's sides are `zippick.rs` and `app/carry_cmds.rs` |
| `crates/app/src/extractq.rs` (finished archives, one at a time) | `testing` (the test of one that isn't extracted, and the mending of a ZIP), `tests` |
| `crates/engine/src/sources.rs` (other servers with the same file) | `links` (headers), `networks` (mirror networks' lists, hash files), `known` (this DDM's other downloads), `fetch` (redirects walked again, small texts), `probe`, `proof`, `schedule`, `discover` (one download's search, and the candidates named later), `live` (for the progress window); `crates/engine/src/sharing.rs` (a running download's file as another DDM reads it), `planner/within.rs` (work inside what a server holds, and around it) |
| `crates/lan/src/lib.rs` (LAN Boost) | `pair` (`protocol`, `answer`: the responder, `start`: the initiator, `limit`: each network's hellos), `discovery` (`packet`, `socket`, `nearby`), `serve` (`find`, `have`, `file`), `finder` (and `Watch`: a peer's parts), `catalog` (what is offered, matching), `peers`, `keys`, `ranges` |
| `crates/remote/src/http.rs` (the remote control's web server) | `assets` (the page's own files), `files` (a download's file), `uploads` and `outbox` (files from and to a paired device), `offered`, `shared` (a link shared from a phone), `search`, `reach` (where this DDM is found) |
| `crates/torrent/src/session.rs` (the torrent session) | `start` (as Torrent settings say), `metadata` (a file list without a download), `files` (what is downloaded and where), `control` (paused, its order, its limits), `read` (what it holds now), `kept` (a finished torrent's pieces), `saved` (looked at before a restore), `share`, `ports`; a torrent's files by their names are `crates/torrent/src/media.rs`: `episode`, `subtitles`, `picks` |
| `crates/search/src/dht.rs` (the DHT client) and `index.rs` (the index on this computer) | `dht`: `rpc`, `table`, `walk` (nodes asked for samples), `lookup` (a torrent's peers), `serve` (other nodes answered); `index`: `schema`, `write`, `query`, `search`, `readers`, `bench` and `synth` (measured with made-up torrents), `tests` |
| `crates/ed2k/src/download.rs` (one eD2k download) | `run`, `sources`, `meter` (speeds), `finish` (the whole file's hash) |
| `crates/app/src/subscriptions.rs` (Tasks → Subscriptions…) | `source` (what an address follows), `model` (options, entries, problems), `store` (`subscriptions.json`, the archive, what a check's answer takes), `check` (one check: `fetch` by HTTP with ETag and Last-Modified, `feed` for RSS, Atom and iTunes tags, `listing` for the video tools' flat lists), `schedule` (when, backoff, at most six at once and two per site), `naming`, `window`, `edit`, `sample`, `tests`; the app's side is `app/subs.rs` (checks, notifications, the windows' asks) and `app/subs/items.rs` (items into the list and the main queue, followed to their end, "keep the last N") |
| `crates/tools/src/video.rs` (the video helper) | `subtitles` (what is asked: languages of a looked-up video, or ones wanted on any, settled once its page is known), `pace` (a site's translations asked for one video at a time, and not while it refuses them all), `settle` (the ones refused asked again, what stands in for a translation, what is missing at the end), `lookup`, `choice` (the formats taken), `take` (the whole video, a part, a broadcast) and `parts` (a file per chapter), `watch` (the media servers looked at), `files`, `supervise`, `meter`, `by_engine`, `direct_run` (a stream DDM read, downloaded with no video helper; a download that goes on with the streams its last run kept, before the video helper is asked), `record`, `on_air` and `recorded` (a live broadcast: recorded, gone on with, made into a file), `finish` (a run's file made by DDM itself), `extras` (chapters, a cover), `indexed` (a fragmented film given its list of pictures), `captions`, `failure` (why it failed, for the app to say plainly), `tests` (a folder: `files`, `live`, `meter`, `subtitles`, `lookup`, `job`) |
| `crates/tools/src/direct.rs` (a stream the browser loaded, read and downloaded by DDM itself) | `asked` (the browser's Referer, Origin, User-Agent and cookies for each request), `fetch` (a manifest or playlist, by hand through its redirects), `hls` (master and media playlists), `dash` (templates by number or time, lists, single files), `given` (the manifest as the browser read it), `captions` (the subtitles it lists), `offer` (the choices and the formats a selector takes), `plan` (`Saved`: the streams a download keeps, and what makes its file of them), `finish` (one stream named for what it holds; the joining and converting helper joins a picture and its sound, or converts the sound), `run` (a kept download run; the stream asked for again when its addresses die: its manifest, then the page), `tests` |
| `crates/tools/src/pieces.rs` (a stream's pieces through DDM's engine) | `list` (an HLS media playlist read as hlsnative reads it, DASH's pieces), `ask` (one request, by DDM or the way a browser connects), `browser` (its cookies), `coded` (an answer compressed though not asked for), `content` (decryption; a piece taken by what it holds, a picture's header off, a page refused), `saved` (the list and its keys kept with the pieces, `list.json`), `run` (the connections and their queue: a failed piece waits, the network waited for up to `PATIENCE`, the list asked again, the join; `fetch`, `missing`, `relist`, `joined`), `tests` |
| `crates/tools/src/gallery.rs` (the gallery helper) | `install` (its releases, what each accepts, installing it), `ask` (its arguments, the browser's context), `output` (its lines read), `for_engine` (which listed files DDM's engine takes, and where), `shared` (what a run shares with its job), `job` (`GalleryJob`), `run` (the run's own thread), `fetch` (the engine's downloads of the files), `tests` |
| `crates/tools/src/post.rs` (a post's photos and videos) | `look` (both helpers asked at once), `gallery_items`, `video_items` and `page_items` (what each found, and the page itself), `merge` (put together), `item`, `share` (phones' short links), `title`, `tests` |
| `crates/tools/src/convert.rs` (a finished file converted) | `media` (what it holds), `plan` (copied or encoded), `encoders` (the graphics cards'), `run` (its progress), `place` (the new file under its name) |
| `crates/tools/src/proc.rs` (the helpers' processes) | `network` (the route, DNS and proxy, the relay), `cookies` (the browser the video helper reads cookies from), `lookup` (the video helper's JSON look-up, again without cookies or as a browser when refused), `browser` (`FromBrowser`, the cookie file), `command` (a helper's command line in layers), `environment` (the PATH it walks, the JavaScript runtime), `child` (`Spawned`, `spawn`, `output`), `reading` (a helper's output), `group` (Linux and macOS: it and all it starts, ended whole), `place` (the folder it runs in), `roots` (the certificates it checks with), `youtube` (what the page knew, handed on), `tests` |
| `crates/tools/src/lists.rs` (lists by their address) | no network: the playlist a video is played from, a channel and its pages, whether a link is a video's page or a list's, and what makes two addresses the same video; the lists themselves are read by `playlist.rs` (`Listing`, and `Counts`: how many videos each of a channel's playlists has) |
| `crates/tools/src/resolve.rs` (a page's video and its choices) | `info` (the video helper's JSON look-up read), `subtitles`, `captions` (the translations given the address the page's own player asked for captions with), `lookup`, `audio` (the sound-only choices and conversions), `offer` (`choices` and their selectors), `select` (a selector taken on the page by DDM), `kinds` (pictures and sounds told apart), `types` (a file's type when its address says none), `tests` |
| `crates/tools/src/streams.rs` (a video's streams through DDM's engine) | `formats` (the video helper's formats, the plan), `link` (`StreamLink`), `engine` (`Engine`, `Current`, the progress), `download` (`fetch`), `in_pieces` (HLS and DASH pieces), `wait` (an address good only from a moment on), `tests` |
| The fake video helper's folder in `crates/tools/tests/` (the fake and its checks, one program) | `main` (the role the program plays), `fake` (the fake itself), `harness` (a download driven against it), then the checks: `job`, `list`, `subtitles`, `engine`, `pieces` |
| `crates/cli/src/lib.rs` (the command line) | each command a type deriving clap's `Args`, with its `run`: `download` (`get`, `resume`, the options they parse), `watch` (a download followed in the terminal), `install`, `gallery`, `video`, `playlist`, `post`, `torrent`, `ed2k`, `remote` (the automation API's commands), `way` (the network adapter they go out on), `tests`; `lib.rs` keeps the public API, `Cmd` (each command's help) and the dispatch |
| `crates/labserver/src/server.rs` (the lab HTTP server) | `routes` (every route, in one place), `log`, `state` (`Config`, `Shared`), `help` (the index page), `links` (`/redirect`, `/hop`), `slots` (`max_conns`), `clients` (faults by the client's address: a line of its own), `files` (`/gen`, `/files`, `/form`), `query` (a file's query and the headers it shapes), `tls`, `serve`, `transfer`, `tests` |
| `crates/labserver/src/players.rs` (the players lab) | `catalog` (its pages, and what DDM should make of each), `media` (what they play, on another host) |
| `crates/app/src/library.rs` (the Library: finished videos and music, Continue watching) | `naming` (shows, episode titles, films and years, albums from names and folders), `probe` (what a file holds, read from its header), `media` (one file: its player key, what it is), `scan` (a finished download's files: a torrent's from its kept .torrent), `shelves` (Continue watching, Series with each show's next episode, Movies, Music, Recently added; what plays after a file), `worker` (its own thread: only new or changed downloads scanned, files gone left out, the watched marks written into the player's memory, a snapshot each change), `grab` and `thumbs` (frames and covers from the joining and converting helper in the background, cached in `library/thumbs`, a few hundred textures kept), `layout` (a page's blocks and heights: only those in view drawn), `header` and `filter` (the All view: kinds, words, order), `view`, `detail`, `tile` (drawing), `menu`, `words`, `sample`, `tests`; the app's side is `app/library_cmds.rs` (its tree node, its view in the list's place, Play with the player) |
| `crates/tools/src/subtitles_find.rs` (Find subtitles' sites and matching) | `hash` (OpenSubtitles' moviehash: the size and both 64 KiB ends), `name` (a release's name read: title, year, episode, group, source), `langs`, `rank` (synced first, then language and release; whether one is clearly right), `gestdown` (keyless, series), `opensubtitles` (the person's own key and login), `http` (DDM's connection, limits, 429s), `search` (the sites in parallel, each within its time), `cache`, `archive` (a zip's or gzip's subtitle file only), `text` (to UTF-8; SRT, ASS and VTT only), `save` (beside the video, never over the person's own), `tests` |
| `crates/app/src/ed2k.rs` (eD2k downloads, crates/ed2k) | the root (`Ed2kSpec`: a row's whole link; the Status column's and File Properties' words), `host` (the one client, made at the first eD2k download with Options → eD2k's settings and stopped a minute after the last; server lists fetched), `run` (`Run`: a running download, its `View` read as the engine's `Snapshot`: ranges as segments, peers as connections, a queue place as `ConnStatus::Queued`), `tests`; the main window's side is `app/ed2k_cmds.rs` (a link handed over: a file's an address, a server's or a server list's added to the servers; a download started), the settings' `settings/ed2k.rs`, the system's handler `assoc.rs` with `win32/ed2k_assoc.rs` and `unix/ed2k_assoc.rs` |
| `crates/app/src/search.rs` (torrent search, crates/search) | `service` (the index, the DHT and the crawl on the runtime: started, paused for a metered line, the data plan's cap or downloads, stopped; searches, lookups and swarm checks answered; the window reads what it last said), `view` (the search box searched as typed, the results kept live), `sources` (indexers the person runs, the Internet Archive), `release` (what a torrent's name says), `remote` and `lane` (a paired phone's searches), `states` (nothing to show, and why), `filters`, `results`, `details`, `saved` (the searches that tell of new torrents), `setup` (its page: the switch, its limits, Clear; `setup_cards`, `setup_sources`), `menu`, `words`, `sample`, `tests`; the main window's side is `app/search_cmds.rs` (its tree node, its view in the list's place, Add torrent and Watch now with a result, its traffic in the data plan's usage) |
| `crates/app/src/films.rs` (a torrent's film, crates/films) | `about` (what a torrent is, from its names alone), `names` (every title a name may mean, the likeliest first), `find` (those titles asked for in turn until one is surely the film: no picture rather than a wrong one), `card` (one film's look-up, by itself unless Movies' settings turn it off, never for a private torrent; Add torrent's column), `held` (the cards of torrents outside Add torrent, by hash or name), `beside` (the same in little: Search's details, the list's details pane), `service` (the questions off the window's thread), `pictures` (their textures), `draw`, `settings` (Movies' settings window) |
| `crates/app/src/movies.rs` (the Movies page) | `rows` (the shelves: Continue watching, Watch later, free to watch, popular), `view`, `tile`, `film` (one film's or series' page), `later` (Watch later, `movies/later.json`), `words`; the main window's side is `app/movies_cmds.rs` |
| `crates/app/src/player/` (the Dannex Player, a program of its own driven over its JSON line) | `args` (how it starts), `session` and `ipc` (its line), `talk` (what it says and what DDM answers: `talk/subs`, `talk/tracks`, `talk/waits`), `patience` (how much to have before it goes on, by how fast the film comes), `parts` (the parts downloaded, for the bar), `peek` (the pictures along the bar), `server` (a torrent's or a running download's bytes on 127.0.0.1), `memory` (places, tracks, its settings), `playlist`, `found` and `install` (the player as installed, kept current), `web` (an ordinary download played as it comes); `watch` and `cache` (what Watch now keeps, and for how long); `controls/*.lua` (everything drawn over the picture); `e2e` (the real program driven off the screens); the main window's side is `app/player_cmds.rs` and `app/watch_cmds.rs` |
| `crates/app/src/subfind.rs` (Find subtitles…: the list's right-click, D in the Dannex Player) | `target` (which video; its hash from the disk or a torrent's first and last pieces; saved subtitles in a torrent's next play), `job` (the search and the pick on the runtime, saved, loaded into the playing player with `sub-add`), `window`, `account` (the person's OpenSubtitles key), `prefs` (`subtitles/subtitles.json`; the key and password in the keychain), `sample` (`/show subtitles:sample`), `tests`; the main window's side is `app/subfind_cmds.rs`, the player's `Event::FindSubs` and `Order::AddSub` |
| `crates/app/src/videodlg.rs` (Download video) | `state` (opening it, the video and its choices, what it adds), `body` (the page's form), `single` (the browser's one choice, subtitles), `part` (From and To), `sound` (which languages), `lookup` (the video helper's look-up, keeping the video helper current), `whole` (the line that says the video is in a playlist, one click from the whole of it), `buttons` (its rows of buttons, with room beside long labels), `words` (failures in plain words, labels), `tests`; a list's own page is `crates/app/src/playlistdlg.rs`: `channel` (a channel's playlists and all its videos as rows), `picks` (the qualities), `options` (subtitles, numbers, Keep it up to date), `rows` (the checklist), `tests` |
| `crates/app/src/lists.rs` (whole playlists and channels) | the root (`playlists.json`: the lists still to be read, which go on after DDM was closed; each list followed to its last video, to say once what came without its subtitles; what was downloaded), `window` (Adding the videos), `tests`; the app's side is `app/lists_cmds.rs` (the videos into the list of downloads, one list read at a time, what is there left out, the subscription Keep it up to date makes) |
| `crates/app/src/sublangs.rs` (subtitle languages for videos not looked up yet) | the drop-down of a playlist's window and of Options → Regional (`SubsPick`), and the window with every language and its search box (`LangList`), which a single video's window uses too |
| `crates/nmhost/src/main.rs` (the native host) | `wire` (the messages), `caller`, `answer`, `menu` (the video button's menu), `deliver` (to the app), `port` (the extension's open port: messages by id), `link` (the open line to the app, its pushes, or a connection per command for an older app), `register`, `win32` (its Windows calls), `tests` (with `tests/video`, the video button's questions, and `tests/messages`; `crates/nmhost/tests/port.rs` runs the host against a fake app) |
| `crates/debrid/src/lib.rs` (debrid accounts) | the services' modules (`realdebrid`, `alldebrid`, `premiumize`, `torbox`), `cache` (torrents a service has already), `torrents` (a torrent through the service: `answers`, `files`, `play`), `stream` (a link read as a player asks), `http` (the client, each service's budget; `Http` re-exported), `session` (an account signed in: its token, its calls), `signin` (sign-in by code) |
| `crates/sitegrab/src/crawl.rs` (a grab running) | `fetch` (the context its requests share, a job fetched), `explore` (pages level by level, links followed or collected, the files' sizes); `folder.rs` reads a folder of files whole for Link grabber, the folders in it too, each kind of place in `folder/` (`index`: "Index of" pages, `drive`, `github`: releases, `hub`: Hugging Face; FTP's is the engine's); `offline.rs`, `crates/ipc/src/browsers.rs` and `capture.rs` keep their tests in `<module>/tests.rs` |
| `crates/sitegrab/src/folder.rs` (a folder of files by its address) | `index` ("Index of" pages), `drive`, `github` (a release's files), `hub` (a repository of models or data), `tests` |
| `crates/engine/tests/e2e/main.rs` (the end-to-end test, `--test e2e`) | the shared helpers in `main.rs`; the tests by subject: `connections`, `checksums`, `ranges`, `resume`, `redirects`, `disk`, `speed`, `links`, `number`, `redownload`, `remote` |
| `extension/background.js` (the extension's background) | plain scripts in `extension/background/`, run in order in one scope: `core`, `native`, `remote`, `status`, `copies`, `rules`, `requests`, `tab-media`, `sent`, `in-frame`, `cookies`, `proxy`, `capture`, `opened`, `firefox-answers`, `menus`, `start`, `messages`, `lookup`, `youtube`, `page-data`, `played`, `toolbar`, `main`. Chromium's service worker (`background.js`) imports them; Firefox's and Safari's manifests list them; `tools/extension/test.mjs` and `check-pack.mjs` keep the three lists the same |
| `extension/video.js` (the button over videos) | its parts in `extension/video/`, which the three manifests load before it, in order: `address`, `qualities`, `look` (plain code and data), then `dock`, `place`, `ahead`, `picks`, `soon`, `whole` (a playlist's half of the button, and the button on a playlist's own page), each made once by video.js with its context (`ctx`: its state through accessors). Each part is a closure of its own, so a copy injected again into an open page declares nothing twice |
| `extension/pagedata/` (a listed site's own API answers, not in Safari's copy) | registered by `background/page-data.js` only on the sites the app lists (`mdm_ipc::page::sites`): `hook` (in the page's own world, at its start: the answers its patterns name, a copy read beside the page, JSON only, within a size), `find` (the streams an answer names, tied to the post or video around them), `read` (in the extension's world: the patterns given to the hook, what it read passed to the background, which keeps it in memory with the tab's media) |
| `tools/extension/test.mjs` (the extension's logic checks) | one module per area in `tools/extension/test/`, each running its checks as it is imported, in the runner's order: `parts`, `capture`, `toolbar`, `copies`, `requests`, `players`, `video-messages`, `tab-media`, `video-page`, `video-menu`, `page-data`, `proxy`, `refusals`, `page-scripts`, `options-general`, `status-page`; `harness` (the fake browser, its servers, set with `serve()`) and `helpers` are what they share |
| `tools/extension/e2e.mjs` (the extension in real browsers) | its notes, the helpers other scripts import (re-exported), and the start; the run in `tools/extension/e2e/`: `base`, `chromium`, `firefox`, `app` (the test instance, another DDM), `windows`, `button`, `feeds`, `options`, `sites`, `proxy`, `cases/` (`downloads`, `players`, `media`, `streams`, `catching`, `pagedata`, `lists` (whole playlists), `playerslab` (the lab's players lab, every page in each browser), `extension`, joined in order by `run`), `host`, `run`. What `run()` learns as it starts is set through setters (`setData`…), as a module can't assign another's binding |
| `tools/website/build.py` (the website's build) | the start (`main`); the build in `tools/website/sitebuild/`: `config` (paths, the release's facts, what the pages collect), `frame` (what every page shares), `people`, `help`, `pages`, `features`, `themes`, `finish` |
| `website/styles.css` (the site's one stylesheet) | its parts in `website/styles/`, which `sitebuild/finish.py` joins in order (`STYLES`) into the one `/styles.css` pages ask for: `tokens`, `base`, `home`, `inner`, `download`, `features`, `narrow` |

### Themes

Every colour and size a control is drawn with comes from the active theme (#45). A theme is a
light and a dark palette, metrics, control styles and an icon style (`palette.rs`):

- **Palette roles.** `palette.rs` declares each role with a stable key (`"button.hot"`,
  `"list.row"`, `"caption"`…), a description and the classic look's light and dark values,
  written out (the classic look isn't derived). The shared painters (`winui/`, `chrome.rs`,
  `list.rs`, `scrollbar.rs`) read them through `theme::colors()` and `theme::metrics()` and decide
  each control's states from them; no painting code holds a colour of its own.
- **Derived palettes.** `derive.rs` makes a whole palette from a few seeds (background, surface,
  text, accent…), mixing every other role in OKLab and keeping WCAG contrast (4.5:1 for text, 3:1
  for edges); High contrast strengthens every edge on top. `native.rs` seeds the Native theme from
  the system's accent and contrast (Windows' settings, the freedesktop portal on Linux, macOS's
  accent).
- **Control styles.** `palette::Controls` names each control's shape (text boxes, check boxes,
  buttons, progress bars, scroll bars, the focus mark, the title bar); the style themes (Metro,
  Adwaita, Breeze, Luna, Aero, Aqua, Emerald) pick theirs, and on Windows DDM then draws the
  title bar itself (the `caption.*` roles).
- **Theme files.** `themefile.rs` reads TOML or JSON from the data folder's `themes` (one file,
  or `<id>/theme.toml` with icons beside it). A file names only what it changes; the rest comes
  from the theme it `inherits` (a built-in's id or another file, the classic look by default),
  down a chain in which a cycle is refused. Unknown keys are warnings, not errors. The built-in
  style themes are such files too, carried in the program (`crates/app/assets/themes`).
- **Icon sets.** `themeicons.rs` draws a theme's icons (named by what they're for: `tb-add-url`,
  `cat-music`…, SVG or PNG at 16, 24, 32 and 48 px, `-symbolic` ones inked in the text colour)
  where the classic look draws its own; a need the set lacks keeps the classic icon.
- **Toolbar icon styles.** View → Toolbar → Line style (the outlines, inked as the theme says), 3D
  style (DDM's own glossy pictures, `assets/icons/toolbar3d`, drawn by `tools/icon/toolbar_3d.py`
  at 16 to 64 px, the one for the size on screen; greyed by `icons.rs` when disabled) or the
  theme's own icons (a style theme's set: its default). A theme inking icons in one colour (High
  contrast) keeps its outlines.
- **Each theme's own choices** (`look.rs`). The settings keep, by theme id, the accent colour and
  the toolbar's icons chosen for it, taken back when it is picked again. The accent is laid over
  the theme as it is made active (`theme::set`, so a pywal or Native theme followed again keeps
  it): every role of the accent's hue family (OKLCh, within about 34°) takes the new hue and
  colourfulness, strong ones its lightness too; semantic roles (errors, warnings, success) stay;
  the accent, links and text on accent fills are then kept readable (`derive::readable`).
  View → Font → Compact / Comfortable rows (`look::Density`) add room to the download list's and
  Link grabber's rows.
- **The theme picker** (`themepick.rs`): every theme drawn as a miniature of the main window from
  its own palettes (both sides, in its accent), not by switching the active theme; theme files are
  read beside the window. Its choices run as the View menu's commands. `themefile::export` writes
  the active theme out whole (every role of both sides, sizes, control styles, icon style and a
  built-in icon set's name) on the classic look, so the file reads back the same anywhere.

Where a window puts its controls stays its layout. So do the icons
before file names (`fileicons.rs`): the Windows shell's system image lists, macOS Finder's
(NSWorkspace), the Linux desktop's icon theme (`xdgicons.rs`, shared-mime-info and the Icon
Theme Specification). Each type is looked up once per pixel size, on a background thread. Tango's
icons (bundled) stand in until the system's icon is ready, and wherever the system has none.

### Drawing

The windows are drawn with OpenGL (eframe's glow) or with the system's own graphics API through
eframe's wgpu, with that one backend only: Direct3D 12 on Windows (the default there), Vulkan on
Linux, Metal on macOS (choices there; OpenGL stays their default until real graphics cards have
tried them, #206). View → Draw with picks one, from the next start. One code path does it on
every system (`crates/app/src/renderer.rs`): when the chosen one can't start, the other one is
tried, so the windows always open. Every way's start is watched, and leaves a marker until its
first frame is drawn: a start that ends before it (a crash inside the driver), one whose first
frame doesn't come within 10 seconds (DDM then starts again), a graphics card lost twice in 10
minutes, or a freeze or crash the crash monitor finds inside the driver is remembered for that way
with its reason, which the menu shows (`renderer/failure.rs`). The next starts pass it over, the
software renderer being the last left; it is tried again after a week or a month, longer each
time it fails again, or when the graphics drivers changed (after an hour, when the first frame was
late because the computer was busy). eframe, egui_glow, winit and gpu-allocator are built from
copies in `vendor/`, each with a list of DDM's changes (`CHANGES.md`): a frame OpenGL can't draw is
left out and drawn again instead of ending DDM, and the software renderer reads its data from
ordinary memory.

View → Interface size (`scale.rs`, #262) is egui's zoom factor over the display's own scale:
every window is laid out in points, so it opens that much larger; one larger than the screen
scrolls.

### Data

The download list and settings are saved atomically to the data folder (`downloads.json`):
`%APPDATA%\dannexdownloadmanager\` on Windows, `~/.local/share/dannexdownloadmanager` on Linux,
`~/Library/Application Support/dannexdownloadmanager` on macOS, a `data` folder beside a portable
copy, or `DDM_DATA_DIR` (`mdm_ipc::data_dir`). The browser host reads the same file for the
capture rules, so a change in Options applies to the next captured download.

Sign-in secrets (debrid accounts, Sites Logins' and the proxy's passwords) live in the system's
keychain (`secrets.rs`, #44): Windows Credential Manager (`win32.rs`), the Secret Service on Linux
or the macOS keychain (`unix.rs`). The settings keep a `keychain:<service>/<scope>/<key>`
reference in their place, written only once the keychain has confirmed the secret; without a
keychain (or with a locked one, never unlocked for DDM) the secret stays in the settings as
before.

Downloads are safe by default (`safety.rs` and `safety/`, by responsibility: `motw` the marks,
`hash` and `worker` the fingerprints, `sniff` what a file really is, `vt` the reputation, `risk`,
`gate` and `warn` the warnings). Every downloaded file carries where it came from, as browsers
mark theirs: Windows' `Zone.Identifier` stream, macOS' quarantine and "Where from", Linux's
`user.xdg.origin.url`; a direct download's part file gets it before its first byte, and it is
looked at again once the file is complete and in place. Each finished file's SHA-256 is read on a
thread of its own at background priority (capped while downloads run, cancelled with its
download, resumed after a restart from the state saved with the list), its first bytes are
checked against its name, and with the user's own VirusTotal key programs and archives are looked
up by their hash within the free API's budget (the key in the keychain, as above). A file that
warns is held at `dialogs::open_file` until the warning's Open anyway.

The video tools (the video helper, and on Windows the joining and converting helper) live in the data folder's `tools` and are never
asked for (`autohelpers.rs`). The Windows setup and zips also ship them, with the Dannex Player,
in a `helpers` folder beside the programs (`mdm_tools::shipped`: `<tool>/<version>` and a
`current.json` naming the program relative to it, filled by the built program's
`--ship-helpers <folder>` in build.ps1); each tool uses the newer of the data folder's copy and
the shipped one, so the video helper's own updates still land in `tools`. Nothing DDM gets or
updates asks GitHub's API (60 requests an hour per address, shared behind one): a release's tag
comes from where `releases/latest` leads, its files from their fixed addresses, the joining
helper's build from its release's checksum list and the player's from the release's file list
page (a test guards it). Update now takes the light `-update` setup or zip, without the helpers,
on a copy that has them. The Windows setup runs the installed program with
`--install-helpers`, which gets what is missing with `mdm_tools::needed` and prints its progress
line by line for the wizard's bar (`tools/installer/mdm.iss` reads it, under Inno's own
"Finishing installation...": the windows never name or explain the helpers, only Helpers... and
the logs do). Whatever is still missing
when the app runs (the setup was offline, a zip copy, Linux and macOS) a background task gets: at
once while the network is up (the adapter watch's route), again after a failure with a doubling
wait up to 10 minutes, and at once when the route changes. A video started meanwhile waits in the
list ("Waiting") and starts once the video helper is there; the browser's quality menu sends the click to
the Download video window, which says "Getting ready..." and looks the page up once it can.

A download's server location (#140) is the country of the address it connected to, looked up in
`mdm-geo`'s table on this computer (`countries.rs` names it in the interface language); the
release job builds the table again from the month's data (`tools/geo/build.py --release`).

## Browser integration

```
page ──► extension ══native messaging (one open port)══► mdm-nmhost ══ipc (one open line)══► app
```

The extension keeps one port to the host for as long as the browser keeps its background
(`background/port.js`, `runtime.connectNative`; Chromium keeps its service worker running while
a native port is open), and the host keeps one line to the app (`mdm_ipc::session`, opened by a
request with `session`; `crates/nmhost/src/port.rs` and `link.rs`). Each message carries an `id`
that its answer brings back, so many are in flight at once and a hand-off waiting for DDM to start
holds up nothing else. The app also says things by itself: Options' rules when they change
(`push: rules`, from `app/browser_link.rs`), a look-up that moved on (the quality menu's progress
question is answered then instead of asking the app every 25 ms), DDM quitting (`bye`: the host
ends, the extension sends what wasn't answered again on a new port, and otherwise opens one at
its next message, never meanwhile: DDM's setup may be replacing the host's program); and it asks
a browser for its cookies for an address (`session::browser_cookies`: Refresh download address
tries the download's own link with them first, for a sign-in that ran out mid-download). A port
the host dropped is opened again after a second, twice as long each time it drops again soon, up
to a minute; a host without an app for 5 s ends, as a host for each message did, and the next
message starts another. Older parts keep working: the host answers a message without an `id` by
itself, as it always has (an older extension); an extension whose first message comes back
without its `id` (an older host) sends each message by itself (`runtime.sendNativeMessage`), as
Safari always does; and a host whose app answers the line's opening with `ok` (an older app) opens
a connection per command and reads Options from the saved settings when the file changes.

The extension asks the host which file types to take, checks each download against them, and
cancels the browser's download only after the app has accepted it; otherwise the browser keeps
it, and the extension says why.

The same answer carries Options → General's keys (`keys`: what page.js holds a click by, to
leave a link to the browser or force it to the app) and the right-click items to show (`menu`:
the background makes its menu anew when they change, `background/menus.js`); the answer to whether the video button may
show carries Download panels' settings (`panel`: over videos or sound players, the least length,
the first corner). Their names and defaults are `mdm_ipc::capture`'s, read from the settings the
app saves (or pushed by it on the open line). On the open port the extension asks again when the
app says they changed and when the port opens, and the video button's answers it keeps are
forgotten when the port closes too (DDM quit: its Options may change before it's back); without one (Safari, an older host) it asks again
when the browser's window gets the focus back (a few seconds after it last asked), when a page
starts (15 s), and at a download (a minute).

The extension shows almost nothing of its own, as users of other download managers expect: a
click on its toolbar button turns taking downloads off and on (no panel opens: the manifests
name no popup, so the browser hands the click to `background/status.js`), its right-click menu has
the tab's video and links for DDM (`background/toolbar.js`), "Don't take downloads from this
site" and Help (`extension/install.html`, the status page: installed, or what
is wrong and the one thing to do), and its options page (`options.html`) has only that switch, the
browser's proxy (#42) and another DDM (#157). It never asks the app for its downloads (extensions up
to 0.6.5 did, for a window of their own: the host refuses that question now, and the app answers
the automation API's `list` and actions only while the API is on).

The host serves only DDM's own extension. Its IDs are in one place, `mdm_ipc::extension`
(`crates/ipc/src/extension.rs`): the unpacked copy's (`UNPACKED_ID`, from the manifest's public
key), the Chrome Web Store's (`STORE_ID`, signed with the store's own key: `pack.ps1` leaves the
manifest's key out of the store's copy), the Firefox add-on's (`FIREFOX_ID`) and its
addons.mozilla.org page; the Edge and Opera stores' are placeholders, never served, until the
extension is listed there. The host writes each browser's manifest with those IDs, and the app
offers the store's copy (Add to Chrome, Add to Firefox) before the unpacked one.

## Remote control

```
phone ──HTTPS (paired token)──► mdm-remote ──ipc::Sink──► app (answer, remote_add)
```

`--headless` (`headless.rs`, #157) runs the same `App` without eframe: a loop calls its
`tick` (what `logic` runs at every frame) on a bare `egui::Context`, woken by the command
channel, and never its `ui`; commands are added as the remote control adds them (no window).
The settings it sets for its run (the remote control's flags, no dialogs) are put back to the
list's own values whenever it saves (`headless::Overrides`, `App::settings_to_save`). The
`Dockerfile` and `docker/` (Compose, Unraid's template) run it on a server
([server.md](server.md)).

The server runs on the app's Tokio runtime, one listener per local network address. Each request
is checked (`Host`, `Origin`, token), turned into an `mdm_ipc::Command` marked `remote` (a field
no request line can set) and handed to the app through the same channel as the command line's;
the app answers it on its next frame, as it answers the automation API. Its page is built in
(`crates/remote/web`: one script per part in `web/js/`) and its texts come from the app's catalogs
(`remote.rs`).

The page installs as an app (`manifest.webmanifest`, `sw.js`) whose share target (`/share`)
takes links from the phone's other apps; `share.rs` finds the link in what was shared. A browser
installs only a page it trusts: DDM is its own certificate authority (`certs.rs`), its key thrown
away once it signed an issuer held to local names by its name constraints, and a phone may
install it (`/ca.crt`). Files sent to the phone (`sent.rs`) are saved from addresses of their own,
in HTTP ranges.

After a download (`crates/app/src/after.rs` and `after/`, the app's side `app/after_cmds.rs`): its
file converted (`mdm_tools::convert`: the joining and converting helper, streams copied when they can be, video encoded on
the graphics card when one works), sent to the paired phone, or put into a cloud service's synced
folder found on this computer (`after/cloud.rs`), by hand or by the rules per category; one
conversion and one copy at a time, each under a temporary name until whole (`after/jobs.rs`).

## Translations

Every text the UI shows goes through `crate::i18n` (craft-i18n catalogs, `i18n/<locale>.tsv`).
`tools/i18n/extract.py` rebuilds `i18n/en.tsv` from the source, with a note for translators on
each text (what it is, where it shows, its placeholders). `tools/i18n/translate.py` fills what
the other catalogs lack (rows marked `#, machine`), following each language's style guide
(`i18n/style.json`) and the glossary; a row a person reviewed is never replaced, and CI
(`reviewed_guard.py`) fails a change that drops one. The website has its own catalogs
(`i18n/site/`, `tools/website/translate_site.py`).

## Pictures

The app icon, Comet, is drawn from geometry as SVG (`tools/icon/comet_logo.py`, rendered by
resvg; `build_icon.py` writes every size, placed for whole pixels from 16 to 32 px). Every place that shows it takes the drawing
for its size on screen (`logo.rs`): on Windows each window's title bar and taskbar icons at its
display's scale (`win32::crisp_icons`, which also keeps them through a move to another display),
the tray's at the taskbar's. View → DDM tray icon shows it in full colour (3D style) or the mark
alone in the taskbar's ink (Flat style: white on a dark taskbar, dark on a light one; a
template image on macOS), with a slim bar along its foot while downloads run. Its tip lists each
running download (`tray::tip_text`, within Windows' 127 characters); its menu pauses and resumes
everything and sets the Speed Limiter's speed. Notify when downloads complete (`notify.rs`)
gathers downloads that end close together into one quiet notification: on Windows the shell's
(`Shell_NotifyIcon`'s NIF_INFO, no sound, respecting quiet time, from the tray's watcher thread
since it waits for Explorer), on Linux the desktop's (org.freedesktop.Notifications over D-Bus),
on macOS AppleScript's `display notification`.

Link grabber (`grabber/`, its window `grabview/`) is built for pages of thousands of links:
the rows, counts by kind of file and duplicates are made again only when something changed (a
generation number), and only the rows in view are drawn; look-ups run twenty-four at a time (eight
per host) and answer on a channel; whether a file is already on the disk is asked on a thread of
its own (#743). A page or a folder given to it (`grabber/pages.rs`) is read for its links or files;
a folder's files (`transfer::InFolder`) keep their names, their folders under the destination, and
the checksum the folder's list says. The extension sends each link's text with it (`links` and `texts` in step, the
native host keeping them so as it drops links it doesn't download: `Command::link_texts`).
Links to videos' pages (`mdm_tools::lists::is_one_video`) are a kind of their own
(`grabber/videos.rs`): they go to Download video, never saved as web pages.
The links of all the browser's open tabs (`extension/background/open-tabs.js`, `app/open_tabs.rs`,
`grabber/tabs.rs`) come as one command for each tab (`Command::tab`: the gathering, the tab, how
many of how many), so the window fills as the tabs are read; DDM asks for them, stops them and has
tabs closed by the push `tabs` on the extension's open port (`mdm_ipc::session::Tabs`), and the
extension closes only tabs it read itself, still at the address they were read at.

The help pages' pictures (`docs/images/help/`) come from one list, `tools/shots/shots.toml`:
`tools/shots/make.py` opens each window through DDM's own `/show <window>` command line in a test
instance off the screen, crops and annotates it from the window's accessibility tree, and writes
lossless WebP; `make.py check` (CI) keeps the list, the pages and the files in step. The
published ones are taken on GitHub's Windows runner (`docs-shots.yml`).

## Contributors

`tools/contributors.py` reads who opened pull requests and issues, and who commented, from
GitHub's public API (the maintainer, Claude and bots left out) for every place that thanks them:
the website's home page, `/contributors.html` and each release on the News page (`build.py`, on
every build), each release's notes (`release.yml`, the people active since the release before)
and the README (`python tools/contributors.py readme` at each release's preparation: its round
photos are committed in `art/contributors/`, since GitHub can't round a picture in a README).

## Tests and benchmarks

`cargo test` runs unit tests and end-to-end downloads against `mdm-labserver` with injected
faults (slow, dropped and refused connections, servers without ranges, changing files).
`crates/engine/tests/resume.rs` pulls the network out mid-download (a proxy between the engine and
the lab server, its connections broken and refused, then put back) and checks that a resume
continues where it was, never from zero while it can, that an outage teaches no connection limit,
and that a server that stopped sending parts of the file gets it again from the start;
`tools/lab/resume-cases.ps1` runs those cases, a sleeping PC and a killed DDM in the real app.
`crates/engine/tests/networks.rs` downloads over made-up networks, 127.0.0.2 to 127.0.0.4, which
the lab server tells apart by address (`LabServer::set_client`: a line's speed, a network that goes
away).
`tools/bench` runs the published speed comparison; its raw data is in `docs/bench/`.

The windows' frames are measured, not guessed (`crates/app/src/framestats.rs`):
`MDM_FRAME_STATS=1` logs, every second, the main window's passes, how many came from input, what
they cost (the main window, the progress windows, their layout) and which lines of code asked for
the others; `MDM_SYNTHETIC_LIST=10000` (with a scratch `MDM_DATA_DIR`) adds that many made-up rows;
`MDM_BENCH_SCROLL=10` scrolls the list by itself for ten seconds and logs the frames' times, with
every row selected when `MDM_BENCH_SELECTED=1`. An idle
window has no frames but its clock's (one every 2 s); the list makes only the rows in view.

How DDM holds up with a long list is measured with `tools/lab/scale.ps1` before a release, against
these budgets. The release build of 24 December 2026 (Ryzen AI 7 350, Windows 11, no torrents):

| Downloads in the list | Start to the main window | Memory | Processor while idle (of one core) |
|---|---|---|---|
| 0 | 0.6 s (budget 1 s) | 162 MB (200) | 0.6 % (1 %) |
| 10,000 | 0.7 s (1.2 s) | 253 MB (300) | 2.3 % (3 %) |
| 50,000 | 0.9 s (1.5 s) | 503 MB (600) | 2.4 % (3 %) |

The idle work of a long list is the look for finished files that were deleted or moved
(`app/disk.rs`), on a thread of its own; it rests fifty times as long as it took. What goes through
the list keeps to one pass whatever is done to it: a row is found by its number with `model/find.rs`,
and many rows leave it together with `App::take_off` (4,000 of 10,000 in 0.2 s).

The time from a browser's download to Download File Info and to the file's first bytes is logged
step by step (`start time:` lines: the host's hand-over, the window's pass that takes it, the
dialog shown, the address answered, the early start, the first bytes; `starttime.rs`), and
`tools/lab/start-latency.ps1` reads them over a run of its own (a browser's download, an address,
or the video button's menu). eframe holds a hidden or minimized window's passes 100 ms apart; while
the main window is in the notification area, a command that arrives, a window that opens and an
answer a dialog waits for run its next pass at once instead (`win32::nudge_main_window`).
