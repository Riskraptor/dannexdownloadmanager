//! The conversation with a running player over its JSON IPC: the file it moves to, the wait
//! for first pieces and stalls said with how far they are, its subtitles, K, and DDM's orders.

use super::*;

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
}

/// The ids of what DDM observes. What plays is known by its path (the address or the file it was
/// given), not its place in the list: the person reorders, removes and adds files in the player.
const PLAYING: u64 = 1;
const VOLUME: u64 = 2;
const DURATION: u64 = 3;
const PAUSED_FOR_CACHE: u64 = 4;
const BUFFERING: u64 = 5;
/// Where it is: observed (every frame it shows), so a file left right after a seek is remembered
/// where it was.
const POSITION: u64 = 6;
/// The id of what is asked each second.
const CACHE_AHEAD: u64 = 101;
/// The ids of the subtitle files added (one each: this, then on).
const SUB_ADDED: u64 = 1000;
/// How long a file's subtitle files are waited for before they are given anyway.
const SUBS_WAIT: Duration = Duration::from_secs(30);

/// The waits after each stall before it plays on, seconds ([`Tuning::adaptive`]).
const WAITS: [f64; 4] = [2.0, 4.0, 8.0, 15.0];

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
}

/// Where the player waits for data.
#[derive(Clone, Copy, PartialEq)]
enum Waiting {
    No,
    /// A file's first pieces, before its first frame.
    First,
    /// Its cache ran dry while playing.
    Stall,
}

