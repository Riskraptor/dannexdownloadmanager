//! `/exit` without the command channel: the name of the Windows event the running app waits on
//! (crates/app win32 `listen_for_exit`), which `/exit` and the Windows setup set.

use std::path::Path;

use super::{DATA_DIR, data_dir, env_var_os, portable_dir};

/// Whether the data folder was given rather than the profile's ([`data_dir`]): on the command
/// line (`--data`), by `DDM_DATA_DIR`, or by portable mode.
fn data_dir_given() -> bool {
    DATA_DIR.get().is_some() || env_var_os("DATA_DIR").is_some() || portable_dir().is_some()
}

/// The name of the Windows event the running app waits on for `/exit` (crates/app win32
/// `listen_for_exit`). `/exit` sets it, so it reaches the app without the command channel's
/// ipc.json: Windows keeps that file apart for a program started from a packaged (MSIX) app,
/// which sees the copy it wrote itself, and an administrator's setup has a profile of its own.
/// Named objects are shared by every program of the session.
///
/// One per running copy: by its data folder when one was given (a second copy with a list of
/// its own, every test's copy), else by the program's own path (the installed DDM: the same name
/// for the user's `/exit` and for an administrator's uninstaller). None when neither is known.
pub fn exit_signal_name() -> Option<String> {
    let key = if data_dir_given() {
        data_dir()?
    } else {
        std::env::current_exe().ok()?
    };
    Some(signal_name(&key))
}

/// [`exit_signal_name`] for the folder or program `key`: the same for any spelling Windows takes
/// as the same path (case, slashes, a link to it), in the session's namespace (`Local\`).
fn signal_name(key: &Path) -> String {
    let real = std::fs::canonicalize(key).unwrap_or_else(|_| key.to_path_buf());
    let text = real.to_string_lossy();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let text = text
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase();
    format!(
        "Local\\DannexDownloadManager.Exit.{:016x}",
        fnv1a(text.as_bytes())
    )
}

/// FNV-1a, 64 bits: the same in every process and every build (std's hasher has per-process
/// keys).
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The exit signal's name is the same in the app and in `/exit` for any spelling of the same
    /// place, and differs between two places: a test's copy (its own data folder) never takes
    /// the exit meant for another copy, nor for the user's DDM.
    #[test]
    fn the_exit_signal_is_named_by_its_place() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        let dir = std::env::temp_dir().join(format!("ddm-exit-name-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let name = signal_name(&dir);
        assert!(
            name.starts_with("Local\\DannexDownloadManager.Exit."),
            "{name}"
        );
        assert_eq!(name.len(), "Local\\DannexDownloadManager.Exit.".len() + 16);
        // A trailing separator, as a person may type DDM_DATA_DIR.
        let mut slash = dir.clone().into_os_string();
        slash.push(std::path::MAIN_SEPARATOR_STR);
        assert_eq!(signal_name(std::path::Path::new(&slash)), name);
        #[cfg(windows)]
        {
            let upper = dir.to_string_lossy().to_uppercase();
            assert_eq!(signal_name(std::path::Path::new(&upper)), name, "case");
            let forward = dir.to_string_lossy().replace('\\', "/");
            assert_eq!(signal_name(std::path::Path::new(&forward)), name, "slashes");
        }
        // Not there (yet): the name still comes from the path as given.
        let missing = dir.join("not-there");
        assert_ne!(signal_name(&missing), name);
        assert_eq!(signal_name(&missing), signal_name(&missing));
        let other = std::env::temp_dir().join(format!("ddm-exit-other-{}", std::process::id()));
        std::fs::create_dir_all(&other).unwrap();
        assert_ne!(signal_name(&other), name);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&other);
        // This process has a name too (its program, or the data folder a test run gave it).
        assert!(exit_signal_name().is_some());
    }
}
