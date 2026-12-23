//! Pause and resume: the file's name and place, a changed or damaged file, servers without
//! validators, a crash at the end.

use super::*;

/// Bytes of `range` (a `Range` header, `bytes=a-b`; none: the whole file) that the saved
/// segments say were already on disk: outside every segment's part still to fetch.
fn on_disk(range: Option<&str>, saved: &mdm_engine::state::ResumeState) -> u64 {
    let (from, to) = match range.and_then(|r| r.strip_prefix("bytes=")?.split_once('-')) {
        Some((a, b)) => (
            a.parse::<u64>().unwrap(),
            b.parse::<u64>().map_or(saved.size, |b| b + 1),
        ),
        None => (0, saved.size),
    };
    let to_fetch: u64 = saved
        .segments
        .iter()
        .map(|g| to.min(g.end).saturating_sub(from.max(g.cursor)))
        .sum();
    (to - from) - to_fetch
}

/// Watch `dl` to its end: the file its view last named, and the path it reports. The view is what
/// the app's row follows.
async fn view_and_outcome(dl: Download) -> (Option<std::path::PathBuf>, std::path::PathBuf) {
    let until = std::time::Instant::now() + SETTLE;
    let file = loop {
        let v = dl.snapshot();
        if v.state == mdm_engine::download::State::Done {
            break v.file;
        }
        assert!(
            !matches!(
                v.state,
                mdm_engine::download::State::Failed | mdm_engine::download::State::Cancelled
            ),
            "{:?}",
            v.error
        );
        assert!(std::time::Instant::now() < until, "no end: {:?}", v.state);
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    };
    (file, dl.wait().await.unwrap().path)
}

/// #442: a file took the destination while the download ran, so it was saved under the next
/// number. The view says that name (the row used to keep the old one and open the other file).
#[tokio::test]
async fn the_view_names_the_file_when_its_place_was_taken_meanwhile() {
    // Several connections, and one connection on a server that refuses ranges.
    for query in ["seed=11&rate=4M", "seed=12&rate=4M&no_range=true"] {
        let s = server("").await;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("master.mp4");
        let dl = Download::start(
            Request {
                url: s
                    .url(&format!("/gen/2M/master.mp4?{query}"))
                    .parse()
                    .unwrap(),
                headers: Default::default(),
                dest: Destination::File(dest.clone()),
            },
            fast_opts(),
        );
        // Another program's file, once the download is under way.
        while dl.snapshot().file.is_none() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        std::fs::write(&dest, b"someone else's").unwrap();
        let (file, path) = view_and_outcome(dl).await;
        assert_eq!(path, dir.path().join("master (1).mp4"), "{query}");
        assert_eq!(file.as_deref(), Some(path.as_path()), "{query}");
        assert_eq!(std::fs::read(&dest).unwrap(), b"someone else's");
    }
}

/// #743: a name given before its folder was looked at (Download File Info doesn't wait for a
/// slow disk) is numbered as the download starts when it is taken by then, by a file or by
/// another download's part file: neither is touched, and the view names the file made.
#[tokio::test]
async fn a_name_given_unlooked_is_numbered_as_it_starts() {
    let s = server("").await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("master.mp4");
    std::fs::write(&dest, b"someone else's").unwrap();
    let part = mdm_engine::naming::part_path(&dir.path().join("master (1).mp4"));
    std::fs::write(&part, b"another download's").unwrap();
    let dl = Download::start(
        Request {
            url: s.url("/gen/256K/master.mp4?seed=7").parse().unwrap(),
            headers: Default::default(),
            dest: Destination::Free(dest.clone()),
        },
        fast_opts(),
    );
    let (file, path) = view_and_outcome(dl).await;
    assert_eq!(path, dir.path().join("master (2).mp4"));
    assert_eq!(file.as_deref(), Some(path.as_path()));
    assert_eq!(std::fs::read(&dest).unwrap(), b"someone else's");
    assert_eq!(std::fs::read(&part).unwrap(), b"another download's");
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 256 * 1024);
    // Free, it keeps its name.
    let free = dir.path().join("free.mp4");
    let dl = Download::start(
        Request {
            url: s.url("/gen/64K/free.mp4?seed=8").parse().unwrap(),
            headers: Default::default(),
            dest: Destination::Free(free.clone()),
        },
        fast_opts(),
    );
    assert_eq!(view_and_outcome(dl).await.1, free);
}

