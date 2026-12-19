//! What the Dannex Player remembers between plays, in DDM's data folder (`player/`): where each
//! file was left (a torrent's file by its hash and index, so a torrent that finished and plays
//! from the disk goes on from the same place; any other file by its path), which files were
//! played to their end (the Library's watched mark), and the volume. And the player's own
//! settings folder (`player/config`): mpv reads only it, never the person's own mpv settings,
//! and DDM writes its keys there.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

/// `<data>/player`.
pub fn folder() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("player"))
}

/// How many files' places are kept (the oldest go first).
const KEPT: usize = 500;

/// How many watched files are kept (the oldest go first).
const WATCHED_KEPT: usize = 5000;

/// How many shows' and films' chosen tracks are kept (the oldest go first).
const TRACKS_KEPT: usize = 500;

/// [`Tracks::subs`] when the person turned the subtitles off.
pub const NO_SUBS: &str = "no";

/// A file played less than this from its start, or this close to its end, isn't remembered: it
/// starts from the beginning next time.
const EDGE: f64 = 15.0;

/// Left in its last 5 % (at least [`EDGE`], at most five minutes: a film's credits, not an
/// audiobook's last chapter), a file counts as watched.
fn tail(len: f64) -> f64 {
    (len * 0.05).clamp(EDGE, 300.0)
}

/// Counted up each time the memory is written: the Library reads it again then (never polls
/// the file).
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// One writer at a time in this process (a player closing, the Library's marks): each reads the
/// file, changes it and writes it whole, and none loses another's change.
static WRITING: Mutex<()> = Mutex::new(());

/// [`GENERATION`] now.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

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

/// The sound track and the subtitles the person chose for a show or a film, by their language as
/// its file says it ("" : never chosen).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tracks {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sound: String,
    /// Or [`NO_SUBS`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subs: String,
    /// When (unix seconds), to forget the oldest first.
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
    /// The files played to their end (or left in their last moments), and when (unix seconds).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub watched: BTreeMap<String, i64>,
    /// The tracks chosen, by show or file (`talk::tracks`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tracks: BTreeMap<String, Tracks>,
    /// What the person set in the player's menus (`controls/tune.lua`): how the subtitles look,
    /// louder sound, the night's.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, String>,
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
        craft_atomic::atomic_write(&Self::path(dir), &json)?;
        GENERATION.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }

    /// What one player changed (`before` as it started, `self` as it ends) written over what is
    /// in `dir` now: two players at once each keep their own places, not the last one's copy.
    pub fn save_changes(&self, before: &Memory, dir: &Path) -> std::io::Result<()> {
        let _one = WRITING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut now = Memory::load(dir);
        merge(&mut now.places, &before.places, &self.places);
        merge(&mut now.watched, &before.watched, &self.watched);
        merge(&mut now.tracks, &before.tracks, &self.tracks);
        merge(&mut now.settings, &before.settings, &self.settings);
        if self.volume != before.volume {
            now.volume = self.volume;
        }
        now.save(dir)
    }

    /// Change what is in `dir` now with `change` and write it (the Library's marks): the memory
    /// as written.
    pub fn edit(dir: &Path, change: impl FnOnce(&mut Memory)) -> std::io::Result<Memory> {
        let _one = WRITING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut now = Memory::load(dir);
        change(&mut now);
        now.save(dir)?;
        Ok(now)
    }

    /// `group`'s tracks are `tracks` from now on.
    pub fn choose(&mut self, group: &str, tracks: Tracks) {
        self.tracks.insert(group.to_owned(), tracks);
        trim(&mut self.tracks, TRACKS_KEPT, |t| t.at);
    }

    /// The player's setting `name` is `value`: kept when it is one of the controls' own.
    pub fn set(&mut self, name: &str, value: &str) {
        let known = ["sub_scale", "sub_look", "gain", "night"].contains(&name);
        let plain =
            value.len() <= 12 && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
        if known && plain {
            self.settings.insert(name.to_owned(), value.to_owned());
        }
    }

    /// The settings as the controls read them ("gain=6;night=yes").
    pub fn settings_line(&self) -> String {
        let all: Vec<String> = self
            .settings
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        all.join(";")
    }

    /// Where `key` starts: its place when it was left in the middle.
    pub fn start(&self, key: &str) -> Option<f64> {
        self.places.get(key).map(|p| p.pos).filter(|p| *p > 0.0)
    }

    /// `key` was left at `pos` of `len` seconds: kept when in the middle, forgotten near its
    /// start or end (it starts from the beginning next time); left in its last moments, it
    /// counts as watched.
    pub fn left(&mut self, key: &str, pos: f64, len: f64, now: i64) {
        let near_end = len > 0.0 && pos >= len - tail(len);
        let middle = pos >= EDGE && !near_end;
        if middle {
            self.places
                .insert(key.to_owned(), Place { pos, len, at: now });
        } else {
            self.places.remove(key);
            if near_end {
                self.watch(key, now);
            }
        }
        trim(&mut self.places, KEPT, |p| p.at);
    }

    /// `key` played to its end: watched, and it starts from the beginning next time.
    pub fn finished(&mut self, key: &str, now: i64) {
        self.places.remove(key);
        self.watch(key, now);
    }

    /// `key` counts as watched (from the beginning next time).
    pub fn watch(&mut self, key: &str, now: i64) {
        self.places.remove(key);
        self.watched.insert(key.to_owned(), now);
        trim(&mut self.watched, WATCHED_KEPT, |at| *at);
    }

    /// `key` not watched, from the beginning next time.
    pub fn unwatch(&mut self, key: &str) {
        self.places.remove(key);
        self.watched.remove(key);
    }

    /// Whether `key` was played to its end.
    pub fn is_watched(&self, key: &str) -> bool {
        self.watched.contains_key(key)
    }

    /// Of `keys`, the one left most recently in the middle (where a torrent's Play goes on).
    pub fn latest<'a>(&self, keys: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
        keys.into_iter()
            .filter_map(|k| self.places.get(k).map(|p| (p.at, k)))
            .max_by_key(|(at, _)| *at)
            .map(|(_, k)| k)
    }
}

