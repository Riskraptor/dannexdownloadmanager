use super::*;

fn user(home: &Path, mac: bool) -> Vec<(PathBuf, Family)> {
    host_dirs(home, &home.join(".config"), mac, false, None)
}

#[test]
fn nothing_installed_nothing_written() {
    let h = tempfile::tempdir().unwrap();
    assert!(user(h.path(), false).is_empty());
    assert!(user(h.path(), true).is_empty());
}

/// #41: a Zen-only user has no ~/.mozilla; Zen reads it all the same.
#[test]
fn zen_alone_gets_mozillas_folder() {
    let h = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(h.path().join(".zen")).unwrap();
    assert_eq!(
        user(h.path(), false),
        vec![(
            h.path().join(".mozilla/native-messaging-hosts"),
            Family::Gecko
        )]
    );
    let m = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(m.path().join("Library/Application Support/Zen")).unwrap();
    assert_eq!(
        user(m.path(), true),
        vec![(
            m.path()
                .join("Library/Application Support/Mozilla/NativeMessagingHosts"),
            Family::Gecko
        )]
    );
}

/// Firefox with only the newer ~/.config/mozilla still reads ~/.mozilla.
#[test]
fn firefox_xdg_alone_gets_mozillas_folder() {
    let h = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(h.path().join(".config/mozilla/firefox")).unwrap();
    assert_eq!(
        user(h.path(), false),
        vec![(
            h.path().join(".mozilla/native-messaging-hosts"),
            Family::Gecko
        )]
    );
}

/// Ubuntu's Snap Firefox has no ~/.mozilla; the portal it goes through reads it.
#[test]
fn snap_firefox_alone_gets_mozillas_folder() {
    let h = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(h.path().join("snap/firefox/common/.mozilla/firefox")).unwrap();
    assert_eq!(
        user(h.path(), false),
        vec![(
            h.path().join(".mozilla/native-messaging-hosts"),
            Family::Gecko
        )]
    );
}

/// Flathub's Firefox has no ~/.mozilla either; the service it goes through reads it.
#[test]
fn flatpak_firefox_alone_gets_mozillas_folder() {
    for data in [".mozilla/firefox", "config/mozilla/firefox"] {
        let h = tempfile::tempdir().unwrap();
        let app = h.path().join(".var/app/org.mozilla.firefox");
        std::fs::create_dir_all(app.join(data)).unwrap();
        assert_eq!(
            user(h.path(), false),
            vec![(
                h.path().join(".mozilla/native-messaging-hosts"),
                Family::Gecko
            )]
        );
    }
}

/// #41: Helium reads its own folder (then Chrome's, which a Helium-only user doesn't have).
#[test]
fn helium_gets_its_own_folder() {
    let h = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(h.path().join(".config/net.imput.helium")).unwrap();
    assert_eq!(
        user(h.path(), false),
        vec![(
            h.path()
                .join(".config/net.imput.helium/NativeMessagingHosts"),
            Family::Chromium
        )]
    );
    let m = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(
        m.path()
            .join("Library/Application Support/net.imput.helium"),
    )
    .unwrap();
    assert_eq!(
        user(m.path(), true),
        vec![(
            m.path()
                .join("Library/Application Support/net.imput.helium/NativeMessagingHosts"),
            Family::Chromium
        )]
    );
}

#[test]
fn several_browsers_each_once() {
    let h = tempfile::tempdir().unwrap();
    for d in [".config/google-chrome", ".mozilla", ".zen", ".librewolf"] {
        std::fs::create_dir_all(h.path().join(d)).unwrap();
    }
    assert_eq!(
        user(h.path(), false),
        vec![
            (
                h.path().join(".config/google-chrome/NativeMessagingHosts"),
                Family::Chromium
            ),
            (
                h.path().join(".mozilla/native-messaging-hosts"),
                Family::Gecko
            ),
            (
                h.path().join(".librewolf/native-messaging-hosts"),
                Family::Gecko
            ),
        ]
    );
}

