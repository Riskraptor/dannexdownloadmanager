use super::address::{self, ADDRESSES};
use super::names::{STAYS, bare};
use super::*;

fn sample() -> Settings {
    let mut s = Settings {
        max_connections: 12,
        site_logins: vec![("files.example".into(), "ann".into(), "hunter2".into())],
        proxy_mode: 3,
        proxy_host: "http://ann:opensesame@proxy.example".into(),
        proxy_pass: "swordfish".into(),
        archive_passwords: "letmein\nsecond".into(),
        excluded_sites: "a.example b.example".into(),
        ..Settings::default()
    };
    s.films.key = "film-key-1".into();
    s
}

fn change<'a>(all: &'a [Change], key: &str) -> Option<&'a Change> {
    all.iter().find(|c| c.named.key == key)
}

fn is_named(key: &str) -> bool {
    NAMES.iter().any(|n| n.key == key)
}

fn stays(key: &str) -> bool {
    STAYS.iter().any(|(k, _)| *k == key)
}

/// A setting added to DDM has to say here whether it travels, and under what name.
#[test]
fn every_setting_is_named_or_stays() {
    for key in object(&Settings::default()).keys() {
        assert!(
            is_named(key) != stays(key),
            "{key} goes in NAMES or in STAYS (crates/app/src/settingsfile/names.rs)"
        );
    }
    let all = object(&Settings::default());
    for n in NAMES {
        assert!(all.contains_key(n.key), "{} is no setting", n.key);
    }
    for key in ASK_FIRST.iter().chain(&ADDRESSES) {
        assert!(is_named(key), "{key}");
    }
}

/// The choices' names are those of values the settings can have.
#[test]
fn every_choice_is_a_value() {
    let all = object(&Settings::default());
    for n in NAMES {
        let Kind::Choice(choices) = n.kind else {
            continue;
        };
        let now = match &all[n.key] {
            Value::String(s) => s.clone(),
            v => v.to_string(),
        };
        assert!(
            choices.iter().any(|(v, _)| *v == now),
            "{}: {now} has no name",
            n.key
        );
        for (v, _) in choices {
            let value = match &all[n.key] {
                Value::String(_) => Value::from(*v),
                _ => serde_json::from_str(v).unwrap(),
            };
            let mut o = all.clone();
            o.insert(n.key.to_owned(), value.clone());
            let read = object(&settings(o).expect(n.key));
            assert_eq!(read[n.key], value, "{}", n.key);
        }
    }
}

#[test]
fn no_secret_in_the_open() {
    for password in [None, Some("correct horse")] {
        let text = export(&sample(), password).unwrap();
        for secret in [
            "hunter2",
            "opensesame",
            "swordfish",
            "letmein",
            "film-key-1",
            "\"ann",
        ] {
            assert!(!text.contains(secret), "{secret}");
        }
        assert!(text.contains("http://proxy.example"));
        assert_eq!(text.contains("\"locked\""), password.is_some());
    }
}

#[test]
fn a_file_brings_back_what_was_exported() {
    let s = sample();
    let file = read(&export(&s, Some("correct horse")).unwrap()).unwrap();
    let fresh = Settings::default();
    // Locked still: the open part alone, and what it can't say isn't a change.
    let all = changes(&fresh, &file);
    assert!(change(&all, "site_logins").is_none());
    assert_eq!(change(&all, "max_connections").unwrap().then, "12");
    assert_eq!(
        file.clone().open("wrong").unwrap_err(),
        lock::Closed::WrongPassword
    );
    let file = file.open("correct horse").unwrap();
    let mut all = changes(&fresh, &file);
    // What sends the downloads another way waits to be ticked.
    let host = change(&all, "proxy_host").unwrap();
    assert!(!host.taken && host.doubt == Some(Doubt::AskFirst));
    // A secret isn't shown.
    let logins = change(&all, "site_logins").unwrap();
    assert!(logins.taken && logins.then == "1 entry");
    assert_eq!(change(&all, "proxy_pass").unwrap().then, "Set");
    for c in &mut all {
        c.taken = true;
    }
    let now = with(&fresh, &all);
    assert_eq!(now, s);
    assert!(changes(&now, &file).is_empty());
}