/// What changed from `before` to `after` written into `now` (added, changed, removed).
fn merge<V: Clone + PartialEq>(
    now: &mut BTreeMap<String, V>,
    before: &BTreeMap<String, V>,
    after: &BTreeMap<String, V>,
) {
    for (k, v) in after {
        if before.get(k) != Some(v) {
            now.insert(k.clone(), v.clone());
        }
    }
    for k in before.keys() {
        if !after.contains_key(k) {
            now.remove(k);
        }
    }
}

/// At most `kept` entries in `map`: the oldest (by `at`) go first.
fn trim<V>(map: &mut BTreeMap<String, V>, kept: usize, at: impl Fn(&V) -> i64) {
    if map.len() <= kept {
        return;
    }
    let mut by_age: Vec<(i64, String)> = map.iter().map(|(k, v)| (at(v), k.clone())).collect();
    by_age.sort();
    for (_, k) in by_age.into_iter().take(map.len() - kept) {
        map.remove(&k);
    }
}

/// The player's own keys, in its settings folder (mpv's input.conf syntax), over mpv's defaults:
/// the wheel and the arrows up and down change the volume (as most players do), N and P go to the
/// next and the previous file, F8 opens the playlist, K keeps a torrent watched without saving,
/// D finds subtitles (MPC-HC's key; DDM hears both), S saves a picture into Pictures (with the
/// subtitles; Shift+S without), L repeats a part, W is the small window, I says what plays and F1
/// shows them all. What the keys do is said by DDM's controls, in their own design (`no-osd`:
/// never the player's own words and floating bar).
const INPUT_CONF: &str = "\
# Dannex Player's keys (written by Dannex Download Manager; changes are replaced).
SPACE no-osd cycle pause
p no-osd cycle pause
PLAYPAUSE no-osd cycle pause
LEFT no-osd seek -5
RIGHT no-osd seek 5
Shift+LEFT no-osd seek -1 exact
Shift+RIGHT no-osd seek 1 exact
WHEEL_UP no-osd add volume 5
WHEEL_DOWN no-osd add volume -5
UP no-osd add volume 5
DOWN no-osd add volume -5
9 no-osd add volume -2
0 no-osd add volume 2
/ no-osd add volume -2
* no-osd add volume 2
m no-osd cycle mute
[ no-osd multiply speed 1/1.1
] no-osd multiply speed 1.1
{ no-osd multiply speed 0.5
} no-osd multiply speed 2.0
BS no-osd set speed 1.0
j no-osd cycle sub
J no-osd cycle sub down
SHARP no-osd cycle audio
. no-osd frame-step
, no-osd frame-back-step
z no-osd add sub-delay -0.1
Z no-osd add sub-delay 0.1
l script-binding ddm_controls/part
w script-binding ddm_controls/small
W script-binding ddm_controls/small
i script-binding ddm_controls/details
I script-binding ddm_controls/details
F1 script-binding ddm_controls/keys
? script-binding ddm_controls/keys
F8 script-binding ddm_controls/playlist
n playlist-next
N playlist-prev
PGDWN playlist-next
PGUP playlist-prev
k script-message ddm-keep
K script-message ddm-keep
s script-message ddm-shot subtitles
S script-message ddm-shot video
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

