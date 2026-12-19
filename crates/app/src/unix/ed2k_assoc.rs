//! eD2k links on Linux and macOS (opt-in from Options → eD2k), as magnet links are
//! (`torrent_assoc`): who opens them now, and DDM made what opens them when the person asks
//! (Linux: the desktop's MIME default for DDM's desktop entry, which lists the type; macOS:
//! Launch Services' default for the scheme, `open_events`).

use super::torrent_assoc::{ED2K_MIME, release_mimes};

/// Who opens eD2k links now.
pub fn ed2k_holder() -> Option<crate::assoc::Holder> {
    #[cfg(target_os = "macos")]
    let now = super::open_events::mac_ed2k_holder();
    #[cfg(not(target_os = "macos"))]
    let now = super::torrent_assoc::holder(ED2K_MIME);
    Some(now)
}

/// Make DDM what opens eD2k links, as the person asked.
pub fn offer_ed2k() -> crate::assoc::Offered {
    if crate::offscreen() {
        tracing::info!("ed2k association: off-screen, not written");
        return crate::assoc::Offered::NotWritten;
    }
    #[cfg(target_os = "macos")]
    {
        super::open_events::mac_offer_ed2k()
    }
    #[cfg(not(target_os = "macos"))]
    {
        super::torrent_assoc::offer_mimes(&[ED2K_MIME])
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
