//! The conversation with a running player over its JSON IPC: the file it moves to, its waits
//! (`waits`: said with how far they are, and how long it waits before it plays on, `patience`),
//! its subtitles (`subs`), Save, and DDM's orders.

use super::patience::{Cause, Patience};
use super::*;

mod subs;
mod tracks;
mod waits;

pub(super) use tracks::group_of;

/// What DDM heard from a player.
#[derive(Default)]
pub(super) struct Heard {
    /// The entry playing (an index into the plan's entries, then the files added in the player).
    pub(super) current: Option<usize>,
    /// What its place is remembered by.
    pub(super) key: Option<String>,
    /// Where it is in it, and its length, seconds.
    pub(super) pos: Option<f64>,
    pub(super) len: Option<f64>,
    /// It played to its end.
    pub(super) ended_whole: bool,
    /// Seconds of it read ahead of what plays (the player's cache).
    pub(super) ahead: Option<f64>,
    pub(super) measured: Measured,
    /// The last file it couldn't play, in words.
    pub(super) unplayable: Option<String>,
}

/// The ids of what DDM observes. What plays is known by its path (the address or the file it was
/// given), not its place in the list: the person reorders, removes and adds files in the player.
const PLAYING: u64 = 1;
const VOLUME: u64 = 2;
const DURATION: u64 = 3;
const PAUSED_FOR_CACHE: u64 = 4;
/// Where it is: observed (every frame it shows), so a file left right after a seek is remembered
/// where it was.
const POSITION: u64 = 6;
/// The sound track and the subtitles shown: the person's changes are told from a slow network.
const SOUND: u64 = 7;
const SUBTITLES: u64 = 8;
/// The id of what is asked each second.
const CACHE_AHEAD: u64 = 101;
/// DDM showed subtitles itself this short a time ago: the change the player says is that one.
const OWN_CHANGE: Duration = Duration::from_secs(3);
/// The tracks a file starts with may be said just after its picture came: no person is so quick.
const STARTS_WITH: Duration = Duration::from_millis(300);

/// A conversation with one player.
pub(super) struct Talk<'a> {
    pub(super) plan: &'a Plan,
    pub(super) kept: &'a [usize],
    /// What the player was given for each of the plan's entries (an address or a path).
    pub(super) targets: &'a [String],
    /// Files added in the player (its playlist's Add files...), after the plan's entries.
    pub(super) added: Vec<Entry>,
    /// Each entry's subtitle files (by index into the plan's entries).
    pub(super) subs: &'a [Vec<SubTrack>],
    pub(super) mem: &'a mut memory::Memory,
    pub(super) tuning: Tuning,
    pub(super) started: std::time::Instant,
    pub(super) heard: Heard,
    /// The tasks asking for pieces ahead of the player ([`warm_file`]).
    pub(super) warming: Vec<tokio::task::JoinHandle<bool>>,
    /// Where each file was last read from ([`server::Places`]).
    pub(super) places: Option<server::Places>,
    patience: Patience,
    /// A file opened and not shown yet, since.
    opening: Option<std::time::Instant>,
    /// When the picture of the file opened last came.
    opened: Option<std::time::Instant>,
    /// The sound track and the subtitles were said once: how things were as DDM began to listen.
    said: [bool; 2],
    /// The person went elsewhere in it and it doesn't play there yet, since.
    seeking: Option<std::time::Instant>,
    /// It ran out of data, since.
    dry: Option<std::time::Instant>,
    /// Its tracks are known: subtitle files can be added.
    loaded: bool,
    given: subs::Subs,
    /// The tracks the person chose for this show or film ([`tracks`]), and what they are just
    /// changing.
    chosen: memory::Tracks,
    choosing: Option<Cause>,
    /// The place whose part before it was asked for: the file, and the byte.
    behind: Option<(usize, u64)>,
    /// The parts on the disk as last said to the controls.
    parts_said: Option<String>,
    parts: Vec<(f64, f64)>,
    /// The seek bar's small pictures ([`peek`]), and the folder they are made in.
    peeks: Option<peek::Peeks>,
    pub(super) peek_home: Option<PathBuf>,
    is_kept: bool,
}

