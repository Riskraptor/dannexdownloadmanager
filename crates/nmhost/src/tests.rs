use super::*;

mod messages;
mod video;

/// Safari's copy of the helper, inside the app's extension, finds the app it opens.
#[test]
fn safari_helper_finds_its_app() {
    let exe = std::path::Path::new(
        "/Applications/Dannex Download Manager.app/Contents/PlugIns/Dannex Download Manager.appex/Contents/MacOS/dannexdownloadmanager-nmhost",
    );
    assert_eq!(
        bundle_of(exe),
        Some(PathBuf::from("/Applications/Dannex Download Manager.app"))
    );
    assert_eq!(bundle_of(std::path::Path::new("/usr/bin/nmhost")), None);
}

/// Linux: DDM started by a browser gets the person's environment, without what the browser (here
/// one in an AppImage, with a wrapper that names its own libraries) put there for itself.
#[test]
fn ddm_gets_none_of_the_browsers_libraries() {
    use std::ffi::OsString;
    let vars = |v: &[(&str, &str)]| -> Vec<(OsString, OsString)> {
        v.iter().map(|(n, v)| (n.into(), v.into())).collect()
    };
    let changed = |env: &[(&str, &str)], browser: Option<&str>| {
        let mut c: Vec<(String, Option<String>)> =
            without_the_browsers(&vars(env), browser.map(std::path::Path::new))
                .into_iter()
                .map(|(n, v)| {
                    (
                        n.into_string().unwrap(),
                        v.map(|v| v.into_string().unwrap()),
                    )
                })
                .collect();
        c.sort();
        c
    };
    let gone = |n: &str| (n.to_owned(), None);
    let now = |n: &str, v: &str| (n.to_owned(), Some(v.to_owned()));
    assert_eq!(
        changed(
            &[
                ("HOME", "/home/u"),
                ("PATH", "/tmp/.mount_x/usr/bin:/usr/bin:/bin"),
                ("APPIMAGE", "/home/u/Apps/browser.AppImage"),
                ("APPDIR", "/tmp/.mount_x"),
                ("OWD", "/home/u"),
                ("ARGV0", "browser"),
                ("LD_PRELOAD", "/tmp/.mount_x/usr/lib/exec.so"),
                ("GTK_PATH", "/tmp/.mount_x/usr/lib/gtk-3.0"),
                ("LD_LIBRARY_PATH", "/tmp/.mount_x/usr/lib:/opt/cuda/lib"),
            ],
            Some("/tmp/.mount_x/usr/lib/browser"),
        ),
        [
            gone("APPDIR"),
            gone("APPIMAGE"),
            gone("ARGV0"),
            gone("GTK_PATH"),
            now("LD_LIBRARY_PATH", "/opt/cuda/lib"),
            gone("LD_PRELOAD"),
            gone("OWD"),
            now("PATH", "/usr/bin:/bin"),
        ]
    );
    // An installed browser whose wrapper names its own folder; the person's entry stays.
    assert_eq!(
        changed(
            &[
                (
                    "LD_LIBRARY_PATH",
                    "/opt/google/chrome:/opt/google/chrome/lib:/opt/mine"
                ),
                ("XDG_DATA_DIRS", "/usr/local/share:/usr/share"),
            ],
            Some("/opt/google/chrome/chrome"),
        ),
        [now("LD_LIBRARY_PATH", "/opt/mine")]
    );
    // Nothing of a browser's: nothing changes, whatever its folder is.
    let plain = [
        ("LD_LIBRARY_PATH", "/opt/mine:/usr/lib"),
        ("PATH", "/usr/bin"),
    ];
    assert!(changed(&plain, Some("/usr/lib/firefox/firefox")).is_empty());
    assert!(changed(&plain, None).is_empty());
    assert!(changed(&[("APPDIR", "/"), ("PATH", "/usr/bin")], None) == [gone("APPDIR")]);
}

/// The Chrome Web Store's copy and the app folder's (unpacked) both connect, and both are
/// served: the manifest's allowed_origins and the host's own caller check agree.
#[test]
fn store_and_unpacked_extensions_both_allowed() {
    let manifest = chromium_manifest(&this_program().unwrap());
    for id in chromium_ids() {
        let o = format!("chrome-extension://{id}/");
        assert!(
            manifest["allowed_origins"]
                .as_array()
                .unwrap()
                .contains(&serde_json::json!(o)),
            "{manifest}"
        );
        assert!(our_caller(&[o]));
    }
    assert!(!our_caller(&[
        "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/".into()
    ]));
}

