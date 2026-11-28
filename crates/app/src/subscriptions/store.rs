//! What subscriptions keep (`subscriptions.json`, written whole and atomically): the
//! subscriptions, how often they are checked, removed ones' archives; and what a check's answer
//! does to a subscription ([`Store::take`]).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::model::{DEFAULT_MINUTES, Entry, Listed, MIN_MINUTES, Opts, Problem, State, Sub};
use super::source::Source;

/// Entries a subscription shows (the newest), besides those it still needs: a download not
/// finished yet, a file it may have to delete ("keep the last N").
const KEEP_ENTRIES: usize = 300;
/// Ids a subscription remembers: far more than any listing shows, so an old entry that comes
/// back is never new.
const KEEP_ARCHIVE: usize = 20_000;
/// Archives of removed subscriptions kept (the same address added again takes its own back).
const KEEP_GRAVES: usize = 50;

/// Everything subscriptions keep (`subscriptions.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub subs: Vec<Sub>,
    /// How often they are checked, minutes.
    #[serde(default = "default_minutes")]
    pub minutes: u32,
    /// A notification when new items arrive.
    #[serde(default = "yes")]
    pub notify: bool,
    #[serde(default)]
    next_id: u64,
    /// Removed subscriptions' archives, by their source's key, newest last.
    #[serde(default)]
    graves: Vec<(String, Vec<String>)>,
}

fn default_minutes() -> u32 {
    DEFAULT_MINUTES
}

fn yes() -> bool {
    true
}

impl Default for Store {
    fn default() -> Self {
        Store {
            subs: Vec::new(),
            minutes: DEFAULT_MINUTES,
            notify: true,
            next_id: 1,
            graves: Vec::new(),
        }
    }
}

/// `subscriptions.json` written as `json`, whole and atomically (a crash leaves the old one or
/// the new one, never half of one).
pub fn write(path: &Path, json: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    mdm_ipc::private_write(path, json)
}

impl Store {
    pub fn path() -> Option<PathBuf> {
        mdm_ipc::data_dir().map(|d| d.join("subscriptions.json"))
    }

