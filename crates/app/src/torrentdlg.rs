//! Add torrent (M15, D-014; ours — IDM has no torrents). A magnet link or a .torrent file, its
//! file list once known (a magnet asks the swarm for it), which files to download, and where.
//! Each file says what it is (a series' episode, a sample, subtitles and their language...,
//! `mdm_torrent::media`), and Quick select picks a season, the videos without their extras or
//! with their subtitles in one click.
//! It follows the app's mode (dark or light) like Add URL: glyphs are rendered for the main
//! window's mode, so a light dialog in dark mode would get heavy text.
//!
//! Wide enough for long names (the Name column can be widened further, `tree`), the selected
//! file's whole path under the list, and whether what is ticked fits where it goes (`space`).

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{Color32, Pos2, Rect, Stroke, Ui, pos2, vec2};
use mdm_torrent::media::{self, Contents, Label, Pick};
use mdm_torrent::{CacheAsk, Lookup, LookupStatus, Meta, Source};

use crate::dialogs::{Outcome, window};
use crate::model::{Category, category_folder};
use crate::space;
use crate::torrents::Host;
// `fill` takes English pixels (made where they are on screen), `text` an English pen.
use crate::winui::{self, ButtonKind, fill_l as fill, r, text};

mod body;
mod film;
mod find;
mod lookup;
mod more;
mod naming;
mod quick;
mod quiet;
mod settings;
#[cfg(test)]
mod tests;
mod trackers;
mod tree;

pub(crate) use body::pick_torrents;
pub(crate) use find::HOW as HOW_TO_FIND;
pub use lookup::Sought;
pub use more::MoreSettings;
pub(crate) use quick::{menu_arrow, quick_entries, quick_label};
pub use quiet::Quiet;
pub use settings::{AssocStep, TorrentChoice, TorrentSettings, assoc_step, ratio_hundredths};
pub use trackers::Trackers;
use tree::Node;

/// How long a magnet may take to get its file list from peers.
pub const METADATA_WAIT: Duration = Duration::from_secs(180);

const ROW: f32 = 17.0;

/// The window's client size, and where its rows are (English px from its origin).
pub(super) const W: f32 = 780.0;
pub(super) const H: f32 = 572.0;
/// The right margin's x: everything ends there.
pub(super) const RIGHT: f32 = W - 11.0;
pub(super) const LIST_Y: f32 = 58.0;
pub(super) const LIST_H: f32 = 320.0;
/// The selected row's whole path: two lines under the list.
pub(super) const PATH_Y: f32 = LIST_Y + LIST_H + 15.0;
/// Select all, Select none, Quick select and what is selected.
pub(super) const PICK_Y: f32 = PATH_Y + 21.0;
/// Save to's box.
pub(super) const SAVE_Y: f32 = PICK_Y + 33.0;
/// Name's box, under it.
pub(super) const NAME_Y: f32 = SAVE_Y + 26.0;
/// "Files go to", under that.
pub(super) const GOES_Y: f32 = NAME_Y + 41.0;
/// The height of "Do the same for the others", there while torrents wait for the window.
pub(super) const OTHERS_H: f32 = 22.0;

/// A look-up's outcome: the torrent, or what to say and whether a magnet's peers ran out of
/// time (its last counts then stay on show, with what may be wrong).
type Slot = Arc<Mutex<Option<Result<Meta, (String, bool)>>>>;

crate::theme::themed! {
    // The lists' header colour (winui::LIST_HEADER).
    LIST_HEAD => header;
    LIST_LINE => table_line;
}

/// What Download Now / Later adds.
pub struct TorrentAdd {
    pub meta: Meta,
    /// The folder chosen; a torrent of several files gets its own folder inside.
    pub dir: PathBuf,
    /// Chosen files (indexes into `meta.files`); None: all.
    pub files: Option<Vec<usize>>,
    pub category: Category,
    pub start_now: bool,
    pub from_magnet: bool,
    /// Download in order (#39): the files' start first, to watch while it downloads.
    pub in_order: bool,
    /// The queue it waits in, chosen already (a paired device's, #141); None: Download Later
    /// asks as it does for any download.
    pub queue: Option<usize>,
    /// No progress window when it starts (sent from a paired device).
    pub quiet: bool,
    /// The name chosen for its folder (`meta.name` has it), or for its one file, when it isn't
    /// the torrent's own.
    pub name: Option<String>,
}

