//! The watched folder (Torrent settings → More): the .torrent files that appear in it are added.
//! It is read beside the window (a network folder can be slow); the files stay where they are,
//! and which ones were taken is kept in the torrents' folder (`watched.json`), so each is added
//! once, also after a restart. Those there when the folder is chosen are taken as old ones.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::state_dir;

/// How often the folder is looked at.
const EVERY: Duration = Duration::from_secs(4);
const FILE: &str = "watched.json";

/// A file's size and when it last changed (seconds).
type Seen = (u64, i64);

/// What is kept between looks, and between runs: the folder, its files taken already.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Taken {
    dir: PathBuf,
    files: HashMap<String, Seen>,
    /// Files seen once: one still being written changes until the next look.
    #[serde(skip)]
    coming: HashMap<String, Seen>,
}

/// A new .torrent file, and what it holds when it is to be added without asking.
pub type Found = (PathBuf, Option<Vec<u8>>);

#[derive(Default)]
pub struct Watched {
    last: Option<Instant>,
    looking: Arc<Mutex<Look>>,
}

#[derive(Default)]
struct Look {
    busy: bool,
    taken: Option<Taken>,
    found: Vec<Found>,
}

impl Watched {
    /// The files found since the last call; looks at `dir` again when it is time. `read`: their
    /// bytes too.
    pub fn poll(&mut self, rt: &tokio::runtime::Handle, dir: &Path, read: bool) -> Vec<Found> {
        let now = Instant::now();
        let mut look = self.looking.lock().unwrap();
        let found = std::mem::take(&mut look.found);
        if !look.busy && self.last.is_none_or(|l| now.duration_since(l) >= EVERY) {
            self.last = Some(now);
            look.busy = true;
            let (slot, dir, taken) = (self.looking.clone(), dir.to_owned(), look.taken.take());
            crate::launch::blocking(rt, move || {
                let state = state_dir().map(|d| d.join(FILE));
                let mut taken = taken.or_else(|| load(state.as_deref()?));
                let found = look_in(&dir, &mut taken, state.as_deref())
                    .into_iter()
                    .filter_map(|f| {
                        let bytes = read.then(|| mdm_torrent::read_file(&f)).transpose();
                        match bytes {
                            Ok(b) => Some((f, b)),
                            Err(e) => {
                                tracing::warn!("watched folder: {}: {e}", f.display());
                                None
                            }
                        }
                    })
                    .collect();
                let mut look = slot.lock().unwrap();
                (look.busy, look.taken, look.found) = (false, taken, found);
            });
        }
        found
    }
}

/// The .torrent files new in `dir`, taken from now on (kept in `state`).
fn look_in(dir: &Path, taken: &mut Option<Taken>, state: Option<&Path>) -> Vec<PathBuf> {
    // A folder that isn't there now (a drive unplugged) keeps what was taken.
    let Ok(list) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let files: HashMap<String, Seen> = list
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let is = name.len() > 8 && name.to_ascii_lowercase().ends_with(".torrent");
            let m = is.then(|| e.metadata().ok()).flatten()?;
            let changed = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64);
            m.is_file().then_some((name, (m.len(), changed)))
        })
        .collect();
    let before = taken.clone();
    let new = match taken {
        Some(t) if t.dir == dir => step(t, files),
        // Just chosen: what is in it already isn't new.
        _ => {
            *taken = Some(Taken {
                dir: dir.to_owned(),
                files,
                coming: HashMap::new(),
            });
            Vec::new()
        }
    };
    if let (Some(state), Some(t)) = (state, taken.as_ref())
        && before
            .as_ref()
            .is_none_or(|b| b.files != t.files || b.dir != t.dir)
    {
        save(state, t);
    }
    new.into_iter().map(|n| dir.join(n)).collect()
}

/// Of the folder's .torrent files now, those new and written in full (the same at two looks).
fn step(t: &mut Taken, files: HashMap<String, Seen>) -> Vec<String> {
    // Gone: should it come back, it is new again.
    t.files.retain(|name, _| files.contains_key(name));
    let was = std::mem::take(&mut t.coming);
    let mut new = Vec::new();
    for (name, seen) in files {
        if t.files.get(&name) == Some(&seen) || seen.0 == 0 {
            continue;
        }
        if was.get(&name) == Some(&seen) {
            t.files.insert(name.clone(), seen);
            new.push(name);
        } else {
            t.coming.insert(name, seen);
        }
    }
    new.sort();
    new
}

fn load(file: &Path) -> Option<Taken> {
    serde_json::from_slice(&std::fs::read(file).ok()?).ok()
}

fn save(file: &Path, t: &Taken) {
    let tmp = file.with_extension("json.tmp");
    let res = file
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&tmp, serde_json::to_vec(t).unwrap_or_default()))
        .and_then(|()| std::fs::rename(&tmp, file));
    if let Err(e) = res {
        tracing::warn!("watched folder: what was taken could not be saved: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_new_torrent_is_taken_once_also_after_a_restart() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, state) = (tmp.path().join("in"), tmp.path().join("data").join(FILE));
        std::fs::create_dir_all(&dir).unwrap();
        let put = |name: &str, what: &str| std::fs::write(dir.join(name), what).unwrap();
        put("old.torrent", "x");
        let mut taken = None;
        let mut look = |taken: &mut Option<Taken>| -> Vec<String> {
            look_in(&dir, taken, Some(&state))
                .iter()
                .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };
        assert!(look(&mut taken).is_empty(), "there when it was chosen");
        put("a.torrent", "half");
        put("B.TORRENT", "whole");
        put("notes.txt", "x");
        put(".torrent", "x");
        assert!(look(&mut taken).is_empty(), "perhaps still being written");
        put("a.torrent", "half and the rest");
        assert_eq!(look(&mut taken), ["B.TORRENT"]);
        assert_eq!(look(&mut taken), ["a.torrent"]);
        assert!(look(&mut taken).is_empty());
        // DDM closed, another file saved meanwhile.
        put("c.torrent", "x");
        let mut taken = load(&state);
        assert!(taken.is_some());
        assert!(look(&mut taken).is_empty());
        assert_eq!(look(&mut taken), ["c.torrent"]);
        // Taken out and put back: new again.
        std::fs::remove_file(dir.join("c.torrent")).unwrap();
        assert!(look(&mut taken).is_empty());
        put("c.torrent", "x");
        look(&mut taken);
        assert_eq!(look(&mut taken), ["c.torrent"]);
    }

    #[test]
    fn a_folder_not_there_for_a_while_keeps_what_was_taken() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, away) = (tmp.path().join("in"), tmp.path().join("away"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.torrent"), "x").unwrap();
        let mut taken = None;
        look_in(&dir, &mut taken, None);
        std::fs::rename(&dir, &away).unwrap();
        assert!(look_in(&dir, &mut taken, None).is_empty());
        std::fs::rename(&away, &dir).unwrap();
        look_in(&dir, &mut taken, None);
        assert!(
            look_in(&dir, &mut taken, None).is_empty(),
            "not all of it again"
        );
    }
}