/// #743: `Download::begin` hands the look at the disk to a thread beside the caller (a window):
/// the download is there at once, showing what the caller showed, and goes on from its resume
/// state, or starts from scratch, as the look says.
#[tokio::test]
async fn begin_looks_at_the_disk_beside_the_caller() {
    use mdm_engine::Begin;
    let s = server("rate=1M").await;
    let (dir, state) = paused(&s, "/gen/8M/slow.bin?seed=21").await;
    let saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    let before = saved.downloaded();
    s.set_faults(Faults::default());
    // A disk slow to answer: the look takes its time, the caller doesn't wait for it.
    let asked = std::time::Instant::now();
    let dl = Download::begin(
        saved.url.clone(),
        Default::default(),
        fast_opts(),
        None,
        before,
        {
            let state = state.clone();
            move || {
                std::thread::sleep(std::time::Duration::from_millis(400));
                Begin::Resume(state)
            }
        },
    );
    assert!(asked.elapsed() < std::time::Duration::from_millis(300));
    assert_eq!(dl.snapshot().downloaded, before, "what the caller showed");
    let (file, path) = view_and_outcome(dl).await;
    assert_eq!(path, saved.dest);
    assert_eq!(file.as_deref(), Some(path.as_path()));
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 8 << 20);
    assert!(!state.exists(), "resumed, its state removed on completion");

    // Nothing to resume: from scratch where the look says.
    let fresh = dir.path().join("fresh.bin");
    let dl = Download::begin(
        s.url("/gen/64K/fresh.bin?seed=22").parse().unwrap(),
        Default::default(),
        fast_opts(),
        None,
        0,
        {
            let fresh = fresh.clone();
            move || Begin::Fresh(Destination::File(fresh))
        },
    );
    assert_eq!(view_and_outcome(dl).await.1, fresh);
    assert_eq!(std::fs::metadata(&fresh).unwrap().len(), 64 * 1024);
}

/// A folder that can't be there (a removed drive) is said as the download's failure, the figure
/// the caller showed for its data kept; a stop while the disk is asked ends it at once.
#[tokio::test]
async fn begin_keeps_the_figure_of_a_folder_gone_and_stops_while_it_asks() {
    use mdm_engine::Begin;
    let s = server("").await;
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("not a folder");
    std::fs::write(&blocker, b"a file").unwrap();
    let gone = blocker.join("sub").join("x.bin");
    let dl = Download::begin(
        s.url("/gen/64K/x.bin?seed=23").parse().unwrap(),
        Default::default(),
        fast_opts(),
        None,
        1234,
        move || Begin::Fresh(Destination::File(gone)),
    );
    let until = std::time::Instant::now() + SETTLE;
    let v = loop {
        let v = dl.snapshot();
        if v.state == mdm_engine::download::State::Failed {
            break v;
        }
        assert!(std::time::Instant::now() < until, "no end: {:?}", v.state);
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    };
    assert!(matches!(
        v.failure,
        Some(mdm_engine::Error::DestinationUnavailable(_))
    ));
    assert_eq!(v.downloaded, 1234);

    let dl = Download::begin(
        s.url("/gen/64K/y.bin?seed=24").parse().unwrap(),
        Default::default(),
        fast_opts(),
        None,
        0,
        || {
            std::thread::sleep(std::time::Duration::from_secs(2));
            Begin::Fresh(Destination::Dir(std::path::PathBuf::from("unused")))
        },
    );
    let asked = std::time::Instant::now();
    dl.cancel();
    assert!(matches!(dl.wait().await, Err(mdm_engine::Error::Cancelled)));
    assert!(asked.elapsed() < std::time::Duration::from_secs(1));
}

/// The same for a resumed download: the row follows, and the resume itself still works.
#[tokio::test]
async fn the_view_names_the_file_when_a_resume_finds_its_place_taken() {
    let s = server("rate=1M").await;
    let (dir, state) = paused(&s, "/gen/8M/master.mp4?seed=13").await;
    let dest = mdm_engine::state::ResumeState::load(&state).unwrap().dest;
    std::fs::write(&dest, b"someone else's").unwrap();
    s.set_faults(Faults::default());
    let dl = Download::resume(state.clone(), Default::default(), fast_opts()).unwrap();
    let (file, path) = view_and_outcome(dl).await;
    assert_eq!(path.parent(), Some(dir.path()));
    assert_ne!(path, dest);
    assert_eq!(file.as_deref(), Some(path.as_path()));
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 8 << 20);
    assert!(!state.exists(), "state file removed on completion");
    assert_eq!(std::fs::read(&dest).unwrap(), b"someone else's");
}

