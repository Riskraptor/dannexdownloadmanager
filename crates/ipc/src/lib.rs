//! Dannex Download Manager's command channel (shared by the app, its command line and the browser host).
//! Single-instance command channel. The running app listens on a localhost port and writes
//! `{port, token}` to `%APPDATA%\dannexdownloadmanager\ipc.json`; a second launch (IDM-style command line)
//! or the browser's native messaging host sends one JSON line per command, carrying the token.
//! Only connections from 127.0.0.1 with the right token are accepted.

pub mod api;
pub mod browsers;
pub mod capture;
mod exit;
pub mod extension;
pub mod phone;
mod sent;

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub use exit::exit_signal_name;
pub use sent::{BrowserHeader, StreamManifest};

/// A request to the running app.
#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Command {
    /// The URL to download (`/d`).
    pub url: Option<String>,
    /// Save folder (`/p`) and file name (`/f`).
    pub dir: Option<String>,
    pub name: Option<String>,
    /// `/a`: add to the main queue, don't start.
    pub later: bool,
    /// `/n`: silent — no Download File Info dialog.
    pub silent: bool,
    /// `/s`: start the main queue.
    pub start_queue: bool,
    /// From the browser: request context to reuse.
    pub referer: Option<String>,
    pub cookies: Option<String>,
    /// From the browser: the same cookies, each with the domain, path and flags the browser
    /// keeps for it, for yt-dlp's cookie file. yt-dlp may ask another host than the page's (a
    /// YouTube Music page is looked up on www.youtube.com), and a cookie of `.youtube.com` goes
    /// there too. An older extension sends `cookies` only.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cookie_jar: Vec<BrowserCookie>,
    /// From the browser: the AES-128 keys of the stream handed over, as its page got them
    /// (asked as the page, with its session and its bot check's cookie): DDM's pieces take them
    /// instead of asking a key server that may refuse a program. An older extension sends none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stream_keys: Vec<StreamKey>,
    /// From the browser: what its own request for the file or the stream carried besides
    /// (a site's token header, an `Authorization`, the page's `Origin`), as it sent them, for
    /// DDM's requests to that address's site to carry too ([`BrowserHeader::kept`]: never the
    /// browser's own, which DDM sets itself). In memory only: never written to the list, nor
    /// logged. An older extension sends none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<BrowserHeader>,
    /// From the browser: the handed-over stream's manifest and playlists as its page read them
    /// (in the player's frame, the browser's cache first): DDM reads them instead of asking a
    /// server that may answer a playlist only once. In memory only. An older extension sends
    /// none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub manifests: Vec<StreamManifest>,
    pub user_agent: Option<String>,
    /// From the browser: which one, by the names Options lists (`capture::browser_named`:
    /// "Mozilla Firefox", "Brave Browser"), so "Download with the browser" (#376) opens the same
    /// one. An older native host sends none.
    pub from_browser: Option<String>,
    /// From the browser: its own download, which waits for the app's answer and goes on as the
    /// browser's when the app leaves it (not a link asked for from its right-click menu, which
    /// has no download of its own). Only such a one is answered `handed-back` ([`HANDED_BACK`])
    /// when the user chose "Download with the browser" for its address a moment ago (#376). An
    /// older native host never says so: nothing is handed back then.
    pub browser_waits: bool,
    /// From the browser: where its redirects from `url` ended (`url` stays the address asked
    /// for, so an expired signed link can be renewed from it).
    pub final_url: Option<String>,
    /// From the browser: the size and type its own download had (no need to look them up).
    pub size: Option<u64>,
    pub mime: Option<String>,
    /// From the browser: a form's download, re-sent as a POST with this body and its
    /// Content-Type (`post_type`).
    pub post: Option<String>,
    pub post_type: Option<String>,
    /// From a private (incognito) window: the download is never written to the saved list.
    pub private: bool,
    /// From the browser (#42): the proxy it uses for this address ("http://host:port",
    /// "https://…", "socks5h://…", "socks4://…"), set by a VPN or proxy extension or its
    /// settings; or its proxy auto-config script's text. The app downloads through the same
    /// one (Options → Proxy / Socks → "Use proxy/socks from a browser's request").
    pub proxy: Option<String>,
    pub proxy_pac: Option<String>,
    /// That proxy asked the browser for a login, which the extension that set it answers with
    /// its own: no other program can have it.
    pub proxy_login: bool,
    /// Automation API (off by default, beyond IDM): `"list"` asks for every download as JSON;
    /// `"file"` with one id in `ids`, for where that download's file can be read now (a
    /// [`api::FileAnswer`]: what the remote control streams to a paired phone, `/api/file/{id}`).
    pub query: Option<String>,
    /// Automation API: turn it on or off.
    pub api: Option<bool>,
    /// Automation API: `"pause"`, `"start"`, `"remove"` (off the list, its file kept),
    /// `"delete"` (with its file), `"folder"` (shown selected in the file manager, never for a
    /// paired device) or `"refresh"` (Refresh download address: a new link looked for on the page
    /// it came from, then waited for; never for a paired device) the downloads `ids`; answered
    /// with what was done and skipped.
    /// `"start_queue"` / `"stop_queue"` start or stop the queue named `queue`.
    pub action: Option<String>,
    pub ids: Vec<u64>,
    /// A category for `url` (its `key` in the list's `categories`); none: by the file's type.
    pub category: Option<String>,
    /// A queue by name: where `url` waits (with `later`), or the one `action` starts or stops.
    pub queue: Option<String>,
    /// Sent by the remote control (#141, crates/remote) on behalf of a paired device, never read
    /// from a request line: no window opens for it, and it may only add, list and act.
    #[serde(skip)]
    pub remote: bool,
    /// Sent by the aria2-compatible endpoint (crates/remote aria2.rs) for a program made for
    /// aria2 (AriaNg, a browser add-on), never read from a request line: answered while its
    /// switch is on (Options → Remote → aria2 programs...), whatever the automation API's; it
    /// may only add, list and act, as the remote control.
    #[serde(skip)]
    pub aria2: bool,
    /// The remote control: `url` is a video's page shared from a paired device, downloaded in
    /// this quality (`best`, `1080`, `720`, `480`, `audio`, `mp3`; `ask` opens Download video on
    /// the computer); empty: the phone hasn't chosen yet (never read from a request line).
    #[serde(skip)]
    pub video_quality: Option<String>,
    /// The remote control: if `url` is a social site's post the app looks up with no window, what
    /// it finds there (or why nothing) is told under this id ([`phone::PostLook`]) to the device
    /// that shared it; the app's answer says `look` with it then. Never read from a request line.
    #[serde(skip)]
    pub post_look: Option<String>,
    /// The remote control: an uploaded .torrent file's bytes (never read from a request line).
    #[serde(skip)]
    pub torrent_file: Option<Vec<u8>>,
    /// The remote control: a paired device sends a file; where it goes (answered with a
    /// [`phone::UploadPlace`]). Never read from a request line.
    #[serde(skip)]
    pub upload: Option<phone::UploadAsk>,
    /// The remote control: a paired device's file came whole: a finished item in the list, and
    /// a notice (answered `ok`). Never read from a request line.
    #[serde(skip)]
    pub upload_done: Option<phone::UploadDone>,
    /// The remote control (#157, `dannexdownloadmanager-cli pair`): show a new pairing code;
    /// answered with it, the page's addresses and a QR code to scan ([`api::PairAnswer`]).
    pub pair: bool,
    /// `/exit` (beyond IDM): the running app saves and quits (the installer, before an upgrade
    /// or an uninstall). Starts nothing when no app runs.
    pub exit: bool,
    /// `/startup` (beyond IDM): started with the session (Options → General → Launch on
    /// startup, or the installer's "Start when Windows starts", #226), or by the browser's native
    /// host for a download it hands over: DDM starts in the notification area, its window hidden.
    /// Changes nothing in a running app.
    pub startup: bool,
    /// `/show <window>` (beyond IDM): the running app opens one of its windows by name, for
    /// screenshots and scripted checks (tools/lab/docs-shots.ps1): `addurl`, `batch`, `find`,
    /// `scheduler`, `about`, `language`, `shortcuts`, `speedlimit`, `properties`, `delete`,
    /// `progress`, `existing-files`, `video-page`, `video-helpers`, `video-subs`,
    /// `torrent-settings`, `add-trackers`, `menu` (the first download's right-click menu),
    /// `options[:general|types|saveto|downloads|connection|proxy|logins|sounds|regional|panels]`.
    pub show: Option<String>,
    /// From the browser's download button over a video: open the Download video window for this
    /// page (its address; an embedded player's own).
    pub video_page: Option<String>,
    /// With `video_page`: that address is what the player itself loaded (its stream, or its
    /// file), not a page. A stream there is read by DDM itself, with no yt-dlp, whatever its
    /// address looks like (no `.m3u8` or `.mpd` in it).
    pub video_src: bool,
    /// The title of the page the button was clicked on: a video yt-dlp knows only by its address
    /// is named by it.
    pub video_title: Option<String>,
    /// Files to play in the Dannex Player (`/play <file>...`, or a video or sound file the
    /// system passes: "Open with", the default player): those given, or one with the rest of its
    /// folder after it. Never from a paired device.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub play: Vec<String>,
    /// From the browser's quality menu over a video (the button's click): look this video up
    /// with yt-dlp, off the window, and answer at once with a token to ask about it
    /// ([`api::VideoLookupAnswer`], `pending`). The browser's request context (`referer`,
    /// `cookies`, `cookie_jar`, `user_agent`, `private`) goes with it and stays the look-up's.
    pub video_lookup: Option<VideoLookup>,
    /// The quality menu: how is the look-up of this token going (`pending`, `ready` with the
    /// choices, `failed`, `list`, `gone`)?
    pub video_poll: Option<String>,
    /// The quality menu: download the choice made there, with the look-up's own selector and
    /// context (`private` must be the look-up's); answered `started` or `queued`, or
    /// `use-window` when it can't be (the Download video window then does it).
    pub video_pick: Option<VideoPick>,
    /// The quality menu: the look-up of this token is no longer wanted (the page it was asked
    /// ahead for was left). Forgotten; a look-up asked ahead that nothing else holds is stopped.
    /// Answered `gone`.
    pub video_cancel: Option<String>,
    /// From that button's menu: never show it on this site (a host name) again.
    pub panel_hide_site: Option<String>,
    /// The extension's options page: Options → General → Keys... set there (the keys that leave
    /// a clicked link to the browser, have DDM take it, have DDM take the file it leads to).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub click_keys: Option<ClickKeys>,
    /// From the browser's right-click menu: the links of a page or a selection, offered in the
    /// list window to pick from (the browser's `referer` and `cookies` go with them).
    pub links: Vec<String>,
    /// The text the page shows for each of `links`, in their order (a link's words, a picture's
    /// description; "" where it has none): Link grabber's Link text column. Shorter or empty
    /// from an older extension.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub link_texts: Vec<String>,
    /// From the browser's toolbar button: leave this site's downloads (a host name) to the
    /// browser from now on (Options → File types → excluded sites).
    pub exclude_site: Option<String>,
    /// Torrent search's index asked, as the Search view asks it; answered with
    /// [`api::SearchAnswer`] (the remote control's `GET /api/search`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search: Option<api::SearchQuery>,
    /// One torrent of the index by its info hash: its files and trackers
    /// ([`api::SearchDetails`], `GET /api/search/{hash}`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_details: Option<String>,
    /// Ask the DHT now: a magnet link or a hash is looked up, words make DDM look at more of
    /// the DHT for a while ([`api::SearchNowAnswer`], `POST /api/search/now`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_now: Option<String>,
    /// The remote control: a paired phone (this name) asks for torrent search to be turned on;
    /// the computer asks the person (never read from a request line).
    #[serde(skip)]
    pub search_ask_on: Option<String>,
}

