//! .torrent files and magnet links on Linux and macOS (D-018, opt-in): who opens them now, and
//! DDM made what opens them when the person asks. Linux: the desktop's MIME defaults (xdg-mime),
//! for the desktop entry the packages install, or one written in the home folder for the
//! AppImage and the tar.gz; the person's ask (Torrent settings) is all it takes there. Nothing is
//! taken back unasked: at each start only DDM's own desktop entry follows its program. macOS:
//! Launch Services' defaults for the app (`open_events`, which receives what it opens).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// The desktop entry that opens them (the packages', tools/installer/build-linux.sh).
pub const DESKTOP_ENTRY: &str = "dannexdownloadmanager.desktop";
/// The two types, as the desktop names them.
pub const TORRENT_MIME: &str = "application/x-bittorrent";
pub const MAGNET_MIME: &str = "x-scheme-handler/magnet";
/// eD2k links (Options → eD2k; `ed2k_assoc`).
pub const ED2K_MIME: &str = "x-scheme-handler/ed2k";

/// The desktop entry DDM writes in the home folder for the program run now (the AppImage's, the
/// tar.gz's): Add torrent opens what it is handed, an eD2k link goes as any download.
pub fn ddm_desktop_entry(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Dannex Download Manager\nComment=Download \
         manager\nExec=\"{}\" %U\nIcon=dannexdownloadmanager\nTerminal=false\n\
         Categories=Network;FileTransfer;\nStartupWMClass={}\nMimeType={MAGNET_MIME};{TORRENT_MIME};{ED2K_MIME};\n",
        exe.display(),
        crate::APP_ID
    )
}

/// The folders desktop entries are found in, the person's first (XDG Base Directory).
fn application_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    match std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        Some(d) => out.push(PathBuf::from(d)),
        None => {
            if let Some(h) = std::env::var_os("HOME") {
                out.push(Path::new(&h).join(".local/share"));
            }
        }
    }
    let dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    out.extend(dirs.split(':').filter(|d| !d.is_empty()).map(PathBuf::from));
    out.into_iter().map(|d| d.join("applications")).collect()
}

/// A desktop entry's name for people: its `Name=` in the `[Desktop Entry]` group (not a
/// translated `Name[xx]=`, nor another group's).
pub fn desktop_entry_name(text: &str) -> Option<String> {
    let mut in_entry = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if in_entry
            && let Some(v) = line.strip_prefix("Name=")
            && !v.trim().is_empty()
        {
            return Some(v.trim().to_owned());
        }
    }
    None
}

/// The desktop entry `id` ("org.qbittorrent.qBittorrent.desktop") and its name; a name in a
/// subfolder is written with `-` for `/` (the specification's desktop file id).
fn entry_name(id: &str) -> Option<String> {
    application_dirs().into_iter().find_map(|d| {
        let text = std::fs::read_to_string(d.join(id))
            .or_else(|_| std::fs::read_to_string(d.join(id.replacen('-', "/", 1))))
            .ok()?;
        desktop_entry_name(&text)
    })
}

/// What `xdg-mime query default` answers for `mime`, waited for at most a few seconds.
fn query_default(mime: &str) -> Option<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let mime = mime.to_owned();
    crate::launch::spawn("default-app", move || {
        let out = Command::new("xdg-mime")
            .args(["query", "default", &mime])
            .output();
        let _ = tx.send(out);
    });
    let out = rx.recv_timeout(Duration::from_secs(4)).ok()?.ok()?;
    let id = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !id.is_empty()).then_some(id)
}

pub(super) fn holder(mime: &str) -> crate::assoc::Holder {
    let Some(id) = query_default(mime) else {
        return crate::assoc::Holder::default();
    };
    if id == DESKTOP_ENTRY {
        return crate::assoc::Holder {
            ours: true,
            name: Some("Dannex Download Manager".to_owned()),
        };
    }
    let name = entry_name(&id).or_else(|| Some(id.trim_end_matches(".desktop").to_owned()));
    crate::assoc::Holder { ours: false, name }
}

/// Who opens .torrent files and magnet links now.
pub fn torrent_holders() -> Option<crate::assoc::Holders> {
    #[cfg(target_os = "macos")]
    let now = super::open_events::mac_torrent_holders();
    #[cfg(not(target_os = "macos"))]
    let now = crate::assoc::Holders {
        torrent: holder(TORRENT_MIME),
        magnet: holder(MAGNET_MIME),
    };
    Some(now)
}

/// DDM's own desktop entry in the home folder (the AppImage's and the tar.gz's), when the
/// packages' isn't installed: written for the program run now. False when it couldn't be.
pub(super) fn home_entry(exe: &Path) -> bool {
    if Path::new("/usr/share/applications")
        .join(DESKTOP_ENTRY)
        .is_file()
    {
        return true;
    }
    let Some(home) = std::env::var_os("HOME") else {
        return false;
    };
    let dir = Path::new(&home).join(".local/share/applications");
    if std::fs::create_dir_all(&dir).is_err()
        || std::fs::write(dir.join(DESKTOP_ENTRY), ddm_desktop_entry(exe)).is_err()
    {
        return false;
    }
    let _ = Command::new("update-desktop-database").arg(&dir).spawn();
    true
}

/// Make DDM what opens .torrent files and magnet links, as the person asked.
pub fn offer_torrents() -> crate::assoc::Offered {
    if crate::offscreen() {
        tracing::info!("torrent associations: off-screen, not written");
        return crate::assoc::Offered::NotWritten;
    }
    #[cfg(target_os = "macos")]
    {
        super::open_events::mac_offer_torrents()
    }
    #[cfg(not(target_os = "macos"))]
    {
        offer_mimes(&[MAGNET_MIME, TORRENT_MIME])
    }
}