#[tokio::test]
async fn pause_and_resume_continues_where_it_stopped() {
    let s = server("rate=1M").await;
    let (_dir, state) = paused(&s, "/gen/8M/r.bin?seed=7").await;
    let saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    let before = saved.downloaded();
    assert!(
        before > 0 && before < 8 << 20,
        "partial progress saved: {before}"
    );
    // Every request of the stopped download is in the log (`paused`): only the resume's follow.
    s.clear_log();

    let out = Download::resume(state.clone(), Default::default(), fast_opts())
        .unwrap()
        .wait()
        .await
        .unwrap();
    let data = std::fs::read(&out.path).unwrap();
    let mut want = vec![0; 8 << 20];
    content::fill(7, 0, &mut want);
    assert!(data == want, "content mismatch after resume");
    assert!(!state.exists(), "state file removed on completion");
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("the resume's requests end");
    // Nothing that was on disk is asked for again, but for the few bytes before each part that
    // a connection re-reads to check the file is the same (verify_overlap). How much of the
    // rest comes twice depends on timing (a part split while its bytes are on the way), so a
    // total would be flaky on a busy machine (#123).
    let overlap = fast_opts().verify_overlap;
    for e in s.log() {
        assert!(
            on_disk(e.range.as_deref(), &saved) <= overlap,
            "the resume asked again for data it had: {:?} ({} on disk)",
            e.range,
            on_disk(e.range.as_deref(), &saved)
        );
    }
    assert!(!s.log().is_empty());
    assert!(
        s.log().iter().all(|e| e.if_range.is_some()),
        "resume validates with If-Range"
    );
}

/// A stopped download moved to another folder under another name goes on there from what it had,
/// and nothing of it stays behind.
#[tokio::test]
async fn a_stopped_download_goes_on_in_its_new_folder() {
    let s = server("rate=1M").await;
    let (dir, state) = paused(&s, "/gen/8M/moved.bin?seed=23").await;
    let saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    let before = saved.downloaded();
    assert!(before > 0 && before < 8 << 20, "partial: {before}");
    let to = dir.path().join("elsewhere").join("other.bin");
    assert!(mdm_engine::relocate::unfinished(&saved.dest, &to, None).unwrap());
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["elsewhere"], "nothing stays behind");
    s.clear_log();

    let state = mdm_engine::state::find_state(&to).expect("its state went along");
    let out = Download::resume(state, Default::default(), fast_opts())
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert_eq!(out.path, to);
    let mut want = vec![0; 8 << 20];
    content::fill(23, 0, &mut want);
    assert!(std::fs::read(&out.path).unwrap() == want, "content");
    let overlap = fast_opts().verify_overlap;
    for e in s.log() {
        assert!(
            on_disk(e.range.as_deref(), &saved) <= overlap,
            "asked again for data it had: {:?}",
            e.range
        );
    }
}

/// What came in of a stopped download, taken to another computer in one file: it goes on there
/// from what it had, and here it can still go on too.
#[tokio::test]
async fn a_download_taken_to_another_computer_goes_on_there() {
    use mdm_engine::carry;
    let s = server("rate=1M").await;
    let (_here, state) = paused(&s, "/gen/8M/taken.bin?seed=29").await;
    let saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    let before = saved.downloaded();
    assert!(before > 0 && before < 8 << 20, "partial: {before}");
    let there = tempfile::tempdir().unwrap();
    let file = there.path().join("taken.bin.ddmpack");
    carry::pack(&saved.dest, "taken.bin", Default::default(), &file).unwrap();
    let to = there.path().join("new").join("taken.bin");
    let pack = carry::unpack(&file, &to, None).unwrap();
    assert_eq!((pack.size(), pack.downloaded()), (8 << 20, before));
    s.clear_log();

    let mut want = vec![0; 8 << 20];
    content::fill(29, 0, &mut want);
    let overlap = fast_opts().verify_overlap;
    let state_there = mdm_engine::state::find_state(&to).expect("its state is there");
    for state in [state_there, state] {
        let out = Download::resume(state, Default::default(), fast_opts())
            .unwrap()
            .wait()
            .await
            .unwrap();
        assert!(std::fs::read(&out.path).unwrap() == want, "content");
    }
    for e in s.log() {
        assert!(
            on_disk(e.range.as_deref(), &saved) <= overlap,
            "asked again for data it had: {:?}",
            e.range
        );
    }
}

