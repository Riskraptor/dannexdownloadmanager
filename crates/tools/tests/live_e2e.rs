//! A live broadcast recorded with the real helpers (`MDM_TEST_YTDLP` and `MDM_TEST_FFMPEG`; the
//! tests say so and pass without them) from the lab server's own, whose list of pieces hangs, is
//! cut off or is refused: one such answer doesn't end the recording, several in a row leave a
//! gap DDM records on after, and a broadcast that never comes back leaves what came of it.
//! A broadcast named by whoever runs these (`MDM_TEST_LIVE_URL`) is a last look, not a test.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use mdm_labserver::LabServer;
use mdm_tools::convert::probe;
use mdm_tools::video::{LiveFrom, Progress, State, Subs, Take, VideoJob};

struct Helpers {
    ytdlp: PathBuf,
    ffmpeg: PathBuf,
}

fn helpers() -> Option<Helpers> {
    let of = |var: &str| {
        std::env::var_os(var)
            .map(PathBuf::from)
            .filter(|p| p.is_file())
    };
    let found = of("MDM_TEST_YTDLP").zip(of("MDM_TEST_FFMPEG"));
    if found.is_none() {
        eprintln!("no helpers (MDM_TEST_YTDLP, MDM_TEST_FFMPEG): not tried here");
    }
    found.map(|(ytdlp, ffmpeg)| Helpers { ytdlp, ffmpeg })
}

fn log_of(p: &Progress) -> Vec<String> {
    p.events.iter().map(|(_, l)| l.clone()).collect()
}

/// The lab's broadcast with the trouble `query` recorded until `until` says so, then stopped (or
/// until it ends by itself): how it ended, its file's length, and the gaps in it.
fn recorded(
    query: &str,
    selector: &str,
    until: impl Fn(&VideoJob, Duration) -> bool,
) -> Option<(Progress, f64, u32)> {
    let h = helpers()?;
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Default::default())).unwrap();
    let name: String = query.chars().filter(char::is_ascii_alphanumeric).collect();
    let url = lab.url(&format!("/on-air/{name}/live.m3u8?{query}"));
    Some(record(&h, &rt, &url, query, selector, until))
}

