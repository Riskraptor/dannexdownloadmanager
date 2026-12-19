//! What stays of a torrent watched without saving (Watch now) once its player closes: its data
//! waits, so the next time goes on from the same second with nothing fetched again. It clears
//! itself away: watched to the end, an hour later; unfinished, after some days, or sooner when
//! what waits takes too much room or its drive runs low (the one left longest ago first). A film
//! that went unfinished isn't lost: it moves to Watch later, and its place is remembered
//! ([`super::memory`]).
//!
//! Only decides ([`going`], [`left`]); `app/watch_cmds.rs` does it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use mdm_torrent::media;
use serde::{Deserialize, Serialize};

use super::Plan;
use super::memory::Memory;
use super::watch::Left;

/// What becomes of it when its player closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum After {
    /// It goes at once.
    Goes,
    /// It stays until it is finished, or the days are over.
    #[default]
    Stays,
    /// It was never temporary: an ordinary download, played while it comes.
    Saved,
}

/// Movies settings' part about it (in `Settings`, flattened: `watch_*`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchSettings {
    #[serde(rename = "watch_after")]
    pub after: After,
    /// How long an unfinished one stays.
    #[serde(rename = "watch_days")]
    pub days: u32,
    /// The room all of them may take together.
    #[serde(rename = "watch_most_gb")]
    pub most_gb: u32,
}

impl Default for WatchSettings {
    fn default() -> Self {
        WatchSettings {
            after: After::default(),
            days: 14,
            most_gb: 20,
        }
    }
}

/// Watched to its end, it still waits this long: its last scene again, or Save after all.
pub const GRACE: i64 = 3600;

/// A drive with less free than this gets room back.
pub const LOW: u64 = 2 << 30;

const DAY: i64 = 24 * 3600;

/// One that waits.
#[derive(Clone, Debug)]
pub struct Waits {
    pub hash: String,
    /// What it takes on the disk.
    pub size: u64,
    /// When its player closed (Unix seconds).
    pub left: i64,
    pub seen: bool,
    /// The folder it is kept beside: those of one folder share a drive.
    pub beside: PathBuf,
    /// It plays, starts, or is being saved: it stays whatever the rest says.
    pub busy: bool,
}

/// Those to clear away `now`. `free`: what each folder's drive has free, where it is known.
pub fn going(
    all: &[Waits],
    s: &WatchSettings,
    now: i64,
    free: &HashMap<PathBuf, u64>,
) -> Vec<String> {
    let mut goes: Vec<bool> = all
        .iter()
        .map(|w| {
            // A clock set back makes none of them old.
            let age = now.saturating_sub(w.left);
            !w.busy
                && (s.after == After::Goes
                    || (w.seen && age >= GRACE)
                    || age >= i64::from(s.days.max(1)) * DAY)
        })
        .collect();
    // For room: what was finished first, then the one left longest ago.
    let mut order: Vec<usize> = (0..all.len()).filter(|i| !all[*i].busy).collect();
    order.sort_by_key(|i| (!all[*i].seen, all[*i].left));
    let stays = |goes: &[bool]| -> u64 {
        (0..all.len())
            .filter(|i| !goes[*i])
            .map(|i| all[i].size)
            .sum()
    };
    let most = u64::from(s.most_gb.max(1)) << 30;
    for i in &order {
        if stays(&goes) <= most {
            break;
        }
        goes[*i] = true;
    }
    for (beside, free) in free {
        let back = |goes: &[bool]| -> u64 {
            (0..all.len())
                .filter(|i| goes[*i] && all[*i].beside == *beside)
                .map(|i| all[i].size)
                .sum()
        };
        for i in order.iter().filter(|i| all[**i].beside == *beside) {
            if free.saturating_add(back(&goes)) >= LOW {
                break;
            }
            goes[*i] = true;
        }
    }
    all.iter()
        .zip(goes)
        .filter(|(_, goes)| *goes)
        .map(|(w, _)| w.hash.clone())
        .collect()
}

/// The files of `plan` that say how far it is, in play order (each one's key and name): a
/// series' episodes, an album's songs; of anything else the one it starts with (a film's extras
/// needn't be seen).
pub fn followed(plan: &Plan) -> Vec<(String, String)> {
    let named = |e: &super::Entry| (e.key.clone(), e.name.clone());
    let episode = |e: &&super::Entry| e.video && media::episode(Path::new(&e.name)).is_some();
    if plan.entries.iter().filter(episode).count() > 1 {
        return plan.entries.iter().filter(episode).map(named).collect();
    }
    if plan.entries.iter().all(|e| !e.video) {
        return plan.entries.iter().map(named).collect();
    }
    plan.entries
        .get(plan.start)
        .map(named)
        .into_iter()
        .collect()
}

