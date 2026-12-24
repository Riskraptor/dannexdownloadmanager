use super::read::parse;
use super::*;

fn empty() -> Loaded {
    Loaded {
        next_id: 1,
        items: Vec::new(),
        columns: None,
        settings: Settings::default(),
        queues: Vec::new(),
        unanswered: Vec::new(),
        whole: false,
        interrupted: Interrupted::default(),
        trouble: None,
    }
}

/// The bytes a save writes (as [`save_to`] makes them).
fn encode(
    p: &Path,
    next_id: u64,
    items: &[Item],
    columns: &Layout,
    settings: &Settings,
    queues: &[Queue],
) -> std::io::Result<Vec<u8>> {
    refused(p)?;
    ListCopy::of(next_id, items, columns, settings, queues).encode()
}

/// A save on the window's thread copies the list; the encoding (tens of milliseconds for a
/// long list) is the saver's, never the window's (2.3, item 21). The saved file is the one
/// the window would have written itself, its settings ahead of the downloads (the browser's
/// host stops reading there).
#[test]
fn a_save_encodes_the_list_off_the_window_thread() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let layout = crate::list::ListState::default().layout();
    let url = url::Url::parse("https://example.org/a.zip").unwrap();
    let mut item = Item::new(
        7,
        url,
        dir.path().join("a.zip"),
        crate::model::Category::General,
    );
    item.context.referer = Some("https://example.org/page".into());
    item.context.cookies = Some("secret=1".into());
    let items = vec![item];
    let saver = Saver::new();
    let slow = crate::instant::slow_work_in(|| {
        saver
            .save_to_path(&p, 8, &items, &layout, &Settings::default(), &[])
            .unwrap();
    });
    assert!(slow.is_empty(), "{slow:?}");
    // The direct way (DDM closing) still encodes where it runs.
    let direct = crate::instant::slow_work_in(|| {
        let _ = encode(&p, 8, &items, &layout, &Settings::default(), &[]);
    });
    assert_eq!(direct, ["the download list encoded"]);
    saver.flush();
    assert_eq!(saver.outcome(), Some(Ok(())));
    let written = std::fs::read(&p).unwrap();
    let expected = encode(&p, 8, &items, &layout, &Settings::default(), &[]).unwrap();
    assert_eq!(written, expected);
    let text = String::from_utf8(written).unwrap();
    assert!(text.find("\"settings\"").unwrap() < text.find("\"items\"").unwrap());
    // The Referer is written, the cookies never.
    assert!(text.contains("https://example.org/page") && !text.contains("secret=1"));
    let back = load_from(&p, empty());
    assert_eq!((back.next_id, back.items.len()), (8, 1));
}

/// The owner's report (0.6.5): a download showed in the list as Download File Info opened.
/// One started early behind the dialog (`Item::provisional`) is no row of the saved list;
/// only its files are written, so that a list read after DDM ended with the dialog open
/// (a crash) has nothing of it but the files to remove. Once answered, it is a row.
#[test]
fn a_download_waiting_for_download_file_info_is_no_row_of_the_saved_list() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let layout = crate::list::ListState::default().layout();
    let url = url::Url::parse("https://example.org/a.zip").unwrap();
    let dest = dir.path().join("a.zip");
    let row = |id, dest: &Path| {
        Item::new(
            id,
            url.clone(),
            dest.to_owned(),
            crate::model::Category::Compressed,
        )
    };
    let mut early = row(4, &dest);
    early.provisional = true;
    let mut items = [row(3, &dir.path().join("b.zip")), early];
    save_to(&p, 5, &items, &layout, &Settings::default(), &[]).unwrap();
    let text = std::fs::read_to_string(&p).unwrap();
    assert!(!text.contains("\"provisional\""), "{text}");
    let back = load_from(&p, empty());
    assert_eq!(back.items.iter().map(|i| i.id).collect::<Vec<_>>(), [3]);
    assert_eq!(
        back.unanswered,
        [state_path(&dest), mdm_engine::naming::part_path(&dest)]
    );
    // Finished behind the dialog: the file goes too.
    items[1].status = Status::Complete;
    assert!(unanswered(&items).contains(&dest));
    // Answered (Start Download or Download Later): a row, its files its own.
    items[1].provisional = false;
    save_to(&p, 5, &items, &layout, &Settings::default(), &[]).unwrap();
    let back = load_from(&p, empty());
    assert_eq!(back.items.len(), 2);
    assert!(back.unanswered.is_empty());
}

