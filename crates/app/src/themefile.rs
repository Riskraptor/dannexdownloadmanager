//! Theme files (#45): TOML or JSON in the data folder's `themes` folder, read into a
//! [`Theme`](crate::palette::Theme). A file names only what it changes; the rest comes from the
//! theme it `inherits` (a built-in's id or another file's name; the classic look by default).
//!
//! ```toml
//! name = "My theme"
//! inherits = "classic"
//! icons = "mono"            # color | mono | accent
//!
//! [sizes]
//! radius = 4
//!
//! [colors]                  # both variants
//! accent = "#2f7d32"
//!
//! [light]                   # the light variant only
//! window = "#f3f3f3"
//!
//! [dark]                    # the dark variant only
//! window = "#202020"
//! "segments.done" = "#3fa864"   # one colour, or a list of 13 (top to bottom)
//! ```
//!
//! Unknown keys and values that can't be read are skipped and reported as warnings, so a file
//! written for a newer DDM still loads; a file that isn't TOML or JSON is an error.
//!
//! A Base16 scheme (`.yaml`, `.yml`) and pywal's `colors.json` are themes too: `crate::schemes`
//! reads them into the same value tree, on the classic look. pywal's own file, where `wal`
//! writes it, is the theme `pywal`, read again when `wal` changes it ([`pywal_changed`]).

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::palette::{self, IconStyle, Palette, Theme};

mod add;
mod export;
mod parse;
#[cfg(test)]
mod tests;

pub use self::add::*;
pub use self::export::*;
pub use self::parse::*;

/// A theme read from a file, with what in it was skipped.
#[derive(Debug)]
pub struct Loaded {
    pub theme: Theme,
    pub warnings: Vec<String>,
}

/// Where theme files are: the data folder's `themes` (portable copies' next to the program,
/// `MDM_DATA_DIR`'s in tests). None when there is no data folder (built-ins only).
pub fn dir() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("themes"))
}

/// A theme the user can pick: a built-in, or a file in [`dir`].
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    /// The file, for a theme from one.
    pub path: Option<PathBuf>,
}

/// The built-in themes, then pywal's colours when `wal` has written them, then the theme files
/// in [`dir`] (by name), each once: a file named as a built-in is skipped (the built-in keeps
/// its id).
pub fn list() -> Vec<Entry> {
    let mut out: Vec<Entry> = palette::builtins()
        .iter()
        .map(|t| Entry {
            id: t.id.to_string(),
            name: t.name.to_string(),
            path: None,
        })
        .collect();
    let mut files: Vec<(String, PathBuf)> = dir()
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            // A theme in a folder of its own (`<id>/theme.toml`, with its icons beside it).
            if path.is_dir() {
                let file = folder_file(&path)?;
                return Some((path.file_name()?.to_str()?.to_owned(), file));
            }
            let id = theme_id(&path)?;
            Some((id, path))
        })
        .collect();
    files.sort();
    // pywal's colours where `wal` keeps them, unless a file of the folder takes the name.
    if let Some(wal) = pywal_file().filter(|p| p.is_file())
        && !files.iter().any(|(id, _)| id == PYWAL)
    {
        out.push(Entry {
            id: PYWAL.into(),
            name: PYWAL.into(),
            path: Some(wal),
        });
    }
    for (id, path) in files {
        // Built-ins keep their ids (Native too, which is made, not read).
        if out.iter().any(|e| e.id == id) || id == "native" {
            continue;
        }
        // The name the file gives itself, else its file name.
        let name = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| read_value(&path, &t).ok())
            .and_then(|(v, _)| v.get("name").and_then(Value::as_str).map(str::to_owned))
            .unwrap_or_else(|| id.clone());
        out.push(Entry {
            id,
            name,
            path: Some(path),
        });
    }
    out
}

/// When the themes folder last changed (a file added, removed or renamed); None without one.
pub fn changed() -> Option<std::time::SystemTime> {
    std::fs::metadata(dir()?).ok()?.modified().ok()
}

/// A theme folder's file: `theme.toml` or `theme.json`.
fn folder_file(dir: &Path) -> Option<PathBuf> {
    ["theme.toml", "theme.json"]
        .iter()
        .map(|f| dir.join(f))
        .find(|p| p.is_file())
}

/// The file kinds a theme can be: DDM's own (TOML, JSON, pywal's JSON too) and Base16's YAML.
const EXTENSIONS: [&str; 4] = ["toml", "json", "yaml", "yml"];

/// A theme file's id: its name without its extension ([`EXTENSIONS`]); None for any other file.
fn theme_id(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !EXTENSIONS.contains(&ext.as_str()) {
        return None;
    }
    Some(path.file_stem()?.to_str()?.to_owned())
}

/// The theme of pywal's own colours (`wal`'s `colors.json`).
pub const PYWAL: &str = "pywal";

