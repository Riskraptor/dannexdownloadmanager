//! A copy of the download list a day, beside it in `list-copies\`: what Tasks → Import → Earlier
//! copy of the list... brings downloads back from. The copies beside the list itself (`.bak`)
//! hold its last minutes; these, its last days.

use std::time::SystemTime;

use chrono::{Datelike, NaiveDate};
use serde::de::IgnoredAny;

use super::*;

/// The folder beside the list.
const DIR: &str = "list-copies";
/// The newest days kept, and the weeks before them, one copy each.
const DAYS: usize = 7;
const WEEKS: usize = 4;

/// What there is to know of a list without reading its downloads.
#[derive(Deserialize)]
struct Head {
    #[serde(default)]
    items: Vec<IgnoredAny>,
    #[serde(default)]
    settings: HeadSettings,
}

#[derive(Deserialize)]
#[serde(default)]
struct HeadSettings {
    list_copies: bool,
}

impl Default for HeadSettings {
    fn default() -> Self {
        HeadSettings { list_copies: true }
    }
}

fn head(p: &Path) -> Option<Head> {
    let bytes = std::fs::read(p).ok()?;
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).ok()
}

fn name_of(day: NaiveDate) -> String {
    format!("downloads-{}.json", day.format("%Y-%m-%d"))
}

fn day_of(file: &Path) -> Option<NaiveDate> {
    let name = file.file_name()?.to_str()?;
    let day = name.strip_prefix("downloads-")?.strip_suffix(".json")?;
    NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()
}

/// The dated copies beside the list at `p`, the newest first.
fn dated(p: &Path) -> Vec<(NaiveDate, PathBuf)> {
    let mut found: Vec<(NaiveDate, PathBuf)> = p
        .parent()
        .and_then(|d| std::fs::read_dir(d.join(DIR)).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((day_of(&e.path())?, e.path())))
        .collect();
    found.sort_by_key(|(day, _)| std::cmp::Reverse(*day));
    found
}

/// Of the days there are copies of (the newest first), those to keep: the last [`DAYS`], then the
/// newest of each of the [`WEEKS`] weeks before theirs.
fn kept(days: &[NaiveDate]) -> HashSet<NaiveDate> {
    let week_of = |day: &NaiveDate| (day.iso_week().year(), day.iso_week().week());
    let (daily, older) = days.split_at(days.len().min(DAYS));
    let mut keep: HashSet<NaiveDate> = daily.iter().copied().collect();
    // The rest of a week that has its days already is no week of its own: the oldest copy would
    // be three weeks old then, not four.
    let mut last = daily.last().map(week_of);
    for day in older {
        if last == Some(week_of(day)) {
            continue;
        }
        if keep.len() == DAYS + WEEKS {
            break;
        }
        last = Some(week_of(day));
        keep.insert(*day);
    }
    keep
}

