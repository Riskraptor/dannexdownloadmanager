//! Tasks → Download video from a page… (M9, ours: IDM's video panel is fed by its browser
//! module, which comes with M8). Paste a page, look it up with yt-dlp, pick a quality, choose
//! where it goes. yt-dlp and ffmpeg (the LGPL build, for the best qualities) come by themselves
//! (verified, D-011; autohelpers.rs): while one is missing the window shows it coming, its
//! Install button tries again at once, and a page opened meanwhile is looked up once yt-dlp is
//! there. It follows the app's mode, like Add torrent.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use egui::{Pos2, Ui, pos2};
use mdm_tools::resolve::{Choice, Looked, SubChoice, Video};
use mdm_tools::video::{ALL_UPLOADERS, Preloaded, Subs};

use crate::dialogs::{Outcome, window};
use crate::model::Category;
use crate::winui::{self, ButtonKind, r, text};

type Slot<T> = Arc<Mutex<Option<Result<T, String>>>>;

/// What Download Now or Later adds: a video, or a playlist's (#69).
pub enum VideoOut {
    One(Box<VideoAdd>),
    Many(Box<crate::playlistdlg::PlaylistAdd>),
}

/// What OK adds.
pub struct VideoAdd {
    pub page: url::Url,
    pub selector: String,
    pub dest: PathBuf,
    /// The category it is listed under: Music for a sound-only choice (#611), else Video.
    pub category: Category,
    pub size: Option<u64>,
    /// `size` is an estimate (`Choice::approx`): the list writes it as one until the download
    /// knows the real size.
    pub size_approx: bool,
    pub start_now: bool,
    /// What the browser's request for the page carried (its button), for yt-dlp to ask the
    /// same; none for an address typed or edited here.
    pub context: mdm_ipc::Command,
    /// The subtitles to save with it (#68; none for a sound-only choice).
    pub subs: Subs,
    /// The Subtitles choice to remember for the next video (settings.video_subs); none when
    /// the page had no subtitles to choose from (the last real choice stays).
    pub remember: Option<Subs>,
    /// "The video's picture as the song's cover" as left, remembered for every song; none when
    /// it wasn't offered.
    pub covers: Option<bool>,
    /// The languages its sound was chosen in, remembered for the next video that has several;
    /// none when this one hasn't.
    pub heard: Option<Vec<String>>,
    /// The browser's quality menu's look-up the choice was made from, for the download's first
    /// run (videolookup.rs); none from this window, whose download looks the page up itself.
    pub preloaded: Option<Preloaded>,
    /// The stream DDM read itself (the page's player's own, or a stream's address given here):
    /// the download is DDM's own, with no yt-dlp.
    pub direct: Option<Arc<mdm_tools::direct::Read>>,
    /// What of the video: all of it, a part (From / To), or a live broadcast recorded.
    pub take: mdm_tools::video::Take,
}

/// Which helper is missing (coming by itself).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    YtDlp,
    Ffmpeg,
}

impl Tool {
    fn helper(self) -> mdm_tools::chosen::Helper {
        match self {
            Tool::YtDlp => mdm_tools::chosen::Helper::YtDlp,
            Tool::Ffmpeg => mdm_tools::chosen::Helper::Ffmpeg,
        }
    }
}

