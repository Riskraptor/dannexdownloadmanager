//! Redownload replaces the finished file under its own name (the owner's report: it saved
//! "name (1).ext" beside it), only once the new copy is whole; a new download of a taken name
//! is still numbered. The row as the window drives it: `Item::start_over`, the start's look at
//! the disk (`StartLook`), the engine with `Item::replaces`, and the row following it.

use super::StartLook;
use crate::model::{Category, Item, Job, Live, Status};
use mdm_engine::{Begin, Destination, Download, Options};
use mdm_labserver::{Config, LabServer, content};
use std::path::Path;
use std::time::{Duration, Instant};

const OLD: &[u8] = b"the copy downloaded before";

/// The lab server, and the runtime it and the downloads run on.
fn lab() -> (tokio::runtime::Runtime, LabServer) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    (rt, lab)
}

/// A row for `url` at `dest`, finished with `OLD` there when `finished`.
fn row(url: String, dest: &Path, finished: bool) -> Item {
    let mut i = Item::new(1, url.parse().unwrap(), dest.to_owned(), Category::General);
    if finished {
        std::fs::write(dest, OLD).unwrap();
        i.status = Status::Complete;
        i.downloaded = OLD.len() as u64;
        i.size = Some(OLD.len() as u64);
    }
    i
}

/// Start `item` as `App::start` does (its look at the disk, `Item::replaces` in its options) and
/// follow it to its end.
fn run(rt: &tokio::runtime::Runtime, item: &mut Item, opts: Options) {
    let look = StartLook {
        me: item.place_copy(),
        guessed: item.name_from_url,
        fresh: item.number_at_start,
        others: Vec::new(),
        running: Default::default(),
        clearing: Vec::new(),
    };
    let opts = Options {
        replaces: item.replaces.clone(),
        retry_delay: Duration::from_millis(50),
        ..opts
    };
    let _guard = rt.enter();
    let dl = Download::begin(
        item.url.clone(),
        Default::default(),
        opts,
        None,
        0,
        move || look.decide(),
    );
    item.live = Some(Live::new(Job::File(dl), 0));
    item.status = Status::Downloading;
    let end = Instant::now() + Duration::from_secs(30);
    while !item.poll() {
        assert!(Instant::now() < end, "{:?}", item.log);
        std::thread::sleep(Duration::from_millis(10));
    }
    item.live = None;
}

fn generated(seed: u64, size: usize) -> Vec<u8> {
    let mut want = vec![0; size];
    content::fill(seed, 0, &mut want);
    want
}

/// (a) Redownload of a finished download keeps its name: its start looks at its own place (not
/// numbered for the file there), and the new copy replaces the file once complete; the row still
/// names it, with nothing left to replace.
#[test]
fn a_redownload_keeps_the_name_and_replaces_the_file() {
    let (rt, lab) = lab();
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("report.pdf");
    let mut item = row(lab.url("/gen/1M/report.pdf?seed=51"), &dest, true);
    item.start_over();
    assert_eq!(item.replaces.as_deref(), Some(dest.as_path()));
    assert_eq!((item.status, item.downloaded), (Status::Stopped, 0));
    let look = StartLook {
        me: item.place_copy(),
        guessed: false,
        fresh: false,
        others: Vec::new(),
        running: Default::default(),
        clearing: Vec::new(),
    };
    match look.decide() {
        Begin::Fresh(Destination::File(p)) => assert_eq!(p, dest, "its own place"),
        other => panic!("from scratch at its place, not {other:?}"),
    }
    run(&rt, &mut item, Options::default());
    assert_eq!(item.status, Status::Complete, "{:?}", item.error);
    assert_eq!(item.dest, dest);
    assert_eq!(item.file_name, "report.pdf");
    assert_eq!(item.replaces, None, "replaced: nothing left to replace");
    assert!(std::fs::read(&dest).unwrap() == generated(51, 1 << 20));
    assert!(!dir.path().join("report (1).pdf").exists());
}

/// (b) A redownload that fails keeps the old file as it was, and still replaces it when tried
/// again; one stopped part-way does too.
#[test]
fn a_failed_or_stopped_redownload_keeps_the_old_file() {
    let (rt, lab) = lab();
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("setup.exe");
    let mut item = row(lab.url("/gen/1M/setup.exe?seed=52"), &dest, true);
    item.start_over();
    let wrong = mdm_engine::verify::Hash {
        algo: mdm_engine::verify::Algo::Sha256,
        value: vec![0; 32],
    };
    run(
        &rt,
        &mut item,
        Options {
            checksum: Some(wrong),
            ..Options::default()
        },
    );
    assert_eq!(item.status, Status::Error);
    assert_eq!(
        std::fs::read(&dest).unwrap(),
        OLD,
        "the old file is untouched"
    );
    assert_eq!(
        item.replaces.as_deref(),
        Some(dest.as_path()),
        "still to replace"
    );

    // Tried again (Redownload once more, or Resume): it replaces the same file.
    item.start_over();
    assert_eq!(item.replaces.as_deref(), Some(dest.as_path()));
    std::fs::remove_file(mdm_engine::state::state_path(&dest)).ok();
    std::fs::remove_file(mdm_engine::naming::part_path(&dest)).ok();

    // Stopped part-way: the old file is as it was.
    let guard = rt.enter();
    let slow = lab
        .url("/gen/8M/setup.exe?seed=52&rate=1M")
        .parse()
        .unwrap();
    let dl = Download::begin(
        slow,
        Default::default(),
        Options {
            replaces: item.replaces.clone(),
            ..Options::default()
        },
        None,
        0,
        {
            let dest = dest.clone();
            move || Begin::Fresh(Destination::File(dest))
        },
    );
    let end = Instant::now() + Duration::from_secs(30);
    while dl.snapshot().downloaded == 0 {
        assert!(Instant::now() < end, "no data came");
        std::thread::sleep(Duration::from_millis(10));
    }
    dl.cancel();
    drop(guard);
    let stopped = rt.block_on(dl.wait());
    assert!(matches!(stopped, Err(mdm_engine::Error::Cancelled)));
    assert_eq!(
        std::fs::read(&dest).unwrap(),
        OLD,
        "the old file is untouched"
    );
}

/// (c) A new download of a name already taken by a file (not Redownload: nothing of its own to
/// replace) is still saved under the next free numbered name, and the row follows it.
#[test]
fn a_new_download_of_a_taken_name_is_still_numbered() {
    let (rt, lab) = lab();
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("photo.jpg");
    std::fs::write(&dest, OLD).unwrap();
    let mut item = row(lab.url("/gen/64K/photo.jpg?seed=53"), &dest, false);
    item.start_over();
    assert_eq!(
        item.replaces, None,
        "not a finished download's: nothing to replace"
    );
    run(&rt, &mut item, Options::default());
    assert_eq!(item.status, Status::Complete, "{:?}", item.error);
    assert_eq!(item.dest, dir.path().join("photo (1).jpg"));
    assert_eq!(item.file_name, "photo (1).jpg");
    assert_eq!(std::fs::read(&dest).unwrap(), OLD, "the other file is kept");
}
