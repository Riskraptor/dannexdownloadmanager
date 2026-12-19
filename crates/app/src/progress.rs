//! The per-download progress dialog, painted to IDM 6.42's pixels
//! (notes/ui-spec/progress-dialog.md). Coordinates are client pixels from the spec.
//!
//! Its parts: the window itself (`window`), what it shows under its title bar (`body`), the tab
//! strip (`tabs`), the Download status tab (`status`) and its deferred rename (`rename`), the
//! Speed Limiter and When done tabs (`limits`), the Networks tab (`networks`), the bar's glide (`glide`), a torrent's details
//! (`torrent`) and the connections (`connections`).

use egui::{Color32, Pos2, Ui, ViewportId, pos2, vec2};
use mdm_engine::Snapshot;
use mdm_engine::download::ConnStatus;

use crate::dialogs::display_path;
use crate::model::{self, Item, Status, size3};
// Laid out in English pixels: `fill` and `px` make each one where it is on screen (bars fill
// from the right in a right-to-left interface), `text` starts at an English pen.
use crate::winui::{self, ButtonKind, fill_l as fill, px_l as px, r, text};

use crate::winui::caption::CaptionButton;

mod body;
mod connections;
mod glide;
mod limits;
mod networks;
mod rename;
mod share;
mod status;
mod table;
mod tabs;
mod torrent;
mod window;

pub use self::glide::*;
pub(crate) use self::status::why_not;

// What the parts share (each takes it, and this module's imports, with `use super::*`).
use self::connections::*;
use self::networks::*;
use self::status::*;
use self::table::*;
use self::tabs::*;
// What the tests check of the window itself.
#[cfg(test)]
use self::window::{closing_action, window_title};

// What the torrent's Files window uses too (torrentfiles.rs).
pub(crate) use self::table::{FileRows, Frame, files_table, table_body_height, table_first_row};

/// Extra height added to the top tab pane for the deferred Rename row on Download status.
const RENAME_DROP: f32 = 28.0;

/// The speed graph's band (beyond IDM), between the tab page and the progress bar: the bar, the
/// buttons and the details under it are lower by this much, the window as much taller.
const GRAPH_BAND: f32 = crate::speedgraph::BAND;

/// How a download's progress window opens when the person starts or resumes it (Options →
/// Downloads → Customize "Download progress" dialog, as IDM's): shown, minimized, or hidden in
/// the notification area. A queue's downloads open none (they start hidden: the row's Show
/// progress or the tray brings one up), whatever this says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProgressView {
    #[default]
    Normal,
    Minimized,
    Hidden,
}

/// How a progress window just asked for opens ([`opens`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opens {
    Shown,
    Minimized,
    /// Hidden in the notification area: the tray's Downloads in progress, the row's Show
    /// progress or a double-click set to Open brings it up.
    Hidden,
}

/// How a progress window opens for start view `view`: hidden only where a tray shows DDM's icon
/// to bring it back from (`tray`), minimized otherwise, never out of reach.
pub fn opens(view: ProgressView, tray: bool) -> Opens {
    match view {
        ProgressView::Normal => Opens::Shown,
        ProgressView::Minimized => Opens::Minimized,
        ProgressView::Hidden if tray => Opens::Hidden,
        ProgressView::Hidden => Opens::Minimized,
    }
}

/// A greyed label (the limits' captions while off).
fn disabled() -> Color32 {
    crate::theme::colors().progress_label_disabled
}

/// The segment / piece bar's 13 rows, top to bottom: (not here yet, here, a connection's
/// start), from the theme (IDM's gradients in the classic look; its dark variant dims the
/// "not here yet" rows, a bright white strip in the dark window).
fn seg_rows() -> impl Iterator<Item = (Color32, Color32, Color32)> {
    let s = &crate::theme::colors().segments;
    (0..13).map(|i| (s.missing[i], s.done[i], s.start[i]))
}

// "When done" (a download's, in its progress window; a queue's, in the Scheduler): the same words
// in both windows.
/// Ends the dial-up (RAS) connection, through Windows' rasdial.
// i18n: checkbox (progress window's When done tab, the Scheduler): end the dial-up connection once the download or the queue is done
pub const HANG_UP: &str = crate::i18n::mark("End the dial-up connection when done");
// i18n: checkbox (progress window's When done tab, the Scheduler): quit the program once the download or the queue is done
pub const EXIT_WHEN_DONE: &str = crate::i18n::mark("Close Dannex Download Manager when done");
// i18n: checkbox (progress window's When done tab, the Scheduler), followed by a drop-down: Shut down, Sleep or Hibernate
pub const TURN_OFF: &str = crate::i18n::mark("When done, turn off the computer");
// i18n: checkbox under "When done, turn off the computer": programs that would hold the shutdown up (asking to save) are closed anyway
pub const FORCE: &str = crate::i18n::mark("Don't wait for programs that hold it up");
// i18n: checkbox (Options → Downloads, the progress window's When done tab): show the Download complete window when a file finishes
pub const SHOW_COMPLETE: &str = crate::i18n::mark("Show the Download complete window");

