//! A playlist's or a channel's videos in Download video from a page (#69): listed as they come
//! (mdm_tools::playlist, streamed and bounded), shown as a checklist, one quality and the same
//! subtitles for all, added as one download each, in a folder named after the list. A channel
//! shows its playlists instead, each to be downloaded whole into a folder of its own, and all
//! its videos as one more row (channel.rs).
//!
//! Built for lists of six and of six thousand alike: the entries arrive in the background and
//! are taken a frame at a time; only the rows in view are drawn (winui::row_list); a list whose
//! size isn't known (a channel's videos) is listed a page at a time, with Load more; adding
//! thousands is asked first; and the app adds them in batches (App::add_playlist).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use egui::{Pos2, Ui, pos2};
use mdm_tools::playlist::{Entry, Listing, PAGE};
use mdm_tools::resolve::ListPage;

use crate::dialogs::{Confirm, Outcome};
use crate::lists::How;
use crate::sublangs::SubsPick;
use crate::winui::{self, ButtonKind, r};

mod channel;
mod options;
mod picks;
mod rows;
mod words;

#[cfg(test)]
mod tests;

use channel::Channel;
pub(crate) use picks::{DEFAULT_PICK, picks};
pub(crate) use rows::first_only;
pub(crate) use words::stopped_for;

/// Adding more than this many downloads at once is asked first.
pub const CONFIRM_ABOVE: usize = 500;

/// Where videos were downloaded already, by what tells them (`mdm_tools::lists::video_key`):
/// whether only the sound, and the file.
pub type Downloaded = Arc<HashMap<String, Vec<(bool, PathBuf)>>>;

/// A video of a list, to be added.
#[derive(Clone, Debug)]
pub struct ListVideo {
    pub url: url::Url,
    pub title: String,
    /// Its place in the list, from 1.
    pub place: u64,
}

impl ListVideo {
    /// The video `e` of a listing is; None: its address isn't one.
    pub fn of(e: &Entry) -> Option<ListVideo> {
        Some(ListVideo {
            url: url::Url::parse(&e.url).ok()?,
            title: e.title.clone(),
            place: e.index,
        })
    }
}

/// A list to be read and added whole: a channel's playlist, or all its videos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WholeList {
    pub page: String,
    pub title: String,
    pub folder: PathBuf,
    pub numbers: bool,
}

/// What Download adds: one video download per chosen entry, and the lists ticked, whole; all
/// alike.
pub struct PlaylistAdd {
    pub page: String,
    pub title: String,
    pub videos: Vec<ListVideo>,
    pub lists: Vec<WholeList>,
    /// The videos' files are numbered by their place, in a list of this many.
    pub numbers: Option<u64>,
    /// "Number the files" as left, to be remembered; None: it wasn't offered.
    pub numbers_chosen: Option<bool>,
    /// "The video's picture as its cover" as left, the same way.
    pub covers: Option<bool>,
    /// Where they go: Save to, then a folder named after the list.
    pub folder: PathBuf,
    pub how: How,
    /// Subscribed to as well: what comes later is downloaded by itself.
    pub follow: bool,
    /// What the browser's request for the page carried, for each look-up.
    pub context: mdm_ipc::Command,
}

/// What the window opens with: the subtitles preferred, the files numbered or not as last time,
/// and what is downloaded already.
#[derive(Clone, Default)]
pub struct Start {
    pub subs: mdm_tools::video::Subs,
    pub numbers: bool,
    pub covers: bool,
    pub downloaded: Downloaded,
}

