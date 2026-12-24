// The whole browser integration in real browsers, with nothing on the screen: each browser runs
// headless with its own new profile and loads the extension (target/extension, from pack.ps1);
// the native messaging host (target/release) hands what it sends to a separate Dannex Download
// Manager instance (its own data folder, MDM_DATA_DIR; off the screens, MDM_OFFSCREEN). Each case
// checks what DDM received (the lab server's request log, the files in DDM's folders, its list
// through the automation API, its Download video window through UI Automation) and that the
// browser kept nothing.
//
//   cargo build --release -p mdm-app -p mdm-nmhost -p mdm-labserver; tools\extension\pack.ps1
//   node tools/extension/e2e.mjs [chrome] [brave] [edge] [helium] [firefox] [waterfox] [--only=case,case]
//
// Waterfox runs with Firefox's driver (E2E_WATERFOX: its program, when not installed in the usual
// place). E2E_FIREFOX_ASK=1: Firefox's family asks what to do with each new type in every case
// (Waterfox's default), not only in the ask case.
//
// The cases (per browser): folders (another extension's download in a folder of its own keeps
// it, #578), link (a .zip link, throttled and not), ask (Firefox set to ask what to
// do with each new type, as Waterfox is: caught before its dialog, #208), cookie (cookies and referrer
// forwarded), names (Content-Disposition), redirect, refresh (Refresh download address: a link that expires,
// then the one clicked on the host's download page takes the waiting download's place), leadon (a page going to the file by script, #374), form (POST, 303, and a plain
// link to where a form led), excluded (a listed site's files stay in the browser, from another
// server too), alt (Alt+click leaves it to the browser), keys (Options → General → Keys...: Ctrl+Alt+click sends any link to DDM, keys
// changed in Options apply at the next click), menus (Customize DDM menu items: the browser's
// right-click menu follows Options), opened (a PDF or MP3 the browser would show or play), spot (the video button
// clear of the page's controls, #421), feeds (a video in a feed sends its post, its own file, or
// nothing and says so, never the feed: sample pages served at LinkedIn's, Facebook's, X's,
// Instagram's, Reddit's, TikTok's, Vimeo's, Dailymotion's addresses, #689), preview (the video button kept over a hover-to-play
// preview the page stopped as the pointer went to it, #503), steady (the video button keeping one place over
// a preview that grows and shows its own buttons while hovered, #560), placed (the video button at
// the video's corner under a page root's transform, will-change, contain, zoom or scale), csp (the video button
// under a strict CSP), hls (the stream a player loaded), streams (HLS and DASH players handed over
// by the button and the right-click menu, and read by DDM itself; #155; also with no .m3u8 or .mpd,
// served as text/plain or octet-stream, #171), preroll (an advert's short stream loaded before the
// film's in the same player: the film's goes to DDM, the page's main one, #main), sniffed (#171
// without yt-dlp: such streams found
// only when asked, by the button, a text decoy never), tubekey (a stream's AES-128 key that
// answers only the page's own requests: asked for in the page by the extension and handed over),
// playerkey (a key that answers only its player's own header, once for each playlist read: the
// key the player got, kept in the page by keys.js, handed over), elsewherekey (a player that asks
// for its key at another address than its playlist names: the key told by the piece it decrypts),
// qualities (the button's menu: a stream's qualities looked up by DDM, with their sizes; the one
// picked downloads with its progress window only, DDM's main window hidden), video (shown,
// clicked, dragged, kept; "never on the site" in the last browser; the button's clicks go through
// its menu's "Open in…" to the Download video window, as in csp, hls, streams, sniffed and
// inplace), panelOptions (the button follows Options in an open tab: off, on, the site listed;
// #532), panelLook (Download panels: over videos off, the first corner, the least length),
// videoFocus (mouse idle/fullscreen and keyboard focus, #480), start (DDM not running: the
// host starts it), toolbar (the toolbar button: no panel, its click off and on, its badge and
// title, the status page saying Dannex Download Manager is installed),
// remote (Send downloads to → Another DDM, #157: paired from the options page, a link downloaded by a
// headless DDM; E2E_REMOTE_URL for one running elsewhere, such as the Docker image: remoteServer),
// media (real media from the lab: a sound with nothing to point at gets the button on its player's
// bar, a file fetched in ranges is offered as a quality of its own, MediaKeys make it say Protected;
// timed),
// token (a stream behind a token header the page's script sends: DDM asks with what the browser
// sent, to that host only), once (playlists that answer once: read in the player's frame and
// handed over, DDM asks for none), worker (a player whose requests go through its page's service
// worker, which have no tab), srcdoc (a player in an inline frame, about:srcdoc), scripted (a
// button's script starting a download, Options' keys held: Ctrl+Alt to DDM, Alt to the browser),
// showtime (how soon the button shows, from the start of the navigation; E2E_SHOWTIME_SITES=
// youtube,videojs adds public pages),
// line (the open line timed: the button's question, a hand-off and a look-up's progress question,
// each by itself as before and on the extension's open port to the host), pagedata (a social
// post's API answers read beside its page: the menu offers the files the post's answer names, DDM
// reads the stream it names beside its own look-up, the file picked downloads),
// lists (whole playlists: the button over a video played from one in two halves, its second the
// whole playlist, and the button on a playlist's own page, each opening DDM's window for the list;
// sample pages in tools/extension/lists, served at YouTube's addresses),
// tabs (Download links from all open tabs: three tabs' links in DDM's Link grabber, a sleeping
// tab woken for its links and put back to sleep, only the sites Options names),
// sites (real sites, only with E2E_SITES=all or some names: each played once, timed, one choice
// downloaded; target/e2e/sites.jsonl).
//
// E2E_HEADED=1 (Chromium): the browser in a window on the screen instead of headless (the sites case).
// E2E_PAGE_ERRORS=1 (Chromium): what the page's scripts throw, the extension's content scripts too;
// E2E_STACK=1: a failed case's stack.
//
// Screenshots for a pull request (Chromium only): E2E_LANG=de (or ar, ...) starts the browser in that
// language, so the extension shows its _locales text of it, and DDM in it too; E2E_DARK=1 makes DDM
// always dark (with E2E_CHROMIUM_ARGS=--force-dark-mode for the browser), E2E_DARK=0 always light; with E2E_SHOTS=<folder> the
// `qualities` case saves <lang>-looking.png, <lang>-video-tab.png and <lang>-audio-tab.png there (the
// player and the menu), before the pick, and <lang>-picked.png (the Download video window it opens).
// None changes anything when unset.
//
// Windows: the host is registered for the current user while it runs (nmhost --register, as the
// installer does) and unregistered at the end. Every registry key that touches (the browsers'
// host entries and Chrome's external extension, per user and for everyone) is exported first
// and checked byte for byte at the end; one that differs is put back from its copy. An installed
// copy's registration for everyone (HKLM) is only read. With E2E_HOST_NAME, the host is registered
// under that test name instead, for the run's browsers only (testHost). Your own browser
// profiles are never used, nor the clipboard. Every process started here is stopped at the end.
//
// Linux (the lab's VM, tools/lab/linux-vm): the host's manifests (files) are written instead, and
// put back byte for byte at the end (E2E_REPLACE_HOST=1 lets it replace a copy already
// registered there); the cases that read the app's windows (UI Automation) are skipped.
//
// The programs: target/release, or CARGO_TARGET_DIR's release folder when it is set; E2E_BIN: a
// folder of their own instead (a scratch copy of a build, a debug one will do), so a build that
// another checkout makes meanwhile in a shared target folder is never the one tested. E2E_PORT:
// the lab's port instead of 8101 (its proxy takes the next), for a run beside another checkout's
// (with its own E2E_WORK and E2E_HOST_NAME).
//
// While Internet Download Manager runs the run stops at once (it takes browsers' downloads), unless
// E2E_IDM_OK=1 (it leaves 127.0.0.1 alone) or E2E_IDM_FRESH=1: each browser here starts with a new
// profile of its own that holds no extension but DDM's, so IDM's browser extension (its
// Integration Module) is in none of them; what IDM may still take without its extension shows as
// the cases it took failing (the browser told "204 No Content", a file DDM never got).
//
// The run's parts are in e2e/, by job: base (paths, ports, the browsers looked for, processes,
// the browsers' protocols), chromium and firefox (the drivers), app (the test instance, another
// DDM), windows (its windows through UI Automation), button, feeds, options, sites and proxy (what
// the cases share), cases/ (the cases, by group), host (the registration put back), run.
import path from "node:path";
import { fileURLToPath } from "node:url";
import { run } from "./e2e/run.mjs";

// Its helpers, for the scripts that drive the browsers the same way (tools/readme/browser-shots.mjs).
export { root, release, exe, sleep, until, killPid, killTree, killProfile, Pipe } from "./e2e/base.mjs";
export { videoFocus } from "./e2e/button.mjs";
export { regSnapshot, regRestore, testHost } from "./e2e/host.mjs";

// Run when started, not when another script imports its helpers (tools/readme/browser-shots.mjs).
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) run().catch((e) => {
  console.error(e.message);
  process.exit(1);
});
