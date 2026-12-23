use std::path::Path;

/// #668: the User-Agent for links added by hand is the default browser's unless one is set.
/// Saved before, DDM's former default (Internet Explorer 11's) or nothing reads as automatic;
/// automatic is saved empty, which an older DDM reads as its own default again.
#[test]
fn the_user_agent_is_automatic_unless_one_is_set() {
    use super::Settings;
    let ie11 = mdm_engine::agent::IE11_USER_AGENT;
    assert_eq!(Settings::default().user_agent, "");
    assert_eq!(Settings::default().own_user_agent(), None);
    for saved in [
        serde_json::json!({ "user_agent": ie11 }),
        serde_json::json!({ "user_agent": format!(" {ie11} ") }),
        serde_json::json!({ "user_agent": "" }),
        serde_json::json!({ "user_agent": "   " }),
        serde_json::json!({}),
    ] {
        let s: Settings = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(s.own_user_agent(), None, "{saved}");
        let again = serde_json::to_value(&s).unwrap();
        assert_eq!(
            again["user_agent"].as_str().map(str::trim),
            Some(""),
            "{saved}"
        );
    }
    let own: Settings =
        serde_json::from_value(serde_json::json!({ "user_agent": " MyAgent/1.0 " })).unwrap();
    assert_eq!(own.own_user_agent(), Some("MyAgent/1.0"));
    let again: Settings = serde_json::from_value(serde_json::to_value(&own).unwrap()).unwrap();
    assert_eq!(again.own_user_agent(), Some("MyAgent/1.0"));
}

/// #475: a folder chosen for a video is the Video category's next time; the category's own
/// folder stays "the default", following Downloads, and other categories stay as they were.
#[test]
fn a_folder_saved_into_becomes_the_categorys() {
    use crate::model::Category;
    let root = std::env::temp_dir();
    let downloads = root.join("Downloads");
    let downloads = downloads.as_path();
    let mut s = super::Settings::default();
    let default_video = s.category_dir(Category::Video, downloads);
    assert!(!s.keep_category_dir(Category::Video, &default_video, downloads));
    assert!(s.category_dirs.is_empty(), "the default stays the default");
    assert!(!s.keep_category_dir(Category::Video, Path::new(""), downloads));
    let chosen = root.join("clips");
    let chosen = chosen.as_path();
    assert!(s.keep_category_dir(Category::Video, chosen, downloads));
    assert_eq!(s.category_dir(Category::Video, downloads), chosen);
    assert_ne!(s.category_dir(Category::Music, downloads), chosen);
    assert!(!s.keep_category_dir(Category::Video, chosen, downloads));
}

#[test]
fn a_dialog_keeps_what_changed_elsewhere_meanwhile() {
    let from = super::Settings::default();
    let mut live = from.clone();
    live.speed_limit_on = !from.speed_limit_on; // the toolbar, while Options was open
    let mut to = from.clone();
    to.max_connections = 3; // Options
    let out = super::Settings::merge_changes(&live, &from, &to);
    assert_eq!(out.speed_limit_on, live.speed_limit_on);
    assert_eq!(out.max_connections, 3);
}

/// Download panels' sites, edited in Options while the button's "Never on <site>" added one
/// (and the popup's "Never take downloads from" another): both kept; one the dialog removed
/// stays removed.
#[test]
fn sites_the_browser_adds_while_options_is_open_are_kept() {
    let from = super::Settings {
        video_panel_sites: "a.test b.test".into(),
        excluded_sites: "x.test".into(),
        ..Default::default()
    };
    let mut live = from.clone();
    live.video_panel_sites = "a.test b.test tube.test".into();
    live.excluded_sites = "x.test files.test".into();
    let mut to = from.clone();
    to.video_panel_sites = "a.test *.c.test".into();
    let out = super::Settings::merge_changes(&live, &from, &to);
    assert_eq!(out.video_panel_sites, "a.test *.c.test tube.test");
    assert_eq!(
        out.excluded_sites, "x.test files.test",
        "not edited: the live list"
    );
    to.excluded_sites = "y.test".into();
    let out = super::Settings::merge_changes(&live, &from, &to);
    assert_eq!(out.excluded_sites, "y.test files.test");
    // Nothing added meanwhile: the dialog's list as it is.
    let out = super::Settings::merge_changes(&from, &from, &to);
    assert_eq!(out.video_panel_sites, "a.test *.c.test");
}

