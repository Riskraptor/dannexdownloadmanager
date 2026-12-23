//! How long the player waits before it plays on once it ran out of data (its `cache-pause-wait`),
//! and which of its waits are the network's: a stop right after the person changed the sound or
//! the subtitles, or went elsewhere in the film, is that change being served (the player reads
//! again what it had read ahead), never a sign of a slow network. Pure: told what happened and
//! when, it answers with the wait to set.

use std::time::{Duration, Instant};

/// The waits after each stall in a row before it plays on, seconds: fewer stops on a network
/// slower than the video ([`super::Tuning::adaptive`]).
const WAITS: [f64; 4] = [2.0, 4.0, 8.0, 15.0];
/// The wait while the person's own change is served: just enough not to stop again at once.
const TRACK_WAIT: f64 = 0.4;
const SEEK_WAIT: f64 = 1.0;
/// Played this long without a stop, the person's change is done with.
const SETTLED: Duration = Duration::from_secs(4);
/// Played this long without a stall, the wait comes down by one.
const CALM: Duration = Duration::from_secs(60);

/// Why the player waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cause {
    /// A file's first pieces, before its first picture.
    Start,
    /// The person went elsewhere in it.
    Seek,
    /// Another sound track.
    Sound,
    /// Other subtitles.
    Subtitles,
    /// Its data ran out while it played.
    Stall,
}

impl Cause {
    /// What the player's controls call it (`controls/wait.lua`).
    pub(super) fn word(self) -> &'static str {
        match self {
            Cause::Start => "start",
            Cause::Seek => "seek",
            Cause::Sound => "audio",
            Cause::Subtitles => "subs",
            Cause::Stall => "stall",
        }
    }

    fn wait(self) -> Option<f64> {
        match self {
            Cause::Sound | Cause::Subtitles => Some(TRACK_WAIT),
            Cause::Seek => Some(SEEK_WAIT),
            Cause::Start | Cause::Stall => None,
        }
    }
}

pub(super) struct Patience {
    /// Stalls in a row (an index into [`WAITS`]).
    level: usize,
    /// The person's change being served: what, and whether the player stopped for it already.
    asked: Option<(Cause, bool)>,
    /// Stopped for data since.
    stopped: Option<(Cause, Instant)>,
    /// Playing without a stop since.
    playing: Option<Instant>,
    /// The wait the player has now.
    told: f64,
}

impl Patience {
    pub(super) fn new() -> Patience {
        Patience {
            level: 0,
            asked: None,
            stopped: None,
            playing: None,
            told: WAITS[0],
        }
    }

    /// Why it waits now, if it does.
    pub(super) fn waits_for(&self) -> Option<Cause> {
        self.stopped.map(|(c, _)| c)
    }

    /// Another file opened: what the one before taught is forgotten. Its first stop is still its
    /// start: a film resumed in its middle has used up all it had read by its first picture, and
    /// that is no slow network (each resumed film waited twice as long for it, 2026-12-23).
    pub(super) fn opened(&mut self) -> Option<f64> {
        self.level = 0;
        self.asked = Some((Cause::Start, false));
        self.stopped = None;
        self.playing = None;
        self.want()
    }

    /// The person changed the sound, the subtitles, or the place. After a new place the player
    /// says when it plays there ([`Patience::plays`]); another track it may take without a stop,
    /// and says nothing then: it plays on from now, or the short wait stayed for the whole film.
    pub(super) fn asked(&mut self, what: Cause, now: Instant) -> Option<f64> {
        self.asked = Some((what, false));
        // Already stopped (for an earlier change, or a stall): now it is this one's.
        if let Some((cause, _)) = self.stopped.as_mut() {
            *cause = what;
            self.asked = Some((what, true));
        }
        let goes_on = what != Cause::Seek && self.stopped.is_none();
        self.playing = goes_on.then_some(now);
        self.want()
    }

    /// It ran out of data: why, and the wait to set.
    pub(super) fn stopped(&mut self, now: Instant) -> (Cause, Option<f64>) {
        self.playing = None;
        let cause = match self.asked.as_mut() {
            // Its first stop after a change is the change's; a second one is the network's.
            Some((what, seen)) if !*seen => {
                *seen = true;
                *what
            }
            _ => {
                self.asked = None;
                self.level = (self.level + 1).min(WAITS.len() - 1);
                Cause::Stall
            }
        };
        self.stopped = Some((cause, now));
        (cause, self.want())
    }

    /// It plays (again): what it had waited for, and how long.
    pub(super) fn plays(&mut self, now: Instant) -> Option<(Cause, Duration)> {
        self.playing.get_or_insert(now);
        self.stopped
            .take()
            .map(|(cause, since)| (cause, now.duration_since(since)))
    }

    /// Each second: the wait to set when it changed.
    pub(super) fn tick(&mut self, now: Instant) -> Option<f64> {
        if let Some(since) = self.playing {
            let calm = now.duration_since(since);
            if calm >= SETTLED {
                self.asked = None;
            }
            if calm >= CALM && self.level > 0 {
                self.level -= 1;
                self.playing = Some(now);
            }
        }
        self.want()
    }

