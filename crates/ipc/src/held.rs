//! Which copies of DDM's extension a browser has now, as its own profile files say: what Test
//! browser integration shows, so that a copy the person removed is no longer listed.
//!
//! Only DDM's own entries are kept: everything else in these files (the other extensions, the
//! browser's settings) is passed over while reading, and no profile is named. Nothing is ever
//! written there.
//!
//! - Chromium: `extensions.settings.<id>` in a profile's `Secure Preferences` or `Preferences`
//!   (`extension_prefs.cc`), with `extensions.external_uninstalls`, the extensions a program
//!   offered and the person turned down: the browser never offers those again.
//! - Firefox: `addons` in a profile's `extensions.json` (`XPIDatabase.sys.mjs`), the profiles
//!   named by `profiles.ini`.
//!
//! The browser writes these files some seconds after a change, and they may be missing or
//! unreadable (a browser from a Snap, a locked file): a profile that can't be read is counted
//! ([`Copies::unread`]), never taken for one without the extension.

use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::{DeserializeOwned, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

use crate::browsers::Family;
use crate::extension::{FIREFOX_ID, copy_of};

/// The largest profile file read: they hold a few MB at most.
const MAX_FILE: u64 = 64 * 1024 * 1024;
/// The profiles of one browser looked at.
const MAX_PROFILES: usize = 40;
/// The largest manifest.json (an extension loaded from a folder) or profiles.ini read.
const MAX_SMALL: u64 = 1024 * 1024;

/// Whether a browser runs the copy it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    On,
    /// The person turned it off.
    TurnedOff,
    /// The browser asks first: offered by a program, or wanting a new permission.
    Waiting,
    /// Loaded from a folder, and the browser's developer mode is off.
    DeveloperMode,
    /// Loaded from a folder that is gone.
    FolderGone,
    /// The browser turned it off for a reason of its own (a policy, a damaged file).
    Blocked,
}

/// A copy of DDM's extension in a browser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    /// Which one (`extension::copy_of`).
    pub copy: &'static str,
    /// Its version ("" when the files don't say).
    pub version: String,
    /// The folder it is loaded from (`unpacked`).
    pub folder: Option<PathBuf>,
    pub state: Use,
    /// In how many of the browser's profiles.
    pub profiles: usize,
}

/// What a browser's profiles say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Copies {
    /// The profiles read.
    pub profiles: usize,
    /// Those that couldn't be.
    pub unread: usize,
    pub held: Vec<Held>,
    /// A profile where the person turned the offer down, or removed the copy it brought: that
    /// browser doesn't offer it again by itself.
    pub refused: bool,
}

impl Copies {
    /// The files answer for the browser: something was read, and nothing was passed over.
    pub fn complete(&self) -> bool {
        self.profiles > 0 && self.unread == 0
    }

    fn add(&mut self, found: Vec<Held>) {
        for h in found {
            match self
                .held
                .iter_mut()
                .find(|x| x.copy == h.copy && x.folder == h.folder && x.state == h.state)
            {
                Some(known) => {
                    known.profiles += 1;
                    if crate::extension::newer(&h.version, &known.version) {
                        known.version = h.version;
                    }
                }
                None => self.held.push(h),
            }
        }
    }
}

/// The copies in the profiles under `data` (a browser's data folders, `browsers::data_dirs` or
/// `browsers::windows_data_dirs`). Reads files: never on the window's thread.
pub fn copies(family: Family, data: &[PathBuf]) -> Copies {
    let mut out = Copies::default();
    for p in profiles(family, data) {
        let read = match family {
            Family::Chromium => chromium_profile(&p, &mut out.refused),
            Family::Gecko => gecko_profile(&p),
        };
        match read {
            Some(found) => {
                out.profiles += 1;
                out.add(found);
            }
            None => out.unread += 1,
        }
    }
    out
}

/// The profile files [`copies`] reads, each with its size and time: while it is the same, so is
/// what they say (and a folder an extension is loaded from is looked at again only with them).
pub type Stamp = Vec<(PathBuf, u64, Option<std::time::SystemTime>)>;