#[test]
fn the_saver_writes_the_newest_list_off_the_calling_thread() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let layout = crate::list::ListState::default().layout();
    let saver = Saver::new();
    for id in [3, 5] {
        let json = encode(&p, id, &[], &layout, &Settings::default(), &[]).unwrap();
        saver.queue(p.clone(), json);
    }
    saver.flush();
    assert_eq!(saver.outcome(), Some(Ok(())));
    assert_eq!(load_from(&p, empty()).next_id, 5);
}

/// #513: handing a file to a saver never waits for the disk (Windows held every write on C:
/// for 8 s while it made a shadow copy, and the window with them when it wrote itself); it
/// is written once the disk lets go, the newest handed over.
#[test]
fn a_saver_hands_over_at_once_while_the_disk_holds_its_writes() {
    use std::sync::{Condvar, Mutex};
    static HELD: (Mutex<bool>, Condvar) = (Mutex::new(true), Condvar::new());
    fn held_write(p: &Path, bytes: &[u8]) -> std::io::Result<()> {
        let (held, cv) = &HELD;
        let mut held = held.lock().unwrap();
        while *held {
            held = cv.wait(held).unwrap();
        }
        crate::rss::write(p, bytes)
    }
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("rss.json");
    let saver = Saver::writing("test saver", held_write);
    let start = std::time::Instant::now();
    for n in 0..50u8 {
        saver.queue(p.clone(), vec![b'0' + n % 10]);
    }
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(
        !p.exists() && saver.outcome().is_none(),
        "the disk holds it"
    );
    *HELD.0.lock().unwrap() = false;
    HELD.1.notify_all();
    saver.flush();
    assert_eq!(saver.outcome(), Some(Ok(())));
    assert_eq!(std::fs::read(&p).unwrap(), b"9");
}

#[test]
fn a_damaged_list_falls_back_to_the_previous_generation() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let layout = crate::list::ListState::default().layout();
    save_to(&p, 7, &[], &layout, &Settings::default(), &[]).unwrap();
    save_to(&p, 9, &[], &layout, &Settings::default(), &[]).unwrap();
    assert_eq!(load_from(&p, empty()).next_id, 9);
    std::fs::write(&p, b"{ not json").unwrap();
    let back = load_from(&p, empty());
    assert_eq!(
        back.next_id, 7,
        "the backup holds the generation before the last save"
    );
    // The damaged file is kept aside, and the start says which copy is open.
    let Some(Trouble::Damaged { kept, copy }) = back.trouble else {
        panic!("no word of it");
    };
    assert_eq!(std::fs::read(&kept).unwrap(), b"{ not json");
    assert!(copy.is_some());
    // Saved since, nothing is left to say.
    save_to(&p, 8, &[], &layout, &Settings::default(), &[]).unwrap();
    assert!(load_from(&p, empty()).trouble.is_none());
}

/// No copy reads either: the start says so, and an empty list opens.
#[test]
fn a_damaged_list_without_copies_is_said_too() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    std::fs::write(&p, b"{ not json").unwrap();
    let back = load_from(&p, empty());
    assert!(back.items.is_empty() && !back.whole);
    assert!(matches!(
        back.trouble,
        Some(Trouble::Damaged { copy: None, .. })
    ));
    // A first start has no list, which is no trouble.
    let new = dir.path().join("new").join("downloads.json");
    assert!(load_from(&new, empty()).trouble.is_none());
}

/// One download as a list has it, with the fields `more` beside.
fn row(id: u64, dest: &Path, more: serde_json::Value) -> serde_json::Value {
    let mut row = serde_json::json!({
        "id": id, "url": format!("http://files.test/{id}.bin"),
        "file_name": format!("{id}.bin"), "dest": dest, "size": 100,
        "downloaded": 0, "status": "Queued", "category": "General", "description": "",
        "last_try": null, "error": null, "resumable": null,
    });
    for (k, v) in more.as_object().unwrap() {
        row[k] = v.clone();
    }
    row
}

