use super::*;

const CHROME_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";
const EDGE_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36 Edg/141.0.0.0";
const FIREFOX_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:145.0) Gecko/20100101 Firefox/145.0";
const CHROME: &str = "Google Chrome";
const EDGE: &str = "Microsoft Edge";
const FIREFOX: &str = "Mozilla Firefox";

/// #424: the list of sites as a file and back: one a line, duplicates (whatever their case)
/// not added, what isn't a site left out.
#[test]
fn sites_export_and_import() {
    assert_eq!(sites_to_text("a.test *.b.test"), "a.test\n*.b.test\n");
    assert_eq!(sites_to_text(""), "");
    let (merged, added) = merge_sites(
        "a.test b.test",
        "A.TEST\r\nc.test  d.test\n*.e.test\nbad<name\n",
    );
    assert_eq!(merged, "a.test b.test c.test d.test *.e.test");
    assert_eq!(added, 3);
    assert_eq!(merge_sites("a.test", "").0, "a.test");
}

#[test]
fn browsers_by_name() {
    assert_eq!(browser_named(CHROME_UA, &[]), CHROME);
    assert_eq!(browser_named(EDGE_UA, &[]), EDGE);
    assert_eq!(browser_named(FIREFOX_UA, &[]), FIREFOX);
    let brands = |b: &[&str]| b.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        browser_named(CHROME_UA, &brands(&["Not.A/Brand", "Chromium", "Brave"])),
        "Brave Browser"
    );
    assert_eq!(
        browser_named(CHROME_UA, &brands(&["Chromium", "Google Chrome"])),
        CHROME
    );
    assert_eq!(browser_named(CHROME_UA, &brands(&["Opera"])), "Opera");
    // #41: Firefox's forks by runtime.getBrowserInfo's name; Firefox itself by its UA.
    assert_eq!(browser_named(FIREFOX_UA, &brands(&["Zen"])), "Zen Browser");
    assert_eq!(
        browser_named(FIREFOX_UA, &brands(&["LibreWolf"])),
        "LibreWolf"
    );
    assert_eq!(browser_named(FIREFOX_UA, &brands(&["Firefox"])), FIREFOX);
    // Helium's brands are Chrome's (spoofed on purpose).
    assert_eq!(
        browser_named(
            CHROME_UA,
            &brands(&["Chromium", "Google Chrome", "Not.A/Brand"])
        ),
        CHROME
    );
}

#[test]
fn the_video_button_follows_its_options() {
    let mut r = CaptureRules {
        video_panel_sites: "*.example.com tube.test".into(),
        ..CaptureRules::default()
    };
    assert!(r.panel_on("https://videos.site/watch?v=1", None, CHROME));
    assert!(
        !r.panel_on("https://www.example.com/v", None, CHROME),
        "a listed site"
    );
    assert!(
        !r.panel_on("https://example.com/v", None, CHROME),
        "*. takes the domain too"
    );
    assert!(!r.panel_on("https://TUBE.test/v", None, FIREFOX));
    r.browsers = vec![("Mozilla Firefox".into(), false)];
    assert!(
        !r.panel_on("https://videos.site/", None, FIREFOX),
        "a browser not captured"
    );
    assert!(r.panel_on("https://videos.site/", None, CHROME));
    r.video_panel = false;
    assert!(!r.panel_on("https://videos.site/", None, CHROME));
    // #532: a name without `*.` takes its subdomains (www. above all); a player embedded
    // from another site follows the tab's site.
    r.video_panel = true;
    r.video_panel_sites = "quiet.test".into();
    assert!(!r.panel_on("https://www.quiet.test/v", None, CHROME));
    assert!(!r.panel_on("https://quiet.test/v", None, CHROME));
    assert!(r.panel_on("https://notquiet.test/v", None, CHROME));
    assert!(!r.panel_on(
        "https://videos.site/embed/1",
        Some("https://www.quiet.test/post"),
        CHROME
    ));
    assert!(r.panel_on(
        "https://videos.site/embed/1",
        Some("https://blog.site/"),
        CHROME
    ));
    assert!(r.panel_on("https://videos.site/embed/1", Some(""), CHROME));
    r.video_panel = true;
    r.advanced_integration = false;
    assert!(!r.panel_on("https://videos.site/", None, CHROME));
}