    /// The saved one; a missing file is an empty store, a broken one is kept aside as
    /// `subscriptions.json.bad` (never overwritten unread).
    pub fn load(path: &Path) -> Store {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Store::default();
        };
        match serde_json::from_str::<Store>(&text) {
            Ok(mut s) => {
                let top = s.subs.iter().map(|f| f.id).max().unwrap_or(0);
                s.next_id = s.next_id.max(top + 1);
                s.minutes = s.minutes.max(MIN_MINUTES);
                s
            }
            Err(e) => {
                tracing::warn!("subscriptions: {} unreadable: {e}", path.display());
                let _ = std::fs::rename(path, path.with_extension("json.bad"));
                Store::default()
            }
        }
    }

    pub fn encode(&self) -> std::io::Result<Vec<u8>> {
        serde_json::to_vec_pretty(self).map_err(std::io::Error::other)
    }

    pub fn get(&self, id: u64) -> Option<&Sub> {
        self.subs.iter().find(|s| s.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Sub> {
        self.subs.iter_mut().find(|s| s.id == id)
    }

    /// The subscription following `source` already, if one does.
    pub fn following(&self, source: &Source) -> Option<u64> {
        let key = source.key();
        self.subs
            .iter()
            .find(|s| s.source.key() == key)
            .map(|s| s.id)
    }

    /// Follow `source` (given as `address`): a new subscription, its archive the one a removed
    /// subscription of the same source had. One already following it is kept as it is.
    pub fn add(
        &mut self,
        address: &str,
        source: Source,
        name: &str,
        opts: Opts,
        backlog: u32,
        now: i64,
    ) -> u64 {
        if let Some(id) = self.following(&source) {
            return id;
        }
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        let key = source.key();
        let archive = match self.graves.iter().position(|(k, _)| *k == key) {
            Some(i) => self.graves.remove(i).1,
            None => Vec::new(),
        };
        self.subs.push(Sub {
            id,
            name: name.trim().to_owned(),
            title: String::new(),
            address: address.trim().to_owned(),
            source,
            opts,
            paused: false,
            backlog,
            added: now,
            checked: None,
            ok_at: None,
            failures: 0,
            problem: None,
            detail: None,
            validators: Vec::new(),
            entries: Vec::new(),
            archive,
            unseen: 0,
        });
        id
    }

    /// Stop following subscription `id`; its archive is kept a while for its source.
    pub fn remove(&mut self, id: u64) {
        let Some(i) = self.subs.iter().position(|s| s.id == id) else {
            return;
        };
        let sub = self.subs.remove(i);
        if !sub.archive.is_empty() {
            let key = sub.source.key();
            self.graves.retain(|(k, _)| *k != key);
            self.graves.push((key, sub.archive));
            let over = self.graves.len().saturating_sub(KEEP_GRAVES);
            self.graves.drain(..over);
        }
    }

    /// A check of subscription `id` failed at `now`.
    pub fn failed(&mut self, id: u64, problem: Problem, detail: String, now: i64) {
        if let Some(s) = self.get_mut(id) {
            s.checked = Some(now);
            // Waiting for the video tools isn't the site's failure: no longer wait for it.
            if problem != Problem::NoTools {
                s.failures = s.failures.saturating_add(1);
            }
            s.problem = Some(problem);
            s.detail = Some(detail);
        }
    }

    /// A check of subscription `id` listed `listed` (newest first) at `now`: what is new goes
    /// into its entries and archive, and the keys of those to download are returned. A first
    /// check takes the latest `backlog` only; later ones take every new item within the dates.
    /// An item listed before is never new again; a live stream not over waits, unarchived.
    pub fn take(
        &mut self,
        id: u64,
        title: Option<&str>,
        listed: &[Listed],
        now: i64,
    ) -> Vec<String> {
        let Some(sub) = self.get_mut(id) else {
            return Vec::new();
        };
        let first = sub.ok_at.is_none();
        sub.checked = Some(now);
        sub.ok_at = Some(now);
        sub.failures = 0;
        sub.problem = None;
        sub.detail = None;
        if let Some(t) = title.map(str::trim).filter(|t| !t.is_empty()) {
            t.clone_into(&mut sub.title);
        }
        let after = sub.opts.after_secs();
        let archived: HashSet<String> = sub.archive.iter().cloned().collect();
        let mut listed: Vec<&Listed> = listed.iter().collect();
        // Newest first by date when every entry has one (a feed in another order, a channel's
        // approximate dates); otherwise as the check listed them.
        if listed.iter().all(|l| l.date.is_some()) {
            listed.sort_by_key(|l| std::cmp::Reverse(l.date));
        }
        let mut seen_now = HashSet::new();
        let mut new_entries = Vec::new();
        let mut take = Vec::new();
        let mut backlog = 0;
        for l in listed {
            if l.key.is_empty() || !seen_now.insert(l.key.as_str()) {
                continue;
            }
            if archived.contains(&l.key) {
                // Known: its title follows the site's.
                if let Some(e) = sub.entries.iter_mut().find(|e| e.key == l.key)
                    && !l.title.is_empty()
                    && e.title != l.title
                {
                    e.title.clone_from(&l.title);
                }
                continue;
            }
            let waiting = sub.entries.iter().position(|e| e.key == l.key);
            if l.upcoming {
                if waiting.is_none() {
                    new_entries.push(l.entry(now, State::Upcoming));
                }
                continue;
            }
            // Over now: listed anew, from where it waited.
            if let Some(i) = waiting {
                sub.entries.remove(i);
            }
            let within = match (after, l.date) {
                (Some(a), Some(d)) => d >= a,
                _ => true,
            };
            let taken = within && (!first || backlog < sub.backlog);
            if taken && first {
                backlog += 1;
            }
            new_entries.push(l.entry(now, if taken { State::New } else { State::Skipped }));
            if taken {
                take.push(l.key.clone());
            }
        }
        let mut keys: Vec<String> = new_entries
            .iter()
            .filter(|e| e.state != State::Upcoming)
            .map(|e| e.key.clone())
            .collect();
        keys.append(&mut sub.archive);
        keys.truncate(KEEP_ARCHIVE);
        sub.archive = keys;
        new_entries.append(&mut sub.entries);
        sub.entries = new_entries;
        trim_entries(&mut sub.entries);
        sub.unseen = sub.unseen.saturating_add(take.len() as u32);
        take
    }
}

/// The newest `KEEP_ENTRIES` entries, and older ones still needed: a download not finished, a
/// file "keep the last N" may delete.
fn trim_entries(entries: &mut Vec<Entry>) {
    if entries.len() <= KEEP_ENTRIES {
        return;
    }
    let mut k = 0;
    entries.retain(|e| {
        k += 1;
        k <= KEEP_ENTRIES
            || matches!(e.state, State::New | State::Queued | State::Upcoming)
            || (e.state == State::Done && e.file.is_some())
    });
}

#[cfg(test)]
mod tests {
    use super::super::model::after_ok;
    use super::*;

    pub(crate) fn listed(key: &str, date: Option<i64>) -> Listed {
        Listed {
            key: key.into(),
            title: format!("Title {key}"),
            url: format!("https://v.example/{key}"),
            date,
            ..Default::default()
        }
    }

    fn feed() -> Source {
        Source::Feed {
            url: "https://feeds.example/show.xml".into(),
        }
    }

    #[test]
    fn a_first_check_takes_only_the_backlog_asked_for() {
        let mut s = Store::default();
        let id = s.add("x", feed(), "", Opts::default(), 0, 10);
        let l = [
            listed("3", Some(300)),
            listed("2", Some(200)),
            listed("1", Some(100)),
        ];
        assert!(
            s.take(id, Some("Show"), &l, 1000).is_empty(),
            "new items only"
        );
        let sub = s.get(id).unwrap();
        assert_eq!(sub.title, "Show");
        assert_eq!(sub.archive, ["3", "2", "1"]);
        assert!(sub.entries.iter().all(|e| e.state == State::Skipped));
        // Then only what is new.
        let l = [listed("4", Some(400)), listed("3", Some(300))];
        assert_eq!(s.take(id, None, &l, 2000), ["4"]);
        assert_eq!(
            s.take(id, None, &l, 3000),
            Vec::<String>::new(),
            "never twice"
        );
        assert_eq!(s.get(id).unwrap().unseen, 1);
        // The latest two of a new subscription, newest first whatever the listing's order.
        let other = Source::Feed {
            url: "https://feeds.example/other.xml".into(),
        };
        let id2 = s.add("y", other, "", Opts::default(), 2, 10);
        let l = [
            listed("a", Some(1)),
            listed("c", Some(3)),
            listed("b", Some(2)),
        ];
        assert_eq!(s.take(id2, None, &l, 1000), ["c", "b"]);
    }

    #[test]
    fn dates_live_streams_and_titles() {
        let mut s = Store::default();
        let opts = Opts {
            after: Some("2026-11-01".into()),
            ..Opts::default()
        };
        let id = s.add("x", feed(), "", opts, 10, 0);
        let nov = Opts {
            after: Some("2026-11-01".into()),
            ..Opts::default()
        }
        .after_secs()
        .unwrap();
        let mut live = listed("live", None);
        live.upcoming = true;
        let l = [
            listed("new", Some(nov + 60)),
            listed("old", Some(nov - 60)),
            listed("undated", None),
            live.clone(),
        ];
        // Dates aren't all known: as listed. Before the day: skipped, archived.
        assert_eq!(s.take(id, None, &l, 1), ["new", "undated"]);
        let sub = s.get(id).unwrap();
        assert_eq!(sub.entry("old").unwrap().state, State::Skipped);
        assert_eq!(sub.entry("live").unwrap().state, State::Upcoming);
        assert!(
            !sub.archive.contains(&"live".to_owned()),
            "waits, unarchived"
        );
        // Still live: still waiting, not listed twice.
        assert!(s.take(id, None, &[live.clone()], 2).is_empty());
        assert_eq!(s.get(id).unwrap().entries.len(), 4);
        // Over: taken, in its place.
        live.upcoming = false;
        live.title = "Renamed".into();
        assert_eq!(s.take(id, None, &[live], 3), ["live"]);
        let sub = s.get(id).unwrap();
        assert_eq!(sub.entries.len(), 4);
        assert_eq!(sub.entries[0].state, State::New);
        // A known item's new title is followed.
        let mut renamed = listed("new", Some(nov + 60));
        renamed.title = "A better title".into();
        assert!(s.take(id, None, &[renamed], 4).is_empty());
        assert_eq!(
            s.get(id).unwrap().entry("new").unwrap().title,
            "A better title"
        );
        assert!(after_ok("") && after_ok("2026-02-28") && !after_ok("2026-02-30"));
    }

    #[test]
    fn the_archive_outlives_a_removal_and_a_rename() {
        let mut s = Store::default();
        let id = s.add("x", feed(), "Mine", Opts::default(), 0, 0);
        s.take(id, None, &[listed("1", Some(1))], 1);
        assert_eq!(
            s.add("x again", feed(), "", Opts::default(), 0, 0),
            id,
            "once"
        );
        s.get_mut(id).unwrap().name = "Renamed".into();
        assert_eq!(
            s.take(id, None, &[listed("1", Some(1))], 2),
            Vec::<String>::new()
        );
        s.remove(id);
        assert!(s.subs.is_empty());
        let again = s.add("x", feed(), "", Opts::default(), 5, 0);
        assert_ne!(again, id);
        assert_eq!(s.get(again).unwrap().archive, ["1"]);
        let l = [listed("2", Some(2)), listed("1", Some(1))];
        assert_eq!(s.take(again, None, &l, 3), ["2"], "the old one never again");
    }

    #[test]
    fn saved_and_read_back_atomically() {
        let mut s = Store::default();
        let id = s.add("x", feed(), "", Opts::default(), 1, 0);
        s.take(id, Some("T"), &[listed("1", Some(1))], 5);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("subscriptions.json");
        write(&path, &s.encode().unwrap()).unwrap();
        assert_eq!(Store::load(&path), s);
        std::fs::write(&path, "{broken").unwrap();
        assert_eq!(Store::load(&path), Store::default());
        assert!(path.with_extension("json.bad").exists(), "kept aside");
        // An entry of an older or newer DDM with fields it doesn't know reads.
        let text = r#"{"subs":[{"id":4,"name":"n","address":"a","source":{"kind":"feed","url":"https://feeds.example/show.xml"},"later":1}],"minutes":1}"#;
        std::fs::write(&path, text).unwrap();
        let back = Store::load(&path);
        assert_eq!(back.minutes, MIN_MINUTES);
        assert_eq!(back.subs[0].id, 4);
        let mut back = back;
        assert_eq!(
            back.add("b", feed(), "", Opts::default(), 0, 0),
            4,
            "same source"
        );
    }

    #[test]
    fn keep_the_last_n_deletes_only_its_own_older_files() {
        let mut sub = Store::default();
        let id = sub.add("x", feed(), "", Opts::default(), 0, 0);
        let sub = sub.get_mut(id).unwrap();
        for (k, date, file) in [
            ("a", 100, true),
            ("b", 400, true),
            ("c", 300, false),
            ("d", 200, true),
            ("e", 500, true),
        ] {
            sub.entries.push(Entry {
                key: k.into(),
                date: Some(date),
                state: State::Done,
                file: file.then(|| PathBuf::from(format!("{k}.mp3"))),
                ..Default::default()
            });
        }
        assert!(sub.to_delete().is_empty(), "keep all");
        sub.opts.keep = 2;
        assert_eq!(sub.to_delete(), ["d", "a"]);
        // A download not finished, or a file DDM didn't note, is never counted or deleted.
        sub.entries[0].state = State::Queued;
        assert_eq!(sub.to_delete(), ["d"]);
    }
}
