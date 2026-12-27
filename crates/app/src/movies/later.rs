//! Watch later: what the person wants to see, without anything downloaded. A film (by its number
//! at TMDB) or a torrent (its link), with the name it was saved under. Kept in `later.json` in
//! the data folder, read and written beside the window.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use mdm_films::Kind;
use serde::{Deserialize, Serialize};

/// The most it holds (the oldest go first).
const KEPT: usize = 2000;

/// What one is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "of", rename_all = "lowercase")]
pub enum What {
    Film {
        id: u64,
        kind: Kind,
    },
    Torrent {
        /// Its hash, when it is known: the same torrent from two places is one.
        #[serde(default)]
        hash: String,
        link: String,
    },
}

impl What {
    fn same(&self, other: &What) -> bool {
        match (self, other) {
            (What::Torrent { hash: a, link: x }, What::Torrent { hash: b, link: y }) => {
                x == y || (!a.is_empty() && a.eq_ignore_ascii_case(b))
            }
            _ => self == other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(flatten)]
    pub what: What,
    pub title: String,
    #[serde(default)]
    pub year: Option<u16>,
    /// When it was saved (Unix seconds).
    #[serde(default)]
    pub added: i64,
    /// A torrent that is private, or isn't: nobody outside is asked about one. None: it isn't
    /// known, its link says (`films::open_link`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private: Option<bool>,
}

#[derive(Default)]
struct State {
    /// The last saved first.
    list: Vec<Entry>,
    /// Those taken away before the file was read.
    gone: Vec<What>,
    read: bool,
}

#[derive(Default)]
pub struct Later {
    state: Arc<Mutex<State>>,
    /// One writer at a time, each writing the list as it is then.
    writing: Arc<Mutex<()>>,
    rt: Option<tokio::runtime::Handle>,
    folder: Option<PathBuf>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Later {
    /// Reads what was kept, once.
    pub fn start(
        &mut self,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        folder: Option<PathBuf>,
    ) {
        if self.rt.is_some() {
            return;
        }
        self.rt = Some(rt.clone());
        self.folder.clone_from(&folder);
        let (state, ctx) = (self.state.clone(), ctx.clone());
        crate::launch::blocking(rt, move || {
            let kept = folder.map(|d| read(&d)).unwrap_or_default();
            lock(&state).join(kept);
            ctx.request_repaint();
        });
    }

    pub fn len(&self) -> usize {
        lock(&self.state).list.len()
    }

    pub fn list(&self) -> Vec<Entry> {
        lock(&self.state).list.clone()
    }

    pub fn has(&self, what: &What) -> bool {
        lock(&self.state).list.iter().any(|e| e.what.same(what))
    }

    /// Saved, or taken away when it was there. True: it is there now.
    pub fn toggle(&mut self, e: Entry) -> bool {
        if self.has(&e.what) {
            self.remove(&e.what);
            return false;
        }
        self.add(e);
        true
    }

    pub fn add(&mut self, e: Entry) {
        {
            let mut s = lock(&self.state);
            s.gone.retain(|w| !w.same(&e.what));
            s.list.retain(|x| !x.what.same(&e.what));
            s.list.insert(0, e);
            s.list.truncate(KEPT);
        }
        self.save();
    }

    pub fn remove(&mut self, what: &What) {
        {
            let mut s = lock(&self.state);
            s.list.retain(|x| !x.what.same(what));
            if !s.read {
                s.gone.push(what.clone());
            }
        }
        self.save();
    }

    fn save(&self) {
        let (Some(rt), Some(folder)) = (&self.rt, self.folder.clone()) else {
            return;
        };
        let (state, writing) = (self.state.clone(), self.writing.clone());
        crate::launch::blocking(rt, move || {
            let _one = lock(&writing);
            let list = {
                let s = lock(&state);
                // Not before what is there was read: it is written once it is.
                if !s.read {
                    return;
                }
                s.list.clone()
            };
            if let Err(e) = write(&folder, &list) {
                tracing::warn!("movies: Watch later couldn't be saved: {e}");
            }
        });
    }
}

impl State {
    /// What the file had, under what was changed before it was read.
    fn join(&mut self, kept: Vec<Entry>) {
        for e in kept {
            let known = self.list.iter().any(|x| x.what.same(&e.what))
                || self.gone.iter().any(|w| w.same(&e.what));
            if !known {
                self.list.push(e);
            }
        }
        self.gone.clear();
        self.read = true;
    }
}

fn file(folder: &Path) -> PathBuf {
    folder.join("later.json")
}

fn read(folder: &Path) -> Vec<Entry> {
    let at = file(folder);
    let Ok(bytes) = std::fs::read(&at) else {
        return Vec::new();
    };
    match serde_json::from_slice(&bytes) {
        Ok(list) => list,
        Err(e) => {
            // Never written over: the person's list, perhaps from a later DDM.
            tracing::warn!("movies: Watch later couldn't be read, kept beside it: {e}");
            let _ = std::fs::rename(&at, folder.join("later.old.json"));
            Vec::new()
        }
    }
}

fn write(folder: &Path, list: &[Entry]) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let json = serde_json::to_vec_pretty(list).map_err(std::io::Error::other)?;
    craft_atomic::atomic_write(&file(folder), &json)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn film(id: u64) -> Entry {
        Entry {
            what: What::Film {
                id,
                kind: Kind::Film,
            },
            title: format!("Film {id}"),
            year: Some(1920),
            added: 5,
            private: None,
        }
    }

    fn torrent(hash: &str, link: &str) -> Entry {
        Entry {
            what: What::Torrent {
                hash: hash.into(),
                link: link.into(),
            },
            title: "T".into(),
            year: None,
            added: 1,
            private: None,
        }
    }

    #[test]
    fn it_comes_back_as_it_was_and_one_torrent_is_there_once() {
        let dir = tempfile::tempdir().unwrap();
        let list = vec![film(1), torrent("AB", "magnet:?xt=urn:btih:ab")];
        write(dir.path(), &list).unwrap();
        assert_eq!(read(dir.path()), list);
        let mut l = Later::default();
        l.add(torrent("AB", "magnet:?xt=urn:btih:ab"));
        l.add(torrent("ab", "https://example.test/a.torrent"));
        assert_eq!(l.len(), 1);
        assert!(l.toggle(film(1)) && l.len() == 2);
        assert!(!l.toggle(film(1)) && l.len() == 1);
    }

    #[test]
    fn what_changed_before_the_file_was_read_stays_changed() {
        let l = {
            let mut l = Later::default();
            l.add(film(3));
            l.remove(&film(2).what);
            l
        };
        lock(&l.state).join(vec![film(1), film(2), film(3)]);
        let ids: Vec<String> = l.list().into_iter().map(|e| e.title).collect();
        assert_eq!(ids, ["Film 3", "Film 1"]);
    }

    #[test]
    fn a_broken_file_is_kept_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(file(dir.path()), b"{\"not\": \"a list\"}").unwrap();
        assert!(read(dir.path()).is_empty());
        assert!(dir.path().join("later.old.json").exists());
        assert!(read(dir.path()).is_empty());
    }
}
