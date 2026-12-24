//! App settings, saved with the download list (store.rs). Defaults are IDM 6.42's
//! (notes/ui-spec/options-dialog.md, scheduler-and-misc.md).

use mdm_ipc::capture::host_matches;
use serde::{Deserialize, Serialize};

mod account;
mod categories;
mod defaults;
mod disk;
mod dns;
mod downloads;
mod ed2k;
mod history;
mod merge;
mod migrate;
mod own_net;
mod proxy;
pub(crate) mod sealed;
mod sealed_logins;
mod site_cookies;
mod sites;
#[cfg(test)]
pub(crate) mod tests;
mod torrents;

pub use self::account::*;
pub use self::defaults::*;
pub(crate) use self::disk::fnv;
pub use self::dns::*;
pub(crate) use self::downloads::joined_archive_passwords;
pub use self::history::*;
use self::migrate::automatic_agent;
pub use self::own_net::*;
pub use self::site_cookies::*;
pub use self::sites::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Downloads → Speed Limiter → Turn on / Turn off.
    pub speed_limit_on: bool,
    /// "Maximum download speed for one file", KBytes/sec (IDM default 10).
    pub speed_limit_kb: u64,
    /// "Always turn on Speed Limiter on … startup".
    pub limiter_on_startup: bool,
    /// Beyond IDM (D-012): one limit for all downloads together, optionally only while the
    /// user is at the computer. Off by default.
    pub global_limit_on: bool,
    pub global_limit_kb: u64,
    pub global_only_active: bool,
    /// Options → Connection → "Default max. conn. number" (IDM default 8).
    pub max_connections: u32,
    /// Beyond IDM (issue #12): "Allow more than 32 connections" raises the ceiling of that
    /// number and of the exceptions from `MAX_CONNECTIONS` to `MAX_CONNECTIONS_UNLOCKED`.
    pub many_connections: bool,
    /// Show the "Download complete" dialog (Options → Downloads).
    pub show_complete: bool,
    /// Options → Downloads → Customize "Download progress" dialog: how a download's progress
    /// window opens when it is started or resumed (shown, minimized, or hidden in the
    /// notification area). A queue's downloads start with theirs hidden whatever this says.
    pub progress_view: crate::progress::ProgressView,
    /// The same dialog: a new progress window shows its Speed Limiter and When done
    /// tabs (both on, as IDM's); one unticked starts hidden in every window (its "Hide tab" and
    /// the tab row's "Show hidden tabs" still act on one window).
    pub progress_tab_limiter: bool,
    pub progress_tab_completion: bool,
    /// List right-click → On Double click: Open (true) or Properties (IDM default).
    pub double_click_open: bool,
    /// Ask before deleting downloads ("Don't show this again" clears it).
    pub confirm_delete: bool,
    /// Categories pane frame width (IDM: 143, frame x 6..149); dragged with the splitter.
    pub categories_width: u32,
    /// The main window as last left: position and size (x, y, width, height, in points at 100 %
    /// interface size: the system's own logical pixels), and maximized.
    pub window: Option<[i32; 4]>,
    /// Windows: that place in the screen's pixels, the one thing monitors of different scales
    /// share (`dialogs::places::main_opens`).
    pub window_pixels: Option<[i32; 2]>,
    pub window_maximized: bool,
    /// The Categories pane shown, its branches open (All, Unfinished, Finished, Queues),
    /// and the node last shown.
    pub show_categories: bool,
    pub branches: [bool; 4],
    pub view: Option<crate::app::View>,
    /// View → Follow the system's dark mode (IDM 6.37): follow Windows' dark app mode; off = always light.
    pub dark_mode_support: bool,
    /// View → Always dark (#60): dark whatever the system says (a desktop that reports no
    /// preference, or a dark DDM on a light desktop).
    pub always_dark: bool,
    /// The look (#45): a built-in theme's id ("classic", the default) or a theme file's name in
    /// the data folder's `themes` folder (crate::themefile).
    pub theme: String,
    /// View → Draw with (#89): OpenGL or Direct3D (Windows only), used from the next start.
    /// None: DDM's default (`renderer::DEFAULT`), which may change.
    pub renderer: Option<crate::renderer::Api>,
    /// View → Interface size (#262), percent: one of `crate::scale::STEPS` (100 to 200). Every
    /// window drawn that much larger than the display's own scale makes it.
    pub interface_size: u16,
    /// View → Text (Windows): smooth text as Windows' modern apps draw it, or the classic
    /// controls' hinted, whole-pixel look, the default (`crate::theme::set_smooth_text`): text
    /// doesn't change look on an update; a dense screen can choose Smooth.
    pub smooth_text: bool,
    /// View → Font: how large the download list writes its rows (the theme's own size, Normal,
    /// by default; a size a later DDM saved reads as Normal), and its file names in bold (off).
    pub list_font: crate::list::FontSize,
    pub list_bold_names: bool,
    /// Scheduler → Download limits: "Download no more than `limits_mb` MBytes every
    /// `limits_hours` hours" (IDM defaults 200 / 5), with a warning before stopping.
    pub limits_on: bool,
    pub limits_mb: u32,
    pub limits_hours: u32,
    pub limits_warn: bool,

    // ---- Options (notes/ui-spec/options-dialog.md; IDM 6.42 defaults unless noted) ----
    /// General: start with Windows. IDM's default is on; ours is off until the user asks
    /// (a download manager shouldn't register itself silently).
    pub launch_on_startup: bool,
    /// View → Language: a catalog's code (`ar`, `pt-br`…); `None` follows Windows.
    pub language: Option<String>,
    /// The language has been chosen once (in the installer's wizard or the first start's
    /// picker); until then the first start asks (langpick.rs).
    pub language_asked: bool,
    /// The video helpers (yt-dlp, ffmpeg) were offered once, at a start (DDM up to 2.0). They
    /// come by themselves now (autohelpers.rs); kept so the settings read and save as before.
    pub helpers_asked: bool,
    /// The browser extension is offered at each start until a browser has it, unless "Don't ask
    /// again" was pressed (extension.rs).
    pub extension_never_ask: bool,
    /// Test browser integration: Chrome and Edge offer the extension by themselves, at their next
    /// start (crates/nmhost writes the offer where their makers document it; the person accepts
    /// it there). On by default, as before 2.5, when Chrome alone did.
    pub extension_offers: bool,
    /// The browsers installed when DDM last looked (a start): one that is new since, without the
    /// extension, is offered it once. Empty until the first look, which offers nothing.
    pub extension_browsers: Vec<String>,
    /// General: offer to download (Download File Info) links of the listed file types copied
    /// to the clipboard. On by default: without the browser extension, copying a link is the
    /// quickest way in.
    pub clipboard_autostart: bool,
    /// General: Minimize hides the main window, and a download's progress window, to the
    /// notification area, as closing the main window does (#63). Off by default (1.0): Minimize
    /// leaves the window in the taskbar, as IDM's does, and only the × hides it in the tray (the
    /// owner found the taskbar button vanishing on a minimize confusing). Only where a tray shows
    /// DDM's icon; on, only a minimize asked in the window (its title bar's button, its system
    /// menu) hides it, never a click on its taskbar button (win32::main_minimize_to_tray).
    pub minimize_to_tray: bool,
    /// The settings were saved once Minimize to the notification area was off by default:
    /// `minimize_to_tray` is the user's own choice. A list from before (false here) had it on
    /// as that version's default, so it is turned off once as the list loads (store.rs).
    #[serde(default)]
    pub minimize_default_off: bool,
    /// General: closing the main window keeps DDM running, hidden in the notification area (else
    /// closing quits). On by default, for existing lists too, in every copy. Only where a tray
    /// shows DDM's icon.
    pub close_to_tray: bool,
    pub advanced_integration: bool,
    /// General: "Capture downloads from the following browsers" (name, on).
    pub browsers: Vec<(String, bool)>,
    /// General → Add browser...: the browsers the user added, (name, program), each listed in
    /// `browsers` by that name too. The native host knows one by the program that started it
    /// (mdm_ipc::capture::CaptureRules::custom_name).
    pub custom_browsers: Vec<(String, String)>,
    /// File types: extensions taken over automatically (space separated).
    pub auto_types: String,
    /// File types: sites (space separated) and addresses never taken over.
    pub excluded_sites: String,
    pub excluded_addresses: Vec<String>,
    /// General → Download panels: the download button over videos in the browsers, and the
    /// sites it stays off (space separated; the native host reads both, mdm_ipc::capture).
    pub video_panel: bool,
    pub video_panel_sites: String,
    /// Download panels (beyond IDM): the button over videos, over sound players; not over media
    /// shorter than so many seconds (0: any); the corner it shows in first
    /// (`mdm_ipc::capture::PANEL_CORNERS`). The native host hands them to the extension.
    pub video_panel_video: bool,
    pub video_panel_audio: bool,
    pub video_panel_min_s: u32,
    pub video_panel_corner: String,
    /// Download panels: the button's size and look (`mdm_ipc::capture::PANEL_SIZES`,
    /// `PANEL_LOOKS`).
    pub video_panel_size: String,
    pub video_panel_look: String,
    /// General: also take the listed types the browser would open itself (a PDF in its viewer,
    /// an MP3 in its player); holding Alt while clicking leaves one to the browser.
    pub capture_opened: bool,
    /// File types: files smaller than this (KB) stay with the browser; 0 takes any size.
    pub capture_min_kb: u64,
    /// General → Keys...: the keys that, held while clicking a link in the browser, leave it to
    /// the browser, and those that have DDM take it whatever its type
    /// (`mdm_ipc::capture::KEY_CHOICES`; "" none). The extension's page.js goes by them.
    pub key_prevent: String,
    pub key_force: String,
    /// Keys...: the keys that have DDM take the file a click leads to, only that one (off by
    /// default).
    #[serde(default)]
    pub key_take: String,
    /// General → Customize DDM menu items...: the right-click items the browsers don't show
    /// (`mdm_ipc::capture::MENU_ITEMS`' names; empty: all of them).
    pub browser_menu_hidden: Vec<String>,
    /// There too: the sites whose open tabs Download links from all open tabs reads
    /// (space-separated, `*` as in the sites left to the browser; empty: every web page open).
    pub tab_sites: String,
    /// Options → Regional: how dates and times are written.
    pub regional: crate::regional::Regional,
    /// Save to: a folder per category (category label → folder); missing = the default.
    pub category_dirs: Vec<(String, String)>,
    pub change_folder_on_last: bool,
    /// Every download is saved to General's folder, whatever its category.
    #[serde(default)]
    pub one_folder: bool,
    /// The addresses typed into Add URL and the folders downloads were saved to, newest first
    /// (the Address and Save As drop lists, as IDM's UrlHistory.txt).
    pub url_history: Vec<String>,
    pub folder_history: Vec<String>,
    pub set_creation_date: bool,
    /// Save to → Temporary directory: where downloads keep their part files until they are
    /// complete (mdm_engine::naming::set_temp_dir); empty (the default), DDM's own temporary
    /// folder, or a hidden `.ddm` beside files on another drive (no copying at the end).
    pub temp_dir: String,
    /// Downloads → Virus checking settings: check finished files of `virus_types` (space
    /// separated, as File types) with `virus_program`, run with `virus_args` (`[FILE]` the file;
    /// viruscheck.rs).
    pub virus_check: bool,
    pub virus_program: String,
    pub virus_args: String,
    pub virus_types: String,
    /// Downloads → Virus checking → "Mark downloaded files as coming from the internet": Windows'
    /// Mark of the Web, macOS' quarantine, Linux's origin attribute (crate::safety); on by default.
    pub mark_of_web: bool,
    /// "Look up programs and archives on VirusTotal": their SHA-256 (never the file) sent as they
    /// finish, with `vt_key`, the user's own free API key (crate::safety).
    pub vt_auto: bool,
    /// In the system's keychain, or sealed on disk, like the proxy's password (`for_disk`).
    #[serde(with = "sealed")]
    pub vt_key: String,
    /// Downloads.
    pub show_start_dialog: bool,
    pub only_add_to_queue: bool,
    pub start_immediately: bool,
    pub queue_panel_later: bool,
    pub queue_panel_batch: bool,
    pub ignore_mtime: bool,
    /// "If a duplicate download link is added": 0 ask, 1 numbered name, 2 overwrite,
    /// 3 complete → show the complete dialog, else resume.
    pub duplicate_action: u8,
    /// Downloads → "When a download fails, try again": this many times, 0 never, None for as long
    /// as it takes (autoresume.rs). A queue's downloads go by the queue's own number.
    pub retry_failed: Option<u32>,
    /// "User-Agent for manually added downloads": the user's, or empty for the automatic one
    /// (the default browser's, #668: `mdm_engine::agent::automatic`). Saved before #668 as
    /// Internet Explorer 11's, the default then: read as empty (`own_user_agent`), which an older
    /// DDM reads as its default again.
    #[serde(deserialize_with = "automatic_agent")]
    pub user_agent: String,
    /// Connection: the sites with settings of their own (settings/sites.rs).
    pub sites: Vec<Site>,
    /// Connection's Exceptions of a list from before those (server, number): read, and moved
    /// into them as the list loads (`exceptions_into_sites`); written from them for a DDM from
    /// before, which reads only these (`sites_as_exceptions`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub conn_exceptions: Vec<(String, u32)>,
    /// Proxy / Socks: 0 none (straight to the server), 1 system, 2 automatic script, 3 manual.
    pub proxy_mode: u8,
    /// The settings were saved once "No proxy" meant a direct connection. In a list from before
    /// (false here) it meant the system's proxy while `proxy_from_browser` was on: it becomes
    /// "Use system settings" once, as the list loads (`keep_the_system_proxy`).
    #[serde(default)]
    pub no_proxy_direct: bool,
    pub proxy_from_browser: bool,
    pub proxy_script: String,
    pub proxy_host: String,
    pub proxy_port: String,
    pub proxy_user: String,
    /// Sealed on disk like Sites Logins' passwords (`sealed`); a plain one from before still reads.
    #[serde(with = "sealed")]
    pub proxy_pass: String,
    pub proxy_http: bool,
    pub proxy_https: bool,
    /// Connection → DNS (#36): 0 the system's, 1 plain DNS, 2 DNS over TLS, 3 DNS over HTTPS.
    pub dns_mode: u8,
    /// A service of `mdm_engine::dns::PRESETS` by id, or "custom".
    pub dns_provider: String,
    /// Custom: the servers (plain, TLS) or the DoH server's addresses (optional), as typed.
    pub dns_servers: String,
    /// Custom DNS over TLS: the name the servers' certificate shows.
    pub dns_tls_name: String,
    /// Custom DNS over HTTPS: the address (`https://.../dns-query`).
    pub dns_doh_url: String,
    /// NextDNS: the configuration ID (six hex digits), or none.
    pub dns_nextdns_id: String,
    /// When the chosen DNS can't be reached, ask the system's (off: strict).
    pub dns_fallback: bool,
    /// Options → Proxy / Socks → Network adapter (#35): every connection goes through this
    /// adapter (its name as the system shows it, or one of its addresses), or none at all; ""
    /// lets the system choose.
    pub net_adapter: String,
    /// "Use FTP in PASV mode": passive data connections (the client connects; works behind
    /// NAT), else active. Named anew when FTP arrived: `ftp_pasv` was saved as false while
    /// the box was greyed.
    pub ftp_passive: bool,
    /// Options → Connection: "Use other servers with the same file": a download also takes
    /// parts from other servers proven to have the same file (`mdm_engine::sources`).
    pub multi_source: bool,
    /// Sites Logins: (site/path, user, password). The passwords are written sealed for this
    /// Windows account (`sealed_logins`).
    #[serde(with = "sealed_logins")]
    pub site_logins: Vec<(String, String, String)>,
    /// Sites Logins by cookies: the person's own sign-in to a site, from a cookies.txt file or a
    /// pasted Cookie header (`site_cookies`), sealed as the passwords are. Listed after the
    /// passwords on the page.
    pub site_cookies: Vec<SiteCookies>,
    /// Options → Accounts (#44): debrid service accounts, in the order they are asked.
    pub debrid_accounts: Vec<DebridAccount>,
    /// "Download supported file-host links through these accounts".
    pub debrid_on: bool,
    /// Options → Accounts (#44): magnet links and .torrent files go to the first account, whose
    /// service downloads them; their files then come over HTTP. No peer connections. Off: as
    /// before, through the torrent engine.
    pub debrid_torrents: bool,
    /// Options → Accounts (#44): a magnet link or a .torrent is asked about first at the first
    /// account whose service says which torrents it has; one it has goes through it (ready at
    /// once), every other to peers. On by default; `debrid_torrents` sends them all.
    pub debrid_cached: bool,
    /// Sounds: download complete, download failed, queue started, queue stopped/finished.
    pub sounds: [(bool, String); 4],
    /// The local automation API (beyond IDM): status queries over the command channel. Off by
    /// default; `dannexdownloadmanager-cli api on` turns it on.
    pub automation_api: bool,
    /// Options → Remote (#141, beyond IDM): paired phones and computers on the local network
    /// add and control downloads (crates/remote). Off by default.
    pub remote_on: bool,
    /// Its port.
    pub remote_port: u16,
    /// Options → Remote → aria2 programs... (beyond IDM): AriaNg and aria2's browser add-ons
    /// send downloads to DDM over aria2's JSON-RPC (crates/remote aria2.rs). Off by default.
    pub aria2_on: bool,
    /// Its port (aria2's own, 6800, by default).
    pub aria2_port: u16,
    /// aria2's secret its programs send first in each call; made when it is turned on.
    pub aria2_secret: String,
    /// Also from other devices on the local network (with a secret only).
    pub aria2_lan: bool,
    /// Where it listens: "" every local network address, `127.0.0.1` this computer only, or
    /// one address (`mdm_remote::addrs::chosen`).
    pub remote_listen: String,
    /// Options → Remote, LAN Boost (beyond IDM, crates/lan): the paired DDMs on the home network
    /// give each other the files they have or are downloading. Off by default; on the remote
    /// control's listener, address and port.
    pub lan_boost: bool,
    /// Options → Remote: a paired phone reaches this computer from any network (crates/reach),
    /// through relays when no direct path works. On by default.
    pub remote_anywhere: bool,
    /// The relay it uses: "" iroh's public ones, else a relay's URL (one of the user's own).
    pub remote_relay: String,
    /// Where files from paired phones go: "" the download folder sorted into category folders,
    /// as a download is; "ask" asked each time; "per-phone" the download folder, in a folder of
    /// each phone's name; else that folder.
    pub phone_files: String,
    /// The folder chosen last when asked.
    pub phone_files_last: String,
    /// A paired device's own folder for its files (its id → the folder), before `phone_files`.
    pub phone_folders: std::collections::BTreeMap<String, String>,
    /// Ask before taking a file from a phone that is very large (4 GB or more) or would leave its
    /// drive nearly full (Options → Remote → Files and reach). On by default.
    pub phone_ask_big: bool,
    /// After a download (beyond IDM, crate::after): what each category's downloads, or one
    /// download, are converted to and sent to once finished, and how.
    pub after: crate::after::Rules,
    /// Torrents keep sharing after they finish (D-018: off; a finished torrent stops, like any
    /// download).
    pub torrent_keep_sharing: bool,
    /// Windows opens magnet links and .torrent files with DDM (D-018: opt-in, current user).
    pub torrent_associations: bool,
    /// Torrent settings → Network (#40, `torrent_config`): accept incoming connections, map
    /// the port with the router's UPnP, a fixed port (0: any, picked at each start), the DHT,
    /// finding peers on the local network.
    pub torrent_incoming: bool,
    pub torrent_upnp: bool,
    /// uTP (BEP 29) besides TCP, on the same port (on by default, as in most clients).
    pub torrent_utp: bool,
    pub torrent_port: u16,
    pub torrent_dht: bool,
    pub torrent_lsd: bool,
    /// More torrent settings → Encryption: connections to peers encrypted when the peer can
    /// (Prefer, the default), always (Require: the others are refused) or never (Disabled).
    pub torrent_encryption: mdm_torrent::Encryption,
    /// Torrents go through Proxy / Socks' SOCKS5 proxy (a manual `socks5://` one only).
    pub torrent_proxy: bool,
    /// A blocklist's address (empty: none), fetched again every `BLOCKLIST_DAYS`.
    pub torrent_blocklist: String,
    /// Stop the torrent engine when no torrent runs (it stops listening; new settings apply).
    pub torrent_stop_idle: bool,
    /// Torrent settings → "Also ask torrent cache websites for a magnet's file list" (off: the
    /// sites see the info hash looked up and this computer's address). At once, also while a
    /// torrent runs (`torrents::Host::set_cache`).
    pub torrent_cache: bool,
    /// Torrent settings → "Limit uploading to [n] KBytes/sec" for all torrents together (#39;
    /// off by default: a torrent's own limit, in its progress window, still applies).
    pub torrent_upload_on: bool,
    pub torrent_upload_kb: u64,
    /// Torrent settings → seeding limits (#39), both off by default (D-018: sharing is the
    /// user's choice): stop sharing a finished torrent at a share ratio (in hundredths: 200 is
    /// 2.00), or after so many minutes of sharing.
    pub torrent_stop_ratio_on: bool,
    pub torrent_stop_ratio: u32,
    pub torrent_stop_minutes_on: bool,
    pub torrent_stop_minutes: u32,
    /// Or once so many others have the whole of it, as its trackers say (off by default).
    pub torrent_stop_seeds_on: bool,
    pub torrent_stop_seeds: u32,
    /// Torrent settings → More: trackers asked when nobody shares a torrent (one a line), and
    /// those of a published list too (off: they see what is downloaded).
    pub torrent_trackers: String,
    pub torrent_public_trackers: bool,
    /// A folder whose new .torrent files are added, with Add torrent or straight away.
    pub torrent_watch_on: bool,
    pub torrent_watch: String,
    pub torrent_watch_start: bool,
    /// Names left unticked when a torrent is added ("*.exe; *sample*").
    pub torrent_skip: String,
    /// Options → eD2k (mdm-ed2k): the servers, tried in order ("host:port"); a server list's
    /// address (a `server.met`, fetched with Update); DDM's identity on the network (32 hex
    /// digits, made once); the port told to others, and whether their connections are taken
    /// (a "high ID": many more clients can be downloaded from); the upload limit for every eD2k
    /// upload together, KB/s (0: nothing is shared, which other clients answer with long queues);
    /// and DDM opening eD2k links (opt-in, as torrents').
    pub ed2k_servers: Vec<String>,
    pub ed2k_server_met: String,
    pub ed2k_user_hash: String,
    pub ed2k_port: u16,
    pub ed2k_incoming: bool,
    pub ed2k_upload_kb: u64,
    pub ed2k_associations: bool,
    /// Help: look for a newer release once a week (D-020; its switch is in Check for updates:
    /// Options → General has no free row in IDM's layout).
    pub update_check: bool,
    /// When the weekly check last ran (Unix seconds; 0: never).
    pub update_checked: i64,
    /// The version whose What's new note was shown, or decided against, last (notes.rs; empty
    /// before the first: a version before the note): a newer one shows its note once.
    pub notes_seen: String,
    /// DDM's own files it last said are missing or damaged (ownfiles.rs), a line each.
    pub files_told: String,
    /// Dannex for Android's card (its QR code, in the main window's corner) was shown once.
    pub phone_card_shown: bool,
    /// The user's categories (D-021), after IDM's and Torrents.
    pub custom_categories: Vec<crate::model::CustomCategory>,
    /// The built-in categories the user renamed, gave other file types or deleted (#93); the
    /// others are as shipped. Their folders stay in `category_dirs`.
    pub builtin_categories: Vec<crate::model::BuiltinEdit>,
    /// Tasks → Show drop target: shown, and where (screen, logical points).
    pub drop_target: bool,
    /// A copy of the download list is kept each day (`store::copies`).
    pub list_copies: bool,
    pub drop_target_pos: Option<(i32, i32)>,
    /// Its size from its right-click menu: 0 small, 1 medium (as before), 2 large.
    pub drop_target_size: u8,
    /// View → Toolbar: small buttons (16-point icons, a lower band) rather than the large ones
    /// (32-point icons, the default).
    pub toolbar_small: bool,
    /// View → Toolbar → Show text labels: each button's name beside or under its icon (on, the
    /// default); off, icons only, each named by its tooltip.
    pub toolbar_labels: bool,
    /// View → Toolbar → Customize: the buttons in their order, each shown or not, by their ids
    /// (`crate::toolbar::BUTTONS`). Empty: every button in its first order (the default, which a
    /// button added later joins); a button the list lacks comes after it, shown.
    pub toolbar_buttons: Vec<(String, bool)>,
    /// View → Toolbar → Neon / 3D style: the buttons' icons as thin coloured lines (the default)
    /// or glossy 3D pictures (`crate::icons::ToolbarIcons`). A theme with an icon set of its own,
    /// or one inking its icons in one colour (High contrast), keeps its own.
    pub toolbar_icons: crate::icons::ToolbarIcons,
    /// View → DDM tray icon: shown (any style; true, the default) or Don't show (false). Off,
    /// DDM has no notification-area icon, and closing the window leaves it in the taskbar (the
    /// Dock), as when the shell has none. Kept as it was before the styles: a settings file from
    /// then reads as the 3D style (shown) or Don't show.
    pub tray_icon: bool,
    /// View → DDM tray icon → 3D style (the full-colour app icon, the default) / Classic style
    /// (the mark alone, in one colour for the taskbar), when the icon is shown (`tray_icon`).
    pub tray_style: crate::tray::TrayStyle,
    /// View → Tray icon → Show download speed in the tray tooltip: how many downloads run and how
    /// fast, under the name (on, the default).
    pub tray_speed: bool,
    /// View → Tray icon → Show progress on the taskbar button (Windows): every running download's
    /// progress as one bar on the main window's button (on, the default).
    pub taskbar_progress: bool,
    /// Download video from a page: the subtitles last chosen (#68), offered again for the
    /// next video when it has that language (none at first).
    pub video_subs: mdm_tools::video::Subs,
    /// Options → Regional → Preferred subtitle languages: ticked already for every video, whole
    /// playlist and subscription (`crate::sublangs`); none at first. The automatic ones are
    /// taken where the uploader gave none, unless unticked.
    pub preferred_subs: mdm_tools::video::Subs,
    /// Download video, a whole playlist: its files numbered by their place in it (on).
    pub list_numbers: bool,
    /// Download video, the sound alone: the song gets the video's picture as its cover (on).
    pub song_covers: bool,
    /// Download video, a video heard in several languages: those chosen last time, as the site
    /// wrote them; empty: the usual one.
    pub video_sounds: Vec<String>,
    /// Options → Sites Logins → Cookies for video sites (#229): the browser whose cookies
    /// yt-dlp reads on this computer when the extension passed none (yt-dlp's name: `firefox`,
    /// `chrome`...; empty: off, the default), and its profile (a name or a folder; empty: the
    /// browser's last used). A settings file from before has neither: off.
    pub video_cookies: String,
    pub video_cookies_profile: String,
    /// Options → Archives (#37): extract an archive when its download completes (a Link grabber
    /// package says so itself). Off, as a browser leaves archives alone.
    pub extract_auto: bool,
    /// Then move the archive (every volume of it) to the Recycle Bin (the Trash). Off.
    pub extract_delete: bool,
    /// Into a folder named after the archive: 0 when it holds several things at its top (smart),
    /// 1 always, 2 never.
    pub extract_subfolder: u8,
    /// An archive that isn't extracted is tested when its download completes, and the damaged
    /// parts of a ZIP are downloaded again. On.
    pub archive_test: bool,
    /// The note that 7-Zip is needed stays away when an archive was to be extracted by itself
    /// (its "Don't show this again").
    pub seven_zip_quiet: bool,
    /// The passwords that opened archives are kept, and tried first on the next ones. On.
    pub archive_passwords_keep: bool,
    /// Them, the last one first, a line each: one secret, kept as the sign-ins are.
    #[serde(with = "sealed")]
    pub archive_passwords: String,
    /// Link grabber: look each link up (name, size, online) when it arrives, as IDM's "Download
    /// all links" does. On.
    pub grabber_check: bool,
    /// Link grabber: web pages hidden (IDM's "Hide HTML files"). On.
    pub grabber_hide_pages: bool,
    /// View → Density (beyond IDM): the download list's and Link grabber's rows as the theme
    /// draws them (compact, the default) or taller, with more air (comfortable).
    pub density: crate::look::Density,
    /// Each theme's own choices (beyond IDM): its accent colour and its toolbar's icons, by the
    /// theme's id, taken back when it is picked again (`crate::look`).
    pub theme_looks: Vec<crate::look::ThemeLook>,
    /// View → DDM tray icon → Notify when a download completes (beyond IDM): a small, quiet
    /// notification by the tray icon (no sound; held back while the system's Do not disturb or
    /// focus is on), for downloads whose Download complete window doesn't open. Off.
    pub notify_complete: bool,
    /// The network side (beyond IDM): Leave room for other apps, metered connections, the data
    /// plan (crate::network). Flattened: each of its settings is a key of its own (`net_*`).
    #[serde(flatten)]
    pub network: crate::network::NetSettings,
    /// Several internet connections at once (beyond IDM, GitHub #12; crate::networks), `nets_*`.
    #[serde(flatten)]
    pub several: crate::networks::Several,
    /// Torrent search (beyond IDM, crate::search): the crawl (off), its share of the
    /// connection, the index's room, whether adult results show. Flattened: `search_*` keys.
    #[serde(flatten)]
    pub search: crate::search::SearchSettings,
    /// Films' pictures and stories (beyond IDM, crate::films): when a torrent's film is looked
    /// up (asked each time), the person's own key. Flattened: `films_*` keys.
    #[serde(flatten)]
    pub films: crate::films::FilmSettings,
    /// What becomes of a torrent watched without saving when its player closes (beyond IDM,
    /// player/cache.rs). Flattened: `watch_*` keys.
    #[serde(flatten)]
    pub watch: crate::app::player::cache::WatchSettings,
    /// How DDM's windows behave around the person, and the list's pane (crate::desk); flattened,
    /// so its keys stand with the others.
    #[serde(flatten)]
    pub desk: crate::desk::DeskSettings,
}
