//! The Dannex Player: DDM's own player window for videos and sounds, powered by mpv (installed with
//! DDM's video tools, `mdm_tools::mpv`; the person only ever reads "Dannex Player"). It plays
//! everything mpv plays (MKV, HEVC, AV1, AVI, every sound format, embedded and external subtitles,
//! several sound tracks):
//!
//! - **a torrent still downloading**, streamed from DDM's loopback server ([`server`]): every file
//!   of it in its play order (`mdm_torrent::media::play_order`: a series' episodes in order, an
//!   album's tracks), each video with its subtitle files (`media::subtitles_for`), starting at
//!   the one picked; next and previous work in the player itself, and the file it moves to has its
//!   pieces asked for first (librqbit's streams follow what is read; a file the person unticked is
//!   chosen, [`Event::Playing`]);
//! - **a video or a song still downloading** from the web, read from its part file as it fills
//!   ([`web`]): the download brings what the player waits for first;
//! - **a finished download**, from the disk: any video or sound file, a finished torrent's files
//!   in their order with their subtitles.
//!
//! mpv runs with DDM's own settings folder (`player/config`, [`memory::config_dir`]: the person's
//! own mpv settings never apply), a branded title ("Dannex Player — Sintel.mp4") and DDM's icon,
//! DDM's own controls (`controls/`: a bar whose seek bar shows what has come, the buttons named
//! on hover in the interface's language, Speed, Subtitles and Sound track menus, a playlist to
//! play, reorder, trim and add to; what a key did said in their own design, never mpv's bar),
//! keys most players use, and a cache that reads ahead of a torrent. DDM hears it
//! over its JSON IPC ([`ipc`]): which file plays, where it is (remembered for next time, with the
//! volume: [`memory`]), Save (its K key too:
//! what Watch now plays is kept, [`watch`]).
//!
//! Robust by design: the player closing, crashing or killed ends its session and stops its server;
//! DDM closing ends a player that streams from it (Windows: a job; elsewhere it is asked to quit);
//! each player has its own port, token and pipe; a torrent's pieces are waited for, never an
//! error: the controls say what for and how far it is (`controls/wait.lua`), and how much is
//! gathered before it plays on follows the cause ([`patience`]). A player missing is installed in one click
//! ([`install`]), the web browser only a last fallback for MP4 and WebM.

pub mod args;
pub mod cache;
#[cfg(test)]
mod e2e;
mod found;
mod install;
pub mod ipc;
pub mod memory;
mod parts;
mod patience;
mod peek;
mod playlist;
pub mod server;
mod session;
mod talk;
pub mod watch;
pub mod web;

pub use found::*;
pub use playlist::*;
pub use session::*;
use talk::*;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use mdm_torrent::FileEntry;
use mdm_torrent::media::{self, Kind};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// Where a file to play comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum From {
    /// File `index` of the torrent being played, streamed from DDM's server.
    Torrent(usize),
    /// File `index` of a torrent through a debrid service (#44), streamed from DDM's server: read
    /// from the service's link with ranges, or from the disk as it comes ([`Plan::remote`]). Or
    /// the file of an ordinary download that still comes ([`web`]; index 0).
    Remote(usize),
    /// A file on the disk.
    Disk(PathBuf),
}

/// A subtitle file for an entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Sub {
    pub from: From,
    /// Its name as the player sees it: the file's, its language's code before the extension when
    /// its name says it otherwise ("2_English.srt" → "2_English.en.srt"), so the player knows it.
    pub name: String,
}

/// One file to play.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub from: From,
    /// Its file name (the window's title for a video).
    pub name: String,
    /// What its place is remembered by ([`memory::torrent_key`], [`memory::file_key`]).
    pub key: String,
    pub video: bool,
    pub subs: Vec<Sub>,
}

/// Whether DDM can make the Dannex Player the system's video and music player here (Windows:
/// Default apps; Linux: its desktop entry and `xdg-mime`). macOS: not offered, `unix::offer_player`
/// says why.
pub fn offers_default() -> bool {
    cfg!(any(windows, target_os = "linux"))
}

/// Makes the Dannex Player the system's video and music player, as far as the system lets a
/// program (Windows: registered, Default apps opened on it for the person's click).
pub fn offer_default() -> bool {
    #[cfg(windows)]
    return crate::win32::offer_player();
    #[cfg(not(windows))]
    return crate::unix::offer_player();
}

/// A [`Plan::item`] for files opened from the system, which are no download's.
pub const OPENED: u64 = 0;

/// What to play.
pub struct Plan {
    /// The download it comes from.
    pub item: u64,
    /// Its name, for the log.
    pub label: String,
    pub entries: Vec<Entry>,
    /// The entry it starts at.
    pub start: usize,
    /// A torrent still downloading: its session and hash (its files are streamed), and each
    /// file's name and whether it is padding.
    pub torrent: Option<Streamed>,
    /// A torrent watched without saving (Watch now): the folder its Save puts it in.
    pub watch: Option<PathBuf>,
    /// A torrent through a debrid service (#44) or an ordinary download ([`web`]), still
    /// downloading: its files, served by DDM's server as [`From::Remote`].
    pub remote: Option<Remote>,
}