#[test]
fn only_what_is_ticked_is_taken() {
    let file = read(&export(&sample(), None).unwrap()).unwrap();
    let fresh = Settings::default();
    let mut all = changes(&fresh, &file);
    for c in &mut all {
        c.taken = c.named.key == "max_connections";
    }
    let now = with(&fresh, &all);
    assert_eq!(now.max_connections, 12);
    assert_eq!(now.excluded_sites, fresh.excluded_sites);
}

/// Nothing this computer has in a list is lost to a file's.
#[test]
fn lists_are_joined() {
    let category = |id, name: &str, types: &str| crate::model::CustomCategory {
        id,
        name: name.into(),
        types: types.into(),
        sites: String::new(),
        folder: None,
    };
    let here = Settings {
        site_logins: vec![
            ("here.example".into(), "me".into(), "1".into()),
            ("files.example".into(), "old".into(), "2".into()),
        ],
        custom_categories: vec![category(4, "Comics", "CBR")],
        archive_passwords: "mine\nsecond".into(),
        ..Settings::default()
    };
    let there = Settings {
        custom_categories: vec![category(1, "comics", "CBR CBZ"), category(4, "Maps", "GPX")],
        ..sample()
    };
    let file = read(&export(&there, Some("pw pw pw")).unwrap())
        .unwrap()
        .open("pw pw pw")
        .unwrap();
    let all = changes(&here, &file);
    let passwords = change(&all, "archive_passwords").unwrap();
    assert_eq!(
        (&*passwords.now, &*passwords.then),
        ("2 entries", "3 entries")
    );
    let now = with(&here, &all);
    assert_eq!(now.archive_passwords, "mine\nsecond\nletmein");
    let sites: Vec<&str> = now.site_logins.iter().map(|l| l.0.as_str()).collect();
    assert_eq!(sites, ["here.example", "files.example"]);
    assert_eq!(now.site_logins[1].1, "ann");
    let cats: Vec<(u32, &str, &str)> = now
        .custom_categories
        .iter()
        .map(|c| (c.id, c.name.as_str(), c.types.as_str()))
        .collect();
    assert_eq!(cats, [(4, "comics", "CBR CBZ"), (5, "Maps", "GPX")]);
}