/// Going back to an older DDM: one value it doesn't know (a download's new state, a setting's
/// new choice) made the whole list unreadable, and it began an empty one. What it knows is used,
/// and the rest is written back as it was, for the newer one.
#[test]
fn what_a_newer_version_wrote_is_carried_along() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let newer = row(
        2,
        &dir.path().join("2.bin"),
        serde_json::json!({"status": "Orbiting"}),
    );
    let list = serde_json::json!({
        "version": 2, "next_id": 1,
        "settings": {"speed_limit_kb": 77, "sounds_on": ["a", "b"], "proxy_mode": "Moon",
            "confirm_delete": {"how": "new"}, "not_known_at_all": 3},
        "queues": [
            {"name": "Main download queue", "files_at_once": 3, "items": [1, 2], "sync": false,
                "schedule": "someday"},
        ],
        "items": [row(1, &dir.path().join("1.bin"), serde_json::json!({})), newer.clone()],
    });
    std::fs::write(&p, list.to_string()).unwrap();
    let back = load_from(&p, empty());
    assert_eq!(back.items.iter().map(|i| i.id).collect::<Vec<_>>(), [1]);
    assert_eq!(back.settings.speed_limit_kb, 77);
    assert_eq!(back.queues[0].files_at_once, 3);
    assert!(back.next_id > 2, "the unread row keeps its number");
    assert!(!back.whole, "its files are no leftovers");
    assert!(matches!(
        back.trouble,
        Some(Trouble::Newer { downloads: 1 })
    ));

    // Saved by this DDM, a setting of another kind changed since.
    let mut settings = back.settings.clone();
    settings.speed_limit_kb = 78;
    let layout = crate::list::ListState::default().layout();
    save_to(
        &p,
        back.next_id,
        &back.items,
        &layout,
        &settings,
        &back.queues,
    )
    .unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    assert_eq!(saved["items"][1], newer);
    assert_eq!(saved["settings"]["speed_limit_kb"], 78);
    assert_eq!(saved["queues"][0]["schedule"], "someday");
    // And what is read of it is what was read before, without saying so again.
    let again = load_from(&p, empty());
    assert!(again.trouble.is_none());
    assert_eq!(again.items.len(), 1);
    assert_eq!(again.settings.speed_limit_kb, 78);
}

/// A setting a newer DDM saved in a way this one can't read keeps its default here, and goes back
/// as it was; changed here since, this one's counts.
#[test]
fn a_setting_that_cannot_be_read_is_kept_until_it_is_changed() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let list = serde_json::json!({
        "version": 2, "next_id": 1, "items": [],
        "settings": {"speed_limit_kb": "fast", "speed_limit_on": true},
    });
    std::fs::write(&p, list.to_string()).unwrap();
    let back = load_from(&p, empty());
    assert_eq!(
        back.settings.speed_limit_kb,
        Settings::default().speed_limit_kb
    );
    assert!(back.settings.speed_limit_on);
    assert!(back.trouble.is_none(), "no download is missing");
    let layout = crate::list::ListState::default().layout();
    let saved = |settings: &Settings| -> serde_json::Value {
        save_to(&p, 1, &[], &layout, settings, &[]).unwrap();
        serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap()
    };
    assert_eq!(saved(&back.settings)["settings"]["speed_limit_kb"], "fast");
    let mut changed = back.settings;
    changed.speed_limit_kb += 5;
    assert_eq!(
        saved(&changed)["settings"]["speed_limit_kb"],
        changed.speed_limit_kb
    );
}

/// An older DDM put this DDM's list aside and began another: the start offers the downloads the
/// new one lacks, once.
#[test]
fn downloads_of_a_list_put_aside_are_offered_back_once() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let one = row(
        1,
        &dir.path().join("1.bin"),
        serde_json::json!({"status": "Downloading"}),
    );
    let two = row(2, &dir.path().join("2.bin"), serde_json::json!({}));
    let list = |items: &[&serde_json::Value]| {
        serde_json::json!({"version": 2, "next_id": 3, "items": items}).to_string()
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let aside = |age: u64| {
        dir.path()
            .join(format!("downloads.json.corrupt-{}.bak", now - age))
    };
    std::fs::write(aside(60), list(&[&one, &two])).unwrap();
    std::fs::write(aside(200 * 24 * 3600), list(&[&one])).unwrap();
    std::fs::write(aside(30), b"damaged").unwrap();
    std::fs::write(&p, list(&[&two])).unwrap();
    let back = load_from(&p, empty());
    let Some(Trouble::Aside { file, items, .. }) = back.trouble else {
        panic!("no word of it");
    };
    assert_eq!(file, aside(60));
    assert_eq!(items.iter().map(|i| i.id).collect::<Vec<_>>(), [1]);
    assert_eq!(items[0].status, Status::Stopped);
    // Answered (or left): never offered again, and nothing of it is deleted.
    looked_at(&file);
    assert!(load_from(&p, empty()).trouble.is_none());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 4);
}