/// The Dannex Player's controls: DDM's own design (a bar at the bottom with a seek bar that
/// shows what has come, the buttons people look for, each named on hover, their menus, the
/// playlist at the right), a script of the player's that DDM writes into its settings folder: a
/// folder of its own (`scripts/ddm-controls/`, `main.lua` and its parts).
pub const CONTROLS: &[(&str, &str)] = &[
    ("main.lua", include_str!("controls/main.lua")),
    ("draw.lua", include_str!("controls/draw.lua")),
    ("bar.lua", include_str!("controls/bar.lua")),
    ("menu.lua", include_str!("controls/menu.lua")),
    ("panel.lua", include_str!("controls/panel.lua")),
    ("now.lua", include_str!("controls/now.lua")),
    ("wait.lua", include_str!("controls/wait.lua")),
    ("save.lua", include_str!("controls/save.lua")),
    ("cards.lua", include_str!("controls/cards.lua")),
    ("help.lua", include_str!("controls/help.lua")),
    ("tune.lua", include_str!("controls/tune.lua")),
    ("langs.lua", include_str!("controls/langs.lua")),
    ("peek.lua", include_str!("controls/peek.lua")),
];
/// Its folder's name; the player names the script after it, "-" made "_" (`script-binding
/// ddm_controls/playlist`).
pub const CONTROLS_DIR: &str = "ddm-controls";
/// What DDM 2.2 and earlier wrote instead (one file): removed, or both would run.
const CONTROLS_FORMER: &str = "ddm-controls.lua";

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
    // DDM's own controls (`controls.lua`), the player's stock ones off (`args::options`).
    let scripts = config.join("scripts");
    let controls = scripts.join(CONTROLS_DIR);
    std::fs::create_dir_all(&controls)?;
    for (name, text) in CONTROLS {
        let file = controls.join(name);
        if std::fs::read_to_string(&file).ok().as_deref() != Some(*text) {
            craft_atomic::atomic_write(&file, text.as_bytes())?;
        }
    }
    let former = scripts.join(CONTROLS_FORMER);
    if former.exists() {
        std::fs::remove_file(&former)?;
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

    /// The player's settings folder holds DDM's controls, put right when changed by hand.
    #[test]
    fn the_controls_are_written_and_kept_as_ddm_wants() {
        let dir = tempfile::tempdir().unwrap();
        // An older DDM's one file: gone (both would run).
        let scripts = dir.path().join("config").join("scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(scripts.join(CONTROLS_FORMER), "-- 2.2").unwrap();
        let config = config_dir(dir.path()).unwrap();
        assert!(!scripts.join(CONTROLS_FORMER).exists());
        let folder = config.join("scripts").join(CONTROLS_DIR);
        for (name, text) in CONTROLS {
            assert_eq!(std::fs::read_to_string(folder.join(name)).unwrap(), *text);
        }
        let main = folder.join("main.lua");
        std::fs::write(&main, "-- edited").unwrap();
        config_dir(dir.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&main).unwrap(), CONTROLS[0].1);
        // Its words come from DDM (script-opts `ddm-...`), the defaults English; its parts are
        // found beside it, each used by it or by another.
        let main = CONTROLS[0].1;
        let all: String = CONTROLS.iter().map(|(_, text)| *text).collect();
        assert!(main.contains(r#"read_options(opts, "ddm")"#));
        assert!(main.contains("ddm-controls-test"));
        for (name, _) in &CONTROLS[1..] {
            let part = name.trim_end_matches(".lua");
            assert!(all.contains(&format!("require \"{part}\"")), "{part}");
        }
    }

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
        m.finished(&k, 15);
        assert_eq!(m.start(&k), None);
    }

    /// Played to its end, or left in its credits: watched, from the beginning next time; marked
    /// unwatched again by hand.
    #[test]
    fn played_to_the_end_or_left_in_the_credits_is_watched() {
        let mut m = Memory::default();
        m.finished("a", 7);
        assert!(m.is_watched("a"));
        assert_eq!(m.watched.get("a"), Some(&7));
        // A two-hour film left four minutes before its end (its credits): watched.
        m.left("b", 7200.0 - 240.0, 7200.0, 8);
        assert!(m.is_watched("b"));
        assert_eq!(m.start("b"), None);
        // Left in the middle: a place, not watched.
        m.left("c", 3000.0, 7200.0, 9);
        assert!(!m.is_watched("c"));
        assert_eq!(m.start("c"), Some(3000.0));
        // A 22-minute episode: its last minute counts, five minutes before its end doesn't.
        m.left("d", 1320.0 - 50.0, 1320.0, 10);
        assert!(m.is_watched("d"));
        m.left("e", 1320.0 - 300.0, 1320.0, 10);
        assert!(!m.is_watched("e"));
        // By hand: watched forgets the place; unwatched forgets both.
        m.watch("c", 11);
        assert!(m.is_watched("c") && m.start("c").is_none());
        m.unwatch("c");
        assert!(!m.is_watched("c"));
        // Only the newest are kept.
        for i in 0..(WATCHED_KEPT + 5) {
            m.watch(&format!("w{i}"), 100 + i as i64);
        }
        assert_eq!(m.watched.len(), WATCHED_KEPT);
        assert!(!m.is_watched("a"), "the oldest went");
    }

    /// The Library's marks and a player's changes, written one after the other: neither lost,
    /// and each write counted (the Library reads the memory again then).
    #[test]
    fn marks_and_a_players_changes_are_both_kept() {
        let dir = tempfile::tempdir().unwrap();
        let start = Memory::load(dir.path());
        let mut player = start.clone();
        player.left("p", 100.0, 1000.0, 1);
        player.finished("q", 2);
        let before = generation();
        Memory::edit(dir.path(), |m| m.watch("lib", 3)).unwrap();
        assert!(generation() > before);
        player.save_changes(&start, dir.path()).unwrap();
        let m = Memory::load(dir.path());
        assert!(m.is_watched("lib") && m.is_watched("q"));
        assert_eq!(m.start("p"), Some(100.0));
        let m = Memory::edit(dir.path(), |m| m.unwatch("q")).unwrap();
        assert!(!m.is_watched("q") && m.is_watched("lib"));
    }

    /// What the person chose for a show, and how they set the player: kept beside another
    /// player's, only the controls' own settings taken.
    #[test]
    fn chosen_tracks_and_settings_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let start = Memory::load(dir.path());
        let (mut a, mut b) = (start.clone(), start.clone());
        let german = Tracks {
            sound: "deu".into(),
            subs: NO_SUBS.into(),
            at: 4,
        };
        a.choose("s:night garden", german.clone());
        a.set("gain", "6");
        a.set("night", "yes");
        b.choose("s:other", Tracks::default());
        b.set("sub_scale", "1.2");
        // Not a setting of theirs, or not a value of one.
        b.set("volume", "3");
        b.set("gain", "1;night=no");
        b.set("sub_look", "a_very_long_value");
        a.save_changes(&start, dir.path()).unwrap();
        b.save_changes(&start, dir.path()).unwrap();
        let m = Memory::load(dir.path());
        assert_eq!(m.tracks.get("s:night garden"), Some(&german));
        assert!(m.tracks.contains_key("s:other"));
        assert_eq!(m.settings_line(), "gain=6;night=yes;sub_scale=1.2");
        // Only the newest are kept.
        let mut m = m;
        for i in 0..TRACKS_KEPT {
            let at = 100 + i as i64;
            m.choose(
                &format!("x{i}"),
                Tracks {
                    at,
                    ..german.clone()
                },
            );
        }
        assert_eq!(m.tracks.len(), TRACKS_KEPT);
        assert!(!m.tracks.contains_key("s:night garden"), "the oldest went");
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
        c.finished("a", 3);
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
