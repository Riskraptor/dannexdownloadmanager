//! DDM's own temporary folder (`naming::set_own_temp_dir`, the app's default): an unfinished
//! download's part and state wait there, never in its folder, and the finished file arrives by a
//! rename; downloads from before (their files beside them) go on and finish where they are; a
//! download folder deleted meanwhile is made again; a copy that was putting the file in place
//! when DDM ended completes without a second copy; DDM's own fetches keep theirs beside them. Its
//! own test program: the setting is the process's, and the other tests' files stay beside theirs.

use mdm_engine::planner::SavedSegment;
use mdm_engine::state::{ResumeState, Validators};
use mdm_engine::{Destination, Download, Options, Request};
use mdm_labserver::{Config, Faults, LabServer, content};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SETTLE: Duration = Duration::from_secs(20);

fn opts() -> Options {
    Options {
        retry_delay: Duration::from_millis(50),
        save_interval: Duration::from_millis(100),
        ..Options::default()
    }
}

/// The names in `dir` (none when it isn't there), sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn want(seed: u64, size: usize) -> Vec<u8> {
    let mut v = vec![0; size];
    content::fill(seed, 0, &mut v);
    v
}

fn start(s: &LabServer, path: &str, dir: &Path) -> Download {
    Download::start(
        Request {
            url: s.url(path).parse().unwrap(),
            headers: Default::default(),
            dest: Destination::Dir(dir.to_owned()),
        },
        opts(),
    )
}

/// Wait until `dl` has its file and `bytes` of it; its file.
async fn under_way(dl: &Download, bytes: u64) -> PathBuf {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let snap = dl.snapshot();
        if let Some(f) = snap.file.filter(|_| snap.downloaded >= bytes) {
            return f;
        }
        assert!(Instant::now() < deadline, "never started");
    }
}

/// A download of `path` into `dir` stopped once a MiB is in (the server holds the rest back);
/// its file.
async fn paused(s: &LabServer, path: &str, dir: &Path) -> PathBuf {
    let faults = s.faults();
    s.set_faults(Faults {
        stall_at: Some(2 << 20),
        ..faults.clone()
    });
    let dl = start(s, path, dir);
    let file = under_way(&dl, 1 << 20).await;
    dl.cancel();
    assert!(dl.wait().await.is_err());
    s.set_faults(faults);
    tokio::time::timeout(SETTLE, s.settled()).await.unwrap();
    file
}