/// What ran when DDM ended goes on at the next start, unless the person closed DDM; after a few
/// such ends in a row one of them may be the cause, and they stay stopped.
#[test]
fn what_ran_goes_on_after_an_end_nobody_asked_for() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let layout = crate::list::ListState::default().layout();
    let url = url::Url::parse("https://example.org/a.zip").unwrap();
    let item = |id: u64, status: Status| {
        let dest = dir.path().join(format!("{id}.zip"));
        let mut i = Item::new(id, url.clone(), dest, crate::model::Category::General);
        i.status = status;
        i
    };
    let items = [item(1, Status::Downloading), item(2, Status::Stopped)];
    let mut queue = Queue::new("Main download queue", false);
    queue.running = true;
    let queues = [queue, Queue::new("Other", false)];
    let settings = Settings::default();
    let now = 1_900_000_000;

    // A crash, a kill, a power cut: the last save was one like any other.
    save_to(&p, 3, &items, &layout, &settings, &queues).unwrap();
    let back = load_from(&p, empty());
    assert!(back.items.iter().all(|i| i.status == Status::Stopped));
    let was = back.interrupted;
    assert_eq!((was.running.clone(), was.queues.len()), (vec![1], 1));
    assert!(was.go_on(now));

    // Closed by the person: they stay stopped. By DDM itself, for an update: they go on.
    let mut closing = ListCopy::of(3, &items, &layout, &settings, &queues);
    closing.closed = true;
    write(&p, &closing.encode().unwrap()).unwrap();
    let mut was = load_from(&p, empty()).interrupted;
    assert!(!was.go_on(now));
    was.restarted = true;
    assert!(was.go_on(now));

    // Three times within a quarter of an hour: no more, until it has passed.
    lefts().lock().unwrap().insert(
        p.clone(),
        Left {
            went_on: vec![now - 600, now - 400, now - 100],
            ..Default::default()
        },
    );
    save_to(&p, 3, &items, &layout, &settings, &queues).unwrap();
    let was = load_from(&p, empty()).interrupted;
    assert!(!was.go_on(now));
    assert!(was.go_on(now + 3600));

    // Nothing ran: nothing to go on with.
    save_to(&p, 3, &items[1..], &layout, &settings, &queues[1..]).unwrap();
    assert!(!load_from(&p, empty()).interrupted.go_on(now));
}

/// Programs against ransomware stopped DDM in the middle of a download: each save read the whole
/// list and wrote it out again over its copy. The copy is the file that was there, under another
/// name: not a byte of it is written. A list that didn't change isn't written at all.
#[test]
fn a_saved_list_is_kept_without_being_written_again() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let time = |p: &Path| std::fs::metadata(p).unwrap().modified().unwrap();
    save_n(&p, 1);
    // A time of its own, which only the very file keeps.
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(100 * 24 * 3600);
    let mark = |p: &Path| {
        let f = std::fs::File::options().write(true).open(p).unwrap();
        f.set_modified(long_ago).unwrap();
    };
    mark(&p);
    save_n(&p, 2);
    assert_eq!(parse(&backup_path(&p)).unwrap().next_id, 1);
    assert_eq!(time(&backup_path(&p)), time(&generation_path(&p, 1)));
    let apart = time(&p).duration_since(time(&backup_path(&p))).unwrap();
    assert!(apart > Duration::from_secs(99 * 24 * 3600), "{apart:?}");
    // Unchanged: the file stays, and so does its copy.
    let before = time(&p);
    std::thread::sleep(Duration::from_millis(30));
    save_n(&p, 2);
    assert_eq!(time(&p), before);
    assert_eq!(parse(&backup_path(&p)).unwrap().next_id, 1);
    // No half-made name is left beside them.
    let names = std::fs::read_dir(dir.path()).unwrap().flatten();
    assert!(
        names
            .map(|e| e.file_name())
            .all(|n| !n.to_string_lossy().ends_with(".new"))
    );
}

