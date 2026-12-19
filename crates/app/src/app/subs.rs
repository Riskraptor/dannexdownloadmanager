//! Subscriptions in the app (crate::subscriptions): checked in the background, their new items
//! added to the list and its main queue (so speed limits, the Scheduler and the queue's "at the
//! same time" apply), followed to their end, their older files deleted when asked, and a
//! notification as new items arrive. Saved on a thread of its own, atomically, as they change.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use self::items::{Adding, Trashing};
use super::*;
use crate::subscriptions::{self as subs, State};

mod items;

/// The first checks wait this long after DDM starts (its start stays quick).
const FIRST_ROUND: Duration = Duration::from_secs(8);
/// A check still running after this long is given up (each step has its own time limit; this
/// only keeps a lost one from holding its subscription).
const CHECK_LOST: Duration = Duration::from_secs(15 * 60);
/// New items gather this long into one notification.
const NEWS_QUIET: Duration = Duration::from_secs(3);
/// The most item titles a notification names, in characters (the rest counted).
const NEWS_MAX: usize = 160;

/// What the app keeps for subscriptions.
pub(super) struct SubsHub {
    pub(super) store: subs::Store,
    window: Option<subs::SubsWindow>,
    edit: Option<subs::EditWindow>,
    /// Checks under way: their site, and since when.
    busy: HashMap<u64, (String, Instant)>,
    /// Checked now, whatever their time (Check now, a new or edited one).
    forced: HashSet<u64>,
    checked: Arc<Mutex<Vec<subs::Checked>>>,
    saver: store::Saver,
    dirty: bool,
    adding: Vec<Adding>,
    trashing: Vec<Trashing>,
    /// Files that couldn't be deleted this run: not tried again until the next.
    trash_failed: HashSet<(u64, String)>,
    last_round: Option<Instant>,
    started: Instant,
    /// The downloads have been looked at once since DDM started (one missing then was lost
    /// with a crash, not taken off by hand).
    reconciled: bool,
    /// New items for the next notification (subscription, title), and when the last came.
    news: Vec<(String, String)>,
    news_at: Option<Instant>,
    /// Made-up subscriptions shown for pictures: nothing checked, added or saved.
    frozen: bool,
}

impl SubsHub {
    pub(super) fn load() -> SubsHub {
        SubsHub {
            store: subs::Store::path()
                .map(|p| subs::Store::load(&p))
                .unwrap_or_default(),
            window: None,
            edit: None,
            busy: HashMap::new(),
            forced: HashSet::new(),
            checked: Arc::default(),
            saver: store::Saver::writing("subscriptions saver", subs::write),
            dirty: false,
            adding: Vec::new(),
            trashing: Vec::new(),
            trash_failed: HashSet::new(),
            last_round: None,
            started: Instant::now(),
            reconciled: false,
            news: Vec::new(),
            news_at: None,
            frozen: false,
        }
    }

    /// Hand the store to its saver (written beside the window).
    fn save(&mut self) {
        self.dirty = false;
        let Some(path) = subs::Store::path() else {
            return;
        };
        match self.store.encode() {
            Ok(json) => self.saver.queue(path, json),
            Err(e) => tracing::warn!("subscriptions: not saved: {e}"),
        }
    }

    /// DDM closing: what is waiting written now.
    pub(super) fn flush(&mut self) {
        if self.dirty && !self.frozen {
            self.save();
        }
        self.saver.flush();
    }
}

