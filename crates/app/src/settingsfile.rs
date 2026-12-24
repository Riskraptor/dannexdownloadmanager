//! DDM's settings as a file (Tasks → Export → DDM settings, Tasks → Import → DDM settings): to
//! take to another computer, or to keep. Read back, nothing is taken over unseen: every setting
//! that differs is listed ([`changes`]) for the person to tick (settingsdlg.rs). Passwords,
//! sign-ins and keys are left out unless asked, and then locked with a password (lock.rs).

mod address;
mod joined;
pub mod lock;
pub mod names;

use serde_json::{Map, Value};

use self::names::{Kind, NAMES, Named, as_listed};
use crate::i18n::{self, fmt, t, tn};
use crate::settings::Settings;

/// The file's own mark and its version.
const MARK: &str = "ddm_settings";
const FORMAT: u64 = 1;
/// The settings whose address had a login, which isn't in the open part.
const BARE: &str = "without_login";
/// No settings file comes near this (a blocklist is an address, not its content).
pub const MOST_BYTES: u64 = 4 * 1024 * 1024;
/// The name a new file is offered.
pub const FILE_NAME: &str = "ddm-settings.json";

/// The settings that let other devices or programs in, run a program, or send what is downloaded
/// another way: shown like the others, never ticked by themselves. A file may come from anyone.
const ASK_FIRST: [&str; 21] = [
    "automation_api",
    "remote_on",
    "remote_anywhere",
    "remote_relay",
    "aria2_on",
    "aria2_lan",
    "lan_boost",
    "virus_program",
    "virus_args",
    "proxy_mode",
    "proxy_script",
    "proxy_host",
    "proxy_port",
    "sites",
    "dns_mode",
    "dns_provider",
    "dns_servers",
    "dns_tls_name",
    "dns_doh_url",
    "torrent_trackers",
    "torrent_public_trackers",
];

/// Every setting as a JSON object, secrets as they are.
fn object(s: &Settings) -> Map<String, Value> {
    crate::secrets::prepared(|| match serde_json::to_value(s) {
        Ok(Value::Object(o)) => o,
        _ => Map::new(),
    })
}

/// The settings `o` says, when it is all understood.
fn settings(o: Map<String, Value>) -> Option<Settings> {
    crate::secrets::prepared(|| serde_json::from_value(Value::Object(o)).ok())
}

/// `v` for a file anyone may read.
fn open_part(key: &str, v: &Value) -> Value {
    match v {
        // What happens after one download of this computer's list is no setting.
        Value::Object(o) if key == "after" => {
            let mut o = o.clone();
            o.remove("downloads");
            Value::Object(o)
        }
        v => address::without_logins(key, v),
    }
}

/// `s` as a settings file's text; with `password`, the secrets too, locked with it (slow: not on
/// the window's thread). None when they can't be locked.
pub fn export(s: &Settings, password: Option<&str>) -> Option<String> {
    let (mut open, mut secret, mut bare) = (Map::new(), Map::new(), Vec::new());
    let all = object(s);
    for n in NAMES {
        let Some(v) = all.get(n.key) else { continue };
        if n.kind == Kind::Secret {
            if !empty(v) {
                secret.insert(n.key.to_owned(), v.clone());
            }
            continue;
        }
        let shown = open_part(n.key, v);
        // An address with a login: whole in the locked part, without it in the open one, which
        // says nothing of a setting it would have to show as empty.
        if shown != *v && n.key != "after" {
            secret.insert(n.key.to_owned(), v.clone());
            if empty(&shown) {
                continue;
            }
            bare.push(Value::from(n.key));
        }
        open.insert(n.key.to_owned(), shown);
    }
    let mut file = Map::new();
    file.insert(MARK.into(), FORMAT.into());
    file.insert("version".into(), env!("CARGO_PKG_VERSION").into());
    file.insert("settings".into(), Value::Object(open));
    if !bare.is_empty() {
        file.insert(BARE.into(), Value::Array(bare));
    }
    if let Some(password) = password {
        let plain = serde_json::to_vec(&Value::Object(secret)).ok()?;
        let locked = lock::lock(&plain, password)?;
        file.insert("locked".into(), serde_json::to_value(locked).ok()?);
    }
    serde_json::to_string_pretty(&Value::Object(file)).ok()
}

/// Nothing set: an empty text, list or object.
fn empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}

/// A settings file as read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    /// The DDM that wrote it.
    pub version: String,
    settings: Map<String, Value>,
    /// The settings whose address lacks its login, until the locked part is opened.
    bare: Vec<String>,
    /// The locked part, until it is opened.
    pub locked: Option<lock::Locked>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// Not a file of DDM's settings.
    Other,
    /// Written by a later DDM, in a way this one doesn't know.
    Later,
}