/// #69: a playlist of thousands, one download each: the list is encoded (on the window's
/// thread, at most once a second) and read back quickly. Measured, printed with
/// `--nocapture`; the bound is loose for debug builds.
#[test]
fn a_list_of_thousands_saves_and_loads_quickly() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let layout = crate::list::ListState::default().layout();
    let items: Vec<Item> = (1..=6000u64)
        .map(|id| {
            let url =
                url::Url::parse(&format!("https://www.youtube.com/watch?v=v{id:010}")).unwrap();
            let dest = dir
                .path()
                .join("A long playlist")
                .join(format!("Video number {id} of a long playlist.mp4"));
            let mut i = Item::new(id, url, dest, crate::model::Category::Video);
            i.note("Added from a playlist (yt-dlp)");
            i.video = Some(crate::model::VideoSpec {
                selector: "bv*[height<=1080]+ba/b[height<=1080]".into(),
                subs: Default::default(),
                ..Default::default()
            });
            i
        })
        .collect();
    // What the window's thread does at a save (the copy), and the saver's (the rest).
    let t = std::time::Instant::now();
    let copy = ListCopy::of(6001, &items, &layout, &Settings::default(), &[]);
    let copied = t.elapsed();
    let t = std::time::Instant::now();
    let json = copy.encode().unwrap();
    let encoded = t.elapsed();
    write(&p, &json).unwrap();
    let written = t.elapsed() - encoded;
    println!("6000 downloads copied on the window's thread in {copied:?}");
    let t = std::time::Instant::now();
    assert!(parse_bytes(&json).is_some());
    let parsed = t.elapsed();
    let t = std::time::Instant::now();
    let _ = std::fs::read(&p).unwrap();
    let first_read = t.elapsed();
    let t = std::time::Instant::now();
    let back = load_from(&p, empty());
    let loaded = t.elapsed();
    println!("first read of the new file (an antivirus may scan it): {first_read:?}");
    assert_eq!(back.items.len(), 6000);
    println!(
        "6000 downloads: {} KB, encoded in {encoded:?}, written in {written:?}; parsed in {parsed:?}, loaded (parse and checks) in {loaded:?}",
        json.len() / 1024
    );
    assert!(encoded < Duration::from_secs(3), "{encoded:?}");
}

fn save_n(p: &Path, n: u64) {
    let layout = crate::list::ListState::default().layout();
    save_to(p, n, &[], &layout, &Settings::default(), &[]).unwrap();
}

/// Pretend `.1.bak` was written `age` ago.
fn age_generation(p: &Path, age: Duration) {
    let f = std::fs::File::options()
        .write(true)
        .open(generation_path(p, 1))
        .unwrap();
    f.set_modified(std::time::SystemTime::now() - age).unwrap();
}

#[test]
fn older_generations_rotate_at_most_every_ten_minutes() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    save_n(&p, 1);
    save_n(&p, 2); // .1 = list 1
    save_n(&p, 3); // too soon: .1 stays list 1
    assert_eq!(parse(&generation_path(&p, 1)).unwrap().next_id, 1);
    age_generation(&p, Duration::from_secs(11 * 60));
    save_n(&p, 4); // .1 = list 3, .2 = list 1
    assert_eq!(parse(&generation_path(&p, 1)).unwrap().next_id, 3);
    assert_eq!(parse(&generation_path(&p, 2)).unwrap().next_id, 1);
    assert_eq!(parse(&backup_path(&p)).unwrap().next_id, 3);
}

#[test]
fn loading_falls_back_through_the_generations() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    save_n(&p, 1);
    save_n(&p, 2);
    std::fs::write(&p, b"broken").unwrap();
    std::fs::write(backup_path(&p), b"broken too").unwrap();
    assert_eq!(load_from(&p, empty()).next_id, 1, "from .1.bak");
}