/// What is played while it downloads without a torrent session: its files (by index) and each
/// one's name and whether it is never served.
pub struct Remote {
    pub files: Arc<dyn server::Files>,
    pub names: Vec<(String, bool)>,
}

pub struct Streamed {
    pub torrents: Arc<mdm_torrent::Torrents>,
    pub hash: String,
    pub names: Vec<(String, bool)>,
    pub sizes: Vec<u64>,
}

/// What the players tell the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Torrent `hash`'s file `index` plays now: chosen if unticked.
    Playing {
        item: u64,
        hash: String,
        index: usize,
    },
    /// Save (or K) in a torrent watched without saving: it goes to `folder` (None: the usual
    /// one).
    Keep { item: u64, folder: Option<PathBuf> },
    /// A player closed (or couldn't start): what it played.
    Ended {
        item: u64,
        hash: Option<String>,
        watch: bool,
        /// How it was left, from the places remembered.
        left: watch::Left,
    },
    /// It couldn't play: why, in words.
    Failed { item: u64, why: String },
    /// D in the player (or Find subtitles... for a download it plays): subtitles for the file it
    /// plays (`crate::subfind`).
    FindSubs { item: u64, from: From },
}

/// What a player is asked from DDM.
enum Order {
    /// Save, chosen outside the player (the list, the progress window): shown in it.
    Kept,
    /// DDM closes: the stream goes with it.
    Quit,
    /// Find subtitles... for the file playing: it says which ([`Event::FindSubs`]).
    FindSubs,
    /// A subtitle file found for `from`: loaded and shown at once while that file plays, with
    /// `said` on the picture.
    AddSub {
        from: From,
        path: PathBuf,
        lang: String,
        title: String,
        said: String,
    },
    /// Words on its picture for a moment.
    Say(String),
}

/// A player running.
struct Running {
    item: u64,
    streaming: bool,
    tx: tokio::sync::mpsc::UnboundedSender<Order>,
}

#[derive(Default)]
struct Shared {
    running: Vec<(u64, Running)>,
    events: Vec<Event>,
    next: u64,
    /// Plans waiting for the look at the player ([`found`]) or for its install.
    pending: Vec<Plan>,
    ctx: Option<egui::Context>,
    /// Downloads asked to play whose picture hasn't shown yet, and since when ([`starting`]).
    starting: Vec<(u64, Instant)>,
}

/// A start is shown as on its way for this long at most (a player that never says it plays).
const STARTING_AT_MOST: Duration = Duration::from_secs(20);

/// Download `item` was asked to play and its picture hasn't shown yet (the Library's tile shows a
/// ring meanwhile, crate::loading).
pub fn starting(item: u64) -> bool {
    shared()
        .starting
        .iter()
        .any(|(i, at)| *i == item && at.elapsed() < STARTING_AT_MOST)
}

/// Download `item`'s start is over: its picture shows, or it ended or failed.
fn started(item: u64) {
    shared().starting.retain(|(i, _)| *i != item);
}

/// A made-up start on its way (`/show library:starting`, screenshots).
pub fn show_starting(item: u64) {
    let mut s = shared();
    s.starting.retain(|(i, _)| *i != item);
    s.starting.push((item, Instant::now()));
}

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(Default::default);

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn tell(e: Event) {
    let ctx = {
        let mut s = shared();
        if let Event::Ended { item, .. } | Event::Failed { item, .. } = &e {
            s.starting.retain(|(i, _)| i != item);
        }
        s.events.push(e);
        s.ctx.clone()
    };
    if let Some(ctx) = ctx {
        ctx.request_repaint();
    }
}

/// Download `item` can't play (said by whoever found out, on any thread).
pub fn failed(item: u64, why: String, ctx: &egui::Context) {
    shared().ctx = Some(ctx.clone());
    tell(Event::Failed { item, why });
}

/// What the players said since the last call.
pub fn take_events() -> Vec<Event> {
    std::mem::take(&mut shared().events)
}

/// Whether a player plays something of download `item`.
pub fn playing(item: u64) -> bool {
    shared().running.iter().any(|(_, r)| r.item == item)
}

/// Save was chosen for download `item` (a torrent watched without saving): its player says so.
pub fn kept(item: u64) {
    for (_, r) in shared().running.iter().filter(|(_, r)| r.item == item) {
        let _ = r.tx.send(Order::Kept);
    }
}

/// Find subtitles... for download `item` while a player plays it: the player says which of its
/// files plays ([`Event::FindSubs`]), as its D key does. False when none plays it.
pub fn find_subs_in(item: u64) -> bool {
    let mut asked = false;
    for (_, r) in shared().running.iter().filter(|(_, r)| r.item == item) {
        asked |= r.tx.send(Order::FindSubs).is_ok();
    }
    asked
}