/// #3: what the browser hands over is timed in DDM's log, never a question, a setting or a
/// notice; the line names no address or file.
#[test]
fn only_hand_overs_are_timed() {
    let msg = |raw: &str| serde_json::from_str::<Message>(raw).unwrap();
    assert!(hands_over(&msg(r#"{"url":"https://x.test/a.zip"}"#)));
    assert!(hands_over(&msg(r#"{"links":["https://x.test/a.zip"]}"#)));
    assert!(hands_over(&msg(
        r#"{"url":"https://x.test/watch","video":true}"#
    )));
    assert!(!hands_over(&msg(r#"{"rules":true}"#)));
    assert!(!hands_over(&msg(r#"{"hello":true}"#)));
    assert!(!hands_over(&msg(
        r#"{"url":"https://x.test/watch","panel":true}"#
    )));
    assert!(!hands_over(&msg(r#"{"videoPoll":{"token":"t"}}"#)));
    assert_eq!(
        handed_line(3, 1, 9),
        "start time: browser integration: handed to DDM in 9 ms (1 ms reading Options; the message came 3 ms after the host started)"
    );
}

/// #3: without a browser of the user's own (Add browser...), the program that started the
/// host isn't looked for: a snapshot of every process, for every download.
#[test]
fn no_added_browser_no_caller_lookup() {
    let rules = mdm_ipc::capture::CaptureRules::default();
    assert!(rules.custom_browsers.is_empty());
    assert_eq!(custom_browser(&rules), None);
    // The caller is looked for (once) only with one added, and named when it is that one.
    let added = mdm_ipc::capture::CaptureRules {
        custom_browsers: vec![("Nobody".into(), r"C:\nowhere\none.exe".into())],
        ..Default::default()
    };
    assert_eq!(
        custom_browser(&added),
        None,
        "not the program that started it"
    );
}

#[test]
fn web_and_ftp_links_are_downloadable() {
    assert!(downloadable("https://x.org/a.zip") && downloadable("FTP://x.org/a.iso"));
    assert!(downloadable("ftps://x/a") && downloadable("ftpes://x/a"));
    assert!(!downloadable("file:///C:/a") && !downloadable("javascript:alert(1)"));
}

/// Download with DDM on a magnet link: one line, a magnet's own form; never by itself.
#[test]
fn magnet_links_go_when_asked_for() {
    assert!(is_magnet(
        "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10"
    ));
    assert!(is_magnet("MAGNET:?xt=urn:btmh:1220abc&dn=x"));
    assert!(!is_magnet("magnet:"), "no query: nothing to look up");
    assert!(!is_magnet("magnet:?xt=urn:btih:abc\nx"), "one line");
    assert!(!is_magnet(&format!("magnet:?xt={}", "a".repeat(20_000))));
    assert!(
        !downloadable("magnet:?xt=urn:btih:abc"),
        "not a download by itself"
    );
    // Taken by itself (not asked for), a magnet is refused as before, not delivered.
    let raw = r#"{"url":"magnet:?xt=urn:btih:abc","userAgent":"UA","brands":[],"v":"0.6.6"}"#;
    let m: Message = serde_json::from_str(raw).unwrap();
    assert!(!m.explicit);
    let r = answer(m, &mdm_ipc::capture::CaptureRules::default());
    assert!(!r.ok, "refused: {:?}", r.error);
}

/// Download with DDM on an eD2k link: one line, an eD2k link's own form; never by itself (a
/// click on one is the system's ed2k: handler's).
#[test]
fn ed2k_links_go_when_asked_for() {
    assert!(is_ed2k(
        "ed2k://|file|debian.iso|734003200|0123456789ABCDEF0123456789ABCDEF|/"
    ));
    assert!(is_ed2k("ED2K://|server|203.0.113.5|4661|/"));
    assert!(!is_ed2k("ed2k://"), "no link in it");
    assert!(!is_ed2k("ed2k://|file|a\n|1|/"), "one line");
    assert!(!is_ed2k(&format!(
        "ed2k://|file|{}|1|/",
        "a".repeat(20_000)
    )));
    assert!(!downloadable("ed2k://|server|203.0.113.5|4661|/"));
    let raw =
        r#"{"url":"ed2k://|server|203.0.113.5|4661|/","userAgent":"UA","brands":[],"v":"0.6.6"}"#;
    let m: Message = serde_json::from_str(raw).unwrap();
    let r = answer(m, &mdm_ipc::capture::CaptureRules::default());
    assert!(!r.ok, "refused by itself: {:?}", r.error);
}

#[test]
fn only_our_extension_in_either_browser() {
    let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    for id in chromium_ids() {
        assert!(our_caller(&s(&[&format!("chrome-extension://{id}/")])));
    }
    assert!(our_caller(&s(&[r"C:\x\host.firefox.json", FIREFOX_ID])));
    assert!(!our_caller(&s(&["chrome-extension://someoneelse/"])));
    assert!(!our_caller(&s(&[r"C:\x\host.json", "evil@example.com"])));
    assert!(!our_caller(&[]));
    // Each caller is told apart: Test browser integration names its copy.
    let unpacked = s(&["chrome-extension://nphkobgebehllokfnmfdchmcbolllkif/"]);
    assert_eq!(caller_copy(&unpacked), "unpacked");
    let store = s(&[&format!("chrome-extension://{STORE_ID}/")]);
    let listed = mdm_ipc::extension::store_id().is_some();
    assert_eq!(caller_copy(&store), if listed { "store" } else { "" });
    let firefox = s(&["host.firefox.json", FIREFOX_ID]);
    assert_eq!(caller_copy(&firefox), "firefox");
    assert_eq!(caller_copy(&s(&["chrome-extension://someoneelse/"])), "");
}

#[test]
fn options_decide_what_is_taken() {
    let mut rules = mdm_ipc::capture::CaptureRules::default();
    let ua = "Mozilla/5.0 (Windows NT 10.0) Chrome/141.0.0.0 Safari/537.36";
    let msg = |url: &str, name: &str| Message {
        url: url.into(),
        filename: Some(name.into()),
        user_agent: Some(ua.into()),
        ..Default::default()
    };
    // Not a listed type: left to the browser, nothing delivered.
    let r = answer(msg("https://example.com/page.html", "page.html"), &rules);
    assert!(!r.ok && r.error.unwrap().contains("FileType"));
    // An excluded site.
    let r = answer(
        msg("https://dl.update.microsoft.com/kb.exe", "kb.exe"),
        &rules,
    );
    assert!(!r.ok && r.error.unwrap().contains("Site"));
    // The browser off in Options.
    rules.browsers = vec![("Google Chrome".into(), false)];
    let r = answer(
        msg(
            "https://example.com/a.zip",
            "C:\\Users\\u\\Downloads\\a.zip",
        ),
        &rules,
    );
    assert!(!r.ok && r.error.unwrap().contains("Browser"));
    // The rules themselves.
    let r = answer(
        Message {
            rules: true,
            ..Default::default()
        },
        &rules,
    );
    assert!(r.ok && r.types.unwrap().contains("ZIP"));
    assert_eq!(file_name_of(&msg("https://x.org/f/b.rar?x=1", "")), "b.rar");
    // A site left alone, its file on another server: by the page, or the referrer, it came from.
    let alone = mdm_ipc::capture::CaptureRules {
        excluded_sites: "shop.test".into(),
        ..Default::default()
    };
    let file = || msg("https://files.cdn.test/a.zip", "a.zip");
    assert!(verdict(&file(), &alone).is_ok());
    for from in [
        Message {
            referrer: Some("https://www.shop.test/".into()),
            ..file()
        },
        Message {
            page_url: Some("https://shop.test/orders/7".into()),
            ..file()
        },
    ] {
        assert_eq!(
            verdict(&from, &alone),
            Err(mdm_ipc::capture::Declined::PageSite)
        );
        assert!(verdict(&from, &mdm_ipc::capture::CaptureRules::default()).is_ok());
        let asked = Message {
            explicit: true,
            ..from
        };
        assert!(verdict(&asked, &alone).is_ok(), "asked for: always");
    }
    // Right-click → Download with Dannex Download Manager: any link, whatever Options say.
    let mut page = msg("https://example.com/page.html", "");
    assert!(verdict(&page, &rules).is_err());
    page.explicit = true;
    assert!(verdict(&page, &rules).is_ok());
    rules.advanced_integration = false;
    assert!(verdict(&page, &rules).is_ok());
}