impl<'a> Talk<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        plan: &'a Plan,
        kept: &'a [usize],
        targets: &'a [String],
        subs: &'a [Vec<SubTrack>],
        mem: &'a mut memory::Memory,
        tuning: Tuning,
        started: std::time::Instant,
        places: Option<server::Places>,
        chosen: memory::Tracks,
    ) -> Talk<'a> {
        Talk {
            plan,
            kept,
            targets,
            added: Vec::new(),
            subs,
            mem,
            tuning,
            started,
            heard: Heard::default(),
            warming: Vec::new(),
            places,
            patience: Patience::new(),
            opening: Some(started),
            opened: None,
            said: [false; 2],
            seeking: None,
            dry: None,
            loaded: false,
            given: subs::Subs::default(),
            chosen,
            choosing: None,
            behind: None,
            parts_said: None,
            parts: Vec::new(),
            peeks: None,
            peek_home: None,
            is_kept: false,
        }
    }

    /// Entry `at`: the plan's, then the files added in the player.
    pub(super) fn entry(&self, at: usize) -> Option<&Entry> {
        let n = self.plan.entries.len();
        if at < n {
            self.plan.entries.get(at)
        } else {
            self.added.get(at - n)
        }
    }

    /// The entry the player plays by `path` (what it was given): one of the plan's, one added
    /// before, or a file on the disk added now (Add files...). None: nothing DDM knows.
    fn entry_at(&mut self, path: &str) -> Option<usize> {
        if let Some(i) = self.targets.iter().position(|t| t == path) {
            return Some(i);
        }
        let n = self.plan.entries.len();
        let file = Path::new(path);
        let key = memory::file_key(file);
        if let Some(i) = self.added.iter().position(|e| e.key == key) {
            return Some(n + i);
        }
        if !file.is_absolute() || !media::playable(file) {
            return None;
        }
        self.added.push(file_entry(file));
        Some(n + self.added.len() - 1)
    }

    /// The torrent file entry `at` plays from, if streamed.
    fn torrent_file(&self, at: Option<usize>) -> Option<(&Streamed, usize)> {
        let e = self.entry(at?)?;
        match (&e.from, &self.plan.torrent) {
            (From::Torrent(i), Some(t)) => Some((t, *i)),
            _ => None,
        }
    }

    /// The order that sets how long it waits for data before it plays on, when that changed
    /// ([`Tuning::adaptive`]; only what is streamed ever waits).
    fn set_wait(&self, wait: Option<f64>) -> Option<String> {
        wait.filter(|_| self.tuning.adaptive && self.streams())
            .map(|w| {
                ipc::command(
                    &[json!("set_property"), json!("cache-pause-wait"), json!(w)],
                    None,
                )
            })
    }

    /// What plays comes from DDM's server while it downloads.
    fn streams(&self) -> bool {
        self.plan.torrent.is_some() || self.plan.remote.is_some()
    }

    /// How the file playing comes, when it isn't a torrent session's ([`server::Files::coming`]).
    fn coming(&self) -> Option<server::Coming> {
        let From::Remote(index) = self.entry(self.heard.current?)?.from else {
            return None;
        };
        self.plan.remote.as_ref()?.files.coming(index)
    }

    /// The player plays `path` now: the file before was left where it was.
    fn plays(&mut self, path: Option<&str>, now: std::time::Instant) -> String {
        let at = path.and_then(|p| self.entry_at(p));
        let mut r = String::new();
        if at != self.heard.current || at.is_none() {
            if let Some(key) = self.heard.key.take()
                && !self.heard.ended_whole
                && let Some(pos) = self.heard.pos
            {
                self.mem
                    .left(&key, pos, self.heard.len.unwrap_or(0.0), self::now());
                tracing::debug!("player: left {key} at {pos:.1} s");
            }
            self.heard.current = at;
            self.heard.key = at.and_then(|a| self.entry(a)).map(|e| e.key.clone());
            self.heard.pos = None;
            self.heard.len = None;
            self.heard.ahead = None;
            self.heard.ended_whole = false;
            self.opening = at.map(|_| now);
            self.seeking = None;
            self.dry = None;
            self.loaded = false;
            self.behind = None;
            self.parts_said = None;
            self.parts.clear();
            let wait = self.patience.opened();
            r.extend(self.set_wait(wait));
            self.open_subs();
        }
        if let Some((t, index)) = self.torrent_file(at) {
            tell(Event::Playing {
                item: self.plan.item,
                hash: t.hash.clone(),
                index,
            });
        }
        r.extend(self.wait_note(now));
        r
    }

    /// The person chose another sound track or other subtitles (`what`): the stop that follows is
    /// that change's, and short.
    fn track_changed(&mut self, what: Cause, now: std::time::Instant) -> Option<String> {
        // What a file starts with is no change, nor is what the player answers as DDM begins to
        // listen: a film that starts at once shows its picture before. Taken for the person's,
        // its subtitles weren't shown, and the whole show was remembered as wanting none.
        let first = !std::mem::replace(&mut self.said[usize::from(what == Cause::Sound)], true);
        if first || self.opening.is_some() {
            return None;
        }
        // Nor what DDM shows itself. Its file is all there already, so the player reads nothing
        // again for it: a film that has just started still waits for its start, not for this (the
        // short wait of a change made it stop twice, 2026-12-23).
        let own = what == Cause::Subtitles
            && self
                .given
                .own
                .take()
                .is_some_and(|at| now.duration_since(at) <= OWN_CHANGE);
        let starts = |at| now.duration_since(at) < STARTS_WITH;
        if own || self.opened.is_some_and(starts) {
            return None;
        }
        if what == Cause::Subtitles {
            self.given.chosen = true;
        }
        let mut r = self.ask_tracks(what);
        self.heard.measured.changes += 1;
        let wait = self.patience.asked(what, now);
        r.extend(self.set_wait(wait));
        Some(r)
    }

    /// Its data ran out (`paused`), or came again.
    fn ran_dry(&mut self, paused: bool, now: std::time::Instant) -> Option<String> {
        let mut r = String::new();
        if paused {
            if self.dry.is_some() || self.opening.is_some() {
                return None;
            }
            self.dry = Some(now);
            let (cause, wait) = self.patience.stopped(now);
            if cause == Cause::Stall {
                self.heard.measured.stalls += 1;
            }
            r.extend(self.set_wait(wait));
            r.extend(self.wait_note(now));
        } else if self.dry.take().is_some() {
            self.plays_on(now);
        }
        (!r.is_empty()).then_some(r)
    }

    /// It plays again: what it had waited for is counted.
    fn plays_on(&mut self, now: std::time::Instant) {
        match self.patience.plays(now) {
            Some((Cause::Stall, waited)) => self.heard.measured.stalled += waited,
            Some((Cause::Start, waited)) => {
                tracing::debug!("player: {waited:?} more to play on after its first picture");
            }
            Some((cause, waited)) => {
                let m = &mut self.heard.measured;
                m.slowest_change = m.slowest_change.max(waited);
                if waited >= Duration::from_secs(2) {
                    tracing::info!(
                        "player: {waited:?} to play on after a change ({})",
                        cause.word()
                    );
                }
            }
            None => {}
        }
    }

    /// Its picture shows (a file's start, or after it went elsewhere in it).
    fn shows(&mut self, now: std::time::Instant) -> Option<String> {
        if self.heard.measured.first_frame.is_none() {
            self.heard.measured.first_frame = Some(self.started.elapsed());
            // The Library's ring for this start goes.
            super::started(self.plan.item);
        }
        if self.opening.take().is_some() {
            self.opened = Some(now);
        }
        if let Some(since) = self.seeking.take() {
            let m = &mut self.heard.measured;
            m.seeks += 1;
            m.slowest_seek = m.slowest_seek.max(now.duration_since(since));
        }
        self.loaded = true;
        if self.dry.is_none() {
            self.plays_on(now);
        }
        self.give_subs(now)
    }

    /// Once a second: what is asked of the player and said to it.
    fn each_second(&mut self, beat: u64, warmed: &mut Option<usize>) -> String {
        let now = std::time::Instant::now();
        let mut r = String::new();
        if self.streams() {
            r.push_str(&ipc::command(
                &[json!("get_property"), json!("demuxer-cache-duration")],
                Some(CACHE_AHEAD),
            ));
            if beat.is_multiple_of(2) {
                r.extend(self.parts_there());
            }
        }
        let wait = self.patience.tick(now);
        r.extend(self.set_wait(wait));
        r.extend(self.wait_note(now));
        r.extend(self.give_subs(now));
        if self.safe() {
            self.warm_behind();
            self.ask_other_subs();
            self.warm_next(warmed);
        }
        r
    }

    /// One of DDM's orders, as what the player is told.
    fn order(&mut self, order: Order) -> Option<String> {
        match order {
            Order::Kept if self.plan.watch.is_some() && !self.is_kept => {
                self.is_kept = true;
                Some(kept_note())
            }
            Order::Kept => None,
            Order::Quit => Some(ipc::command(&[json!("quit")], None)),
            Order::FindSubs => {
                self.find_subs();
                None
            }
            Order::AddSub {
                from,
                path,
                lang,
                title,
                said,
            } => self.found_sub(&from, &path, &lang, &title, &said),
            Order::Say(text) => Some(ipc::say(&text)),
        }
    }

    /// Hear the player until it closes, tell it what it waits for and DDM's orders.
    pub(super) async fn converse(
        &mut self,
        conn: Box<dyn ipc::Conn>,
        orders: &mut tokio::sync::mpsc::UnboundedReceiver<Order>,
    ) {
        let (read, mut write) = tokio::io::split(conn);
        let mut lines = BufReader::new(read).lines();
        let mut first = String::new();
        for (id, name) in [
            (PLAYING, "path"),
            (VOLUME, "volume"),
            (DURATION, "duration"),
            (PAUSED_FOR_CACHE, "paused-for-cache"),
            (POSITION, "time-pos"),
            (SOUND, "aid"),
            (SUBTITLES, "sid"),
        ] {
            first.push_str(&ipc::command(
                &[json!("observe_property"), json!(id), json!(name)],
                None,
            ));
        }
        if let Some(folder) = &self.plan.watch {
            first.push_str(&ipc::unsaved(&folder.display().to_string()));
        }
        if write.write_all(first.as_bytes()).await.is_err() {
            return;
        }
        let mut every = tokio::time::interval(Duration::from_secs(1));
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut beat = 0u64;
        let mut warmed: Option<usize> = None;
        // What the system's pickers gave (beside: the files for the playlist, the folder to save in).
        let (pick_tx, mut picks) = tokio::sync::mpsc::unbounded_channel::<Picked>();
        loop {
            let reply = tokio::select! {
                Some(picked) = picks.recv() => self.picked(picked),
                line = lines.next_line() => match line {
                    Ok(Some(l)) => {
                        tracing::trace!("player: said {l}");
                        ipc::parse(&l).and_then(|msg| self.heard_now(msg, &pick_tx))
                    }
                    Ok(None) => {
                        tracing::debug!("player: its pipe ended");
                        break;
                    }
                    Err(e) => {
                        tracing::debug!("player: its pipe failed: {e}");
                        break;
                    }
                },
                Some(order) = orders.recv() => self.order(order),
                _ = every.tick() => {
                    beat += 1;
                    Some(self.each_second(beat, &mut warmed))
                }
            };
            if let Some(r) = reply.filter(|r| !r.is_empty())
                && write.write_all(r.as_bytes()).await.is_err()
            {
                break;
            }
        }
        // Closed while it waited.
        self.plays_on(std::time::Instant::now());
    }

    /// What the player said, and what it is told for it.
    fn heard_now(
        &mut self,
        msg: ipc::Msg,
        picks: &tokio::sync::mpsc::UnboundedSender<Picked>,
    ) -> Option<String> {
        let now = std::time::Instant::now();
        match msg {
            ipc::Msg::Property(PLAYING, v) => return Some(self.plays(v.as_str(), now)),
            ipc::Msg::Property(VOLUME, v) => {
                if let Some(v) = v.as_f64() {
                    self.mem.volume = Some(v);
                }
            }
            ipc::Msg::Property(DURATION, v) => self.heard.len = v.as_f64(),
            ipc::Msg::Property(PAUSED_FOR_CACHE, v) => {
                return self.ran_dry(v.as_bool().unwrap_or(false), now);
            }
            ipc::Msg::Property(SOUND, _) => return self.track_changed(Cause::Sound, now),
            ipc::Msg::Property(SUBTITLES, _) => return self.track_changed(Cause::Subtitles, now),
            ipc::Msg::Property(POSITION, Value::Number(n)) => {
                let before = std::mem::replace(&mut self.heard.pos, n.as_f64());
                // It goes on from the first place it said: its picture shows (its own events may
                // have come before DDM was listening). That first place alone says nothing: a film
                // resumed in its middle has it at once, long before a picture.
                if self.heard.measured.first_frame.is_none()
                    && before.is_some_and(|b| self.heard.pos > Some(b))
                {
                    return self.shows(now);
                }
            }
            ipc::Msg::Reply {
                id: CACHE_AHEAD,
                data,
            } => self.heard.ahead = data.ok().and_then(|v| v.as_f64()),
            ipc::Msg::Reply {
                id: tracks::TRACKS,
                data,
            } => {
                return data.ok().and_then(|list| self.tracks_said(&list));
            }
            // Its subtitle files, each with its title and language, beside the playing.
            ipc::Msg::FileLoaded => {
                self.loaded = true;
                return self.give_subs(now);
            }
            ipc::Msg::Reply { id, data } if id >= subs::GIVEN => {
                self.sub_answer(id, data.map(|_| ()));
                return self.give_subs(now);
            }
            ipc::Msg::Seek if self.opening.is_none() => {
                self.seeking = Some(now);
                let wait = self.patience.asked(Cause::Seek, now);
                return self.set_wait(wait);
            }
            ipc::Msg::PlaybackRestart => return self.shows(now),
            ipc::Msg::EndFile { reason, error } => {
                if reason == "eof" {
                    self.heard.ended_whole = true;
                    if let Some(key) = &self.heard.key {
                        self.mem.finished(key, self::now());
                    }
                } else if reason == "error" {
                    let error = error.unwrap_or_default();
                    tracing::warn!(
                        item = %self.plan.label,
                        "player: a file couldn't be played: {error}"
                    );
                    return Some(self.cant_play(&error));
                }
            }
            ipc::Msg::ClientMessage(words) => self.asked(&words, picks),
            _ => {}
        }
        None
    }

    /// The file it has just given up: said over the next one's picture, or by DDM's window when
    /// nothing is left to play ([`Heard::unplayable`]).
    fn cant_play(&mut self, error: &str) -> String {
        let name = self
            .heard
            .current
            .and_then(|c| self.entry(c))
            .map_or(self.plan.label.as_str(), |e| e.name.as_str());
        let why = crate::i18n::fmt(
            match error {
                "unrecognized file format" => {
                    // i18n: a file the Dannex Player can't play, {name} is its name
                    crate::i18n::t(
                        "{name} can't be played: it is damaged, or it isn't a video or a song.",
                    )
                }
                // i18n: a file the Dannex Player can't play, {name} is its name
                "no audio or video data played" => crate::i18n::t(
                    "{name} can't be played: there is no picture or sound in it that the player knows.",
                ),
                // i18n: a file the Dannex Player can't play, {name} is its name
                _ => crate::i18n::t("{name} can't be played: it couldn't be read."),
            },
            &[("name", name)],
        );
        let said = ipc::say(&why);
        self.heard.unplayable = Some(why);
        said
    }

    /// The small picture for a place on the seek bar: made beside, or none now (its part of the
    /// film isn't on the disk).
    fn peek(&mut self, words: &[String], tx: tokio::sync::mpsc::UnboundedSender<Picked>) {
        let Some(want) = peek::asked(words) else {
            return;
        };
        let (Some(file), Some(home)) = (self.on_disk(want.at), self.peek_home.clone()) else {
            let _ = tx.send(Picked::Peek(peek::Made { want, path: None }));
            return;
        };
        self.peeks
            .get_or_insert_with(|| {
                peek::Peeks::start(home, move |made| {
                    let _ = tx.send(Picked::Peek(made));
                })
            })
            .want(want, file);
    }

    /// What plays, as a file on the disk that can be read around `at` (seconds) now.
    fn on_disk(&self, at: f64) -> Option<PathBuf> {
        let e = self.entry(self.heard.current?)?;
        match &e.from {
            From::Disk(path) => Some(path.clone()),
            From::Torrent(index) => {
                let t = self.plan.torrent.as_ref()?;
                let len = self.heard.len.filter(|l| *l > 0.0)?;
                (whole(t, *index) || peek::there(&self.parts, at / len))
                    .then(|| t.torrents.seen_path(&t.hash, *index))
                    .flatten()
            }
            From::Remote(index) => self.plan.remote.as_ref()?.files.whole(*index),
        }
    }

    /// What the person asked for in the player's controls, by its message.
    fn asked(&mut self, words: &[String], picks: &tokio::sync::mpsc::UnboundedSender<Picked>) {
        // The player's window, as it said it: a picker opens above it.
        let over = words.get(1).and_then(|w| w.trim().parse::<i64>().ok());
        let tx = picks.clone();
        match words.first().map(String::as_str) {
            Some("ddm-peek") => self.peek(words, tx),
            Some("ddm-find-subs") => self.find_subs(),
            Some("ddm-keep-setting") => {
                if let [_, name, value, ..] = words {
                    self.mem.set(name, value);
                }
            }
            Some("ddm-add-files") => drop(crate::launch::blocking_here(move || {
                let _ = tx.send(Picked::Files(pick_media(over)));
            })),
            Some("ddm-keep") if !self.is_kept => {
                if let Some(folder) = self.plan.watch.clone() {
                    let _ = tx.send(Picked::Folder(folder));
                }
            }
            Some("ddm-keep-in") if !self.is_kept => {
                if let Some(folder) = self.plan.watch.clone() {
                    drop(crate::launch::blocking_here(move || {
                        if let Some(f) = pick_folder(over, &folder) {
                            let _ = tx.send(Picked::Folder(f));
                        }
                    }));
                }
            }
            _ => {}
        }
    }

    /// What a picker gave.
    fn picked(&mut self, picked: Picked) -> Option<String> {
        match picked {
            Picked::Files(files) => Some(
                files
                    .into_iter()
                    .map(|f| {
                        ipc::command(
                            &[
                                json!("loadfile"),
                                json!(f.display().to_string()),
                                json!("append"),
                            ],
                            None,
                        )
                    })
                    .collect(),
            ),
            Picked::Peek(made) => {
                let path = made.path.map(|p| p.display().to_string());
                let w = &made.want;
                Some(ipc::peek(
                    &w.turn,
                    &w.key,
                    &path.unwrap_or_default(),
                    w.w,
                    w.h,
                ))
            }
            Picked::Folder(folder) => {
                if self.is_kept || self.plan.watch.is_none() {
                    return None;
                }
                self.is_kept = true;
                tell(Event::Keep {
                    item: self.plan.item,
                    folder: Some(folder),
                });
                Some(kept_note())
            }
        }
    }
}

