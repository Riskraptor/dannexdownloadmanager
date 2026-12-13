//! .torrent files and magnet links on Windows (D-018, opt-in, for the current user: HKCU, no
//! admin): who opens them now, DDM listed in "Open with" and in Default apps for both, and DDM
//! made what opens them when the person asks. Windows keeps the choice a person made in its own
//! settings (UserChoice) and lets no program change it: where another app was chosen there,
//! Default apps opens on DDM's entry, where one click does it (as the Dannex Player's,
//! `open_with`); where nobody chose, DDM's classes are the default at once. Nothing is taken
//! back from another program unasked: at each start only what still points at a DDM follows the
//! program (`follow_torrents`).

use super::*;

/// The class .torrent files open with (the setup's, `tools/installer/mdm.iss` TorrentClass).
pub const TORRENT_PROGID: &str = "DannexDownloadManager.Torrent";
/// The class magnet links open with, named in Default apps' URL associations.
pub const MAGNET_PROGID: &str = "DannexDownloadManager.Magnet";
/// Where DDM's capabilities for torrents are (named in `RegisteredApplications`).
pub(super) const CAPABILITIES: &str = r"Software\DannexDownloadManager\Torrents\Capabilities";
/// Its name in Default apps (the product's: not translated).
pub const REGISTERED_NAME: &str = "Dannex Download Manager";

/// A registry value DDM writes: (key under HKCU, value name or the default, value).
type Entry = (String, Option<String>, String);

/// What lists DDM for .torrent files and magnet links run as `exe`, without making it what opens
/// them: its two classes, "Open with" for .torrent, and its capabilities in Default apps.
pub(super) fn torrent_entries(exe: &str) -> Vec<Entry> {
    let open = format!("\"{exe}\" \"%1\"");
    let icon = format!("\"{exe}\",0");
    let torrent = format!(r"Software\Classes\{TORRENT_PROGID}");
    let magnet = format!(r"Software\Classes\{MAGNET_PROGID}");
    let e = |k: &str, n: Option<&str>, v: &str| (k.to_owned(), n.map(str::to_owned), v.to_owned());
    vec![
        e(&torrent, None, "Torrent file"),
        e(&format!(r"{torrent}\DefaultIcon"), None, &icon),
        e(&format!(r"{torrent}\shell\open\command"), None, &open),
        e(&magnet, None, "URL:Magnet link"),
        e(&magnet, Some("URL Protocol"), ""),
        e(&format!(r"{magnet}\DefaultIcon"), None, &icon),
        e(&format!(r"{magnet}\shell\open\command"), None, &open),
        e(
            r"Software\Classes\.torrent\OpenWithProgids",
            Some(TORRENT_PROGID),
            "",
        ),
        e(CAPABILITIES, Some("ApplicationName"), REGISTERED_NAME),
        e(
            CAPABILITIES,
            Some("ApplicationDescription"),
            "Downloads torrents and magnet links",
        ),
        e(
            &format!(r"{CAPABILITIES}\FileAssociations"),
            Some(".torrent"),
            TORRENT_PROGID,
        ),
        e(
            &format!(r"{CAPABILITIES}\URLAssociations"),
            Some("magnet"),
            MAGNET_PROGID,
        ),
        e(
            r"Software\RegisteredApplications",
            Some(REGISTERED_NAME),
            CAPABILITIES,
        ),
    ]
}

