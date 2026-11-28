//! What the Dannex Player remembers between plays, in DDM's data folder (`player/`): where each
//! file was left (a torrent's file by its hash and index, so a torrent that finished and plays
//! from the disk goes on from the same place; any other file by its path), and the volume. And
//! the player's own settings folder (`player/config`): mpv reads only it, never the person's own
//! mpv settings, and DDM writes its keys there.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// `<data>/player`.
pub fn folder() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("player"))
}

/// How many files' places are kept (the oldest go first).
const KEPT: usize = 500;

/// A file played less than this from its start, or this close to its end, isn't remembered: it
/// starts from the beginning next time.
const EDGE: f64 = 15.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// Seconds into it.
    pub pos: f64,
    /// Its length, seconds (0: unknown).
    #[serde(default)]
    pub len: f64,
    /// When it was left (unix seconds), to forget the oldest first.
    #[serde(default)]
    pub at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    #[serde(default)]
    pub places: BTreeMap<String, Place>,
    /// The volume it was left at (0–130).
    #[serde(default)]
    pub volume: Option<f64>,
}

/// The key of file `index` of torrent `hash`.
pub fn torrent_key(hash: &str, index: usize) -> String {
    format!("t:{}:{index}", hash.to_ascii_lowercase())
}

/// The key of a file on the disk that isn't a torrent's.
pub fn file_key(path: &Path) -> String {
    format!("f:{}", path.display())
}

impl Memory {
    fn path(dir: &Path) -> PathBuf {
        dir.join("memory.json")
    }

    /// As last saved in `dir` (nothing: nothing remembered).
    pub fn load(dir: &Path) -> Memory {
        std::fs::read(Self::path(dir))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Written to `dir` whole (a temporary file renamed over the last).
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        craft_atomic::atomic_write(&Self::path(dir), &json)
    }

    /// What one player changed (`before` as it started, `self` as it ends) written over what is
    /// in `dir` now: two players at once each keep their own places, not the last one's copy.
    pub fn save_changes(&self, before: &Memory, dir: &Path) -> std::io::Result<()> {
        let mut now = Memory::load(dir);
        for (k, p) in &self.places {
            if before.places.get(k) != Some(p) {
                now.places.insert(k.clone(), p.clone());
            }
        }
        for k in before.places.keys() {
            if !self.places.contains_key(k) {
                now.places.remove(k);
            }
        }
        if self.volume != before.volume {
            now.volume = self.volume;
        }
        now.save(dir)
    }

    /// Where `key` starts: its place when it was left in the middle.
    pub fn start(&self, key: &str) -> Option<f64> {
        self.places.get(key).map(|p| p.pos).filter(|p| *p > 0.0)
    }

    /// `key` was left at `pos` of `len` seconds: kept when in the middle, forgotten near its
    /// start or end (it starts from the beginning next time).
    pub fn left(&mut self, key: &str, pos: f64, len: f64, now: i64) {
        let middle = pos >= EDGE && (len <= 0.0 || pos <= len - EDGE);
        if middle {
            self.places
                .insert(key.to_owned(), Place { pos, len, at: now });
        } else {
            self.places.remove(key);
        }
        if self.places.len() > KEPT {
            let mut by_age: Vec<(i64, String)> =
                self.places.iter().map(|(k, p)| (p.at, k.clone())).collect();
            by_age.sort();
            for (_, k) in by_age.into_iter().take(self.places.len() - KEPT) {
                self.places.remove(&k);
            }
        }
    }

    /// `key` played to its end: it starts from the beginning next time.
    pub fn finished(&mut self, key: &str) {
        self.places.remove(key);
    }

    /// Of `keys`, the one left most recently in the middle (where a torrent's Play goes on).
    pub fn latest<'a>(&self, keys: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
        keys.into_iter()
            .filter_map(|k| self.places.get(k).map(|p| (p.at, k)))
            .max_by_key(|(at, _)| *at)
            .map(|(_, k)| k)
    }
}