/// Options → General → Keys...: a combination saved in any order or case is one of the
/// choices; anything else is none; the same keys for both leave the link to the browser.
#[test]
fn the_click_keys_are_one_of_the_choices() {
    for c in KEY_CHOICES {
        assert_eq!(key_choice(c), c);
    }
    assert_eq!(key_choice("Alt+Ctrl"), "ctrl+alt");
    assert_eq!(key_choice(" shift + ALT "), "alt+shift");
    assert_eq!(key_choice("control+option"), "ctrl+alt");
    assert_eq!(key_choice("alt+alt"), "alt");
    assert_eq!(key_choice("meta"), "");
    assert_eq!(key_choice("alt+win"), "");
    assert_eq!(key_choice(""), "");
    let mut r = CaptureRules::default();
    assert_eq!(
        r.click_keys(),
        ("alt", "ctrl+alt", ""),
        "the defaults: no take keys"
    );
    r.key_force = "ALT".into();
    assert_eq!(
        r.click_keys(),
        ("alt", "", ""),
        "the same keys: the browser's"
    );
    r.key_prevent = String::new();
    assert_eq!(r.click_keys(), ("", "alt", ""));
    // The take keys: their own, or none when another list has them.
    r.key_take = "shift".into();
    assert_eq!(r.click_keys(), ("", "alt", "shift"));
    r.key_take = "Alt".into();
    assert_eq!(r.click_keys(), ("", "alt", ""));
    r.key_force = String::new();
    assert_eq!(r.click_keys(), ("", "", "alt"));
    // Saved before Keys... had them: the defaults.
    let old: CaptureRules = serde_json::from_str(r#"{"auto_types":"ZIP"}"#).unwrap();
    assert_eq!(old.click_keys(), ("alt", "ctrl+alt", ""));
}

/// Customize DDM menu items...: every item unless listed off; an item this version doesn't
/// know (a later one's) changes nothing.
#[test]
fn the_menu_items_shown() {
    let mut r = CaptureRules::default();
    assert_eq!(r.menu_shown(), MENU_ITEMS.to_vec());
    r.browser_menu_hidden = vec!["images".into(), "later".into(), "all".into()];
    assert_eq!(r.menu_shown(), vec!["link", "selected", "media", "tabs"]);
    r.browser_menu_hidden = MENU_ITEMS.iter().map(|s| s.to_string()).collect();
    assert!(r.menu_shown().is_empty());
}

/// Download panels: for videos, sounds or both (neither: off), its first corner.
#[test]
fn the_panels_kinds_and_corner() {
    let mut r = CaptureRules::default();
    assert_eq!(r.panel_corner(), "top-right");
    r.video_panel_corner = "bottom-left".into();
    assert_eq!(r.panel_corner(), "bottom-left");
    r.video_panel_corner = "middle".into();
    assert_eq!(r.panel_corner(), "top-right");
    assert_eq!((r.panel_size(), r.panel_look()), ("normal", "auto"));
    r.video_panel_size = "large".into();
    r.video_panel_look = "dark".into();
    assert_eq!((r.panel_size(), r.panel_look()), ("large", "dark"));
    r.video_panel_size = "huge".into();
    r.video_panel_look = "pink".into();
    assert_eq!((r.panel_size(), r.panel_look()), ("normal", "auto"));
    r.video_panel_video = false;
    assert!(
        r.panel_on("https://videos.site/", None, CHROME),
        "sounds only"
    );
    r.video_panel_audio = false;
    assert!(!r.panel_on("https://videos.site/", None, CHROME), "neither");
    let old: CaptureRules = serde_json::from_str(r#"{"video_panel":true}"#).unwrap();
    assert!(old.video_panel_video && old.video_panel_audio && old.video_panel_min_s == 0);
}

#[test]
fn small_files_by_options() {
    let mut r = CaptureRules::default();
    assert!(!r.too_small(Some(10)), "any size by default");
    r.capture_min_kb = 100;
    assert!(r.too_small(Some(15 * 1024)));
    assert!(!r.too_small(Some(100 * 1024)) && !r.too_small(None) && !r.too_small(Some(0)));
}

#[test]
fn a_site_is_added_once() {
    assert_eq!(add_site("", "Video.Site"), "video.site");
    assert_eq!(add_site("a.test", "b.test"), "a.test b.test");
    assert_eq!(
        add_site("*.b.test", "www.b.test"),
        "*.b.test",
        "already covered"
    );
    assert_eq!(add_site("a.test", " "), "a.test");
    assert_eq!(add_site("a.test", "b.test *"), "a.test", "one host only");
    assert_eq!(add_site("a.test", "*"), "a.test");
}

#[test]
fn the_defaults_take_listed_types_from_any_browser() {
    let r = CaptureRules::default();
    assert_eq!(
        r.accepts("https://example.com/a/setup.exe", "setup.exe", CHROME),
        Ok(())
    );
    assert_eq!(
        r.accepts(
            "https://example.com/movie.part.r01",
            "movie.part.r01",
            FIREFOX
        ),
        Ok(())
    );
    assert_eq!(
        r.accepts("https://example.com/page.html", "page.html", CHROME),
        Err(Declined::FileType)
    );
    // #39: a .torrent, by default (Add torrent shows what it holds); a list saved before keeps
    // what it had.
    assert_eq!(
        r.accepts("https://example.com/dl/set.torrent", "set.torrent", CHROME),
        Ok(())
    );
    let saved: CaptureRules = serde_json::from_str(r#"{"auto_types":"ZIP EXE"}"#).unwrap();
    assert_eq!(
        saved.accepts("https://example.com/dl/set.torrent", "set.torrent", CHROME),
        Err(Declined::FileType)
    );
}

#[test]
fn excluded_sites_addresses_and_browsers_are_left_to_the_browser() {
    let mut r = CaptureRules::default();
    assert_eq!(
        r.accepts("https://dl.update.microsoft.com/x.exe", "x.exe", CHROME),
        Err(Declined::Site)
    );
    r.excluded_addresses = vec!["https://example.com/private/*".into()];
    assert_eq!(
        r.accepts("https://example.com/private/a.zip", "a.zip", CHROME),
        Err(Declined::Address)
    );
    assert_eq!(
        r.accepts("https://example.com/public/a.zip", "a.zip", CHROME),
        Ok(())
    );
    r.browsers = vec![
        ("Microsoft Edge".into(), false),
        ("Google Chrome".into(), true),
    ];
    assert_eq!(
        r.accepts("https://example.com/a.zip", "a.zip", EDGE),
        Err(Declined::Browser)
    );
    assert_eq!(
        r.accepts("https://example.com/a.zip", "a.zip", CHROME),
        Ok(())
    );
    r.advanced_integration = false;
    assert_eq!(
        r.accepts("https://example.com/a.zip", "a.zip", CHROME),
        Err(Declined::IntegrationOff)
    );
}

/// A site left alone counts for its subdomains however it is written, a `*` anywhere is any run of
/// characters, and a last dot changes nothing (tools/extension/test/asked.mjs: the extension's
/// reading of the same list).
#[test]
fn a_listed_site_takes_its_subdomains() {
    for (host, pattern, listed) in [
        ("example.com", "example.com", true),
        ("www.example.com", "example.com", true),
        ("a.b.example.com", "*.example.com", true),
        ("example.com", "*.example.com", true),
        ("badexample.com", "example.com", false),
        ("com", "example.com", false),
        ("example.com", "Example.com.", true),
        ("example.com", "https://example.com:8080/private", true),
        ("cdn12.example.com", "cdn*.example.com", true),
        ("eu.cdn12.example.com", "cdn*.example.com", true),
        ("example.com", "cdn*.example.com", false),
        ("example.org", "example.*", true),
        ("example.com", "", false),
        ("example.com", "*.", false),
        ("example.com", "*", false),
        ("example.com", "*.*", false),
    ] {
        assert_eq!(site_listed(host, pattern), listed, "{host} on {pattern:?}");
    }
    assert_eq!(host_of("https://Example.com./a.zip"), "example.com");
    let r = CaptureRules {
        excluded_sites: "example.com.".into(),
        ..CaptureRules::default()
    };
    for url in ["https://example.com/a.zip", "https://dl.example.com./a.zip"] {
        assert_eq!(r.accepts(url, "a.zip", CHROME), Err(Declined::Site));
    }
    assert!(r.site_excluded("https://www.example.com/page"));
}

#[test]
fn hosts_and_patterns() {
    assert_eq!(
        host_of("https://user:pw@Example.COM:8080/x?y"),
        "example.com"
    );
    assert_eq!(host_of("http://[::1]:80/"), "::1");
    assert!(host_matches("a.b.example.com", "*.example.com"));
    assert!(host_matches("example.com", "*.example.com"));
    assert!(!host_matches("badexample.com", "*.example.com"));
    assert!(wildcard("*/files/*.zip", "https://x.org/files/a.zip"));
    assert!(address_matches(
        "example.com/private/*",
        "https://Example.com/private/a.zip"
    ));
    assert!(address_matches(
        "https://example.com/private/*",
        "https://example.com/private/a"
    ));
    assert!(!address_matches(
        "https://example.com/private/*",
        "http://example.com/private/a"
    ));
    assert!(!address_matches(" ", "https://x.org/"));
    assert!(!wildcard("*/files/*.zip", "https://x.org/files/a.rar"));
}

#[test]
fn an_earlier_default_list_becomes_todays_and_an_edited_one_stays() {
    for old in EARLIER_AUTO_TYPES {
        assert_eq!(upgraded_types(old), Some(DEFAULT_AUTO_TYPES));
        // In another order or case: the same list, never edited.
        let shuffled: Vec<String> = old.split(' ').rev().map(str::to_lowercase).collect();
        assert_eq!(
            upgraded_types(&shuffled.join("  ")),
            Some(DEFAULT_AUTO_TYPES)
        );
    }
    // 0.2.4's list: a .dmg, .deb or .webm is taken once upgraded (#208).
    let r = CaptureRules {
        auto_types: EARLIER_AUTO_TYPES[0].into(),
        ..CaptureRules::default()
    }
    .upgraded();
    for name in [
        "DDM.dmg",
        "mdm_0.3.0_amd64.deb",
        "a.AppImage",
        "clip.webm",
        "x.tar.zst",
    ] {
        assert!(r.auto_type(name), "{name}");
    }
    // Edited by the user: one type more, one less, or their own list: left as it is.
    let more = format!("{} DMG", EARLIER_AUTO_TYPES[0]);
    let less = EARLIER_AUTO_TYPES[1].replace(" ZIP", "");
    for edited in [more.as_str(), less.as_str(), "ZIP RAR", ""] {
        assert_eq!(upgraded_types(edited), None, "{edited:?}");
        let r = CaptureRules {
            auto_types: edited.into(),
            ..CaptureRules::default()
        }
        .upgraded();
        assert_eq!(r.auto_types, edited);
    }
    // Today's needs nothing; it holds every earlier default's types.
    assert_eq!(upgraded_types(DEFAULT_AUTO_TYPES), None);
    for old in EARLIER_AUTO_TYPES {
        for t in old.split(' ') {
            assert!(DEFAULT_AUTO_TYPES.split(' ').any(|n| n == t), "{t}");
        }
    }
}

#[test]
fn todays_big_files_are_taken_and_everyday_browsing_is_not() {
    // #382: an untouched list from before gets them too.
    let earlier = CaptureRules {
        auto_types: EARLIER_AUTO_TYPES[2].into(),
        ..CaptureRules::default()
    };
    assert!(!earlier.auto_type("model.Q4_K_M.gguf"));
    let r = earlier.upgraded();
    for name in [
        "model.Q4_K_M.gguf",
        "model-00001-of-00004.safetensors",
        "sd15.ckpt",
        "weights.pth",
        "model.onnx",
        "train-00000.parquet",
        "scene.glb",
        "part.stl",
        "character.fbx",
        "house.blend",
        "bracket.step",
        "IMG_0001.CR3",
        "cover.psd",
        "book.epub",
        "report.docx",
        "budget.xlsx",
        "disk.vhdx",
        "backup.7z.001",
        "backup.z01",
        "movie.r27",
        "5GB-testfile.dat",
    ] {
        assert!(r.auto_type(name), "{name}");
    }
    for name in [
        "index.html",
        "app.js",
        "style.css",
        "config.json",
        "notes.txt",
        "photo.jpg",
        "logo.png",
        "icon.svg",
        "addon.xpi",
        "addon.crx",
    ] {
        assert!(!r.auto_type(name), "{name}");
    }
}

#[test]
fn a_lone_star_takes_every_file_with_a_type() {
    let r = CaptureRules {
        auto_types: "*".into(),
        ..CaptureRules::default()
    };
    for name in ["model.gguf", "photo.jpg", "anything.xyz123"] {
        assert_eq!(r.accepts("https://x.test/f", name, "Google Chrome"), Ok(()));
    }
    assert!(!r.auto_type("no_extension"));
}

#[test]
fn a_copied_address_is_offered_only_as_it_always_was() {
    // What people copy to paste somewhere else, never a download by default.
    for name in [
        "photo.jpg",
        "logo.png",
        "page.html",
        "font.ttf",
        "scene.glb",
        "model.gguf",
        "a.safetensors",
        "jane.ma",
        "site.ai",
        "cover.psd",
        "winmail.dat",
    ] {
        assert!(!clipboard_type(DEFAULT_AUTO_TYPES, name), "{name}");
        assert!(!clipboard_type("*", name), "{name}, a lone star");
        assert!(!clipboard_type("* ZIP", name), "{name}, a star and more");
    }
    // Every type offered before #382 still is.
    for t in EARLIER_AUTO_TYPES[2].split(' ') {
        let name = format!("a.{}", t.replace('*', "1"));
        assert!(clipboard_type(DEFAULT_AUTO_TYPES, &name), "{name}");
    }
    // A type the user listed themselves; and one they took off.
    assert!(clipboard_type("ZIP XYZ", "a.xyz"));
    assert!(!clipboard_type("ZIP", "a.exe"));
}

#[test]
fn each_refusal_has_a_name_and_a_reason() {
    for d in Declined::ALL {
        assert_eq!(Declined::from_code(d.code()), Some(d));
        assert!(d.reason().contains("Options >"), "{d:?}");
    }
    assert_eq!(Declined::from_code("FileType"), None);
    let mut r = CaptureRules {
        browsers: vec![(EDGE.into(), false)],
        ..CaptureRules::default()
    };
    assert_eq!(r.capture_off(CHROME), None);
    assert_eq!(r.capture_off(EDGE), Some(Declined::Browser));
    r.advanced_integration = false;
    assert_eq!(r.capture_off(CHROME), Some(Declined::IntegrationOff));
    assert!(!r.captures(CHROME));
}

/// Add browser...: a browser the user added is known by its program, whatever its
/// User-Agent says, and has its own switch.
#[test]
fn a_browser_the_user_added_is_known_by_its_program() {
    use std::path::Path;
    let vivaldi = if cfg!(windows) {
        r"C:\Users\me\AppData\Local\Vivaldi\Application\vivaldi.exe"
    } else {
        "/opt/vivaldi/vivaldi-bin"
    };
    let r = CaptureRules {
        browsers: vec![("Vivaldi".into(), false), (CHROME.into(), true)],
        custom_browsers: vec![("Vivaldi".into(), vivaldi.into())],
        ..CaptureRules::default()
    };
    assert_eq!(r.custom_name(Path::new(vivaldi)), Some("Vivaldi"));
    if cfg!(windows) {
        let same = r"\\?\c:/users/ME/AppData/Local/Vivaldi/Application/VIVALDI.EXE";
        assert_eq!(r.custom_name(Path::new(same)), Some("Vivaldi"));
    }
    assert_eq!(r.custom_name(Path::new("/usr/bin/chrome")), None);
    let name = r.custom_name(Path::new(vivaldi)).unwrap();
    assert_eq!(r.capture_off(name), Some(Declined::Browser));
    assert!(r.captures(CHROME));
    // macOS: the app chosen, the program inside it running.
    assert!(same_program(
        Path::new("/Applications/Arc.app"),
        Path::new("/Applications/Arc.app/Contents/MacOS/Arc")
    ));
    assert!(!same_program(
        Path::new("/Applications/Arc"),
        Path::new("/Applications/Arc.app/Contents/MacOS/Arc")
    ));
    assert!(!same_program(Path::new(""), Path::new("")));
}

/// The host reads the list as the app does: a list an editor saved with a byte-order mark
/// (which the app reads) gives Options' rules, not the defaults; one that doesn't read, none.
#[test]
fn the_host_reads_a_list_with_a_byte_order_mark() {
    let list = br#"{"settings": {"capture_min_kb": 12, "advanced_integration": false}}"#;
    let bom = [b"\xef\xbb\xbf".as_slice(), list].concat();
    for bytes in [list.as_slice(), &bom] {
        let r = CaptureRules::from_list(bytes).unwrap();
        assert_eq!(r.capture_min_kb, 12);
        assert!(!r.advanced_integration);
    }
    assert!(CaptureRules::from_list(b"{not json").is_none());
}

/// The host reads a list no further than its settings (the app writes them first): the
/// downloads after them aren't read, whatever they hold; an older list, its settings after its
/// downloads, is read to them.
#[test]
fn the_host_stops_reading_at_the_settings() {
    let ahead = br#"{"version": 2, "settings": {"capture_min_kb": 7}, "items": [ not read"#;
    for r in [
        CaptureRules::from_list(ahead),
        CaptureRules::from_reader(&ahead[..]),
    ] {
        assert_eq!(r.unwrap().capture_min_kb, 7);
    }
    let after = br#"{"items": [{"id": 1, "url": "http://x.test/a.zip"}], "settings": {"capture_min_kb": 9}}"#;
    assert_eq!(
        CaptureRules::from_reader(&after[..])
            .unwrap()
            .capture_min_kb,
        9
    );
    let bom = [b"\xef\xbb\xbf".as_slice(), ahead].concat();
    assert_eq!(
        CaptureRules::from_reader(&bom[..]).unwrap().capture_min_kb,
        7
    );
    // No settings: the defaults; broken before them: none.
    let none = CaptureRules::from_reader(&br#"{"items": []}"#[..]).unwrap();
    assert_eq!(none.capture_min_kb, CaptureRules::default().capture_min_kb);
    assert!(CaptureRules::from_reader(&br#"{"items": [oops"#[..]).is_none());
}

/// Torrent settings' switch for .torrent files: TORRENT taken out of Options → File types (the
/// browser then keeps them, a copied magnet link is left alone) and put back, the rest of the
/// list as the person had it; and a list where it is already as asked is left the same.
#[test]
fn one_type_in_or_out_of_the_list() {
    let off = with_type(DEFAULT_AUTO_TYPES, "TORRENT", false);
    assert!(!type_listed(&off, "film.torrent"));
    assert!(type_listed(&off, "setup.exe") && type_listed(&off, "film.mkv"));
    let rules = CaptureRules {
        auto_types: off.clone(),
        ..CaptureRules::default()
    };
    assert_eq!(
        rules.accepts(
            "https://tracker.example/film.torrent",
            "film.torrent",
            CHROME
        ),
        Err(Declined::FileType)
    );
    assert!(!clipboard_type(&off, "film.torrent"));
    let on = with_type(&off, "TORRENT", true);
    assert!(type_listed(&on, "film.torrent") && clipboard_type(&on, "film.torrent"));
    assert_eq!(
        on.split_whitespace().count(),
        DEFAULT_AUTO_TYPES.split_whitespace().count()
    );
    // Any spelling goes; nothing else moves.
    assert_eq!(
        with_type("ZIP torrent EXE Torrent", "TORRENT", false),
        "ZIP EXE"
    );
    assert_eq!(
        with_type("ZIP torrent EXE", "TORRENT", true),
        "ZIP torrent EXE"
    );
    assert_eq!(with_type("", "TORRENT", true), "TORRENT");
    // An unchanged upgrade can't bring it back: the list is the person's own now.
    assert_eq!(upgraded_types(&off), None);
}
