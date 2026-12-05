//! A video download against the fake: the fake copied beside it, the job run to its end, its log.

use super::*;

/// The fake, as a copy of this program named `fake-ytdlp` in `dir`.
pub(super) fn fake_in(me: &Path, dir: &Path) -> PathBuf {
    let exe = dir.join(format!("fake-ytdlp{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(me, &exe).expect("copy the fake");
    exe
}

/// Download with `subs` while the fake behaves as `mode`; the end state, its log and folder.
pub(super) fn download(
    me: &Path,
    mode: &str,
    subs: &Subs,
) -> (mdm_tools::video::Progress, Vec<String>) {
    let (p, files, _out) = download_as(me, mode, subs, "b", "Talk");
    (p, files)
}

/// The same for the page at `url`; also hands back the output folder.
pub(super) fn download_page(
    me: &Path,
    url: &str,
    mode: &str,
    subs: &Subs,
) -> (mdm_tools::video::Progress, Vec<String>, tempfile::TempDir) {
    download_from(me, url, mode, subs, "b", "Talk")
}

/// The same with a format `selector` and a file `stem`; also hands back the output folder.
pub(super) fn download_as(
    me: &Path,
    mode: &str,
    subs: &Subs,
    selector: &str,
    stem: &str,
) -> (mdm_tools::video::Progress, Vec<String>, tempfile::TempDir) {
    download_from(me, "https://video.example/talk", mode, subs, selector, stem)
}

fn download_from(
    me: &Path,
    url: &str,
    mode: &str,
    subs: &Subs,
    selector: &str,
    stem: &str,
) -> (mdm_tools::video::Progress, Vec<String>, tempfile::TempDir) {
    let tools = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    std::fs::write(out.path().join("mode.txt"), mode).unwrap();
    let exe = fake_in(me, tools.path());
    let job = VideoJob::start(
        &exe,
        url,
        selector,
        out.path(),
        stem,
        None,
        None,
        None,
        &Default::default(),
        subs,
        None,
    )
    .expect("started");
    let end = Instant::now() + Duration::from_secs(120);
    let p = loop {
        let p = job.progress();
        if p.state != State::Running {
            break p;
        }
        assert!(Instant::now() < end, "still running: {p:?}");
        std::thread::sleep(Duration::from_millis(100));
    };
    let mut files: Vec<String> = std::fs::read_dir(out.path())
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.ends_with(".txt") && !n.ends_with(".log"))
        .collect();
    files.sort();
    (p, files, out)
}

pub(super) fn log_of(p: &mdm_tools::video::Progress) -> Vec<String> {
    p.events.iter().map(|(_, t)| t.clone()).collect()
}

/// Asked to list its tests (`--list --format terse`, as cargo-nextest asks; with `--ignored`, the
/// ignored ones): this whole program is one test, `name`. Anything else runs the checks.
pub(super) fn listed(name: &str) -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.iter().any(|a| a == "--list") {
        return false;
    }
    if !args.iter().any(|a| a == "--ignored") {
        println!("{name}: test");
    }
    true
}
