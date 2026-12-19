//! What DDM tells the player's controls while it waits (how far, how fast, who from), which
//! parts of the film are on the disk, and the pieces asked for ahead of what it reads.

use super::*;

/// How much of a film before the place it was started at is asked for, seconds of it: another
/// sound track or other subtitles make the player read again from a little before what it shows
/// (its index may send it back by one group of pictures, its subtitles by their longest line).
const BEHIND_SECS: f64 = 12.0;
const BEHIND_LEAST: u64 = 1 << 20;
const BEHIND_MOST: u64 = 32 << 20;
/// With this much read ahead, other pieces may be asked for too.
const SAFE_SECS: f64 = 8.0;
/// Nothing came for this long: who it waits for is said.
const NOTHING: Duration = Duration::from_secs(5);

/// How many bytes before its start are asked for, for a film of `size` bytes lasting `len` s.
pub(super) fn behind(size: u64, len: Option<f64>) -> u64 {
    len.filter(|l| *l > 1.0)
        .map_or(BEHIND_LEAST, |l| (size as f64 / l * BEHIND_SECS) as u64)
        .clamp(BEHIND_LEAST, BEHIND_MOST)
}

impl Talk<'_> {
    /// Why the player waits now, as DDM knows it, and since when.
    fn waits_for(&self) -> Option<(Cause, std::time::Instant)> {
        if let Some(since) = self.opening {
            return Some((Cause::Start, since));
        }
        if let Some(since) = self.seeking {
            return Some((Cause::Seek, since));
        }
        self.patience.waits_for().zip(self.dry)
    }

    /// What the controls show about the wait: how far it is, and under it the speed, or who it
    /// waits for, so a torrent nobody sends never looks like a player that hangs. None: it waits
    /// for nothing.
    pub(super) fn wait_note(&self, now: std::time::Instant) -> Option<String> {
        let (cause, since) = self.waits_for()?;
        let Some((t, index)) = self.torrent_file(self.heard.current) else {
            return Some(self.coming_note(cause, since, now));
        };
        let stats = t.torrents.seen(&t.hash)?;
        let rate = stats.down_speed;
        let mut line = if rate > 1.0 {
            crate::model::rate(rate)
        } else {
            String::new()
        };
        let mut part = None;
        if cause == Cause::Start {
            let size = t.sizes.get(index).copied().unwrap_or(0);
            let need = (size.min(HEAD) + (size / 4).min(TAIL)).max(1);
            let have = stats.file_done.get(index).copied().unwrap_or(0).min(need);
            // Started in its middle, what is there says nothing of the place it starts at.
            if self.from_its_start() {
                part = (have > 0).then_some(have as f64 / need as f64);
                if rate > 1.0 && have < need {
                    let secs = ((need - have) as f64 / rate).ceil().max(1.0);
                    line = format!("{line}  ·  {}", crate::model::time(secs));
                }
            }
        }
        if rate <= 1.0 && (cause == Cause::Start || now.duration_since(since) >= NOTHING) {
            line = if stats.peers_live == 0 {
                // i18n: in the Dannex Player under the sign of a wait (a film streamed from a torrent): nobody who shares it is connected yet
                crate::i18n::t("Looking for people who share it").to_owned()
            } else if now.duration_since(since) >= NOTHING {
                // i18n: in the Dannex Player under the sign of a wait (a film streamed from a torrent): people who share it are connected, but none has sent this part of the film yet
                crate::i18n::t("Waiting for someone who has this part").to_owned()
            } else {
                crate::i18n::tn(
                    stats.peers_live as u64,
                    // i18n: in the Dannex Player under the sign of a wait (a film streamed from a torrent): {n} = the people sharing it that it is connected to
                    "Connected to {n} person",
                    "Connected to {n} people",
                )
            };
        }
        Some(ipc::waits(cause.word(), part, &line))
    }

    /// [`Self::wait_note`] for a file that comes without a torrent session.
    fn coming_note(&self, cause: Cause, since: Instant, now: Instant) -> String {
        let Some(c) = self.coming() else {
            return ipc::waits(cause.word(), None, "");
        };
        // What its start needs, when it starts there: what the player reads before a picture.
        let need = c.size.min(HEAD).max(1);
        let have: u64 = c
            .parts
            .iter()
            .map(|(a, b)| need.min(*b).saturating_sub(*a))
            .sum();
        let part = (cause == Cause::Start && self.from_its_start() && 0 < have && have < need)
            .then(|| have as f64 / need as f64);
        let long = now.duration_since(since) >= NOTHING;
        let line = match c.why {
            Some(why) => why,
            None if long && c.in_order => {
                // i18n: in the Dannex Player under the sign of a wait (a video played while it downloads): the server can't send a later part of the file before the earlier ones
                crate::i18n::t("The site sends this file only from its start").to_owned()
            }
            None if c.rate > 1.0 => crate::model::rate(c.rate),
            None if long => {
                // i18n: in the Dannex Player under the sign of a wait (a video played while it downloads): its download runs, but nothing arrives now
                crate::i18n::t("Waiting for the site to send it").to_owned()
            }
            None => String::new(),
        };
        ipc::waits(cause.word(), part, &line)
    }

    fn from_its_start(&self) -> bool {
        self.heard
            .key
            .as_deref()
            .is_none_or(|k| self.mem.start(k).is_none_or(|s| s <= 1.0))
    }

    /// The parts of the film on the disk, when they changed since they were last said.
    pub(super) fn parts_there(&mut self) -> Option<String> {
        self.parts = match self.torrent_file(self.heard.current) {
            Some((t, index)) => {
                let size = t.sizes.get(index).copied()?;
                let offset: u64 = t.sizes.iter().take(index).sum();
                let (_, _, piece) = t.torrents.seen_files(&t.hash)?;
                let pieces = t.torrents.seen_swarm(&t.hash).pieces;
                if pieces.is_empty() {
                    return None;
                }
                parts::there(&pieces, u64::from(piece), offset, size)
            }
            None => {
                let c = self.coming()?;
                parts::of(c.parts, c.size)
            }
        };
        let said = ipc::there(&self.parts);
        (self.parts_said.as_ref() != Some(&said)).then(|| {
            self.parts_said = Some(said.clone());
            said
        })
    }

    /// Enough is read ahead for other pieces to be asked for beside what plays.
    pub(super) fn safe(&self) -> bool {
        self.opening.is_none()
            && self.seeking.is_none()
            && self.patience.waits_for().is_none()
            && (self.heard.ahead.unwrap_or(0.0) >= SAFE_SECS
                || self
                    .torrent_file(self.heard.current)
                    .is_some_and(|(t, i)| whole(t, i)))
    }

    /// The part of the film just before the place it was started at (or the person went to),
    /// once per place, when the player is safe: with it there, another sound track or other
    /// subtitles change at once (measured: 6.1 s without it, 0.6 s with it).
    pub(super) fn warm_behind(&mut self) {
        let Some((t, index)) = self.torrent_file(self.heard.current) else {
            return;
        };
        let Some(from) = self.places.as_ref().and_then(|p| p.of(index)) else {
            return;
        };
        if from == 0 || self.behind == Some((index, from)) || whole(t, index) {
            return;
        }
        let size = t.sizes.get(index).copied().unwrap_or(0);
        let start = from.saturating_sub(behind(size, self.heard.len));
        let task = tokio::spawn(warm(
            t.torrents.clone(),
            t.hash.clone(),
            index,
            start,
            from - start,
            Duration::from_secs(180),
            3,
        ));
        tracing::debug!("player: the part before its place is asked for ({start}..{from})");
        self.behind = Some((index, from));
        self.warming.retain(|w| !w.is_finished());
        self.warming.push(task);
    }

    /// The next entry's file once the one playing is safe (all there, or a minute read ahead):
    /// its first and last pieces asked for now, so it starts at once ([`Tuning::prefetch`]).
    pub(super) fn warm_next(&mut self, warmed: &mut Option<usize>) {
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
            let tasks = warm_file(t, index);
            self.warming.extend(tasks);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_seconds_before_the_place_within_bounds() {
        const MIB: u64 = 1 << 20;
        // 90 minutes in 5,400 MiB: 1 MiB a second.
        assert_eq!(behind(5400 * MIB, Some(5400.0)), 12 * MIB);
        assert_eq!(behind(90 * MIB, Some(5400.0)), MIB);
        assert_eq!(behind(90_000 * MIB, Some(5400.0)), 32 * MIB);
        assert_eq!(behind(5400 * MIB, None), MIB);
    }
}