/// A stream's key as the browser's page got it ([`Command::stream_keys`]): its address (as the
/// playlist names it, resolved) and its 16 bytes in hex.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct StreamKey {
    pub url: String,
    pub key: String,
}

/// One cookie as the browser keeps it (`cookies.getAll`'s fields, under the extension's names
/// too: `hostOnly`, `expirationDate`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct BrowserCookie {
    pub name: String,
    pub value: String,
    /// `.youtube.com` (sent to its subdomains too) or a host name.
    pub domain: String,
    /// Sent to `domain` itself only, never its subdomains.
    #[serde(alias = "hostOnly")]
    pub host_only: bool,
    pub path: String,
    /// Sent over HTTPS only.
    pub secure: bool,
    /// When it expires, in seconds since 1970; none: when the browser closes.
    #[serde(alias = "expirationDate")]
    pub expires: Option<f64>,
}

/// Options → General → Keys..., as the extension's options page sets them
/// ([`Command::click_keys`]): each one of `capture::KEY_CHOICES` ("" none).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct ClickKeys {
    pub prevent: String,
    pub force: String,
    pub take: String,
}

/// The video the browser's quality menu asks about ([`Command::video_lookup`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct VideoLookup {
    /// What yt-dlp looks up: the video's own file or its stream's manifest when the page plays
    /// one, else the page.
    pub address: String,
    /// The title of the page the button was clicked on: a video yt-dlp knows only by its address
    /// is named by it (as [`Command::video_title`]).
    pub title: Option<String>,
    /// The browser's cookie store the page is in (Firefox's containers): a choice is only taken
    /// from the same one.
    pub store_id: Option<String>,
    /// Asked ahead, before a click (the pointer resting on the button, or over the video on its
    /// own page), so the choices are ready when the menu opens: started only while no other
    /// look-up runs (a click always finds a place), and stopped by [`Command::video_cancel`].
    pub prefetch: bool,
    /// `address` is what the page's player loaded itself (its stream's manifest, its own file),
    /// not the page: DDM reads a stream itself, with no yt-dlp, when it can.
    pub stream: bool,
}