    /// The wait it should have now, when the player has another one.
    fn want(&mut self) -> Option<f64> {
        let want = self
            .asked
            .and_then(|(what, _)| what.wait())
            .unwrap_or(WAITS[self.level]);
        (want != self.told).then(|| {
            self.told = want;
            want
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(start: Instant, secs: u64) -> Instant {
        start + Duration::from_secs(secs)
    }

    /// What the owner met: a network that had stalled made the player wait 15 seconds at each
    /// change of the sound. The change's own wait is short, isn't counted as a stall, and what
    /// the network taught is there again after it.
    #[test]
    fn a_changed_track_is_no_stall() {
        let t = Instant::now();
        let mut p = Patience::new();
        for (n, wait) in [(0, 4.0), (1, 8.0), (2, 15.0)] {
            assert_eq!(p.stopped(after(t, n * 10)), (Cause::Stall, Some(wait)));
            assert_eq!(
                p.plays(after(t, n * 10 + 3)),
                Some((Cause::Stall, Duration::from_secs(3)))
            );
        }
        // No longer than the longest.
        assert_eq!(p.stopped(after(t, 30)), (Cause::Stall, None));
        p.plays(after(t, 31));

        assert_eq!(p.asked(Cause::Sound, after(t, 32)), Some(0.4));
        assert_eq!(p.stopped(after(t, 32)), (Cause::Sound, None));
        assert_eq!(p.waits_for(), Some(Cause::Sound));
        assert_eq!(
            p.plays(after(t, 33)),
            Some((Cause::Sound, Duration::from_secs(1)))
        );
        assert_eq!(p.waits_for(), None);
        assert_eq!(p.tick(after(t, 34)), None);
        assert_eq!(p.tick(after(t, 38)), Some(15.0));
    }

    /// A change the network can't follow: its second stop is the network's, and waits longer.
    #[test]
    fn a_second_stop_after_a_seek_is_the_networks() {
        let t = Instant::now();
        let mut p = Patience::new();
        assert_eq!(p.asked(Cause::Seek, t), Some(1.0));
        assert_eq!(p.stopped(t), (Cause::Seek, None));
        p.plays(after(t, 1));
        assert_eq!(p.stopped(after(t, 2)), (Cause::Stall, Some(4.0)));
        // Another track while it waits: that is what it waits for now.
        assert_eq!(p.asked(Cause::Subtitles, after(t, 2)), Some(0.4));
        assert_eq!(p.waits_for(), Some(Cause::Subtitles));
        assert_eq!(
            p.plays(after(t, 5)),
            Some((Cause::Subtitles, Duration::from_secs(3)))
        );
    }

    /// A minute played without a stall brings the wait down by one, and another file starts as
    /// the first did.
    #[test]
    fn the_wait_comes_down_again() {
        let t = Instant::now();
        let mut p = Patience::new();
        p.stopped(t);
        p.plays(after(t, 1));
        p.stopped(after(t, 2));
        p.plays(after(t, 3));
        assert_eq!(p.tick(after(t, 60)), None);
        assert_eq!(p.tick(after(t, 63)), Some(4.0));
        assert_eq!(p.tick(after(t, 100)), None);
        assert_eq!(p.tick(after(t, 123)), Some(2.0));
        assert_eq!(p.tick(after(t, 300)), None);

        p.stopped(after(t, 301));
        assert_eq!(p.opened(), Some(2.0));
        assert_eq!(p.waits_for(), None);
        // A change with no stop at all is done with soon.
        p.plays(after(t, 310));
        assert_eq!(p.asked(Cause::Seek, after(t, 310)), Some(1.0));
        p.plays(after(t, 311));
        assert_eq!(p.tick(after(t, 316)), Some(2.0));
    }

    /// The stop right after a film's first picture is its start's, with the usual wait; a second
    /// one, or one once it had played a while, is the network's.
    #[test]
    fn the_stop_after_the_first_picture_is_the_starts() {
        let t = Instant::now();
        let mut p = Patience::new();
        assert_eq!(p.opened(), None);
        p.plays(t);
        assert_eq!(p.stopped(after(t, 1)), (Cause::Start, None));
        assert_eq!(p.waits_for(), Some(Cause::Start));
        let waited = Some((Cause::Start, Duration::from_secs(2)));
        assert_eq!(p.plays(after(t, 3)), waited);
        assert_eq!(p.stopped(after(t, 4)), (Cause::Stall, Some(4.0)));

        assert_eq!(p.opened(), Some(2.0));
        p.plays(after(t, 10));
        assert_eq!(p.tick(after(t, 14)), None);
        assert_eq!(p.stopped(after(t, 15)), (Cause::Stall, Some(4.0)));
    }

    /// Another track taken without a stop: the player says nothing more of it, and the wait is as
    /// it was soon after. A stop once that is over is the network's.
    #[test]
    fn a_track_changed_without_a_stop_is_done_with_soon() {
        let t = Instant::now();
        let mut p = Patience::new();
        p.plays(t);
        assert_eq!(p.asked(Cause::Subtitles, after(t, 10)), Some(0.4));
        assert_eq!(p.tick(after(t, 12)), None);
        assert_eq!(p.tick(after(t, 14)), Some(2.0));
        assert_eq!(p.stopped(after(t, 20)), (Cause::Stall, Some(4.0)));
        // A place far off may take long to come: its wait is the person's all that time.
        p.plays(after(t, 21));
        assert_eq!(p.asked(Cause::Seek, after(t, 30)), Some(1.0));
        assert_eq!(p.tick(after(t, 45)), None);
        assert_eq!(p.stopped(after(t, 46)), (Cause::Seek, None));
    }
}