/// The stamp of the profiles under `data` now.
pub fn stamp(family: Family, data: &[PathBuf]) -> Stamp {
    let files: &[&str] = match family {
        Family::Chromium => &["Preferences", "Secure Preferences"],
        Family::Gecko => &["extensions.json"],
    };
    profiles(family, data)
        .iter()
        .flat_map(|p| files.iter().map(move |f| p.join(f)))
        .filter_map(|f| {
            let meta = std::fs::metadata(&f).ok()?;
            Some((f, meta.len(), meta.modified().ok()))
        })
        .collect()
}

/// The profiles under `data`, a limited number of them.
fn profiles(family: Family, data: &[PathBuf]) -> Vec<PathBuf> {
    data.iter()
        .flat_map(|d| match family {
            Family::Chromium => chromium_profiles(d),
            Family::Gecko => gecko_profiles(d),
        })
        .take(MAX_PROFILES)
        .collect()
}

/// A file's bytes, if it is there and not larger than `max`.
fn read(file: &Path, max: u64) -> Option<Vec<u8>> {
    let f = std::fs::File::open(file).ok()?;
    let len = f.metadata().ok()?.len();
    if len > max {
        return None;
    }
    let mut bytes = Vec::with_capacity(len as usize);
    f.take(max).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// A JSON file as `T`, if it is there, not too large and reads as one.
fn read_json<T: DeserializeOwned>(file: &Path, max: u64) -> Option<T> {
    serde_json::from_slice(&read(file, max)?).ok()
}

// ---- Chromium --------------------------------------------------------------------------------

/// The profiles in a Chromium browser's data folder: each subfolder with a `Preferences`
/// (`Default`, `Profile 1` …), or the folder itself (Opera's older layout, a portable copy),
/// without the guest's and the browser's own.
fn chromium_profiles(data: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if data.join("Preferences").is_file() {
        out.push(data.to_path_buf());
    }
    let Ok(entries) = std::fs::read_dir(data) else {
        return out;
    };
    let mut inside: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            name != "Guest Profile" && name != "System Profile"
        })
        .map(|e| e.path())
        .filter(|p| p.join("Preferences").is_file())
        .collect();
    inside.sort();
    out.extend(inside);
    out
}

/// A profile's preferences, as far as they are about extensions.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Prefs {
    extensions: ExtensionPrefs,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ExtensionPrefs {
    settings: Ours,
    external_uninstalls: Refused,
}

/// `extensions.settings`, DDM's own entries only.
#[derive(Default)]
struct Ours(Vec<(&'static str, Value)>);

impl<'de> Deserialize<'de> for Ours {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Ours;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("the extensions by ID")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Ours, A::Error> {
                let mut out = Ours::default();
                while let Some(id) = map.next_key::<String>()? {
                    match copy_of(&id) {
                        "" => {
                            map.next_value::<IgnoredAny>()?;
                        }
                        copy => out.0.push((copy, map.next_value()?)),
                    }
                }
                Ok(out)
            }
        }
        d.deserialize_map(V)
    }
}

/// `extensions.external_uninstalls`: whether one of DDM's is in it.
#[derive(Default)]
struct Refused(bool);

impl<'de> Deserialize<'de> for Refused {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Refused;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("extension IDs")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Refused, A::Error> {
                let mut ours = false;
                while let Some(id) = seq.next_element::<String>()? {
                    ours |= !copy_of(&id).is_empty();
                }
                Ok(Refused(ours))
            }
        }
        d.deserialize_seq(V)
    }
}