/// How it was left, from what the player remembers of its `files` ([`followed`]).
pub fn left(memory: &Memory, files: &[(String, String)]) -> Left {
    if let Some(key) = memory.latest(files.iter().map(|(k, _)| k.as_str())) {
        let name = files.iter().find(|(k, _)| k == key).map(|(_, n)| n.clone());
        return Left {
            seen: false,
            on: name,
            percent: percent(memory, key),
        };
    }
    // Nothing in the middle: the one after the last watched is next; none after it, all is seen.
    match files.iter().rposition(|(k, _)| memory.is_watched(k)) {
        None => Left::default(),
        Some(i) => {
            let next = files.get(i + 1).map(|(_, n)| n.clone());
            Left {
                seen: next.is_none(),
                on: next,
                percent: 0,
            }
        }
    }
}

/// [`left`] for one whose player didn't end as it should (DDM closed or stopped meanwhile): all
/// that is known is which of torrent `hash`'s files were begun.
pub fn left_unheard(memory: &Memory, hash: &str) -> Left {
    let mine = format!("t:{}:", hash.to_ascii_lowercase());
    let keys = memory.places.keys().map(String::as_str);
    match memory.latest(keys.filter(|k| k.starts_with(&mine))) {
        Some(key) => Left {
            seen: false,
            on: Some(String::new()),
            percent: percent(memory, key),
        },
        None => Left::default(),
    }
}

fn percent(memory: &Memory, key: &str) -> u8 {
    memory
        .places
        .get(key)
        .filter(|p| p.len > 0.0)
        .map_or(0, |p| (100.0 * p.pos / p.len).clamp(0.0, 100.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 2_000_000_000;
    const GB: u64 = 1 << 30;

    fn one(hash: &str, gb: u64, days_ago: i64) -> Waits {
        Waits {
            hash: hash.into(),
            size: gb * GB,
            left: NOW - days_ago * DAY,
            seen: false,
            beside: "D:/Torrents".into(),
            busy: false,
        }
    }

    fn gone(all: &[Waits], s: &WatchSettings, free: Option<u64>) -> Vec<String> {
        let free = free.map(|f| (PathBuf::from("D:/Torrents"), f));
        going(all, s, NOW, &free.into_iter().collect())
    }

    #[test]
    fn an_unfinished_film_waits_its_days_and_a_finished_one_an_hour() {
        let s = WatchSettings::default();
        let mut seen = one("seen", 1, 0);
        seen.seen = true;
        assert!(gone(&[one("new", 1, 13), seen.clone()], &s, None).is_empty());
        seen.left = NOW - GRACE;
        assert_eq!(gone(&[one("old", 1, 14), seen], &s, None), ["old", "seen"]);
        // The clock was set back since.
        assert!(gone(&[one("later", 1, -400)], &s, None).is_empty());
    }

    #[test]
    fn what_plays_stays_whatever_the_rest_says() {
        let s = WatchSettings {
            after: After::Goes,
            ..Default::default()
        };
        let mut plays = one("plays", 90, 300);
        plays.busy = true;
        assert_eq!(gone(&[plays, one("other", 1, 0)], &s, Some(0)), ["other"]);
    }

    #[test]
    fn room_is_made_from_the_one_left_longest_ago() {
        let s = WatchSettings::default();
        let all = [one("a", 9, 1), one("b", 9, 3), one("c", 9, 2)];
        assert_eq!(gone(&all, &s, None), ["b"]);
        // A drive nearly full: only as many as it takes.
        let all = [one("a", 1, 1), one("b", 1, 3), one("c", 1, 2)];
        assert_eq!(gone(&all, &s, Some(GB)), ["b"]);
        assert_eq!(gone(&all, &s, Some(0)), ["b", "c"]);
        assert!(gone(&all, &s, Some(LOW)).is_empty());
        // Another drive's room is its own.
        let mut far = one("far", 1, 9);
        far.beside = "E:/Torrents".into();
        assert_eq!(gone(&[far, one("a", 2, 1)], &s, Some(0)), ["a"]);
    }

    #[test]
    fn how_a_series_and_a_film_were_left() {
        let files: Vec<(String, String)> = (1..=3)
            .map(|n| (format!("t:ab:{n}"), format!("Show.S01E0{n}.mkv")))
            .collect();
        let mut m = Memory::default();
        assert_eq!(left(&m, &files), Left::default());
        assert_eq!(left_unheard(&m, "AB"), Left::default());
        m.left("t:ab:2", 600.0, 1200.0, 5);
        let l = left(&m, &files);
        assert_eq!((l.seen, l.percent), (false, 50));
        assert_eq!(l.on.as_deref(), Some("Show.S01E02.mkv"));
        assert_eq!(left_unheard(&m, "AB").percent, 50);
        // The second to its end: the third is next.
        m.finished("t:ab:2", 6);
        let l = left(&m, &files);
        assert_eq!((l.seen, l.percent), (false, 0));
        assert_eq!(l.on.as_deref(), Some("Show.S01E03.mkv"));
        m.finished("t:ab:3", 7);
        assert!(left(&m, &files).seen);
    }
}
