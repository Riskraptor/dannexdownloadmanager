//! What is extracted or tested, when, and with which password.

use super::*;
use crate::model::{Category, PackageTag};
use mdm_extract::VolumeKind;

fn item(id: u64, name: &str, status: Status, pkg: Option<u64>) -> Item {
    let mut i = Item::new(
        id,
        format!("https://x.org/{name}").parse().unwrap(),
        PathBuf::from("dl").join(name),
        Category::Compressed,
    );
    i.status = status;
    i.package = pkg.map(|id| PackageTag {
        id,
        name: "p".into(),
        extract: true,
        ..Default::default()
    });
    i
}

#[test]
fn names_of_archives() {
    for n in [
        "a.zip",
        "A.7Z",
        "b.part2.rar",
        "c.r00",
        "d.7z.003",
        "e.tar.gz",
        "f.tgz",
        "g.xz",
    ] {
        assert!(archive_name(n), "{n}");
    }
    for n in ["a.exe", "zip", ".zip", "notes.txt", "movie.mkv"] {
        assert!(!archive_name(n), "{n}");
    }
}

#[test]
fn a_split_archive_waits_for_every_volume() {
    let s = Settings {
        extract_auto: true,
        ..Default::default()
    };
    let mut items = vec![
        item(1, "m.part1.rar", Status::Complete, Some(7)),
        item(2, "m.part2.rar", Status::Downloading, Some(7)),
        item(3, "m.part3.rar", Status::Complete, Some(7)),
        // Another package's volume of the same name is not this set's.
        item(4, "m.part2.rar", Status::Complete, Some(8)),
    ];
    let mut q = Extracts::default();
    q.finished(1, &items, &s);
    q.finished(3, &items, &s);
    assert!(q.queue.is_empty(), "volume 2 is still downloading");
    items[1].status = Status::Complete;
    q.finished(2, &items, &s);
    assert_eq!(q.queue.len(), 1);
    let job = &q.queue[0];
    assert_eq!(job.ids, [1, 2, 3]);
    assert_eq!(job.archive, PathBuf::from("dl").join("m.part1.rar"));
    assert_eq!(job.files.len(), 3);
    // Once only while it waits, whichever volume finishes last.
    q.finished(3, &items, &s);
    assert_eq!(q.queue.len(), 1);
    // A gap (volume 2 of another set missing) waits.
    let gap = vec![
        item(5, "g.7z.001", Status::Complete, None),
        item(6, "g.7z.003", Status::Complete, None),
    ];
    q.finished(6, &gap, &s);
    assert_eq!(q.queue.len(), 1);
    assert_eq!(
        volume_key("g.7z.001").map(|v| v.kind),
        Some(VolumeKind::Split)
    );
}

#[test]
fn only_what_is_asked_for_is_extracted() {
    let off = Settings {
        archive_test: false,
        ..Default::default()
    };
    let items = vec![
        item(1, "a.zip", Status::Complete, None),
        item(2, "b.zip", Status::Complete, Some(3)),
        item(3, "c.exe", Status::Complete, Some(3)),
    ];
    let mut q = Extracts::default();
    // Off in Options: an archive outside a package stays as it is.
    q.finished(1, &items, &off);
    assert!(q.queue.is_empty());
    // Its package says extract.
    q.finished(2, &items, &off);
    assert_eq!(q.queue.len(), 1);
    // Not an archive.
    q.finished(3, &items, &off);
    assert_eq!(q.queue.len(), 1);
    // By hand, whatever Options says (not twice while it waits).
    q.offer(&items[0], &items, &off, true);
    q.offer(&items[0], &items, &off, true);
    assert_eq!(q.queue.len(), 2);
    assert!(!q.queue[0].delete, "Options' default keeps the archive");
}

