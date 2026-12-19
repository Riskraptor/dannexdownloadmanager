//! The subtitle files of what plays: the one in the language the person reads asked for first,
//! each given to the player once it is all there, beside the playing.

use super::*;

/// The ids of the subtitle files given (one each: this, then on).
pub(super) const GIVEN: u64 = 1000;
/// Tries for a file the player didn't take.
const TRIES: u8 = 4;
/// One file after the other, so the menu lists them in their order; a slow one doesn't hold the
/// next ones longer than this.
const ONE: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq)]
enum State {
    /// Not given yet, after so many tries.
    Waits(u8),
    Given(std::time::Instant, u8),
    In,
    /// The player can't read it.
    Out,
}

/// How far the subtitle files of the entry playing are.
#[derive(Default)]
pub(super) struct Subs {
    files: Vec<State>,
    /// The one in the language preferred (shown once it is there).
    shown: Option<usize>,
    /// The person chose other subtitles meanwhile: theirs stay.
    pub(super) chosen: bool,
    /// When DDM itself had some shown (the player says so as it does a person's choice).
    pub(super) own: Option<std::time::Instant>,
    /// The rest of them are asked for (the first one's pieces came first).
    rest: bool,
}

impl Talk<'_> {
    /// Another file plays: its subtitles from the start, the preferred one asked for now.
    pub(super) fn open_subs(&mut self) {
        let at = self.heard.current;
        let list = at.and_then(|a| self.subs.get(a));
        self.given = Subs {
            files: vec![State::Waits(0); list.map_or(0, Vec::len)],
            shown: list.and_then(|l| preferred_sub(l, &self.chosen, crate::i18n::code())),
            // Turned off for this show: none comes by itself.
            chosen: self.chosen.subs == memory::NO_SUBS,
            ..Subs::default()
        };
        if let Some(n) = self.given.shown {
            self.ask_subs(&[n]);
        }
    }

    /// The other subtitle files' pieces, once the film itself has what it needs.
    pub(super) fn ask_other_subs(&mut self) {
        if std::mem::replace(&mut self.given.rest, true) {
            return;
        }
        let others: Vec<usize> = (0..self.given.files.len())
            .filter(|n| Some(*n) != self.given.shown)
            .collect();
        self.ask_subs(&others);
    }

    /// Subtitle files `which` of the entry playing, asked for whole, one after the other.
    fn ask_subs(&mut self, which: &[usize]) {
        let Some(t) = &self.plan.torrent else { return };
        let Some(e) = self.heard.current.and_then(|c| self.entry(c)) else {
            return;
        };
        let files: Vec<(usize, u64)> = which
            .iter()
            .filter_map(|n| match e.subs.get(*n)?.from {
                From::Torrent(i) => Some((i, t.sizes.get(i).copied().unwrap_or(0))),
                From::Disk(_) | From::Remote(_) => None,
            })
            .filter(|(i, _)| !whole(t, *i))
            .collect();
        if files.is_empty() {
            return;
        }
        let (torrents, hash) = (t.torrents.clone(), t.hash.clone());
        self.warming.push(tokio::spawn(async move {
            for (i, size) in files {
                let within = Duration::from_secs(300);
                warm(torrents.clone(), hash.clone(), i, 0, size, within, 2).await;
            }
            true
        }));
    }

    /// The next subtitle file that is all there, for the player: each with its title and
    /// language, the preferred one shown (unless the person chose others meanwhile). One still
    /// coming waits here, never in the player.
    pub(super) fn give_subs(&mut self, now: std::time::Instant) -> Option<String> {
        if !self.loaded {
            return None;
        }
        let at = self.heard.current?;
        let busy =
            |s: &State| matches!(s, State::Given(since, _) if now.duration_since(*since) < ONE);
        if self.given.files.iter().any(busy) {
            return None;
        }
        let (n, tries) = self
            .given
            .files
            .iter()
            .enumerate()
            .filter_map(|(n, s)| match s {
                State::Waits(tries) => Some((n, *tries)),
                _ => None,
            })
            .find(|(n, _)| self.sub_there(at, *n))?;
        let s = self.subs.get(at)?.get(n)?;
        let show = self.given.shown == Some(n) && !self.given.chosen;
        self.given.files[n] = State::Given(now, tries);
        if show {
            self.given.own = Some(now);
        }
        tracing::debug!("player: subtitle file {n} given to it");
        Some(ipc::command_beside(
            &[
                json!("sub-add"),
                json!(s.target),
                json!(if show { "select" } else { "auto" }),
                json!(s.title),
                json!(s.lang),
            ],
            GIVEN + n as u64,
        ))
    }

    fn sub_there(&self, at: usize, n: usize) -> bool {
        let from = self.entry(at).and_then(|e| e.subs.get(n)).map(|s| &s.from);
        match (from, &self.plan.torrent) {
            (Some(From::Torrent(i)), Some(t)) => whole(t, *i),
            (Some(_), _) => true,
            (None, _) => false,
        }
    }

    /// The player's answer about subtitle file `id`: in, or tried again a few times (asked while
    /// its film was still loading).
    pub(super) fn sub_answer(&mut self, id: u64, ok: Result<(), String>) {
        let Some(s) = self.given.files.get_mut((id - GIVEN) as usize) else {
            return;
        };
        let State::Given(_, tries) = *s else { return };
        *s = match ok {
            Ok(()) => State::In,
            Err(e) => {
                tracing::debug!("player: a subtitle file wasn't added: {e}");
                if tries + 1 < TRIES {
                    State::Waits(tries + 1)
                } else {
                    State::Out
                }
            }
        };
    }

    /// D, or Find subtitles... for this download: the app is told which file plays.
    pub(super) fn find_subs(&self) {
        if let Some(e) = self.heard.current.and_then(|c| self.entry(c)) {
            tell(Event::FindSubs {
                item: self.plan.item,
                from: e.from.clone(),
            });
        }
    }

    /// A subtitle file found for `from`: added and shown now, if that file still plays.
    pub(super) fn found_sub(
        &mut self,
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
        // What the person looked for: no file of the torrent's takes its place later.
        self.given.chosen = true;
        self.given.own = Some(std::time::Instant::now());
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
        r.push_str(&ipc::say(said));
        Some(r)
    }
}