/// The settings Options saves are the ones the browser's host reads (mdm_ipc::capture):
/// Keys..., the right-click items and Download panels reach it under the same names.
#[test]
fn the_browser_host_reads_what_options_saves() {
    let s = super::Settings {
        key_prevent: "shift".into(),
        key_force: "ctrl+shift".into(),
        browser_menu_hidden: vec!["images".into()],
        tab_sites: "files.test".into(),
        video_panel: false,
        video_panel_sites: "tube.test".into(),
        video_panel_video: false,
        video_panel_audio: true,
        video_panel_min_s: 45,
        video_panel_corner: "bottom-left".into(),
        video_panel_size: "small".into(),
        video_panel_look: "dark".into(),
        capture_opened: false,
        capture_min_kb: 12,
        ..Default::default()
    };
    let saved = serde_json::json!({ "settings": serde_json::to_value(&s).unwrap() });
    #[derive(serde::Deserialize)]
    struct List {
        settings: mdm_ipc::capture::CaptureRules,
    }
    let r = serde_json::from_value::<List>(saved).unwrap().settings;
    assert_eq!(r.click_keys(), ("shift", "ctrl+shift", ""));
    let shown = vec!["link", "selected", "all", "media", "tabs"];
    assert_eq!(
        (r.menu_shown(), r.tab_sites.as_str()),
        (shown, "files.test")
    );
    assert!(!r.video_panel && !r.video_panel_video && r.video_panel_audio);
    assert_eq!((r.video_panel_min_s, r.panel_corner()), (45, "bottom-left"));
    assert_eq!((r.panel_size(), r.panel_look()), ("small", "dark"));
    assert_eq!(r.video_panel_sites, "tube.test");
    assert!(!r.capture_opened && r.capture_min_kb == 12);
    // The defaults on both sides agree.
    let d = serde_json::json!({ "settings": serde_json::to_value(super::Settings::default()).unwrap() });
    let r = serde_json::from_value::<List>(d).unwrap().settings;
    let host = mdm_ipc::capture::CaptureRules::default();
    assert_eq!(r.click_keys(), host.click_keys());
    assert_eq!(r.menu_shown(), host.menu_shown());
    assert_eq!(
        (
            r.video_panel_video,
            r.video_panel_audio,
            r.video_panel_min_s,
            r.panel_corner(),
            r.panel_size(),
            r.panel_look()
        ),
        (
            true,
            true,
            0,
            "top-right",
            host.panel_size(),
            host.panel_look()
        )
    );
}

/// View → Font: settings saved before it read as the theme's size, names not bold; a size
/// is saved by its name and read back; one a later DDM saved (or a broken one) reads as
/// Normal instead of the whole settings file failing.
#[test]
fn the_list_font_reads_back_and_defaults_to_normal() {
    use crate::list::FontSize;
    let old: super::Settings = serde_json::from_value(serde_json::json!({})).unwrap();
    assert_eq!(old.list_font, FontSize::Normal);
    assert!(!old.list_bold_names);
    for size in FontSize::ALL {
        let s = super::Settings {
            list_font: size,
            list_bold_names: true,
            ..Default::default()
        };
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["list_font"], size.key());
        let back: super::Settings = serde_json::from_value(json).unwrap();
        assert_eq!(back.list_font, size);
        assert!(back.list_bold_names);
    }
    for odd in [
        serde_json::json!("huge"),
        serde_json::json!(3),
        serde_json::json!(null),
    ] {
        let s: super::Settings =
            serde_json::from_value(serde_json::json!({ "list_font": odd, "max_connections": 4 }))
                .unwrap();
        assert_eq!(s.list_font, FontSize::Normal, "{odd}");
        assert_eq!(s.max_connections, 4, "the rest still reads");
    }
}

