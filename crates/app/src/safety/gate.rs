//! The files that get a word before they open (risk.rs's warnings), by path: every way DDM opens
//! a downloaded file (the list's Open, Download complete's, File Properties', a torrent's file
//! list) goes through `dialogs::open_file`, which asks [`hold`] first. A held file is handed to
//! the main window, which shows the warning (warn.rs); "Open anyway" opens it and isn't asked
//! again for that download.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::risk::Warning;

/// A download's files that warn, and their warnings.
type Files = Vec<(PathBuf, Warning)>;

/// download id → its files that warn.
static FLAGGED: Mutex<Option<HashMap<u64, Files>>> = Mutex::new(None);
/// Files held at Open, for the main window to ask about.
static HELD: Mutex<Vec<Held>> = Mutex::new(Vec::new());

/// A file held at Open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub id: u64,
    pub path: PathBuf,
    pub warning: Warning,
}

/// Download `id`'s files that warn (none: it opens freely).
pub fn set(id: u64, files: Vec<(PathBuf, Warning)>) {
    let mut f = FLAGGED.lock().unwrap();
    let map = f.get_or_insert_with(HashMap::new);
    if files.is_empty() {
        map.remove(&id);
    } else {
        map.insert(id, files);
    }
}

/// The downloads with files that warn, and where those are (to follow a move).
pub fn flagged() -> Vec<(u64, Vec<PathBuf>)> {
    FLAGGED
        .lock()
        .unwrap()
        .as_ref()
        .map(|m| {
            m.iter()
                .map(|(id, f)| (*id, f.iter().map(|(p, _)| p.clone()).collect()))
                .collect()
        })
        .unwrap_or_default()
}

fn same(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
            || a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// Opening `path`: held (true) when it warns; the main window then asks.
pub fn hold(path: &Path) -> bool {
    let found = FLAGGED.lock().unwrap().as_ref().and_then(|m| {
        m.iter().find_map(|(id, files)| {
            files
                .iter()
                .find(|(p, _)| same(p, path))
                .map(|(p, w)| Held {
                    id: *id,
                    path: p.clone(),
                    warning: w.clone(),
                })
        })
    });
    let Some(held) = found else {
        return false;
    };
    tracing::info!("safety: open held for a warning (download {})", held.id);
    let mut h = HELD.lock().unwrap();
    if !h.contains(&held) {
        h.push(held);
    }
    true
}

/// The files held since the last call.
pub fn take_held() -> Vec<Held> {
    std::mem::take(&mut *HELD.lock().unwrap())
}
