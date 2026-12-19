use super::*;
use crate::extension::{STORE_ID, UNPACKED_ID};
use serde_json::json;

const OTHER: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn write(file: PathBuf, text: impl AsRef<[u8]>) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

/// A Chromium profile with these `extensions.settings` in `file`.
fn profile(data: &Path, name: &str, file: &str, settings: Value) {
    let dir = data.join(name);
    if !dir.join("Preferences").exists() {
        write(dir.join("Preferences"), b"{}");
    }
    let prefs = json!({ "browser": { "x": [1, 2] }, "extensions": { "settings": settings } });
    write(dir.join(file), prefs.to_string());
}

fn chromium(data: &Path) -> Copies {
    copies(Family::Chromium, &[data.to_path_buf()])
}

/// A store's copy as Chromium keeps one: in the profile, its version in its manifest.
fn store(version: &str) -> Value {
    json!({
        "location": 1, "path": format!("{STORE_ID}\\{version}_0"), "disable_reasons": [],
        "manifest": { "name": "x", "version": version }
    })
}

#[test]
fn a_store_copy_in_some_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    profile(
        data,
        "Default",
        "Secure Preferences",
        json!({ STORE_ID: store("2.4.5"), OTHER: { "path": "x", "manifest": { "version": "9" } } }),
    );
    profile(
        data,
        "Profile 1",
        "Preferences",
        json!({ STORE_ID: store("2.4.10") }),
    );
    profile(data, "Profile 2", "Secure Preferences", json!({}));
    // Not a person's profile, and not a profile.
    profile(
        data,
        "Guest Profile",
        "Preferences",
        json!({ STORE_ID: store("1.0") }),
    );
    write(data.join("Crashpad/settings.dat"), b"x");
    let got = chromium(data);
    assert!(got.complete() && got.profiles == 3 && !got.refused);
    assert_eq!(
        got.held,
        [Held {
            copy: "store",
            version: "2.4.10".into(),
            folder: None,
            state: Use::On,
            profiles: 2,
        }]
    );
}

#[test]
fn a_copy_loaded_from_a_folder_says_which() {
    let dir = tempfile::tempdir().unwrap();
    let (data, folder) = (dir.path().join("data"), dir.path().join("é ext"));
    write(
        folder.join("manifest.json"),
        r#"{ "name": "x", "version": "2.5.0" }"#,
    );
    let entry = json!({ "location": 4, "path": folder, "disable_reasons": [] });
    profile(
        &data,
        "Default",
        "Secure Preferences",
        json!({ UNPACKED_ID: entry }),
    );
    let got = chromium(&data);
    assert_eq!(got.held.len(), 1);
    assert_eq!(got.held[0].copy, "unpacked");
    assert_eq!(got.held[0].folder.as_deref(), Some(folder.as_path()));
    assert_eq!(
        (got.held[0].version.as_str(), got.held[0].state),
        ("2.5.0", Use::On)
    );
    // Its folder deleted or moved: the browser can't load it.
    std::fs::remove_dir_all(&folder).unwrap();
    let got = chromium(&data);
    assert_eq!(got.held[0].state, Use::FolderGone);
}

/// What the browsers leave of a copy that was removed is not a copy.
#[test]
fn a_removed_copy_is_not_listed() {
    let dir = tempfile::tempdir().unwrap();
    for (n, left) in [
        json!({}),
        json!({ "incognito": true }),
        json!({ "path": "" }),
        json!(null),
        json!(3),
    ]
    .into_iter()
    .enumerate()
    {
        let data = dir.path().join(n.to_string());
        profile(
            &data,
            "Default",
            "Secure Preferences",
            json!({ STORE_ID: left }),
        );
        let got = chromium(&data);
        assert!(got.held.is_empty() && got.complete(), "{got:?}");
    }
}

/// An offer turned down is remembered by the browser, in either of two ways.
#[test]
fn an_offer_turned_down() {
    let dir = tempfile::tempdir().unwrap();
    let new = dir.path().join("new");
    let prefs = json!({ "extensions": { "external_uninstalls": [OTHER, STORE_ID] } });
    write(new.join("Default/Preferences"), prefs.to_string());
    let got = chromium(&new);
    assert!(got.refused && got.held.is_empty());
    let other = dir.path().join("other");
    let prefs = json!({ "extensions": { "external_uninstalls": [OTHER] } });
    write(other.join("Default/Preferences"), prefs.to_string());
    assert!(!chromium(&other).refused);
    let old = dir.path().join("old");
    let entry = json!({ "state": 2, "location": 6, "path": "x" });
    profile(&old, "Default", "Preferences", json!({ STORE_ID: entry }));
    let got = chromium(&old);
    assert!(got.refused && got.held.is_empty());
}