/// #41: Helium installs a chrome.exe; only Chrome's folder makes it Google Chrome.
#[test]
fn windows_programs_by_file_and_folder() {
    let named = |p: &str| windows_named(p);
    assert_eq!(
        named(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        Some("Google Chrome")
    );
    assert_eq!(
        named(r"C:\Users\a\AppData\Local\imput\Helium\Application\chrome.exe"),
        Some("Helium")
    );
    assert_eq!(
        named(r"C:\Users\a\AppData\Local\Chromium\Application\chrome.exe"),
        Some("Chromium")
    );
    assert_eq!(
        named(r"D:\Tools\chrome.exe"),
        None,
        "a chrome.exe elsewhere"
    );
    assert_eq!(
        named(r"C:\Program Files\Zen Browser\ZEN.EXE"),
        Some("Zen Browser")
    );
    assert_eq!(named(r"C:\x\unknown.exe"), None);
    for (_, _, name) in WINDOWS_PROGRAMS {
        assert!(super::named(name).is_some(), "{name} is in the table");
    }
}

/// A browser's own folder names it, its channels too, under whichever folder programs are in.
#[test]
fn windows_programs_where_their_setups_put_them() {
    for (place, name) in WINDOWS_PLACES {
        for base in [
            r"C:\Program Files",
            r"d:\programs (x86)",
            r"C:\Users\é a\AppData\Local",
        ] {
            assert_eq!(windows_named(&format!(r"{base}\{place}")), Some(*name));
        }
        // The whole folder's name, never its end: then only the program's own name counts.
        let file = place.rsplit('\\').next().unwrap();
        assert_eq!(
            windows_named(&format!(r"C:\Not{place}")),
            windows_named(&format!(r"E:\x\{file}")),
            "{place}"
        );
    }
    assert_eq!(
        windows_named(r"C:\Users\a\AppData\Local\Programs\Opera GX\launcher.exe"),
        Some("Opera GX")
    );
    // Kept apart from the program of that name in no folder DDM knows.
    assert_eq!(windows_named(r"E:\Edge\msedge.exe"), Some("Microsoft Edge"));
    let bases: Vec<PathBuf> = program_bases(
        &[PathBuf::from("pf"), PathBuf::from("pf86")],
        Some(Path::new("local")),
    )
    .collect();
    let local = Path::new("local");
    assert_eq!(
        bases,
        [
            Path::new("pf"),
            Path::new("pf86"),
            local,
            &local.join("Programs")
        ]
    );
}

#[cfg(windows)]
#[test]
fn where_windows_browsers_keep_their_data() {
    let (local, roaming) = (Path::new(r"C:\U\Local"), Path::new(r"C:\U\Roaming"));
    let dirs = |p: &str| -> Vec<String> {
        windows_data_dirs(Path::new(p), local, roaming)
            .into_iter()
            .map(|d| d.display().to_string())
            .collect()
    };
    let has = |p: &str, d: &str| {
        assert!(dirs(p).iter().any(|x| x == d), "{p}: {:?}", dirs(p));
    };
    // For everyone or for one user, its data is this user's.
    has(
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\U\Local\Google\Chrome\User Data",
    );
    has(
        r"C:\U\Local\Google\Chrome SxS\Application\chrome.exe",
        r"C:\U\Local\Google\Chrome SxS\User Data",
    );
    has(
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\U\Local\Microsoft\Edge\User Data",
    );
    has(
        r"C:\Program Files\Vivaldi\Application\vivaldi.exe",
        r"C:\U\Local\Vivaldi\User Data",
    );
    // A folder of its own.
    has(
        r"E:\Vivaldi\Application\vivaldi.exe",
        r"E:\Vivaldi\User Data",
    );
    has(
        r"C:\U\Local\Programs\Opera GX\opera.exe",
        r"C:\U\Roaming\Opera Software\Opera GX Stable",
    );
    has(
        r"C:\Program Files\Opera\launcher.exe",
        r"C:\U\Roaming\Opera Software\Opera Stable",
    );
    has(
        r"C:\Program Files\Mozilla Firefox\firefox.exe",
        r"C:\U\Roaming\Mozilla\Firefox",
    );
    has(r"C:\Program Files\Zen Browser\zen.exe", r"C:\U\Roaming\zen");
    // A portable copy keeps everything with it, never this computer's browser's.
    assert_eq!(
        dirs(r"F:\ChromePortable\App\Chrome-bin\chrome.exe"),
        [r"F:\ChromePortable\Data\profile"]
    );
    assert!(dirs(r"chrome.exe").len() <= 1);
}

/// The name the extension gives each browser DDM lists (`capture::browser_named`).
#[test]
fn names_the_extension_gives() {
    for (listed, given) in [
        ("Google Chrome", "Google Chrome"),
        ("Google Chrome Canary", "Google Chrome"),
        ("Vivaldi", "Google Chrome"),
        ("Helium", "Google Chrome"),
        ("Cốc Cốc", "Google Chrome"),
        ("Microsoft Edge Dev", "Microsoft Edge"),
        ("Brave", "Brave Browser"),
        ("Brave Nightly", "Brave Browser"),
        ("Opera GX", "Opera"),
        ("Mozilla Firefox", "Mozilla Firefox"),
        ("Firefox Developer Edition", "Mozilla Firefox"),
        ("Zen Browser", "Zen Browser"),
        ("Waterfox", "Waterfox"),
        ("Apple Safari", "Apple Safari"),
    ] {
        assert_eq!(reported_name(listed), given, "{listed}");
    }
    assert_eq!(family_of("Firefox Nightly", None), Family::Gecko);
    assert_eq!(family_of("LibreWolf", None), Family::Gecko);
    assert_eq!(
        family_of("My Browser", Some(Path::new("/opt/x/floorp"))),
        Family::Gecko
    );
    assert_eq!(family_of("Yandex Browser", None), Family::Chromium);
    assert_eq!(family_of("", None), Family::Chromium);
}

#[test]
fn data_folders_that_are_there() {
    let t = tempfile::tempdir().unwrap();
    let (home, config) = (t.path().to_path_buf(), t.path().join(".config"));
    assert!(data_dirs("Google Chrome", &home, &config, false).is_empty());
    std::fs::create_dir_all(config.join("google-chrome-beta")).unwrap();
    std::fs::create_dir_all(home.join(".zen")).unwrap();
    std::fs::create_dir_all(home.join("Library/Application Support/Microsoft Edge")).unwrap();
    assert_eq!(
        data_dirs("Google Chrome", &home, &config, false),
        [config.join("google-chrome-beta")]
    );
    assert_eq!(
        data_dirs("Zen Browser", &home, &config, false),
        [home.join(".zen")]
    );
    assert_eq!(
        data_dirs("Microsoft Edge", &home, &config, true),
        [home.join("Library/Application Support/Microsoft Edge")]
    );
    assert!(data_dirs("My Browser", &home, &config, false).is_empty());
}

#[test]
fn programs_from_open_commands() {
    assert_eq!(
        command_program(r#""C:\Program Files\Zen Browser\zen.exe" -osint -url "%1""#).as_deref(),
        Some(r"C:\Program Files\Zen Browser\zen.exe")
    );
    assert_eq!(
        command_program(r"C:\Browsers\x.EXE %1").as_deref(),
        Some(r"C:\Browsers\x.EXE")
    );
    // A letter that grows when made small ("İ") before the program's end.
    assert_eq!(
        command_program(r"C:\İİ\x.exe %1").as_deref(),
        Some(r"C:\İİ\x.exe")
    );
    assert_eq!(command_program(r#""""#), None);
    assert_eq!(command_program("rundll32"), None);
    assert!(!windows_can_run_extension(
        r"C:\Program Files\Internet Explorer\iexplore.exe"
    ));
    assert!(windows_can_run_extension(r"C:\x\zen.exe"));
}

#[test]
fn names_are_unique_and_found() {
    for b in BROWSERS {
        assert_eq!(named(b.name).map(|x| x.name), Some(b.name));
    }
    assert!(named("Netscape").is_none());
}

/// #253: Brave Origin keeps its own folder on Linux (`Brave-Origin`, beside Brave's
/// `Brave-Browser`) and reads its manifest there; a user with both gets both.
#[test]
fn brave_origin_gets_its_own_folder() {
    let h = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(h.path().join(".config/BraveSoftware/Brave-Origin")).unwrap();
    assert_eq!(
        user(h.path(), false),
        vec![(
            h.path()
                .join(".config/BraveSoftware/Brave-Origin/NativeMessagingHosts"),
            Family::Chromium
        )]
    );
    std::fs::create_dir_all(h.path().join(".config/BraveSoftware/Brave-Browser")).unwrap();
    assert_eq!(user(h.path(), false).len(), 2);
}

/// Brave, Brave Origin and their channels read Chrome's folder on macOS, even with no Chrome.
#[test]
fn brave_on_macos_gets_chromes_folder() {
    for folder in ["BraveSoftware/Brave-Browser", "BraveSoftware/Brave-Origin"] {
        let m = tempfile::tempdir().unwrap();
        let support = m.path().join("Library/Application Support");
        std::fs::create_dir_all(support.join(folder)).unwrap();
        assert_eq!(
            user(m.path(), true),
            vec![(
                support.join("Google/Chrome/NativeMessagingHosts"),
                Family::Chromium
            )],
            "{folder}"
        );
    }
}

/// Every folder the table lists, alone in a home folder, gets the manifest where that
/// browser reads it: its own `NativeMessagingHosts` (Chromium's family; on macOS the one it
/// reads instead, when the table says so), or Mozilla's (Firefox's family).
#[test]
fn every_listed_folder_is_covered() {
    for b in BROWSERS {
        for mac in [false, true] {
            let folders: Vec<&str> = if mac {
                b.mac_data.to_vec()
            } else {
                b.linux_config.iter().chain(b.linux_home).copied().collect()
            };
            for folder in folders {
                let h = tempfile::tempdir().unwrap();
                let home = h.path();
                let support = home.join("Library/Application Support");
                let data = if mac {
                    support.join(folder)
                } else if b.linux_home.contains(&folder) {
                    home.join(folder)
                } else {
                    home.join(".config").join(folder)
                };
                std::fs::create_dir_all(&data).unwrap();
                let want = match (b.family, mac) {
                    (Family::Chromium, true) => match b.mac_hosts {
                        Some(hosts) => support.join(hosts).join("NativeMessagingHosts"),
                        None => data.join("NativeMessagingHosts"),
                    },
                    (Family::Chromium, false) => data.join("NativeMessagingHosts"),
                    (Family::Gecko, true) => support.join("Mozilla/NativeMessagingHosts"),
                    (Family::Gecko, false) => home.join(".mozilla/native-messaging-hosts"),
                };
                let got = user(home, mac);
                assert!(
                    got.contains(&(want.clone(), b.family)),
                    "{} ({folder}, mac {mac}): {got:?} lacks {want:?}",
                    b.name
                );
            }
        }
    }
}

/// #266: a browser that reads the package's manifest for everyone, naming this helper, gets
/// no user folder; a manifest naming another program, or one that doesn't run, doesn't count.
/// Mozilla's user folder stays while a fork that reads only it is there.
#[cfg(unix)]
#[test]
fn a_manifest_for_everyone_covers_its_browsers() {
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();
    let (root, home) = (t.path().join("root"), t.path().join("home"));
    for d in [
        ".config/google-chrome",
        ".config/BraveSoftware/Brave-Browser",
        ".config/opera",
        ".mozilla",
    ] {
        std::fs::create_dir_all(home.join(d)).unwrap();
    }
    let helper = root.join("usr/bin/dannexdownloadmanager-nmhost");
    std::fs::create_dir_all(helper.parent().unwrap()).unwrap();
    std::fs::write(&helper, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let system = |d: &str, program: &Path| {
        let dir = root.join(d.trim_start_matches('/'));
        std::fs::create_dir_all(&dir).unwrap();
        let json = serde_json::json!({ "name": "x", "path": program, "type": "stdio" });
        std::fs::write(dir.join(HOST_MANIFEST), json.to_string()).unwrap();
    };
    let dirs = |host: Option<&Path>| -> Vec<PathBuf> {
        host_dirs_in(&root, &home, &home.join(".config"), false, false, host)
            .into_iter()
            .map(|(d, _)| d.strip_prefix(&home).unwrap().to_owned())
            .collect()
    };
    let all = |names: &[&str]| -> Vec<PathBuf> { names.iter().map(PathBuf::from).collect() };
    let chrome = ".config/google-chrome/NativeMessagingHosts";
    let brave = ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts";
    let opera = ".config/opera/NativeMessagingHosts";
    let mozilla = ".mozilla/native-messaging-hosts";
    assert_eq!(dirs(Some(&helper)), all(&[chrome, brave, opera, mozilla]));

    // Chrome's for everyone: Chrome and Brave read it, Opera doesn't.
    system(ETC_CHROME, &helper);
    assert_eq!(dirs(Some(&helper)), all(&[opera, mozilla]));
    // Unregistering (no helper given) still sees every user folder.
    assert_eq!(dirs(None), all(&[chrome, brave, opera, mozilla]));
    // Firefox's, in lib64 (Fedora's).
    system(MOZILLA[1], &helper);
    assert_eq!(dirs(Some(&helper)), all(&[opera]));
    // Zen reads only Mozilla's user folder: it stays.
    std::fs::create_dir_all(home.join(".zen")).unwrap();
    assert_eq!(dirs(Some(&helper)), all(&[opera, mozilla]));
    std::fs::remove_dir(home.join(".zen")).unwrap();

    // Another helper (an AppImage's copy) isn't covered by the package's.
    let other = t.path().join("copy/dannexdownloadmanager-nmhost");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::copy(&helper, &other).unwrap();
    assert_eq!(dirs(Some(&other)), all(&[chrome, brave, opera, mozilla]));
    // A manifest naming a helper that can't run covers nothing.
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(dirs(Some(&helper)), all(&[chrome, brave, opera, mozilla]));
}

/// #685: Helium alone, on Linux, reads the package's manifest for everyone in Chromium's
/// folder (or Chrome's): no file of DDM's left in its own folder in the home.
#[cfg(unix)]
#[test]
fn a_manifest_for_everyone_covers_helium() {
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();
    let (root, home) = (t.path().join("root"), t.path().join("home"));
    std::fs::create_dir_all(home.join(".config/net.imput.helium")).unwrap();
    let helper = root.join("usr/bin/dannexdownloadmanager-nmhost");
    std::fs::create_dir_all(helper.parent().unwrap()).unwrap();
    std::fs::write(&helper, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let dirs = || -> Vec<PathBuf> {
        host_dirs_in(
            &root,
            &home,
            &home.join(".config"),
            false,
            false,
            Some(&helper),
        )
        .into_iter()
        .map(|(d, _)| d.strip_prefix(&home).unwrap().to_owned())
        .collect()
    };
    let own = PathBuf::from(".config/net.imput.helium/NativeMessagingHosts");
    assert_eq!(dirs(), std::slice::from_ref(&own));
    for etc in [ETC_CHROMIUM, ETC_CHROME] {
        let dir = root.join(etc.trim_start_matches('/'));
        std::fs::create_dir_all(&dir).unwrap();
        let json = serde_json::json!({ "name": "x", "path": helper, "type": "stdio" });
        std::fs::write(dir.join(HOST_MANIFEST), json.to_string()).unwrap();
        assert!(dirs().is_empty(), "{etc}");
        std::fs::remove_file(dir.join(HOST_MANIFEST)).unwrap();
        assert_eq!(dirs(), std::slice::from_ref(&own));
    }
}

/// #685: the external extension folders, each with the store's address as its browser names
/// it. One user: Chrome's only on macOS, Helium's own data folders (each channel's) on Linux
/// and macOS, only those there, by Helium's own name for the store. Everyone: Chrome's, for
/// Chrome only (Helium would read macOS's before its own).
#[test]
fn external_extension_folders() {
    use crate::extension::{HELIUM_STORE_UPDATE_URL as HELIUM, STORE_UPDATE_URL as GOOGLE};
    let t = tempfile::tempdir().unwrap();
    let (root, home) = (t.path().join("root"), t.path().join("home"));
    let config = home.join(".config");
    let user = |mac| external_dirs_in(&root, &home, &config, mac, false);
    let everyone = |mac| external_dirs_in(&root, &home, &config, mac, true);
    assert!(user(false).is_empty() && user(true).is_empty());
    assert!(everyone(false).is_empty() && everyone(true).is_empty());

    // Linux: Chrome reads none in the home folder; Helium its own.
    std::fs::create_dir_all(config.join("google-chrome")).unwrap();
    assert!(user(false).is_empty());
    std::fs::create_dir_all(config.join("net.imput.helium.dev")).unwrap();
    std::fs::create_dir_all(config.join("net.imput.helium")).unwrap();
    assert_eq!(
        user(false),
        [
            (config.join("net.imput.helium/External Extensions"), HELIUM),
            (
                config.join("net.imput.helium.dev/External Extensions"),
                HELIUM
            ),
        ]
    );

    // Edge's own too, by the store's address.
    let edge = config.join("microsoft-edge");
    std::fs::create_dir_all(&edge).unwrap();
    assert_eq!(user(false)[0], (edge.join("External Extensions"), GOOGLE));

    // macOS: Chrome's and Helium's, each by its own name for the store.
    let support = home.join("Library/Application Support");
    std::fs::create_dir_all(support.join("net.imput.helium")).unwrap();
    assert_eq!(
        user(true),
        [(support.join("net.imput.helium/External Extensions"), HELIUM)]
    );
    std::fs::create_dir_all(support.join("Google/Chrome")).unwrap();
    assert_eq!(
        user(true),
        [
            (support.join("Google/Chrome/External Extensions"), GOOGLE),
            (support.join("net.imput.helium/External Extensions"), HELIUM),
        ]
    );

    // Everyone's: Chrome's, only where Chrome is; never for Helium alone.
    std::fs::create_dir_all(root.join("Applications/Helium.app")).unwrap();
    std::fs::create_dir_all(root.join("opt/helium")).unwrap();
    assert!(everyone(true).is_empty() && everyone(false).is_empty());
    std::fs::create_dir_all(root.join("Applications/Google Chrome.app")).unwrap();
    std::fs::create_dir_all(root.join("opt/google/chrome")).unwrap();
    assert_eq!(
        everyone(true),
        [(
            root.join("Library/Application Support/Google/Chrome/External Extensions"),
            GOOGLE
        )]
    );
    assert_eq!(
        everyone(false),
        [(root.join("usr/share/google-chrome/extensions"), GOOGLE)]
    );
    // Edge's on Linux, where Edge is.
    std::fs::create_dir_all(root.join("opt/microsoft/msedge")).unwrap();
    assert_eq!(
        everyone(false)[1],
        (root.join("usr/share/microsoft-edge/extensions"), GOOGLE)
    );
    assert_eq!(everyone(true).len(), 1);
}

/// The folders for everyone each browser reads are in the list the packages ship.
#[test]
fn every_browsers_system_folder_is_shipped() {
    for b in BROWSERS {
        for d in b.linux_system {
            assert!(
                LINUX_SYSTEM_HOST_DIRS
                    .iter()
                    .any(|(x, f)| x == d && *f == b.family),
                "{} reads {d}",
                b.name
            );
        }
    }
}

#[test]
fn a_manifests_program() {
    let d = tempfile::tempdir().unwrap();
    let m = d.path().join("host.json");
    let abs = d.path().join("elsewhere").join("host");
    let json = serde_json::json!({ "name": "x", "path": abs, "type": "stdio" });
    std::fs::write(&m, json.to_string()).unwrap();
    assert_eq!(manifest_program(&m), Some(abs));
    std::fs::write(&m, r#"{"name":"x","path":"host.exe"}"#).unwrap();
    assert_eq!(manifest_program(&m), Some(d.path().join("host.exe")));
    for bad in [r#"{"name":"x"}"#, r#"{"path":""}"#, "not json"] {
        std::fs::write(&m, bad).unwrap();
        assert_eq!(manifest_program(&m), None, "{bad}");
    }
    assert_eq!(manifest_program(&d.path().join("none.json")), None);
}