impl Talk<'_> {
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

    /// "Starting... 40% · 6 s": how far the file's start is, from the bytes
    /// of it there against what a start needs, and the torrent's speed.
    fn first_note(&self) -> Option<String> {
        let (t, index) = self.torrent_file(self.heard.current)?;
        let size = t.sizes.get(index).copied().unwrap_or(0);
        let need = (size.min(HEAD) + (size / 4).min(TAIL)).max(1);
        let stats = t.torrents.seen(&t.hash)?;
        let have = stats.file_done.get(index).copied().unwrap_or(0).min(need);
        let fraction = have as f64 / need as f64;
        let percent = crate::i18n::percent(fraction, 0);
        Some(if stats.down_speed > 1.0 {
            let secs = ((need - have) as f64 / stats.down_speed).ceil();
            crate::i18n::fmt(
                // i18n: on the Dannex Player's picture while a torrent's video waits for its first pieces: {percent} of what it needs to start, {wait} about how long until it starts ("12 s"); keep it short
                crate::i18n::t("Starting... {percent} · {wait}"),
                &[
                    ("percent", &percent),
                    ("wait", &crate::model::time(secs.max(1.0))),
                ],
            )
        } else if have > 0 {
            crate::i18n::fmt(
                // i18n: on the Dannex Player's picture while a torrent's video waits for its first pieces: {percent} of what it needs to start
                crate::i18n::t("Starting... {percent}"),
                &[("percent", &percent)],
            )
        } else if stats.peers_live > 0 {
            // Nothing yet: who it is waiting for, so a torrent nobody sends doesn't look stuck.
            crate::i18n::tn(
                stats.peers_live as u64,
                // i18n: on the Dannex Player's picture while a torrent's video waits for its first pieces: {n} = the computers sharing it that it is connected to
                "Starting... connected to {n} peer",
                "Starting... connected to {n} peers",
            )
        } else {
            // i18n: on the Dannex Player's picture while a torrent's video waits for its first pieces and no computer sharing it is connected yet
            crate::i18n::t("Starting... looking for peers").to_owned()
        })
    }

    /// The entry playing's subtitle files, each with its title and language, the one in the
    /// language it prefers shown; once per entry (`added`). A torrent's are given once all there
    /// (`session` asks for them first): the player loads a subtitle file before it plays on, so one
    /// still coming would hold the picture. After `SUBS_WAIT` they are given anyway.
    fn add_subs(&self, added: &mut Option<usize>, since: std::time::Instant) -> Option<String> {
        let at = self.heard.current?;
        if *added == Some(at) {
            return None;
        }
        let list = self.subs.get(at)?;
        let there = self.entry(at).is_none_or(|e| {
            e.subs.iter().all(|s| match (&s.from, &self.plan.torrent) {
                (From::Torrent(i), Some(t)) => whole(t, *i),
                _ => true,
            })
        });
        if !there && since.elapsed() < SUBS_WAIT {
            return None;
        }
        *added = Some(at);
        let shown = preferred_sub(list, crate::i18n::code());
        tracing::debug!("player: {} subtitle file(s) given to it", list.len());
        let mut r = String::new();
        for (n, s) in list.iter().enumerate() {
            r.push_str(&ipc::command(
                &[
                    json!("sub-add"),
                    json!(s.target),
                    json!(if Some(n) == shown { "select" } else { "auto" }),
                    json!(s.title),
                    json!(s.lang),
                ],
                Some(SUB_ADDED + n as u64),
            ));
        }
        tracing::trace!("player: told {r}");
        (!r.is_empty()).then_some(r)
    }

    /// D, or Find subtitles... for this download: the app is told which file plays.
    fn find_subs(&self) {
        if let Some(e) = self.heard.current.and_then(|c| self.entry(c)) {
            tell(Event::FindSubs {
                item: self.plan.item,
                from: e.from.clone(),
            });
        }
    }

    /// A subtitle file found for `from`: added and shown now, if that file still plays.
    fn found_sub(
        &self,
        from: &From,
        path: &Path,
        lang: &str,
        title: &str,
        said: &str,
    ) -> Option<String> {
        let playing = self.heard.current.and_then(|c| self.entry(c));
        if playing.map(|e| &e.from) != Some(from) {
            return None;
        }
        tracing::info!("player: a subtitle found is shown");
        let mut r = ipc::command(
            &[
                json!("sub-add"),
                json!(path.display().to_string()),
                json!("select"),
                json!(title),
                json!(lang),
            ],
            None,
        );
        r.push_str(&ipc::show_text(said, 3000));
        Some(r)
    }

    /// The next entry's file once the one playing is safe (all there, or a minute read ahead):
    /// its first and last pieces asked for now, so it starts at once ([`Tuning::prefetch`]).
    fn warm_next(&mut self, warmed: &mut Option<usize>) {
        let Some(at) = self.heard.current else { return };
        let next = at + 1;
        if !self.tuning.prefetch || *warmed == Some(next) || !self.kept.contains(&next) {
            return;
        }
        // Never while it seeks or waits (its pieces first then: the speed test's seek took 5.7 s
        // → 7.9 s when the next file's were asked for at a seek into the last minute and a half).
        let ahead = self.heard.ahead.unwrap_or(0.0);
        let safe = self
            .torrent_file(Some(at))
            .is_some_and(|(t, i)| whole(t, i))
            || ahead >= 60.0
            || (ahead >= 15.0
                && self
                    .heard
                    .len
                    .zip(self.heard.pos)
                    .is_some_and(|(len, pos)| len - pos < 90.0));
        if !safe {
            return;
        }
        *warmed = Some(next);
        if let Some((t, index)) = self.torrent_file(Some(next)) {
            tracing::info!("player: the next file's first pieces are asked for now");
            let mut tasks = warm_file(t, index);
            // Its subtitles too (small: whole).
            for s in &self.plan.entries[next].subs {
                if let From::Torrent(i) = s.from {
                    let size = t.sizes.get(i).copied().unwrap_or(0);
                    tasks.push(tokio::spawn(warm(
                        t.torrents.clone(),
                        t.hash.clone(),
                        i,
                        0,
                        size,
                        Duration::from_secs(300),
                        2,
                    )));
                }
            }
            self.warming.extend(tasks);
        }
    }

    /// Hear the player until it closes: the file it moves to (its torrent's pieces first, the wait
    /// for its first pieces shown with how far it is), where it is, its stalls (a longer wait after
    /// each), the volume, K; and tell it DDM's orders.
    pub(super) async fn converse(
        &mut self,
        conn: Box<dyn ipc::Conn>,
        orders: &mut tokio::sync::mpsc::UnboundedReceiver<Order>,
    ) {
        let (read, mut write) = tokio::io::split(conn);
        let mut lines = BufReader::new(read).lines();
        let observe = |id: u64, name: &str| {
            ipc::command(&[json!("observe_property"), json!(id), json!(name)], None)
        };
        let mut out = vec![
            observe(PLAYING, "path"),
            observe(VOLUME, "volume"),
            observe(DURATION, "duration"),
            observe(PAUSED_FOR_CACHE, "paused-for-cache"),
            observe(BUFFERING, "cache-buffering-state"),
            observe(POSITION, "time-pos"),
        ];
        if self.plan.watch {
            out.push(ipc::show_text(
                // i18n: shown briefly on the Dannex Player's picture for a torrent watched without saving it (Add torrent → Watch now): K is the key that keeps it as a normal download
                crate::i18n::t("Not saved. Press K to keep it."),
                6000,
            ));
        }
        for o in out {
            if write.write_all(o.as_bytes()).await.is_err() {
                return;
            }
        }
        let mut every = tokio::time::interval(Duration::from_secs(1));
        let mut waiting = Waiting::No;
        let mut stall_since: Option<std::time::Instant> = None;
        let mut warmed: Option<usize> = None;
        // The entry whose subtitle files were given to the player, and since when it plays.
        let mut subs_added: Option<usize> = None;
        let mut entry_since = std::time::Instant::now();
        let mut is_kept = false;
        let mut buffering: Option<f64> = None;
        // The files chosen with the playlist's Add files... (the system's picker, beside).
        let (pick_tx, mut picks) = tokio::sync::mpsc::unbounded_channel::<Vec<PathBuf>>();
        loop {
            let msg = tokio::select! {
                Some(files) = picks.recv() => {
                    let mut add = String::new();
                    for f in files {
                        add.push_str(&ipc::command(
                            &[json!("loadfile"), json!(f.display().to_string()), json!("append")],
                            None,
                        ));
                    }
                    if !add.is_empty() && write.write_all(add.as_bytes()).await.is_err() {
                        break;
                    }
                    continue;
                }
                line = lines.next_line() => match line {
                    Ok(Some(l)) => {
                        tracing::trace!("player: said {l}");
                        ipc::parse(&l)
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
                order = orders.recv() => {
                    let line = match order {
                        Some(Order::Kept) if self.plan.watch && !is_kept => {
                            is_kept = true;
                            Some(kept_note())
                        }
                        Some(Order::Quit) => Some(ipc::command(&[json!("quit")], None)),
                        Some(Order::FindSubs) => {
                            self.find_subs();
                            None
                        }
                        Some(Order::AddSub {
                            from,
                            path,
                            lang,
                            title,
                            said,
                        }) => self.found_sub(&from, &path, &lang, &title, &said),
                        Some(Order::Say(text)) => Some(ipc::show_text(&text, 3000)),
                        _ => None,
                    };
                    if let Some(l) = line
                        && write.write_all(l.as_bytes()).await.is_err()
                    {
                        break;
                    }
                    continue;
                }
                _ = every.tick() => {
                    let mut asks = String::new();
                    if self.plan.torrent.is_some() {
                        asks.push_str(&ipc::command(
                            &[json!("get_property"), json!("demuxer-cache-duration")],
                            Some(CACHE_AHEAD),
                        ));
                    }
                    // The wait said again, with how far it is.
                    match waiting {
                        Waiting::First => {
                            if let Some(note) = self.first_note() {
                                asks.push_str(&ipc::show_text(&note, 2500));
                            }
                        }
                        Waiting::Stall => asks.push_str(&ipc::show_text(&buffering_note(buffering), 2500)),
                        Waiting::No => {}
                    }
                    if write.write_all(asks.as_bytes()).await.is_err() {
                        break;
                    }
                    if waiting == Waiting::No {
                        self.warm_next(&mut warmed);
                    }
                    continue;
                }
            };
            let Some(msg) = msg else { continue };
            let mut reply: Option<String> = None;
            match msg {
                ipc::Msg::Property(PLAYING, v) => {
                    let at = v.as_str().and_then(|p| self.entry_at(p));
                    if at != self.heard.current {
                        // The file before was left where it was.
                        if let Some(key) = self.heard.key.take()
                            && !self.heard.ended_whole
                            && let Some(pos) = self.heard.pos
                        {
                            self.mem
                                .left(&key, pos, self.heard.len.unwrap_or(0.0), now());
                            tracing::debug!("player: left {key} at {pos:.1} s");
                        }
                        self.heard.current = at;
                        self.heard.key = at.and_then(|a| self.entry(a)).map(|e| e.key.clone());
                        entry_since = std::time::Instant::now();
                        self.heard.pos = None;
                        self.heard.len = None;
                        self.heard.ahead = None;
                        self.heard.ended_whole = false;
                    }
                    if let Some((t, index)) = self.torrent_file(at) {
                        tell(Event::Playing {
                            item: self.plan.item,
                            hash: t.hash.clone(),
                            index,
                        });
                        if !whole(t, index) {
                            waiting = Waiting::First;
                            reply = self.first_note().map(|n| ipc::show_text(&n, 2500));
                        }
                    }
                }
                ipc::Msg::Property(VOLUME, v) => {
                    if let Some(v) = v.as_f64() {
                        self.mem.volume = Some(v);
                    }
                }
                ipc::Msg::Property(DURATION, v) => self.heard.len = v.as_f64(),
                ipc::Msg::Property(BUFFERING, v) => buffering = v.as_f64(),
                ipc::Msg::Property(PAUSED_FOR_CACHE, v) => {
                    let paused = v.as_bool().unwrap_or(false);
                    if paused && stall_since.is_none() && self.heard.measured.first_frame.is_some()
                    {
                        stall_since = Some(std::time::Instant::now());
                        self.heard.measured.stalls += 1;
                        waiting = Waiting::Stall;
                        let mut r = ipc::show_text(&buffering_note(buffering), 2500);
                        // A longer wait each time: fewer stalls on a network slower than the
                        // video.
                        if self.tuning.adaptive && self.plan.torrent.is_some() {
                            let k = (self.heard.measured.stalls as usize).min(WAITS.len() - 1);
                            r.push_str(&ipc::command(
                                &[
                                    json!("set_property"),
                                    json!("cache-pause-wait"),
                                    json!(WAITS[k]),
                                ],
                                None,
                            ));
                        }
                        reply = Some(r);
                    } else if !paused && let Some(since) = stall_since.take() {
                        self.heard.measured.stalled += since.elapsed();
                        if waiting == Waiting::Stall {
                            waiting = Waiting::No;
                            reply = Some(ipc::show_text("", 0));
                        }
                    }
                }
                ipc::Msg::Property(POSITION, Value::Number(n)) => {
                    self.heard.pos = n.as_f64();
                    // It plays: its video is loaded (its own events may have come before DDM
                    // was listening).
                    if self.heard.measured.first_frame.is_none() && self.heard.pos > Some(0.0) {
                        self.heard.measured.first_frame = Some(self.started.elapsed());
                    }
                    reply = self.add_subs(&mut subs_added, entry_since);
                }
                ipc::Msg::Reply {
                    id: CACHE_AHEAD,
                    data,
                } => {
                    self.heard.ahead = data.ok().and_then(|v| v.as_f64());
                }
                // Its subtitle files, each with its title and language, beside the playing (one
                // whose pieces take their time never holds the picture); once each is in, the
                // player chooses among all its subtitles by the languages it prefers.
                ipc::Msg::FileLoaded => reply = self.add_subs(&mut subs_added, entry_since),
                // A subtitle file the player couldn't take (asked while its video was still
                // loading): asked again at the next sign the video is there.
                ipc::Msg::Reply { id, data: Err(e) } if id >= SUB_ADDED => {
                    tracing::debug!("player: a subtitle file wasn't added: {e}");
                    subs_added = None;
                }
                ipc::Msg::PlaybackRestart => {
                    if self.heard.measured.first_frame.is_none() {
                        self.heard.measured.first_frame = Some(self.started.elapsed());
                        // Its picture shows: the Library's ring for this start goes.
                        super::started(self.plan.item);
                    }
                    let mut r = String::new();
                    if let Some(subs) = self.add_subs(&mut subs_added, entry_since) {
                        r.push_str(&subs);
                    }
                    if waiting == Waiting::First {
                        waiting = Waiting::No;
                        r.push_str(&ipc::show_text("", 0));
                    }
                    reply = (!r.is_empty()).then_some(r);
                }
                ipc::Msg::EndFile { reason, error } => {
                    if reason == "eof" {
                        self.heard.ended_whole = true;
                        if let Some(key) = &self.heard.key {
                            self.mem.finished(key, now());
                        }
                    } else if reason == "error" {
                        tracing::warn!(
                            item = %self.plan.label,
                            "player: a file couldn't be played: {}",
                            error.unwrap_or_default()
                        );
                    }
                }
                ipc::Msg::ClientMessage(words)
                    if words.first().is_some_and(|w| w == "ddm-find-subs") =>
                {
                    self.find_subs();
                }
                ipc::Msg::ClientMessage(words)
                    if words.first().is_some_and(|w| w == "ddm-add-files") =>
                {
                    let tx = pick_tx.clone();
                    // The player's window, as it said it: the picker opens above it.
                    let over = words.get(1).and_then(|w| w.trim().parse::<i64>().ok());
                    crate::launch::blocking_here(move || {
                        let _ = tx.send(pick_media(over));
                    });
                }
                ipc::Msg::ClientMessage(words)
                    if words.first().is_some_and(|w| w == "ddm-keep")
                        && self.plan.watch
                        && !is_kept =>
                {
                    is_kept = true;
                    tell(Event::Keep {
                        item: self.plan.item,
                    });
                    reply = Some(kept_note());
                }
                _ => {}
            }
            if let Some(r) = reply
                && write.write_all(r.as_bytes()).await.is_err()
            {
                break;
            }
        }
        if let Some(since) = stall_since {
            self.heard.measured.stalled += since.elapsed();
        }
    }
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

/// "Buffering... 45%" while the player waits for data in the middle of a file.
fn buffering_note(state: Option<f64>) -> String {
    match state {
        Some(p) => crate::i18n::fmt(
            // i18n: on the Dannex Player's picture while it waits for data in the middle of a video: {percent} of the wait done
            crate::i18n::t("Buffering... {percent}"),
            &[("percent", &crate::i18n::percent(p / 100.0, 0))],
        ),
        // i18n: on the Dannex Player's picture while it waits for data in the middle of a video
        None => crate::i18n::t("Buffering...").to_owned(),
    }
}

/// Seconds since 1970 (when a place was left).
pub(super) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// What the player shows once a torrent watched without saving is kept.
fn kept_note() -> String {
    ipc::show_text(
        // i18n: shown on the Dannex Player's picture once a torrent watched without saving is kept (K, or Keep it in its progress window): it stays in the download list and finishes there
        crate::i18n::t("Kept in your downloads"),
        4000,
    )
}

/// Whether torrent file `index` is all there (no first pieces to wait for).
pub(super) fn whole(t: &Streamed, index: usize) -> bool {
    let size = t.sizes.get(index).copied().unwrap_or(0);
    t.torrents
        .seen(&t.hash)
        .and_then(|s| s.file_done.get(index).copied())
        .is_some_and(|done| size > 0 && done >= size)
}