#[test]
fn a_strange_file_is_told_from_a_settings_file() {
    assert_eq!(read("not json"), Err(Unread::Other));
    assert_eq!(read("{}"), Err(Unread::Other));
    assert_eq!(read(r#"{"ddm_settings":1}"#), Err(Unread::Other));
    assert_eq!(
        read(r#"{"ddm_settings":9,"settings":{}}"#),
        Err(Unread::Later)
    );
    // A value of the wrong kind, a setting this DDM doesn't have and one that never travels are
    // left out; the rest is read.
    let file = read(
        "\u{feff}{\"ddm_settings\":1,\"settings\":{\"max_connections\":\"many\",\
         \"brand_new\":true,\"window\":[1,2,3,4],\"capture_min_kb\":7}}",
    )
    .unwrap();
    let all = changes(&Settings::default(), &file);
    let keys: Vec<&str> = all.iter().map(|c| c.named.key).collect();
    assert_eq!(keys, ["capture_min_kb"]);
}

/// A blocklist's address as its service gives it, and without its login.
const LIST: &str = "https://lists.example/?list=x&fileformat=p2p&username=ann-reader&pin=97531864";
const LIST_BARE: &str = "https://lists.example/?list=x&fileformat=p2p&username=&pin=";

#[test]
fn logins_leave_addresses() {
    for (with, without) in [
        ("http://a:b@c.example/d@e", "http://c.example/d@e"),
        ("a:b@c.example:80", "c.example:80"),
        (LIST, LIST_BARE),
        (
            "c.example/pac?Token=q&to=http://d.example/e",
            "c.example/pac?Token=&to=http://d.example/e",
        ),
        (
            "https://c.example/q?x=1;API-Key=q;y=2#z",
            "https://c.example/q?x=1;API-Key=;y=2#z",
        ),
        (
            "https://c.example/q?p%69n=1234",
            "https://c.example/q?p%69n=",
        ),
        (
            "https://c.example/q?to=http://d.example/?key=q",
            "https://c.example/q?to=http://d.example/?key=",
        ),
        (
            "http://t.example/announce?passkey=q\r\nudp://u.example:80\r\n",
            "http://t.example/announce?passkey=\r\nudp://u.example:80\r\n",
        ),
    ] {
        assert_eq!(address::bare(with), without);
        assert_eq!(address::bare(without), without);
    }
    for whole in [
        "",
        "c.example",
        "https://c.example/d@e",
        "https://c.example/?list=x&fileformat=p2p&keyword=user&pinned",
        "https://dns.example/dns-query{?dns}",
        "https://c.example/user=ann/token#key=1",
        "*.example/*?token=*",
    ] {
        assert_eq!(address::bare(whole), whole);
    }
}

/// An address with its login among its parameters: the open part says the address without it,
/// the locked part the whole.
#[test]
fn a_login_among_an_address_s_parameters_is_locked() {
    let there = Settings {
        torrent_blocklist: LIST.into(),
        ..Settings::default()
    };
    for password in [None, Some("correct horse")] {
        let text = export(&there, password).unwrap();
        assert!(
            !text.contains("ann-reader") && !text.contains("97531864"),
            "{text}"
        );
        assert!(text.contains(LIST_BARE));
    }
    let file = read(&export(&there, Some("correct horse")).unwrap()).unwrap();
    let fresh = Settings::default();
    // Locked still: the address isn't one that works, and waits to be ticked.
    let all = changes(&fresh, &file);
    let list = change(&all, "torrent_blocklist").unwrap();
    assert!(!list.taken && list.doubt == Some(Doubt::NoLogin));
    let file = file.open("correct horse").unwrap();
    let all = changes(&fresh, &file);
    let list = change(&all, "torrent_blocklist").unwrap();
    assert!(list.taken && list.doubt.is_none());
    assert_eq!(with(&fresh, &all).torrent_blocklist, LIST);
}

/// An address here that differs from the file's by its login alone stays as it is.
#[test]
fn a_file_without_logins_changes_no_address_that_has_one() {
    let here = Settings {
        torrent_blocklist: LIST.into(),
        proxy_host: "http://ann:opensesame@proxy.example".into(),
        excluded_addresses: vec!["https://a.example/?key=q".into(), "b.example/*".into()],
        ..Settings::default()
    };
    let file = read(&export(&here, None).unwrap()).unwrap();
    assert!(changes(&here, &file).is_empty());
    // Another address is a change, and doesn't take a working one's place by itself.
    let other = Settings {
        torrent_blocklist: LIST.replace("lists.", "other."),
        ..here.clone()
    };
    let all = changes(&other, &file);
    assert_eq!(all.len(), 1);
    assert!(!all[0].taken && all[0].doubt == Some(Doubt::NoLogin));
    assert_eq!(with(&other, &all), other);
}

/// The setting of the trackers as the open part of a file says it.
fn open_trackers(text: &str) -> Value {
    address::without_logins("torrent_trackers", &text.into())
}

#[test]
fn public_trackers_are_told_from_private_ones() {
    let public =
        "udp://a.example:80\r\nhttp://b.example/Announce.php\r\n\r\nhttp://c.example/bt/scrape/";
    assert_eq!(open_trackers(public), Value::from(public));
    for private in [
        "https://t.example/announce/0f1e2d3c4b5a",
        "https://t.example/0f1e2d3c4b5a/announce",
        "https://t.example/tracker.php/secretword/announce",
        "https://t.example/announce?passkey=0f1e2d3c4b5a",
        "https://t.example/announce?0f1e2d3c4b5a",
        "https://ann:0f1e2d3c4b5a@t.example/announce",
    ] {
        let both = format!("udp://a.example:80\n{private}\nhttp://b.example/announce\n");
        assert_eq!(
            open_trackers(&both),
            Value::from("udp://a.example:80\nhttp://b.example/announce"),
            "{private}"
        );
        assert_eq!(open_trackers(private), Value::from(""), "{private}");
    }
}

/// A private tracker's key is a part of the way to it: such a tracker is in the locked part only,
/// the public ones beside it in both.
#[test]
fn a_private_tracker_is_locked_whole() {
    const OPEN: &str = "udp://open.example:1337/announce";
    const PRIVATE: &str = "https://t.example/0f1e2d3c4b5a/announce";
    const MINE: &str = "https://mine.example/announce/a1b2c3";
    let with_trackers = |text: String| Settings {
        torrent_trackers: text,
        ..Settings::default()
    };
    // What a computer with the trackers `here` has once everything in `file` is taken.
    let taken = |here: &str, file: &File| {
        let here = with_trackers(here.to_owned());
        let mut all = changes(&here, file);
        all.iter_mut().for_each(|c| c.taken = true);
        with(&here, &all).torrent_trackers
    };
    let there = with_trackers(format!("{OPEN}\n{PRIVATE}\n"));
    let text = export(&there, Some("correct horse")).unwrap();
    assert!(!text.contains("t.example") && text.contains(OPEN), "{text}");
    let file = read(&text).unwrap();
    // The open part changes nothing on the computer it came from, and the private tracker of
    // another one stays there.
    assert!(changes(&there, &file).is_empty());
    assert_eq!(taken("", &file), OPEN);
    assert_eq!(taken(MINE, &file), format!("{OPEN}\n{MINE}"));
    let file = file.open("correct horse").unwrap();
    assert_eq!(taken("", &file), there.torrent_trackers);
    // Nothing but private ones: the open part doesn't say there are none.
    let only = export(&with_trackers(PRIVATE.to_owned()), None).unwrap();
    assert!(!only.contains("t.example"), "{only}");
    assert_eq!(taken(OPEN, &read(&only).unwrap()), OPEN);
}

#[test]
fn a_folder_of_another_computer_waits() {
    assert!(place_here("Videos"));
    assert!(place_here("MP4 /all"));
    let here = std::env::temp_dir().join("not made yet");
    assert!(place_here(&here.display().to_string()));
    let elsewhere = if cfg!(windows) {
        "/home/ann/Downloads"
    } else {
        r"D:\Downloads"
    };
    assert!(!place_here(elsewhere));
    // The same system, somebody else's folder or a disk that isn't there.
    if cfg!(unix) {
        assert!(!place_here("/home/nobody of this name/Downloads"));
        assert!(!place_here("/Volumes/no such disk/Downloads"));
        assert!(!place_here("/no such folder/Downloads"));
    }
    let said = serde_json::json!({"ddm_settings": 1, "settings": {"temp_dir": elsewhere}});
    let all = changes(&Settings::default(), &read(&said.to_string()).unwrap());
    assert_eq!(all[0].doubt, Some(Doubt::NoSuchPlace));
    assert!(!all[0].taken);
}

#[test]
fn names_read_as_names() {
    assert_eq!(bare("&Interface size"), "Interface size");
    assert_eq!(bare("Port:"), "Port");
    assert_eq!(bare("Convert and send..."), "Convert and send");
    assert_eq!(bare("Save && go"), "Save & go");
}
