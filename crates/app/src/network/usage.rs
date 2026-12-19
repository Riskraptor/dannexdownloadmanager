//! What DDM downloaded, day by day and site by site, all of it and on metered connections
//! (the data plan's caps count one or the other), with the downloads that wait for the network
//! and those let through anyway: `network.json` in the data folder, written atomically
//! (craft-atomic) on a thread of its own, as the statistics are.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Days kept (three billing months and the days around them).
pub const KEEP_DAYS: i64 = 100;
/// Sites kept by name each day, the busiest; the others are added to [`OTHER`].
pub const KEEP_SITES: usize = 40;
/// The row the quieter sites of a day are folded into.
pub const OTHER: &str = "*";
const DAY: &str = "%Y-%m-%d";
/// How often the file is written while it changes.
const SAVE_EVERY: Duration = Duration::from_secs(30);
/// And while a network's data is counted (`Saved::add_net`): at most this much of it is lost.
const SAVE_COUNTED: Duration = Duration::from_secs(10);

/// One day's traffic.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Day {
    #[serde(default, rename = "b")]
    pub all: u64,
    /// Of it, while the connection was metered.
    #[serde(default, rename = "m", skip_serializing_if = "is_zero")]
    pub metered: u64,
    #[serde(default, rename = "s", skip_serializing_if = "BTreeMap::is_empty")]
    pub sites: BTreeMap<String, u64>,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// Everything `network.json` keeps.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub days: BTreeMap<String, Day>,
    /// Downloads waiting for the network (metered, cheap hours, a cap), by id: started again by
    /// themselves when they may, after a restart too.
    pub waiting: Vec<u64>,
    /// "Download anyway": they never wait.
    pub anyway: Vec<u64>,
    /// Chosen for cheap hours (right-click → Wait for cheap hours).
    pub cheap: Vec<u64>,
    /// The best speed all downloads together kept up (5 s), bytes/s, by day: the line's
    /// measured capacity ("Why is it slow?").
    pub line: BTreeMap<String, u64>,
    /// What each of several internet connections brought (crate::networks), by its id and day.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub nets: crate::networks::Used,
}

pub(crate) fn key(d: NaiveDate) -> String {
    d.format(DAY).to_string()
}

fn parse(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, DAY).ok()
}

impl Saved {
    /// `bytes` came on `day` from `site` (its host without `www.`; "" for a torrent's peers).
    pub fn add(&mut self, day: NaiveDate, site: &str, bytes: u64, metered: bool) {
        if bytes == 0 {
            return;
        }
        let d = self.days.entry(key(day)).or_default();
        d.all = d.all.saturating_add(bytes);
        if metered {
            d.metered = d.metered.saturating_add(bytes);
        }
        match d.sites.get_mut(site) {
            Some(n) => *n = n.saturating_add(bytes),
            None => {
                d.sites.insert(site.to_owned(), bytes);
                if d.sites.len() > KEEP_SITES + 10 {
                    fold(&mut d.sites);
                }
            }
        }
    }

    /// `bytes` came on `day` over network `id`.
    pub fn add_net(&mut self, day: NaiveDate, id: &str, bytes: u64) {
        if bytes > 0 {
            let days = self.nets.entry(id.to_owned()).or_default();
            let n = days.entry(key(day)).or_default();
            *n = n.saturating_add(bytes);
        }
    }

    /// Bytes from `from` to `to`, both counted: all of them, or only the metered ones.
    pub fn between(&self, from: NaiveDate, to: NaiveDate, metered_only: bool) -> u64 {
        if from > to {
            return 0;
        }
        self.days
            .range(key(from)..=key(to))
            .map(|(_, d)| if metered_only { d.metered } else { d.all })
            .sum()
    }

    /// The `n` busiest sites from `from` to `to`, busiest first (the folded row left out).
    pub fn sites(&self, from: NaiveDate, to: NaiveDate, n: usize) -> Vec<(String, u64)> {
        let mut all: BTreeMap<&str, u64> = BTreeMap::new();
        if from <= to {
            for (_, d) in self.days.range(key(from)..=key(to)) {
                for (s, b) in &d.sites {
                    *all.entry(s.as_str()).or_default() += b;
                }
            }
        }
        let mut v: Vec<(String, u64)> = all
            .into_iter()
            .filter(|(s, b)| *s != OTHER && *b > 0)
            .map(|(s, b)| (s.to_owned(), b))
            .collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v.truncate(n);
        v
    }