pub struct PlaylistView {
    exe: PathBuf,
    page: String,
    browser: mdm_tools::proc::FromBrowser,
    title: String,
    /// The list's size, when the site says.
    total: Option<u64>,
    /// Its size wasn't known when it was looked up (a channel's videos): listed a page at a
    /// time.
    paged: bool,
    listing: Option<Listing>,
    /// How many entries the running listing has handed over so far.
    taken: usize,
    /// The last page came full: there may be more (Load more).
    more: bool,
    capped: bool,
    entries: Vec<Entry>,
    checked: Vec<bool>,
    chosen: usize,
    rows: winui::RowList,
    /// The videos are links of a page ticked in Link grabber, no list of the site's: their
    /// places say nothing, there is nothing to follow, and no folder is made for them.
    given: bool,
    /// The page is a channel's: its playlists and all its videos are listed.
    channel: Option<Channel>,
    downloaded: Downloaded,
    /// The entries downloaded already (by their place in `entries`): as video, as sound only.
    there: HashMap<usize, (bool, bool)>,
    /// Their files being looked for beside the window.
    looking: Option<Receiver<Vec<(usize, bool)>>>,
    /// Ticked or unticked by hand: what is downloaded already no longer decides.
    by_hand: HashSet<usize>,
    pick: usize,
    /// The file type the chosen quality gives (each row shows its icon).
    pub(crate) ext: &'static str,
    /// The chosen quality saves only the sound (#611: Save to is then the Music category's).
    sound: bool,
    subs: SubsPick,
    /// The subtitles go into the videos, not beside them.
    embed: bool,
    numbers: bool,
    /// With the sound alone: the songs get their videos' pictures as covers.
    covers: bool,
    follow: bool,
    error: Option<String>,
    confirm: Option<(Confirm, bool)>,
}

impl PlaylistView {
    pub fn start(
        exe: &Path,
        page: &str,
        browser: mdm_tools::proc::FromBrowser,
        list: ListPage,
        start: Start,
    ) -> Self {
        let mut v = Self::blank(exe, page, browser, start);
        v.title.clone_from(&list.title);
        v.paged = list.total.is_none();
        v.total = list.total;
        v.open_channel(&list);
        v.list_from(1);
        v
    }

    fn blank(
        exe: &Path,
        page: &str,
        browser: mdm_tools::proc::FromBrowser,
        start: Start,
    ) -> PlaylistView {
        PlaylistView {
            exe: exe.to_owned(),
            page: page.to_owned(),
            browser,
            title: String::new(),
            paged: false,
            total: None,
            listing: None,
            taken: 0,
            more: false,
            capped: false,
            entries: Vec::new(),
            checked: Vec::new(),
            chosen: 0,
            rows: Default::default(),
            given: false,
            channel: None,
            downloaded: start.downloaded,
            there: HashMap::new(),
            looking: None,
            by_hand: HashSet::new(),
            pick: DEFAULT_PICK,
            ext: "mp4",
            sound: false,
            subs: SubsPick::new(&start.subs, true),
            embed: start.subs.embed,
            numbers: start.numbers,
            covers: start.covers,
            follow: false,
            error: None,
            confirm: None,
        }
    }

    /// The `videos` ticked in Link grabber (their pages and titles), of `page`: nothing to
    /// list; `title`: where they came from.
    pub fn given(
        page: &str,
        title: String,
        videos: Vec<(url::Url, String)>,
        start: Start,
        ctx: &egui::Context,
    ) -> Self {
        let mut v = Self::blank(Path::new(""), page, Default::default(), start);
        v.given = true;
        v.title = title;
        v.total = Some(videos.len() as u64);
        for (i, (url, title)) in videos.into_iter().enumerate() {
            v.take_entry(Entry {
                index: i as u64 + 1,
                url: url.into(),
                title,
                duration: None,
                unavailable: false,
                list: false,
            });
        }
        v.look_for_files(0, ctx);
        v
    }