/// A choice made in the browser's quality menu ([`Command::video_pick`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct VideoPick {
    /// The look-up's token.
    pub token: String,
    /// The choice's place in the look-up's `choices`.
    pub choice: usize,
    /// The cookie store the choice was made in: the look-up's, or it isn't taken.
    pub store_id: Option<String>,
}

impl Command {
    /// Asks for an answer (a JSON line) rather than "ok".
    pub fn wants_reply(&self) -> bool {
        self.query.is_some()
            || self.api.is_some()
            || self.action.is_some()
            || self.pair
            || self.video_lookup.is_some()
            || self.video_poll.is_some()
            || self.video_pick.is_some()
            || self.video_cancel.is_some()
            || self.asks_search()
    }

    /// A torrent search question (`search`, `search_details`, `search_now`): answered off the
    /// window's thread, by the search itself.
    pub fn asks_search(&self) -> bool {
        self.search.is_some()
            || self.search_details.is_some()
            || self.search_now.is_some()
            || self.search_ask_on.is_some()
    }
}

/// The answer to a browser's download the app leaves to that browser (`Command::browser_waits`)
/// because the user chose "Download with the browser" for its address a moment ago, after the
/// site's bot check turned DDM away (#376). The native host passes it on as the reply's
/// `declined`, and the extension lets the browser keep the download (an older one, which knows
/// no such code, does the same).
pub const HANDED_BACK: &str = "handed-back";