// The Speed Limiter tab's "remember" checkbox, its caption in two lines.
// i18n: progress window's Speed Limiter tab: first line of a checkbox's caption (the second: "is stopped and resumed"): this limit stays with the file
const REMEMBER_1: &str = crate::i18n::mark("Keep this limit when the download");
// i18n: progress window's Speed Limiter tab: second line of the caption that starts "Keep this limit when the download"
const REMEMBER_2: &str = crate::i18n::mark("is stopped and resumed");

/// Why "End the dial-up connection when done" is greyed off Windows.
pub const NO_DIAL_UP: &str = crate::i18n::mark("This system has no dial-up connections to end");

pub struct Progress {
    pub id: u64,
    details: bool,
    /// The person showed or hid the details just now: kept for the next windows (taken by the
    /// app).
    pub details_chosen: Option<bool>,
    tab: Tab,
    /// Tabs taken off the strip with their "Hide tab" button (#326), for this window.
    hidden_tabs: Vec<Tab>,
    ttab: TTab,
    limiter: bool,
    /// KBytes/sec typed on the Speed Limiter tab.
    limit_kb: String,
    /// The tab has been initialised from the download's current limit.
    limit_init: bool,
    /// A limit change to report to the app (`Action::Limit`), and whether to remember it.
    pending_limit: Option<(Option<u64>, bool)>,
    remember: bool,
    /// A torrent's own upload limit on the Speed Limiter tab: on, and its KBytes/sec box.
    up_on: bool,
    up_kb: String,
    /// An upload limit change to report (`Action::UploadLimit`).
    pending_upload: Option<Option<u64>>,
    /// A torrent's own sharing once finished (progress/share.rs): the choice, its box's text, and
    /// a change to report (`Action::Share`).
    share: crate::torrents::OwnShare,
    share_text: String,
    pending_share: Option<crate::torrents::OwnShare>,
    /// Files ticked or unticked in a torrent's Files tab, to report (`Action::Choose`).
    pending_choose: Option<Action>,
    show_complete: bool,
    /// "Show download complete dialog" was ticked or unticked in this window: this file's own
    /// choice from then on, over Options'.
    complete_chosen: bool,
    /// Torrent settings' "Keep sharing torrents after they finish" (the General tab says so).
    pub keep_sharing: bool,
    /// The torrent session (the app's), for a finished torrent still shared without a `Run`:
    /// its tabs read the session directly.
    pub host: Option<crate::torrents::Host>,
    /// The app's runtime (set by the app): a torrent's Trackers tab asks its trackers on it.
    pub rt: Option<tokio::runtime::Handle>,
    /// Hidden in the notification area (#63): not shown, its tab and choices kept for when it
    /// comes back (the tray's "Downloads in progress", the row's Show progress, or the download
    /// double-clicked with On Double click → Open).
    pub hidden: bool,
    /// Opens minimized (its start view, [`Opens::Minimized`]): minimized once it is shown.
    start_minimized: bool,
    /// A tray shows DDM's icon, so the window can be hidden there (set by the app each frame).
    pub tray: bool,
    /// Options → General → "Minimize to the notification area": Minimize hides it there too.
    pub minimize_to_tray: bool,
    /// Its own taskbar button shows how far the download is (Windows; View → DDM tray icon → Show
    /// progress on the taskbar button; set by the app each frame).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub on_taskbar: bool,
    /// DDM's main window is shown (set by the app each frame): the glide's frames draw it too.
    pub main_shown: bool,
    /// This download's speed second by second, for its speed graph (set by the app each frame;
    /// none before it has run in this session).
    pub speed: Option<crate::speedgraph::History>,
    /// How many connections it may open (set by the app each frame; None: it has no such
    /// number).
    pub connections: Option<Connections>,
    /// The Speed Limiter tab's box for them, the number it was written from, and a change to
    /// report (`Action::Connections`).
    conns_text: String,
    conns_of: u32,
    pending_conns: Option<u32>,
    /// The internet connections it goes over at once, or may (set by the app each frame; None:
    /// the usual way, over one).
    pub nets: Option<crate::networks::Shown>,
    net_rows: winui::RowList,
    /// A network ticked or unticked in the Networks tab, to report (`Action::Network`).
    pending_net: Option<(String, bool)>,
    /// When done, used when "Show download complete dialog" is off.
    hang_up: bool,
    exit: bool,
    turn_off_on: bool,
    turn_off: usize,
    force: bool,
    /// The bar and the segment map between figures.
    glide: Glide,
    /// Deferred rename on Download status: initialised from `Item::rename_on_complete`, saved
    /// by clicking Confirm, pressing Enter, or leaving the box idle for 3 seconds.
    rename_init: bool,
    rename_text: String,
    rename_saved: Option<String>,
    rename_edited_at: Option<std::time::Instant>,
    rename_show_saved: bool,
    pending_rename: Option<Option<String>>,
    /// Translated reason key when deferred rename is unavailable for this download (shared or
    /// save folder, split archive volume, or single-file torrent).
    pub rename_disabled_reason: Option<&'static str>,
    /// In-memory state stamp for `rename_disabled_reason`, so disk checks run only when the
    /// window opens, when a download completes, or when list/folder settings change.
    pub rename_guard_stamp: Option<u64>,
    /// Those disk checks, under way off the window's thread for a newer stamp (#743): a folder
    /// on a sleeping drive or a network share can take seconds to answer. The reason shown
    /// stays the last one meanwhile (the rename is checked again when it is carried out).
    pub rename_guard: Option<(u64, crate::launch::Asked<u64, Option<&'static str>>)>,
}

/// How many connections a download may open to its server: now, as Options says, and the most
/// Options lets it have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Connections {
    pub now: u32,
    pub usual: u32,
    pub most: u32,
    /// Its server sends the file over one connection only.
    pub one: bool,
}