    /// A listed playlist without the video tools or the network (`/show video-playlist`: the
    /// window's check in every language, its screenshots), its quality the one at position `pick`
    /// in the list (the same in every language; not a number: the default). Without ffmpeg the
    /// list ends at "Audio only, original" (7). `subs`: German and English subtitles chosen, its
    /// first video downloaded already; `channel`: a channel's playlists.
    pub fn sample(pick: &str) -> Self {
        let mut v = Self::blank(
            Path::new(""),
            "https://video.example/playlist",
            Default::default(),
            Start {
                numbers: true,
                covers: true,
                ..Default::default()
            },
        );
        v.title = "Download managers, a course".into();
        if pick == "channel" {
            v.sample_channel();
            return v;
        }
        let titles = [
            ("Segmented downloads, explained", Some(754.0), false),
            ("Resuming a broken download", Some(512.0), false),
            ("Torrents and magnet links", Some(1103.0), false),
            ("A private video", None, true),
            ("Queues and the scheduler", Some(689.0), false),
            ("Video pages and subtitles", Some(1460.0), false),
        ];
        for (i, (title, duration, unavailable)) in titles.into_iter().enumerate() {
            v.take_entry(Entry {
                index: i as u64 + 1,
                url: format!("https://video.example/watch/{}", i + 1),
                title: title.into(),
                duration,
                unavailable,
                list: false,
            });
        }
        v.total = Some(v.entries.len() as u64);
        if pick == "subs" {
            v.subs.tick(&["de", "en"]);
            v.there.insert(0, (true, false));
            v.follow_there();
        }
        let picks = picks(true);
        v.pick = pick
            .parse::<usize>()
            .ok()
            .filter(|i| *i < picks.len())
            .unwrap_or(DEFAULT_PICK);
        v.ext = picks[v.pick].ext;
        v.sound = picks[v.pick].sound_only();
        v
    }

    /// List from entry `from`: to the end when the size is known, else a page.
    fn list_from(&mut self, from: u64) {
        let page = self
            .channel
            .as_ref()
            .map_or_else(|| self.page.clone(), Channel::playlists);
        let to = self.paged.then(|| from + PAGE - 1);
        match Listing::start(&self.exe, &page, &self.browser, from, to) {
            Ok(l) => {
                self.listing = Some(l);
                self.taken = 0;
                self.more = false;
                self.error = None;
            }
            Err(e) => self.error = Some(stopped_for(&e.to_string())),
        }
    }

    pub fn listing(&self) -> bool {
        self.listing.is_some()
    }

    /// Entry `e` at the end of the checklist: a video ticked unless it can't be had, a channel's
    /// playlist when its page of playlists was asked for.
    fn take_entry(&mut self, e: Entry) {
        let on = !e.unavailable && self.channel.as_ref().is_none_or(Channel::ticks_playlists);
        self.checked.push(on);
        self.chosen += usize::from(on);
        self.entries.push(e);
    }

