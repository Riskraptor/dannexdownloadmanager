//! Searches kept for a while, so the same video asked again (the window opened twice, the key
//! pressed again, another language and back) asks no provider: in memory, and in a folder of the
//! data folder between runs. A search that found something is kept 12 hours, one that found
//! nothing an hour (subtitles for a new episode come within hours).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::{Candidate, Provider, Query};

const FOUND_FOR: Duration = Duration::from_secs(12 * 3600);
const NOTHING_FOR: Duration = Duration::from_secs(3600);
/// The most searches kept on the disk (the oldest go).
const KEPT: usize = 300;

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    /// When it was kept (seconds since 1970).
    at: u64,
    found: Vec<Candidate>,
}

static MEMORY: LazyLock<Mutex<HashMap<String, Entry>>> = LazyLock::new(Default::default);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn fresh(e: &Entry) -> bool {
    let age = Duration::from_secs(now().saturating_sub(e.at));
    age < if e.found.is_empty() {
        NOTHING_FOR
    } else {
        FOUND_FOR
    }
}

/// What a search by `p` (at `base`) for `q` is kept by: everything that changes its answer.
pub(super) fn key(p: Provider, base: &str, q: &Query) -> String {
    let n = &q.name;
    let raw = format!(
        "{:?}|{base}|{}|{:?}|{:?}|{:?}|{}|{}",
        p,
        n.title.to_lowercase(),
        n.year,
        n.episode,
        q.hash,
        q.size.unwrap_or(0),
        q.langs.join(",")
    );
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in raw.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn file(dir: &Path, key: &str) -> PathBuf {
    dir.join(format!("{key}.json"))
}

/// A search kept and still fresh.
pub(super) fn get(dir: Option<&Path>, key: &str) -> Option<Vec<Candidate>> {
    if let Some(e) = MEMORY.lock().ok()?.get(key).filter(|e| fresh(e)) {
        return Some(e.found.clone());
    }
    let dir = dir?;
    let e: Entry = serde_json::from_slice(&std::fs::read(file(dir, key)).ok()?).ok()?;
    if !fresh(&e) {
        let _ = std::fs::remove_file(file(dir, key));
        return None;
    }
    let found = e.found.clone();
    if let Ok(mut m) = MEMORY.lock() {
        m.insert(key.to_owned(), e);
    }
    Some(found)
}

/// Keep a search's answer.
pub(super) fn put(dir: Option<&Path>, key: &str, found: &[Candidate]) {
    let e = Entry {
        at: now(),
        found: found.to_vec(),
    };
    if let Some(dir) = dir
        && std::fs::create_dir_all(dir).is_ok()
        && let Ok(json) = serde_json::to_vec(&e)
    {
        let _ = craft_atomic::atomic_write(&file(dir, key), &json);
        prune(dir);
    }
    if let Ok(mut m) = MEMORY.lock() {
        m.insert(key.to_owned(), e);
    }
}

/// The oldest files go past [`KEPT`].
fn prune(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(SystemTime, PathBuf)> = rd
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    if files.len() <= KEPT {
        return;
    }
    files.sort();
    for (_, p) in files.iter().take(files.len() - KEPT) {
        let _ = std::fs::remove_file(p);
    }
}

/// Forget what is kept in memory (tests).
#[cfg(test)]
pub(super) fn clear_memory() {
    if let Ok(mut m) = MEMORY.lock() {
        m.clear();
    }
}