/// #208: 0.2.x's File types, never edited, gain today's types (DMG, DEB...); an edited list
/// is kept as it is.
#[test]
fn an_untouched_file_types_list_gains_todays_types() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let old = "3GP 7Z AAC ACE AIF APK ARJ ASF AVI BIN BZ2 EXE GZ GZIP IMG ISO LZH M4A M4V MKV MOV MP3 MP4 MPA MPE MPEG MPG MSI MSU OGG OGV PDF PLJ PPS PPT QT R0* R1* RA RAR RM RMVB SEA SIT SITX TAR TIF TIFF WAV WMA WMV Z ZIP";
    let list = |types: &str| {
        serde_json::json!({ "next_id": 1, "items": [], "settings": { "auto_types": types } })
            .to_string()
    };
    std::fs::write(&p, list(old)).unwrap();
    let s = load_from(&p, empty()).settings;
    assert_eq!(s.auto_types, mdm_ipc::capture::DEFAULT_AUTO_TYPES);
    assert!(
        mdm_ipc::capture::type_listed(&s.auto_types, "DDM-0.3.0.dmg")
            && mdm_ipc::capture::type_listed(&s.auto_types, "mdm_0.3.0_amd64.deb")
    );
    let edited = format!("{old} NZB");
    std::fs::write(&p, list(&edited)).unwrap();
    assert_eq!(load_from(&p, empty()).settings.auto_types, edited);
}

/// #442: two rows of one name, a resume state on the disk: only the row of its address
/// takes the progress (the other would take the data for its own and resume it).
#[test]
fn a_resume_state_is_read_by_the_row_it_belongs_to() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let dest = dir.path().join("master.mp4");
    let url = "http://files.test/a/master.mp4";
    let row = |id: u64, url: &str| {
        serde_json::json!({
            "id": id, "url": url, "file_name": "master.mp4", "dest": dest, "size": 100,
            "downloaded": 0, "status": "Queued", "category": "Video", "description": "",
            "last_try": null, "error": null, "resumable": null,
        })
    };
    let list = serde_json::json!({
        "next_id": 3, "version": 2,
        "items": [row(1, url), row(2, "http://files.test/b/master.mp4")],
    });
    std::fs::write(&p, list.to_string()).unwrap();
    let (a, b): (url::Url, url::Url) = (url.parse().unwrap(), url.parse().unwrap());
    ResumeState::new(a, b, dest.clone(), 777, Default::default())
        .write(&state_path(&dest))
        .unwrap();
    let loaded = load_from(&p, empty());
    // Reading the list doesn't go to the downloads' folders (one on a network drive that is off
    // held DDM's window back for 20 s): the figures are the saved ones until they are looked up.
    assert_eq!(loaded.items[0].size, Some(100));
    let found: Vec<Found> = looks(&loaded.items)
        .iter()
        .flat_map(|l| look_up(l))
        .collect();
    assert_eq!(found, [(1, 0, Some(777))]);
}

/// The downloads of each drive (or server) are looked up apart, so that one that doesn't answer
/// holds up only its own; finished ones and videos aren't looked up.
#[test]
fn unfinished_downloads_are_looked_up_drive_by_drive() {
    #[cfg(windows)]
    let dests = [
        r"C:\a\1.bin",
        r"D:\b\2.bin",
        r"\\nas\films\3.bin",
        r"C:\c\4.bin",
    ];
    #[cfg(not(windows))]
    let dests = [
        "/home/me/a/1.bin",
        "/media/usb/b/2.bin",
        "/mnt/nas/c/d/3.bin",
        "/home/me/b/4.bin",
    ];
    let mut items: Vec<Item> = dests
        .iter()
        .enumerate()
        .map(|(n, dest)| {
            let url = url::Url::parse("http://files.test/a").unwrap();
            Item::new(n as u64, url, dest.into(), crate::model::Category::General)
        })
        .collect();
    let sizes = |items: &[Item]| {
        let mut s: Vec<usize> = looks(items).iter().map(Vec::len).collect();
        s.sort_unstable();
        s
    };
    let apart = sizes(&items);
    assert_eq!(apart.iter().sum::<usize>(), 4);
    assert!(apart.len() >= 3, "{apart:?}");
    items[1].status = Status::Complete;
    items[2].video = Some(Default::default());
    assert_eq!(sizes(&items).iter().sum::<usize>(), 2);
}

