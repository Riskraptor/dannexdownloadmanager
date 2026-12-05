//! A video's start on a real site, every quality the menu offers (ignored: it reaches the site):
//!
//! `MDM_YTDLP=<yt-dlp> MDM_VIDEO_URLS="<page> <page>" cargo test -p mdm-tools --test real_video
//! -- --ignored --nocapture` (`MDM_YTDLP_ARGS`: more arguments for its look-up, a JavaScript
//! runtime; `MDM_VIDEO_SECS`: how long each quality downloads, 20 s by default;
//! `MDM_VIDEO_PAGES`: a folder where each look-up is kept and taken again by the next run).
//!
//! The page is looked up once, as the quality menu does; each quality is then picked with that
//! look-up at hand (`Preloaded`), downloaded by DDM's engine for a while, and stopped. Said for
//! each: the time from the pick to the first byte, the bytes in, and anything its log said of a
//! server.

use std::path::Path;
use std::time::{Duration, Instant};

use mdm_tools::video::{InfoSlot, Preloaded, State, Subs, VideoJob};

#[test]
#[ignore]
fn every_quality_starts() {
    let exe = std::env::var("MDM_YTDLP").expect("MDM_YTDLP: a yt-dlp");
    let urls = std::env::var("MDM_VIDEO_URLS").expect("MDM_VIDEO_URLS: pages");
    let extra: Vec<String> = std::env::var("MDM_YTDLP_ARGS")
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let secs: u64 = std::env::var("MDM_VIDEO_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    // DDM's log as it goes (its "start time:" lines), beside the results.
    let _ = tracing_subscriber::fmt()
        .with_env_filter("mdm_tools=info")
        .with_writer(std::io::stderr)
        .with_timer(tracing_subscriber::fmt::time::uptime())
        .try_init();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let engine = mdm_tools::streams::Engine {
        handle: rt.handle().clone(),
        opts: mdm_engine::Options {
            max_connections: 8,
            ..Default::default()
        },
    };
    // DDM chooses a merge only where ffmpeg would join it; none is run here (the downloads stop
    // before their end), so a name stands for it.
    let ffmpeg = std::env::temp_dir()
        .join("ddm-no-ffmpeg")
        .join("ffmpeg.exe");
    let mut failed = Vec::new();
    // Where each page's look-up is kept for a later run (`MDM_VIDEO_PAGES`, a folder outside the
    // project: its links are signed): runs compared see the same page, the site asked once.
    let pages = std::env::var_os("MDM_VIDEO_PAGES").map(std::path::PathBuf::from);
    for url in urls.split_whitespace() {
        let t = Instant::now();
        let kept = pages.as_ref().map(|d| {
            let name: String = url
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            d.join(format!("{name}.json"))
        });
        let stdout = match kept.as_ref().and_then(|k| std::fs::read(k).ok()) {
            Some(json) => json,
            None => {
                let mut cmd = std::process::Command::new(&exe);
                cmd.args(["--ignore-config", "-J", "--no-playlist", "--no-warnings"])
                    .args(&extra)
                    .arg(url);
                let out = cmd.output().expect("the helper ran");
                assert!(
                    out.status.success(),
                    "{}",
                    String::from_utf8_lossy(&out.stderr)
                );
                if let Some(k) = &kept {
                    std::fs::write(k, &out.stdout).expect("the page kept");
                }
                out.stdout
            }
        };
        let looked = t.elapsed();
        let video = mdm_tools::resolve::parse(&stdout).expect("a video");
        let choices = mdm_tools::resolve::choices(&video, true);
        println!(
            "{url}: looked up in {} ms, {} qualities",
            looked.as_millis(),
            choices.len()
        );
        for c in choices
            .iter()
            .filter(|c| c.key().is_some_and(|k| k.starts_with('v') || k == "audio"))
        {
            let dir = tempfile::tempdir().unwrap();
            let slot = InfoSlot::new(Instant::now());
            slot.fill(stdout.clone(), false);
            let menu = Preloaded {
                slot,
                selector: c.selector.clone(),
                label: c.label.clone(),
                merge: true,
            };
            let asked = Instant::now();
            let asked_at = std::time::SystemTime::now();
            let job = VideoJob::start_with(
                Path::new(&exe),
                url,
                &c.selector,
                dir.path(),
                "Talk",
                None,
                Some(&ffmpeg),
                c.size,
                &Default::default(),
                &Subs::default(),
                Some(menu),
                Some(engine.clone()),
                &Default::default(),
            )
            .expect("started");
            let (mut first, mut most) = (None, 0);
            let end = asked + Duration::from_secs(secs);
            let p = loop {
                let p = job.progress();
                if p.downloaded > 0 && first.is_none() {
                    first = Some(asked.elapsed());
                }
                if let Some(e) = &p.engine {
                    most = most.max(e.connections.len());
                }
                if p.state != State::Running || p.finishing || Instant::now() > end {
                    break p;
                }
                std::thread::sleep(Duration::from_millis(5));
            };
            job.stop();
            let ok = first.is_some() && !matches!(p.state, State::Failed(_));
            // Everything its log said when it was slow or failed, each with its time; else what
            // it said of a server.
            let slow = !ok || first.is_some_and(|f| f > Duration::from_secs(2));
            let servers: Vec<String> = p
                .events
                .iter()
                .filter(|(_, t)| {
                    slow || t.contains("server") || t.contains("came") || t.contains("retrying")
                })
                .map(|(at, t)| {
                    let ms = at.duration_since(asked_at).unwrap_or_default().as_millis();
                    format!("{ms:>6} ms {t}")
                })
                .collect();
            println!(
                "  {:>10} {:<70} first byte {:>6} ms, {:>5} MB in, {} connections{}{}",
                c.key().unwrap_or_default(),
                c.selector,
                first.map_or("-".into(), |f| f.as_millis().to_string()),
                p.downloaded >> 20,
                most,
                match &p.state {
                    State::Failed(e) => format!(", FAILED: {e}"),
                    _ => String::new(),
                },
                if servers.is_empty() {
                    String::new()
                } else {
                    format!("\n             {}", servers.join("\n             "))
                }
            );
            if !ok {
                failed.push(format!("{url} {}", c.selector));
            }
            let stopped = Instant::now() + Duration::from_secs(10);
            while job.progress().state == State::Running && Instant::now() < stopped {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
