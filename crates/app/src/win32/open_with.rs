//! The Dannex Player as a video and music player of the system's: "Open with" for its types, and
//! a place in Windows' Default apps, for the current user (HKCU, no admin). Windows lets no
//! program make itself the default (the person's choice there is protected), so DDM registers
//! and opens Default apps on its entry, where one click does it.

use super::*;

/// The class the player's files open with.
pub const PLAYER_PROGID: &str = "DannexDownloadManager.Media";
/// Where its capabilities are (named in `RegisteredApplications`).
const CAPABILITIES: &str = r"Software\DannexDownloadManager\Player\Capabilities";
/// Its name in "Open with" and Default apps (a product's name: not translated).
const PLAYER_NAME: &str = "Dannex Player";

/// What DDM writes for the player run as `exe`: (key under HKCU, value name or the default, value).
pub(super) fn player_entries(exe: &str) -> Vec<(String, Option<String>, String)> {
    let classes = format!(r"Software\Classes\{PLAYER_PROGID}");
    let mut out = vec![
        (classes.clone(), None, "Video or sound".to_owned()),
        (
            format!(r"{classes}\DefaultIcon"),
            None,
            format!("\"{exe}\",0"),
        ),
        (
            format!(r"{classes}\shell\open"),
            Some("FriendlyAppName".to_owned()),
            PLAYER_NAME.to_owned(),
        ),
        (
            format!(r"{classes}\shell\open\command"),
            None,
            format!("\"{exe}\" /play \"%1\""),
        ),
        (
            format!(r"{classes}\Application"),
            Some("ApplicationName".to_owned()),
            PLAYER_NAME.to_owned(),
        ),
        (
            CAPABILITIES.to_owned(),
            Some("ApplicationName".to_owned()),
            PLAYER_NAME.to_owned(),
        ),
        (
            CAPABILITIES.to_owned(),
            Some("ApplicationDescription".to_owned()),
            "Dannex Download Manager's video and music player".to_owned(),
        ),
        (
            r"Software\RegisteredApplications".to_owned(),
            Some("Dannex Player".to_owned()),
            CAPABILITIES.to_owned(),
        ),
    ];
    for ext in mdm_ipc::PLAYER_EXTS {
        out.push((
            format!(r"Software\Classes\.{ext}\OpenWithProgids"),
            Some(PLAYER_PROGID.to_owned()),
            String::new(),
        ));
        out.push((
            format!(r"{CAPABILITIES}\FileAssociations"),
            Some(format!(".{ext}")),
            PLAYER_PROGID.to_owned(),
        ));
    }
    out
}

/// Registers the Dannex Player for its types ("Open with" lists it at once) and opens Windows'
/// Default apps on it, where the person makes it the default. False when nothing was written
/// (an off-screen test copy: the user's associations are never its to change).
pub fn offer_player() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    if crate::offscreen() {
        tracing::info!("player associations: off-screen, not written");
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    for (key, name, value) in player_entries(&exe.display().to_string()) {
        let (key, value) = (w(&key), w(&value));
        let name = name.as_deref().map(w);
        // SAFETY: NUL-terminated strings; the size covers the value's bytes.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ref().map_or(std::ptr::null(), |n| n.as_ptr()),
                REG_SZ,
                value.as_ptr() as *const c_void,
                (value.len() * 2) as u32,
            );
        }
    }
    // SAFETY: no pointers are passed.
    unsafe {
        windows_sys::Win32::UI::Shell::SHChangeNotify(
            windows_sys::Win32::UI::Shell::SHCNE_ASSOCCHANGED as i32,
            windows_sys::Win32::UI::Shell::SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        );
    }
    // Windows 11 opens its entry; Windows 10 the Default apps page.
    let _ = open::that_detached("ms-settings:defaultapps?registeredAppUser=Dannex%20Player");
    true
}

#[cfg(test)]
mod open_with_tests {
    use super::*;

    /// Every type opens with the player's class, which plays the file it is given (`/play`), and
    /// Default apps lists the player with the same types.
    #[test]
    fn the_player_is_offered_for_every_type() {
        let exe = r"C:\Program Files\Dannex Download Manager\dannexdownloadmanager.exe";
        let e = player_entries(exe);
        let value = |key: &str, name: Option<&str>| {
            e.iter()
                .find(|(k, n, _)| k == key && n.as_deref() == name)
                .map(|(_, _, v)| v.clone())
        };
        assert_eq!(
            value(
                r"Software\Classes\DannexDownloadManager.Media\shell\open\command",
                None
            )
            .as_deref(),
            Some(format!("\"{exe}\" /play \"%1\"").as_str())
        );
        for ext in mdm_ipc::PLAYER_EXTS {
            let dot = format!(".{ext}");
            assert_eq!(
                value(
                    &format!(r"Software\Classes\{dot}\OpenWithProgids"),
                    Some(PLAYER_PROGID)
                )
                .as_deref(),
                Some("")
            );
            assert_eq!(
                value(&format!(r"{CAPABILITIES}\FileAssociations"), Some(&dot)).as_deref(),
                Some(PLAYER_PROGID)
            );
        }
        assert_eq!(
            value(r"Software\RegisteredApplications", Some("Dannex Player")).as_deref(),
            Some(CAPABILITIES)
        );
        // The setup removes each of them with the program (tools/installer/mdm.iss).
        let iss = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/installer/mdm.iss"),
        )
        .unwrap();
        for ext in mdm_ipc::PLAYER_EXTS {
            assert!(
                iss.contains(&format!(
                    r#"Subkey: "Software\Classes\.{ext}\OpenWithProgids"; ValueType: none; ValueName: "{PLAYER_PROGID}"; Flags: dontcreatekey uninsdeletevalue"#
                )),
                "the setup leaves .{ext}'s entry behind"
            );
        }
        // What the command line makes of what Windows runs: the file, to play.
        let cmd = mdm_ipc::parse_args(&["/play".into(), r"C:\v\Talk.mkv".into()]).unwrap();
        assert_eq!(cmd.play, [r"C:\v\Talk.mkv"]);
    }
}
