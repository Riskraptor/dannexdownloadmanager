//! The browser's quality menu over a video (the extension's button, crates/nmhost): DDM looks
//! the video up with yt-dlp on a thread of its own and answers at once with a token
//! (`video_lookup`); the browser asks how it goes (`video_poll`) and sends the choice made there
//! (`video_pick`), a place in the list DDM offered, which DDM downloads with its own selector for
//! it and the look-up's own browser context.
//!
//! Faster than a look-up and a download each running yt-dlp on the page:
//! - a stream the page's player loaded itself (an HLS or DASH manifest, `VideoLookup::stream`)
//!   is read by DDM itself (`mdm_tools::direct`), and offered at once with no yt-dlp at all (no
//!   Python started, no second reading of the page): the download chosen from it is DDM's own
//!   too. yt-dlp starts only when DDM can't read it (a live stream, DRM, not a manifest after
//!   all), or alongside once DDM's reading has taken [`HEAD_START`], the first answer taking the
//!   menu (DDM's stopping yt-dlp);
//! - a stream the page's own data named for the video (its API answers, read by the
//!   extension: `Command::page_streams`) is read by DDM the same way, at once, beside yt-dlp's
//!   look-up of the page (started at once too): the first answer takes the menu;
//! - yt-dlp's look-up is kept as it answered (`InfoSlot`), and the download chosen from it
//!   starts from it instead of reading the page again (`mdm_tools::video::Preloaded`);
//! - a second click on the same video, with exactly the same browser context, shares the first
//!   one's look-up while it runs or once it found the video ([`Lookups::share`]);
//! - the browser may ask ahead of a click (`VideoLookup::prefetch`: the pointer resting on the
//!   button, or over the video on its own page), so the choices are ready when the menu opens.
//!   Such a look-up starts only while a place stays free for a click ([`AHEAD_PLACES`]), and is
//!   stopped when its page is left (`video_cancel`, [`Lookups::cancel`]) while nothing else
//!   holds it and it has found nothing yet;
//! - each answer says whether merged qualities are offered (`merge`) and what each choice is
//!   (`key`), so the menu can show the qualities it reads from the page itself at once, as DDM
//!   will offer them, and put DDM's in their place row for row when they come.
//!
//! Nothing else is shared between look-ups (a private window's never meets another's, a failure
//! is never reused), and none is kept past 10 minutes.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use mdm_ipc::api::{VideoChoice, VideoLookupAnswer, lookup};
use mdm_tools::resolve::{Choice, Looked, Video};
use mdm_tools::video::{InfoSlot, LOOKUP_WAIT};

/// How long a look-up's token is kept.
pub const TTL: Duration = Duration::from_secs(10 * 60);
/// Look-ups kept at once; a new one makes room by forgetting the oldest.
pub const KEPT: usize = 20;
/// yt-dlp look-ups running at once; one more is answered `busy`.
pub const RUNNING: usize = 3;
/// Of them, look-ups asked ahead of a click may take this many places at most, and only while
/// as few run: one more is always a click's.
pub const AHEAD_PLACES: usize = RUNNING - 1;
/// Choices offered at most (a page has a handful; the browser's messages are capped at 1 MB).
const CHOICES: usize = 64;
/// How long DDM's own reading of a stream goes alone before yt-dlp starts beside it.
pub const HEAD_START: Duration = Duration::from_millis(2000);

/// The stream DDM read for a look-up, when the look-up's answer is that reading (no yt-dlp): its
/// choice is downloaded by DDM from it.
pub type Direct = Arc<Mutex<Option<Arc<mdm_tools::direct::Read>>>>;
/// The longest title and message sent to the browser.
const TITLE_MAX: usize = 300;
const MESSAGE_MAX: usize = 2000;

/// Where a look-up is.
#[derive(Debug, Default)]
pub enum Found {
    #[default]
    Looking,
    /// A video, with the choices offered for it (none: nothing this can download).
    Video(Video, Vec<Choice>),
    /// A list of videos (a playlist, a channel): chosen from in DDM's window.
    List,
    /// yt-dlp's error.
    Failed(String),
}

impl Found {
    /// What yt-dlp's look-up found, with the choices the Download video window offers for it
    /// (merged qualities when `merge`: ffmpeg is there).
    pub fn of(res: Result<Looked, String>, merge: bool) -> Found {
        match res {
            Ok(Looked::Video(v)) => {
                let choices = mdm_tools::resolve::choices(&v, merge);
                Found::Video(v, choices)
            }
            Ok(Looked::List(_)) => Found::List,
            Err(e) => Found::Failed(e),
        }
    }
}