/// What makes DDM open .torrent files (`torrent`) or magnet links, where nobody chose another app
/// in Windows' settings: the user's classes' defaults.
pub(super) fn claim_entries(exe: &str, torrent: bool) -> Vec<Entry> {
    let open = format!("\"{exe}\" \"%1\"");
    let icon = format!("\"{exe}\",0");
    let e = |k: &str, n: Option<&str>, v: &str| (k.to_owned(), n.map(str::to_owned), v.to_owned());
    if torrent {
        vec![e(r"Software\Classes\.torrent", None, TORRENT_PROGID)]
    } else {
        vec![
            e(r"Software\Classes\magnet", None, "URL:Magnet link"),
            e(r"Software\Classes\magnet", Some("URL Protocol"), ""),
            e(r"Software\Classes\magnet\DefaultIcon", None, &icon),
            e(r"Software\Classes\magnet\shell\open\command", None, &open),
        ]
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub(super) fn write(entries: &[Entry]) {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    for (key, name, value) in entries {
        let (key, value) = (wide(key), wide(value));
        let name = name.as_deref().map(wide);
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
}

/// Tell Explorer the associations changed.
pub(super) fn notify() {
    // SAFETY: no pointers are passed.
    unsafe {
        windows_sys::Win32::UI::Shell::SHChangeNotify(
            windows_sys::Win32::UI::Shell::SHCNE_ASSOCCHANGED as i32,
            windows_sys::Win32::UI::Shell::SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        );
    }
}

/// What Windows says of the program that opens `assoc` (an extension, or a protocol's name):
/// `what` (its command, its class, its name), None when nothing opens it.
fn assoc_string(
    assoc: &str,
    protocol: bool,
    what: windows_sys::Win32::UI::Shell::ASSOCSTR,
) -> Option<String> {
    use windows_sys::Win32::UI::Shell::{
        ASSOCF_INIT_IGNOREUNKNOWN, ASSOCF_IS_PROTOCOL, ASSOCF_NOTRUNCATE, AssocQueryStringW,
    };
    let flags = ASSOCF_INIT_IGNOREUNKNOWN
        | ASSOCF_NOTRUNCATE
        | if protocol { ASSOCF_IS_PROTOCOL } else { 0 };
    let (a, verb) = (wide(assoc), wide("open"));
    let mut buf = vec![0u16; 2048];
    let mut len = buf.len() as u32;
    // SAFETY: NUL-terminated strings; `len` is the buffer's size in characters.
    let hr = unsafe {
        AssocQueryStringW(
            flags,
            what,
            a.as_ptr(),
            verb.as_ptr(),
            buf.as_mut_ptr(),
            &mut len,
        )
    };
    if hr != 0 || len == 0 {
        return None;
    }
    let s = String::from_utf16_lossy(&buf[..(len as usize - 1).min(buf.len())]);
    let s = s.trim().to_owned();
    (!s.is_empty()).then_some(s)
}

/// Whether a command or a class is a DDM's (any copy: installed, portable, a test's).
pub(super) fn is_ddm(command: Option<&str>, prog_id: Option<&str>) -> bool {
    let low = |s: &str| s.to_ascii_lowercase();
    command.is_some_and(|c| low(c).contains("dannexdownloadmanager"))
        || prog_id.is_some_and(|p| low(p).starts_with("dannexdownloadmanager."))
}

/// The program that opens `assoc` now, as Windows resolves it (the person's choice in its
/// settings first, then the classes): whether it is a DDM, and its name.
pub(super) fn holder_of(assoc: &str, protocol: bool) -> crate::assoc::Holder {
    use windows_sys::Win32::UI::Shell::{
        ASSOCSTR_COMMAND, ASSOCSTR_FRIENDLYAPPNAME, ASSOCSTR_PROGID,
    };
    let command = assoc_string(assoc, protocol, ASSOCSTR_COMMAND);
    let prog_id = assoc_string(assoc, protocol, ASSOCSTR_PROGID);
    if command.is_none() {
        return crate::assoc::Holder::default();
    }
    if is_ddm(command.as_deref(), prog_id.as_deref()) {
        return crate::assoc::Holder {
            ours: true,
            name: Some(REGISTERED_NAME.to_owned()),
        };
    }
    let exe = command
        .as_deref()
        .and_then(crate::defaultbrowser::windows_program)
        .map(std::path::PathBuf::from);
    let name = assoc_string(assoc, protocol, ASSOCSTR_FRIENDLYAPPNAME)
        .or_else(|| exe.as_deref().and_then(program_description))
        .or_else(|| {
            exe.as_deref()
                .and_then(|e| e.file_stem())
                .map(|s| s.to_string_lossy().into_owned())
        })
        .or(prog_id);
    crate::assoc::Holder { ours: false, name }
}

/// Who opens .torrent files and magnet links now.
pub fn torrent_holders() -> crate::assoc::Holders {
    crate::assoc::Holders {
        torrent: holder_of(".torrent", false),
        magnet: holder_of("magnet", true),
    }
}

/// The class the person chose in Windows' settings for .torrent files (`torrent`) or magnet
/// links: Windows 11 keeps it in UserChoiceLatest (its ProgId a key of its own), older ones in
/// UserChoice.
fn user_choice(torrent: bool) -> Option<String> {
    user_choice_at(if torrent {
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.torrent"
    } else {
        r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\magnet"
    })
}

/// The class the person chose in Windows' settings for the type whose choices are under `base`
/// (an extension's in FileExts, a protocol's in UrlAssociations).
pub(super) fn user_choice_at(base: &str) -> Option<String> {
    [r"UserChoiceLatest\ProgId", "UserChoiceLatest", "UserChoice"]
        .iter()
        .find_map(|k| {
            reg_string(&format!(r"{base}\{k}"), "ProgId").filter(|p| !p.trim().is_empty())
        })
}

/// Make DDM what opens .torrent files and magnet links, as the person asked (Torrent settings):
/// it is listed for both, made the default of each that nobody chose another app for in
/// Windows' settings, and Default apps opens on its entry for those another app was chosen for.
pub fn offer_torrents() -> crate::assoc::Offered {
    // An off-screen copy is a test's (crate::offscreen): the user's associations are never its
    // to change.
    if crate::offscreen() {
        tracing::info!("torrent associations: off-screen, not written");
        return crate::assoc::Offered::NotWritten;
    }
    let Ok(exe) = std::env::current_exe() else {
        return crate::assoc::Offered::NotWritten;
    };
    let exe = exe.display().to_string();
    write(&torrent_entries(&exe));
    let mut ask = false;
    for torrent in [true, false] {
        match user_choice(torrent) {
            // Another app chosen in Windows' settings: only the person can change that there.
            Some(p) if !is_ddm(None, Some(&p)) => ask = true,
            _ => write(&claim_entries(&exe, torrent)),
        }
    }
    notify();
    if ask {
        // Windows 11 opens DDM's entry; Windows 10 the Default apps page.
        let _ = open::that_detached(format!(
            "ms-settings:defaultapps?registeredAppUser={}",
            REGISTERED_NAME.replace(' ', "%20")
        ));
        crate::assoc::Offered::Settings
    } else {
        crate::assoc::Offered::Done
    }
}

/// Stop DDM being what opens them: what points at DDM goes (another program's entries stay);
/// "Open with" still lists it. A choice made in Windows' settings stays there: Default apps
/// opens then, for the person to choose their torrent program.
pub fn release_torrents() {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, RegDeleteKeyValueW, RegDeleteTreeW,
    };
    if crate::offscreen() {
        tracing::info!("torrent associations off: off-screen, not written");
        return;
    }
    let magnet = reg_string(r"Software\Classes\magnet\shell\open\command", "");
    if is_ddm(magnet.as_deref(), None) {
        let k = wide(r"Software\Classes\magnet");
        // SAFETY: NUL-terminated key under HKCU.
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, k.as_ptr()) };
    }
    let torrent = reg_string(r"Software\Classes\.torrent", "");
    if is_ddm(None, torrent.as_deref()) {
        let (k, n) = (wide(r"Software\Classes\.torrent"), wide(""));
        // SAFETY: NUL-terminated key; an empty name is the default value.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr()) };
    }
    notify();
    // Still DDM's: chosen in Windows' settings, or a setup for everyone (HKLM), which no program
    // changes for the person. Default apps opens, where they choose their torrent program.
    let h = torrent_holders();
    if h.torrent.ours || h.magnet.ours {
        tracing::info!("torrent associations off: still DDM's, Default apps opened");
        let _ = open::that_detached("ms-settings:defaultapps");
    }
}

