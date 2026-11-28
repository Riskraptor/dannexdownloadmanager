//! A job begun with its place still to be looked for (#743).

use super::*;

/// The job's progress once it has ended (or after `wait` at most).
fn ended(job: &VideoJob, wait: Duration) -> Progress {
    let end = Instant::now() + wait;
    loop {
        let p = job.progress();
        if p.state != State::Running || Instant::now() > end {
            return p;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// #743: `begin`'s place is the caller's look at the disk, run on the job's own thread: the
/// job runs while the look waits (nowhere yet, its folder not made), then its folder is made
/// there and its place said; one stopped while its place is looked for starts nothing and
/// makes nothing.
#[test]
fn begin_looks_for_its_place_on_the_jobs_own_thread() {
    let dir = tempfile::tempdir().unwrap();
    // A yt-dlp that isn't there: a run fails at once, on its own thread (no network).
    let exe = dir.path().join("no-yt-dlp.exe");
    let begin = |place: PathBuf, wait: std::sync::mpsc::Receiver<()>| {
        VideoJob::begin(
            &exe,
            "https://videos.test/watch?v=1",
            "b",
            move || {
                let _ = wait.recv();
                place
            },
            None,
            None,
            None,
            &Default::default(),
            &Default::default(),
            None,
            None,
        )
        .unwrap()
    };
    let folder = dir.path().join("not there yet");
    let dest = folder.join("Clip (1).mp4");
    let (go, wait) = std::sync::mpsc::channel();
    let job = begin(dest.clone(), wait);
    let p = job.progress();
    assert_eq!(
        p.state,
        State::Running,
        "it runs while its place is looked for"
    );
    assert_eq!(p.place, None);
    assert!(!folder.exists());
    go.send(()).unwrap();
    let p = ended(&job, Duration::from_secs(20));
    assert!(matches!(p.state, State::Failed(_)), "{:?}", p.state);
    assert_eq!(p.place.as_deref(), Some(dest.as_path()));
    assert!(folder.is_dir(), "its folder made on the job's thread");

    let never = dir.path().join("never");
    let (go, wait) = std::sync::mpsc::channel();
    let job = begin(never.join("Clip.mp4"), wait);
    job.stop();
    go.send(()).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let p = job.progress();
    assert_eq!(p.state, State::Stopped);
    assert_eq!(p.place, None);
    assert!(!never.exists(), "nothing made for a stopped one");
}