/// A look-up's state: written by its thread, read by the questions about it.
pub type Shared = Arc<Mutex<Found>>;

/// The state, even when a thread panicked holding it (it only ever writes a whole value).
fn lock(found: &Shared) -> MutexGuard<'_, Found> {
    found.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One look-up's token.
struct Search {
    /// What yt-dlp looks up.
    address: String,
    /// The browser's request context it came with ([`context_of`]): yt-dlp's, then its
    /// download's.
    context: mdm_ipc::Command,
    /// The browser's cookie store it came from.
    store_id: Option<String>,
    created: Instant,
    found: Shared,
    /// yt-dlp's look-up as it answered, for the download chosen from it.
    info: InfoSlot,
    /// Its choices are merged qualities (ffmpeg was there).
    merge: bool,
    /// Set to stop the look-up's yt-dlp ([`Lookups::cancel`]); shared by every token of it.
    stop: Arc<AtomicBool>,
    /// The look-up was asked ahead of a click (`VideoLookup::prefetch`).
    ahead: bool,
    /// The stream DDM read, when the answer is its own.
    direct: Direct,
}

/// What makes two clicks one look-up ([`Lookups::share`]): the address looked up and everything
/// of the browser's context yt-dlp asks with, exactly, and merged choices or not. Not the page's
/// title: each click keeps its own (the file is named after its page, #345).
#[derive(PartialEq)]
struct Key {
    address: String,
    private: bool,
    store_id: Option<String>,
    cookies: Option<String>,
    jar: Vec<mdm_ipc::BrowserCookie>,
    referer: Option<String>,
    user_agent: Option<String>,
    /// What the player's request for its stream carried (DDM's reading asks with it).
    headers: Vec<mdm_ipc::BrowserHeader>,
    merge: bool,
}

impl Key {
    fn of(context: &mdm_ipc::Command, store_id: &Option<String>, merge: bool) -> Key {
        Key {
            address: context.video_page.clone().unwrap_or_default(),
            private: context.private,
            store_id: store_id.clone(),
            cookies: context.cookies.clone(),
            jar: context.cookie_jar.clone(),
            referer: context.referer.clone(),
            user_agent: context.user_agent.clone(),
            headers: context.headers.clone(),
            merge,
        }
    }
}

/// A look-up another click may share ([`Lookups::share`]), kept apart from the tokens: a choice
/// taken from one of them leaves it here.
struct Recent {
    key: Key,
    started: Instant,
    found: Shared,
    info: InfoSlot,
    stop: Arc<AtomicBool>,
    ahead: bool,
    direct: Direct,
}