#[test]
fn why_a_copy_is_off() {
    let state = |more: Value| {
        let mut entry = store("2.4.5");
        for (k, v) in more.as_object().unwrap() {
            entry[k] = v.clone();
        }
        match chromium_copy("store", &entry) {
            Entry::There(h) => h.state,
            e => panic!("{e:?}"),
        }
    };
    assert_eq!(state(json!({})), Use::On);
    assert_eq!(state(json!({ "state": 1 })), Use::On);
    assert_eq!(state(json!({ "disable_reasons": 0 })), Use::On);
    assert_eq!(state(json!({ "disable_reasons": [1] })), Use::TurnedOff);
    assert_eq!(state(json!({ "disable_reasons": 1 })), Use::TurnedOff);
    assert_eq!(state(json!({ "state": 0 })), Use::TurnedOff);
    assert_eq!(state(json!({ "disable_reasons": [8192] })), Use::Waiting);
    assert_eq!(state(json!({ "disable_reasons": 2 })), Use::Waiting);
    // Both: the person's own word first.
    assert_eq!(
        state(json!({ "disable_reasons": [1, 8192] })),
        Use::TurnedOff
    );
    assert_eq!(
        state(json!({ "disable_reasons": [1u64 << 25] })),
        Use::DeveloperMode
    );
    assert_eq!(state(json!({ "disable_reasons": [1024] })), Use::Blocked);
}

/// The version without a manifest (some versions keep none): from the folder's name; nothing
/// made up when that isn't one.
#[test]
fn a_version_from_the_path() {
    assert_eq!(
        path_version(&format!("{STORE_ID}\\2.4.5_0")).as_deref(),
        Some("2.4.5")
    );
    assert_eq!(
        path_version(&format!("{STORE_ID}/2.4.5_1")).as_deref(),
        Some("2.4.5")
    );
    assert_eq!(path_version("some_folder"), None);
    assert_eq!(path_version("x"), None);
}

/// A file that doesn't read isn't an answer: the caller falls back on what connected.
#[test]
fn an_unreadable_profile_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    profile(
        data,
        "Default",
        "Preferences",
        json!({ STORE_ID: store("2.4.5") }),
    );
    write(data.join("Profile 1/Preferences"), b"{ \"extensions\": ");
    write(data.join("Profile 2/Preferences"), b"{}");
    write(data.join("Profile 2/Secure Preferences"), b"\0\0\0\0");
    let got = chromium(data);
    assert_eq!((got.profiles, got.unread), (1, 2));
    assert!(!got.complete());
    assert_eq!(got.held.len(), 1);
    // No data folder: nothing known.
    let got = chromium(&data.join("nowhere"));
    assert!(!got.complete() && got == Copies::default());
}

/// Opera's older layout and a portable copy: the data folder is the profile.
#[test]
fn the_data_folder_as_the_profile() {
    let dir = tempfile::tempdir().unwrap();
    profile(
        dir.path(),
        "",
        "Secure Preferences",
        json!({ STORE_ID: store("2.4.5") }),
    );
    let got = chromium(dir.path());
    assert_eq!((got.profiles, got.held.len()), (1, 1));
}

fn addons(version: &str, more: &str) -> String {
    format!(
        r#"{{ "schemaVersion": 37, "addons": [
            {{ "id": "other@x", "version": "1", "active": true, "defaultLocale": {{ "name": "x" }} }},
            {{ "id": null }},
            {{ "id": "{FIREFOX_ID}", "version": "{version}", {more} }} ] }}"#
    )
}

#[test]
fn firefox_profiles_here_and_elsewhere() {
    let dir = tempfile::tempdir().unwrap();
    let (root, away) = (
        dir.path().join("mozilla/firefox"),
        dir.path().join("away é"),
    );
    write(
        root.join("profiles.ini"),
        format!(
            "[Install123]\nDefault=Profiles/a.default\n\n[Profile1]\nName=a\nIsRelative=1\nPath=Profiles/a.default\n\n\
             [Profile0]\nName=b\nIsRelative=0\nPath={}\n\n[Profile2]\nName=never used\nIsRelative=1\nPath=Profiles/c.x\n\n[General]\nVersion=2\n",
            away.display()
        ),
    );
    write(
        root.join("Profiles/a.default/extensions.json"),
        addons("2.4.5", r#""active": true, "userDisabled": false"#),
    );
    write(
        away.join("extensions.json"),
        addons("2.4.5", r#""active": false, "userDisabled": true"#),
    );
    // The folder itself, and Linux's and macOS's one above it.
    for data in [root.clone(), dir.path().join("mozilla")] {
        let got = copies(Family::Gecko, &[data]);
        assert!(got.complete() && got.profiles == 2, "{got:?}");
        let states: Vec<_> = got.held.iter().map(|h| (h.copy, h.state)).collect();
        assert_eq!(states, [("firefox", Use::On), ("firefox", Use::TurnedOff)]);
    }
    // Removed there: gone from the list.
    write(
        root.join("Profiles/a.default/extensions.json"),
        br#"{ "addons": [] }"#,
    );
    let got = copies(Family::Gecko, &[root]);
    assert_eq!(got.held.len(), 1);
    assert_eq!(got.held[0].state, Use::TurnedOff);
}

#[test]
fn a_portable_firefox_is_its_own_profile() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path().join("extensions.json"),
        addons(
            "2.5.0",
            r#""active": false, "seen": false, "userDisabled": true"#,
        ),
    );
    let got = copies(Family::Gecko, &[dir.path().to_path_buf()]);
    assert_eq!(got.held[0].state, Use::Waiting);
    assert_eq!(got.held[0].version, "2.5.0");
}