impl TorrentAdd {
    /// As Watch now adds it: into its temporary folder `folder`, started at once and in order,
    /// in no queue, and with no progress window (the player opens for it and says how the
    /// download goes; the row in the list opens that window).
    pub fn into_watched(mut self, folder: PathBuf) -> TorrentAdd {
        self.dir = folder;
        self.start_now = true;
        self.in_order = true;
        self.queue = None;
        self.quiet = true;
        self
    }
}

pub struct TorrentDialog {
    source: String,
    folder: String,
    folder_edited: bool,
    downloads: PathBuf,
    category_dirs: Vec<(String, String)>,
    /// The torrents the list already has (and the session must keep).
    known: HashSet<String>,
    /// Watch now was asked of a torrent that is in the list already: its hash (the app plays it).
    here: Option<String>,
    /// The series it is, once found: its rows say their episodes' names.
    series: Option<crate::films::Series>,
    host: Host,
    lookup: Option<Slot>,
    /// The look-up running (Stop ends it).
    lookup_task: Option<tokio::task::JoinHandle<()>>,
    /// When the lookup started (the loading state counts the seconds).
    started: Option<Instant>,
    /// How the lookup goes: peers found, from where, how many answered (#92).
    progress: Option<Arc<Lookup>>,
    /// A magnet's lookup that ran out of time: what it had found (shown with what may be
    /// wrong, until the next look-up).
    ended: Option<LookupStatus>,
    meta: Option<Meta>,
    chosen: Vec<bool>,
    /// What the torrent holds: which quick choices make sense.
    contents: Contents,
    /// Quick select's menu is open, under its button.
    quick: bool,
    /// The file tree's scroll and selection.
    rows: winui::RowList,
    /// The file tree (built when the list arrives) and which folders are open.
    tree: Vec<Node>,
    open: Vec<bool>,
    /// What is looked for in it.
    find: find::Find,
    error: Option<String>,
    from_magnet: bool,
    focused: bool,
    start_now: Option<bool>,
    /// Download in order (#39).
    in_order: bool,
    /// Asking to create a missing folder.
    asking: crate::dialogs::FolderGate<()>,
    /// Asking whether to use files of the torrent's names already in the folder (#40).
    asking_files: crate::dialogs::FilesGate<()>,
    /// A .torrent on the web (#39, Add URL or the browser): the request it is fetched with
    /// (the browser's cookies). One typed in the box goes as DDM's own downloads do.
    remote: Option<crate::torrents::Remote>,
    /// The clipboard's magnet link, read off the window's thread (#661).
    clip: crate::clipboard::Prefill,
    /// The folder's drive: whether what is ticked fits there.
    space: space::Space,
    /// Watch now chosen before it opened (a torrent search result's Watch now): pressed by
    /// itself once the files are there and one plays.
    watch_ready: bool,
    /// Only the film's best copy is ticked (`quiet`).
    one_copy: bool,
    /// Names left unticked when the files come (`Settings::torrent_skip`).
    skip: String,
    /// The name its files are saved under.
    name: naming::Name,
    /// How many torrents wait for the window, whether they are added as this one is, and the
    /// .torrent files chosen together with it (the app takes them).
    others: usize,
    same: bool,
    more_files: Vec<String>,
    /// Trackers a torrent of the list lacked and this one named: its hash, and them.
    more_trackers: Option<(String, Vec<String>)>,
    /// What the torrent is, beside its files: its film's picture and story (`film`).
    card: Option<crate::films::Card>,
}

/// The files of a torrent added without its window: all but the ones the names of
/// `Settings::torrent_skip` leave out (None: every one).
pub fn chosen_but(skip: &str, files: &[mdm_torrent::FileEntry]) -> Option<Vec<usize>> {
    let out = mdm_torrent::find::left_out(skip, files).filter(|o| !o.is_empty())?;
    Some((0..files.len()).filter(|i| !out.contains(i)).collect())
}

/// The category of a torrent: its largest file's.
/// Every torrent goes to the Torrents category and its folder (D-021), whatever it holds.
pub fn category_of(_meta: &Meta) -> Category {
    Category::Torrents
}