/// A running look-up's place among the [`RUNNING`]: given back when dropped, however its
/// thread ends.
pub struct Running(Arc<AtomicUsize>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A look-up to run on a thread of its own ([`run`]).
pub struct Job {
    pub token: String,
    pub address: String,
    /// yt-dlp's view of the look-up's browser context.
    pub browser: mdm_tools::proc::FromBrowser,
    pub found: Shared,
    pub info: InfoSlot,
    /// The qualities that need merging are offered (ffmpeg is there).
    pub merge: bool,
    pub running: Running,
    /// Set when the look-up is no longer wanted: yt-dlp is stopped ([`Lookups::cancel`]).
    pub stop: Arc<AtomicBool>,
    /// Asked ahead of a click (`VideoLookup::prefetch`): said so in its time's log line.
    pub ahead: bool,
    /// The address is the page's player's own stream (`VideoLookup::stream`): DDM reads it.
    pub stream: bool,
    /// A stream the page's own data named for the video ([`page_stream_of`]): DDM reads it
    /// beside yt-dlp's look-up of the page.
    pub page_stream: Option<String>,
    pub direct: Direct,
}

/// A choice made in the browser that fits its look-up.
#[derive(Debug)]
pub struct Picked {
    pub address: String,
    pub context: mdm_ipc::Command,
    pub video: Video,
    pub choice: Choice,
    /// yt-dlp's look-up, for the download (its `Debug` shows nothing of it).
    pub info: InfoSlot,
    pub merge: bool,
    /// The stream DDM read, when the choice is DDM's own to download (no yt-dlp).
    pub direct: Option<Arc<mdm_tools::direct::Read>>,
}

/// The look-ups the browser's quality menu asked for (`App::lookups`).
#[derive(Default)]
pub struct Lookups {
    searches: HashMap<String, Search>,
    /// The look-ups a click may share, at most [`KEPT`], for [`TTL`] after they began.
    recent: Vec<Recent>,
    running: Arc<AtomicUsize>,
}

impl Lookups {
    /// Look `ask` up with yt-dlp `exe` and the browser's context of `cmd` (`rt`: for a plain
    /// file's server): answered at once, `pending` with its token (`busy` while [`RUNNING`] run
    /// already, or any for a look-up asked ahead). `merge`: the qualities that need merging are
    /// offered, ffmpeg being there (as the window offers them; found beside the window,
    /// `videodlg::found_tools`, #743).
    pub fn start(
        &mut self,
        ask: &mdm_ipc::VideoLookup,
        cmd: &mdm_ipc::Command,
        exe: PathBuf,
        merge: bool,
        rt: tokio::runtime::Handle,
        now: Instant,
    ) -> VideoLookupAnswer {
        if let Some(token) = self.share(ask, cmd, merge, now) {
            return self.poll(&token, now);
        }
        let Some(job) = self.begin(ask, cmd, merge, now) else {
            return VideoLookupAnswer::of(lookup::BUSY);
        };
        let (token, found, info) = (job.token.clone(), job.found.clone(), job.info.clone());
        match run(job, exe, rt) {
            // `pending`, saying whether merged qualities are offered.
            Ok(()) => self.poll(&token, now),
            // No thread for it (its place came back with the job): said as yt-dlp's error is.
            Err(e) => {
                *lock(&found) = Found::Failed(e.to_string());
                info.fail();
                self.poll(&token, now)
            }
        }
    }

    /// A token of its own for an earlier look-up of the same thing as `ask` with the browser's
    /// context of `cmd` (a second click on the same video): the same address, the same context
    /// for yt-dlp (kind of window, cookie store, cookies, cookie jar, referrer, User-Agent, all
    /// exactly) and the same kind of choices (`merge`). Shared while it runs, if it began less
    /// than [`LOOKUP_WAIT`] ago (no second yt-dlp, no place among the [`RUNNING`] taken), or once
    /// it found the video, within [`TTL`] of its start, never longer. A failure or a list is
    /// never shared: the click looks it up again. None: nothing to share.
    pub fn share(
        &mut self,
        ask: &mdm_ipc::VideoLookup,
        cmd: &mdm_ipc::Command,
        merge: bool,
        now: Instant,
    ) -> Option<String> {
        self.prune(now);
        let context = context_of(ask, cmd);
        let store_id = store(&ask.store_id);
        let key = Key::of(&context, &store_id, merge);
        let earlier = self.recent.iter().find(|r| {
            let age = now.saturating_duration_since(r.started);
            r.key == key
                && match &*lock(&r.found) {
                    Found::Looking => age < LOOKUP_WAIT,
                    Found::Video(..) => age < TTL,
                    Found::List | Found::Failed(_) => false,
                }
        })?;
        let (found, info, stop, ahead, direct) = (
            earlier.found.clone(),
            earlier.info.clone(),
            earlier.stop.clone(),
            earlier.ahead,
            earlier.direct.clone(),
        );
        self.make_room();
        let token = mdm_ipc::random_token();
        self.searches.insert(
            token.clone(),
            Search {
                address: key.address,
                context,
                store_id,
                created: now,
                found,
                info,
                merge,
                stop,
                ahead,
                direct,
            },
        );
        Some(token)
    }

    /// A new look-up of `ask` with the browser's context of `cmd` (`merge`: offering merged
    /// qualities), for the caller to run ([`run`]); none (`busy`) while [`RUNNING`] run already,
    /// or, for one asked ahead of a click (`ask.prefetch`), while [`AHEAD_PLACES`] run: a click
    /// always finds a place, and a page's look-ups ahead never queue up. One click's look-up
    /// running (the video before, on a slow network) leaves room for the next video's, asked
    /// ahead as YouTube moves on to it.
    pub fn begin(
        &mut self,
        ask: &mdm_ipc::VideoLookup,
        cmd: &mdm_ipc::Command,
        merge: bool,
        now: Instant,
    ) -> Option<Job> {
        self.prune(now);
        // Only this (the window's) thread takes places; the look-ups' threads only give them
        // back, so the count can't pass RUNNING between the check and the taking.
        let places = if ask.prefetch { AHEAD_PLACES } else { RUNNING };
        if self.running.load(Ordering::SeqCst) >= places {
            return None;
        }
        self.running.fetch_add(1, Ordering::SeqCst);
        let running = Running(self.running.clone());
        self.make_room();
        let token = mdm_ipc::random_token();
        let context = context_of(ask, cmd);
        let address = context.video_page.clone().unwrap_or_default();
        let store_id = store(&ask.store_id);
        let found = Shared::default();
        let info = InfoSlot::new(now);
        let stop = Arc::new(AtomicBool::new(false));
        let direct = Direct::default();
        let job = Job {
            token: token.clone(),
            address: address.clone(),
            browser: crate::videodlg::from_browser(&context),
            found: found.clone(),
            info: info.clone(),
            merge,
            running,
            stop: stop.clone(),
            ahead: ask.prefetch,
            stream: ask.stream || stream_address(&address),
            page_stream: page_stream_of(cmd).filter(|_| !ask.stream && !stream_address(&address)),
            direct: direct.clone(),
        };
        // The one a later click shares, in place of any earlier one of the same thing.
        let key = Key::of(&context, &store_id, merge);
        self.recent.retain(|r| r.key != key);
        while self.recent.len() >= KEPT {
            self.recent.remove(0);
        }
        self.recent.push(Recent {
            key,
            started: now,
            found: found.clone(),
            info: info.clone(),
            stop: stop.clone(),
            ahead: ask.prefetch,
            direct: direct.clone(),
        });
        self.searches.insert(
            token,
            Search {
                address,
                context,
                store_id,
                created: now,
                found,
                info,
                merge,
                stop,
                ahead: ask.prefetch,
                direct,
            },
        );
        Some(job)
    }

    /// Look-up `token` is no longer wanted (the page it was asked ahead for was left): forgotten,
    /// and its yt-dlp stopped when it was asked ahead, has found nothing yet, and no other token
    /// holds it (a click that shared it, still following it). Nothing shares it after that.
    /// True when it was stopped.
    pub fn cancel(&mut self, token: &str, now: Instant) -> bool {
        self.prune(now);
        let Some(s) = self.searches.remove(token) else {
            return false;
        };
        let held = self
            .searches
            .values()
            .any(|o| Arc::ptr_eq(&o.found, &s.found));
        let looking = matches!(*lock(&s.found), Found::Looking);
        if !s.ahead || held || !looking {
            return false;
        }
        s.stop.store(true, Ordering::SeqCst);
        self.recent.retain(|r| !Arc::ptr_eq(&r.found, &s.found));
        true
    }

    /// Room for one more token: the oldest forgotten while [`KEPT`] are there.
    fn make_room(&mut self) {
        while self.searches.len() >= KEPT {
            let oldest = self
                .searches
                .iter()
                .min_by_key(|(_, s)| s.created)
                .map(|(t, _)| t.clone());
            match oldest {
                Some(t) => self.searches.remove(&t),
                None => break,
            };
        }
    }

    /// How look-up `token` goes (`gone`: never given, or forgotten).
    pub fn poll(&mut self, token: &str, now: Instant) -> VideoLookupAnswer {
        self.prune(now);
        match self.searches.get(token) {
            Some(s) => answer(token, s),
            None => VideoLookupAnswer::of(lookup::GONE),
        }
    }

    /// The choice `pick` made in the browser (from a private window: `private`), if it fits
    /// its look-up: found, one of the choices offered, from the same kind of window and the
    /// same cookie store. Taken once: the look-up is forgotten then.
    pub fn pick(
        &mut self,
        pick: &mdm_ipc::VideoPick,
        private: bool,
        now: Instant,
    ) -> Option<Picked> {
        self.prune(now);
        let s = self.searches.get(&pick.token)?;
        if s.context.private != private || s.store_id != store(&pick.store_id) {
            return None;
        }
        if pick.choice >= CHOICES {
            return None;
        }
        let (video, choice) = match &*lock(&s.found) {
            Found::Video(v, choices) => (v.clone(), choices.get(pick.choice)?.clone()),
            _ => return None,
        };
        let s = self.searches.remove(&pick.token)?;
        let direct = lock_direct(&s.direct).clone();
        Some(Picked {
            address: s.address,
            context: s.context,
            video,
            choice,
            info: s.info,
            merge: s.merge,
            direct,
        })
    }

    /// Forgets the look-ups past [`TTL`], which keep a page's cookies: on the app's clock too, so
    /// with no other look-up coming along.
    pub fn prune(&mut self, now: Instant) {
        self.searches
            .retain(|_, s| now.saturating_duration_since(s.created) < TTL);
        self.recent
            .retain(|r| now.saturating_duration_since(r.started) < TTL);
    }
}

/// The direct slot, even when a thread panicked holding it.
fn lock_direct(d: &Direct) -> MutexGuard<'_, Option<Arc<mdm_tools::direct::Read>>> {
    d.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The stream DDM reads beside yt-dlp's look-up when the page's own data named the video's
/// (`Command::page_streams`): its HLS playlist or its DASH manifest (a manifest the data held
/// whole is read from its text, handed over with it), the first one named.
pub fn page_stream_of(cmd: &mdm_ipc::Command) -> Option<String> {
    cmd.page_streams
        .iter()
        .find(|s| s.kind == "dash" || s.kind == "hls")
        .map(|s| s.url.clone())
}

/// An address that names a stream by itself (an HLS playlist's, a DASH manifest's), what an
/// older browser host sends without saying it is the player's own.
pub fn stream_address(address: &str) -> bool {
    url::Url::parse(address).is_ok_and(|u| {
        let p = u.path().to_ascii_lowercase();
        p.ends_with(".m3u8") || p.ends_with(".mpd")
    })
}

/// A cookie store's name, none when blank.
fn store(s: &Option<String>) -> Option<String> {
    s.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// `s` cut to `max` characters.
fn cut(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// The browser's request context a look-up keeps, for yt-dlp and then its download (as the
/// Download video window keeps the click's): the address looked up (as the window looks it up,
/// `pages::video_address`), the page's referrer, cookies and User-Agent, whether from a private
/// window, and the page's title (a video yt-dlp knows only by its address is named by it, #345).
pub fn context_of(ask: &mdm_ipc::VideoLookup, cmd: &mdm_ipc::Command) -> mdm_ipc::Command {
    let address = mdm_tools::pages::video_address(&ask.address);
    // The player's own stream, still the address asked about.
    let stream = ask.stream && address == ask.address;
    mdm_ipc::Command {
        video_src: stream,
        video_page: Some(address),
        // What the player's request for that stream carried: with that stream only.
        headers: if stream {
            cmd.headers.clone()
        } else {
            Vec::new()
        },
        video_title: ask
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(|t| cut(t, TITLE_MAX)),
        referer: cmd.referer.clone(),
        cookies: cmd.cookies.clone(),
        cookie_jar: cmd.cookie_jar.clone(),
        user_agent: cmd.user_agent.clone(),
        private: cmd.private,
        // What YouTube's watch page knew (yt-dlp's look-up of that video takes it).
        youtube: cmd.youtube.clone(),
        ..Default::default()
    }
}

/// The title video `v`, looked up at `address` with the browser's `context`, is offered and
/// saved under, as the Download video window names it: the page's when yt-dlp knows it only by
/// that address (#345), else yt-dlp's.
fn title_of<'a>(v: &'a Video, address: &str, context: &'a mdm_ipc::Command) -> &'a str {
    crate::videodlg::page_title(context, v, address).unwrap_or(&v.title)
}

/// The answer for look-up `token` as it stands: the choices labelled in DDM's language, an
/// error in its words (as the Download video window says them).
fn answer(token: &str, s: &Search) -> VideoLookupAnswer {
    match &*lock(&s.found) {
        Found::Looking => VideoLookupAnswer {
            merge: Some(s.merge),
            ..VideoLookupAnswer::pending(token)
        },
        Found::Video(_, choices) if choices.is_empty() => {
            VideoLookupAnswer::failed(lookup::NO_CHOICES, None)
        }
        Found::Video(v, choices) => VideoLookupAnswer {
            token: Some(token.to_owned()),
            title: Some(cut(title_of(v, &s.address, &s.context), TITLE_MAX)),
            choices: choices
                .iter()
                .take(CHOICES)
                .map(|c| VideoChoice {
                    label: crate::videodlg::choice_label(&c.label),
                    ext: c.ext.clone(),
                    size: c.size,
                    approx: c.approx && c.size.is_some(),
                    audio: mdm_tools::resolve::is_audio(c),
                    key: c.key(),
                    joins: mdm_tools::resolve::joins(v, c, s.merge),
                })
                .collect(),
            merge: Some(s.merge),
            ..VideoLookupAnswer::of(lookup::READY)
        },
        Found::List => VideoLookupAnswer::of(lookup::LIST),
        Found::Failed(e) => {
            // Whose cookies the look-up had (#229): the extension's, or (none came) those of
            // the browser Options names.
            let sent = s
                .context
                .cookies
                .as_deref()
                .is_some_and(|c| !c.trim().is_empty());
            let store = (!sent).then(mdm_tools::proc::browser_cookies).flatten();
            // Only YouTube's own streaming offered (the page saw it), said so.
            let message = crate::videodlg::sabr_lookup_error(e, s.context.youtube.as_ref())
                .unwrap_or_else(|| {
                    crate::videodlg::plain_lookup_error(e, sent, store.as_ref(), &s.address)
                });
            VideoLookupAnswer::failed(lookup::ERROR, Some(cut(&message, MESSAGE_MAX)))
        }
    }
}

/// Writes the look-up's end when its thread ends without one (a panic on it): nothing stays
/// "looking" (a second click would share it) nor pending (its download would wait for it).
struct Ended {
    found: Shared,
    info: InfoSlot,
}

impl Drop for Ended {
    fn drop(&mut self) {
        let mut found = lock(&self.found);
        if matches!(*found, Found::Looking) {
            // yt-dlp's words for an end without an answer.
            *found = Found::Failed(
                mdm_tools::proc::ProcError::Failed {
                    tool: "yt-dlp".into(),
                    message: "it stopped without saying why".into(),
                }
                .to_string(),
            );
            drop(found);
            moved_on();
        }
        self.info.fail();
    }
}

/// A look-up's state changed: the browsers' hosts holding a question about one ask again now
/// (mdm_ipc::session), instead of at their next asking.
fn moved_on() {
    mdm_ipc::session::push_lookup();
}

/// yt-dlp's look-up as `videodlg::look_up_kept` makes it: what it found, and its answer as it
/// gave it.
type Kept = (Result<Looked, String>, Option<mdm_tools::proc::LookedUp>);

/// A look-up's two readings at once, the first answer taking the menu: DDM's own of a stream's
/// playlists (`fast`, on the runtime `rt`, 5 s at most; preferred, and much the quicker), and
/// yt-dlp's (`slow`, on this thread), started at once whatever the other does (a slow playlist
/// server never holds it up) and kept for the download either way (`info`). An answer once
/// written stays (the browser may be showing its choices, and picks by place in them); a
/// failure of yt-dlp's waits for DDM's reading, which may still bring the video.
#[cfg(test)]
fn settle(
    found: &Shared,
    info: &InfoSlot,
    merge: bool,
    rt: &tokio::runtime::Handle,
    fast: impl std::future::Future<Output = Option<Video>> + Send + 'static,
    slow: impl FnOnce() -> Kept,
) {
    let fast = async move { fast.await.map(Fast::Video) };
    settle_with(found, &Direct::default(), None, info, merge, rt, fast, slow);
}

/// What DDM's own reading found: a video's qualities as yt-dlp lists them (a page's), or a
/// stream it downloads itself.
enum Fast {
    #[cfg(test)]
    Video(Video),
    Direct(Arc<mdm_tools::direct::Read>),
}

/// `found` (and `direct`) from DDM's own reading.
fn take_fast(found: &Shared, direct: &Direct, f: Fast, merge: bool) -> bool {
    let mut found = lock(found);
    if !matches!(*found, Found::Looking) {
        return false;
    }
    *found = match f {
        #[cfg(test)]
        Fast::Video(v) => Found::of(Ok(Looked::Video(v)), merge),
        Fast::Direct(r) => {
            *lock_direct(direct) = Some(r.clone());
            Found::Video(r.video(), r.choices(merge))
        }
    };
    drop(found);
    moved_on();
    true
}

/// [`settle`], DDM's reading a stream it downloads itself (`direct` holds it when its answer
/// takes the menu, and yt-dlp is stopped then: `stop`).
#[allow(clippy::too_many_arguments)]
fn settle_with(
    found: &Shared,
    direct: &Direct,
    stop: Option<Arc<AtomicBool>>,
    info: &InfoSlot,
    merge: bool,
    rt: &tokio::runtime::Handle,
    fast: impl std::future::Future<Output = Option<Fast>> + Send + 'static,
    slow: impl FnOnce() -> Kept,
) {
    let (mine, slot) = (found.clone(), direct.clone());
    let reading = rt.spawn(async move {
        if let Some(f) = fast.await
            && take_fast(&mine, &slot, f, merge)
            && let Some(stop) = stop
        {
            // DDM's own reading took the menu: yt-dlp is no longer needed.
            stop.store(true, Ordering::SeqCst);
        }
    });
    let (res, kept) = slow();
    match (&res, kept) {
        (Ok(Looked::Video(_)), Some(out)) => info.fill(out.json, out.without_cookies),
        _ => info.fail(),
    }
    if res.is_err() {
        let _ = rt.block_on(reading);
    }
    let mut found = lock(found);
    if matches!(*found, Found::Looking) {
        *found = Found::of(res, merge);
        drop(found);
        moved_on();
    }
}

/// Run `job` with yt-dlp `exe` on a thread of its own, as the Download video window looks a
/// video up (`rt`: a plain file's size from its server, and an HLS stream's playlists): its
/// state written when yt-dlp answers (within its 90 s, twice that without the cookies), or
/// sooner when DDM reads the stream itself ([`settle`]), its place given back as the thread
/// ends. A look-up forgotten meanwhile (10 minutes, or 20 newer ones) ends all the same, with
/// nothing to read it.
pub fn run(job: Job, exe: PathBuf, rt: tokio::runtime::Handle) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("ddm-video-lookup".into())
        .spawn(move || {
            let Job {
                address,
                browser,
                found,
                info,
                merge,
                running,
                stop,
                ahead,
                stream,
                page_stream,
                direct,
                ..
            } = job;
            let _ended = Ended {
                found: found.clone(),
                info: info.clone(),
            };
            let began = Instant::now();
            // The page's player's own stream: DDM reads it itself, alone for a moment.
            let mut reading = None;
            if stream && let Ok(url) = url::Url::parse(&address) {
                let asked = mdm_tools::direct::Asked::of(&browser);
                let opts = crate::settings::own_net();
                let mut task = rt
                    .spawn(async move { mdm_tools::direct::read(&url, &asked, &opts).await.ok() });
                // The timer made inside the runtime (a `Sleep` needs its reactor).
                match rt.block_on(async { tokio::time::timeout(HEAD_START, &mut task).await }) {
                    Ok(Ok(Some(read))) => {
                        take_fast(&found, &direct, Fast::Direct(Arc::new(read)), merge);
                        info.fail();
                        tracing::info!(
                            "start time: video: read by DDM in {} ms, no yt-dlp{}",
                            crate::starttime::ms(began),
                            if ahead { " (asked ahead)" } else { "" }
                        );
                        drop(running);
                        return;
                    }
                    // Not a stream DDM reads (live, protected, a page or a file after all).
                    Ok(_) => {}
                    Err(_) => reading = Some(task),
                }
            }
            // A stream the page's own data named: read beside yt-dlp's look-up, both at once.
            if reading.is_none()
                && let Some(url) = page_stream.as_deref().and_then(|p| url::Url::parse(p).ok())
            {
                let asked = mdm_tools::direct::Asked::of(&browser);
                let opts = crate::settings::own_net();
                tracing::info!("video: the page's own data names its stream, read beside yt-dlp");
                reading =
                    Some(rt.spawn(async move {
                        mdm_tools::direct::read(&url, &asked, &opts).await.ok()
                    }));
            }
            // Still reading: the first of the two answers takes the menu.
            let fast = async move {
                match reading {
                    Some(t) => t.await.ok().flatten().map(|r| Fast::Direct(Arc::new(r))),
                    None => None,
                }
            };
            // yt-dlp's look-up (the click asked for the video): kept for the download, and the
            // menu's answer when DDM can't read the stream.
            settle_with(
                &found,
                &direct,
                Some(stop.clone()),
                &info,
                merge,
                &rt,
                fast,
                || crate::videodlg::look_up_kept(&exe, &address, &browser, &rt, Some(&stop)),
            );
            // yt-dlp's part of the time from a click to the menu's qualities (#3); one asked
            // ahead of the click (its time hidden before it) says so.
            tracing::info!(
                "start time: video: looked up in {} ms{}",
                crate::starttime::ms(began),
                if ahead { " (asked ahead)" } else { "" }
            );
            drop(running);
        })?;
    Ok(())
}

#[cfg(test)]
mod tests;