#[test]
fn old_lists_get_four_files_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let old = r#"{"next_id":3,"items":[],"queues":[{"name":"Main download queue",
        "files_at_once":1,"items":[],"sync":false}]}"#;
    std::fs::write(&p, old).unwrap();
    assert_eq!(load_from(&p, empty()).queues[0].files_at_once, 4);
    // Written as version 2, a 1 chosen in the Scheduler stays.
    let mut q = Queue::new("Main download queue", false);
    q.files_at_once = 1;
    let layout = crate::list::ListState::default().layout();
    save_to(&p, 3, &[], &layout, &Settings::default(), &[q]).unwrap();
    assert_eq!(load_from(&p, empty()).queues[0].files_at_once, 1);
}

/// The owner's report: minimizing hid the window in the tray, its taskbar button gone. Off by
/// default now; a list from before has it on as that version's default, not by choice: off
/// once as it loads. One saved since keeps the person's choice.
#[test]
fn minimize_to_tray_goes_off_once_for_lists_from_before() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    std::fs::write(
        &p,
        r#"{"next_id":1,"items":[],"settings":{"minimize_to_tray":true}}"#,
    )
    .unwrap();
    let s = load_from(&p, empty()).settings;
    assert!(!s.minimize_to_tray && s.minimize_default_off);
    // Ticked again since: the person's, kept.
    let mut s = Settings::default();
    assert!(!s.minimize_to_tray, "off by default");
    s.minimize_to_tray = true;
    let layout = crate::list::ListState::default().layout();
    save_to(&p, 1, &[], &layout, &s, &[]).unwrap();
    assert!(load_from(&p, empty()).settings.minimize_to_tray);
}

