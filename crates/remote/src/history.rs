//! What each paired phone sent this computer (`remote/received.json`): each file once saved, with
//! where it is, its size and checksum, when, how it came (the local network, directly or through
//! a relay), and the files sent with it. The app's Phones view lists it (Open, Show in folder,
//! Send back); kept until forgotten, the newest [`MOST`].

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The most files remembered (the oldest go first).
pub const MOST: usize = 1000;

/// One file a phone sent.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Received {
    /// The device's id, and its name as paired then.
    pub device: String,
    pub device_name: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    pub size: u64,
    /// Where it was saved.
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// It was checked against the phone's own checksum.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub verified: bool,
    /// When it was saved, Unix seconds.
    pub at: u64,
    /// How it came (`local`, `direct`, `relay`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<String>,
}

#[derive(Default)]
pub struct History {
    file: Option<PathBuf>,
    list: Vec<Received>,
}

impl History {
    /// What `file` keeps (nothing when it can't be read).
    pub fn load(file: Option<PathBuf>) -> History {
        let list = file
            .as_deref()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        History { file, list }
    }

    fn save(&self) {
        if let Some(f) = &self.file
            && let Ok(json) = serde_json::to_vec(&self.list)
        {
            let _ = mdm_ipc::private_write(f, &json);
        }
    }

    pub fn add(&mut self, r: Received) {
        self.list.push(r);
        let over = self.list.len().saturating_sub(MOST);
        self.list.drain(..over);
        self.save();
    }

    /// Everything, newest first.
    pub fn all(&self) -> Vec<Received> {
        self.list.iter().rev().cloned().collect()
    }

    /// Forget the file saved at `path` at `at` (it stays on the disk).
    pub fn forget(&mut self, path: &std::path::Path, at: u64) {
        self.list.retain(|r| !(r.path == path && r.at == at));
        self.save();
    }

    /// Forget everything device `device` sent.
    pub fn forget_device(&mut self, device: &str) {
        self.list.retain(|r| r.device != device);
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_newest_first_and_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("received.json");
        let mut h = History::load(Some(store.clone()));
        for k in 0..(MOST as u64 + 5) {
            h.add(Received {
                device: if k % 2 == 0 { "a" } else { "b" }.into(),
                name: format!("{k}.jpg"),
                path: dir.path().join(format!("{k}.jpg")),
                at: k,
                ..Default::default()
            });
        }
        let back = History::load(Some(store.clone()));
        let all = back.all();
        assert_eq!(all.len(), MOST);
        assert_eq!(all[0].name, format!("{}.jpg", MOST + 4), "newest first");
        assert_eq!(all.last().unwrap().name, "5.jpg", "the oldest went");
        let mut back = back;
        back.forget(&dir.path().join("7.jpg"), 7);
        assert!(back.all().iter().all(|r| r.name != "7.jpg"));
        back.forget_device("a");
        assert!(back.all().iter().all(|r| r.device == "b"));
        assert!(
            History::load(Some(store))
                .all()
                .iter()
                .all(|r| r.device == "b")
        );
    }
}