/// The player's own keys, in its settings folder (mpv's input.conf syntax), over mpv's defaults:
/// the wheel and the arrows up and down change the volume (as most players do), N and P go to the
/// next and the previous file, K keeps a torrent watched without saving and D finds subtitles
/// (MPC-HC's key; DDM hears both).
const INPUT_CONF: &str = "\
# Dannex Player's keys (written by Dannex Download Manager; changes are replaced).
WHEEL_UP add volume 5
WHEEL_DOWN add volume -5
UP add volume 5
DOWN add volume -5
n playlist-next
N playlist-prev
PGDWN playlist-next
PGUP playlist-prev
k script-message ddm-keep
K script-message ddm-keep
d script-message ddm-find-subs
D script-message ddm-find-subs
MBTN_LEFT_DBL cycle fullscreen
ESC set fullscreen no
";

/// The player's right-click menu (mpv 0.42 reads `menu.conf`, as DDM installs it; an older one goes on
/// without): the few commands people look for, in the interface's language, Find subtitles
/// among them. Fields are separated by tabs; `&` marks a letter key, so a label's own is doubled.
fn menu_conf() -> String {
    let label = |s: &str| s.replace('&', "&&").replace(['\t', '\n'], " ");
    let rows = [
        (
            // i18n: the Dannex Player's right-click menu: plays the paused video
            label(crate::i18n::t("Play")),
            "cycle pause\t\thidden=not pause and not idle_active",
        ),
        (
            // i18n: the Dannex Player's right-click menu: pauses the video playing
            label(crate::i18n::t("Pause")),
            "cycle pause\t\thidden=idle_active or pause",
        ),
        (String::new(), ""),
        (
            // i18n: the Dannex Player's right-click menu: the submenu of the video's subtitle tracks
            label(crate::i18n::t("Subtitles")),
            "$sub-tracks",
        ),
        (
            // i18n: the Dannex Player's right-click menu: finds subtitles for the video on subtitle sites and shows them (the D key)
            label(crate::i18n::t("Find subtitles...")),
            "script-message ddm-find-subs",
        ),
        (
            // i18n: the Dannex Player's right-click menu: the submenu of the video's sound tracks
            label(crate::i18n::t("Audio")),
            "$audio-tracks",
        ),
        (
            // i18n: the Dannex Player's right-click menu: the submenu of the video's chapters
            label(crate::i18n::t("Chapters")),
            "$chapters",
        ),
        (
            // i18n: the Dannex Player's right-click menu: the submenu of the files it plays (a series' episodes, an album's tracks)
            label(crate::i18n::t("Playlist")),
            "$playlist",
        ),
        (String::new(), ""),
        (
            // i18n: the Dannex Player's right-click menu: the video fills the screen (ticked while it does)
            label(crate::i18n::t("Full screen")),
            "cycle fullscreen\t\tchecked=fullscreen",
        ),
    ];
    // No comment line: the format has none (a line is an item, an empty one a separator).
    let mut s = String::new();
    for (text, what) in rows {
        if !text.is_empty() {
            s.push_str(&text);
            s.push('\t');
            s.push_str(what);
        }
        s.push('\n');
    }
    s
}