/// One test, in steps: the setting is process-wide.
#[tokio::test(flavor = "multi_thread")]
async fn unfinished_downloads_wait_in_ddms_own_folder() {
    let s = LabServer::start(Config {
        faults: Faults::parse("rate=1M").unwrap(),
        ..Config::default()
    })
    .await
    .unwrap();
    let root = tempfile::tempdir().unwrap();
    let (dl_dir, own) = (
        root.path().join("downloads"),
        root.path().join("data").join("temp"),
    );
    std::fs::create_dir_all(&dl_dir).unwrap();
    mdm_engine::naming::set_own_temp_dir(Some(own.clone()));

    // 1. Its part and state in DDM's folder while it runs, nothing in its own folder; then the
    //    finished file alone, and DDM's folder empty.
    let dl = start(&s, "/gen/3M/first.bin?seed=51", &dl_dir);
    let file = under_way(&dl, 256 << 10).await;
    let hashed = mdm_engine::naming::hashed_name(&file);
    assert_eq!(
        names(&own),
        [format!("{hashed}.ddm.json"), format!("{hashed}.ddm.part")]
    );
    assert!(names(&dl_dir).is_empty(), "{:?}", names(&dl_dir));
    let out = dl.wait().await.unwrap();
    assert!(std::fs::read(&out.path).unwrap() == want(51, 3 << 20));
    assert_eq!(names(&dl_dir), ["first.bin"]);
    assert!(names(&own).is_empty(), "{:?}", names(&own));

    // 2. Paused there: its state is found by its file alone, and it goes on from the data on
    //    the disk to the end, nothing left.
    let file = paused(&s, "/gen/6M/second.bin?seed=52", &dl_dir).await;
    let state = mdm_engine::state::state_path(&file);
    assert_eq!(state.parent(), Some(own.as_path()));
    let had = ResumeState::load(&state).unwrap().downloaded();
    s.clear_log();
    let out = Download::resume(state, Default::default(), opts())
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert!(std::fs::read(&out.path).unwrap() == want(52, 6 << 20));
    tokio::time::timeout(SETTLE, s.settled()).await.unwrap();
    let asked: u64 = s.log().iter().map(|e| e.bytes_sent).sum();
    assert!(asked < (6 << 20) - had / 2, "{asked} asked, {had} kept");
    assert_eq!(names(&dl_dir), ["first.bin", "second.bin"]);
    assert!(names(&own).is_empty(), "{:?}", names(&own));

    // 3. A download from before DDM's folder (its files beside it, as DDM 2.1 kept them) goes on
    //    and finishes beside it: nothing moves, nothing comes into DDM's folder.
    mdm_engine::naming::set_own_temp_dir(None);
    let file = paused(&s, "/gen/6M/third.bin?seed=53", &dl_dir).await;
    let (beside_part, beside_state) = (
        mdm_engine::naming::beside_part_path(&file),
        mdm_engine::naming::beside(&file, ".ddm.json"),
    );
    assert!(beside_part.exists() && beside_state.exists());
    mdm_engine::naming::set_own_temp_dir(Some(own.clone()));
    assert_eq!(mdm_engine::state::state_path(&file), beside_state);
    let dl = Download::resume(beside_state.clone(), Default::default(), opts()).unwrap();
    under_way(&dl, 3 << 20).await;
    assert!(names(&own).is_empty(), "{:?}", names(&own));
    assert!(beside_part.exists(), "it goes on beside its file");
    let out = dl.wait().await.unwrap();
    assert!(std::fs::read(&out.path).unwrap() == want(53, 6 << 20));
    assert_eq!(names(&dl_dir), ["first.bin", "second.bin", "third.bin"]);
    assert!(names(&own).is_empty());

    // 4. Its folder deleted while it waits in DDM's folder: the resume makes it again and the
    //    file arrives whole.
    let gone = root.path().join("removed later");
    let file = paused(&s, "/gen/3M/fourth.bin?seed=54", &gone).await;
    std::fs::remove_dir_all(&gone).unwrap();
    let state = mdm_engine::state::state_path(&file);
    let out = Download::resume(state, Default::default(), opts())
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert_eq!(out.path, file);
    assert!(std::fs::read(&out.path).unwrap() == want(54, 3 << 20));
    assert!(names(&own).is_empty());

    // 5. And deleted while it runs: made again at the end.
    let gone = root.path().join("removed while running");
    let dl = start(&s, "/gen/2M/fifth.bin?seed=55", &gone);
    let file = under_way(&dl, 256 << 10).await;
    std::fs::remove_dir_all(&gone).unwrap();
    let out = dl.wait().await.unwrap();
    assert_eq!(out.path, file);
    assert!(std::fs::read(&out.path).unwrap() == want(55, 2 << 20));

    // 6. DDM ended while a copy from another drive was putting a file in place: the file whole
    //    in its folder, the part still in DDM's. The resume sees the same bytes and completes,
    //    without a second copy; a file of the person's that merely has the length is never
    //    taken for it (the download then finishes under the next free name).
    let size = 1 << 20;
    let data = want(56, size);
    let at_end = |dest: &Path, part_bytes: &[u8], dest_bytes: &[u8]| {
        let url: url::Url = s.url("/gen/1M/sixth.bin?seed=56").parse().unwrap();
        let mut st = ResumeState::new(
            url.clone(),
            url,
            dest.to_owned(),
            size as u64,
            Validators::default(),
        );
        let part = mdm_engine::naming::part_path(dest);
        std::fs::write(&part, part_bytes).unwrap();
        std::fs::write(dest, dest_bytes).unwrap();
        st.set_part(&part);
        st.segments = vec![SavedSegment {
            start: 0,
            cursor: size as u64,
            end: size as u64,
        }];
        let state = mdm_engine::naming::new_state_path(dest);
        st.write(&state).unwrap();
        (part, state)
    };
    let dest = dl_dir.join("sixth.bin");
    let (part, state) = at_end(&dest, &data, &data);
    let out = Download::resume(state.clone(), Default::default(), opts())
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert_eq!(out.path, dest);
    assert!(!part.exists() && !state.exists());
    assert!(!dl_dir.join("sixth (1).bin").exists());
    let mine = dl_dir.join("seventh.bin");
    let theirs = vec![7u8; size];
    let (part, state) = at_end(&mine, &data, &theirs);
    let out = Download::resume(state.clone(), Default::default(), opts())
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert_eq!(out.path, dl_dir.join("seventh (1).bin"));
    assert_eq!(std::fs::read(&mine).unwrap(), theirs, "the person's file");
    assert!(std::fs::read(&out.path).unwrap() == data);
    assert!(!part.exists() && !state.exists());
    assert!(names(&own).is_empty(), "{:?}", names(&own));

    // 7. DDM's own fetches (its helpers, an update: `mdm_engine::fetch`) keep their part and state
    //    beside their file in its data folder, whatever the temporary folders.
    let faults = s.faults();
    s.set_faults(Faults {
        stall_at: Some(1 << 20),
        ..faults.clone()
    });
    let path = root.path().join("data").join("tools").join("helper.bin");
    let url: url::Url = s.url("/gen/2M/helper.bin?seed=59").parse().unwrap();
    let fetching = {
        let path = path.clone();
        tokio::spawn(async move { mdm_engine::fetch(url, &path, opts(), |_, _| {}).await })
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    while !mdm_engine::naming::beside_part_path(&path).exists() {
        assert!(Instant::now() < deadline, "no part file beside it");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(names(&own).is_empty(), "{:?}", names(&own));
    s.set_faults(faults);
    let out = fetching.await.unwrap().unwrap();
    assert!(std::fs::read(&out.path).unwrap() == want(59, 2 << 20));
    assert_eq!(names(path.parent().unwrap()), ["helper.bin"]);

    // 8. A download folder on another drive (DDM_TEST_OTHER_DRIVE names a folder there): its
    //    files wait in a hidden `.ddm` beside it, so finishing is a rename; the `.ddm` goes at
    //    the end.
    if let Some(other) = std::env::var_os("DDM_TEST_OTHER_DRIVE") {
        let other = PathBuf::from(other).join(format!("ddm-own-temp-{}", std::process::id()));
        std::fs::create_dir_all(&other).unwrap();
        assert_eq!(mdm_engine::disk::same_volume(&other, &own), Some(false));
        let dl = start(&s, "/gen/3M/eighth.bin?seed=58", &other);
        under_way(&dl, 256 << 10).await;
        let hidden = other.join(".ddm");
        assert_eq!(
            names(&hidden),
            ["eighth.bin.ddm.json", "eighth.bin.ddm.part"]
        );
        assert_eq!(names(&other), [".ddm"]);
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            let attrs = std::fs::metadata(&hidden).unwrap().file_attributes();
            assert!(attrs & 2 != 0, "hidden: {attrs:#x}");
        }
        let out = dl.wait().await.unwrap();
        assert!(std::fs::read(&out.path).unwrap() == want(58, 3 << 20));
        assert_eq!(names(&other), ["eighth.bin"]);
        assert!(names(&own).is_empty());
        let _ = std::fs::remove_dir_all(&other);
    }
    mdm_engine::naming::set_own_temp_dir(None);
}
