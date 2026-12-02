//! What happens to a finished download's file after it is downloaded (beyond IDM): converted
//! (MP3, M4A, an MP4 any phone plays, a smaller video; `mdm_tools::convert` with DDM's ffmpeg),
//! sent to the paired phone (the remote control's page offers it) or into a cloud service's
//! synced folder on this computer (OneDrive, Google Drive, Dropbox, iCloud Drive: their own
//! app uploads it). By hand from the list's right-click menu, or by itself when a download of a
//! category (or one download, chosen before it finished) completes.
//!
//! - [`rules`]: the choices (per category, per download) kept in the settings.
//! - [`cloud`]: the cloud services' folders found on this computer.
//! - [`copy`]: a file copied or moved into a folder, never half under its final name.
//! - [`jobs`]: the work in the background, one conversion and one copy at a time, and what the
//!   list shows of it ("Converting 45%").
//! - [`window`]: Convert and send → Automatically..., the rules per category.
//!
//! The app's side (the menu, the commands, what a finished job changes in the list) is
//! `app/after_cmds.rs`.

pub mod cloud;
pub mod copy;
pub mod jobs;
pub mod rules;
pub mod window;

pub use jobs::Jobs;
pub use rules::{Dest, Rules};

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use mdm_tools::convert::Target;

/// The app's part of it: the work, the cloud folders found, the rules window open, and the
/// downloads a folder is being picked for (Send to → Other folder...).
#[derive(Default)]
pub struct After {
    pub jobs: Jobs,
    pub clouds: cloud::Finder,
    pub window: Option<window::RulesWindow>,
    pub picking_for: Vec<u64>,
}

/// What the list's Status column shows of the work, by download, as last published
/// ([`publish`]): the list makes its rows without the app at hand.
static SHOWN: LazyLock<Mutex<HashMap<u64, String>>> = LazyLock::new(Default::default);

/// Download `id`'s status while work is done on it ("Converting 45%").
pub fn status(id: u64) -> Option<String> {
    SHOWN.lock().ok()?.get(&id).cloned()
}

/// Publish `jobs`' statuses for [`status`] (only the downloads it works on: a list of
/// thousands costs nothing).
pub fn publish(jobs: &Jobs) {
    let shown: HashMap<u64, String> = jobs
        .ids()
        .into_iter()
        .filter_map(|id| jobs.status(id).map(|s| (id, s)))
        .collect();
    if let Ok(mut s) = SHOWN.lock() {
        *s = shown;
    }
}

/// Tests only: files "moved to the Recycle Bin" go into this folder instead (as
/// `extractq`'s), so a test never fills the real Recycle Bin or Trash.
const TEST_TRASH: &str = "MDM_TEST_TRASH_DIR";

/// Move `file` to the Recycle Bin (the Trash).
pub fn to_trash(file: &std::path::Path) -> bool {
    let files = [file.to_path_buf()];
    if let Some(dir) = std::env::var_os(TEST_TRASH).filter(|d| !d.is_empty()) {
        let dir = PathBuf::from(dir);
        let name = file.file_name().unwrap_or_default();
        return std::fs::create_dir_all(&dir).is_ok()
            && std::fs::rename(file, dir.join(name)).is_ok();
    }
    #[cfg(windows)]
    return crate::win32::to_recycle_bin(&files);
    #[cfg(unix)]
    return crate::unix::to_trash(&files);
}

/// The list's right-click commands (`Cmd::After`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    /// Convert to: a finished file now; one still downloading once it finishes (again: not).
    Convert(Target),
    /// Send to: the phone, a cloud folder, or a folder to pick (`Dest::Folder` once picked).
    Send(SendTo),
    /// Convert to → Keep the original (a check item).
    KeepOriginal,
    /// Send to → Move instead of copying (a check item).
    CloudMove,
    /// Automatically...: the rules per category.
    Rules,
    /// Stop what runs for it (a conversion, a copy).
    Stop,
}

/// Where Send to sends, as the menu names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SendTo {
    Phone,
    /// One paired phone alone, by its place in the remote control's list (its outbox).
    PhoneNo(u8),
    Cloud(cloud::Service),
    /// Another folder, picked then.
    Folder,
}

/// Files a conversion takes: video and sound, by their names (the conversion itself reads
/// what they hold).
pub fn media_name(name: &str) -> bool {
    const MEDIA: [&str; 24] = [
        "mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "flv", "ts", "m2ts", "mpg", "mpeg",
        "3gp", "ogv", "mp3", "m4a", "aac", "opus", "ogg", "flac", "wav", "wma", "weba", "mka",
    ];
    std::path::Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|e| MEDIA.contains(&e.as_str()))
}

/// Sound only, by name: the video targets don't apply.
pub fn sound_name(name: &str) -> bool {
    const SOUND: [&str; 10] = [
        "mp3", "m4a", "aac", "opus", "ogg", "flac", "wav", "wma", "weba", "mka",
    ];
    std::path::Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|e| SOUND.contains(&e.as_str()))
}

/// A target's words in menus and lists (English keys of the catalog).
pub fn target_label(t: Target) -> &'static str {
    match t {
        // i18n: Convert to: an MP3 at 320 kilobits per second (the best MP3)
        Target::Mp3(320) => crate::i18n::mark("MP3 · 320 kbps"),
        // i18n: Convert to: an MP3 at 192 kilobits per second
        Target::Mp3(192) => crate::i18n::mark("MP3 · 192 kbps"),
        // i18n: Convert to: an MP3 at 128 kilobits per second (small)
        Target::Mp3(_) => crate::i18n::mark("MP3 · 128 kbps"),
        // i18n: Convert to: the sound alone, as an .m4a file (AAC)
        Target::M4a => crate::i18n::mark("M4A (sound only)"),
        // i18n: Convert to: an MP4 video every phone plays (H.264 and AAC, up to 1080p)
        Target::Phone => crate::i18n::mark("MP4 for phones"),
        // i18n: Convert to: the same video made smaller (720p, a lower quality)
        Target::Smaller => crate::i18n::mark("Smaller video"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_by_name() {
        assert!(media_name("a.MKV") && media_name("x.mp3"));
        assert!(!media_name("a.zip") && !media_name("mp4"));
        assert!(sound_name("song.flac") && !sound_name("clip.mp4"));
        for t in Target::all() {
            assert!(!target_label(t).is_empty());
        }
    }
}