/// The copies in one Chromium profile; None when its files can't be read. Both files are read:
/// which one holds `extensions.settings` differs by system and version.
fn chromium_profile(profile: &Path, refused: &mut bool) -> Option<Vec<Held>> {
    let plain: Prefs = read_json(&profile.join("Preferences"), MAX_FILE)?;
    let secure_file = profile.join("Secure Preferences");
    let secure: Prefs = if secure_file.exists() {
        read_json(&secure_file, MAX_FILE)?
    } else {
        Prefs::default()
    };
    *refused |= plain.extensions.external_uninstalls.0 | secure.extensions.external_uninstalls.0;
    let mut entries: Vec<(&'static str, Value)> = secure.extensions.settings.0;
    for (copy, entry) in plain.extensions.settings.0 {
        match entries.iter_mut().find(|(c, _)| *c == copy) {
            // What one file leaves out, the other may say.
            Some((_, Value::Object(known))) => {
                if let Value::Object(more) = entry {
                    for (k, v) in more {
                        known.entry(k).or_insert(v);
                    }
                }
            }
            Some((_, known)) => *known = entry,
            None => entries.push((copy, entry)),
        }
    }
    let mut out = Vec::new();
    for (copy, entry) in entries {
        match chromium_copy(copy, &entry) {
            Entry::There(held) => out.push(held),
            Entry::Refused => *refused = true,
            Entry::Nothing => {}
        }
    }
    Some(out)
}

/// What an entry of `extensions.settings` says.
#[derive(Debug, PartialEq)]
enum Entry {
    There(Held),
    /// A copy a program offered, and the person removed (older Chromium kept it here).
    Refused,
    /// What is left of one removed (`{}`, a setting or two).
    Nothing,
}

/// Chromium's `Extension::State`, as older versions saved it.
const STATE_DISABLED: u64 = 0;
const STATE_REFUSED: u64 = 2;
/// Chromium's `disable_reason::DisableReason`, the ones told apart here.
const USER_ACTION: u64 = 1;
const PERMISSIONS_INCREASE: u64 = 1 << 1;
const EXTERNAL_EXTENSION: u64 = 1 << 13;
const UNPACKED_NEEDS_DEVELOPER_MODE: u64 = 1 << 25;

/// The reasons an entry is turned off for, together: a number, or the list newer versions save.
fn disable_reasons(entry: &Value) -> u64 {
    match &entry["disable_reasons"] {
        Value::Array(list) => list.iter().filter_map(Value::as_u64).fold(0, |a, r| a | r),
        v => v.as_u64().unwrap_or(0),
    }
}

fn chromium_copy(copy: &'static str, entry: &Value) -> Entry {
    let state = entry["state"].as_u64();
    if state == Some(STATE_REFUSED) {
        return Entry::Refused;
    }
    let path = entry["path"].as_str().filter(|p| !p.is_empty());
    let manifest = entry["manifest"]["version"].as_str();
    if path.is_none() && manifest.is_none() {
        return Entry::Nothing;
    }
    // A copy from a store is kept in the profile, by a relative path; one loaded from a folder
    // stays there.
    let folder = path
        .filter(|_| copy == "unpacked")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let version = manifest
        .map(str::to_owned)
        .or_else(|| folder.as_deref().and_then(folder_version))
        .or_else(|| path.and_then(path_version))
        .unwrap_or_default();
    let why = disable_reasons(entry);
    let state = if folder.as_deref().is_some_and(|f| !f.is_dir()) {
        Use::FolderGone
    } else if why & USER_ACTION != 0 {
        Use::TurnedOff
    } else if why & (EXTERNAL_EXTENSION | PERMISSIONS_INCREASE) != 0 {
        Use::Waiting
    } else if why & UNPACKED_NEEDS_DEVELOPER_MODE != 0 {
        Use::DeveloperMode
    } else if why != 0 {
        Use::Blocked
    } else if state == Some(STATE_DISABLED) {
        Use::TurnedOff
    } else {
        Use::On
    };
    Entry::There(Held {
        copy,
        version: crate::extension::clean_version(&version).to_owned(),
        folder,
        state,
        profiles: 1,
    })
}

/// The version of the extension in `folder` (its manifest.json).
pub fn folder_version(folder: &Path) -> Option<String> {
    #[derive(Deserialize)]
    struct Manifest {
        version: String,
    }
    let m: Manifest = read_json(&folder.join("manifest.json"), MAX_SMALL)?;
    let v = crate::extension::clean_version(&m.version);
    (!v.is_empty()).then(|| v.to_owned())
}

/// The version in the folder a browser keeps a store's copy in (`<id>\2.4.5_0`).
fn path_version(path: &str) -> Option<String> {
    let last = path.rsplit(['\\', '/']).next()?;
    let (version, _) = last.rsplit_once('_')?;
    version
        .starts_with(|c: char| c.is_ascii_digit())
        .then(|| version.to_owned())
}

// ---- Firefox ---------------------------------------------------------------------------------

/// The profiles of a Firefox data folder (`profiles.ini`: relative ones, and those kept
/// elsewhere), that have been used; a portable copy's is the folder itself.
fn gecko_profiles(data: &Path) -> Vec<PathBuf> {
    let used = |p: &PathBuf| p.join("extensions.json").is_file();
    let mut out: Vec<PathBuf> = Vec::new();
    // Linux and macOS keep Firefox's in a folder of its name inside Mozilla's.
    for root in [data.to_path_buf(), data.join("firefox")] {
        let Some(ini) = read(&root.join("profiles.ini"), MAX_SMALL) else {
            continue;
        };
        for p in ini_profiles(&String::from_utf8_lossy(&ini)) {
            let dir = match p {
                (true, rel) => rel.split('/').fold(root.clone(), |d, part| d.join(part)),
                (false, abs) => PathBuf::from(abs),
            };
            if !out.contains(&dir) {
                out.push(dir);
            }
        }
    }
    if out.is_empty() {
        out.push(data.to_path_buf());
    }
    out.retain(used);
    out
}

/// The profiles `profiles.ini` names: whether the path is relative to its folder, and the path.
fn ini_profiles(ini: &str) -> Vec<(bool, &str)> {
    let mut out = Vec::new();
    let mut inside = false;
    let (mut relative, mut path) = (true, None);
    let lines = ini.trim_start_matches('\u{feff}').lines();
    // A last heading of its own closes the last section.
    for line in lines.chain(["[]"]).map(str::trim) {
        if line.starts_with('[') {
            if let Some(p) = path.take().filter(|p: &&str| inside && !p.is_empty()) {
                out.push((relative, p));
            }
            inside = line.starts_with("[Profile");
            relative = true;
        } else if let Some((k, v)) = line.split_once('=') {
            match k.trim() {
                "IsRelative" => relative = v.trim() != "0",
                "Path" => path = Some(v.trim()),
                _ => {}
            }
        }
    }
    out
}

/// A profile's add-ons, DDM's only.
#[derive(Deserialize)]
struct Addons {
    addons: OurAddons,
}

#[derive(Default)]
struct OurAddons(Vec<Addon>);

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Addon {
    id: Option<String>,
    version: Option<String>,
    active: bool,
    user_disabled: bool,
    /// False for one another program put there, until the person answered about it.
    seen: Option<bool>,
}

impl<'de> Deserialize<'de> for OurAddons {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = OurAddons;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("the add-ons")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<OurAddons, A::Error> {
                let mut out = Vec::new();
                while let Some(a) = seq.next_element::<Addon>()? {
                    if a.id.as_deref() == Some(FIREFOX_ID) {
                        out.push(a);
                    }
                }
                Ok(OurAddons(out))
            }
        }
        d.deserialize_seq(V)
    }
}

/// The copy in one Firefox profile; None when its file can't be read.
fn gecko_profile(profile: &Path) -> Option<Vec<Held>> {
    let read: Addons = read_json(&profile.join("extensions.json"), MAX_FILE)?;
    Some(
        read.addons
            .0
            .into_iter()
            .take(1)
            .map(|a| Held {
                copy: "firefox",
                version: crate::extension::clean_version(a.version.as_deref().unwrap_or_default())
                    .to_owned(),
                folder: None,
                state: if a.active {
                    Use::On
                } else if a.seen == Some(false) {
                    Use::Waiting
                } else if a.user_disabled {
                    Use::TurnedOff
                } else {
                    Use::Blocked
                },
                profiles: 1,
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests;