/// Before a save: the first of a day keeps the list at `p`, which reads, as that day's copy. Not a
/// list without downloads (a copy is there to bring some back), nor with the tick in the window off.
pub(super) fn keep_today(p: &Path, today: NaiveDate) {
    static LOOKED: Mutex<Option<(PathBuf, NaiveDate)>> = Mutex::new(None);
    {
        let mut looked = LOOKED.lock().unwrap();
        if looked.as_ref().is_some_and(|(l, d)| l == p && *d == today) {
            return;
        }
        *looked = Some((p.to_owned(), today));
    }
    let Some(dir) = p.parent().map(|d| d.join(DIR)) else {
        return;
    };
    let copy = dir.join(name_of(today));
    if copy.exists() || !head(p).is_some_and(|h| h.settings.list_copies && !h.items.is_empty()) {
        return;
    }
    if let Err(e) = mdm_ipc::private_dir(&dir) {
        tracing::warn!("no copy of the list for today: {e}");
        return;
    }
    keep_as(p, &copy);
    let all = dated(p);
    let keep = kept(&all.iter().map(|(day, _)| *day).collect::<Vec<_>>());
    for (day, old) in all {
        if !keep.contains(&day) {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// An earlier copy of the list: where, when its list was saved, and how many downloads it has.
#[derive(Clone, Debug, PartialEq)]
pub struct Earlier {
    pub file: PathBuf,
    pub when: SystemTime,
    pub downloads: usize,
    /// One of the dated ones, which can be deleted.
    pub dated: bool,
}

/// The copies there are of the list, the newest first (beside the window's thread: each is read).
pub fn earlier() -> Vec<Earlier> {
    path().map(|p| earlier_of(&p)).unwrap_or_default()
}

fn earlier_of(p: &Path) -> Vec<Earlier> {
    let beside = [backup_path(p), generation_path(p, 1), generation_path(p, 2)];
    let files = beside
        .into_iter()
        .map(|f| (f, false))
        .chain(dated(p).into_iter().map(|(_, f)| (f, true)));
    let mut found: Vec<Earlier> = Vec::new();
    for (file, dated) in files {
        let Some(when) = std::fs::metadata(&file)
            .and_then(|m| m.modified())
            .ok()
            // The same list under two names is one copy.
            .filter(|w| !found.iter().any(|e| e.when == *w))
        else {
            continue;
        };
        let Some(h) = head(&file).filter(|h| !h.items.is_empty()) else {
            continue;
        };
        found.push(Earlier {
            file,
            when,
            downloads: h.items.len(),
            dated,
        });
    }
    found.sort_by_key(|e| std::cmp::Reverse(e.when));
    found
}

/// The downloads of the copy `file`, stopped (beside the window's thread). None: it can't be read.
pub fn downloads_of(file: &Path) -> Option<Vec<Item>> {
    // Its downloads only: its sign-ins aren't asked of the keychain.
    let mut items = crate::secrets::prepared(|| super::read::parse(file))?.items;
    for i in &mut items {
        if i.status == Status::Downloading {
            i.status = Status::Stopped;
        }
    }
    Some(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn list(p: &Path, downloads: usize, copies: bool) {
        let rows: Vec<String> = (0..downloads).map(|i| format!("{{\"id\":{i}}}")).collect();
        let text = format!(
            "{{\"version\":3,\"settings\":{{\"list_copies\":{copies}}},\"items\":[{}]}}",
            rows.join(",")
        );
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn a_week_of_days_and_a_month_of_weeks_stay() {
        // Whatever day of the week today is.
        for today in 0..7 {
            let first = day("2026-12-19") - chrono::Days::new(today);
            let days: Vec<NaiveDate> = (0..60).map(|n| first - chrono::Days::new(n)).collect();
            let keep = kept(&days);
            assert_eq!(keep.len(), DAYS + WEEKS);
            assert!((0..7).all(|n| keep.contains(&days[n])));
            let oldest = keep.iter().min().unwrap();
            assert!(
                first - *oldest >= chrono::TimeDelta::days(28),
                "{first}: {oldest}"
            );
            assert_eq!(kept(&days[..3]).len(), 3);
        }
    }

    #[test]
    fn one_copy_a_day_and_only_of_a_list_with_downloads() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        list(&p, 0, true);
        keep_today(&p, day("2026-12-01"));
        assert!(earlier_of(&p).is_empty(), "nothing in it to bring back");

        list(&p, 3, true);
        keep_today(&p, day("2026-12-02"));
        // The save puts a new file in the list's place: the copy keeps the old one.
        std::fs::remove_file(&p).unwrap();
        list(&p, 5, true);
        keep_today(&p, day("2026-12-02"));
        let found = earlier_of(&p);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].downloads, found[0].dated), (3, true));

        list(&p, 5, false);
        keep_today(&p, day("2026-12-03"));
        assert_eq!(earlier_of(&p).len(), 1, "the tick is off");
        assert!(
            dir.path()
                .join(DIR)
                .join("downloads-2026-12-02.json")
                .exists()
        );
    }

    #[test]
    fn old_days_make_room() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        for n in 0..40u64 {
            let _ = std::fs::remove_file(&p);
            list(&p, 1, true);
            keep_today(&p, day("2026-10-01") + chrono::Days::new(n));
        }
        let left = dated(&p);
        assert!(left.len() <= DAYS + WEEKS + 1, "{}", left.len());
        assert_eq!(left[0].0, day("2026-10-01") + chrono::Days::new(39));
    }
}