/// View → Toolbar and View → Tray icon: a list saved before them reads as DDM looked then
/// (large buttons with their labels, every button in its order, the tray icon with the speed
/// in its tip, the taskbar's progress), and what is chosen is read back.
#[test]
fn toolbar_and_tray_icon_choices_default_to_the_look_before_them() {
    let old: super::Settings = serde_json::from_value(serde_json::json!({})).unwrap();
    for s in [&old, &super::Settings::default()] {
        assert!(!s.toolbar_small);
        assert!(s.toolbar_labels);
        assert!(s.toolbar_buttons.is_empty());
        assert!(s.tray_icon && s.tray_speed && s.taskbar_progress);
        assert_eq!(s.toolbar_icons, crate::icons::ToolbarIcons::Neon);
        assert_eq!(s.tray_style, crate::tray::TrayStyle::ThreeD);
    }
    let chosen = super::Settings {
        toolbar_small: true,
        toolbar_labels: false,
        toolbar_buttons: vec![("stop".into(), true), ("add-url".into(), false)],
        toolbar_icons: crate::icons::ToolbarIcons::ThreeD,
        tray_icon: false,
        tray_style: crate::tray::TrayStyle::Classic,
        tray_speed: false,
        taskbar_progress: false,
        ..Default::default()
    };
    let back: super::Settings =
        serde_json::from_str(&serde_json::to_string(&chosen).unwrap()).unwrap();
    let view = |s: &super::Settings| {
        (
            s.toolbar_small,
            s.toolbar_labels,
            s.toolbar_buttons.clone(),
            s.toolbar_icons,
            s.tray_icon,
            s.tray_style,
            s.tray_speed,
            s.taskbar_progress,
        )
    };
    assert_eq!(view(&back), view(&chosen));
}

/// View → DDM tray icon's styles came after its Show tray icon check: a file saved with the
/// icon shown reads as the 3D style (the icon it showed), one with it hidden as Don't show; a
/// style a later DDM wrote and this one doesn't know reads as the 3D style.
#[test]
fn the_tray_icon_check_reads_as_its_styles() {
    use crate::tray::TrayStyle;
    let shown: Settings = serde_json::from_value(serde_json::json!({ "tray_icon": true })).unwrap();
    assert!(shown.tray_icon);
    assert_eq!(shown.tray_style, TrayStyle::ThreeD);
    let hidden: Settings =
        serde_json::from_value(serde_json::json!({ "tray_icon": false })).unwrap();
    assert!(!hidden.tray_icon);
    let later: Settings = serde_json::from_value(
        serde_json::json!({ "tray_style": "animated", "toolbar_icons": "glass" }),
    )
    .unwrap();
    assert_eq!(later.tray_style, TrayStyle::ThreeD);
    assert_eq!(later.toolbar_icons, crate::icons::ToolbarIcons::Neon);
    assert_eq!(
        serde_json::to_value(TrayStyle::Classic).unwrap(),
        serde_json::json!("classic")
    );
}

use super::*;

/// #40: torrents use only a manual SOCKS5 proxy, with its login; asked for one and given
/// none, they don't start (no config) rather than go around it.
#[test]
fn torrents_use_a_socks5_proxy_or_none() {
    let dir = std::path::PathBuf::from("state");
    let mut s = Settings {
        proxy_mode: 3,
        proxy_host: "socks5://127.0.0.1".into(),
        proxy_port: "1080".into(),
        proxy_user: "ann".into(),
        proxy_pass: "p@ss".into(),
        ..Settings::default()
    };
    assert_eq!(
        s.socks5_proxy().as_deref(),
        Some("socks5://ann:p%40ss@127.0.0.1:1080")
    );
    assert_eq!(
        s.torrent_config(dir.clone()).unwrap().proxy,
        None,
        "not asked"
    );
    s.torrent_proxy = true;
    assert!(s.torrent_config(dir.clone()).unwrap().proxy.is_some());
    s.proxy_host = "http://127.0.0.1".into();
    assert_eq!(s.socks5_proxy(), None, "an HTTP proxy isn't for torrents");
    assert!(
        s.torrent_config(dir.clone()).is_none(),
        "asked, none there: not started"
    );
    s.torrent_port = 51413;
    s.torrent_proxy = false;
    let c = s.torrent_config(dir).unwrap();
    assert_eq!(
        (c.port, c.listen, c.dht, c.lsd),
        (Some(51413), true, true, true)
    );
}