/// Where pywal writes its colours, as pywal itself finds its cache: `$PYWAL_CACHE_DIR`, else
/// `$XDG_CACHE_HOME/wal`, else `.cache/wal` in the home folder (`$HOME`, else the user's
/// profile folder: `%USERPROFILE%\.cache\wal` on Windows, where winwal writes it too).
pub fn pywal_file() -> Option<PathBuf> {
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let dir = var("PYWAL_CACHE_DIR")
        .or_else(|| var("XDG_CACHE_HOME").map(|c| c.join("wal")))
        .or_else(|| {
            var("HOME")
                .or_else(dirs::home_dir)
                .map(|h| h.join(".cache").join("wal"))
        })?;
    Some(dir.join("colors.json"))
}

/// The file's time and size: what says it was written again.
type Stamp = (Option<std::time::SystemTime>, u64);

/// pywal's file as last read for the active theme, with its stamp then: None when the active
/// theme isn't made from it.
static PYWAL_READ: std::sync::Mutex<Option<(PathBuf, Stamp)>> = std::sync::Mutex::new(None);

fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::metadata(path).ok();
    (
        meta.as_ref().and_then(|m| m.modified().ok()),
        meta.map_or(0, |m| m.len()),
    )
}

/// The active theme stops following pywal's file (a theme is being chosen).
pub fn forget_pywal() {
    *PYWAL_READ.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// pywal's file as it is now taken as seen: a file that didn't read is read again only once it
/// is written again.
pub fn pywal_seen() {
    if let Some((path, seen)) = PYWAL_READ
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
    {
        *seen = stamp(path);
    }
}

/// True when the active theme is made from pywal's file and `wal` has written it since (its
/// time or size changed): one look at the file's details, on the main loop's 2-second check.
pub fn pywal_changed() -> bool {
    let read = PYWAL_READ.lock().unwrap_or_else(|e| e.into_inner());
    read.as_ref()
        .is_some_and(|(path, seen)| stamp(path) != *seen)
}

/// The theme with this id: a built-in, or the file of that name in [`dir`].
pub fn load(id: &str) -> Result<Loaded, String> {
    let folder = dir().unwrap_or_default();
    load_in(&folder, id, 0)
}

/// The theme in this file (the themes it inherits from beside it).
pub fn load_file(path: &Path) -> Result<Loaded, String> {
    let id =
        theme_id(path).ok_or_else(|| format!("{}: not a .toml or .json file", path.display()))?;
    load_in(path.parent().unwrap_or(Path::new(".")), &id, 0)
}

/// [`load`] from `folder`, `depth` themes down an `inherits` chain.
fn load_in(folder: &Path, id: &str, depth: usize) -> Result<Loaded, String> {
    if let Some(t) = palette::builtins().into_iter().find(|t| t.id == id) {
        return Ok(Loaded {
            theme: t.clone(),
            warnings: Vec::new(),
        });
    }
    if depth > 8 {
        return Err(format!("{id}: too many themes inherit one another"));
    }
    let own = folder.join(id);
    let found = EXTENSIONS
        .iter()
        .map(|ext| folder.join(format!("{id}.{ext}")))
        .find(|p| p.is_file())
        .or_else(|| folder_file(&own));
    // pywal's colours where `wal` writes them, when no file in the folder has the name.
    let wal = if found.is_none() && id == PYWAL {
        pywal_file().filter(|p| p.is_file())
    } else {
        None
    };
    let path = found
        .or_else(|| wal.clone())
        .ok_or_else(|| format!("{id}: no such theme"))?;
    // Its stamp from before it is read: a write while it was read is seen at the next check.
    let before = wal.as_deref().map(stamp);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (value, mut warnings) = read_value(&path, &text)?;
    let mut loaded = parse(id, &value, |base| load_in(folder, base, depth + 1))?;
    warnings.append(&mut loaded.warnings);
    loaded.warnings = warnings;
    // Followed from now on: read again when `wal` writes it.
    if let (Some(wal), Some(seen)) = (wal, before) {
        *PYWAL_READ.lock().unwrap_or_else(|e| e.into_inner()) = Some((wal, seen));
    }
    // A theme folder's own icons (`<id>/icons/16`, `24`), unless the file names a set.
    let icons = own.join("icons");
    if value.get("icon-set").is_none() && icons.is_dir() {
        let mono = value
            .get("icon-mono")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if crate::themeicons::load_folder(id, &icons, mono) {
            loaded.theme.icon_set = Some(id.to_owned().into());
        } else {
            loaded
                .warnings
                .push("icons: no icon DDM knows in the folder".into());
        }
    }
    Ok(loaded)
}

/// A file's contents as one value tree: TOML, JSON for a `.json` file (pywal's colours made a
/// theme's), a Base16 scheme made a theme's for a `.yaml` or `.yml` one; with what reading a
/// scheme changed (its contrast).
fn read_value(path: &Path, text: &str) -> Result<(Value, Vec<String>), String> {
    let at = |e: String| format!("{}: {e}", path.display());
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "json" => {
            let v: Value = serde_json::from_str(text).map_err(|e| at(e.to_string()))?;
            if crate::schemes::is_pywal(&v) {
                crate::schemes::pywal_theme(&v).map_err(at)
            } else {
                Ok((v, Vec::new()))
            }
        }
        "yaml" | "yml" => {
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            crate::schemes::base16_theme(text, stem).map_err(at)
        }
        _ => toml::from_str(text)
            .map(|v| (v, Vec::new()))
            .map_err(|e| at(e.to_string())),
    }
}
