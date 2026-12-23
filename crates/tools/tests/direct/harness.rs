//! What the tests of streams downloaded with no yt-dlp share: the engine, the browser's context,
//! a download started and waited for, and what the lab saw.

pub use std::net::SocketAddr;
pub use std::path::{Path, PathBuf};
pub use std::sync::{Arc, Mutex};
pub use std::time::{Duration, Instant};

pub use mdm_labserver::{Config, LabServer, LogEntry};
pub use mdm_tools::direct::{Asked, Read};
pub use mdm_tools::video::{DirectStart, Failure, Progress, State, VideoJob};
pub use tokio::io::copy_bidirectional;
pub use tokio::net::{TcpListener, TcpStream};
pub use tokio::task::JoinHandle;

pub fn engine(rt: &tokio::runtime::Runtime, connections: u32) -> mdm_tools::streams::Engine {
    mdm_tools::streams::Engine {
        handle: rt.handle().clone(),
        opts: mdm_engine::Options {
            max_connections: connections,
            retry_delay: Duration::from_millis(100),
            ..Default::default()
        },
    }
}

pub fn ffmpeg() -> Option<PathBuf> {
    std::env::var_os("MDM_TEST_FFMPEG")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
}

/// The browser's context for the lab's page `page`.
pub fn asked(page: &str) -> Asked {
    Asked {
        referer: Some(page.to_owned()),
        user_agent: Some("LabBrowser/1.0".into()),
        cookies: Some("sid=lab".into()),
        ..Default::default()
    }
}

pub fn read(rt: &tokio::runtime::Runtime, url: &str, page: &str) -> Read {
    let u = url::Url::parse(url).unwrap();
    rt.block_on(mdm_tools::direct::read(
        &u,
        &asked(page),
        &engine(rt, 4).opts,
    ))
    .unwrap_or_else(|e| panic!("{url}: {e:?}"))
}

/// A download of `selector` from `manifest` into `dir/<stem>.<ext>`, with no yt-dlp.
#[allow(clippy::too_many_arguments)]
pub fn start(
    rt: &tokio::runtime::Runtime,
    manifest: &str,
    page: &str,
    selector: &str,
    dest: PathBuf,
    read: Option<Read>,
    saved: Option<mdm_tools::direct::Saved>,
    connections: u32,
) -> VideoJob {
    VideoJob::begin_direct(
        DirectStart {
            manifest: url::Url::parse(manifest).unwrap(),
            read,
            selector: selector.into(),
            asked: asked(page),
            saved,
            ffmpeg: ffmpeg(),
            page: None,
            engine: engine(rt, connections),
            expected: None,
            subs: Default::default(),
        },
        move || dest,
    )
}

pub fn wait(job: &VideoJob, secs: u64) -> Progress {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        let p = job.progress();
        if p.state != State::Running {
            return p;
        }
        assert!(Instant::now() < end, "still running: {:?}", log_of(&p));
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub fn log_of(p: &Progress) -> Vec<String> {
    p.events.iter().map(|(_, t)| t.clone()).collect()
}

pub fn get(rt: &tokio::runtime::Runtime, url: &str) -> Vec<u8> {
    rt.block_on(async {
        reqwest::get(url)
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap()
            .to_vec()
    })
}

/// What the lab's tube stream `id`'s pieces are, plain: piece `i` as `ext=ts` serves it.
pub fn plain_tube(rt: &tokio::runtime::Runtime, lab: &LabServer, id: &str, pieces: u32) -> Vec<u8> {
    (0..pieces)
        .flat_map(|i| {
            get(
                rt,
                &lab.url(&format!("/tube/{id}/s_{i}.ts?pieces={pieces}&ext=ts")),
            )
        })
        .collect()
}

pub fn leftovers(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".ddm") || n.contains("fddm-"))
        .collect()
}

pub fn requests(lab: &LabServer, path: &str) -> Vec<LogEntry> {
    lab.log().into_iter().filter(|e| e.path == path).collect()
}