/// #41: a list saved before Zen was known gets it, captured; a choice made is kept.
#[test]
fn saved_browser_lists_get_new_browsers() {
    let mut s = Settings {
        browsers: vec![("Google Chrome".into(), false)],
        ..Settings::default()
    };
    s.list_known_browsers();
    assert_eq!(s.browsers[0], ("Google Chrome".into(), false));
    assert!(s.browsers.contains(&("Zen Browser".into(), true)));
    assert_eq!(s.browsers.len(), BROWSERS.len());
    s.list_known_browsers();
    assert_eq!(s.browsers.len(), BROWSERS.len(), "each once");
}

#[test]
fn history_keeps_each_entry_once_newest_first() {
    let mut h = Vec::new();
    for v in ["a", "b", "a", "  ", "c"] {
        remember(&mut h, v);
    }
    assert_eq!(h, ["c", "a", "b"]);
    for i in 0..30 {
        remember(&mut h, &i.to_string());
    }
    assert_eq!(h.len(), HISTORY);
    assert_eq!(h[0], "29");
}

#[test]
fn site_logins_match_by_host_and_path() {
    let s = Settings {
        site_logins: vec![
            ("files.example.com/private".into(), "a".into(), "1".into()),
            ("*.corp.net".into(), "b".into(), "2".into()),
        ],
        ..Settings::default()
    };
    let url = |u: &str| url::Url::parse(u).unwrap();
    assert_eq!(
        s.site_login(&url("https://files.example.com/private/x.zip")),
        Some(("a".into(), "1".into()))
    );
    assert_eq!(
        s.site_login(&url("https://files.example.com/public/x.zip")),
        None
    );
    assert_eq!(
        s.site_login(&url("http://dl.corp.net/y")),
        Some(("b".into(), "2".into()))
    );
}

/// A login goes to the folder it was saved for, not to one whose name begins the same, and the
/// closest entry wins whatever their order; one saved for https doesn't go over http.
#[test]
fn a_site_login_goes_where_it_was_meant_for() {
    let login = |site: &str| (site.to_owned(), site.to_owned(), "pw".to_owned());
    let s = Settings {
        site_logins: vec![
            login("*.example.com"),
            login("files.example.com/private"),
            login("files.example.com/private/mine/"),
            login("https://safe.test/in"),
        ],
        ..Settings::default()
    };
    let user = |u: &str| s.site_login(&url::Url::parse(u).unwrap()).map(|l| l.0);
    for (address, entry) in [
        (
            "https://files.example.com/private/x.zip",
            "files.example.com/private",
        ),
        (
            "https://files.example.com/private",
            "files.example.com/private",
        ),
        (
            "https://files.example.com/private-other/x.zip",
            "*.example.com",
        ),
        (
            "https://files.example.com/private/mine/x.zip",
            "files.example.com/private/mine/",
        ),
        ("https://safe.test/in/x.zip", "https://safe.test/in"),
    ] {
        assert_eq!(user(address).as_deref(), Some(entry), "{address}");
    }
    assert_eq!(user("http://safe.test/in/x.zip"), None);
}

#[test]
fn listed_file_types() {
    let s = Settings::default();
    let listed = |name| mdm_ipc::capture::type_listed(&s.auto_types, name);
    assert!(listed("setup.EXE") && listed("a.r01") && listed("x.zip"));
    assert!(!listed("page.html") && !listed("noext"));
}

