//! Every setting by its key in a settings file: where it is set, its name there (the labels of
//! its own window, so it reads as it does there in every language), and how its value is told.
//! A setting added to `Settings` is listed here, or in `STAYS` (a test says so).

use crate::i18n::{mark, menu_mark};

/// How a setting's value is told, and how it travels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// On or off.
    Switch,
    /// A number, in this unit ("" none).
    Number(&'static str),
    Text,
    /// A folder or a file of the computer the settings come from: it may not be on this one.
    Place,
    /// A program DDM runs by itself: never taken without being ticked.
    Program,
    /// A list: told by how many it has, or by what they are when they are few.
    List,
    /// One of these values, each with its name.
    Choice(&'static [(&'static str, &'static str)]),
    /// Several choices of one window together: that they differ is told, not how.
    Whole,
    /// A password, a key or an account: only in the part locked with a password.
    Secret,
}

pub struct Named {
    pub key: &'static str,
    pub page: &'static str,
    pub name: &'static str,
    pub kind: Kind,
}

use Kind::{Choice, List, Number, Place, Program, Secret, Switch, Text, Whole};

const GENERAL: &str = mark("General");
// i18n: settings read from a file: the heading of those set in the View menu (how DDM looks)
const VIEW: &str = mark("View");
const FILE_TYPES: &str = mark("File types");
const SAVE_TO: &str = mark("Save to");
const DOWNLOADS: &str = mark("Downloads");
const CONNECTION: &str = mark("Connection");
const PROXY: &str = mark("Proxy / Socks");
const LOGINS: &str = mark("Sites Logins");
const ACCOUNTS: &str = mark("Accounts");
const ARCHIVES: &str = mark("Archives");
const SOUNDS: &str = mark("Sounds");
const REGIONAL: &str = mark("Regional");
const REMOTE: &str = mark("Remote");
const TORRENTS: &str = mark("Torrents");
const ED2K: &str = mark("eD2k");
const SEARCH: &str = mark("Search");
const MOVIES: &str = mark("Movies");
const SCHEDULER: &str = mark("Scheduler");
const LIMITER: &str = mark("Speed Limiter");
const STATISTICS: &str = mark("Statistics");

/// Apart: a choice within [`NAMES`] keeps what follows it from lasting as long as it must.
const BINNED: &str = if cfg!(windows) {
    mark("Then move the archives to the Recycle Bin")
} else {
    mark("Then move the archives to the Trash")
};

const KB_S: &str = mark("KBytes/sec");

const fn n(page: &'static str, key: &'static str, name: &'static str, kind: Kind) -> Named {
    Named {
        key,
        page,
        name,
        kind,
    }
}

#[rustfmt::skip]
pub const NAMES: &[Named] = &[
    // Options → General.
    n(GENERAL, "launch_on_startup", mark("Start Dannex Download Manager with the computer"), Switch),
    n(GENERAL, "clipboard_autostart", mark("Offer to download links copied to the clipboard"), Switch),
    n(GENERAL, "close_to_tray", mark("Keep running when closing the window"), Switch),
    n(GENERAL, "minimize_to_tray", mark("Minimize to the notification area"), Switch),
    n(GENERAL, "confirm_delete", mark("Confirm before deleting downloads"), Switch),
    n(GENERAL, "advanced_integration", mark("Take downloads from web browsers"), Switch),
    n(GENERAL, "browsers", mark("Take downloads from these browsers:"), List),
    // i18n: a setting's name: DDM also takes files the browser would show itself (a PDF, a picture)
    n(GENERAL, "capture_opened", mark("Also take files the browser would open"), Switch),
    n(GENERAL, "key_prevent", mark("Hold these keys while clicking a link to let the browser download it instead of Dannex Download Manager:"), Text),
    n(GENERAL, "key_force", mark("Hold these keys while clicking a link to have Dannex Download Manager download it, whatever its type:"), Text),
    // i18n: a setting's name in the list shown before settings come in from a file: the keys held while clicking that have DDM take the file a click leads to
    n(GENERAL, "key_take", mark("Keys that have DDM take the file a click leads to"), Text),
    n(GENERAL, "browser_menu_hidden", mark("DDM's commands in the browsers' right-click menu"), Whole),
    // i18n: a setting's name in the list shown before settings come in from a file: the web sites whose open browser tabs "Download links from all open tabs" reads
    n(GENERAL, "tab_sites", mark("Sites whose open tabs are read for links"), Text),
    n(GENERAL, "extension_offers", mark("Let Chrome and Edge offer the extension by themselves"), Switch),
    n(GENERAL, "video_panel", mark("Show a download button over videos in browsers"), Switch),
    n(GENERAL, "video_panel_video", mark("Over videos"), Switch),
    n(GENERAL, "video_panel_audio", mark("Over sound players"), Switch),
    n(GENERAL, "video_panel_min_s", mark("Not on media shorter than (seconds):"), Number("")),
    n(GENERAL, "video_panel_sites", mark("Never show it on these sites:"), Text),
    // i18n: a setting's name in the list shown before settings come in from a file: in which corner of a video the download button shows
    n(GENERAL, "video_panel_corner", mark("The download button's corner"), Choice(&[
        ("top-right", mark("Top right")), ("top-left", mark("Top left")),
        ("bottom-right", mark("Bottom right")), ("bottom-left", mark("Bottom left")),
    ])),
    n(GENERAL, "video_panel_size", mark("Button size:"), Choice(&[
        ("small", mark("Small")), ("normal", mark("Normal")), ("large", mark("Large")),
    ])),
    n(GENERAL, "video_panel_look", mark("Button look:"), Choice(&[
        ("auto", mark("Like the system")), ("light", mark("Light")), ("dark", mark("Dark")),
    ])),
    n(GENERAL, "update_check", mark("Check for updates"), Switch),
    n(GENERAL, "automation_api", mark("Automation API: let programs on this computer control DDM"), Switch),
    // View.
    n(VIEW, "language", mark("Language"), Text),
    n(VIEW, "theme", menu_mark("Theme"), Text),
    n(VIEW, "theme_looks", mark("Accent colour:"), Whole),
    n(VIEW, "dark_mode_support", menu_mark("Follow the system's &dark mode"), Switch),
    n(VIEW, "always_dark", mark("Always dark"), Switch),
    n(VIEW, "interface_size", menu_mark("&Interface size"), Number("%")),
    n(VIEW, "smooth_text", menu_mark("&Smooth"), Switch),
    n(VIEW, "list_font", menu_mark("Font"), Choice(&[
        ("small", mark("Small")), ("normal", mark("Normal")), ("large", mark("Large")),
        ("extra-large", menu_mark("E&xtra large")),
    ])),
    n(VIEW, "list_bold_names", menu_mark("&Bold file names"), Switch),
    // i18n: a setting's name: how much room the lists' rows have (compact or comfortable)
    n(VIEW, "density", mark("The lists' rows"), Choice(&[
        ("compact", mark("Compact")), ("comfortable", mark("Comfortable")),
    ])),
    n(VIEW, "toolbar_small", menu_mark("&Small buttons"), Switch),
    n(VIEW, "toolbar_labels", menu_mark("Show text &labels"), Switch),
    // i18n: a setting's name: which buttons the toolbar has, and in what order
    n(VIEW, "toolbar_buttons", mark("The toolbar's buttons"), Whole),
    // i18n: a setting's name: how the toolbar's icons are drawn
    n(VIEW, "toolbar_icons", mark("The toolbar's icons"), Choice(&[
        ("neon", mark("L&ine style")), ("3d", mark("&3D style")), ("own", menu_mark("The &theme's own icons")),
    ])),
    n(VIEW, "tray_icon", menu_mark("DDM &tray icon"), Switch),
    // i18n: a setting's name: how DDM's icon in the notification area is drawn
    n(VIEW, "tray_style", mark("The tray icon's look"), Choice(&[
        ("3d", mark("&3D style")), ("classic", menu_mark("Classic")),
    ])),
    n(VIEW, "tray_speed", mark("Show download s&peed in the tray tooltip"), Switch),
    n(VIEW, "tray_downloads", menu_mark("A &click shows the running downloads"), Switch),
    n(VIEW, "show_key", mark("Key that shows or hides DDM"), Text),
    n(VIEW, "small_on_top", mark("The small window stays on top"), Switch),
    n(VIEW, "taskbar_progress", menu_mark("Show progress on the &taskbar button"), Switch),
    n(VIEW, "notify_complete", mark("&Notify when downloads complete"), Switch),
    // i18n: a setting's name: the size of the small box links are dropped on
    n(VIEW, "drop_target_size", mark("The drop target's size"), Choice(&[
        ("0", mark("Small")), ("1", mark("Normal")), ("2", mark("Large")),
    ])),
    // Options → File types.
    n(FILE_TYPES, "auto_types", mark("Take these file types from the browsers:"), Text),
    n(FILE_TYPES, "excluded_sites", mark("Leave downloads from these sites to the browser:"), Text),
    n(FILE_TYPES, "excluded_addresses", mark("Leave these addresses to the browser:"), List),
    n(FILE_TYPES, "capture_min_kb", mark("Don't take files smaller than (KB, 0 = any size):"), Number("")),
    // Options → Save to.
    // i18n: a setting's name: the folder each category's files are saved to
    n(SAVE_TO, "category_dirs", mark("The categories' folders"), List),
    // i18n: a setting's name: the categories the person made
    n(SAVE_TO, "custom_categories", mark("Your own categories"), List),
    // i18n: a setting's name: the categories that come with DDM, renamed, given other file types or deleted
    n(SAVE_TO, "builtin_categories", mark("Changes to the built-in categories"), List),
    // i18n: a setting's name: a category's folder becomes the one last saved to
    n(SAVE_TO, "change_folder_on_last", mark("Remember the last folder chosen for a category"), Switch),
    n(SAVE_TO, "set_creation_date", mark("Give files the server's date"), Switch),
    n(SAVE_TO, "one_folder", mark("Save every download in General's folder, whatever its category"), Switch),
    n(SAVE_TO, "temp_dir", mark("Temporary folder"), Place),
    n(SAVE_TO, "after", mark("Convert and send..."), Whole),
    // Options → Downloads, and Tasks → Import → Earlier copy of the list.
    n(DOWNLOADS, "list_copies", mark("Keep a copy of the list every day"), Switch),
    n(DOWNLOADS, "show_start_dialog", mark("Show Download File Info first"), Switch),
    n(DOWNLOADS, "only_add_to_queue", mark("Otherwise, add them to the queue without starting"), Switch),
    n(DOWNLOADS, "start_immediately", mark("Start fetching while Download File Info is open"), Switch),
    n(DOWNLOADS, "show_complete", mark("Show the Download complete window"), Switch),
    n(DOWNLOADS, "progress_view", mark("When a download starts or resumes, open its progress window:"), Choice(&[
        ("normal", mark("Normally")), ("minimized", mark("Minimized")),
        ("hidden", mark("Hidden in the notification area")),
    ])),
    // i18n: a setting's name: the progress window has its Speed Limiter tab
    n(DOWNLOADS, "progress_tab_limiter", mark("The progress window's Speed Limiter tab"), Switch),
    // i18n: a setting's name: the progress window has its When done tab
    n(DOWNLOADS, "progress_tab_completion", mark("The progress window's When done tab"), Switch),
    // i18n: a setting's name: the progress window opens with its details (its connections) shown
    n(DOWNLOADS, "progress_details", mark("The progress window opens with its details"), Switch),
    // i18n: settings read from a file: windows that open by themselves do not wait while a program is full screen
    n(DOWNLOADS, "windows_wait", mark("Windows that open by themselves, such as Download complete:"), Choice(&[
        ("true", mark("Wait while a program is full screen")),
        // i18n: the other choice to "Wait while a program is full screen"
        ("false", mark("Show at once")),
    ])),
    n(DOWNLOADS, "stay_awake", mark("Keep the computer awake while downloading"), Switch),
    n(DOWNLOADS, "queue_panel_later", mark("Ask for the queue on Download Later"), Switch),
    n(DOWNLOADS, "queue_panel_batch", mark("Ask for the queue after a batch download"), Switch),
    n(DOWNLOADS, "ignore_mtime", mark("Resume even if the file's date on the server changed"), Switch),
    n(DOWNLOADS, "duplicate_action", mark("When an address is already in the list:"), Choice(&[
        ("0", mark("Ask what to do")), ("1", mark("Add it again, with a numbered file name")),
        ("2", mark("Add it again, replacing the file")),
        ("3", mark("Show the finished file, or resume the unfinished one")),
    ])),
    n(DOWNLOADS, "user_agent", mark("User-Agent for downloads you add yourself:"), Text),
    n(DOWNLOADS, "double_click_open", menu_mark("On Double click"), Choice(&[
        ("true", mark("Open")), ("false", mark("Properties")),
    ])),
    n(DOWNLOADS, "mark_of_web", mark("Mark downloaded files as coming from the internet"), Switch),
    n(DOWNLOADS, "virus_check", mark("Check downloaded files for viruses"), Switch),
    n(DOWNLOADS, "virus_program", mark("Antivirus program:"), Program),
    n(DOWNLOADS, "virus_args", mark("Arguments ([FILE] is the downloaded file):"), Program),
    // i18n: a setting's name: the file types the antivirus program checks
    n(DOWNLOADS, "virus_types", mark("File types the antivirus program checks"), Text),
    n(DOWNLOADS, "vt_auto", mark("Look up programs and archives on VirusTotal"), Switch),
    // i18n: a setting's name: the key of the person's VirusTotal account; keep "VirusTotal"
    n(DOWNLOADS, "vt_key", mark("VirusTotal key"), Secret),
    n(DOWNLOADS, "list_numbers", mark("Number the files by their place in the list"), Switch),
    // i18n: a setting's name: the subtitles chosen last with a video
    n(DOWNLOADS, "video_subs", mark("The subtitles chosen last"), Whole),
    // i18n: a setting's name: the language chosen last for a video that can be heard in several
    n(DOWNLOADS, "video_sounds", mark("The languages of the sound chosen last"), Whole),
    // i18n: a setting's name: a song saved from a video gets the video's picture as its cover
    n(DOWNLOADS, "song_covers", mark("The video's picture as a song's cover"), Switch),
    // (Any other number is shown as it is.)
    n(DOWNLOADS, "retry_failed", mark("When a download fails, try again"), Choice(&[
        ("null", mark("Until it works")), ("0", mark("Never")),
    ])),
    // Options → Connection, the network.
    n(CONNECTION, "max_connections", mark("Connections per download"), Number("")),
    // i18n: a setting's name: more than 32 connections to a download are allowed
    n(CONNECTION, "many_connections", mark("Allow more than 32 connections"), Switch),
    // Their headers and proxies can hold a key or a password.
    n(CONNECTION, "sites", mark("Sites with settings of their own:"), Secret),
    n(CONNECTION, "multi_source", mark("Use other servers with the same file"), Switch),
    n(CONNECTION, "net_leave_room", mark("Leave room for other apps"), Switch),
    n(CONNECTION, "net_metered_hold", mark("On a metered connection, hold files over"), Switch),
    // i18n: a setting's name: files larger than this wait on a metered connection
    n(CONNECTION, "net_metered_mb", mark("Held on a metered connection from"), Number("MB")),
    n(CONNECTION, "net_plan", mark("Data plan"), Whole),
    n(CONNECTION, "dns_mode", mark("DNS:"), Choice(&[
        ("0", mark("The system's DNS")), ("1", mark("Another DNS...")),
        ("2", mark("DNS over TLS")), ("3", mark("DNS over HTTPS")),
    ])),
    // i18n: a setting's name: whose DNS is asked
    n(CONNECTION, "dns_provider", mark("The DNS service"), Text),
    // i18n: a setting's name: the DNS servers' addresses
    n(CONNECTION, "dns_servers", mark("The DNS servers"), Text),
    n(CONNECTION, "dns_tls_name", mark("Certificate name:"), Text),
    // i18n: a setting's name: the address asked for DNS over HTTPS
    n(CONNECTION, "dns_doh_url", mark("The DNS over HTTPS address"), Text),
    n(CONNECTION, "dns_nextdns_id", mark("Configuration ID:"), Secret),
    n(CONNECTION, "dns_fallback", mark("If it can't be reached, use the system's DNS"), Switch),
    // The Speed Limiter, the Scheduler's limits.
    // i18n: a setting's name: the Speed Limiter is turned on
    n(LIMITER, "speed_limit_on", mark("Limit each download"), Switch),
    // i18n: a setting's name: how fast a download may be with the Speed Limiter on
    n(LIMITER, "speed_limit_kb", mark("The limit of each download"), Number(KB_S)),
    n(LIMITER, "limiter_on_startup", mark("Turn the limiter on whenever Dannex Download Manager starts"), Switch),
    n(LIMITER, "global_limit_on", mark("Limit all downloads together to"), Switch),
    // i18n: a setting's name: how fast all downloads together may be
    n(LIMITER, "global_limit_kb", mark("The limit of all downloads together"), Number(KB_S)),
    // i18n: a setting's name: the limit for all downloads holds only while the person uses the computer
    n(LIMITER, "global_only_active", mark("Only while you use the computer"), Switch),
    n(SCHEDULER, "limits_on", mark("Download limits"), Switch),
    // i18n: a setting's name: how much may be downloaded in so many hours
    n(SCHEDULER, "limits_mb", mark("The download limit"), Number("MB")),
    // i18n: a setting's name: in how many hours so much may be downloaded
    n(SCHEDULER, "limits_hours", mark("The download limit's hours"), Number("")),
    n(SCHEDULER, "limits_warn", mark("Warn me before downloads are stopped"), Switch),
    // Options → Proxy / Socks.
    n(PROXY, "proxy_mode", mark("Proxy / Socks"), Choice(&[
        ("0", mark("No proxy")), ("1", mark("Use system settings")),
        ("2", mark("Use a configuration script")), ("3", mark("Use this proxy server")),
    ])),
    n(PROXY, "proxy_from_browser", mark("Use the browser's proxy for the downloads it hands over, and when a download fails"), Switch),
    n(PROXY, "proxy_script", mark("Use a configuration script"), Text),
    n(PROXY, "proxy_host", mark("Proxy server address"), Text),
    n(PROXY, "proxy_port", mark("Port:"), Text),
    n(PROXY, "proxy_user", mark("User name"), Secret),
    n(PROXY, "proxy_pass", mark("Password"), Secret),
    n(PROXY, "proxy_http", mark("HTTP proxy"), Switch),
    n(PROXY, "proxy_https", mark("HTTPS proxy"), Switch),
    n(PROXY, "ftp_passive", mark("Use passive mode for FTP"), Switch),
    // Options → Sites Logins, Accounts.
    n(LOGINS, "site_logins", mark("Sites that need a login"), Secret),
    // i18n: a setting's name: the sign-ins to sites kept as cookies
    n(LOGINS, "site_cookies", mark("Sign-ins by cookies"), Secret),
    n(LOGINS, "video_cookies", mark("Cookies for video sites"), Text),
    n(LOGINS, "video_cookies_profile", mark("Profile (optional):"), Place),
    n(ACCOUNTS, "debrid_accounts", mark("Debrid service accounts"), Secret),
    n(ACCOUNTS, "debrid_on", mark("Download supported file-host links through these accounts"), Switch),
    n(ACCOUNTS, "debrid_torrents", mark("Send torrents and magnet links to the first account instead of to peers"), Switch),
    n(ACCOUNTS, "debrid_cached", mark("Take torrents the service already has from it (they start at once)"), Switch),
    // Options → Archives, Link grabber.
    n(ARCHIVES, "extract_auto", mark("Extract archives when their download completes"), Switch),
    n(ARCHIVES, "extract_delete", BINNED, Switch),
    n(ARCHIVES, "archive_test", mark("Test finished archives, and get a ZIP's damaged parts again"), Switch),
    n(ARCHIVES, "archive_passwords_keep", mark("Keep the passwords that open archives, and try them first"), Switch),
    // i18n: a setting's name: the passwords that opened archives, kept for the next ones
    n(ARCHIVES, "archive_passwords", mark("The passwords kept for archives"), Secret),
    n(ARCHIVES, "extract_subfolder", mark("What an archive holds goes:"), Choice(&[
        ("0", mark("Into a folder named after it, when it holds several things")),
        ("1", mark("Always into a folder named after it")),
        ("2", mark("Straight into the archive's folder")),
    ])),
    n(ARCHIVES, "grabber_check", mark("Look links up when they arrive (name, size, online)"), Switch),
    n(ARCHIVES, "grabber_hide_pages", mark("Hide web pages"), Switch),
    // Options → Sounds, Regional.
    n(SOUNDS, "sounds", mark("Sounds Dannex Download Manager plays"), Whole),
    // i18n: a setting's name: how dates, times and speeds are written
    n(REGIONAL, "regional", mark("Dates, times and speeds"), Whole),
    n(REGIONAL, "preferred_subs", mark("Subtitles with videos"), Whole),
    // Options → Remote.
    n(REMOTE, "remote_on", mark("Let phones and computers on the local network control DDM"), Switch),
    n(REMOTE, "remote_port", mark("Port:"), Number("")),
    n(REMOTE, "remote_anywhere", mark("Reach this computer from anywhere"), Switch),
    n(REMOTE, "remote_relay", mark("Relay server:"), Text),
    n(REMOTE, "lan_boost", mark("LAN Boost: share downloads with your other DDMs"), Switch),
    n(REMOTE, "phone_files", mark("Files from phones go to:"), Place),
    n(REMOTE, "phone_ask_big", mark("Ask before a file over 4 GB or one that nearly fills the drive"), Switch),
    n(REMOTE, "aria2_on", mark("Let programs made for aria2 send downloads to DDM"), Switch),
    // i18n: a setting's name: the port programs made for aria2 send downloads to
    n(REMOTE, "aria2_port", mark("The port for aria2 programs"), Number("")),
    n(REMOTE, "aria2_lan", mark("Also from other devices on the local network"), Switch),
    // i18n: a setting's name: the secret programs made for aria2 say first
    n(REMOTE, "aria2_secret", mark("The secret of aria2 programs"), Secret),
    // Torrent settings.
    n(TORRENTS, "torrent_keep_sharing", mark("Keep sharing torrents after they finish"), Switch),
    n(TORRENTS, "torrent_incoming", mark("Accept incoming connections"), Switch),
    n(TORRENTS, "torrent_port", mark("Port:"), Number("")),
    n(TORRENTS, "torrent_upnp", mark("Map the port on the router (UPnP)"), Switch),
    n(TORRENTS, "torrent_utp", mark("Use uTP too (it yields to your other traffic)"), Switch),
    n(TORRENTS, "torrent_dht", mark("Find peers through the DHT"), Switch),
    n(TORRENTS, "torrent_lsd", mark("Find peers on the local network"), Switch),
    n(TORRENTS, "torrent_proxy", mark("Use the proxy (Options → Proxy / Socks, SOCKS5)"), Switch),
    n(TORRENTS, "torrent_blocklist", mark("Block the addresses in this list (P2P or eMule format):"), Text),
    n(TORRENTS, "torrent_stop_idle", mark("Stop the torrent engine when no torrent is running"), Switch),
    n(TORRENTS, "torrent_cache", mark("Also ask torrent cache websites for a magnet's file list"), Switch),
    n(TORRENTS, "torrent_upload_on", mark("Limit uploading for all torrents to"), Switch),
    // i18n: a setting's name: how fast all torrents together may upload
    n(TORRENTS, "torrent_upload_kb", mark("The upload limit of all torrents"), Number(KB_S)),
    n(TORRENTS, "torrent_stop_ratio_on", mark("Stop sharing at a share ratio of"), Switch),
    // i18n: a setting's name: the share ratio at which a torrent stops sharing
    n(TORRENTS, "torrent_stop_ratio", mark("The share ratio it stops at"), Number("%")),
    n(TORRENTS, "torrent_stop_minutes_on", mark("Stop sharing after sharing for"), Switch),
    // i18n: a setting's name: after how many minutes of sharing a torrent stops
    n(TORRENTS, "torrent_stop_minutes", mark("The minutes it shares at most"), Number("")),
    n(TORRENTS, "torrent_stop_seeds_on", mark("Stop sharing once it is shared by"), Switch),
    // i18n: a setting's name: by how many others a torrent is shared when it stops sharing
    n(TORRENTS, "torrent_stop_seeds", mark("The others who share it by then"), Number("")),
    n(TORRENTS, "torrent_encryption", mark("Encryption:"), Choice(&[
        ("prefer", mark("Encrypt when the other side can")),
        ("require", mark("Encrypted connections only")), ("disabled", mark("No encryption")),
    ])),
    // i18n: a setting's name: trackers asked when nobody shares a torrent
    n(TORRENTS, "torrent_trackers", mark("Trackers to ask when nobody shares a torrent"), Text),
    n(TORRENTS, "torrent_public_trackers", mark("Ask a public list of trackers too"), Switch),
    n(TORRENTS, "torrent_watch_on", mark("Add the new .torrent files of this folder:"), Switch),
    // i18n: a setting's name: the folder whose new .torrent files are added
    n(TORRENTS, "torrent_watch", mark("The folder of .torrent files"), Place),
    n(TORRENTS, "torrent_watch_start", mark("Start them without asking"), Switch),
    n(TORRENTS, "torrent_skip", mark("Files of a torrent to leave unticked:"), Text),
    // Options → eD2k.
    n(ED2K, "ed2k_servers", mark("Servers"), List),
    n(ED2K, "ed2k_server_met", mark("Add the servers of a server list (server.met) at:"), Text),
    n(ED2K, "ed2k_port", mark("Port:"), Number("")),
    n(ED2K, "ed2k_incoming", mark("Take incoming connections (high ID)"), Switch),
    n(ED2K, "ed2k_upload_kb", mark("Upload limit (KB/s, 0 = share nothing):"), Number("")),
    // Search settings.
    n(SEARCH, "search_on", menu_mark("&Look for torrents in the background"), Switch),
    // i18n: a setting's name: how much of the connection the look for torrents takes at most
    n(SEARCH, "search_rate_kb", mark("The search's share of the connection"), Number(KB_S)),
    // i18n: a setting's name: how much room the torrent search's index takes at most
    n(SEARCH, "search_disk_mb", mark("The index's room on the disk"), Number("MB")),
    n(SEARCH, "search_with_downloads", mark("Go on while downloads run"), Switch),
    // i18n: a setting's name: the look for torrents takes more of the connection while nothing else uses it
    n(SEARCH, "search_grow_idle", mark("Take more while the line is idle"), Switch),
    n(SEARCH, "search_adult", mark("Show adult content in results"), Switch),
    n(SEARCH, "search_archive", mark("The Internet Archive (public domain and open works)"), Switch),
    // i18n: a setting's name: the search services the person added
    n(SEARCH, "search_indexers", mark("Your indexers"), Secret),
    // Movies settings.
    // i18n: a setting's name: whether a film's picture and story are looked up
    n(MOVIES, "films_ask", mark("Look up a film's picture and story"), Choice(&[
        ("always", mark("Always")), ("never", mark("Never")),
    ])),
    n(MOVIES, "films_key", mark("API key:"), Secret),
    n(MOVIES, "watch_after", mark("A film I watch without saving it:"), Choice(&[
        ("goes", mark("Goes as soon as I close it")), ("stays", mark("Waits until I finish it, then goes")),
        ("saved", mark("Is always saved")),
    ])),
    n(MOVIES, "watch_days", mark("At most, days:"), Number("")),
    n(MOVIES, "watch_most_gb", mark("All together, GB:"), Number("")),
    n(STATISTICS, "statistics_on", mark("Count my downloads"), Switch),
];

/// The settings that stay on their computer, and why: every setting is here or in [`NAMES`].
#[cfg(test)]
pub const STAYS: &[(&str, &str)] = &[
    ("window", "a window's place on this screen"),
    ("window_pixels", "a window's place on this screen"),
    ("window_maximized", "a window's place on this screen"),
    ("window_places", "the windows' places on this screen"),
    ("categories_width", "a window's layout on this screen"),
    ("show_categories", "a window's layout on this screen"),
    ("small_window", "a window that is open now"),
    ("list_pane", "a window's layout on this screen"),
    ("list_pane_width", "a window's layout on this screen"),
    ("list_pane_films", "a window's layout on this screen"),
    ("branches", "a window's layout on this screen"),
    ("view", "where the person was last"),
    ("drop_target", "a window open now"),
    ("drop_target_pos", "a window's place on this screen"),
    ("renderer", "this computer's graphics"),
    ("net_adapter", "this computer's network adapter"),
    ("nets_on", "this computer's internet connections"),
    ("nets_own", "this computer's internet connections"),
    ("extension_browsers", "programs of this computer"),
    ("remote_listen", "an address of this computer"),
    ("custom_browsers", "programs of this computer"),
    (
        "torrent_associations",
        "what this computer opens links with",
    ),
    ("ed2k_associations", "what this computer opens links with"),
    ("ed2k_user_hash", "this copy's own identity"),
    ("phone_folders", "the devices paired with this computer"),
    ("phone_files_last", "a folder of this computer"),
    ("url_history", "what was downloaded here"),
    ("folder_history", "what was downloaded here"),
    ("language_asked", "asked once on each computer"),
    ("helpers_asked", "asked once on each computer"),
    ("extension_never_ask", "asked on each computer"),
    ("minimize_default_off", "an old list's change of default"),
    ("no_proxy_direct", "an old list's change of default"),
    ("conn_exceptions", "an old list's, kept among the sites"),
    ("phone_card_shown", "shown once on each computer"),
    ("notes_seen", "shown once on each computer"),
    ("files_told", "this computer's own files of DDM"),
    (
        "seven_zip_quiet",
        "asked of this computer, which may lack 7-Zip where another has it",
    ),
    ("update_checked", "when this copy looked last"),
    ("complete_later", "this computer's finished downloads"),
];

/// A setting's name, its page's or its value's, as a list shows it: a menu's command is told in
/// the menu's words.
pub fn as_listed(label: &str) -> String {
    let own = crate::i18n::t(label);
    let menus = crate::i18n::tc("menu", label);
    bare(if own == label { menus } else { own })
}

/// A label as a name in a list: without its access key, its colon or its "...".
pub fn bare(label: &str) -> String {
    let plain = label
        .replace("&&", "\u{1}")
        .replace('&', "")
        .replace('\u{1}', "&");
    plain
        .trim_end_matches(['.', '…', ':', '：', ' ', '\u{a0}'])
        .to_owned()
}