/// "No proxy" followed the system's proxy while the browser's was to be used: a list from then
/// keeps what it did ("Use system settings"), once. Where it did connect directly it stays, and
/// so does every other choice; a "No proxy" chosen since is the person's.
#[test]
fn no_proxy_from_before_keeps_following_the_system() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let load = |settings: &str| {
        std::fs::write(
            &p,
            format!(r#"{{"next_id":1,"items":[],"settings":{settings}}}"#),
        )
        .unwrap();
        load_from(&p, empty()).settings
    };
    for (saved, mode) in [
        (r#"{"proxy_mode":0,"proxy_from_browser":true}"#, 1),
        (r#"{"proxy_mode":0,"proxy_from_browser":false}"#, 0),
        (r#"{"proxy_mode":1,"proxy_from_browser":true}"#, 1),
        (r#"{"proxy_mode":3,"proxy_from_browser":true}"#, 3),
    ] {
        let s = load(saved);
        assert_eq!((s.proxy_mode, s.no_proxy_direct), (mode, true), "{saved}");
    }
    let s = Settings {
        proxy_mode: 0,
        ..Settings::default()
    };
    let layout = crate::list::ListState::default().layout();
    save_to(&p, 1, &[], &layout, &s, &[]).unwrap();
    let back = load_from(&p, empty()).settings;
    assert_eq!(back.proxy_mode, 0);
    assert_eq!(back.proxy(), mdm_engine::Proxy::None);
}

#[test]
fn an_unreadable_list_is_never_saved_over() {
    let dir = tempfile::tempdir().unwrap();
    // A directory where the file should be: it exists, but reading it fails.
    let p = dir.path().join("downloads.json");
    std::fs::create_dir(&p).unwrap();
    let _ = load_from(&p, empty());
    let layout = crate::list::ListState::default().layout();
    assert!(save_to(&p, 5, &[], &layout, &Settings::default(), &[]).is_err());
    assert!(p.is_dir());
}

/// A vault of its own for the test (never the system's keychain).
fn memory_vault() -> std::sync::Arc<crate::secrets::Vault> {
    std::sync::Arc::new(crate::secrets::Vault::new(
        Box::new(std::sync::Arc::new(crate::secrets::Memory::default())),
        "DDM-test-unit",
        "store",
        true,
        false,
    ))
}

/// A restart, the whole way: every setting changed from its default is written to the list
/// file as DDM writes it (secrets in the keychain, the rest as JSON) and read back as DDM
/// reads it at start, unchanged. The list's own upgrades at load are the only differences
/// (a browser list gains the browsers it didn't know; Minimize's default turned off once).
#[test]
fn every_setting_survives_the_list_file() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let layout = crate::list::ListState::default().layout();
    crate::secrets::with_vault(&memory_vault(), || {
        for (key, s) in crate::settings::tests::each_setting_changed() {
            if key == "minimize_default_off" || key == "no_proxy_direct" {
                continue;
            }
            save_to(&p, 1, &[], &layout, &s, &[]).unwrap();
            let back = load_from(&p, empty()).settings;
            let mut want = s.clone();
            want.list_known_browsers();
            want.exceptions_into_sites();
            assert!(back == want, "{key} didn't come back from the list file");
        }
    });
}

/// A list taken back to DDM 2.4.5, which knows Connection's Exceptions but not the sites, and
/// saved there (without the sites, as that one writes it): the sites' numbers of connections
/// are still there in 2.4.5, and come back from it. Read here, they change nothing.
#[test]
fn sites_connections_stay_through_a_ddm_from_before() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let layout = crate::list::ListState::default().layout();
    let mut s = Settings::default();
    s.site_mut("a.test").connections = 3;
    s.site_mut("*.b.test").user_agent = "Own/1.0".into();
    crate::secrets::with_vault(&memory_vault(), || {
        save_to(&p, 1, &[], &layout, &s, &[]).unwrap();
        let mut json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(
            json["settings"]["conn_exceptions"],
            serde_json::json!([["a.test", 3]]),
            "what 2.4.5 reads"
        );
        assert_eq!(
            load_from(&p, empty()).settings.sites,
            s.sites,
            "unchanged here"
        );
        // Saved by 2.4.5: the sites it doesn't know left out.
        json["settings"].as_object_mut().unwrap().remove("sites");
        std::fs::write(&p, serde_json::to_vec(&json).unwrap()).unwrap();
        let back = load_from(&p, empty()).settings;
        let got: Vec<_> = back
            .sites
            .iter()
            .map(|s| (&*s.site, s.connections))
            .collect();
        assert_eq!(got, [("a.test", 3)]);
    });
}

/// The browser's native host reads Options from the list file the app writes
/// (mdm_ipc::capture::CaptureRules): every setting it reads is there under its name, with
/// the value Options saved, for every one changed from its default; and both sides' defaults
/// agree.
#[test]
fn the_browser_host_reads_every_capture_setting_from_the_list_file() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let layout = crate::list::ListState::default().layout();
    let host_keys: Vec<String> = serde_json::to_value(mdm_ipc::capture::CaptureRules::default())
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    let app = serde_json::to_value(Settings::default()).unwrap();
    for k in &host_keys {
        assert!(
            app.get(k).is_some(),
            "the host reads {k}, which the app doesn't save"
        );
    }
    crate::secrets::with_vault(&memory_vault(), || {
        let mut checked = 0;
        for (key, s) in crate::settings::tests::each_setting_changed() {
            let ours = |s: &Settings| serde_json::to_value(s).unwrap()[&key].clone();
            let bytes = encode(&p, 1, &[], &layout, &s, &[]).unwrap();
            let host =
                mdm_ipc::capture::CaptureRules::from_list(&bytes).expect("the host reads the list");
            let theirs = serde_json::to_value(&host).unwrap();
            if host_keys.contains(&key) {
                assert_eq!(
                    theirs[&key],
                    ours(&s),
                    "{key}: the host reads another value"
                );
                checked += 1;
            }
            // Changing one setting never changes another the host reads.
            for k in host_keys.iter().filter(|k| **k != key) {
                assert_eq!(theirs[k], app[k], "{key} changed the host's {k}");
            }
        }
        assert_eq!(
            checked,
            host_keys.len(),
            "each setting the host reads, changed once"
        );
    });
}

#[test]
fn a_damaged_file_never_replaces_a_good_backup() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("downloads.json");
    let layout = crate::list::ListState::default().layout();
    save_to(&p, 3, &[], &layout, &Settings::default(), &[]).unwrap();
    save_to(&p, 4, &[], &layout, &Settings::default(), &[]).unwrap();
    std::fs::write(&p, b"garbage").unwrap();
    save_to(&p, 5, &[], &layout, &Settings::default(), &[]).unwrap();
    assert_eq!(parse(&backup_path(&p)).unwrap().next_id, 3);
}