/// What the listener asks of a command before handing it to the app, on the connection's own
/// thread (the browser's download waits for no frame of the window): `Some(code)` answers it
/// that one-line code instead, and the app never sees it. Asked only of commands answered `ok`,
/// never of questions ([`Command::wants_reply`]).
pub type Gate = std::sync::Arc<dyn Fn(&Command) -> Option<&'static str> + Send + Sync>;

/// A command as the app receives it: requests that want an answer carry where to send it.
pub struct Incoming {
    pub cmd: Command,
    pub reply: Option<std::sync::mpsc::SyncSender<String>>,
    /// When the channel took it: the app logs how long a download handed over waited for the
    /// window's next pass (the time from a browser's click to Download File Info).
    pub at: std::time::Instant,
}

impl Incoming {
    /// `cmd`, taken now, with nowhere to answer.
    pub fn new(cmd: Command) -> Incoming {
        Incoming {
            cmd,
            reply: None,
            at: std::time::Instant::now(),
        }
    }
}

/// The app's command channel from inside its own process (the remote control, #141): where
/// commands go, and what wakes the app to read them.
#[derive(Clone)]
pub struct Sink {
    tx: Sender<Incoming>,
    wake: std::sync::Arc<dyn Fn() + Send + Sync>,
}

impl Sink {
    pub fn new(tx: Sender<Incoming>, wake: std::sync::Arc<dyn Fn() + Send + Sync>) -> Sink {
        Sink { tx, wake }
    }

    /// Hand `cmd` to the app and wait up to `wait` for its one-line answer (blocking). None:
    /// the app is quitting or didn't answer in time.
    pub fn ask(&self, cmd: Command, wait: Duration) -> Option<String> {
        let (rtx, rrx) = std::sync::mpsc::sync_channel(1);
        self.tx
            .send(Incoming {
                cmd,
                reply: Some(rtx),
                at: std::time::Instant::now(),
            })
            .ok()?;
        (self.wake)();
        rrx.recv_timeout(wait).ok()
    }

    /// Wake the app (to show something that changed: a device paired).
    pub fn wake(&self) {
        (self.wake)();
    }

    /// Hand `cmd` to the app and wake it, without waiting for an answer (the exit the Windows
    /// setup asks for by [`exit_signal_name`]'s event). False: the app is quitting.
    pub fn send(&self, cmd: Command) -> bool {
        let sent = self.tx.send(Incoming::new(cmd)).is_ok();
        if sent {
            (self.wake)();
        }
        sent
    }
}

#[derive(Serialize, Deserialize)]
struct Endpoint {
    port: u16,
    token: String,
    /// The app's process id (0: written by an older app), so a client that may bring windows to
    /// the front can let the app do it (the native host on Windows: `AllowSetForegroundWindow`).
    #[serde(default)]
    pid: u32,
}

/// The running app's process id, as its ipc.json says (None: not running, or an older app).
pub fn app_pid() -> Option<u32> {
    let ep: Endpoint = serde_json::from_slice(&std::fs::read(endpoint_path()?).ok()?).ok()?;
    (ep.pid != 0).then_some(ep.pid)
}

/// One request line: the token from ipc.json and the command's fields.
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[schemars(rename = "Request")]
struct Envelope {
    /// The `token` from ipc.json (it changes at every start of the app).
    token: String,
    #[serde(flatten)]
    cmd: Command,
}

/// The environment variable `DDM_<name>`, else `MDM_<name>`, its name in Dannex up to 0.6.5
/// (and in the scripts, services and containers set up then): the settings a person gives DDM
/// by its environment, `DATA_DIR` and a server's (`DOWNLOADS`, `REMOTE…`, docs/server.md), the
/// log's detail (`LOG`), native Wayland (`WAYLAND`). Developers' and tests' switches keep their
/// `MDM_` names only.
pub fn env_var_os(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(format!("DDM_{name}")).or_else(|| std::env::var_os(format!("MDM_{name}")))
}