/// The broadcast at `url` recorded as `recorded` says.
fn record(
    h: &Helpers,
    rt: &tokio::runtime::Runtime,
    url: &str,
    query: &str,
    selector: &str,
    until: impl Fn(&VideoJob, Duration) -> bool,
) -> (Progress, f64, u32) {
    let out = tempfile::tempdir().unwrap();
    let job = VideoJob::start_with(
        &h.ytdlp,
        url,
        selector,
        out.path(),
        "Broadcast",
        None,
        Some(&h.ffmpeg),
        None,
        &Default::default(),
        &Subs::default(),
        None,
        Some(mdm_tools::streams::Engine {
            handle: rt.handle().clone(),
            opts: Default::default(),
        }),
        &Take {
            live: Some(LiveFrom::Now),
            ..Default::default()
        },
    )
    .expect("started");
    let began = Instant::now();
    while job.progress().state == State::Running && !until(&job, began.elapsed()) {
        assert!(
            began.elapsed() < Duration::from_secs(170),
            "{query}: {:?}",
            job.progress()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let gaps = job.on_air().gaps;
    if job.progress().state == State::Running {
        job.stop();
    }
    let end = Instant::now() + Duration::from_secs(60);
    while job.progress().state == State::Running && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
    }
    let p = job.progress();
    let long = match &p.state {
        State::Done(file) => probe(&h.ffmpeg, file).unwrap().duration.unwrap_or(0.0),
        _ => 0.0,
    };
    println!(
        "{query}: {:?}, {long:.1} s, {gaps} gaps, {:?}",
        p.state,
        log_of(&p)
    );
    (p, long, gaps)
}

/// Once the list isn't given (the look-up and the start ask for it five times): asked for again
/// by the recording itself, which goes on as if nothing had been.
#[test]
fn one_request_without_an_answer_is_no_gap() {
    for how in ["hang", "drop"] {
        let query = format!("at=7&times=1&how={how}");
        let long = Duration::from_secs(45);
        let Some((p, secs, gaps)) = recorded(&query, "b", |_, ran| ran > long) else {
            return;
        };
        assert!(matches!(p.state, State::Done(_)), "{how}: {p:?}");
        assert_eq!(gaps, 0, "{how}: {:?}", log_of(&p));
        assert!(secs > 30.0, "{how}: {secs} s");
    }
}

/// Twice in a row, and the recording ends "well" while the broadcast is on the air: DDM records
/// on by itself, and one file holds both parts, or their sound as chosen.
#[test]
fn a_recording_that_broke_off_goes_on() {
    for (how, selector, ext) in [("503", "b", "mp4"), ("drop", "flac:", "flac")] {
        let query = format!("at=7&times=2&how={how}");
        let on = |job: &VideoJob, ran: Duration| {
            job.on_air().gaps > 0 && !job.on_air().waiting && ran > Duration::from_secs(45)
        };
        let Some((p, secs, gaps)) = recorded(&query, selector, on) else {
            return;
        };
        let State::Done(file) = &p.state else {
            panic!("{how}: {p:?}")
        };
        assert_eq!(file.extension().and_then(|e| e.to_str()), Some(ext));
        assert_eq!(gaps, 1, "{how}: {:?}", log_of(&p));
        assert!(secs > 30.0, "{how}: {secs} s");
        let said = |what: &str| log_of(&p).iter().any(|l| l.contains(what));
        assert!(said("Recording again after") && said("joined into one file"));
    }
}

/// The broadcast ends: its list is closed, and so is the recording, with no one pressing Stop.
#[test]
fn a_broadcast_that_is_over_ends_its_recording() {
    let Some((p, secs, gaps)) = recorded("end=20", "b", |_, _| false) else {
        return;
    };
    assert!(matches!(p.state, State::Done(_)), "{p:?}");
    assert_eq!(gaps, 0);
    assert!(secs > 15.0 && secs < 45.0, "recorded once: {secs} s");
    assert!(log_of(&p).iter().any(|l| l == "The broadcast is over"));
}

/// It never comes back: the recording ends with what came, and says why (the patience is short
/// here: `MDM_PIECES_PATIENCE_S`, set by whoever runs this; 30 minutes else, so not waited for).
#[test]
fn a_broadcast_that_never_comes_back_leaves_what_came() {
    if std::env::var_os("MDM_PIECES_PATIENCE_S").is_none() {
        eprintln!("no MDM_PIECES_PATIENCE_S: not tried here");
        return;
    }
    let Some((p, secs, _)) = recorded("at=7&times=0&how=503", "b", |_, _| false) else {
        return;
    };
    assert!(matches!(p.state, State::Done(_)), "{p:?}");
    assert!(secs > 8.0, "{secs} s");
    assert!(log_of(&p).iter().any(|l| l.contains("ended early")));
}

/// A real broadcast, when whoever runs this names one (`MDM_TEST_LIVE_URL`): a minute of its
/// picture, then of its sound, each kept as asked when stopped. What the broadcaster's servers do
/// decides as much as DDM, so this is a look at it, never run without the name.
#[test]
fn a_named_broadcast_for_a_minute() {
    let Ok(url) = std::env::var("MDM_TEST_LIVE_URL") else {
        eprintln!("no MDM_TEST_LIVE_URL: not tried here");
        return;
    };
    let Some(h) = helpers() else {
        return;
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    let minute = |_: &VideoJob, ran: Duration| ran > Duration::from_secs(60);
    for (selector, ext) in [
        ("bv*[height=270]+ba/b[height=270]", "mp4"),
        ("flac:", "flac"),
    ] {
        let (p, secs, _) = record(&h, &rt, &url, selector, selector, minute);
        let State::Done(file) = &p.state else {
            panic!("{selector}: {p:?}")
        };
        assert_eq!(file.extension().and_then(|e| e.to_str()), Some(ext));
        assert!(secs > 30.0, "{selector}: {secs} s");
    }
}
