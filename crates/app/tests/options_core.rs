//! The download options doing what they say, in the real app without a window (`--headless`,
//! every system) on a data folder of its own, against the lab server: the Speed Limiter for each
//! file and the limit for all downloads, the connections (the default and a server's exception),
//! the User-Agent, the server's date on the file, where unfinished files wait (DDM's own
//! temporary folder by default), a server that can't resume (said as it starts again), and a
//! download the network failed going on by itself once it is back.
//!
//! They run the real app, so they run on request:
//! `cargo test -p mdm-app --test options_core -- --ignored --test-threads=1`.

use std::net::SocketAddr;
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_labserver::{Config, Faults, LabServer, LogEntry};

const APP: &str = env!("CARGO_BIN_EXE_dannexdownloadmanager");

/// The app's process, ended with the test whatever happens.
struct Process(Child);

impl Deref for Process {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.0
    }
}

impl DerefMut for Process {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The app's log so far (every file of `logs/`).
fn log(data: &Path) -> String {
    let mut all = String::new();
    if let Ok(dir) = std::fs::read_dir(data.join("logs")) {
        for f in dir.flatten() {
            all += &std::fs::read_to_string(f.path()).unwrap_or_default();
        }
    }
    all
}

/// Wait until `done`, failing if the app quits first or `wait` passes.
fn wait_until(app: &mut Child, data: &Path, what: &str, wait: Duration, done: impl Fn() -> bool) {
    let until = Instant::now() + wait;
    while !done() {
        let text = log(data);
        assert!(!text.contains("panicked"), "the app panicked:\n{text}");
        if let Some(status) = app.try_wait().unwrap() {
            panic!("the app closed ({status}) before {what}:\n{text}");
        }
        assert!(Instant::now() < until, "no {what} after {wait:?}:\n{text}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// No update check, no first-start questions, English, the automation API on; `more` on top.
fn settings(more: serde_json::Value) -> serde_json::Value {
    let mut s = serde_json::json!({
        "language": "en", "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "clipboard_autostart": false, "automation_api": true,
        "show_complete": false, "torrent_dht": false, "torrent_lsd": false,
        "torrent_upnp": false, "torrent_incoming": false,
    });
    if let (Some(s), Some(more)) = (s.as_object_mut(), more.as_object()) {
        s.extend(more.clone());
    }
    s
}

/// A download of `url` named `name` into `files`, waiting to be started.
fn item(id: u64, url: &str, name: &str, files: &Path) -> serde_json::Value {
    serde_json::json!({
        "id": id, "url": url, "file_name": name, "dest": files.join(name), "size": null,
        "downloaded": 0, "status": "Queued", "category": "General", "description": "",
        "resumable": null, "added": "Dec 02 10:00:00 2026", "log": [],
    })
}

/// The app without a window on a data folder of its own holding `items` and `more` settings.
fn start(dir: &Path, items: &[serde_json::Value], more: serde_json::Value) -> (Process, PathBuf) {
    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let list = serde_json::json!({
        "version": 2, "next_id": items.len() + 1, "items": items, "settings": settings(more),
    });
    std::fs::write(data.join("downloads.json"), list.to_string()).unwrap();
    let mut app = Process(
        Command::new(APP)
            .args(["--headless", "--data"])
            .arg(&data)
            .arg("--downloads")
            .arg(dir.join("files"))
            .env("MDM_REMOTE", "off")
            .spawn()
            .unwrap(),
    );
    wait_until(
        &mut app,
        &data,
        "the app answering",
        Duration::from_secs(30),
        || cli(&data, &["status"]).status.success(),
    );
    (app, data)
}

/// The automation API's answer to `args`.
fn cli(data: &Path, args: &[&str]) -> Output {
    Command::new(APP)
        .arg(mdm_cli::FLAG)
        .args(args)
        .env("MDM_DATA_DIR", data)
        .output()
        .unwrap()
}

/// Download `id` as the automation API gives it.
fn download(data: &Path, id: u64) -> serde_json::Value {
    let out = cli(data, &["--json", "status"]);
    let all: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
    all["downloads"]
        .as_array()
        .and_then(|d| d.iter().find(|d| d["id"] == id).cloned())
        .unwrap_or_default()
}

/// Ask the app running on `data` to quit, and wait for it.
fn quit(app: &mut Child, data: &Path) {
    let _ = Command::new(APP)
        .arg("/exit")
        .env("MDM_DATA_DIR", data)
        .env("MDM_OFFSCREEN", "1")
        .status();
    let until = Instant::now() + Duration::from_secs(15);
    while app.try_wait().unwrap().is_none() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Download `id`'s event log as the app last saved it.
fn saved_log(data: &Path, id: u64) -> Vec<String> {
    std::fs::read_to_string(data.join("downloads.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| {
            v["items"]
                .as_array()?
                .iter()
                .find(|i| i["id"] == id)?
                .get("log")?
                .as_array()
                .map(|l| {
                    l.iter()
                        .filter_map(|e| e[1].as_str().map(str::to_owned))
                        .collect()
                })
        })
        .unwrap_or_default()
}

/// The most requests for `path` the lab server served at once.
fn most_at_once(log: &[LogEntry], path: &str) -> usize {
    let mut edges: Vec<(u64, i32)> = log
        .iter()
        .filter(|e| e.path.contains(path) && matches!(e.status, 200 | 206))
        .flat_map(|e| [(e.t_start_ms, 1), (e.t_end_ms, -1)])
        .collect();
    edges.sort();
    edges
        .iter()
        .scan(0, |n, (_, d)| {
            *n += d;
            Some(*n)
        })
        .max()
        .unwrap_or(0) as usize
}

/// Run `body` off the test's runtime (it waits on the app), its panic the test's.
async fn blocking(body: impl FnOnce() + Send + 'static) {
    if let Err(e) = tokio::task::spawn_blocking(body).await {
        std::panic::resume_unwind(e.into_panic());
    }
}

/// Speed Limiter (on, 256 KB/s for each file) holds a download from a fast server to its speed;
/// the limit for all downloads together (300 KB/s) holds two downloads to it between them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real app (without a window); run with --ignored"]
async fn the_speed_limits_hold() {
    let s = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    let url = |n: &str, seed: u64| s.url(&format!("/gen/64M/{n}?seed={seed}"));
    let items = [
        item(1, &url("one.bin", 1), "one.bin", &files),
        item(2, &url("two.bin", 2), "two.bin", &files),
        item(3, &url("three.bin", 3), "three.bin", &files),
    ];
    let root = dir.path().to_owned();
    blocking(move || {
        let (mut app, data) = start(
            &root,
            &items,
            serde_json::json!({ "speed_limit_on": true, "speed_limit_kb": 256 }),
        );
        // What `ids` got together over `secs`, once each has started.
        let rate = |app: &mut Child, data: &Path, ids: &[u64], secs: u64| {
            for &id in ids {
                wait_until(app, data, "bytes", Duration::from_secs(20), || {
                    download(data, id)["downloaded"].as_u64().unwrap_or(0) > 64 << 10
                });
            }
            let sum = || {
                ids.iter()
                    .map(|&id| download(data, id)["downloaded"].as_u64().unwrap_or(0))
                    .sum::<u64>()
            };
            let (before, t) = (sum(), Instant::now());
            std::thread::sleep(Duration::from_secs(secs));
            (sum() - before) as f64 / t.elapsed().as_secs_f64()
        };
        assert!(cli(&data, &["start", "1"]).status.success());
        let one = rate(&mut app, &data, &[1], 4);
        assert!(
            (100.0 * 1024.0..=256.0 * 1024.0 * 1.3).contains(&one),
            "one file under the Speed Limiter: {one:.0} B/s"
        );
        assert!(cli(&data, &["pause", "1"]).status.success());
        quit(&mut app, &data);

        // The limit for all downloads together, the Speed Limiter off.
        let (mut app, data) = start(
            &root.join("all"),
            &items[1..],
            serde_json::json!({ "global_limit_on": true, "global_limit_kb": 300 }),
        );
        assert!(cli(&data, &["start", "2", "3"]).status.success());
        let both = rate(&mut app, &data, &[2, 3], 4);
        assert!(
            (100.0 * 1024.0..=300.0 * 1024.0 * 1.3).contains(&both),
            "two files under the limit for all downloads: {both:.0} B/s"
        );
        quit(&mut app, &data);
    })
    .await;
}

/// Connection → "Default max. conn. number" (3): no more than three connections to the server at
/// once; and a server's exception (1 for this server) holds it to one.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real app (without a window); run with --ignored"]
async fn the_connections_follow_the_settings() {
    let s = Arc::new(
        LabServer::start(Config {
            faults: Faults::parse("rate=512K").unwrap(),
            ..Config::default()
        })
        .await
        .unwrap(),
    );
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    let items = [item(
        1,
        &s.url("/gen/6M/three.bin?seed=4"),
        "three.bin",
        &files,
    )];
    let one = [item(
        1,
        &s.url("/gen/3M/single.bin?seed=5"),
        "single.bin",
        &files,
    )];
    let root = dir.path().to_owned();
    let server = s.clone();
    blocking(move || {
        let (mut app, data) = start(&root, &items, serde_json::json!({ "max_connections": 3 }));
        assert!(cli(&data, &["start", "1"]).status.success());
        wait_until(
            &mut app,
            &data,
            "the download",
            Duration::from_secs(60),
            || download(&data, 1)["status"] == "Complete",
        );
        let at_once = most_at_once(&server.log(), "three.bin");
        assert!((2..=3).contains(&at_once), "{at_once} at once");
        quit(&mut app, &data);

        let (mut app, data) = start(
            &root.join("exception"),
            &one,
            serde_json::json!({ "conn_exceptions": [["127.0.0.1", 1]] }),
        );
        assert!(cli(&data, &["start", "1"]).status.success());
        wait_until(
            &mut app,
            &data,
            "the download",
            Duration::from_secs(60),
            || download(&data, 1)["status"] == "Complete",
        );
        assert_eq!(most_at_once(&server.log(), "single.bin"), 1);
        quit(&mut app, &data);
    })
    .await;
}

/// Downloads → "User-Agent for manually added downloads" is what the server is told; Save to →
/// "Give files the server's date" dates the file as the server does (the lab's 1,790,000,000 s).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real app (without a window); run with --ignored"]
async fn the_user_agent_and_the_servers_date() {
    let s = Arc::new(LabServer::start(Config::default()).await.unwrap());
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    let items = [item(
        1,
        &s.url("/gen/1M/dated.bin?seed=6"),
        "dated.bin",
        &files,
    )];
    let root = dir.path().to_owned();
    let server = s.clone();
    blocking(move || {
        let (mut app, data) = start(
            &root,
            &items,
            serde_json::json!({ "user_agent": "DDM-Test-Agent/7", "set_creation_date": true }),
        );
        assert!(cli(&data, &["start", "1"]).status.success());
        wait_until(
            &mut app,
            &data,
            "the download",
            Duration::from_secs(60),
            || download(&data, 1)["status"] == "Complete",
        );
        let log = server.log();
        assert!(
            log.iter()
                .filter(|e| e.path.contains("dated.bin"))
                .all(|e| e.user_agent.as_deref() == Some("DDM-Test-Agent/7")),
            "{:?}",
            log.iter().map(|e| &e.user_agent).collect::<Vec<_>>()
        );
        let modified = std::fs::metadata(root.join("files").join("dated.bin"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(
            modified,
            std::time::UNIX_EPOCH + Duration::from_secs(1_790_000_000)
        );
        quit(&mut app, &data);
    })
    .await;
}

/// Save to → Temporary directory left empty (the default): an unfinished download's part file and
/// resume state wait in DDM's own temporary folder (the data folder's `temp`), its folder shows
/// nothing until the file is whole, then only the file, and DDM's folder is empty again.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real app (without a window); run with --ignored"]
async fn unfinished_files_wait_in_ddms_own_folder() {
    let s = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    std::fs::create_dir_all(&files).unwrap();
    let items = [item(
        1,
        &s.url("/gen/4M/waits.bin?seed=7&rate=256K"),
        "waits.bin",
        &files,
    )];
    let root = dir.path().to_owned();
    blocking(move || {
        let (mut app, data) = start(&root, &items, serde_json::json!({}));
        let temp = data.join("temp");
        let names = |d: &Path| -> Vec<String> {
            std::fs::read_dir(d)
                .map(|rd| {
                    rd.flatten()
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default()
        };
        assert!(cli(&data, &["start", "1"]).status.success());
        wait_until(
            &mut app,
            &data,
            "the part file in DDM's folder",
            Duration::from_secs(20),
            || {
                let n = names(&temp);
                n.iter().any(|f| f.ends_with(".ddm.part"))
                    && n.iter().any(|f| f.ends_with(".ddm.json"))
            },
        );
        assert!(names(&files).is_empty(), "{:?}", names(&files));
        wait_until(
            &mut app,
            &data,
            "the download",
            Duration::from_secs(60),
            || download(&data, 1)["status"] == "Complete",
        );
        assert_eq!(names(&files), ["waits.bin"]);
        assert_eq!(
            std::fs::metadata(files.join("waits.bin")).unwrap().len(),
            4 << 20
        );
        assert!(names(&temp).is_empty(), "{:?}", names(&temp));
        quit(&mut app, &data);
    })
    .await;
}

/// A server that sends no parts of the file: paused, the download can't go on, and started again
/// it says so ("starting again from the beginning") rather than "Resumed"; it shows "Can resume:
/// No" (the status's resumable) and ends whole.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real app (without a window); run with --ignored"]
async fn a_server_that_cant_resume_says_so_as_it_starts_again() {
    let s = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    let items = [item(
        1,
        &s.url("/gen/3M/whole.bin?seed=8&no_range=1&rate=512K"),
        "whole.bin",
        &files,
    )];
    let root = dir.path().to_owned();
    blocking(move || {
        let (mut app, data) = start(&root, &items, serde_json::json!({}));
        assert!(cli(&data, &["start", "1"]).status.success());
        wait_until(
            &mut app,
            &data,
            "some bytes",
            Duration::from_secs(20),
            || download(&data, 1)["downloaded"].as_u64().unwrap_or(0) > 256 << 10,
        );
        assert!(cli(&data, &["pause", "1"]).status.success());
        wait_until(
            &mut app,
            &data,
            "the pause",
            Duration::from_secs(20),
            || download(&data, 1)["status"] != "Downloading",
        );
        assert!(cli(&data, &["start", "1"]).status.success());
        wait_until(
            &mut app,
            &data,
            "the download",
            Duration::from_secs(60),
            || download(&data, 1)["status"] == "Complete",
        );
        wait_until(
            &mut app,
            &data,
            "the list saved",
            Duration::from_secs(20),
            || {
                saved_log(&data, 1)
                    .iter()
                    .any(|l| l.contains("starting again from the beginning"))
            },
        );
        let said = saved_log(&data, 1);
        assert_eq!(
            said.iter()
                .filter(|l| l.contains("starting again from the beginning"))
                .count(),
            1,
            "{said:?}"
        );
        assert!(!said.iter().any(|l| l == "Resumed"), "{said:?}");
        assert_eq!(
            std::fs::metadata(root.join("files").join("whole.bin"))
                .unwrap()
                .len(),
            3 << 20
        );
        quit(&mut app, &data);
    })
    .await;
}

/// A network cable between the app and the lab server: a proxy on a port of its own that can be
/// pulled out (its connections broken, new ones refused) and put back on the same port.
struct Cable {
    addr: SocketAddr,
    to: SocketAddr,
    tasks: Arc<Mutex<Vec<tokio::task::JoinHandle<()>>>>,
    rt: tokio::runtime::Handle,
}

impl Cable {
    async fn new(to: SocketAddr) -> Cable {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let cable = Cable {
            addr: listener.local_addr().unwrap(),
            to,
            tasks: Default::default(),
            rt: tokio::runtime::Handle::current(),
        };
        cable.serve(listener);
        cable
    }

    fn serve(&self, listener: tokio::net::TcpListener) {
        let (to, tasks) = (self.to, self.tasks.clone());
        let accept = self.rt.spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                let pipe = tokio::spawn(async move {
                    if let Ok(mut server) = tokio::net::TcpStream::connect(to).await {
                        let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
                    }
                });
                tasks.lock().unwrap().push(pipe);
            }
        });
        self.tasks.lock().unwrap().push(accept);
    }

    fn pull(&self) {
        for t in self.tasks.lock().unwrap().drain(..) {
            t.abort();
        }
    }

    fn plug(&self) {
        let until = Instant::now() + Duration::from_secs(5);
        let listener = loop {
            match std::net::TcpListener::bind(self.addr) {
                Ok(l) => break l,
                Err(e) if Instant::now() < until => {
                    let _ = e;
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => panic!("the cable's port can't be taken again: {e}"),
            }
        };
        listener.set_nonblocking(true).unwrap();
        let _rt = self.rt.enter();
        self.serve(tokio::net::TcpListener::from_std(listener).unwrap());
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{}", self.addr, path)
    }
}

/// The network goes for longer than the connections' retries: the download fails as one the
/// network failed, says it tries again by itself, and once the network is back it goes on and
/// ends whole, nobody pressing Resume.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real app (without a window) for about a minute; run with --ignored"]
async fn a_download_the_network_failed_goes_on_by_itself() {
    let s = LabServer::start(Config::default()).await.unwrap();
    let cable = Arc::new(Cable::new(s.addr()).await);
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    let items = [item(
        1,
        &cable.url("/gen/6M/outage.bin?seed=9&rate=256K"),
        "outage.bin",
        &files,
    )];
    let root = dir.path().to_owned();
    let c = cable.clone();
    blocking(move || {
        let (mut app, data) = start(&root, &items, serde_json::json!({}));
        assert!(cli(&data, &["start", "1"]).status.success());
        wait_until(
            &mut app,
            &data,
            "some bytes",
            Duration::from_secs(20),
            || download(&data, 1)["downloaded"].as_u64().unwrap_or(0) > 1 << 20,
        );
        c.pull();
        wait_until(
            &mut app,
            &data,
            "the failure",
            Duration::from_secs(90),
            || download(&data, 1)["status"] == "Error",
        );
        wait_until(&mut app, &data, "the note", Duration::from_secs(20), || {
            saved_log(&data, 1)
                .iter()
                .any(|l| l.starts_with("The network failed; trying again in"))
        });
        c.plug();
        wait_until(
            &mut app,
            &data,
            "the download",
            Duration::from_secs(120),
            || download(&data, 1)["status"] == "Complete",
        );
        assert_eq!(
            std::fs::metadata(root.join("files").join("outage.bin"))
                .unwrap()
                .len(),
            6 << 20
        );
        quit(&mut app, &data);
    })
    .await;
}