impl Unread {
    pub fn text(self) -> &'static str {
        match self {
            // i18n: Tasks → Import → DDM settings: the file chosen is something else
            Unread::Other => t("This file doesn't hold DDM's settings."),
            // i18n: Tasks → Import → DDM settings: the file was written by a newer DDM than this one
            Unread::Later => t("This file comes from a later DDM. Update this one first."),
        }
    }
}

pub fn read(text: &str) -> Result<File, Unread> {
    let text = text.trim_start_matches('\u{feff}');
    let Ok(Value::Object(mut o)) = serde_json::from_str(text) else {
        return Err(Unread::Other);
    };
    match o.get(MARK).and_then(Value::as_u64) {
        None => return Err(Unread::Other),
        Some(n) if n > FORMAT => return Err(Unread::Later),
        Some(_) => {}
    }
    let Some(Value::Object(settings)) = o.remove("settings") else {
        return Err(Unread::Other);
    };
    let version = match o.remove("version") {
        Some(Value::String(v)) => v.chars().take(20).collect(),
        _ => String::new(),
    };
    let bare = match o.remove(BARE) {
        Some(Value::Array(keys)) => keys
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    };
    let locked = o
        .remove("locked")
        .and_then(|l| serde_json::from_value(l).ok());
    Ok(File {
        version,
        settings,
        bare,
        locked,
    })
}

impl File {
    /// The file with its locked part opened (slow: not on the window's thread).
    pub fn open(mut self, password: &str) -> Result<File, lock::Closed> {
        let Some(locked) = &self.locked else {
            return Ok(self);
        };
        let plain = lock::open(locked, password)?;
        let Ok(Value::Object(secret)) = serde_json::from_slice(&plain) else {
            return Err(lock::Closed::Unreadable);
        };
        self.bare.retain(|key| !secret.contains_key(key));
        self.settings.extend(secret);
        self.locked = None;
        Ok(self)
    }
}

/// Why a change isn't ticked by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doubt {
    /// Its folder's drive isn't on this computer.
    NoSuchPlace,
    /// One of [`ASK_FIRST`].
    AskFirst,
    /// An address the file has without its login: it would take the place of one that works.
    NoLogin,
}

/// A setting the file says otherwise than this computer has it.
#[derive(Clone)]
pub struct Change {
    pub named: &'static Named,
    /// How it is told: now, and as the file has it.
    pub now: String,
    pub then: String,
    pub doubt: Option<Doubt>,
    pub taken: bool,
    value: Value,
}

/// What `file` would change in `live`, page by page in the pages' order. Looks at the disk
/// (whether a folder's drive is here): not on the window's thread.
pub fn changes(live: &Settings, file: &File) -> Vec<Change> {
    let now = object(live);
    let mut out: Vec<Change> = Vec::new();
    for named in NAMES {
        let (Some(said), Some(have)) = (file.settings.get(named.key), now.get(named.key)) else {
            continue;
        };
        // Read as the settings' own file is: what isn't understood is left out, and a value DDM
        // doesn't have becomes the one it would use.
        let said = address::with_logins_here(named.key, have, said);
        let mut tried = now.clone();
        tried.insert(named.key.to_owned(), joined::joined(named.key, have, &said));
        let read = settings(tried).map(|s| object(&s));
        let Some(value) = read.and_then(|mut o| o.remove(named.key)) else {
            continue;
        };
        if value == *have {
            continue;
        }
        let doubt = if ASK_FIRST.contains(&named.key) || named.kind == Kind::Program {
            Some(Doubt::AskFirst)
        } else if file.bare.iter().any(|key| key == named.key) {
            Some(Doubt::NoLogin)
        } else if !places_here(&value) {
            Some(Doubt::NoSuchPlace)
        } else {
            None
        };
        let (now, then) = told(named, have, &value);
        out.push(Change {
            named,
            now,
            then,
            doubt,
            taken: doubt.is_none(),
            value,
        });
    }
    out.sort_by_key(|c| NAMES.iter().position(|n| n.page == c.named.page));
    out
}

/// `live` with the ticked `changes`.
pub fn with(live: &Settings, changes: &[Change]) -> Settings {
    let mut o = object(live);
    for c in changes.iter().filter(|c| c.taken) {
        o.insert(c.named.key.to_owned(), c.value.clone());
    }
    settings(o).unwrap_or_else(|| live.clone())
}

/// Whether each folder or file `v` names can be on this computer: its drive (its share, its first
/// folders) is there. The folder itself is made when something is saved to it.
fn places_here(v: &Value) -> bool {
    match v {
        Value::String(s) => place_here(s),
        Value::Array(a) => a.iter().all(places_here),
        Value::Object(o) => o.values().all(places_here),
        _ => true,
    }
}

