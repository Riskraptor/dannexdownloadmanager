//! eD2k links on Linux and macOS (opt-in from Options → eD2k), as magnet links are
//! (`torrent_assoc`): who opens them now, and DDM made what opens them when the person asks
//! (Linux: the desktop's MIME default for DDM's desktop entry, which lists the type). macOS hands
//! a link to an app as an Apple event, which DDM's window library doesn't pass on yet: not
//! offered there, and Options → eD2k says so.

use std::process::Command;

use super::torrent_assoc::{DESKTOP_ENTRY, ED2K_MIME, holder, home_entry, release_mimes};

/// Who opens eD2k links now; None on macOS (not offered there).
pub fn ed2k_holder() -> Option<crate::assoc::Holder> {
    if cfg!(target_os = "macos") {
        return None;
    }
    Some(holder(ED2K_MIME))
}

/// Make DDM what opens eD2k links, as the person asked.
pub fn offer_ed2k() -> crate::assoc::Offered {
    if crate::offscreen() {
        tracing::info!("ed2k association: off-screen, not written");
        return crate::assoc::Offered::NotWritten;
    }
    if cfg!(target_os = "macos") {
        return crate::assoc::Offered::Unsupported;
    }
    let Ok(exe) = std::env::current_exe() else {
        return crate::assoc::Offered::NotWritten;
    };
    if !home_entry(&exe) {
        return crate::assoc::Offered::NotWritten;
    }
    let done = Command::new("xdg-mime")
        .args(["default", DESKTOP_ENTRY, ED2K_MIME])
        .status()
        .is_ok_and(|s| s.success());
    if done {
        crate::assoc::Offered::Done
    } else {
        crate::assoc::Offered::NotWritten
    }
}

/// Stop DDM being what opens eD2k links: its line leaves the person's `mimeapps.list`.
pub fn release_ed2k() {
    release_mimes(&[ED2K_MIME]);
}

/// At start, with the setting on: DDM's desktop entry follows its program (the torrents' does
/// it: one entry lists every type).
pub fn follow_ed2k() {
    super::torrent_assoc::follow_torrents();
}

#[cfg(all(test, target_os = "linux"))]
mod ed2k_assoc_tests {
    use super::super::torrent_assoc::without_ddm_for;
    use super::*;

    /// Turning it off takes DDM's eD2k line out of mimeapps.list, and leaves its torrents' and
    /// other apps' lines.
    #[test]
    fn turning_it_off_leaves_the_torrents_lines() {
        let before = "[Default Applications]\nx-scheme-handler/ed2k=dannexdownloadmanager.desktop;\n\
                      x-scheme-handler/magnet=dannexdownloadmanager.desktop\n";
        assert_eq!(
            without_ddm_for(before, &[ED2K_MIME]),
            "[Default Applications]\nx-scheme-handler/magnet=dannexdownloadmanager.desktop\n"
        );
    }
}