/// A download Dannex 0.6.5 or earlier stopped has `<file>.mdm.part` and `<file>.mdm.json`:
/// given its old state file (`dannexdownloadmanager-cli resume x.mdm.json`), it continues where
/// it stopped, under today's names (`.ddm.part`, `.ddm.json`), and no file keeps the old name.
#[tokio::test]
async fn a_download_stopped_under_the_former_names_resumes_as_ddm() {
    let s = server("rate=1M").await;
    let (dir, state) = paused(&s, "/gen/8M/old.bin?seed=21").await;
    let saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    let before = saved.downloaded();
    assert!(before > 0 && before < 8 << 20, "partial: {before}");
    assert!(state.to_string_lossy().ends_with(".ddm.json"), "{state:?}");
    // What 0.6.5 left on the disk.
    let part = mdm_engine::naming::part_path(&saved.dest);
    let old_part = mdm_engine::naming::legacy_part_path(&saved.dest);
    let old_state = dir.path().join("old.bin.mdm.json");
    std::fs::rename(&part, &old_part).unwrap();
    std::fs::rename(&state, &old_state).unwrap();
    s.clear_log();

    let out = Download::resume(old_state.clone(), Default::default(), fast_opts())
        .unwrap()
        .wait()
        .await
        .unwrap();
    let mut want = vec![0; 8 << 20];
    content::fill(21, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content after resume"
    );
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("the resume's requests end");
    let overlap = fast_opts().verify_overlap;
    assert!(
        s.log()
            .iter()
            .all(|e| on_disk(e.range.as_deref(), &saved) <= overlap),
        "the old part file's data was kept, not asked for again"
    );
    let left: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, ["old.bin"], "only the finished file is left");
}

#[tokio::test]
async fn resume_detects_changed_file() {
    let s = server("rate=1M").await;
    let (_dir, state) = paused(&s, "/gen/8M?seed=8").await;
    // Pretend the data so far was fetched under another version of the file: another ETag and
    // date, and other bytes.
    another_version(&state, true);
    let err = Download::resume(state, Default::default(), fast_opts())
        .unwrap()
        .wait()
        .await
        .unwrap_err();
    assert!(matches!(err, mdm_engine::Error::FileChanged), "{err}");
}

/// What was downloaded so far, as if another of the site's servers had sent it (its own ETag and
/// date) and, with `bytes`, as if the file had been another one then.
fn another_version(state: &std::path::Path, bytes: bool) {
    let mut saved = mdm_engine::state::ResumeState::load(state).unwrap();
    saved.validators.etag = Some("\"another-version\"".into());
    saved.validators.last_modified = Some("Wed, 21 Oct 2015 07:28:00 GMT".into());
    std::fs::write(state, serde_json::to_vec(&saved).unwrap()).unwrap();
    if bytes {
        let part = mdm_engine::naming::part_path(&saved.dest);
        let other: Vec<u8> = std::fs::read(&part).unwrap().iter().map(|b| !b).collect();
        std::fs::write(&part, other).unwrap();
    }
}