/// DDM's desktop entry made the desktop's default for `mimes`.
pub(super) fn offer_mimes(mimes: &[&str]) -> crate::assoc::Offered {
    let Ok(exe) = std::env::current_exe() else {
        return crate::assoc::Offered::NotWritten;
    };
    if !home_entry(&exe) {
        return crate::assoc::Offered::NotWritten;
    }
    let done = Command::new("xdg-mime")
        .args(["default", DESKTOP_ENTRY])
        .args(mimes)
        .status()
        .is_ok_and(|s| s.success());
    if done {
        crate::assoc::Offered::Done
    } else {
        crate::assoc::Offered::NotWritten
    }
}

/// `mimeapps.list` without DDM's defaults for `mimes`: its `[Default Applications]` lines naming
/// DDM's desktop entry for them (another app's entries on them stay).
pub(super) fn without_ddm_for(text: &str, mimes: &[&str]) -> String {
    let mut out = String::new();
    let mut in_defaults = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_defaults = t == "[Default Applications]";
        } else if in_defaults && let Some((mime, apps)) = t.split_once('=') {
            let mime = mime.trim();
            if mimes.contains(&mime) {
                let kept: Vec<&str> = apps
                    .split(';')
                    .map(str::trim)
                    .filter(|a| !a.is_empty() && *a != DESKTOP_ENTRY)
                    .collect();
                if kept.is_empty() {
                    continue;
                }
                out.push_str(&format!("{mime}={};\n", kept.join(";")));
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Stop DDM being what opens them: its lines leave the person's `mimeapps.list`, and the desktop
/// chooses as it would without it. macOS has no such choice to take back: another app becomes
/// the default when the person picks it (Finder's Get Info, Open with).
pub fn release_torrents() {
    release_mimes(&[TORRENT_MIME, MAGNET_MIME]);
}

/// DDM's default lines for `mimes` taken out of the person's `mimeapps.list`.
pub(super) fn release_mimes(mimes: &[&str]) {
    if crate::offscreen() || cfg!(target_os = "macos") {
        return;
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")));
    let Some(list) = config.map(|c| c.join("mimeapps.list")) else {
        return;
    };
    if let Ok(text) = std::fs::read_to_string(&list) {
        let kept = without_ddm_for(&text, mimes);
        if kept != text {
            let _ = std::fs::write(&list, kept);
        }
    }
}

/// At start, with the setting on: DDM's desktop entry in the home folder follows its program
/// (the AppImage moved). Nothing else is written: another app chosen since keeps them.
pub fn follow_torrents() {
    if crate::offscreen() || cfg!(target_os = "macos") {
        return;
    }
    let (Some(home), Ok(exe)) = (std::env::var_os("HOME"), std::env::current_exe()) else {
        return;
    };
    let entry = Path::new(&home)
        .join(".local/share/applications")
        .join(DESKTOP_ENTRY);
    let want = ddm_desktop_entry(&exe);
    if std::fs::read_to_string(&entry).is_ok_and(|now| now != want) {
        let _ = std::fs::write(&entry, want);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod torrent_assoc_tests {
    use super::*;

    /// The home folder's entry opens both types with Add torrent, as the packages' does
    /// (tools/installer/build-linux.sh).
    #[test]
    fn the_desktop_entry_takes_torrents_and_magnets() {
        let e = ddm_desktop_entry(Path::new("/opt/DDM/dannexdownloadmanager"));
        assert!(
            e.contains("Exec=\"/opt/DDM/dannexdownloadmanager\" %U"),
            "{e}"
        );
        let mimes = format!("MimeType={MAGNET_MIME};{TORRENT_MIME};{ED2K_MIME};");
        assert!(e.contains(&mimes));
        let script = include_str!("../../../../tools/installer/build-linux.sh");
        assert!(script.contains(&mimes));
        assert_eq!(
            desktop_entry_name(&e).as_deref(),
            Some("Dannex Download Manager")
        );
    }

    #[test]
    fn another_apps_name_is_read_from_its_entry() {
        let q = "[Desktop Entry]\nName[de]=qBittorrent DE\nName=qBittorrent\nExec=qbittorrent %U\n\
                 [Desktop Action new]\nName=New window\n";
        assert_eq!(desktop_entry_name(q).as_deref(), Some("qBittorrent"));
        assert_eq!(desktop_entry_name("[Other]\nName=x\n"), None);
    }

    /// Turning it off takes DDM's lines out of mimeapps.list, and only those.
    #[test]
    fn turning_it_off_leaves_other_apps_lines() {
        let before = "[Added Associations]\napplication/x-bittorrent=dannexdownloadmanager.desktop;\n\
                      [Default Applications]\napplication/x-bittorrent=dannexdownloadmanager.desktop\n\
                      x-scheme-handler/magnet=dannexdownloadmanager.desktop;transmission-gtk.desktop;\n\
                      text/html=firefox.desktop\n";
        let after = without_ddm_for(before, &[TORRENT_MIME, MAGNET_MIME]);
        assert_eq!(
            after,
            "[Added Associations]\napplication/x-bittorrent=dannexdownloadmanager.desktop;\n\
             [Default Applications]\nx-scheme-handler/magnet=transmission-gtk.desktop;\n\
             text/html=firefox.desktop\n"
        );
    }
}
