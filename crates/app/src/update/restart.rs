//! Across the restart: what the closing copy leaves the next start (the version going in, the
//! downloads to continue), the old copy gone in time, the new one waiting for it, and what an
//! update set aside removed.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::{EXIT_GRACE, LOCK_WAIT, folder};

/// What the copy that closes for an update leaves the next start: which version was going in,
/// and the downloads to continue. Written just before the new copy (or the setup) starts.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Pending {
    /// The version being installed.
    pub to: String,
    /// The version that closed for it.
    pub from: String,
    /// Downloads that were running: they continue after the restart.
    #[serde(default)]
    pub resume: Vec<u64>,
    /// The release's page (Download page, after an update that didn't install).
    #[serde(default)]
    pub page: String,
}

/// How the update went, seen by the copy that starts after it.
#[derive(Debug, PartialEq)]
pub enum AfterRestart {
    /// This is the new version.
    Updated,
    /// The old one came back: the update didn't install (the setup stopped, its password
    /// prompt was declined).
    NotUpdated,
    /// Another version altogether (the person installed one by hand meanwhile).
    Other,
}

/// This copy's version, as the copy that starts after an update weighs [`Pending`]: the
/// program's own. Tests (feature `test-update`) whose fake release carries the same program
/// mark the new copy instead (`NEW-COPY.txt` beside it: `NEW-COPY 9.9.9`).
pub fn running_version() -> String {
    #[cfg(feature = "test-update")]
    if let Some(v) = std::env::current_exe()
        .ok()
        .and_then(|e| std::fs::read_to_string(e.with_file_name("NEW-COPY.txt")).ok())
        .and_then(|t| Some(t.strip_prefix("NEW-COPY ")?.trim().to_owned()))
    {
        return v;
    }
    crate::help::VERSION.to_owned()
}

impl Pending {
    pub fn outcome(&self, running: &str) -> AfterRestart {
        if self.to == running {
            AfterRestart::Updated
        } else if self.from == running {
            AfterRestart::NotUpdated
        } else {
            AfterRestart::Other
        }
    }
}

fn pending_path() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("update-pending.json"))
}

/// Leave `p` for the next start.
pub fn write_pending(p: &Pending) {
    if let (Some(path), Ok(json)) = (pending_path(), serde_json::to_vec_pretty(p)) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, json) {
            tracing::warn!("update: couldn't write {}: {e}", path.display());
        }
    }
}