pub struct VideoDialog {
    page: String,
    /// The browser's request context for `page` as it came (VideoAdd::context).
    context: mdm_ipc::Command,
    from_browser: String,
    /// Save to.
    folder: String,
    /// The Video and Music categories' folders DDM puts in Save to (#611): Music's while a
    /// sound-only choice is chosen, as long as Save to holds one of them (a folder typed or
    /// picked stays). No Music folder: the Music category was deleted, all goes as video.
    video_dir: String,
    music_dir: Option<String>,
    /// The category kept to the page's site, if there is one: the video goes there.
    sited: Option<Category>,
    /// Save to was last set for a sound-only choice.
    sound: bool,
    name: String,
    lookup: Option<Slot<Looked>>,
    /// The yt-dlp and the browser's context the look-up ran with (a list is listed with them).
    looking: Option<(PathBuf, mdm_tools::proc::FromBrowser)>,
    /// The page is a playlist or a channel: its videos (#69).
    list: Option<crate::playlistdlg::PlaylistView>,
    /// Adding that many was answered Yes: Download Now (true) or Later goes ahead.
    confirmed: Option<bool>,
    /// The helpers found (None until known): as [`found_tools`] answers, read beside the window
    /// (#743), and as an install read them after it (on its own thread).
    tools: Option<Tools>,
    /// [`found_tools`]'s answer as last taken: a new one (the folder read again) is taken.
    tools_seen: Option<Tools>,
    /// The address the choices were looked up for (an edited one needs Look up again).
    looked_up: String,
    video: Option<(Video, Vec<Choice>)>,
    chosen: usize,
    /// First choice shown (the list scrolls by whole rows).
    /// The choices list's scroll and selection.
    rows: winui::RowList,
    error: Option<String>,
    focused: bool,
    /// Download Now (true) or Later, once chosen.
    start_now: Option<bool>,
    /// Look the page up as soon as yt-dlp is there (opened from Add URL).
    auto_look: bool,
    /// Asking to create a missing folder.
    asking: crate::dialogs::FolderGate<()>,
    /// Helpers...: where yt-dlp and ffmpeg come from (#51).
    helpers: Option<crate::helpers::Programs>,
    /// The looked-up video's subtitle languages (#68) and the entries ticked in the Subtitles
    /// list, in order (none: none; 1, "All the uploader's" when offered, alone; else languages,
    /// `subs` in order after them).
    subs: Vec<SubChoice>,
    sub_picks: Vec<usize>,
    /// Open the Subtitles list at the next frame (`/show video-subs:several`).
    open_subs: bool,
    /// Put the subtitles into the video rather than beside it.
    embed: bool,
    /// With the sound alone: the song gets the video's picture as its cover.
    covers: bool,
    /// The kinds of picture left out of the list, behind its last row ("More choices...").
    more: Vec<Choice>,
    /// "More choices..." was clicked: they are in the list.
    more_shown: bool,
    /// The languages the video can be heard in, when there are several.
    sound_pick: self::sound::SoundPick,
    /// One file per chapter too.
    per_chapter: bool,
    /// Those chosen last time.
    liked_sounds: Vec<String>,
    /// The subtitles ticked at first in each video looked up: the preferred languages.
    pref: Subs,
    /// "More languages..." of the Subtitles list: every language the site translates this
    /// video's subtitles into.
    more_subs: Option<crate::sublangs::LangList>,
    /// Those languages (found once: a hundred and more).
    translated: Vec<SubChoice>,
    /// What a playlist's or a channel's list opens with.
    lists: crate::playlistdlg::Start,
    /// The playlist the video's address says it is played from, when it is one to download
    /// whole (whole.rs).
    whole: Option<whole::Whole>,
    /// The clipboard's page address, read off the window's thread (#661).
    clip: crate::clipboard::Prefill,
    /// The browser's quality menu's look-up, opened for its choice ([`Self::for_pick`]).
    preloaded: Option<Preloaded>,
    /// Opened for the browser's quality menu's choice ([`Self::picked`]): the one file, as
    /// Download File Info shows a download (its quality, Save to, its name, Start Download),
    /// not the page's list of qualities.
    single: bool,
    /// The browser's choice by its key while its look-up still looks ([`Self::chosen`]): shown
    /// at once, getting the address, and taken once the look-up found the video.
    waiting: Option<crate::videolookup::Waiting>,
    /// The stream DDM read for the video shown (its choices are DDM's own to download), and
    /// where a look-up of a stream's address puts it.
    direct: Option<Arc<mdm_tools::direct::Read>>,
    direct_found: Arc<Mutex<Option<Arc<mdm_tools::direct::Read>>>>,
    /// The part of the video to save, as typed (h:mm:ss): From / To (part.rs).
    part_from: String,
    part_to: String,
    /// Cut exactly at the times, not at the nearest keyframes.
    exact_cut: bool,
    /// The part's mark the file name holds now (` (1m00s-2m30s)`).
    mark: Option<String>,
    /// A live broadcast: recorded from its start, not from now.
    live_start: bool,
    /// How many other videos wait for this window to close.
    behind: usize,
}

/// What is installed in the tools folder: (folder, yt-dlp, ffmpeg).
pub(crate) type Tools = (
    Option<PathBuf>,
    Option<mdm_tools::Installed>,
    Option<mdm_tools::Installed>,
);

/// yt-dlp and ffmpeg as last found in DDM's tools folder ([`tools`]): read beside the window
/// (#743: `current.json`, the program itself, or one of the person's chosen in Helpers..., may be
/// on a drive slow to answer), for the browser's quality menu, a video's start and Download
/// video. Read again there once [`FOUND_FOR`] old, or after a change ([`tools_changed`]), the
/// last answer standing meanwhile.
static FOUND: std::sync::LazyLock<crate::launch::Asked<(), Tools>> =
    std::sync::LazyLock::new(Default::default);

/// How long [`FOUND`]'s answer stands before it is read again (a helper deleted, or updated by
/// another DDM's window).
const FOUND_FOR: std::time::Duration = std::time::Duration::from_secs(5);

/// The helpers as last found: None until a first look has answered (a moment after DDM starts,
/// `App::new` asks); an old answer has a look started beside the window, `repaint` repainted
/// when it changes. Never waits.
pub fn found_tools(repaint: Option<&egui::Context>) -> Option<Tools> {
    FOUND.get(&(), FOUND_FOR, std::time::Duration::ZERO, repaint, |_| {
        tools()
    })
}

/// The helpers changed (installed, updated, another program chosen): looked at again now,
/// beside the window, the last answer standing until then.
pub fn tools_changed(repaint: Option<&egui::Context>) {
    FOUND.again();
    let _ = found_tools(repaint);
}

/// The helpers in DDM's tools folder (or the person's own, Helpers...). Reads the disk: for a
/// thread other than the window's ([`found_tools`], #743).
fn tools() -> Tools {
    let dir = mdm_tools::tools_dir();
    let ytdlp = dir.as_deref().and_then(mdm_tools::installed);
    let ffmpeg = dir.as_deref().and_then(mdm_tools::ffmpeg::installed);
    (dir, ytdlp, ffmpeg)
}

mod body;
mod buttons;
mod lookup;
mod part;
mod single;
mod sound;
mod state;
mod whole;
mod words;

pub(crate) use self::buttons::roomy;
pub(crate) use self::lookup::*;
pub(crate) use self::part::*;
pub(crate) use self::single::*;
pub(crate) use self::words::*;

#[cfg(test)]
mod tests;
