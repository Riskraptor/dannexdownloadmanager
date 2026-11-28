//! What happens after a download, as the person chose it: for each category (Convert and send →
//! Automatically...), for one download (its right-click menu before it finished, which wins),
//! and how (keep the original, move or copy to cloud folders, the graphics card). Kept in the
//! settings (`Settings::after`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use mdm_tools::convert::Target;
use serde::{Deserialize, Serialize};

use super::cloud::Service;

/// Where a file is sent.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "to", rename_all = "lowercase")]
pub enum Dest {
    /// The paired devices' page (the remote control), which saves it.
    Phone,
    /// A cloud service's synced folder, as found when it is sent (`cloud::find`).
    Cloud { service: Service },
    /// A folder chosen.
    Folder { path: PathBuf },
}

/// What happens after a download: converted, then (the converted file) sent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Then {
    pub convert: Option<Target>,
    pub send: Option<Dest>,
}

impl Then {
    pub fn is_empty(&self) -> bool {
        self.convert.is_none() && self.send.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// By category key (`Category::key`).
    pub categories: BTreeMap<String, Then>,
    /// By download id, chosen before it finished: wins over its category's, forgotten once
    /// done.
    pub downloads: BTreeMap<u64, Then>,
    /// The original kept beside the converted file. Off: it goes to the Recycle Bin (the
    /// Trash) and the download in the list is the new file.
    pub keep_original: bool,
    /// A cloud folder gets the file itself (moved; the download follows it). Off: a copy.
    pub cloud_move: bool,
    /// Video is encoded on the graphics card when it can be.
    pub hardware: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            categories: BTreeMap::new(),
            downloads: BTreeMap::new(),
            keep_original: true,
            cloud_move: false,
            hardware: true,
        }
    }
}

impl Rules {
    /// What happens after download `id` of category `category` (its own choice first).
    pub fn then_for(&self, id: u64, category: &str) -> Then {
        let own = self.downloads.get(&id).cloned().unwrap_or_default();
        let cat = self.categories.get(category).cloned().unwrap_or_default();
        Then {
            convert: own.convert.or(cat.convert),
            send: own.send.or(cat.send),
        }
    }

    /// Choose (or, chosen already, take back) converting download `id` to `t` once it ends.
    pub fn toggle_convert(&mut self, id: u64, t: Target) {
        let then = self.downloads.entry(id).or_default();
        then.convert = (then.convert != Some(t)).then_some(t);
        self.tidy(id);
    }

    /// Choose (or take back) sending download `id` to `dest` once it ends.
    pub fn toggle_send(&mut self, id: u64, dest: Dest) {
        let then = self.downloads.entry(id).or_default();
        then.send = (then.send.as_ref() != Some(&dest)).then_some(dest);
        self.tidy(id);
    }

    fn tidy(&mut self, id: u64) {
        if self.downloads.get(&id).is_some_and(Then::is_empty) {
            self.downloads.remove(&id);
        }
    }

    /// Download `id` is done with (finished and handed over, or removed): whether it had a
    /// choice of its own.
    pub fn forget(&mut self, id: u64) -> bool {
        self.downloads.remove(&id).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_s_own_choice_wins() {
        let mut r = Rules::default();
        r.categories.insert(
            "video".into(),
            Then {
                convert: Some(Target::Phone),
                send: Some(Dest::Cloud {
                    service: Service::OneDrive,
                }),
            },
        );
        assert_eq!(r.then_for(1, "video").convert, Some(Target::Phone));
        assert!(r.then_for(1, "music").is_empty());
        r.toggle_convert(1, Target::Mp3(320));
        assert_eq!(r.then_for(1, "video").convert, Some(Target::Mp3(320)));
        assert_eq!(
            r.then_for(1, "video").send,
            Some(Dest::Cloud {
                service: Service::OneDrive
            }),
            "the category's send stays"
        );
        // Chosen again: taken back.
        r.toggle_convert(1, Target::Mp3(320));
        assert!(r.downloads.is_empty());
        r.toggle_send(2, Dest::Phone);
        assert_eq!(r.then_for(2, "x").send, Some(Dest::Phone));
        r.forget(2);
        assert!(r.then_for(2, "x").is_empty());
    }

    #[test]
    fn kept_in_the_settings() {
        let mut r = Rules::default();
        r.toggle_send(
            7,
            Dest::Folder {
                path: "D:/Share".into(),
            },
        );
        r.categories.insert(
            "music".into(),
            Then {
                convert: Some(Target::Mp3(192)),
                send: Some(Dest::Phone),
            },
        );
        let json = serde_json::to_string(&r).unwrap();
        assert!(json.contains("\"mp3-192\"") && json.contains("\"to\":\"phone\""));
        assert_eq!(serde_json::from_str::<Rules>(&json).unwrap(), r);
        // Settings from before: everything as it was.
        let old: Rules = serde_json::from_str("{}").unwrap();
        assert!(old.keep_original && old.hardware && !old.cloud_move);
    }
}