/// A subtitle file found for download `item`'s file `from`: its players load and show it at once
/// (those playing that file), saying `said` on the picture.
pub fn add_subtitle(item: u64, from: &From, path: &Path, lang: &str, title: &str, said: &str) {
    for (_, r) in shared().running.iter().filter(|(_, r)| r.item == item) {
        let _ = r.tx.send(Order::AddSub {
            from: from.clone(),
            path: path.to_owned(),
            lang: lang.to_owned(),
            title: title.to_owned(),
            said: said.to_owned(),
        });
    }
}

/// `text` on the picture of download `item`'s players for a moment.
pub fn say(item: u64, text: &str) {
    for (_, r) in shared().running.iter().filter(|(_, r)| r.item == item) {
        let _ = r.tx.send(Order::Say(text.to_owned()));
    }
}

/// DDM closes: every player streaming from it is asked to quit (on Windows its job ends it
/// anyway, with DDM's process), and gets a moment to.
pub fn shutdown() {
    let mut asked = false;
    for (_, r) in shared().running.iter().filter(|(_, r)| r.streaming) {
        asked |= r.tx.send(Order::Quit).is_ok();
    }
    if asked {
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Where Add torrent's Watch now button leaves its choice for the app (it closes the window as
/// Download Now does).
fn watch_now_id() -> egui::Id {
    egui::Id::unique("dannex-player-watch-now")
}

/// Add torrent's Watch now was pressed (it then closes as Download Now does).
pub fn ask_watch_now(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(watch_now_id(), true));
}

/// Whether Add torrent closed by Watch now (asked once).
pub fn take_watch_now(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(watch_now_id()))
        .unwrap_or(false)
}

// ---- Playing -----------------------------------------------------------------------------------

/// Play `plan`: in the player when it is there, else once it is installed (its window asks). Never
/// waits: the plan waits for the look at the player, taken at the next tick.
pub fn play(plan: Plan, ctx: &egui::Context) {
    let _ = found(Some(ctx));
    let mut s = shared();
    s.ctx = Some(ctx.clone());
    s.starting.retain(|(i, _)| *i != plan.item);
    s.starting.push((plan.item, Instant::now()));
    s.pending.push(plan);
}

/// At every tick: plans whose player is known start, or open the window that gets it.
pub fn tick(rt: &tokio::runtime::Handle, ctx: &egui::Context) {
    if shared().pending.is_empty() {
        return;
    }
    let Some(look) = found(Some(ctx)) else {
        ctx.request_repaint_after(Duration::from_millis(100));
        return;
    };
    let plans = std::mem::take(&mut shared().pending);
    for plan in plans {
        match &look.player {
            Some(p) => start(rt, ctx, plan, p.clone()),
            None => install::ask(plan, look.unrunnable),
        }
    }
}

/// The window that gets the player, when one is open, and Find subtitles' (in the UI pass).
pub fn dialogs(ctx: &egui::Context, rt: &tokio::runtime::Handle) {
    if let Some((plan, found)) = install::show(ctx, rt) {
        start(rt, ctx, plan, found);
    }
    crate::subfind::show(ctx, rt);
}

/// Where the player's window goes.
fn window() -> args::Window {
    if std::env::var_os("MDM_PLAYER_HEADLESS").is_some_and(|v| v == "1") {
        args::Window::Headless
    } else if crate::offscreen() {
        args::Window::Offscreen
    } else {
        args::Window::Normal
    }
}

/// Start the player for `plan` (a session of its own, on the runtime).
fn start(rt: &tokio::runtime::Handle, ctx: &egui::Context, plan: Plan, player: Found) {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let id = {
        let mut s = shared();
        s.ctx = Some(ctx.clone());
        s.next += 1;
        let id = s.next;
        s.running.push((
            id,
            Running {
                item: plan.item,
                streaming: plan.torrent.is_some(),
                tx,
            },
        ));
        id
    };
    if player.own {
        refresh_once(rt);
    }
    let (item, hash, watch) = (
        plan.item,
        plan.torrent.as_ref().map(|t| t.hash.clone()),
        plan.watch.is_some(),
    );
    let handle = rt.clone();
    rt.spawn(async move {
        let label = plan.label.clone();
        let followed = cache::followed(&plan);
        let dir = memory::folder();
        let places = dir.clone();
        let ipc = ipc::new_path();
        let tuning = Tuning::default();
        if let Err(why) = session(&handle, plan, player, window(), rx, dir, ipc, tuning).await {
            tracing::warn!(item = %label, "player: {why}");
            tell(Event::Failed { item, why });
        }
        let left = crate::launch::blocking_here(move || {
            let memory = places.map(|d| memory::Memory::load(&d)).unwrap_or_default();
            cache::left(&memory, &followed)
        })
        .await
        .unwrap_or_default();
        shared().running.retain(|(i, _)| *i != id);
        tell(Event::Ended {
            item,
            hash,
            watch,
            left,
        });
    });
}
