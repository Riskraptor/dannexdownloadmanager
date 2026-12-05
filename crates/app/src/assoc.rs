//! Who opens .torrent files and magnet links, and DDM made the one when the person asks (Torrent
//! settings, D-018: off by default). Each system's own way (`win32::torrent_assoc`: Windows'
//! Default apps; `unix::torrent_assoc`: the desktop's MIME defaults; macOS: not yet). Another
//! client that holds them is named in Torrent settings and keeps them: DDM never takes them back
//! unasked, at its start or ever. eD2k links are the same, from Options → eD2k (`*_ed2k`;
//! `win32::ed2k_assoc`, `unix::ed2k_assoc`).

/// The program that opens one type now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Holder {
    /// A DDM (this copy or another).
    pub ours: bool,
    /// Its name for people; None: nothing opens it.
    pub name: Option<String>,
}

/// Who opens .torrent files and magnet links now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Holders {
    pub torrent: Holder,
    pub magnet: Holder,
}

/// What asking the system came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offered {
    /// DDM opens them now.
    Done,
    /// The system's own settings were opened on DDM, where the person makes it the default (a
    /// choice Windows protects from programs).
    Settings,
    /// Nothing was written (a test copy, or the system refused).
    NotWritten,
    /// Not possible on this system (macOS).
    Unsupported,
}

/// Who opens them now (None: this system can't say, macOS). Reads the system's settings: off
/// the window's thread (Linux asks `xdg-mime`).
pub fn holders() -> Option<Holders> {
    #[cfg(windows)]
    return Some(crate::win32::torrent_holders());
    #[cfg(unix)]
    return crate::unix::torrent_holders();
    #[allow(unreachable_code)]
    None
}

/// Make DDM what opens them, as the person asked.
pub fn offer() -> Offered {
    #[cfg(windows)]
    return crate::win32::offer_torrents();
    #[cfg(unix)]
    return crate::unix::offer_torrents();
    #[allow(unreachable_code)]
    Offered::Unsupported
}

/// Stop DDM being what opens them (another program's entries stay).
pub fn release() {
    #[cfg(windows)]
    crate::win32::release_torrents();
    #[cfg(unix)]
    crate::unix::release_torrents();
}

/// At start, with the setting on: DDM's own entries follow its program; nothing is claimed.
pub fn follow() {
    #[cfg(windows)]
    crate::win32::follow_torrents();
    #[cfg(unix)]
    crate::unix::follow_torrents();
}

/// Who opens eD2k links now (None: this system can't say, macOS). Off the window's thread.
pub fn ed2k_holder() -> Option<Holder> {
    #[cfg(windows)]
    return Some(crate::win32::ed2k_holder());
    #[cfg(unix)]
    return crate::unix::ed2k_holder();
    #[allow(unreachable_code)]
    None
}

/// Make DDM what opens eD2k links, as the person asked (Options → eD2k).
pub fn offer_ed2k() -> Offered {
    #[cfg(windows)]
    return crate::win32::offer_ed2k();
    #[cfg(unix)]
    return crate::unix::offer_ed2k();
    #[allow(unreachable_code)]
    Offered::Unsupported
}

/// Stop DDM being what opens eD2k links (another program's entries stay).
pub fn release_ed2k() {
    #[cfg(windows)]
    crate::win32::release_ed2k();
    #[cfg(unix)]
    crate::unix::release_ed2k();
}

/// At start, with the eD2k setting on: DDM's own entries follow its program; nothing is claimed.
pub fn follow_ed2k() {
    #[cfg(windows)]
    crate::win32::follow_ed2k();
    #[cfg(unix)]
    crate::unix::follow_ed2k();
}

/// Options → eD2k's line on who opens eD2k links now.
pub fn ed2k_status_line(h: &Holder) -> String {
    if h.ours {
        // i18n: Options → eD2k, under "Open eD2k links with Dannex Download Manager": the system does so now
        return crate::i18n::t("Dannex Download Manager opens them now.").to_owned();
    }
    crate::i18n::fmt(
        // i18n: Options → eD2k: the app that opens eD2k links now; {app} is its name ("eMule", "no app")
        crate::i18n::t("Now: eD2k links open with {app}."),
        &[("app", &name_of(h))],
    )
}

/// The name Torrent settings shows for a holder.
fn name_of(h: &Holder) -> String {
    match &h.name {
        _ if h.ours => "Dannex Download Manager".to_owned(),
        Some(n) => crate::i18n::isolate(n),
        // i18n: Torrent settings: no app opens .torrent files (or magnet links) on this computer
        None => crate::i18n::t("no app").to_owned(),
    }
}

/// Torrent settings' line on who opens them now.
pub fn status_line(h: &Holders) -> String {
    if h.torrent.ours && h.magnet.ours {
        // i18n: Torrent settings, under "Open magnet links and .torrent files with Dannex Download Manager": the system does so now
        return crate::i18n::t("Dannex Download Manager opens them now.").to_owned();
    }
    crate::i18n::fmt(
        // i18n: Torrent settings: who opens each now; {torrent} and {magnet} are apps' names ("µTorrent", "Dannex Download Manager", "no app")
        crate::i18n::t("Now: .torrent files open with {torrent}, magnet links with {magnet}."),
        &[
            ("torrent", &name_of(&h.torrent)),
            ("magnet", &name_of(&h.magnet)),
        ],
    )
}

/// Whether another app holds either.
pub fn another_app(h: &Holders) -> bool {
    [&h.torrent, &h.magnet]
        .iter()
        .any(|x| !x.ours && x.name.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_opens_them_is_said_plainly() {
        let ddm = Holder {
            ours: true,
            name: Some("Dannex Download Manager".into()),
        };
        let other = Holder {
            ours: false,
            name: Some("µTorrent".into()),
        };
        let both = Holders {
            torrent: ddm.clone(),
            magnet: ddm.clone(),
        };
        assert_eq!(
            status_line(&both),
            "Dannex Download Manager opens them now."
        );
        assert!(!another_app(&both));
        let split = Holders {
            torrent: other.clone(),
            magnet: Holder::default(),
        };
        let line = status_line(&split);
        assert!(line.starts_with("Now: .torrent files open with "), "{line}");
        assert!(line.contains("µTorrent") && line.ends_with("magnet links with no app."));
        assert!(another_app(&split));
        assert!(!another_app(&Holders::default()));
        assert_eq!(
            ed2k_status_line(&ddm),
            "Dannex Download Manager opens them now."
        );
        let line = ed2k_status_line(&Holder::default());
        assert_eq!(line, "Now: eD2k links open with no app.");
    }
}