/// The player's settings folder under `dir`, written as DDM wants it (each play: an older DDM's,
/// or a hand-edited one, is put right; the menu in the interface's language).
pub fn config_dir(dir: &Path) -> std::io::Result<PathBuf> {
    let config = dir.join("config");
    std::fs::create_dir_all(&config)?;
    let input = config.join("input.conf");
    if std::fs::read_to_string(&input).ok().as_deref() != Some(INPUT_CONF) {
        craft_atomic::atomic_write(&input, INPUT_CONF.as_bytes())?;
    }
    let menu = config.join("menu.conf");
    let want = menu_conf();
    if std::fs::read_to_string(&menu).ok().as_deref() != Some(want.as_str()) {
        craft_atomic::atomic_write(&menu, want.as_bytes())?;
    }
    // An empty mpv.conf: what the command line says is all there is.
    let conf = config.join("mpv.conf");
    if !conf.exists() {
        std::fs::write(
            &conf,
            b"# Dannex Player: its settings are on its command line.\n",
        )?;
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_in_the_middle_are_kept_and_the_rest_forgotten() {
        let mut m = Memory::default();
        let k = torrent_key("ABCDEF", 3);
        assert_eq!(k, "t:abcdef:3");
        m.left(&k, 600.0, 1800.0, 10);
        assert_eq!(m.start(&k), Some(600.0));
        // Near the start, near the end: from the beginning next time.
        m.left(&k, 5.0, 1800.0, 11);
        assert_eq!(m.start(&k), None);
        m.left(&k, 600.0, 1800.0, 12);
        m.left(&k, 1795.0, 1800.0, 13);
        assert_eq!(m.start(&k), None);
        // A live length unknown: kept.
        m.left(&k, 100.0, 0.0, 14);
        assert_eq!(m.start(&k), Some(100.0));
        m.finished(&k);
        assert_eq!(m.start(&k), None);
    }

    #[test]
    fn the_latest_left_wins_and_the_oldest_go() {
        let mut m = Memory::default();
        m.left("a", 100.0, 1000.0, 5);
        m.left("b", 100.0, 1000.0, 9);
        m.left("c", 100.0, 1000.0, 7);
        assert_eq!(m.latest(["a", "b", "c", "d"]), Some("b"));
        assert_eq!(m.latest(["d"]), None);
        for i in 0..(KEPT + 20) {
            m.left(&format!("x{i}"), 100.0, 1000.0, 100 + i as i64);
        }
        assert_eq!(m.places.len(), KEPT);
        assert!(!m.places.contains_key("a"), "the oldest went");
        assert!(m.places.contains_key(&format!("x{}", KEPT + 19)));
    }

    /// Two players at once: each one's own changes are kept, not the last one's whole copy.
    #[test]
    fn two_players_keep_each_their_places() {
        let dir = tempfile::tempdir().unwrap();
        let start = Memory::load(dir.path());
        let (mut a, mut b) = (start.clone(), start.clone());
        a.left("a", 100.0, 1000.0, 1);
        a.volume = Some(50.0);
        b.left("b", 200.0, 1000.0, 2);
        a.save_changes(&start, dir.path()).unwrap();
        b.save_changes(&start, dir.path()).unwrap();
        let m = Memory::load(dir.path());
        assert_eq!(m.start("a"), Some(100.0));
        assert_eq!(m.start("b"), Some(200.0));
        assert_eq!(m.volume, Some(50.0), "b didn't change it");
        let before = m.clone();
        let mut c = m;
        c.finished("a");
        c.save_changes(&before, dir.path()).unwrap();
        assert_eq!(Memory::load(dir.path()).start("a"), None);
    }

    #[test]
    fn saved_and_read_back_with_the_settings_folder() {
        let dir = tempfile::tempdir().unwrap();
        let mut m = Memory {
            volume: Some(64.0),
            ..Default::default()
        };
        m.left(&file_key(Path::new("/v/a.mkv")), 120.0, 600.0, 1);
        m.save(dir.path()).unwrap();
        assert_eq!(Memory::load(dir.path()), m);
        assert_eq!(Memory::load(&dir.path().join("none")), Memory::default());
        let config = config_dir(dir.path()).unwrap();
        let keys = std::fs::read_to_string(config.join("input.conf")).unwrap();
        assert!(keys.contains("k script-message ddm-keep"));
        assert!(keys.contains("D script-message ddm-find-subs"));
        std::fs::write(config.join("input.conf"), "q quit\n").unwrap();
        config_dir(dir.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(config.join("input.conf")).unwrap(),
            INPUT_CONF
        );
        assert!(config.join("mpv.conf").is_file());
        // The right-click menu: Find subtitles among its few commands, a tab between each
        // label and its command.
        let menu = std::fs::read_to_string(config.join("menu.conf")).unwrap();
        assert!(menu.contains("\tscript-message ddm-find-subs\n"), "{menu}");
        assert!(menu.contains("\t$sub-tracks\n"));
        assert!(menu.lines().all(|l| l.is_empty() || l.contains('\t')));
    }
}