#[test]
fn connection_exceptions_and_proxy() {
    let mut s = Settings {
        conn_exceptions: vec![("ftp.slow.org".into(), 1)],
        ..Settings::default()
    };
    s.exceptions_into_sites();
    let url = |u: &str| url::Url::parse(u).unwrap();
    assert_eq!(s.connections_for(&url("ftp://ftp.slow.org/a")), 1);
    assert_eq!(s.connections_for(&url("https://fast.org/a")), 8);
    // Beyond 32 only once allowed (issue #12), and never beyond 128.
    s.max_connections = 100;
    s.site_mut("big.org").connections = 500;
    assert_eq!(s.connections_for(&url("https://fast.org/a")), 32);
    assert_eq!(s.connections_for(&url("https://big.org/a")), 32);
    s.many_connections = true;
    assert_eq!(s.connections_for(&url("https://fast.org/a")), 100);
    assert_eq!(s.connections_for(&url("https://big.org/a")), 128);
    // An older settings file has no switch: locked.
    let old: Settings = serde_json::from_str(r#"{"max_connections": 64}"#).unwrap();
    assert!(!old.many_connections);
    // Nor cookies for video sites (#229): off.
    assert_eq!(old.video_cookies(), None);
    assert_eq!(Settings::default().video_cookies(), None);
    assert_eq!(old.connections_for(&url("https://fast.org/a")), 32);
    // By default the system's proxy, as browsers (none set there: direct). "No proxy" is
    // direct, also while downloads from the browser go through the browser's.
    assert_eq!(s.proxy(), mdm_engine::Proxy::System);
    s.proxy_mode = 0;
    assert!(s.proxy_from_browser);
    assert_eq!(s.proxy(), mdm_engine::Proxy::None);
    s.proxy_mode = 3;
    s.proxy_host = "10.0.0.1".into();
    s.proxy_port = "3128".into();
    s.proxy_https = true;
    assert!(matches!(
        s.proxy(),
        mdm_engine::Proxy::Manual { ref url, https: true, http: false, .. }
            if url == "http://10.0.0.1:3128"
    ));
}

/// One setting changed from its default, for every setting the list file saves: its name
/// and the settings with only it changed. The values a field takes that a plain change of
/// its JSON can't make (a choice among names) are written out.
pub(crate) fn each_setting_changed() -> Vec<(String, Settings)> {
    use serde_json::{Value, json};
    // A value that differs from `v` and reads back as the same type, where one is obvious.
    fn changed(v: &Value) -> Option<Value> {
        Some(match v {
            Value::Bool(b) => Value::Bool(!b),
            Value::Number(n) => match n.as_u64() {
                Some(0) => json!(1),
                Some(n) => json!(n - 1),
                None => json!(n.as_f64()? + 1.0),
            },
            Value::String(s) => Value::String(format!("{s}x")),
            Value::Array(a) if a.is_empty() => return None,
            Value::Array(a) => {
                let mut a = a.clone();
                a[0] = changed(&a[0])?;
                Value::Array(a)
            }
            Value::Object(o) => {
                let mut o = o.clone();
                let (k, first) = o.iter().find_map(|(k, v)| Some((k.clone(), changed(v)?)))?;
                o.insert(k, first);
                Value::Object(o)
            }
            Value::Null => return None,
        })
    }
    // Settings whose values are names (or empty lists, or none by default): a value of
    // their own.
    let mut written = json!({
        "window": [10, 20, 800, 600],
        "view": "All",
        "renderer": "opengl",
        "list_font": "large",
        "language": "de",
        "browsers": [["Google Chrome", false]],
        "custom_browsers": [["Vivaldi", "C:\\Vivaldi\\vivaldi.exe"]],
        "excluded_addresses": ["example.com/private/*"],
        "browser_menu_hidden": ["images"],
        "category_dirs": [["Music", "D:\\Music"]],
        "url_history": ["https://example.com/a.zip"],
        "folder_history": ["D:\\Downloads"],
        "conn_exceptions": [["example.com", 4]],
        "site_logins": [["example.com", "me", "pw"]],
        "debrid_accounts": [{ "id": 1, "service": "RealDebrid", "enabled": true,
            "user": "me", "state": "", "secret": "" }],
        "custom_categories": [{ "id": 1, "name": "Books", "types": "epub", "folder": null }],
        "builtin_categories": [{ "category": "Music", "name": "Songs" }],
        "drop_target_pos": [5, 6],
        "toolbar_buttons": [["options", false]],
        "toolbar_icons": "3d",
        "tray_style": "classic",
        "video_subs": { "langs": ["en"], "embed": true },
        "video_cookies": "firefox",
        "theme": "native",
        "video_panel_corner": "bottom-left",
        "video_panel_size": "large",
        "video_panel_look": "dark",
        "key_prevent": "shift",
        "key_force": "ctrl+shift",
        "user_agent": "MyAgent/1.0",
        "dns_provider": "google",
        "progress_view": "hidden",
        "density": "comfortable",
        "theme_looks": [{ "theme": "luna", "accent": "#107c10", "toolbar": "3d" }],
        "phone_folders": { "0a1b2c3d": "D:\\Phone" },
        "search_indexers": [{ "name": "Jackett", "url": "http://127.0.0.1:9117/api/v2.0/indexers/all/results/torznab/", "key": "", "on": true }],
        "ed2k_servers": ["203.0.113.5:4661"],
    });
    // Apart: one more entry above passes the macro's recursion limit.
    written["retry_failed"] = json!(3);
    written["window_pixels"] = json!([15, 30]);
    written["preferred_subs"] = json!({ "langs": ["hr"], "automatic": true, "wanted": true });
    written["sites"] = json!([{ "site": "example.com", "connections": 4, "user_agent": "Own/1.0",
        "headers": "", "proxy": "None", "proxy_address": "" }]);
    written["site_cookies"] = json!([{ "site": "example.com", "header": "sid=1", "file": "" }]);
    written["video_sounds"] = json!(["hr"]);
    written["films_ask"] = json!("always");
    written["watch_after"] = json!("saved");
    written["nets_own"] = json!([{ "id": "lan-1", "called": "Office", "limit_on": true }]);
    written["extension_browsers"] = json!(["Google Chrome"]);
    written["torrent_encryption"] = json!("require");
    let default = serde_json::to_value(Settings::default()).unwrap();
    let mut out = Vec::new();
    for (key, value) in default.as_object().unwrap() {
        let new = written.get(key).cloned().or_else(|| changed(value));
        let Some(new) = new else {
            panic!("no change of {key} ({value}) to try: write one out");
        };
        let mut json = default.clone();
        json[key] = new.clone();
        let s: Settings = serde_json::from_value(json)
            .unwrap_or_else(|e| panic!("{key} = {new} doesn't read: {e}"));
        assert_ne!(s, Settings::default(), "{key} = {new} reads as the default");
        out.push((key.clone(), s));
    }
    out
}

/// Every setting the user changes is saved and read back as it was: none is dropped, or
/// read back as its default, on the way to the list file and back (a restart).
#[test]
fn every_setting_survives_a_restart() {
    for (key, s) in each_setting_changed() {
        let saved = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&saved).unwrap();
        assert!(back == s, "{key} didn't come back as it was saved");
    }
}