    /// Take what the listing has brought since the last frame.
    fn take(&mut self, ctx: &egui::Context) {
        self.take_there();
        self.take_counts();
        let Some(l) = &self.listing else { return };
        let p = l.progress();
        let new = l.entries_from(self.taken);
        self.taken += new.len();
        let from = self.entries.len();
        for e in new {
            self.take_entry(e);
        }
        if self.total.is_none() {
            self.total = p.total;
        }
        if self.title.trim().is_empty()
            && let Some(t) = p.title
        {
            self.title = t;
        }
        if p.done {
            let n = self.entries.len();
            self.capped |= p.capped;
            // More to list: a channel's page that came full (or broke off), a list short of the
            // size the site says (yt-dlp failed part-way). Never past DDM's most.
            let page_full = self.taken as u64 >= PAGE && self.total.is_none_or(|t| (n as u64) < t);
            self.more = n < mdm_tools::playlist::MAX_ENTRIES
                && if self.paged {
                    page_full || p.error.is_some()
                } else {
                    self.short()
                };
            let error = p.error.filter(|e| !self.no_playlists(e));
            self.error = match error {
                // What was listed stays; where it stopped and why is said, never silently.
                Some(e) if n > 0 && self.channel.is_none() => Some(crate::i18n::fmt(
                    // i18n: in Download video, DDM stopped part-way through a playlist; {n} = how many were listed, {error} = why
                    crate::i18n::t("Listing stopped after {n} videos: {error}"),
                    &[
                        ("n", &crate::i18n::integer(n as u64)),
                        ("error", &stopped_for(&e)),
                    ],
                )),
                Some(e) => Some(stopped_for(&e)),
                // i18n: in Download video, a playlist or channel that lists no video
                None if n == 0 => Some(crate::i18n::t("This list has no videos").into()),
                None => None,
            };
            self.listing = None;
            self.count_lists(ctx);
        } else {
            // Entries keep coming: draw again soon, not on the next mouse move.
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        self.look_for_files(from, ctx);
    }

    /// The entries from `from` on that were downloaded before: their files looked for beside
    /// the window (a drive can take seconds to answer), one look after another.
    fn look_for_files(&mut self, from: usize, ctx: &egui::Context) {
        if self.downloaded.is_empty() {
            return;
        }
        let known: Vec<(usize, bool, PathBuf)> = (from..self.entries.len())
            .filter(|i| !self.entries[*i].list)
            .filter_map(|i| {
                let key = mdm_tools::lists::video_key(&self.entries[i].url);
                self.downloaded.get(&key).map(|files| (i, files))
            })
            .flat_map(|(i, files)| files.iter().map(move |(s, f)| (i, *s, f.clone())))
            .collect();
        if known.is_empty() {
            return;
        }
        let before = self.looking.take();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        crate::launch::spawn("downloaded-videos", move || {
            let mut out: Vec<(usize, bool)> =
                before.and_then(|b| b.recv().ok()).unwrap_or_default();
            out.extend(
                known
                    .into_iter()
                    .filter(|(_, _, f)| f.is_file())
                    .map(|(i, s, _)| (i, s)),
            );
            let _ = tx.send(out);
            ctx.request_repaint();
        });
        self.looking = Some(rx);
    }

    fn take_there(&mut self) {
        let Some(found) = self.looking.as_ref().and_then(|l| l.try_recv().ok()) else {
            return;
        };
        self.looking = None;
        for (i, sound) in found {
            let t = self.there.entry(i).or_default();
            if sound {
                t.1 = true;
            } else {
                t.0 = true;
            }
        }
        self.follow_there();
    }

    /// Entry `i` is downloaded already, as the quality chosen would save it.
    fn is_there(&self, i: usize) -> bool {
        self.there
            .get(&i)
            .is_some_and(|(video, sound)| if self.sound { *sound } else { *video })
    }

    /// What is downloaded already isn't ticked, unless it was by hand.
    fn follow_there(&mut self) {
        let known: Vec<usize> = self.there.keys().copied().collect();
        for i in known {
            let on = !self.is_there(i);
            if !self.by_hand.contains(&i)
                && self.entries.get(i).is_some_and(|e| !e.unavailable)
                && self.checked[i] != on
            {
                self.checked[i] = on;
                if on {
                    self.chosen += 1;
                } else {
                    self.chosen -= 1;
                }
            }
        }
    }

    pub fn chosen(&self) -> usize {
        self.chosen
    }

    /// The quality chosen saves only the sound.
    pub fn sound_only(&self) -> bool {
        self.sound
    }

    /// Fewer listed than the site says the list has.
    fn short(&self) -> bool {
        self.channel.is_none() && self.total.is_some_and(|t| (self.entries.len() as u64) < t)
    }

    /// The question before adding many, or the window with every language, is open: the keys are
    /// its.
    pub fn asking(&self) -> bool {
        self.confirm.is_some() || self.subs.asking()
    }

    /// The status line, up to English x `status` (none: a helper's install has the line), then
    /// the checklist and its buttons, between the address and Save to.
    pub fn middle(&mut self, ui: &mut Ui, o: Pos2, status: Option<f32>) {
        self.take(ui.ctx());
        if let Some(right) = status {
            self.status_line(ui, o, right);
        }
        self.notes(ui, o);
        self.checklist(ui, o);
        self.buttons(ui, o, self.entries.len());
    }

    /// Download Now (`start_now`) or Later was clicked: true when that many are asked about
    /// first ([`Self::answer`] then says when it's Yes).
    pub fn ask(&mut self, start_now: bool) -> bool {
        let Some(text) = self.question() else {
            return false;
        };
        let title = crate::i18n::mark(
            // i18n: title of the question asked before a playlist adds many downloads
            "Add many downloads",
        );
        self.confirm = Some((Confirm::new(title, text), start_now));
        true
    }

    /// What is asked before adding what is ticked: more than [`CONFIRM_ABOVE`], or a list whose
    /// size nobody knows (a channel can have thousands of videos).
    fn question(&self) -> Option<String> {
        let ticked = || (0..self.entries.len()).filter(|i| self.checked[*i]);
        let lists = ticked().filter(|i| self.entries[*i].list).count() as u64;
        let sizes: Option<u64> = ticked()
            .map(|i| {
                if self.entries[i].list {
                    self.size(i)
                } else {
                    Some(1)
                }
            })
            .sum();
        match sizes {
            Some(n) if n <= CONFIRM_ABOVE as u64 => None,
            Some(n) => Some(crate::i18n::fmt(
                // i18n: asked before a playlist adds many downloads at once; {n} is how many
                crate::i18n::t("Add {n} downloads to the list? Each video gets its own row."),
                &[("n", &crate::i18n::integer(n))],
            )),
            None => {
                // i18n: asked before whole lists of a channel are added ({n}: how many lists are ticked): how many videos they have isn't known
                let text = crate::i18n::tn(
                    lists,
                    "Add every video of {n} list? A channel can have thousands, and each video gets its own row.",
                    "Add every video of {n} lists? A channel can have thousands, and each video gets its own row.",
                );
                Some(crate::i18n::fmt(
                    &text,
                    &[("n", &crate::i18n::integer(lists))],
                ))
            }
        }
    }

    /// The question, while it's asked: `Some(start_now)` once it's answered Yes (the video
    /// window then closes as Download does: by its own Done, so it opens afresh next time). The
    /// window with every subtitle language too, while it is open.
    pub fn answer(&mut self, ctx: &egui::Context) -> Option<bool> {
        self.subs.more(ctx);
        let (c, start_now) = self.confirm.as_mut()?;
        let start_now = *start_now;
        match c.show(ctx) {
            Outcome::Open => None,
            Outcome::Closed => {
                self.confirm = None;
                None
            }
            Outcome::Done(()) => {
                self.confirm = None;
                Some(start_now)
            }
        }
    }

    /// What Download adds: the ticked videos, the quality and subtitles chosen, into Save
    /// to/<list title>, listed under `category`; a channel's playlists ticked each into a folder
    /// of its own there, all its videos into the channel's.
    pub fn add(
        &self,
        folder: &Path,
        merge: bool,
        start_now: bool,
        context: &mdm_ipc::Command,
        category: crate::model::Category,
    ) -> PlaylistAdd {
        let picks = picks(merge);
        let pick = &picks[self.pick.min(picks.len() - 1)];
        let folder = if self.given {
            folder.to_owned()
        } else {
            folder.join(mdm_engine::naming::sanitize(&self.title))
        };
        let ticked = || {
            self.entries
                .iter()
                .zip(&self.checked)
                .filter(|(_, on)| **on)
                .map(|(e, _)| e)
        };
        let last = self.entries.iter().map(|e| e.index).max().unwrap_or(0);
        let numbers = self.numbers_offered() && self.numbers;
        PlaylistAdd {
            page: self.page.clone(),
            title: self.title.clone(),
            videos: ticked()
                .filter(|e| !e.list)
                .filter_map(ListVideo::of)
                .collect(),
            lists: self.whole_lists(ticked().filter(|e| e.list), &folder),
            numbers: numbers.then(|| self.total.unwrap_or(0).max(last)),
            numbers_chosen: self.numbers_offered().then_some(self.numbers),
            covers: (pick.sound_only() && mdm_tools::resolve::cover_in(pick.ext))
                .then_some(self.covers),
            folder,
            how: How {
                selector: pick.selector.clone(),
                ext: pick.ext.to_owned(),
                category,
                subs: self.chosen_subs(merge),
                start_now,
            },
            follow: self.follow && !self.given,
            context: context.clone(),
        }
    }
}

impl Drop for PlaylistView {
    fn drop(&mut self) {
        if let Some(l) = self.listing.take() {
            l.cancel();
        }
    }
}
