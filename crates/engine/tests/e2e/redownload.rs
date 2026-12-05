//! Redownload (`Options::replaces`): the new copy of a finished file takes that file's place once
//! it is whole, under the same name; a new copy that fails or is stopped leaves the old file as it
//! was; any other file at the destination still numbers the new one beside it.

use super::*;

const OLD: &[u8] = b"the copy downloaded before";

/// Generated content `seed` of `size` bytes, as the lab server sends it.
fn generated(seed: u64, size: usize) -> Vec<u8> {
    let mut want = vec![0; size];
    content::fill(seed, 0, &mut want);
    want
}

/// The files in `dir` besides DDM's own (`.ddm…`), sorted: a numbered copy shows here.
fn names(dir: &std::path::Path) -> Vec<String> {
    let mut n: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| !n.contains(".ddm"))
        .collect();
    n.sort();
    n
}

/// The owner's report: Redownload saved "name (1).ext" beside the file it was asked to replace.
/// Now the finished file is replaced under its own name, on several connections and on one.
#[tokio::test]
async fn a_redownload_replaces_its_file_under_the_same_name() {
    for (seed, query) in [(41, "rate=8M"), (42, "rate=8M&no_range=true")] {
        let s = server("").await;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("report.pdf");
        std::fs::write(&dest, OLD).unwrap();
        let out = Download::start(
            Request {
                url: s
                    .url(&format!("/gen/1M/report.pdf?seed={seed}&{query}"))
                    .parse()
                    .unwrap(),
                headers: Default::default(),
                dest: Destination::File(dest.clone()),
            },
            Options {
                replaces: Some(dest.clone()),
                ..fast_opts()
            },
        )
        .wait()
        .await
        .expect("the redownload completes");
        assert_eq!(out.path, dest, "{query}: the same name, not a numbered one");
        assert!(
            std::fs::read(&dest).unwrap() == generated(seed, 1 << 20),
            "{query}: the new content replaced the old"
        );
        assert_eq!(
            names(dir.path()),
            ["report.pdf"],
            "{query}: nothing beside it"
        );
    }
}

/// A redownload that fails (here its checksum doesn't match, once every byte came) or is stopped
/// never touches the old file: it is replaced only by a whole, checked new copy.
#[tokio::test]
async fn a_failed_or_stopped_redownload_leaves_the_old_file() {
    // Failed at the very end, after the whole file came.
    let s = server("").await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("setup.exe");
    std::fs::write(&dest, OLD).unwrap();
    let algo = mdm_engine::verify::Algo::Sha256;
    let wrong = mdm_engine::verify::Hash {
        algo,
        value: vec![0; 32],
    };
    let err = Download::start(
        Request {
            url: s.url("/gen/1M/setup.exe?seed=43").parse().unwrap(),
            headers: Default::default(),
            dest: Destination::File(dest.clone()),
        },
        Options {
            replaces: Some(dest.clone()),
            checksum: Some(wrong),
            ..fast_opts()
        },
    )
    .wait()
    .await
    .unwrap_err();
    assert!(
        matches!(err, mdm_engine::Error::ChecksumMismatch(_)),
        "{err:?}"
    );
    assert_eq!(
        std::fs::read(&dest).unwrap(),
        OLD,
        "the old file is as it was"
    );

    // Stopped part-way (the server holds the rest back, so it can't finish first).
    let s = server("rate=4M&stall_at=512K").await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("movie.mkv");
    std::fs::write(&dest, OLD).unwrap();
    let dl = Download::start(
        Request {
            url: s.url("/gen/4M/movie.mkv?seed=44").parse().unwrap(),
            headers: Default::default(),
            dest: Destination::File(dest.clone()),
        },
        Options {
            replaces: Some(dest.clone()),
            ..fast_opts()
        },
    );
    let until = std::time::Instant::now() + SETTLE;
    while dl.snapshot().downloaded == 0 {
        assert!(std::time::Instant::now() < until, "no data came");
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    dl.cancel();
    assert!(matches!(dl.wait().await, Err(mdm_engine::Error::Cancelled)));
    assert_eq!(
        std::fs::read(&dest).unwrap(),
        OLD,
        "the old file is as it was"
    );
    s.set_faults(Faults::default());
}

/// A new download of a name already taken (no `replaces`, or `replaces` naming another file) is
/// still saved under the next free numbered name: only Redownload's own file is ever replaced.
#[tokio::test]
async fn a_new_download_of_a_taken_name_is_still_numbered() {
    let s = server("").await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("photo.jpg");
    std::fs::write(&dest, OLD).unwrap();
    for (seed, replaces, want) in [
        (45, None, "photo (1).jpg"),
        (46, Some(dir.path().join("other.jpg")), "photo (2).jpg"),
    ] {
        let out = Download::start(
            Request {
                url: s
                    .url(&format!("/gen/64K/photo.jpg?seed={seed}"))
                    .parse()
                    .unwrap(),
                headers: Default::default(),
                dest: Destination::File(dest.clone()),
            },
            Options {
                replaces,
                ..fast_opts()
            },
        )
        .wait()
        .await
        .unwrap();
        assert_eq!(out.path, dir.path().join(want));
        assert_eq!(std::fs::read(&dest).unwrap(), OLD, "the file there is kept");
    }
}

/// A redownload stopped and resumed later (the app gives `replaces` again) still replaces its
/// file under the same name.
#[tokio::test]
async fn a_resumed_redownload_replaces_its_file_too() {
    let s = server("rate=1M").await;
    let (dir, state) = paused(&s, "/gen/8M/backup.zip?seed=47").await;
    let dest = mdm_engine::state::ResumeState::load(&state).unwrap().dest;
    std::fs::write(&dest, OLD).unwrap();
    s.set_faults(Faults::default());
    let opts = Options {
        replaces: Some(dest.clone()),
        ..fast_opts()
    };
    let out = Download::resume(state, Default::default(), opts)
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert_eq!(out.path, dest);
    assert!(std::fs::read(&dest).unwrap() == generated(47, 8 << 20));
    assert_eq!(names(dir.path()), ["backup.zip"]);
}
