//! The app's side of files between the paired phones and this computer: what is coming and how
//! (`crate::receiving`), the questions about very large files (`crate::asks`), what each phone
//! sent (`crate::history`), whether a phone is here or away before something is sent to it, and
//! sending several files or a folder as a folder, each cancellable per phone.

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::{Remote, asks, history, receiving, sent};

/// Seen this lately (seconds), a phone is here even without its app listening.
pub const HERE_FOR: i64 = 45;
/// The most files of one folder sent at once.
pub const FOLDER_MOST: usize = 1000;

/// Whether a paired device is here or away, and since when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presence {
    /// Its app listens now (`/api/events` open): it takes what is sent at once.
    pub listening: bool,
    /// When it was last seen, Unix seconds.
    pub seen: i64,
}

impl Presence {
    /// Here at `now` (Unix seconds): its app listens, or it was seen lately.
    pub fn here(&self, now: i64) -> bool {
        self.listening || now - self.seen < HERE_FOR
    }
}

impl Remote {
    /// Every file coming from the phones (unfinished ones, and those saved this last day),
    /// newest first, and how each is going now.
    pub fn receiving(&self) -> Vec<receiving::UploadView> {
        let list = self.inner.uploads.lock().unwrap().all();
        let t = self.inner.tracker.lock().unwrap();
        let (now, unix) = (Instant::now(), crate::devices::now().max(0) as u64);
        list.iter()
            .rev()
            .map(|u| t.view(u, false, now, unix))
            .collect()
    }

    /// Stop receiving `id` (what came is deleted); the phone hears `404` at its next piece.
    pub fn cancel_upload(&self, id: &str) {
        self.inner.uploads.lock().unwrap().remove(id);
        self.inner.tracker.lock().unwrap().forget(id);
        self.inner.sink.wake();
    }

    /// The files the person is asked about now (a very large one, a nearly full drive).
    pub fn asks(&self) -> Vec<asks::Ask> {
        self.inner.asks.lock().unwrap().pending()
    }

    /// The person answered question `id`: take the file (`ok`) or refuse it. The phone hears it
    /// at once when it listens (`event: upload-answer`), else at its next try.
    pub fn answer(&self, id: &str, ok: bool) {
        let Some(a) = self.inner.asks.lock().unwrap().answer(id, ok) else {
            return;
        };
        let told = mdm_ipc::phone::UploadAnswer {
            name: a.name.clone(),
            size: a.size,
            ok,
        };
        crate::events::send(
            &self.inner,
            Some(&a.device),
            "upload-answer",
            serde_json::to_string(&told).unwrap_or_default(),
        );
        self.inner.sink.wake();
    }

    /// What the phones sent, newest first.
    pub fn history(&self) -> Vec<history::Received> {
        self.inner.history.lock().unwrap().all()
    }

    /// Forget one file a phone sent (it stays on the disk).
    pub fn forget_received(&self, path: &Path, at: u64) {
        self.inner.history.lock().unwrap().forget(path, at);
    }

    /// Whether paired device `device` is here or away (None: not paired).
    pub fn presence(&self, device: &str) -> Option<Presence> {
        let d = self
            .inner
            .devices
            .lock()
            .unwrap()
            .list()
            .into_iter()
            .find(|d| d.id == device)?;
        let listening = self
            .inner
            .listening
            .lock()
            .unwrap()
            .get(device)
            .is_some_and(|n| *n > 0);
        Some(Presence {
            listening,
            seen: d.seen,
        })
    }

    /// Send the files at `paths` to paired device `device`: how many were sent, and why the
    /// others weren't.
    /// The disk is asked about each: never on the window's thread.
    pub fn offer_many_to(&self, paths: &[PathBuf], device: &str) -> (usize, Vec<String>) {
        if !self.devices().iter().any(|d| d.id == device) {
            return (0, vec!["no such device".into()]);
        }
        let mut files = Vec::new();
        let mut why = Vec::new();
        for p in paths {
            if p.is_dir() {
                let inside = looked_folder(p);
                if inside.is_empty() {
                    why.push("the folder has no files".into());
                }
                files.extend(inside);
                continue;
            }
            match sent::Looked::at(p, &file_name(p), None) {
                Ok(f) => files.push(f),
                Err(e) => why.push(e.to_string()),
            }
        }
        (self.offer_looked(files, device), why)
    }