/// What came from beside the conversation: the system's pickers, the seek bar's pictures.
enum Picked {
    /// The playlist's Add files...
    Files(Vec<PathBuf>),
    /// The folder a torrent watched without saving is saved in.
    Folder(PathBuf),
    Peek(peek::Made),
}

/// What the end-to-end tests choose in the picker, in place of a person.
#[cfg(test)]
pub(super) static PICKED: std::sync::Mutex<Option<Vec<PathBuf>>> = std::sync::Mutex::new(None);

/// The playlist's Add files...: the system's picker, above the player's window `over` (its
/// `window-id`), the videos and sounds chosen in it.
fn pick_media(over: Option<i64>) -> Vec<PathBuf> {
    #[cfg(test)]
    if let Some(files) = PICKED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
    {
        return files;
    }
    let dialog = rfd::FileDialog::new()
        // i18n: the title of the file picker the Dannex Player's playlist opens (its Add files... button)
        .set_title(crate::i18n::t("Add files to the playlist"));
    #[cfg(windows)]
    let dialog = crate::win32::picker_over(dialog, over);
    #[cfg(unix)]
    let dialog = crate::unix::picker_over(dialog, over);
    dialog
        .pick_files()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| media::playable(p))
        .collect()
}

/// Seconds since 1970 (when a place was left).
pub(super) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// What the player says once a torrent watched without saving is kept.
fn kept_note() -> String {
    // i18n: said in the Dannex Player for a moment once a torrent watched without saving is saved (its Save button, K, or Save in its progress window): it stays in the download list and finishes there
    ipc::saved(crate::i18n::t("Saved to your downloads"))
}

/// Save to another folder...: the system's folder picker, above the player's window `over`,
/// opened in `at`.
fn pick_folder(over: Option<i64>, at: &Path) -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(files) = PICKED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
    {
        return files.into_iter().next();
    }
    let dialog = rfd::FileDialog::new()
        // i18n: the title of the folder picker the Dannex Player's Save to another folder... opens
        .set_title(crate::i18n::t("Save the film to"))
        .set_directory(at);
    #[cfg(windows)]
    let dialog = crate::win32::picker_over(dialog, over);
    #[cfg(unix)]
    let dialog = crate::unix::picker_over(dialog, over);
    dialog.pick_folder()
}

/// Whether torrent file `index` is all there (no first pieces to wait for).
pub(super) fn whole(t: &Streamed, index: usize) -> bool {
    let size = t.sizes.get(index).copied().unwrap_or(0);
    t.torrents
        .seen(&t.hash)
        .and_then(|s| s.file_done.get(index).copied())
        .is_some_and(|done| size > 0 && done >= size)
}
