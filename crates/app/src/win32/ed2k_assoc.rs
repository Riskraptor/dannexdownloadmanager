//! eD2k links on Windows (opt-in from Options → eD2k, for the current user: HKCU, no admin), as
//! magnet links are (`torrent_assoc`): who opens them now, DDM listed in Default apps for them
//! (in its torrents' entry: Windows names one per program), and DDM made what opens them when the
//! person asks. A choice made in Windows' settings is the person's: Default apps opens on DDM's
//! entry instead. Nothing is taken back from another program unasked: at each start only what
//! still points at a DDM follows the program (`follow_ed2k`).

use super::registry::reg_string;
use super::torrent_assoc::{
    CAPABILITIES, REGISTERED_NAME, holder_of, is_ddm, notify, user_choice_at, write,
};

/// The class eD2k links open with, named in Default apps' URL associations.
pub const ED2K_PROGID: &str = "DannexDownloadManager.Ed2k";
/// The protocol's own class (what opens `ed2k://` where nobody chose in Windows' settings).
const ED2K_CLASS: &str = r"Software\Classes\ed2k";
/// Where the person's choice for eD2k links is kept.
const ED2K_CHOICE: &str = r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\ed2k";

type Entry = (String, Option<String>, String);

fn entry(key: &str, name: Option<&str>, value: &str) -> Entry {
    (key.to_owned(), name.map(str::to_owned), value.to_owned())
}

/// What lists DDM for eD2k links run as `exe`, without making it what opens them: its class and
/// its capability in Default apps (with the torrents' application name and description, the
/// same values `torrent_entries` writes).
pub(super) fn ed2k_entries(exe: &str) -> Vec<Entry> {
    let open = format!("\"{exe}\" \"%1\"");
    let icon = format!("\"{exe}\",0");
    let class = format!(r"Software\Classes\{ED2K_PROGID}");
    vec![
        entry(&class, None, "URL:eD2k link"),
        entry(&class, Some("URL Protocol"), ""),
        entry(&format!(r"{class}\DefaultIcon"), None, &icon),
        entry(&format!(r"{class}\shell\open\command"), None, &open),
        entry(CAPABILITIES, Some("ApplicationName"), REGISTERED_NAME),
        entry(
            CAPABILITIES,
            Some("ApplicationDescription"),
            "Downloads torrents and magnet links",
        ),
        entry(
            &format!(r"{CAPABILITIES}\URLAssociations"),
            Some("ed2k"),
            ED2K_PROGID,
        ),
        entry(
            r"Software\RegisteredApplications",
            Some(REGISTERED_NAME),
            CAPABILITIES,
        ),
    ]
}

/// What makes DDM open eD2k links where nobody chose another app in Windows' settings: the
/// protocol's class in the user's classes.
pub(super) fn ed2k_claim_entries(exe: &str) -> Vec<Entry> {
    let open = format!("\"{exe}\" \"%1\"");
    let icon = format!("\"{exe}\",0");
    vec![
        entry(ED2K_CLASS, None, "URL:eD2k link"),
        entry(ED2K_CLASS, Some("URL Protocol"), ""),
        entry(&format!(r"{ED2K_CLASS}\DefaultIcon"), None, &icon),
        entry(&format!(r"{ED2K_CLASS}\shell\open\command"), None, &open),
    ]
}

/// Who opens eD2k links now.
pub fn ed2k_holder() -> crate::assoc::Holder {
    holder_of("ed2k", true)
}

/// Make DDM what opens eD2k links, as the person asked (Options → eD2k): listed for them, made
/// their default when nobody chose another app in Windows' settings, else Default apps opens on
/// DDM's entry.
pub fn offer_ed2k() -> crate::assoc::Offered {
    // An off-screen copy is a test's (crate::offscreen): the user's associations are never its
    // to change.
    if crate::offscreen() {
        tracing::info!("ed2k association: off-screen, not written");
        return crate::assoc::Offered::NotWritten;
    }
    let Ok(exe) = std::env::current_exe() else {
        return crate::assoc::Offered::NotWritten;
    };
    let exe = exe.display().to_string();
    write(&ed2k_entries(&exe));
    let chosen = user_choice_at(ED2K_CHOICE).filter(|p| !is_ddm(None, Some(p)));
    if chosen.is_none() {
        write(&ed2k_claim_entries(&exe));
    }
    notify();
    if chosen.is_some() {
        let _ = open::that_detached(format!(
            "ms-settings:defaultapps?registeredAppUser={}",
            REGISTERED_NAME.replace(' ', "%20")
        ));
        crate::assoc::Offered::Settings
    } else {
        crate::assoc::Offered::Done
    }
}