    /// Send the folder at `dir` to paired device `device` as a folder: each of its files (the
    /// first [`FOLDER_MOST`]) with the folder it is in, starting with `dir`'s own name. How many.
    pub fn offer_folder_to(&self, dir: &Path, device: &str) -> Result<usize, String> {
        if !self.devices().iter().any(|d| d.id == device) {
            return Err("no such device".into());
        }
        let files = looked_folder(dir);
        if files.is_empty() {
            return Err("the folder has no files".into());
        }
        Ok(self.offer_looked(files, device))
    }

    /// Offer `files` to paired device `device` at once, which hears of them once: how many.
    fn offer_looked(&self, files: Vec<sent::Looked>, device: &str) -> usize {
        if files.is_empty() {
            return 0;
        }
        let n = self
            .inner
            .sent
            .lock()
            .unwrap()
            .add_many(files, Some(device))
            .len();
        crate::http::tell_outbox(&self.inner, Some(device));
        self.inner.sink.wake();
        n
    }

    /// Stop sending `id` to `device` (Cancel).
    pub fn send_cancel(&self, id: &str, device: &str) {
        self.inner.sent.lock().unwrap().cancel(id, device);
        crate::http::tell_outbox(&self.inner, Some(device));
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The folder at `dir` to send as a folder: each of its files (the first [`FOLDER_MOST`]) with
/// the folder it is in, starting with `dir`'s own name.
fn looked_folder(dir: &Path) -> Vec<sent::Looked> {
    let top = match file_name(dir) {
        n if n.is_empty() => "folder".to_owned(),
        n => n,
    };
    folder_files(dir, FOLDER_MOST)
        .iter()
        .filter_map(|(path, rel)| {
            let folder = if rel.is_empty() {
                top.clone()
            } else {
                format!("{top}/{rel}")
            };
            sent::Looked::at(path, &file_name(path), Some(&folder)).ok()
        })
        .collect()
}

/// The files under `dir` (its folders too, links not followed), at most `most`, each with the
/// folder it is in relative to `dir` (`/`-separated; empty for `dir` itself), in name order.
pub fn folder_files(dir: &Path, most: usize) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let mut todo = vec![(dir.to_owned(), String::new())];
    while let Some((d, rel)) = todo.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        let mut subs = Vec::new();
        for e in entries {
            let Ok(kind) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            if kind.is_dir() {
                let sub = if rel.is_empty() {
                    name
                } else {
                    format!("{rel}/{name}")
                };
                subs.push((e.path(), sub));
            } else if kind.is_file() {
                if out.len() >= most {
                    return out;
                }
                out.push((e.path(), rel.clone()));
            }
        }
        // Depth first, in name order.
        todo.extend(subs.into_iter().rev());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_keeps_its_shape() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().join("Trip");
        std::fs::create_dir_all(top.join("Day 1/Morning")).unwrap();
        std::fs::create_dir_all(top.join("Day 2")).unwrap();
        for f in ["a.jpg", "Day 1/b.jpg", "Day 1/Morning/c.jpg", "Day 2/d.jpg"] {
            std::fs::write(top.join(f), b"x").unwrap();
        }
        let got: Vec<(String, String)> = folder_files(&top, 100)
            .into_iter()
            .map(|(p, rel)| (p.file_name().unwrap().to_string_lossy().into_owned(), rel))
            .collect();
        assert_eq!(
            got,
            [
                ("a.jpg".to_owned(), "".to_owned()),
                ("b.jpg".into(), "Day 1".into()),
                ("c.jpg".into(), "Day 1/Morning".into()),
                ("d.jpg".into(), "Day 2".into()),
            ]
        );
        assert_eq!(folder_files(&top, 2).len(), 2, "at most");
    }

    #[test]
    fn here_or_away() {
        let p = Presence {
            listening: false,
            seen: 1_000,
        };
        assert!(p.here(1_000 + HERE_FOR - 1));
        assert!(!p.here(1_000 + HERE_FOR));
        let l = Presence {
            listening: true,
            seen: 0,
        };
        assert!(l.here(1_000_000), "its app listens");
    }
}