pub enum Action {
    None,
    Pause,
    Resume,
    /// Stop the download and close the dialog.
    Cancel,
    /// Download with the browser (#376): a download the site's bot check refused goes to the
    /// browser (crate::handback); the dialog closes.
    WithBrowser,
    /// Refresh download address: a download whose link expired gets a new one (crate::refresh);
    /// the dialog stays, and shows it go on.
    Refresh,
    /// A torrent's video or sound in the Dannex Player while it downloads (crate::app::player).
    Play,
    /// Save: a torrent watched without saving (Watch now) becomes a normal download.
    Keep,
    /// Set this download's speed limit (bytes/s, None = off).
    /// This download's limit (None: unlimited); `true`: remember it for the file.
    Limit(Option<u64>, bool),
    /// How many connections this download may open from now on, kept with it.
    Connections(u32),
    /// A torrent's own upload limit (bytes/s, None: off), kept with it (`TorrentSpec`).
    UploadLimit(Option<u64>),
    /// A torrent's own sharing once finished, kept with it (`TorrentSpec::share`).
    Share(crate::torrents::OwnShare),
    /// A torrent's files to download from now on (#39, its Files tab).
    Choose(crate::torrents::FileChoice),
    /// Download over this network (its id) too, or no longer.
    Network(String, bool),
    /// Set or clear the deferred rename (`Item::rename_on_complete`).
    Rename(Option<String>),
    /// Close the dialog, keep downloading.
    Close,
    /// Hide the dialog in the notification area, keep downloading (#63).
    Hide,
}

impl Progress {
    /// `show_complete`: Options' "Show download complete dialog", this file's first state.
    pub fn new(id: u64, show_complete: bool) -> Self {
        Progress {
            id,
            details: true,
            details_chosen: None,
            tab: Tab::Status,
            hidden_tabs: Vec::new(),
            ttab: TTab::Files,
            limiter: false,
            limit_kb: "10".into(),
            limit_init: false,
            pending_limit: None,
            remember: false,
            up_on: false,
            up_kb: "50".into(),
            pending_upload: None,
            share: Default::default(),
            share_text: String::new(),
            pending_share: None,
            pending_choose: None,
            show_complete,
            complete_chosen: false,
            keep_sharing: false,
            host: None,
            rt: None,
            hidden: false,
            start_minimized: false,
            tray: false,
            minimize_to_tray: false,
            on_taskbar: false,
            main_shown: true,
            speed: None,
            connections: None,
            conns_text: String::new(),
            conns_of: 0,
            pending_conns: None,
            nets: None,
            net_rows: winui::RowList::default(),
            pending_net: None,
            hang_up: false,
            exit: false,
            turn_off_on: false,
            turn_off: 0,
            force: false,
            glide: Glide::default(),
            rename_init: false,
            rename_text: String::new(),
            rename_saved: None,
            rename_edited_at: None,
            rename_show_saved: false,
            pending_rename: None,
            rename_disabled_reason: None,
            rename_guard_stamp: None,
            rename_guard: None,
        }
    }

    /// Open as its start view says ([`opens`]): shown, minimized, or hidden in the notification
    /// area.
    pub fn open_as(&mut self, opens: Opens) {
        self.hidden = opens == Opens::Hidden;
        self.start_minimized = opens == Opens::Minimized;
    }

    /// Open with the details shown or hidden, as the last window was left.
    pub fn with_details(mut self, shown: bool) -> Self {
        self.details = shown;
        self
    }

    fn status_drop(&self) -> f32 {
        let _ = self;
        RENAME_DROP
    }
}

#[cfg(test)]
mod tests;