pub(super) fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl App {
    /// At every frame: checks that ended taken in, items added, files deleted; once a second
    /// the downloads followed and the checks that are due started; the store saved as it
    /// changes.
    pub(super) fn subs_tick(&mut self, ctx: &egui::Context) {
        if self.subs.frozen {
            return;
        }
        let now = unix_now();
        let ended =
            std::mem::take(&mut *self.subs.checked.lock().unwrap_or_else(|e| e.into_inner()));
        for c in ended {
            self.subs_checked(c, now);
        }
        self.subs_poll_adding(now);
        self.subs_poll_trashing();
        if self
            .subs
            .last_round
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            self.subs.last_round = Some(Instant::now());
            self.subs_follow(now);
            self.subs_start_due(now, ctx);
        }
        self.subs_notify();
        if self.subs.dirty {
            self.subs.save();
        }
        if let Some(Err(e)) = self.subs.saver.outcome() {
            tracing::warn!("subscriptions: not saved: {e}");
        }
        if !self.subs.busy.is_empty()
            || !self.subs.adding.is_empty()
            || !self.subs.trashing.is_empty()
        {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    /// A check ended: what it found taken (new items queued), or its failure noted.
    fn subs_checked(&mut self, c: subs::Checked, now: i64) {
        self.subs.busy.remove(&c.id);
        self.subs.dirty = true;
        let store = &mut self.subs.store;
        match c.result {
            Ok(ans) => {
                if let Some(sub) = store.get_mut(c.id) {
                    if let Some(src) = ans.source
                        && src != sub.source
                    {
                        tracing::info!("subscription {}: now follows {src:?}", c.id);
                        sub.source = src;
                    }
                    if !ans.validators.is_empty() {
                        sub.validators = ans.validators;
                    }
                }
                let listed = if ans.not_modified {
                    &[][..]
                } else {
                    &ans.entries[..]
                };
                let taken = store.take(c.id, ans.title.as_deref(), listed, now);
                if !taken.is_empty() {
                    tracing::info!("subscription {}: {} new", c.id, taken.len());
                }
                self.subs_queue_new(c.id, false);
            }
            Err((problem, detail)) => store.failed(c.id, problem, detail, now),
        }
    }

    /// The folders a subscription's videos and files go to without a folder of its own, for
    /// the window that edits it: the Video category's and the Music category's (unless deleted).
    fn subs_folders(&self) -> (PathBuf, Option<PathBuf>) {
        (
            self.settings.category_dir(Category::Video, &self.downloads),
            (!Category::Music.deleted())
                .then(|| self.settings.category_dir(Category::Music, &self.downloads)),
        )
    }

    /// The checks that are due started, a few at a time and two per site; none while the
    /// network adapter chosen is down, nor in DDM's first seconds.
    fn subs_start_due(&mut self, now: i64, ctx: &egui::Context) {
        let lost: Vec<u64> = self
            .subs
            .busy
            .iter()
            .filter(|(_, (_, at))| at.elapsed() > CHECK_LOST)
            .map(|(id, _)| *id)
            .collect();
        for id in lost {
            tracing::warn!("subscription {id}: its check never ended");
            self.subs.busy.remove(&id);
        }
        if self.subs.store.subs.is_empty()
            || self.subs.started.elapsed() < FIRST_ROUND
            || matches!(self.route, mdm_engine::Route::Down { .. })
        {
            return;
        }
        // The video tools as last found (None until a first look has answered: a moment).
        let Some(tools) = crate::videodlg::found_tools(Some(ctx)) else {
            return;
        };
        let mut due = subs::due(&self.subs.store, now);
        let forced: Vec<u64> = self
            .subs
            .forced
            .drain()
            .filter(|id| self.subs.store.get(*id).is_some_and(|s| !s.paused))
            .collect();
        for id in forced.iter().rev() {
            due.retain(|d| d != id);
            due.insert(0, *id);
        }
        let busy = &self.subs.busy;
        let due: Vec<(u64, String)> = due
            .into_iter()
            .filter(|id| !busy.contains_key(id))
            .filter_map(|id| self.subs.store.get(id).map(|s| (id, s.source.host())))
            .collect();
        let running: Vec<String> = busy.values().map(|(h, _)| h.clone()).collect();
        let picked = subs::pick(&due, &running);
        // Asked for and not started yet (too many at once): started as the ones before end.
        self.subs.forced.extend(
            forced
                .into_iter()
                .filter(|id| !picked.contains(id) && !self.subs.busy.contains_key(id)),
        );
        let ytdlp = tools.1.as_ref().map(|t| t.exe.clone());
        for id in picked {
            self.subs_check(id, ytdlp.clone(), ctx);
        }
    }

    /// Check subscription `id` in the background, with DDM's own connection settings.
    fn subs_check(&mut self, id: u64, ytdlp: Option<PathBuf>, ctx: &egui::Context) {
        let Some(sub) = self.subs.store.get(id) else {
            return;
        };
        let first = sub.ok_at.is_none();
        let job = subs::Job {
            id,
            source: sub.source.clone(),
            tabs: sub.opts.tabs,
            validators: sub.validators.clone(),
            ytdlp,
            limit: if first {
                subs::LISTED.max(sub.backlog + 2).min(50)
            } else {
                subs::LISTED
            },
            net: crate::settings::own_net(),
        };
        self.subs
            .busy
            .insert(id, (sub.source.host(), Instant::now()));
        let (out, ctx) = (self.subs.checked.clone(), ctx.clone());
        let task = self.rt.spawn(subs::run(job));
        // A check that ends in a panic still ends: its subscription isn't left "checking".
        self.rt.spawn(async move {
            let c = task.await.unwrap_or_else(|e| subs::Checked {
                id,
                result: Err((subs::Problem::Failed, e.to_string())),
            });
            out.lock().unwrap_or_else(|e| e.into_inner()).push(c);
            ctx.request_repaint();
        });
    }

    /// New items gathered into one notification (Options aside: the Subscriptions window's own
    /// Notify), once none has come for a moment.
    fn subs_notify(&mut self) {
        let Some(at) = self.subs.news_at else { return };
        if at.elapsed() < NEWS_QUIET && !self.subs.busy.is_empty() {
            return;
        }
        if at.elapsed() < Duration::from_millis(800) {
            return;
        }
        self.subs.news_at = None;
        let news = std::mem::take(&mut self.subs.news);
        if news.is_empty() || !self.subs.store.notify || self.headless {
            return;
        }
        let (title, body) = news_text(&news);
        tracing::info!("notification: {title:?}");
        match &self.tray {
            Some(t) => t.notify(&title, &body),
            #[cfg(not(windows))]
            None => crate::unix::notify(&title, &body),
            #[cfg(windows)]
            None => {}
        }
    }

    /// Tasks → Subscriptions…, or Add URL's Subscribe with `address` (its settings asked).
    pub(super) fn subs_open(&mut self, address: Option<String>) {
        if self.subs.window.is_none() {
            self.subs.window = Some(subs::SubsWindow::new(&self.subs.store));
        }
        if let Some(a) = address {
            self.subs_new(&a);
        }
    }

    /// The settings of a new subscription to `address` asked; one already followed is shown.
    fn subs_new(&mut self, address: &str) {
        if let Some((source, _)) = subs::recognise(address)
            && let Some(id) = self.subs.store.following(&source)
        {
            if let Some(w) = &mut self.subs.window {
                w.select(&self.subs.store, id);
            }
            return;
        }
        let (video, music) = self.subs_folders();
        self.subs.edit = Some(subs::EditWindow::adding(address, video, music));
    }

    /// The Subscriptions window and its settings window, and what they ask.
    pub(super) fn subs_windows(&mut self, ctx: &egui::Context) {
        if let Some(w) = &mut self.subs.window {
            let states = download_states(&self.subs.store, &self.items);
            let busy: HashSet<u64> = self.subs.busy.keys().copied().collect();
            match w.show(ctx, &mut self.subs.store, &busy, &states) {
                Outcome::Open => {}
                Outcome::Closed => {
                    self.subs.window = None;
                    self.subs.dirty = true;
                }
                Outcome::Done(act) => self.subs_act(act),
            }
        }
        if let Some(e) = &mut self.subs.edit {
            match e.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.subs.edit = None,
                Outcome::Done(done) => {
                    self.subs.edit = None;
                    self.subs_edited(done);
                }
            }
        }
    }

    fn subs_act(&mut self, act: subs::Act) {
        match act {
            subs::Act::Saved => self.subs.dirty = true,
            subs::Act::Check(ids) => {
                let ids = if ids.is_empty() {
                    self.subs.store.subs.iter().map(|s| s.id).collect()
                } else {
                    ids
                };
                self.subs.forced.extend(ids);
                self.subs.last_round = None;
            }
            subs::Act::New(address) => self.subs_new(&address),
            subs::Act::Edit(id) => {
                let (video, music) = self.subs_folders();
                if let Some(sub) = self.subs.store.get(id) {
                    self.subs.edit = Some(subs::EditWindow::editing(sub, video, music));
                }
            }
            subs::Act::Download(id, key) => {
                // Not taken, taken off the list, or deleted to keep the last N: downloaded anew.
                if let Some(e) = self.subs.store.get_mut(id).and_then(|s| s.entry_mut(&key))
                    && matches!(e.state, State::Skipped | State::Removed | State::Deleted)
                {
                    e.state = State::New;
                    e.download = None;
                    e.file = None;
                    self.subs.dirty = true;
                    self.subs_queue_new(id, true);
                }
            }
            subs::Act::Remove(id) => {
                self.subs.store.remove(id);
                self.subs.forced.remove(&id);
                self.subs.adding.retain(|a| a.sub != id);
                self.subs.dirty = true;
            }
            subs::Act::Resumed(id) => {
                self.subs.dirty = true;
                self.subs_queue_new(id, false);
            }
        }
    }

    /// The subtitles a video of a subscription with `opts` is asked for: its own, else the
    /// preferred languages, else the ones last chosen in Download video.
    fn subs_subtitles(&self, opts: &subs::Opts) -> mdm_tools::video::Subs {
        if !opts.subtitles || opts.format.sound_only() {
            return Default::default();
        }
        if let Some(own) = &opts.subs {
            return own.clone();
        }
        let preferred = crate::sublangs::preferred(&self.settings.preferred_subs);
        if preferred.none() {
            self.settings.video_subs.clone()
        } else {
            preferred
        }
    }

    /// The settings window's OK: a new subscription, checked at once; or one's settings
    /// changed (a new address checked at once, its archive kept).
    fn subs_edited(&mut self, done: subs::Edited) {
        let now = unix_now();
        let id = match done.id {
            None => {
                let id = self.subs.store.add(
                    &done.address,
                    done.source,
                    &done.name,
                    done.opts,
                    done.backlog,
                    now,
                );
                tracing::info!("subscription {id} added");
                id
            }
            Some(id) => {
                let Some(sub) = self.subs.store.get_mut(id) else {
                    return;
                };
                let moved = sub.source.key() != done.source.key();
                if moved {
                    sub.source = done.source;
                    sub.validators.clear();
                    sub.failures = 0;
                    sub.problem = None;
                }
                sub.address = done.address;
                sub.name = done.name;
                sub.opts = done.opts;
                if !moved {
                    self.subs.dirty = true;
                    return;
                }
                id
            }
        };
        self.subs_check_now(id);
        if let Some(w) = &mut self.subs.window {
            w.select(&self.subs.store, id);
        }
    }

    /// Subscription `id` is new: checked at once.
    pub(super) fn subs_check_now(&mut self, id: u64) {
        self.subs.dirty = true;
        self.subs.forced.insert(id);
        self.subs.last_round = None;
    }

    /// `/show subscriptions:…` (screenshots, tests): `sample` fills made-up subscriptions,
    /// `edit` opens a new one's settings, `check` checks every one now.
    pub(super) fn subs_show(&mut self, what: &str) {
        match what {
            "sample" if crate::offscreen() => {
                self.subs.frozen = true;
                self.subs.store = subs::sample(unix_now());
                self.subs.window = None;
                self.subs_open(None);
            }
            "edit" => self.subs_open(Some("https://www.youtube.com/@blender".into())),
            "check" => {
                self.subs_open(None);
                self.subs_act(subs::Act::Check(Vec::new()));
            }
            _ => self.subs_open(None),
        }
    }
}