/// An archive extracted is extracted again when another file of its name comes: the second
/// download of `a.zip` was left packed, the first one remembered for as long as DDM ran.
#[test]
fn another_archive_of_the_same_name_is_extracted_too() {
    let s = Settings {
        extract_auto: true,
        ..Default::default()
    };
    let mut items = vec![item(1, "a.zip", Status::Complete, None)];
    let mut q = Extracts::default();
    q.finished(1, &items, &s);
    let job = q.queue.pop_front().unwrap();
    let done = Done::of(Ended::Extracted(Ok(Report::default())));
    q.finish(job, done, &mut items);
    q.finished(1, &items, &s);
    assert_eq!(q.queue.len(), 1);
}

/// "Don't show this again" in the note that 7-Zip is needed: not for the next archive that was to
/// be extracted by itself, also after a restart, but each time Extract is chosen.
#[test]
fn the_note_about_7_zip_stays_away_when_told_to() {
    let mut s = Settings {
        extract_auto: true,
        ..Default::default()
    };
    let mut items = vec![item(1, "a.7z", Status::Complete, None)];
    let mut said = |s: &Settings, by_hand: bool| {
        let mut q = Extracts::default();
        q.offer(&items[0], &items, s, by_hand);
        let job = q.queue.pop_front().unwrap();
        let done = Done::failed(&job, Error::NoTool);
        q.finish(job, done, &mut items);
        q.needs_7zip.is_some()
    };
    assert!(said(&s, false));
    s.seven_zip_quiet = true;
    assert!(!said(&s, false));
    assert!(said(&s, true));
}

/// A locked archive is tried with the passwords that opened others, and only when none opens
/// it is its own asked for.
#[test]
fn a_password_kept_opens_the_next_archive() {
    let mut s = Settings::default();
    s.keep_archive_password("second");
    s.keep_archive_password("other");
    s.keep_archive_password("other");
    assert!(s.archive_passwords().eq(["other", "second"]));
    let items = [item(1, "a.zip", Status::Complete, None)];
    let mut q = Extracts::default();
    q.offer(&items[0], &items, &s, true);
    let job = q.queue.pop_front().unwrap();
    let locked = |password: &'static str| {
        move |tried: Option<&str>| match tried {
            Some(t) if t == password => Ok(Report::default()),
            Some(_) => Err(Error::WrongPassword),
            None => Err(Error::NeedsPassword),
        }
    };
    let (r, with) = first_to_open(&job, locked("second"));
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(with.as_deref(), Some("second"));
    let (r, with) = first_to_open(&job, locked("first"));
    assert!(matches!(r, Err(Error::NeedsPassword)), "asked for: {r:?}");
    assert_eq!(with, None);
}