/// What the copy that closed for an update left, taken (once).
pub fn take_pending() -> Option<Pending> {
    let path = pending_path()?;
    let text = std::fs::read(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    serde_json::from_slice(&text).ok()
}

/// [`take_pending`] at the first call of this run, nothing after (the window's every frame
/// asks).
pub fn take_pending_once() -> Option<Pending> {
    static TAKEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if TAKEN.swap(true, Ordering::Relaxed) {
        return None;
    }
    take_pending()
}

/// Forget it: the restart didn't start after all.
pub fn drop_pending() {
    if let Some(path) = pending_path() {
        let _ = std::fs::remove_file(path);
    }
}

/// The old copy, closing for an update, is gone within [`EXIT_GRACE`]: what holds it (a disk
/// that doesn't answer, a stuck helper) can't keep the new version from starting, which waits
/// [`LOCK_WAIT`] for it. The list was saved every few seconds, and each download's resume state.
pub fn exit_watchdog() {
    let _ = std::thread::Builder::new()
        .name("update-exit".into())
        .spawn(|| {
            std::thread::sleep(EXIT_GRACE);
            tracing::warn!(
                "update: still closing after {} s; ending now so the new version can start",
                EXIT_GRACE.as_secs()
            );
            std::process::exit(0);
        });
}

/// The single-instance lock for a copy started by an update (`/updated`): the old copy may
/// still be saving and closing, so it is waited for (up to [`LOCK_WAIT`]).
pub fn lock_after_update() -> Option<std::fs::File> {
    let start = Instant::now();
    loop {
        if let Some(lock) = mdm_ipc::instance_lock() {
            return Some(lock);
        }
        if start.elapsed() > LOCK_WAIT {
            tracing::warn!(
                "update: the old copy still runs after {} s",
                LOCK_WAIT.as_secs()
            );
            return None;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Whether file `name` of the update folder is kept at a start of version `running`: a release
/// file of a newer version (`DannexDownloadManager-<version>-…`, whole or in part) is, for the
/// next Update now to take without a second download; the rest goes.
pub fn kept_for_retry(name: &str, running: &str) -> bool {
    name.strip_prefix("DannexDownloadManager-")
        .and_then(|rest| rest.split('-').next())
        .is_some_and(|version| crate::help::newer(version, running))
}

/// At start, once this is the running copy: an update cut off half-way is put back; what one set
/// aside (the old programs, a Mac's old app, a stage left half-way) is removed, and its
/// downloaded files but those of a newer version ([`kept_for_retry`]).
pub fn tidy() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if let Some(dir) = exe.parent() {
        // The old files an update cut off half-way set aside go back before the rest goes.
        if super::cut::put_back(dir) {
            mdm_tools::update::remove_old(dir);
        }
        #[cfg(windows)]
        right_version(dir);
    }
    if let Some(bundle) = mdm_tools::update::app_bundle(&exe) {
        let _ = std::fs::remove_dir_all(bundle.with_extension("app.old"));
        let _ = std::fs::remove_dir_all(bundle.with_extension("app.new"));
    }
    if let Some(dir) = folder() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if kept_for_retry(&name, crate::help::VERSION) {
                continue;
            }
            let path = entry.path();
            let _ = if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
        }
    }
}

/// Windows' list of installed apps names the version that runs (a setup ended before its last
/// steps leaves the former one there): for this user's own installed copy.
#[cfg(windows)]
fn right_version(dir: &std::path::Path) {
    use mdm_tools::update::Install;
    if crate::offscreen() || Install::detect() != Install::Installer {
        return;
    }
    let entries = crate::win32::installed();
    if super::installed::outdated(dir, &entries, crate::help::VERSION) {
        tracing::info!("installed apps: another version was listed ({entries:?}); put right");
        crate::win32::set_installed_version(crate::help::VERSION);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The copy that starts after an update knows how it went: the new version, or the old one
    /// back (the setup stopped); the downloads it was running continue either way.
    #[test]
    fn the_next_start_knows_how_the_update_went() {
        let p = Pending {
            to: "9.9.9".into(),
            from: "2.0.1".into(),
            resume: vec![3, 7],
            page: "https://x/r".into(),
        };
        assert_eq!(p.outcome("9.9.9"), AfterRestart::Updated);
        assert_eq!(p.outcome("2.0.1"), AfterRestart::NotUpdated);
        assert_eq!(p.outcome("3.0.0"), AfterRestart::Other);
        let back: Pending = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(back, p);
        // Written by an older copy without the newer fields: still read.
        let old: Pending = serde_json::from_str(r#"{"to":"9.9.9","from":"2.0.1"}"#).unwrap();
        assert!(old.resume.is_empty());
        // The old copy is gone before the new one stops waiting for it.
        assert!(LOCK_WAIT > EXIT_GRACE + Duration::from_secs(10));
    }

    /// The update folder keeps a newer version's file for the next try, and nothing else.
    #[test]
    fn a_newer_versions_file_is_kept_for_the_next_try() {
        for (name, kept) in [
            ("DannexDownloadManager-9.9.9-setup.exe", true),
            ("DannexDownloadManager-9.9.9-portable.zip.download", true),
            (
                "DannexDownloadManager-9.9.9-x64.zip.download.ddm.part",
                true,
            ),
            ("DannexDownloadManager-2.0.1-setup.exe", false),
            ("DannexDownloadManager-1.0.0-setup.exe", false),
            ("unpacked", false),
            ("mount", false),
        ] {
            assert_eq!(kept_for_retry(name, "2.0.1"), kept, "{name}");
        }
    }
}