/// [`env_var_os`] as text (None when it isn't valid Unicode).
pub fn env_var(name: &str) -> Option<String> {
    env_var_os(name).and_then(|v| v.into_string().ok())
}

/// The data folder a headless run was given (`--data`, #157), before anything reads it.
static DATA_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Use `dir` as the data folder from now on (over `DDM_DATA_DIR`): `--headless --data <dir>`.
pub fn set_data_dir(dir: PathBuf) {
    let _ = DATA_DIR.set(dir);
}

/// The app's data folder, `%APPDATA%\dannexdownloadmanager` (list, settings, channel, crash
/// log). The folder of the app's former codename, `idmnext`, is moved here once.
///
/// `DDM_DATA_DIR` (or `MDM_DATA_DIR`, [`env_var_os`]) overrides it (a separate instance with its
/// own list and channel: a server, tests, screenshots). Portable mode: a writable `data` folder
/// next to the program holds it all.
///
/// Worked out once per run and kept (#565): the window asks for it on every tick (torrents'
/// state, the list), and the portable check below reads and writes the disk, so a slow disk
/// held the window up. A folder given on the command line is still taken first.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = DATA_DIR.get() {
        return Some(dir.clone());
    }
    static RESOLVED: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    once(&RESOLVED, || {
        if let Some(dir) = env_var_os("DATA_DIR") {
            return Some(PathBuf::from(dir));
        }
        if let Some(dir) = portable_dir() {
            return Some(dir);
        }
        let base = dirs::data_dir()?;
        let dir = base.join("dannexdownloadmanager");
        let legacy = base.join("idmnext");
        if !dir.exists() && legacy.is_dir() {
            let _ = std::fs::rename(&legacy, &dir);
        }
        Some(dir)
    })
}

/// `cell`'s value, worked out by `make` the first time only.
fn once<T: Clone>(cell: &std::sync::OnceLock<T>, make: impl FnOnce() -> T) -> T {
    cell.get_or_init(make).clone()
}

/// Create the data folder `dir`, readable by its owner only on Linux and macOS (it holds the
/// command channel's token and the saved logins; a home folder is often open to other users).
pub fn private_dir(dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Write `bytes` to `path` atomically, readable by its owner only (Linux and macOS: mode 0600;
/// Windows: the profile's own access rules).
pub fn private_write(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    craft_atomic::WriteOptions::default()
        .with_new_file_permissions(craft_atomic::NewFilePermissions::Private)
        .atomic_write(path, bytes)
}

/// Portable mode: the `data` folder next to the program, when it exists and can be written
/// (else the profile folder is used). Nothing is written to the registry in this mode.
/// Asked once per run and kept, like [`data_dir`] (#565).
pub fn portable_dir() -> Option<PathBuf> {
    static PORTABLE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    once(&PORTABLE, portable_dir_now)
}

fn portable_dir_now() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.join("data");
    if !dir.is_dir() {
        return None;
    }
    let probe = dir.join(".write-test");
    let writable = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    writable.then_some(dir)
}

/// Become the one running instance: an OS lock on `instance.lock` in the data folder, held for
/// as long as the returned file lives. `None` when another instance holds it (or is starting).
pub fn instance_lock() -> Option<std::fs::File> {
    let dir = data_dir()?;
    private_dir(&dir).ok()?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("instance.lock"))
        .ok()?;
    file.try_lock().ok()?;
    Some(file)
}

/// Hand `cmd` to the instance that holds the lock, waiting up to `wait` for it to start
/// listening (it may have just been launched too).
pub fn send_waiting(cmd: &Command, wait: Duration) -> Result<(), String> {
    let start = std::time::Instant::now();
    loop {
        match send(cmd) {
            Ok(()) => return Ok(()),
            Err(e) if start.elapsed() >= wait => return Err(e.to_string()),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

pub fn endpoint_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join("ipc.json"))
}

/// Ask the running app something (automation API) and return its one-line answer.
pub fn request(cmd: &Command) -> Result<String, String> {
    exchange(cmd, ANSWER_WAIT).map_err(|e| e.to_string())
}

/// Ask the running app something and return its one-line answer, whatever it is (an older app
/// answers `ok` to a question it doesn't know); or why it didn't reach an app: none listens
/// (`NotRunning`), or it took the line but gave no answer (`Refused`). Never starts one.
///
/// It waits a second longer than the app's channel gives the app (2 s), so an app
/// too busy to answer in time is heard saying `timeout` rather than taken for a closed line.
pub fn request_checked(cmd: &Command) -> Result<String, SendError> {
    exchange(cmd, REPLY_WAIT + Duration::from_secs(1))
}

/// How long a client reads for its answer (`send`, `request`).
const ANSWER_WAIT: Duration = Duration::from_secs(2);
/// How long the channel waits for the app's answer to a question before saying `timeout`.
const REPLY_WAIT: Duration = Duration::from_secs(2);

/// Why a command didn't reach the app.
#[derive(Debug)]
pub enum SendError {
    /// No app listens (no channel file, or nothing at its port): starting one may help.
    NotRunning(String),
    /// An app answered but didn't take it (`too-large`, `gone` while it quits, …), or stopped
    /// answering: starting another can't help.
    Refused(String),
}

impl std::fmt::Display for SendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SendError::NotRunning(e) => write!(f, "not running: {e}"),
            SendError::Refused(e) => write!(f, "refused: {e}"),
        }
    }
}