/// How each queued item's download goes, as the list says, by download id.
fn download_states(store: &subs::Store, items: &[Item]) -> HashMap<u64, subs::Dl> {
    let wanted: HashSet<u64> = store
        .subs
        .iter()
        .flat_map(|s| s.entries.iter().filter_map(|e| e.download))
        .collect();
    items
        .iter()
        .filter(|i| wanted.contains(&i.id))
        .map(|i| {
            let dl = match i.status {
                Status::Complete => subs::Dl::Done,
                Status::Error => subs::Dl::Failed,
                Status::Downloading => subs::Dl::Running(i.fraction()),
                Status::Stopped => subs::Dl::Stopped,
                Status::Queued => subs::Dl::Waiting,
            };
            (i.id, dl)
        })
        .collect()
}

/// A notification's title and text for new items `news` (subscription, title): one
/// subscription's name and its items' titles, or how many and from which.
fn news_text(news: &[(String, String)]) -> (String, String) {
    let mut subs: Vec<&str> = Vec::new();
    for (s, _) in news {
        if !subs.contains(&s.as_str()) {
            subs.push(s);
        }
    }
    let list = |items: Vec<&str>| {
        let mut body = String::new();
        for (k, t) in items.iter().enumerate() {
            let sep = if body.is_empty() {
                ""
            } else {
                crate::regional::comma()
            };
            if body.chars().count() + t.chars().count() > NEWS_MAX {
                body.push_str(sep);
                body.push_str(&crate::i18n::tn(
                    (items.len() - k) as u64,
                    "+{n} more",
                    "+{n} more",
                ));
                break;
            }
            body.push_str(sep);
            body.push_str(t);
        }
        body
    };
    if let [one] = subs[..] {
        return (
            one.to_owned(),
            list(news.iter().map(|(_, t)| t.as_str()).collect()),
        );
    }
    (
        crate::i18n::tn(
            news.len() as u64,
            // i18n: a notification's title: new items of several subscriptions were added (its text lists the subscriptions)
            "{n} new item",
            "{n} new items",
        ),
        list(subs),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_items_make_one_short_notification() {
        let one = vec![
            ("Studio".to_owned(), "A".to_owned()),
            ("Studio".to_owned(), "B".to_owned()),
        ];
        assert_eq!(news_text(&one), ("Studio".to_owned(), "A, B".to_owned()));
        let many = vec![
            ("Studio".to_owned(), "A".to_owned()),
            ("Podcast".to_owned(), "B".to_owned()),
            ("Studio".to_owned(), "C".to_owned()),
        ];
        assert_eq!(
            news_text(&many),
            ("3 new items".to_owned(), "Studio, Podcast".to_owned())
        );
        let long: Vec<(String, String)> = (0..40)
            .map(|i| ("S".to_owned(), format!("Episode number {i}")))
            .collect();
        let (_, body) = news_text(&long);
        assert!(
            body.ends_with("more") && body.chars().count() < NEWS_MAX + 20,
            "{body}"
        );
    }
}