/// Options → OK keeps every setting the dialog changed (`merge_changes`), and what changed
/// elsewhere meanwhile (the toolbar's Speed Limiter): none of the dialog's is lost on the way.
#[test]
fn options_ok_keeps_every_setting_it_changed() {
    let from = Settings::default();
    let live = Settings {
        speed_limit_on: !from.speed_limit_on,
        ..from.clone()
    };
    for (key, to) in each_setting_changed() {
        let merged = Settings::merge_changes(&from, &from, &to);
        assert!(merged == to, "{key}: Options' change was lost");
        if key != "speed_limit_on" {
            let merged = Settings::merge_changes(&live, &from, &to);
            let both = Settings {
                speed_limit_on: live.speed_limit_on,
                ..to.clone()
            };
            assert!(merged == both, "{key}: a change was lost");
        }
    }
}

/// Options → OK compares the secrets as they are: a password the dialog left alone is not
/// "changed" by being sealed again (Windows' DPAPI seals the same text differently each time),
/// so one changed elsewhere meanwhile stays, and one the dialog changed comes through.
#[test]
fn options_ok_compares_secrets_as_they_are() {
    let from = Settings {
        proxy_pass: "before".into(),
        vt_key: "key-before".into(),
        site_logins: vec![("a.test".into(), "me".into(), "pw-before".into())],
        ..Settings::default()
    };
    let live = Settings {
        proxy_pass: "changed-meanwhile".into(),
        site_logins: vec![("a.test".into(), "me".into(), "pw-meanwhile".into())],
        ..from.clone()
    };
    // The dialog changed only the VirusTotal key.
    let to = Settings {
        vt_key: "key-after".into(),
        ..from.clone()
    };
    let merged = Settings::merge_changes(&live, &from, &to);
    assert_eq!(merged.vt_key, "key-after", "the dialog's change");
    assert_eq!(
        merged.proxy_pass, "changed-meanwhile",
        "left alone by the dialog"
    );
    assert_eq!(merged.site_logins[0].2, "pw-meanwhile");
}