/// Send `cmd` to a running Dannex Download Manager.
pub fn send(cmd: &Command) -> Result<(), SendError> {
    let ack = exchange(cmd, ANSWER_WAIT)?;
    if ack.trim() == "ok" {
        Ok(())
    } else {
        Err(SendError::Refused(if ack.is_empty() {
            "no answer".into()
        } else {
            ack
        }))
    }
}

/// Whether a copy of DDM may be running: false only when the data folder's instance lock
/// ([`instance_lock`], which every running copy holds) can be taken (and it is let go at once);
/// without a lock file it can't tell, and the connection says. Asked before
/// connecting: Windows takes two seconds to refuse a port nobody listens on (the connection's
/// 500 ms limit cut it short), which every start while DDM wasn't running paid, the browser's
/// hand-over and the command line too, for the ipc.json a closed DDM leaves behind.
fn instance_running() -> bool {
    data_dir().is_some_and(|dir| instance_running_in(&dir))
}

fn instance_running_in(dir: &std::path::Path) -> bool {
    let Ok(file) = std::fs::OpenOptions::new()
        .write(true)
        .open(dir.join("instance.lock"))
    else {
        return true;
    };
    match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(_) => true,
    }
}

/// One request line out, one answer line back (read for up to `wait`).
fn exchange(cmd: &Command, wait: Duration) -> Result<String, SendError> {
    let not_running = |e: String| SendError::NotRunning(e);
    let refused = |e: std::io::Error| SendError::Refused(e.to_string());
    if !instance_running() {
        return Err(not_running("no copy holds the instance lock".into()));
    }
    let path = endpoint_path().ok_or_else(|| not_running("no data dir".into()))?;
    let ep: Endpoint =
        serde_json::from_slice(&std::fs::read(&path).map_err(|e| not_running(e.to_string()))?)
            .map_err(|e| not_running(e.to_string()))?;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, ep.port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(500))
        .map_err(|e| not_running(e.to_string()))?;
    s.set_read_timeout(Some(wait)).ok();
    let line = serde_json::to_string(&Envelope {
        token: ep.token,
        cmd: cmd.clone(),
    })
    .map_err(|e| SendError::Refused(e.to_string()))?;
    s.write_all(format!("{line}\n").as_bytes())
        .map_err(refused)?;
    let mut ack = String::new();
    BufReader::new(s).read_line(&mut ack).map_err(refused)?;
    Ok(ack.trim_end().to_owned())
}

/// Start listening; commands arrive on `tx` and `wake` is called for each (repaint the UI).
pub fn serve(tx: Sender<Incoming>, wake: impl Fn() + Send + Sync + 'static) -> std::io::Result<()> {
    serve_gated(tx, wake, None)
}

/// [`serve`], each command answered `ok` asked of `gate` first (the window's app: the
/// downloads it hands back to the browser, #376).
pub fn serve_gated(
    tx: Sender<Incoming>,
    wake: impl Fn() + Send + Sync + 'static,
    gate: Option<Gate>,
) -> std::io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.local_addr()?.port();
    let token = random_token();
    if let Some(path) = endpoint_path() {
        if let Some(dir) = path.parent() {
            private_dir(dir)?;
        }
        let json = serde_json::to_vec(&Endpoint {
            port,
            token: token.clone(),
            pid: std::process::id(),
        })
        .map_err(std::io::Error::other)?;
        private_write(&path, &json)?;
    }
    std::thread::Builder::new()
        .name("ddm-ipc".into())
        .spawn(move || accept_loop(listener, token, tx, wake, gate))?;
    Ok(())
}

/// Connections handled at once; more are closed unanswered.
const MAX_IN_FLIGHT: usize = 8;