/// At start, with the setting on: DDM's entries follow its program (a portable copy moved), and
/// so do the defaults that still point at a DDM. One another program took since is left to it:
/// the person sees who holds them in Torrent settings.
pub fn follow_torrents() {
    if crate::offscreen() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe = exe.display().to_string();
    write(&torrent_entries(&exe));
    let magnet = reg_string(r"Software\Classes\magnet\shell\open\command", "");
    if is_ddm(magnet.as_deref(), None) {
        write(&claim_entries(&exe, false));
    }
    notify();
}

#[cfg(test)]
mod torrent_assoc_tests {
    use super::*;

    /// Every value DDM writes for torrents (what lists it, and what makes it the default) is
    /// removed with the program by the setup, as the player's are.
    #[test]
    fn the_setup_removes_every_torrent_entry() {
        let exe = r"C:\Program Files\Dannex Download Manager\dannexdownloadmanager.exe";
        let mut all = torrent_entries(exe);
        all.extend(claim_entries(exe, true));
        all.extend(claim_entries(exe, false));
        let iss = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/installer/mdm.iss"),
        )
        .unwrap();
        // The setup's own build's names (not its test build's).
        let define = |name: &str| -> String {
            // The line `#else` (a comment above names it too).
            let at = iss.find("\n#else").unwrap();
            let line = iss[at..]
                .lines()
                .find(|l| l.trim_start().starts_with(&format!("#define {name} ")))
                .unwrap_or_else(|| panic!("#define {name}"));
            line.split('"').nth(1).unwrap().to_owned()
        };
        let resolved = iss
            .replace("{#TorrentProgId}", &define("TorrentProgId"))
            .replace("{#MagnetProgId}", &define("MagnetProgId"))
            .replace("{#TorrentCaps}", &define("TorrentCaps"))
            .replace("{#TorrentAppName}", &define("TorrentAppName"))
            .replace("{#TorrentExt}", &define("TorrentExt"))
            .replace("{#MagnetClass}", &define("MagnetClass"));
        let removes_key = |key: &str| {
            // The key itself, or one above it, removed whole with the program.
            let mut k = key.to_owned();
            loop {
                if resolved.lines().any(|l| {
                    l.contains(&format!(r#"Subkey: "{k}""#))
                        && l.contains("uninsdeletekey")
                        && !l.contains("uninsdeletekeyifempty")
                }) {
                    return true;
                }
                match k.rfind('\\') {
                    Some(i) => k.truncate(i),
                    None => return false,
                }
            }
        };
        for (key, name, _) in &all {
            let ok = removes_key(key)
                || name.as_deref().is_some_and(|n| {
                    resolved.lines().any(|l| {
                        l.contains(&format!(r#"Subkey: "{key}""#))
                            && l.contains(&format!(r#"ValueName: "{n}""#))
                            && l.contains("uninsdeletevalue")
                    })
                })
                // The defaults that point at DDM: taken away by the uninstaller's code while
                // they still do (ForgetIfOurs, and .torrent's default value).
                || key.eq_ignore_ascii_case(r"Software\Classes\.torrent")
                || key.to_ascii_lowercase().starts_with(r"software\classes\magnet");
            assert!(ok, "the setup leaves {key} {name:?} behind");
        }
        assert!(iss.contains("ForgetIfOurs(HKCU, 'Software\\Classes\\{#MagnetClass}'"));
        assert!(iss.contains("ForgetTorrentDefault(HKCU)"));
        // What Windows runs: the link or file, to Add torrent.
        let cmd = mdm_ipc::parse_args(&["magnet:?xt=urn:btih:abc".into()]).unwrap();
        assert_eq!(cmd.url.as_deref(), Some("magnet:?xt=urn:btih:abc"));
    }

    #[test]
    fn a_ddm_is_told_by_its_program_or_its_class() {
        assert!(is_ddm(
            Some(r#""D:\Tools\DDM\dannexdownloadmanager.exe" "%1""#),
            None
        ));
        assert!(is_ddm(None, Some("DannexDownloadManager.torrent")));
        assert!(is_ddm(None, Some(TORRENT_PROGID)));
        assert!(!is_ddm(
            Some(r#""C:\Users\x\AppData\Roaming\uTorrent\uTorrent.exe" "%1""#),
            Some("uTorrent")
        ));
        assert!(!is_ddm(None, None));
    }

    /// Who opens a type, as Windows resolves it: a throwaway type of this test's own (never
    /// .torrent or magnet: the person's choices are never touched), opened by Notepad, then by a
    /// DDM, then by nothing.
    #[test]
    fn the_program_that_opens_a_type_is_named() {
        use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW};
        const EXT: &str = ".ddmtestholder";
        const CLASS: &str = "DdmTest.Holder";
        struct Gone;
        impl Drop for Gone {
            fn drop(&mut self) {
                for k in [
                    format!(r"Software\Classes\{EXT}"),
                    format!(r"Software\Classes\{CLASS}"),
                ] {
                    let k = wide(&k);
                    // SAFETY: NUL-terminated key under HKCU, this test's own.
                    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, k.as_ptr()) };
                }
            }
        }
        let _gone = Gone;
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        let notepad = format!(r"{windir}\System32\notepad.exe");
        let class = |command: &str| {
            write(&[
                (format!(r"Software\Classes\{EXT}"), None, CLASS.to_owned()),
                (
                    format!(r"Software\Classes\{CLASS}\shell\open\command"),
                    None,
                    command.to_owned(),
                ),
            ]);
        };
        class(&format!("\"{notepad}\" \"%1\""));
        let h = holder_of(EXT, false);
        assert!(!h.ours);
        assert!(
            h.name
                .as_deref()
                .is_some_and(|n| n.to_lowercase().contains("notepad")),
            "{h:?}"
        );
        class(r#""C:\DDM\dannexdownloadmanager.exe" "%1""#);
        let h = holder_of(EXT, false);
        assert!(h.ours, "{h:?}");
        drop(_gone);
        assert_eq!(holder_of(EXT, false), crate::assoc::Holder::default());
    }
}
