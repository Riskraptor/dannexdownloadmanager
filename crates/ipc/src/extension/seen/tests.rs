use super::*;

fn chrome(version: &str, copy: &str, day: u64) -> Seen {
    Seen {
        browser: "Google Chrome".into(),
        version: version.into(),
        copy: copy.into(),
        day,
        at: day * 86_400,
        ..Seen::default()
    }
}

#[test]
fn seen_lines_old_and_new() {
    assert_eq!(parse_seen("Google Chrome\n"), vec![chrome("", "", 0)]);
    assert_eq!(
        parse_seen("Google Chrome\t0.2.5\nMozilla Firefox\t0.2.5\n").len(),
        2
    );
    let before = Seen {
        at: 0,
        ..chrome("0.6.5", "store", 20400)
    };
    assert_eq!(
        parse_seen("Google Chrome\t0.6.5\tstore\t20400\n"),
        vec![before]
    );
    // What is written is read back.
    let full = Seen {
        program: r"C:\Programs\é x\chrome.exe".into(),
        ..chrome("2.4.5", "store", 20806)
    };
    assert_eq!(parse_seen(&line(&full)), vec![full]);
    // A line from a host before copies: the same install, replaced by the copy it is.
    let lines = seen_with(
        parse_seen("Google Chrome\t0.6.4\n"),
        chrome("0.6.5", "unpacked", 20400),
    )
    .unwrap();
    assert_eq!(lines, vec![chrome("0.6.5", "unpacked", 20400)]);
    // The store's copy beside it (another profile, or both in one): both kept, each its own.
    let both = seen_with(lines, chrome("0.6.5", "store", 20401)).unwrap();
    assert_eq!(both.len(), 2);
    assert_eq!(current_copies(both.clone()).len(), 2);
    // The copy from DDM's folder not seen for long while the store's is: no longer listed.
    let later = seen_with(both, chrome("0.6.6", "store", 20401 + 31)).unwrap();
    assert_eq!(current_copies(later), vec![chrome("0.6.6", "store", 20432)]);
    let unnamed = Seen {
        browser: String::new(),
        ..chrome("0.6.5", "store", 1)
    };
    assert_eq!(seen_with(Vec::new(), unnamed), None);
}

/// The time is written as it passes, but not at every message.
#[test]
fn the_time_is_kept_to_the_minute() {
    let first = chrome("2.5.0", "store", 20806);
    let lines = vec![first.clone()];
    let after = |s: u64| Seen {
        at: first.at + s,
        ..first.clone()
    };
    assert_eq!(seen_with(lines.clone(), after(0)), None);
    assert_eq!(seen_with(lines.clone(), after(59)), None);
    assert_eq!(seen_with(lines.clone(), after(60)), Some(vec![after(60)]));
    // A clock set back: the time it says now.
    let back = Seen {
        at: first.at - 10,
        ..first.clone()
    };
    assert_eq!(seen_with(lines.clone(), back.clone()), Some(vec![back]));
    // A new version at once.
    let newer = Seen {
        version: "2.5.1".into(),
        ..after(1)
    };
    assert_eq!(seen_with(lines, newer.clone()), Some(vec![newer]));
}

/// Browsers that all say they are Chrome, each by its program; a host that couldn't find it
/// speaks for the one seen last.
#[test]
fn browsers_of_one_name_are_told_apart_by_program() {
    let by = |program: &str, day: u64| Seen {
        program: program.into(),
        ..chrome("2.5.0", "store", day)
    };
    let lines = seen_with(vec![chrome("2.4.5", "store", 1)], by("/opt/vivaldi", 2)).unwrap();
    assert_eq!(lines, vec![by("/opt/vivaldi", 2)], "the older line is it");
    let lines = seen_with(lines, by("/opt/chrome", 3)).unwrap();
    assert_eq!(lines.len(), 2);
    let lines = seen_with(lines, by("", 4)).unwrap();
    assert_eq!(lines, vec![by("/opt/vivaldi", 2), by("/opt/chrome", 4)]);
    // Each browser's copies are its own: Vivaldi's isn't replaced by Chrome's.
    let lines = seen_with(lines, by("/opt/chrome", 60)).unwrap();
    assert_eq!(current_copies(lines).len(), 2);
}

#[test]
fn only_the_latest_lines_are_kept() {
    let mut lines = Vec::new();
    for day in 0..60 {
        let s = Seen {
            program: format!("/tmp/{day}/chrome"),
            ..chrome("2.5.0", "store", day)
        };
        lines = seen_with(lines, s).unwrap();
    }
    assert_eq!(lines.len(), MAX_LINES);
    assert_eq!(lines[0].day, 20);
    assert_eq!(lines[MAX_LINES - 1].day, 59);
}

/// Many hosts at once (a computer shutting down): every browser's line is there after.
#[test]
fn hosts_writing_at_once_lose_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(SEEN);
    std::thread::scope(|s| {
        for n in 0..12 {
            let file = &file;
            s.spawn(move || {
                let entry = Seen {
                    browser: format!("Browser {n}"),
                    ..chrome("2.5.0", "store", 20806)
                };
                write_seen(file, entry).unwrap();
            });
        }
    });
    let lines = parse_seen(&std::fs::read_to_string(&file).unwrap());
    assert_eq!(lines.len(), 12, "{lines:?}");
}

/// A version as the extension names it, or none: never a tab, a line break or anything long in
/// the tab-separated file; nor such a program.
#[test]
fn only_a_version_is_kept() {
    for v in ["0.6.5", "1.2.3.4", "0.7.0-rc.1", "2.0+build.5"] {
        assert_eq!(clean_version(v), v);
    }
    for v in [
        "0.6.5\tstore",
        "0.6.5\nX\t1",
        "",
        "a b",
        "é",
        &"9".repeat(33),
    ] {
        assert_eq!(clean_version(v), "", "{v:?}");
    }
    assert_eq!(clean_program(Some(Path::new("/a\tb"))), "");
    assert_eq!(clean_program(Some(Path::new("/a b/é"))), "/a b/é");
    assert_eq!(clean_program(None), "");
}