/// Secrets on disk (`sealed`, `sealed_logins`).
mod sealed_tests {
    #[test]
    fn the_proxy_password_and_debrid_secrets_are_sealed_on_disk() {
        let s = crate::settings::Settings {
            proxy_pass: "proxy-s3cret".into(),
            debrid_accounts: vec![crate::settings::DebridAccount {
                id: 1,
                user: "me".into(),
                secret: r#"{"kind":"token","token":"rd-s3cret"}"#.into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let json = serde_json::to_string(&s).unwrap();
        if cfg!(windows) {
            assert!(!json.contains("proxy-s3cret") && !json.contains("rd-s3cret"));
        }
        let back: crate::settings::Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.proxy_pass, "proxy-s3cret");
        assert!(back.debrid_accounts[0].account().is_some());
        // Never in a debug dump either.
        assert!(!format!("{:?}", back.debrid_accounts).contains("rd-s3cret"));
        // A plain password from before still reads; a secret sealed elsewhere reads as none
        // (signed out).
        let old: crate::settings::Settings =
            serde_json::from_value(serde_json::json!({ "proxy_pass": "plain" })).unwrap();
        assert_eq!(old.proxy_pass, "plain");
        if cfg!(windows) {
            let foreign =
                serde_json::json!({ "debrid_accounts": [{ "id": 2, "secret": "dpapi:AAAA" }] });
            let s: crate::settings::Settings = serde_json::from_value(foreign).unwrap();
            assert!(s.debrid_accounts[0].account().is_none());
        }
    }

    #[test]
    fn passwords_are_sealed_on_disk_and_read_back() {
        let s = crate::settings::Settings {
            site_logins: vec![("example.com".into(), "me".into(), "s3cret".into())],
            ..Default::default()
        };
        let json = serde_json::to_string(&s).unwrap();
        if cfg!(windows) {
            assert!(!json.contains("s3cret") && json.contains("dpapi:"));
        }
        let back: crate::settings::Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.site_logins, s.site_logins);
        // A list from before (plain) still reads.
        let plain = serde_json::json!({ "site_logins": [["a.test", "u", "pw"]] });
        let old: crate::settings::Settings = serde_json::from_value(plain).unwrap();
        assert_eq!(old.site_logins[0].2, "pw");
    }

    #[test]
    fn the_close_button_keeps_mdm_running_unless_told_otherwise() {
        let s: crate::settings::Settings = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(
            s.close_to_tray,
            "a list from before the option goes on hiding"
        );
        let s: crate::settings::Settings =
            serde_json::from_value(serde_json::json!({ "close_to_tray": false })).unwrap();
        assert!(!s.close_to_tray);
    }
}

/// A settings file as DDM 2.0.1 saved it, every setting changed: it reads, each key comes back
/// under its name with the value it had, and the settings 2.0.1 didn't have take their defaults.
/// Its values from before read as this DDM means them: Internet Explorer 11's User-Agent as the
/// automatic one, plain secrets as they are, `ftp_pasv` (from before FTP) not at all.
#[test]
fn a_settings_file_from_2_0_reads_as_it_was_saved() {
    let saved: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/settings-2.0.1.json")).unwrap();
    let s: Settings = serde_json::from_value(saved.clone()).unwrap();
    let d = Settings::default();
    assert_eq!(
        (
            s.mark_of_web,
            s.vt_auto,
            s.vt_key.as_str(),
            s.multi_source,
            s.lan_boost
        ),
        (
            d.mark_of_web,
            d.vt_auto,
            d.vt_key.as_str(),
            d.multi_source,
            d.lan_boost
        ),
        "settings newer than 2.0: their defaults"
    );
    assert!(s.after == d.after && s.network == d.network);
    assert_eq!(s.own_user_agent(), None);
    assert!(s.ftp_passive, "ftp_pasv was saved while the box was greyed");
    assert_eq!(s.proxy_pass, "s3cret");
    assert_eq!(s.site_logins[0].2, "pw");
    assert!(s.debrid_accounts[0].account().is_some());
    let again = serde_json::to_value(&s).unwrap();
    for (key, value) in saved.as_object().unwrap() {
        match key.as_str() {
            // The automatic one, saved empty.
            "user_agent" => assert_eq!(again[key], "", "{key}"),
            "ftp_pasv" => assert!(again.get(key).is_none(), "{key}"),
            // Sealed again as they are written (Windows).
            "proxy_pass" | "site_logins" | "debrid_accounts" => {}
            _ => assert_eq!(&again[key], value, "{key}"),
        }
    }
}