fn place_here(s: &str) -> bool {
    let b = s.as_bytes();
    let drive =
        b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
    let windows = drive || s.starts_with(r"\\");
    // A path of two names at least: "/" alone starts other things too.
    let unix = s.starts_with('/') && !s.starts_with("//") && s[1..].contains('/');
    if !windows && !unix {
        return true;
    }
    if windows != cfg!(windows) {
        return false;
    }
    // The drive or the share; on Linux and macOS the person's folder or the disk's
    // (/home/<name>, /Volumes/<disk>), anywhere else the first one (/tmp, /srv).
    let of_someone = [
        "/home/",
        "/Users/",
        "/Volumes/",
        "/mnt/",
        "/media/",
        "/run/",
    ];
    let parts = if of_someone.iter().any(|h| s.starts_with(h)) {
        3
    } else {
        2
    };
    let root: std::path::PathBuf = std::path::Path::new(s).components().take(parts).collect();
    root.exists()
}

/// `have` and `value` of setting `n` in words.
fn told(n: &Named, have: &Value, value: &Value) -> (String, String) {
    if n.kind == Kind::Whole {
        return (
            // i18n: settings read from a file, under "Now": a setting of several choices, as it is on this computer
            t("This computer's").to_owned(),
            // i18n: settings read from a file, under "New": a setting of several choices, as the file has it
            t("The file's").to_owned(),
        );
    }
    (words(n, have), words(n, value))
}

fn words(n: &Named, v: &Value) -> String {
    let none = || t("None").to_owned();
    match (n.kind, v) {
        (Kind::Choice(all), v) => {
            let said = match v {
                Value::String(s) => s.clone(),
                v => v.to_string(),
            };
            all.iter()
                .find(|(value, _)| *value == said)
                .map_or(said, |(_, name)| as_listed(name))
        }
        // i18n: settings read from a file: this setting is switched on
        (_, Value::Bool(true)) => t("On").to_owned(),
        // i18n: settings read from a file: this setting is switched off
        (_, Value::Bool(false)) => t("Off").to_owned(),
        (Kind::Number("%"), Value::Number(x)) => {
            i18n::percent(x.as_f64().unwrap_or_default() / 100.0, 0)
        }
        (Kind::Number(unit), Value::Number(x)) => {
            let x = i18n::integer(x.as_u64().unwrap_or_default());
            if unit.is_empty() {
                x
            } else {
                format!("{x} {}", t(unit))
            }
        }
        (Kind::Text, v) if n.key == "language" => language(v.as_str()),
        (Kind::Text, Value::String(s)) if n.key == "theme" => theme(s),
        // A secret is never shown, only that there is one.
        (Kind::Secret, v) if empty(v) => none(),
        (Kind::Secret, Value::Array(a)) => entries(a.len()),
        (Kind::Secret, Value::String(s)) if n.key == "archive_passwords" => {
            entries(s.lines().count())
        }
        // i18n: settings read from a file: a password or a key is set (it isn't shown)
        (Kind::Secret, _) => t("Set").to_owned(),
        (_, v) if empty(v) => none(),
        (_, Value::String(s)) => i18n::ltr(&s.split_whitespace().collect::<Vec<_>>().join(" ")),
        (_, Value::Array(a)) => {
            let texts: Vec<String> = a.iter().filter_map(Value::as_str).map(i18n::ltr).collect();
            if texts.len() == a.len() && a.len() <= 3 {
                let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
                crate::regional::list(&texts)
            } else {
                entries(a.len())
            }
        }
        (_, v) => v.to_string(),
    }
}

fn entries(n: usize) -> String {
    // i18n: settings read from a file: how many entries a list has (servers, sites, categories)
    tn(n as u64, "{n} entry", "{n} entries")
}

fn language(code: Option<&str>) -> String {
    match code {
        // i18n: settings read from a file: DDM's language follows the system's
        None => t("The system's language").to_owned(),
        Some(code) => i18n::languages()
            .into_iter()
            .find(|(_, c, _)| *c == code)
            .map_or(code, |(_, _, name)| name)
            .to_owned(),
    }
}

/// A theme by its id, as a name: a shipped one's as View → Theme writes it.
fn theme(id: &str) -> String {
    let name = id.replace('-', " ");
    let mut letters = name.chars();
    let name: String = match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => return t("None").to_owned(),
    };
    t(&name).to_owned()
}

/// "Written by DDM 2.5.0.": where a file comes from.
pub fn origin(file: &File) -> Option<String> {
    (!file.version.is_empty()).then(|| {
        fmt(
            // i18n: Tasks → Import → DDM settings: the version of DDM that wrote the file; {version} like "2.5.0"
            t("Written by DDM {version}."),
            &[("version", &i18n::ltr(&file.version))],
        )
    })
}

#[cfg(test)]
mod tests;