/// Each loopback connection on its own thread (a slow or hostile client can't hold up a real
/// command), at most `MAX_IN_FLIGHT` at a time.
fn accept_loop(
    listener: TcpListener,
    token: String,
    tx: Sender<Incoming>,
    wake: impl Fn() + Send + Sync + 'static,
    gate: Option<Gate>,
) {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (token, wake) = (Arc::new(token), Arc::new(wake));
    let in_flight = Arc::new(AtomicUsize::new(0));
    for conn in listener.incoming().flatten() {
        if !conn.peer_addr().is_ok_and(|a| a.ip().is_loopback()) {
            continue;
        }
        if in_flight.fetch_add(1, Ordering::SeqCst) >= MAX_IN_FLIGHT {
            in_flight.fetch_sub(1, Ordering::SeqCst);
            continue; // dropped: closes the connection
        }
        let (token, wake, tx, slot) = (token.clone(), wake.clone(), tx.clone(), in_flight.clone());
        let gate = gate.clone();
        let spawned = std::thread::Builder::new()
            .name("ddm-ipc-conn".into())
            .spawn(move || {
                handle(&conn, &token, &tx, &*wake, gate.as_ref());
                slot.fetch_sub(1, Ordering::SeqCst);
            });
        if spawned.is_err() {
            in_flight.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

fn handle(
    conn: &TcpStream,
    token: &str,
    tx: &Sender<Incoming>,
    wake: &dyn Fn(),
    gate: Option<&Gate>,
) {
    let line = match read_request(conn) {
        Ok(line) => line,
        // Said so, so the browser's host doesn't take silence for an app that isn't there.
        Err(Some(TooLarge)) => {
            let _ = (&*conn).write_all(b"too-large\n");
            linger_close(conn);
            return;
        }
        Err(None) => return,
    };
    // A web page reaching the port (fetch / form post): no answer at all.
    if looks_like_http(&line) {
        return;
    }
    let reply = match serde_json::from_str::<Envelope>(&line) {
        Ok(env) if same_secret(&env.token, token) => {
            if env.cmd.wants_reply() {
                // The app answers on its next frame (woken now); a stuck app means no answer.
                // `timeout` therefore always means the app has the command and will act on it
                // (the browser's host counts on that: a quality menu's choice is then `sent`);
                // an app that is quitting never gets it, and says `gone`, as for a command.
                let (rtx, rrx) = std::sync::mpsc::sync_channel(1);
                if tx
                    .send(Incoming {
                        cmd: env.cmd,
                        reply: Some(rtx),
                        at: std::time::Instant::now(),
                    })
                    .is_err()
                {
                    let _ = (&*conn).write_all(b"gone\n");
                    return;
                }
                wake();
                let answer = rrx
                    .recv_timeout(REPLY_WAIT)
                    .unwrap_or_else(|_| "timeout".into());
                let _ = (&*conn).write_all(format!("{answer}\n").as_bytes());
                return;
            }
            // Left to whoever sent it, unseen by the app (a browser's download handed back to
            // it, #376): answered here at once.
            if let Some(code) = gate.and_then(|g| g(&env.cmd)) {
                let _ = (&*conn).write_all(format!("{code}\n").as_bytes());
                return;
            }
            // The app is quitting (its receiver gone): the command would be lost.
            if tx.send(Incoming::new(env.cmd)).is_err() {
                "gone\n"
            } else {
                wake();
                "ok\n"
            }
        }
        _ => "denied\n",
    };
    let _ = (&*conn).write_all(reply.as_bytes());
}

/// Close after an answer given before the request was read to its end: no more writing, then
/// what the client still sends is read and dropped (up to a limit, for a second at most).
/// Closing with it unread makes the system reset the connection (macOS at once), and a reset can
/// lose the answer before the client reads it.
fn linger_close(conn: &TcpStream) {
    use std::io::Read;
    let _ = conn.shutdown(std::net::Shutdown::Write);
    let _ = conn.set_read_timeout(Some(Duration::from_millis(250)));
    let start = std::time::Instant::now();
    let mut drained = 0;
    let mut chunk = vec![0u8; 64 << 10];
    while drained < 4 * MAX_REQUEST && start.elapsed() < Duration::from_secs(1) {
        match (&*conn).read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => drained += n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => break,
        }
    }
}

/// An HTTP request line (`POST / HTTP/1.1`) instead of our JSON.
fn looks_like_http(line: &str) -> bool {
    let line = line.trim_end_matches('\r');
    line.rsplit(' ')
        .next()
        .is_some_and(|v| v.starts_with("HTTP/"))
}

/// Token comparison in time independent of where the first difference is.
fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// The largest message the browser's native host takes from the extension (a download with
/// its cookies and a form's body); a request line carrying one, escaped, fits `MAX_REQUEST`.
pub const MAX_MESSAGE: usize = 1 << 20;
/// Largest request line accepted, and the time a client gets to send it.
const MAX_REQUEST: usize = 2 * MAX_MESSAGE + 4096;
const REQUEST_DEADLINE: Duration = Duration::from_secs(3);

/// A request line over `MAX_REQUEST`.
struct TooLarge;

/// One request line, read with a size cap checked as bytes arrive and an overall deadline, so a
/// client trickling bytes (or a web page probing the port) can't hold the listener. `Err(None)`:
/// nothing usable (closed, too slow, not UTF-8).
fn read_request(conn: &std::net::TcpStream) -> Result<String, Option<TooLarge>> {
    use std::io::Read;
    let start = std::time::Instant::now();
    conn.set_read_timeout(Some(Duration::from_millis(250)))
        .map_err(|_| None)?;
    let mut buf = Vec::new();
    // Large reads: a request up to the limit (2 MB) comes in well within the deadline even on a
    // busy machine (4 KB reads ran past it on a CI Mac).
    let mut chunk = vec![0u8; 64 << 10];
    loop {
        if buf.len() > MAX_REQUEST {
            return Err(Some(TooLarge));
        }
        if start.elapsed() > REQUEST_DEADLINE {
            return Err(None);
        }
        match (&*conn).read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if let Some(i) = buf.iter().position(|&b| b == b'\n') {
                    buf.truncate(i);
                    break;
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return Err(None),
        }
    }
    if buf.len() > MAX_REQUEST {
        return Err(Some(TooLarge));
    }
    String::from_utf8(buf).map_err(|_| None)
}

/// 128 random bits from the OS, as hex (no extra crate: the std hasher's per-process keys).
/// The channel's token, and each look-up's of the browser's quality menu
/// (crates/app/src/videolookup.rs).
pub fn random_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    (0..4)
        .map(|i| {
            let mut h = RandomState::new().build_hasher();
            h.write_u64(i ^ std::process::id() as u64);
            format!("{:016x}", h.finish())
        })
        .collect()
}

/// The argument every startup entry passes (the Run key, the XDG autostart entry, the
/// LaunchAgent, the installer's), and the browser's native host when it starts DDM: DDM starts in
/// the notification area ([`Command::startup`]).
pub const STARTUP: &str = "/startup";

/// The video and sound files the Dannex Player opens from the system: what a bare file on the
/// command line is played as ("Open with", the default player), and the types DDM offers to open
/// (Windows' Default apps, Linux's desktop entry).
pub const PLAYER_EXTS: [&str; 25] = [
    "mp4", "m4v", "mkv", "webm", "avi", "mov", "wmv", "flv", "mpg", "mpeg", "ts", "m2ts", "mts",
    "3gp", "ogv", "mp3", "m4a", "aac", "flac", "ogg", "oga", "opus", "wav", "wma", "mka",
];

/// Whether `a` names a file the Dannex Player opens (`PLAYER_EXTS`).
fn player_file(a: &str) -> bool {
    std::path::Path::new(a)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| PLAYER_EXTS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// The switches [`parse_args`] knows: what ends `/play`'s files (a Linux path starts with `/`
/// too, and is never one of these).
const SWITCHES: [&str; 13] = [
    "d", "p", "f", "a", "n", "s", "q", "h", "exit", "startup", "show", "play", "updated",
];

fn switch(a: &str) -> bool {
    a.starts_with(['/', '-'])
        && SWITCHES
            .iter()
            .any(|s| a.trim_start_matches(['/', '-']).eq_ignore_ascii_case(s))
}

/// Parse IDM's command line: `/d URL [/p dir] [/f name] [/a] [/n] [/q] [/s]` (case-insensitive;
/// `-d` also accepted), and DDM's `/play <file>...`. Returns None when there is nothing to do.
pub fn parse_args(args: &[String]) -> Option<Command> {
    let mut cmd = Command::default();
    let mut it = args.iter().peekable();
    let mut any = false;
    while let Some(a) = it.next() {
        let flag = a.trim_start_matches(['/', '-']).to_ascii_lowercase();
        match flag.as_str() {
            "play" if switch(a) => {
                while let Some(f) = it.next_if(|f| !switch(f)) {
                    cmd.play.push(f.clone());
                }
            }
            "d" => cmd.url = it.next().cloned(),
            "p" => cmd.dir = it.next().cloned(),
            "f" => cmd.name = it.next().cloned(),
            "a" => cmd.later = true,
            "n" => cmd.silent = true,
            "s" => cmd.start_queue = true,
            "q" | "h" => {}
            "exit" => cmd.exit = true,
            "startup" => cmd.startup = true,
            "show" => cmd.show = it.next().map(|w| w.to_ascii_lowercase()),
            // A bare magnet link, eD2k link, .torrent file or Metalink file (what Windows passes
            // for an association, or "Open with").
            _ if a
                .get(..7)
                .is_some_and(|s| s.eq_ignore_ascii_case("magnet:"))
                || a.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("ed2k:"))
                || [".torrent", ".metalink", ".meta4"]
                    .iter()
                    .any(|ext| a.to_ascii_lowercase().ends_with(ext)) =>
            {
                cmd.url = Some(a.clone());
            }
            // A video or sound file (what the system passes "Open with" or the default player).
            _ if player_file(a) => cmd.play.push(a.clone()),
            _ => continue,
        }
        any = true;
    }
    any.then_some(cmd)
}

#[cfg(test)]
mod tests;