    /// A day's bytes, oldest first, for the last `n` days to `today` (quiet ones too).
    pub fn last_days(&self, today: NaiveDate, n: usize) -> Vec<(NaiveDate, u64)> {
        (0..n as i64)
            .rev()
            .map(|back| {
                let d = today - chrono::Duration::days(back);
                (d, self.days.get(&key(d)).map_or(0, |x| x.all))
            })
            .collect()
    }

    /// A total speed all downloads kept up on `day`: the day's best is kept.
    pub fn line_seen(&mut self, day: NaiveDate, speed: u64) {
        let best = self.line.entry(key(day)).or_default();
        *best = (*best).max(speed);
    }

    /// The best total speed of the last week (None before one was measured).
    pub fn line_best(&self, today: NaiveDate) -> Option<u64> {
        let from = key(today - chrono::Duration::days(6));
        self.line
            .range(from..=key(today))
            .map(|(_, b)| *b)
            .max()
            .filter(|b| *b > 0)
    }

    /// Days older than [`KEEP_DAYS`] go; each day's quieter sites are folded; the lists keep
    /// only downloads still in the list (`alive`).
    pub fn compact(&mut self, today: NaiveDate, alive: impl Fn(u64) -> bool) {
        let first = key(today - chrono::Duration::days(KEEP_DAYS - 1));
        self.days.retain(|k, _| *k >= first && parse(k).is_some());
        self.line
            .retain(|k, _| *k >= key(today - chrono::Duration::days(13)) && parse(k).is_some());
        for days in self.nets.values_mut() {
            days.retain(|k, _| *k >= first && parse(k).is_some());
        }
        self.nets.retain(|_, days| !days.is_empty());
        for d in self.days.values_mut() {
            if d.sites.len() > KEEP_SITES {
                fold(&mut d.sites);
            }
        }
        self.waiting.retain(|id| alive(*id));
        self.anyway.retain(|id| alive(*id));
        self.cheap.retain(|id| alive(*id));
    }
}

/// The busiest [`KEEP_SITES`] stay by name, the others go into [`OTHER`].
fn fold(sites: &mut BTreeMap<String, u64>) {
    let mut other = sites.remove(OTHER).unwrap_or(0);
    let mut v: Vec<(String, u64)> = std::mem::take(sites).into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if v.len() > KEEP_SITES {
        for (_, b) in v.drain(KEEP_SITES..) {
            other += b;
        }
    }
    *sites = v.into_iter().collect();
    if other > 0 {
        sites.insert(OTHER.to_owned(), other);
    }
}

/// The app's copy of `network.json`: read at start, written on its own thread.
pub struct Store {
    pub saved: Saved,
    path: Option<PathBuf>,
    saver: Option<crate::store::Saver>,
    dirty: bool,
    /// A network's data was counted: written sooner, as a limit hangs on it.
    counted: bool,
    saved_at: Instant,
}

impl Store {
    pub fn load() -> Store {
        let path = mdm_ipc::data_dir().map(|d| d.join("network.json"));
        let saved = path.as_deref().map(load_from).unwrap_or_default();
        Store {
            saved,
            path,
            saver: None,
            dirty: false,
            counted: false,
            saved_at: Instant::now(),
        }
    }

    /// Something changed: written within [`SAVE_EVERY`], or now when `soon` (a list of
    /// downloads changed, which a crash shouldn't lose).
    pub fn changed(&mut self, soon: bool) {
        self.dirty = true;
        if soon {
            self.save();
        }
    }

    /// A network's data was counted.
    pub fn counted(&mut self) {
        self.dirty = true;
        self.counted = true;
    }

    /// Written if it changed and its time has come.
    pub fn tick(&mut self) {
        let every = match self.counted {
            true => SAVE_COUNTED,
            false => SAVE_EVERY,
        };
        if self.dirty && self.saved_at.elapsed() >= every {
            self.save();
        }
    }

    fn save(&mut self) {
        self.dirty = false;
        self.counted = false;
        self.saved_at = Instant::now();
        let Some(p) = self.path.clone() else { return };
        let Ok(json) = serde_json::to_vec(&self.saved) else {
            return;
        };
        self.saver
            .get_or_insert_with(|| crate::store::Saver::writing("network saver", write))
            .queue(p, json);
    }