/// Stop DDM being what opens eD2k links: the protocol's class goes while it points at a DDM
/// (another program's stays). A choice made in Windows' settings stays there.
pub fn release_ed2k() {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW};
    if crate::offscreen() {
        tracing::info!("ed2k association off: off-screen, not written");
        return;
    }
    let command = reg_string(&format!(r"{ED2K_CLASS}\shell\open\command"), "");
    if is_ddm(command.as_deref(), None) {
        let k: Vec<u16> = ED2K_CLASS.encode_utf16().chain(Some(0)).collect();
        // SAFETY: NUL-terminated key under HKCU.
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, k.as_ptr()) };
    }
    notify();
}

/// At start, with the setting on: DDM's entries follow its program (a portable copy moved), and
/// so does the protocol's class while it still points at a DDM.
pub fn follow_ed2k() {
    if crate::offscreen() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe = exe.display().to_string();
    write(&ed2k_entries(&exe));
    let command = reg_string(&format!(r"{ED2K_CLASS}\shell\open\command"), "");
    if is_ddm(command.as_deref(), None) {
        write(&ed2k_claim_entries(&exe));
    }
    notify();
}

#[cfg(test)]
mod ed2k_assoc_tests {
    use super::*;

    /// Every value DDM writes for eD2k links is removed with the program by the setup: its class
    /// whole, its Default apps entry with the torrents' (TorrentCaps), the protocol's class by the
    /// uninstaller's code while it still points at DDM; and what Windows runs reaches DDM.
    #[test]
    fn the_setup_removes_every_ed2k_entry() {
        let exe = r"C:\Program Files\Dannex Download Manager\dannexdownloadmanager.exe";
        let iss = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/installer/mdm.iss"),
        )
        .unwrap();
        let at = iss.find("\n#else").unwrap();
        let define = |name: &str| -> String {
            let line = iss[at..]
                .lines()
                .find(|l| l.trim_start().starts_with(&format!("#define {name} ")))
                .unwrap_or_else(|| panic!("#define {name}"));
            line.split('"').nth(1).unwrap().to_owned()
        };
        assert_eq!(define("Ed2kProgId"), ED2K_PROGID);
        assert_eq!(
            format!(r"Software\Classes\{}", define("Ed2kClass")),
            ED2K_CLASS
        );
        let caps = format!(r"{}\Capabilities", define("TorrentCaps"));
        assert_eq!(caps, CAPABILITIES);
        assert!(iss.contains(
            r#"Root: HKCU; Subkey: "Software\Classes\{#Ed2kProgId}"; Flags: dontcreatekey uninsdeletekey"#
        ));
        assert!(iss.contains(
            r#"Root: HKCU; Subkey: "{#TorrentCaps}"; Flags: dontcreatekey uninsdeletekey"#
        ));
        assert!(iss.contains("ForgetIfOurs(HKCU, 'Software\\Classes\\{#Ed2kClass}'"));
        let class = format!(r"Software\Classes\{ED2K_PROGID}");
        for (key, name, _) in ed2k_entries(exe).iter().chain(&ed2k_claim_entries(exe)) {
            let ok = key.starts_with(&class)
                || key.starts_with(CAPABILITIES)
                || key.starts_with(ED2K_CLASS)
                || (key == r"Software\RegisteredApplications"
                    && name.as_deref() == Some(REGISTERED_NAME));
            assert!(ok, "the setup leaves {key} {name:?} behind");
        }
        let link = "ed2k://|file|debian.iso|734003200|0123456789ABCDEF0123456789ABCDEF|/";
        let cmd = mdm_ipc::parse_args(&[link.into()]).unwrap();
        assert_eq!(cmd.url.as_deref(), Some(link));
    }
}