/// The server asked after a pause has the same file under another date and ETag (another machine of
/// the site's): its bytes are compared with those on disk, and the download goes on.
#[tokio::test]
async fn a_resume_goes_on_from_another_copy_of_the_file() {
    let s = server("rate=1M").await;
    let (_dir, state) = paused(&s, "/gen/8M/copy.bin?seed=9").await;
    let had = mdm_engine::state::ResumeState::load(&state)
        .unwrap()
        .downloaded();
    another_version(&state, false);
    s.clear_log();
    let out = Download::resume(state, Default::default(), fast_opts())
        .unwrap()
        .wait()
        .await
        .expect("the same bytes are the same file");
    let mut want = vec![0; 8 << 20];
    content::fill(9, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
    let sent: u64 = s
        .log()
        .iter()
        .filter(|e| e.status == 206)
        .map(|e| e.bytes_sent)
        .sum();
    assert!(
        sent < (8 << 20) - had + (1 << 20),
        "not from the start: {sent}"
    );
}

/// Pause, then drop the saved validator (a server without ETag/Last-Modified): the resume can
/// only notice a changed file through the overlap check.
async fn paused_without_validator(
    s: &LabServer,
    path: &str,
) -> (tempfile::TempDir, std::path::PathBuf) {
    let (dir, state) = paused(s, path).await;
    let mut saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    saved.validators = Default::default();
    std::fs::write(&state, serde_json::to_vec(&saved).unwrap()).unwrap();
    (dir, state)
}

#[tokio::test]
async fn resume_without_validator_checks_overlap_and_completes() {
    let s = server("rate=1M").await;
    let (_dir, state) = paused_without_validator(&s, "/gen/8M/o.bin?seed=11").await;
    s.clear_log();
    let out = Download::resume(state, Default::default(), fast_opts())
        .unwrap()
        .wait()
        .await
        .unwrap();
    let mut want = vec![0; 8 << 20];
    content::fill(11, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
}

#[tokio::test]
async fn resume_overlap_check_detects_changed_data() {
    let s = server("rate=1M").await;
    let (_dir, state) = paused_without_validator(&s, "/gen/8M/c.bin?seed=12").await;
    // Make the data on disk differ from the server's just before every resume point, as if
    // the file had changed on the server since.
    let mut saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    let part = mdm_engine::naming::part_path(&saved.dest);
    let mut bytes = std::fs::read(&part).unwrap();
    // Every part with data resumes inside it: a finished one is saved as half done (its data is
    // on disk all the same). Which parts are under way when the download stops depends on the
    // machine's speed (#123: on a busy one only the first connection had any).
    for seg in &mut saved.segments {
        if seg.cursor == seg.end && seg.end - seg.start > 4096 {
            seg.cursor = seg.start + (seg.end - seg.start) / 2;
        }
    }
    std::fs::write(&state, serde_json::to_vec(&saved).unwrap()).unwrap();
    let mut flipped = 0;
    for seg in &saved.segments {
        if seg.cursor > seg.start && seg.cursor < seg.end {
            bytes[seg.cursor as usize - 1] ^= 0xff;
            flipped += 1;
        }
    }
    assert!(flipped > 0, "some segment was partly downloaded");
    std::fs::write(&part, bytes).unwrap();
    let err = Download::resume(state, Default::default(), fast_opts())
        .unwrap()
        .wait()
        .await
        .unwrap_err();
    assert!(matches!(err, mdm_engine::Error::FileChanged), "{err}");
}

#[tokio::test]
async fn a_download_completing_during_a_progress_save_finishes() {
    // #116: progress saved every millisecond, so one is under way (flushing the part file) as
    // the last bytes arrive. The download must wait for it, then finish: no "part file still
    // in use", and no progress file written beside the finished file afterwards (#106).
    let s = server("rate=4M").await;
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/8M/s.bin?seed=34").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let opts = Options {
        save_interval: std::time::Duration::from_millis(1),
        ..fast_opts()
    };
    let out = Download::start(req, opts).wait().await.expect("finished");
    assert_eq!(std::fs::metadata(&out.path).unwrap().len(), 8 << 20);
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(
        !mdm_engine::state::state_path(&out.path).exists(),
        "no progress file beside the finished file"
    );
}

#[tokio::test]
async fn crash_after_the_final_rename_completes_on_resume() {
    let s = server("rate=1M").await;
    let (_dir, state) = paused(&s, "/gen/8M/f.bin?seed=13").await;
    // Simulate a crash right after the part file was renamed, before the state was removed.
    let saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    std::fs::rename(mdm_engine::naming::part_path(&saved.dest), &saved.dest).unwrap();
    let out = Download::resume(state.clone(), Default::default(), fast_opts())
        .unwrap()
        .wait()
        .await
        .expect("recognised as complete");
    assert_eq!(out.path, saved.dest);
    assert!(!state.exists(), "state removed");
}

#[tokio::test]
async fn resume_rejects_damaged_part_file() {
    let s = server("rate=1M").await;
    let (_dir, state) = paused(&s, "/gen/8M?seed=9").await;
    let saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(mdm_engine::naming::part_path(&saved.dest))
        .unwrap()
        .set_len(10)
        .unwrap();
    let err = Download::resume(state, Default::default(), fast_opts())
        .unwrap()
        .wait()
        .await
        .unwrap_err();
    assert!(matches!(err, mdm_engine::Error::BadState(_)), "{err}");
}

#[tokio::test]
async fn changed_file_fails() {
    // Requests 1–4 see the original validators (probe + 3 range answers confirm ranges);
    // from request 5 on the file has changed, bytes and all, so If-Range yields 200.
    let s = server("rate=2M&etag_change_every=5&new_bytes=1").await;
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/4M").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let err = Download::start(req, fast_opts()).wait().await.unwrap_err();
    assert!(matches!(err, mdm_engine::Error::FileChanged), "{err}");
}
