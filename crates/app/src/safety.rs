//! Safe by default (beyond IDM). Every downloaded file carries where it came from, as browsers
//! mark theirs (`motw`: Windows' Mark of the Web, macOS' quarantine, Linux's origin attribute);
//! every finished file gets its SHA-256 (`hash`, File Properties shows it with Copy and "Check on
//! VirusTotal"), and what its bytes say it is (`sniff`: a program named as a video is told
//! plainly). With the user's own free VirusTotal key and Options' switch, programs and archives
//! are looked up by their hash (`vt`; nothing else ever leaves the computer). A program that is
//! flagged, in disguise or from an unusual source gets a short warning before it opens, with
//! "Open anyway" (`risk`, `gate`, `warn`).
//!
//! The checks run beside the window, one file at a time, at low priority (`worker`); the window
//! takes their answers into the downloads' [`Facts`] (app/safety.rs). Nothing waits for them: a
//! download completes and a clean file opens as before.

mod gate;
mod hash;
mod hub;
mod motw;
mod props;
mod risk;
mod sniff;
#[cfg(test)]
mod tests;
mod vt;
mod warn;
mod words;
mod worker;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

pub use self::gate::{Held, flagged as gate_flagged, hold, set as gate_set, take_held};
pub use self::hash::{Midstate, Stamp, hex};
pub use self::hub::Hub;
#[cfg(target_os = "macos")]
pub use self::motw::where_froms;
#[cfg(windows)]
pub use self::motw::zone_identifier;
pub use self::motw::{marked_from, on as marks_on};
pub use self::props::{LABELS as PROPS_LABELS, ROWS_H as PROPS_ROWS_H, rows as props_rows};
pub use self::risk::{Reason, Warning};
pub use self::sniff::{Content, Mismatch};
pub use self::vt::{Status as VtStatus, Vt};
pub use self::warn::WarnDialog;
pub use self::words::{Tone, disguise_text, short_hash, status_note, summary, warning_text};
pub use self::worker::{Job, Update, progress, queued};

pub(crate) use self::vt::{JOIN as VT_JOIN, key_ok as vt_key_ok, page as vt_page};

/// What DDM learned about a finished download's file (saved with the list, `Item::safety`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facts {
    /// Its SHA-256, lowercase hex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// The file the hash is of (a hash under way: the file it began on).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stamp: Option<Stamp>,
    /// A hash cut short (DDM closed): where it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partial: Option<Midstate>,
    /// What its bytes say it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<Content>,
    /// Its content isn't what its name says (or a file's in it, for a folder download).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mismatch: Option<Mismatch>,
    /// VirusTotal's answer about its hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vt: Option<Vt>,
    /// A folder download (a torrent's, a gallery's): no one hash, its programs and archives
    /// checked one by one (`inner`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folder: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inner: Vec<Inner>,
    /// "Open anyway" was chosen: it opens without a word since.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub trusted: bool,
}

/// One program or archive of a folder download (a torrent's, a gallery's).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inner {
    /// From the folder.
    pub path: PathBuf,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vt: Option<Vt>,
}

impl Facts {
    /// A folder download's file that VirusTotal's engines flag.
    pub fn flagged_inner(&self) -> Option<&Inner> {
        self.inner
            .iter()
            .find(|i| i.vt.is_some_and(|v| v.flagged()))
    }
}

/// The warnings before opening download `item`'s files: its own file's, or for a folder the
/// files in it that are flagged or in disguise. None once "Open anyway" was chosen.
pub fn warnings(item: &crate::model::Item) -> Vec<(PathBuf, Warning)> {
    let Some(f) = item.safety.as_ref().filter(|f| !f.trusted) else {
        return Vec::new();
    };
    if f.folder {
        let mut out: Vec<(PathBuf, Warning)> = f
            .inner
            .iter()
            .filter_map(|i| {
                let v = i.vt.filter(|v| v.flagged())?;
                Some((
                    item.dest.join(&i.path),
                    Warning::Flagged {
                        malicious: v.malicious,
                        of: v.of,
                    },
                ))
            })
            .collect();
        if let Some(m) = f.mismatch.as_ref().filter(|m| m.is_danger())
            && let Some(file) = &m.file
        {
            out.push((
                item.dest.join(file),
                Warning::Disguised {
                    real: m.real,
                    ext: m.ext.clone(),
                },
            ));
        }
        return out;
    }
    risk::warning(&item.file_name, &item.url, f)
        .map(|w| vec![(item.dest.clone(), w)])
        .unwrap_or_default()
}

/// Whether VirusTotal is looked up as programs and archives finish (Options: switch and key).
static VT_ON: AtomicBool = AtomicBool::new(false);

pub fn vt_on() -> bool {
    VT_ON.load(Ordering::Relaxed)
}

/// Whether download `name` is looked up on VirusTotal by itself, as its facts stand.
pub fn vt_wanted(name: &str, facts: &Facts) -> bool {
    vt_on() && risk::worth_asking(name, facts.content)
}

/// The automatic check's state (a refused key, no network).
pub fn vt_status() -> VtStatus {
    vt::status()
}

/// Downloads whose hash File Properties asks for (finished before DDM hashed every file).
static WANTED: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());

/// File Properties of a finished download without a hash: hash it now.
pub fn want(id: u64) {
    let mut w = WANTED.lock().unwrap();
    if !w.contains(&id) {
        w.push(id);
    }
}

pub(crate) fn take_wanted() -> Vec<u64> {
    std::mem::take(&mut *WANTED.lock().unwrap())
}

/// While downloads run the hashes leave them the disk: at most `hash::BUSY_CAP` a second.
pub(crate) fn downloads_running(busy: bool) {
    hash::set_cap(if busy { hash::BUSY_CAP } else { 0 });
}

/// The checks' thread at the system's lowest priority for background work: on Windows its disk
/// and processor priority (background mode), on macOS the background band (both), on Linux
/// its processor priority (the disk is shared through the rate cap, `hash::BUSY_CAP`).
fn lower_priority() {
    #[cfg(windows)]
    crate::win32::background_thread();
    #[cfg(unix)]
    crate::unix::background_thread();
}