/// A ZIP of files stored as they are, as a program that packs without pressing writes one.
fn stored(files: &[(&str, &[u8])]) -> Vec<u8> {
    let crc = |data: &[u8]| {
        !data.iter().fold(!0u32, |c, b| {
            (0..8).fold(c ^ u32::from(*b), |c, _| {
                (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
            })
        })
    };
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let at = out.len() as u32;
        let mut about = Vec::new();
        for n in [20u16, 0, 0, 0, 0x21] {
            about.extend(n.to_le_bytes());
        }
        for n in [crc(data), data.len() as u32, data.len() as u32] {
            about.extend(n.to_le_bytes());
        }
        about.extend((name.len() as u16).to_le_bytes());
        about.extend(0u16.to_le_bytes());
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend(&about);
        out.extend(name.as_bytes());
        out.extend(*data);
        list.extend(0x0201_4b50u32.to_le_bytes());
        list.extend(20u16.to_le_bytes());
        list.extend(&about);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let at = out.len() as u32;
    out.extend(&list);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0; 4]);
    for _ in 0..2 {
        out.extend((files.len() as u16).to_le_bytes());
    }
    out.extend((list.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

/// What isn't extracted is tested, unless it is too large or has no checksums; asked for by hand
/// it is extracted all the same.
#[test]
fn an_archive_not_extracted_is_tested() {
    let s = Settings::default();
    let mut items = vec![
        item(1, "a.zip", Status::Complete, None),
        item(2, "b.tar.gz", Status::Complete, None),
        item(3, "c.7z", Status::Complete, None),
        item(4, "d.exe", Status::Complete, None),
    ];
    items[2].size = Some(testing::MOST + 1);
    let mut q = Extracts::default();
    for id in 1..=4 {
        q.finished(id, &items, &s);
    }
    assert_eq!(q.queue.len(), 1);
    assert!(!q.queue[0].extract && q.queue[0].ids == [1]);
    assert!(!q.under_way(1), "nothing to stop extracting");
    q.offer(&items[0], &items, &s, true);
    assert_eq!(q.queue.len(), 2);
    assert!(q.under_way(1));
}

/// Run what waits until nothing does, as the app's passes do; `source` is how the server is
/// asked.
fn run_out(q: &mut Extracts, items: &mut [Item], source: Option<&Source>) {
    let ctx = egui::Context::default();
    let since = Instant::now();
    loop {
        q.poll(items, &ctx);
        if q.wanting().is_some() {
            q.mend(source.cloned().map(|s| (s, items[0].dest.clone())));
        }
        if q.running.is_none() && q.queue.is_empty() {
            return;
        }
        assert!(since.elapsed() < Duration::from_secs(60), "it goes on");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A ZIP that came damaged is whole again after its damaged file's bytes came once more; one
/// whose server has the same damage says so, in its row, its log and to the person.
#[test]
fn a_damaged_zip_is_mended_or_said() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let served = dir.path().join("served");
    std::fs::create_dir(&served).unwrap();
    let (one, two) = (vec![1u8; 200_000], vec![2u8; 300_000]);
    let whole = stored(&[("one.bin", &one), ("two.bin", &two)]);
    let mut hurt = whole.clone();
    hurt[250_000] ^= 0xFF;
    std::fs::write(served.join("a.zip"), &whole).unwrap();
    std::fs::write(served.join("b.zip"), &hurt).unwrap();
    let server = rt
        .block_on(mdm_labserver::LabServer::start(mdm_labserver::Config {
            files: Some(served),
            ..Default::default()
        }))
        .unwrap();
    let s = Settings::default();
    for (name, mended) in [("a.zip", true), ("b.zip", false)] {
        let mut items = vec![item(1, name, Status::Complete, None)];
        items[0].dest = dir.path().join(name);
        std::fs::write(&items[0].dest, &hurt).unwrap();
        let source = Source {
            rt: rt.handle().clone(),
            url: server.url(&format!("/files/{name}")).parse().unwrap(),
            headers: Default::default(),
            opts: Default::default(),
        };
        let mut q = Extracts::default();
        q.finished(1, &items, &s);
        run_out(&mut q, &mut items, Some(&source));
        let now = std::fs::read(&items[0].dest).unwrap();
        let said = q.take_said();
        assert_eq!(items[0].damaged, !mended, "{name}");
        if mended {
            assert!(now == whole, "its bytes are the server's");
            assert_eq!(said, [Said::Mended(1)]);
        } else {
            assert!(now == hurt, "left as it was");
            assert!(matches!(said[..], [Said::Damaged(1, _)]), "{said:?}");
            assert_eq!(items[0].status_text(), crate::i18n::t("Damaged"));
        }
    }
    // Nobody to ask: as damaged, and said; extracting it says it too.
    let mut items = vec![item(1, "c.zip", Status::Complete, None)];
    items[0].dest = dir.path().join("c.zip");
    std::fs::write(&items[0].dest, &hurt).unwrap();
    let mut q = Extracts::default();
    q.offer(&items[0], &items, &s, true);
    run_out(&mut q, &mut items, None);
    assert!(items[0].damaged);
    assert!(matches!(q.take_said()[..], [Said::Damaged(1, _)]));
    assert!(!dir.path().join("c").exists(), "nothing of it is left");
    // Whole: said nowhere but in its log.
    std::fs::write(&items[0].dest, &whole).unwrap();
    q.finished(1, &items, &s);
    run_out(&mut q, &mut items, None);
    assert!(!items[0].damaged);
    assert!(q.take_said().is_empty());
}