    /// Written before DDM closes.
    pub fn flush(&mut self) {
        if self.dirty {
            self.save();
        }
        if let Some(s) = &self.saver {
            s.flush();
            if let Some(Err(e)) = s.outcome() {
                tracing::warn!("network usage not saved: {e}");
            }
        }
    }
}

/// `network.json` at `p`: none there is empty; one that doesn't parse is kept aside as
/// `network.json.bad` and counting starts again.
fn load_from(p: &Path) -> Saved {
    let Ok(bytes) = std::fs::read(p) else {
        return Saved::default();
    };
    let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    match serde_json::from_slice::<Saved>(json) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("network.json unreadable ({e}): kept aside, counting again");
            let _ = std::fs::rename(p, p.with_extension("json.bad"));
            Saved::default()
        }
    }
}

/// Written atomically, the user's only (it names the sites downloaded from).
fn write(p: &Path, json: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = p.parent() {
        mdm_ipc::private_dir(dir)?;
    }
    mdm_ipc::private_write(p, json)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn days_and_sites_add_up_metered_apart() {
        let mut s = Saved::default();
        s.add(d(2026, 11, 27), "a.org", 700, false);
        s.add(d(2026, 11, 28), "a.org", 300, true);
        s.add(d(2026, 11, 28), "b.org", 50, true);
        assert_eq!(s.between(d(2026, 11, 1), d(2026, 11, 28), false), 1050);
        assert_eq!(s.between(d(2026, 11, 1), d(2026, 11, 28), true), 350);
        assert_eq!(s.between(d(2026, 11, 28), d(2026, 11, 28), false), 350);
        assert_eq!(s.between(d(2026, 11, 29), d(2026, 11, 1), false), 0);
        let top = s.sites(d(2026, 11, 1), d(2026, 11, 28), 5);
        assert_eq!(top, vec![("a.org".into(), 1000), ("b.org".into(), 50)]);
        let days = s.last_days(d(2026, 11, 28), 3);
        assert_eq!(days.iter().map(|x| x.1).collect::<Vec<_>>(), [0, 700, 350]);
    }

    #[test]
    fn it_stays_small_and_keeps_its_lists_to_live_downloads() {
        let mut s = Saved::default();
        let start = d(2026, 1, 1);
        for n in 0..400 {
            let day = start + chrono::Duration::days(n);
            for k in 0..60 {
                s.add(day, &format!("site{k}.example"), 1000 + k, false);
            }
            s.compact(day, |_| true);
        }
        assert!(s.days.len() <= KEEP_DAYS as usize);
        assert!(s.days.values().all(|d| d.sites.len() <= KEEP_SITES + 1));
        let today = start + chrono::Duration::days(399);
        let day = s.between(today, today, false);
        let sites: u64 = s.days[&key(today)].sites.values().sum();
        assert_eq!(day, sites, "folded sites still add up");
        s.waiting = vec![1, 2, 3];
        s.anyway = vec![2];
        s.compact(today, |id| id != 2);
        assert_eq!(s.waiting, [1, 3]);
        assert!(s.anyway.is_empty());
        assert!(serde_json::to_vec(&s).unwrap().len() < 256 * 1024);
    }

    #[test]
    fn the_line_keeps_a_week_of_bests() {
        let mut s = Saved::default();
        s.line_seen(d(2026, 11, 20), 9_000_000);
        s.line_seen(d(2026, 11, 26), 4_000_000);
        s.line_seen(d(2026, 11, 26), 3_000_000);
        assert_eq!(
            s.line_best(d(2026, 11, 28)),
            Some(4_000_000),
            "older than a week left out"
        );
        assert_eq!(s.line_best(d(2026, 11, 19)), None);
    }

    #[test]
    fn the_file_round_trips_and_a_bad_one_is_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("network.json");
        let mut s = Saved::default();
        s.add(d(2026, 11, 28), "a.org", 42, true);
        s.waiting.push(7);
        write(&p, &serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(load_from(&p), s);
        std::fs::write(&p, b"{ nope").unwrap();
        assert_eq!(load_from(&p), Saved::default());
        assert!(p.with_extension("json.bad").exists());
    }
}
