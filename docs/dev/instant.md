# Every action instant, measured

A developer's record of 2.3's item 21: how long each of a person's actions takes in a real
Dannex Download Manager, from the action to its result on the screen, before and after the work
that made the slow ones faster. Measure again with `tools/lab/instant.ps1` after a change that
may slow one down, and update the table.

## How it is measured

`tools/lab/instant.ps1` runs a DDM of its own (its own data folder, `MDM_DATA_DIR`; its windows
far off the screens, `MDM_OFFSCREEN=1`, so it never takes the keyboard), its own lab server and
its own native host. Each action runs five or ten times after one that warms up (the first open
of a window reads its code and fonts from the disk); the table gives each one's median.

Two clocks:

- **The app's**: `MDM_INSTANT=1` makes DDM log an `instant:` line for each result, timed from
  the action as the app saw it (a key in its pass, a command as its channel took it) to the
  pass that drew the result (`crates/app/src/instant.rs`). With it, the longest pass of the main
  window meanwhile: a pass that long is a window that doesn't answer.
- **The screen's**: the script's own, from the moment it acted until the window was on the screen
  (polled every millisecond), or, for the native host, from starting it to its answer.

The targets: a window or a click under 100 ms, the first frame under 300 ms of DDM's own work.

`instant::slow(what)` marks slow work (the disk, a big encoding, every script's font); on the
window's thread, in its pass, it is logged once per kind ("slow work on the window's thread"),
and the tests use `instant::slow_work_in` to keep the fixed paths off it.

## The computer

A laptop with an AMD Ryzen AI 7 350, 15 GB of memory, an NVIDIA GeForce RTX 5060 Laptop GPU
(driving the screen, so Direct3D 12 draws on it) and a Radeon 860M, Windows 11. Runs while other
builds kept it about two thirds busy were slower across the board (the start took 2.4 s), so the
two columns below come from runs one right after the other, the computer in the same state.

## The numbers

Milliseconds, medians; "app / screen" where both clocks apply. Before is 2.3's code with
"Download a post" merged and the probes in (the app's clock needs them), without the fixes below;
after is with them. Both were measured one after the other on 2026-12-05
(`tools/lab/instant.ps1`, five or ten runs each).

| Action | Target | Before | After | Longest pass | What changed |
| --- | --- | --- | --- | --- | --- |
| Start, to the first frame | 300 (DDM's own work) | 1,434 / 1,480 | 1,367 / 1,402 | | Not fixed: the graphics driver's (below) |
| DDM's own work in the start | 300 | not logged | 183 | | Logged now |
| Link grabber, 5,000 links | 100 | 227 / 241 | 101 / 111 | 229 → 80 | Categories kept, rows out of view not drawn |
| Language | 100 | 81 / 92 | 40 / 50 | 70 → 25 | Other scripts' fonts read beside it |
| Library, first open (5,000 files) | 100 | 1,476 | 372 | 39 → 21 | Files read on several threads; the tiles' bones meanwhile |
| Library, open again | 100 | 4 | 4 | | |
| Torrent search, a key to its results drawn (1,000,000 torrents) | 100 | about 224 | 24 | – → 11 | The index asked at each key |
| Add URL: OK to Download File Info | 100 | 34 / 51 | 35 / 52 | 25 → 28 | |
| Download File Info: Start Download to its row | 100 | 52 | 52 | 28 → 27 | |
| `/d <url>` to Download File Info | 100 (app) | 33 / 92 | 33 / 82 | 21 → 21 | The screen's clock counts a second DDM starting |
| Native host: the extension's hello | 100 | 18 | 17 | | |
| Native host: the video button's question | 100 | 17 | 17 | | |
| Native host: the menu's look-up | 100 | 24 | 23 | | |
| The host's hello, 5,000 downloads in the list | 100 | 23 | 16 | | The list read up to its settings |
| The host's video question, 5,000 downloads | 100 | 24 | 18 | | Same |
| The host's menu look-up, 5,000 downloads | 100 | 30 | 24 | | Same |

The Library's first open is the median of three runs each (1,268 to 1,536 before, 353 to 386
after); the view itself switches at once and shows its tiles' bones until they come. Torrent
search before couldn't be typed into off the screens (`search:type` is new): its number is the
200 ms the index waited for the typing to rest plus the same look-up.

The windows, from the command that opens them to the window drawn (all under the target before
and after; the first open of each, which reads its code from the disk, isn't counted):

| Window (`/show …`) | Before | After | Longest pass |
| --- | --- | --- | --- |
| Options (`options`) | 34 / 42 | 35 / 43 | 23 → 22 |
| Options, File types (`options:types`) | 35 / 49 | 34 / 50 | 22 → 22 |
| Options, Save to (`options:saveto`) | 35 / 50 | 35 / 50 | 23 → 24 |
| Options, Downloads (`options:downloads`) | 35 / 43 | 34 / 43 | 23 → 28 |
| Options, Connection (`options:connection`) | 35 / 43 | 33 / 40 | 23 → 22 |
| Options, Proxy / Socks (`options:proxy`) | 44 / 52 | 43 / 51 | 33 → 30 |
| Options, Sites Logins (`options:logins`) | 33 / 49 | 34 / 42 | 21 → 21 |
| Options, Accounts (`options:accounts`) | 34 / 42 | 34 / 41 | 23 → 22 |
| Options, Sounds (`options:sounds`) | 35 / 50 | 33 / 41 | 22 → 22 |
| Options, Regional (`options:regional`) | 32 / 40 | 31 / 40 | 25 → 21 |
| Options, Archives (`options:archives`) | 34 / 50 | 33 / 41 | 22 → 22 |
| Options, Remote (`options:remote`) | 42 / 50 | 42 / 50 | 30 → 48 |
| Add URL (`addurl`) | 31 / 40 | 30 / 40 | 19 → 20 |
| Scheduler (`scheduler`) | 34 / 42 | 33 / 41 | 22 → 22 |
| Scheduler, Files in the queue (`scheduler:files`) | 33 / 40 | 32 / 40 | 21 → 29 |
| Properties (`properties`) | 33 / 41 | 31 / 41 | 20 → 22 |
| Speed Limiter (`speedlimit`) | 35 / 42 | 34 / 42 | 24 → 21 |
| Statistics (`statistics`) | 33 / 41 | 32 / 40 | 26 → 22 |
| About (`about`) | 30 / 41 | 31 / 39 | 21 → 20 |
| Find file (`find`) | 31 / 40 | 30 / 40 | 20 → 19 |
| Choose columns (`columns`) | 32 / 41 | 30 / 40 | 20 → 19 |
| Batch download (`batch`) | 34 / 47 | 32 / 42 | 23 → 22 |
| RSS feeds (`rss`) | 32 / 40 | 33 / 41 | 20 → 21 |
| Subscriptions (`subscriptions`) | 33 / 41 | 31 / 41 | 21 → 23 |
| Torrent settings (`torrent-settings`) | 35 / 43 | 34 / 42 | 22 → 23 |
| Download video from a page (`video-page`) | 33 / 42 | 32 / 41 | 23 → 21 |
| Choose a theme (`theme-picker`) | 38 / 50 | 35 / 50 | 24 → 24 |
| Keyboard shortcuts (`shortcuts`) | 36 / 50 | 33 / 41 | 23 → 22 |
| Download a gallery (`gallery`) | 32 / 40 | 31 / 40 | 21 → 20 |
| Verify checksum (`checksum`) | 31 / 40 | 30 / 40 | 19 → 19 |
| Site grabber (`site-grabber`) | 35 / 49 | 33 / 41 | 25 → 22 |
| Add Metalink (`metalink`) | 33 / 40 | 32 / 42 | 22 → 22 |
| Add DDM to your browser (`extension`) | 33 / 41 | 33 / 41 | 25 → 23 |
| Download a post (`post`) | 33 / 41 | 34 / 41 | 22 → 23 |
| Download a post, looking the post up (`post:looking`) | 31 / 41 | 30 / 40 | 19 → 19 |

The longest pass is the slowest single pass of all the runs, and one the system held up moves it
more than the code does: twenty more opens of Options' Remote page gave 54 and 34 before, 40 and
47 after.

## What changed

- **The Library's first look** (`library/worker.rs`): the finished downloads' files (their
  headers, sizes and dates) are read on up to eight `ddm-library-read` threads at once, not one
  after the other: 5,000 files' tiles come in 372 ms, not 1,476. The test
  `thousands_of_downloads_are_read_on_several_threads` keeps 3,000 of them on several threads.
- **The language window** (`theme/fonts.rs`, `langpick.rs`): it waited in its first pass for the
  other scripts' fonts (Chinese, Japanese, Korean, the Indian scripts and others, 75 MB) to be
  read from Windows' fonts folder. They are read on a `ddm-fonts` thread beside it now; the names
  the interface's own font draws show at once, the others are a text's bone until their fonts
  arrive, then fade in. `every_scripts_font_is_read_beside_the_window` keeps the reading off the
  window's thread.
- **The Link grabber with thousands of links** (`model/category.rs`, `winui/rows.rs`,
  `winui/text.rs`, `fileicons.rs`): each pass asked every link's category, and each answer parsed
  the categories' file types again (40 to 54 ms a pass with 5,000 links); the answers are kept
  now, by extension, until the categories change. And a list made the 300 rows a screen reader
  reaches with their text laid out and their icons drawn, though only the dozen in view are seen
  (100 ms for the first pass, 10 for each after it): a row out of view is made for its name only
  now, its painter's text neither laid out nor drawn. `rows_out_of_view_lay_out_no_text` keeps it.
- **Torrent search** (`search/view.rs`, `search/service.rs`): the index on the computer waited
  for the typing to rest (200 ms) before it was asked; it is asked at each key now, the earlier
  keys' answers set aside by the service when a later one's comes, and only the indexers and the
  Archive (across the network) wait for the rest.
- **Saving the list** (`store.rs`, `model/saved.rs`): each change (a download's progress, a
  setting) encoded the whole list to JSON on the window's thread before handing it to the saver,
  a pass longer each time with thousands of downloads. The window hands over a copy now and
  the saver's thread encodes it (`a_save_encodes_the_list_off_the_window_thread`). The settings
  are written before the downloads in the file, for the native host's sake (below).
- **The native host with a long list** (`crates/ipc/src/capture.rs`): to answer the browser it
  read the whole list file for the capture settings (5,000 downloads: 6 to 8 ms more per
  question). It reads up to the settings now and stops (`the_host_stops_reading_at_the_settings`);
  a list from before, its settings last, is read whole, as before, until DDM saves it again.
- **The start** (`renderer/first_frame.rs`): its own part is logged now (making the app, the
  first passes). DDM's own work is under 300 ms; the rest is the graphics driver making its
  Direct3D 12 device (below).

`instant.rs` holds the probes (off unless `MDM_INSTANT=1`, a few atomic loads a pass), and the
windows that show a sample state for screenshots (`/show post:looking`, `/show library:looking`,
`/show search:looking`, `/show language:reading`…) are the loading animations' too.

## Not fixed, and why

- **The start's first frame** takes about 1.4 s on this computer, more than 300 ms: Direct3D 12
  making its device on the NVIDIA GPU takes 1.1 to 1.2 s of it, in the driver. DDM takes the
  adapter driving the main screen, in the system's order, on purpose (another adapter would copy
  every frame across); its own work in the start, 183 ms, is under the target.
- **The Library's first open with 5,000 files** takes 372 ms to its tiles: each file is opened
  for its header, and the antivirus looks at each file opened. The view switches at once and
  shows the tiles' bones meanwhile. Keeping the last look in a file of its own would bring the
  tiles at once; a new file in the data folder, left for later.
- **The Link grabber with 5,000 links** is at the target's edge (101 ms, 111 on the screen): the
  300 rows a screen reader reaches are still made as widgets (AccessKit is on on this computer),
  only their text isn't laid out, and the 5,000 links are taken in within the pass that opens it.
  A page's links are rarely so many.
- **The player starting** is mpv, a program of its own that DDM downloads when first asked for
  (a lab run never downloads it): not timed. DDM's part (finding it, starting it) is already off
  the window's thread (`library_play`), and the Library shows the player starting meanwhile.
- **Move or rename** opens only with a download selected that has a file: a lab run's made-up
  downloads have none, so it has no number.
