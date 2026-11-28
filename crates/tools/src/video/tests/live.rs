//! Live checks against a real site and yt-dlp (ignored unless asked for, with `MDM_LIVE_*`).

use super::*;

/// Live (network, yt-dlp): `MDM_LIVE_YTDLP=<yt-dlp.exe> MDM_LIVE_PAGE=<video page>
/// cargo test -p mdm-tools live_download -- --ignored --nocapture`. Downloads the smallest
/// audio and prints the log (a swapped server shows there).
#[test]
#[ignore]
fn live_download() {
    let exe = PathBuf::from(std::env::var("MDM_LIVE_YTDLP").expect("MDM_LIVE_YTDLP"));
    let page = std::env::var("MDM_LIVE_PAGE").expect("MDM_LIVE_PAGE");
    let dir = tempfile::tempdir().unwrap();
    let format = std::env::var("MDM_LIVE_FORMAT").unwrap_or_else(|_| "worstaudio".into());
    let ffmpeg = std::env::var("MDM_LIVE_FFMPEG").ok().map(PathBuf::from);
    // DDM's engine downloads the streams (#769), unless MDM_LIVE_YTDLP_ALONE is set.
    let rt = tokio::runtime::Runtime::new().unwrap();
    let engine =
        std::env::var_os("MDM_LIVE_YTDLP_ALONE")
            .is_none()
            .then(|| crate::streams::Engine {
                handle: rt.handle().clone(),
                opts: mdm_engine::Options::default(),
            });
    let job = VideoJob::start(
        &exe,
        &page,
        &format,
        dir.path(),
        "a",
        None,
        ffmpeg.as_deref(),
        None,
        &Default::default(),
        &Default::default(),
        engine,
    )
    .unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(180);
    // When the bytes started and stopped coming: the transfer's own speed.
    let (mut first, mut last, mut most) = (None, None, 0u64);
    let p = loop {
        let p = job.progress();
        if p.downloaded > most {
            most = p.downloaded;
            first.get_or_insert_with(std::time::Instant::now);
            last = Some(std::time::Instant::now());
        }
        if p.state != State::Running || std::time::Instant::now() > end {
            break p;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    for (_, e) in &p.events {
        println!("event: {e}");
    }
    println!("state: {:?}, {} bytes", p.state, p.downloaded);
    if let (Some(a), Some(b)) = (first, last) {
        let secs = (b - a).as_secs_f64().max(0.001);
        println!(
            "transfer: {most} bytes in {secs:.1} s, {:.2} MB/s",
            most as f64 / secs / 1e6
        );
    }
    assert!(
        matches!(p.state, State::Done(ref f) if f.exists()),
        "{:?}",
        p.state
    );
}

/// Live (#61): `MDM_LIVE_YTDLP=<yt-dlp.exe> MDM_LIVE_SLOW=<a slow file's address>
/// cargo test -p mdm-tools live_stop -- --ignored --nocapture` (the lab server:
/// `/gen/20M/clip.mp4?rate=50K`). Stopping a video download ends every yt-dlp process it
/// started (Windows: the launcher and its child), and the part file stops growing.
#[test]
#[ignore]
fn live_stop_ends_every_process() {
    let exe = PathBuf::from(std::env::var("MDM_LIVE_YTDLP").expect("MDM_LIVE_YTDLP"));
    let url = std::env::var("MDM_LIVE_SLOW").expect("MDM_LIVE_SLOW");
    let dir = tempfile::tempdir().unwrap();
    let job = VideoJob::start(
        &exe,
        &url,
        "b",
        dir.path(),
        "clip",
        None,
        None,
        None,
        &Default::default(),
        &Default::default(),
        None,
    )
    .unwrap();
    let size = || {
        std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.metadata().map_or(0, |m| m.len()))
            .sum::<u64>()
    };
    std::thread::sleep(std::time::Duration::from_secs(8));
    println!("before stop: {} bytes, {:?}", size(), job.progress().state);
    job.stop();
    std::thread::sleep(std::time::Duration::from_secs(3));
    let stopped = size();
    std::thread::sleep(std::time::Duration::from_secs(4));
    println!("after stop: {stopped} then {} bytes", size());
    assert_eq!(size(), stopped, "nothing downloads after Stop");
    // Started again: it continues the same part file (nothing else holds it now).
    let again = VideoJob::start(
        &exe,
        &url,
        "b",
        dir.path(),
        "clip",
        None,
        None,
        None,
        &Default::default(),
        &Default::default(),
        None,
    )
    .unwrap();
    std::thread::sleep(std::time::Duration::from_secs(8));
    // yt-dlp's own count (a file open in another process shows a stale size on Windows).
    let p = again.progress();
    println!("resumed: yt-dlp at {} bytes, {:?}", p.downloaded, p.state);
    assert!(p.downloaded > stopped, "it went on from where it stopped");
    assert!(
        !matches!(p.state, State::Failed(_)),
        "resumed without an error: {:?}",
        p.state
    );
    again.stop();
}
