//! Refresh download address (crate::refresh) in the real app, against the lab server's links that
//! expire (`budget=`: 403 once they have served so many bytes) and its download page that hands
//! out a fresh signed link each time (`/fresh`):
//!
//! - DDM finds the new link on the page by itself and goes on from where the old one stopped;
//! - a page whose link its script makes: the download waits, and the browser's download of the
//!   new link (handed over as the extension hands it, cookies and referrer) takes its place:
//!   no second download, resumed with the new request;
//! - a link of the same name and another size isn't taken by itself; two downloads wait at once,
//!   each takes its own link; a wait runs out by itself, and a link afterwards is a download of
//!   its own;
//! - with a window (off the screens): a copied link (a test's file stands in for the clipboard,
//!   MDM_TEST_CLIPBOARD), Add URL's address, and the question about another size, answered
//!   through the window's accessibility tree.
//!
//! They run the real app, so they run on request:
//! `cargo test -p mdm-app --test refresh_address -- --ignored --test-threads=1`.

use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};
use std::time::{Duration, Instant};

use mdm_labserver::{Config, LabServer, LogEntry, content};

const APP: &str = env!("CARGO_BIN_EXE_dannexdownloadmanager");
const MB: u64 = 1024 * 1024;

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

/// Wait for `line` in the log.
fn wait_log(app: &mut Child, data: &Path, line: &str, wait: Duration) {
    wait_until(app, data, &format!("'{line}' in the log"), wait, || {
        log(data).contains(line)
    });
}

/// No update check, no first-start questions, English, the automation API on, the clipboard
/// monitor off (a waiting download watches it anyway), a failed download left as it is (DDM
/// looks for a new link by itself only where failed downloads are tried again); `more` on top.
fn settings(more: serde_json::Value) -> serde_json::Value {
    let mut s = serde_json::json!({
        "language": "en", "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "clipboard_autostart": false, "automation_api": true,
        "show_complete": false, "torrent_dht": false, "torrent_lsd": false,
        "torrent_upnp": false, "torrent_incoming": false, "phone_card_shown": true,
        "retry_failed": 0,
    });
    if let (Some(s), Some(more)) = (s.as_object_mut(), more.as_object()) {
        s.extend(more.clone());
    }
    s
}

/// A download of `url` named `name` into `files`, from the page `page`, waiting to be started.
fn item(id: u64, url: &str, name: &str, files: &Path, page: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id, "url": url, "file_name": name, "dest": files.join(name), "size": null,
        "downloaded": 0, "status": "Queued", "category": "General", "description": "",
        "resumable": null, "added": "Dec 02 10:00:00 2026", "log": [],
        "referer": page, "page": page,
    })
}

/// The list file of a data folder of its own, holding `items` and `more` settings.
fn data_with(dir: &Path, items: &[serde_json::Value], more: serde_json::Value) -> PathBuf {
    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let list = serde_json::json!({
        "version": 2, "next_id": items.len() + 1, "items": items, "settings": settings(more),
    });
    std::fs::write(data.join("downloads.json"), list.to_string()).unwrap();
    data
}

/// The app without a window on `data`, its downloads in `files`; `env` for the test.
fn headless(data: &Path, files: &Path, env: &[(&str, &str)]) -> Process {
    let mut cmd = Command::new(APP);
    cmd.args(["--headless", "--data"])
        .arg(data)
        .arg("--downloads")
        .arg(files)
        .env("MDM_REMOTE", "off");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut app = Process(cmd.spawn().unwrap());
    wait_until(
        &mut app,
        data,
        "the app answering",
        Duration::from_secs(30),
        || cli(data, &["status"]).status.success(),
    );
    app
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

/// Every download, as the automation API gives them.
fn downloads(data: &Path) -> Vec<serde_json::Value> {
    let out = cli(data, &["--json", "status"]);
    let all: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
    all["downloads"].as_array().cloned().unwrap_or_default()
}

fn download(data: &Path, id: u64) -> serde_json::Value {
    downloads(data)
        .into_iter()
        .find(|d| d["id"] == id)
        .unwrap_or_default()
}

/// A command to the app as the browser's native host hands one over: a line of JSON on the
/// app's channel (ipc.json), answered `ok`.
fn hand_over(data: &Path, cmd: serde_json::Value) {
    use std::io::{Read, Write};
    let ep: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data.join("ipc.json")).unwrap()).unwrap();
    let mut line = cmd;
    line["token"] = ep["token"].clone();
    let mut s =
        std::net::TcpStream::connect(("127.0.0.1", ep["port"].as_u64().unwrap() as u16)).unwrap();
    s.write_all(format!("{line}\n").as_bytes()).unwrap();
    let mut answer = String::new();
    let _ = s.read_to_string(&mut answer);
    assert_eq!(answer.trim(), "ok", "handed over: {answer}");
}

/// What the browser's extension hands over for a link clicked on `page`.
fn from_browser(url: &str, page: &str, name: &str, size: u64) -> serde_json::Value {
    serde_json::json!({
        "url": url, "referer": page, "cookies": "session=fresh", "name": name, "size": size,
        "from_browser": "Google Chrome", "browser_waits": true,
        "user_agent": "Mozilla/5.0 (DDM test) Chrome/131",
    })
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

/// The fresh link on the lab's download page `page` (in its HTML, or set by its script).
fn fresh_link(lab: &LabServer, page: &str) -> String {
    use std::io::{Read, Write};
    let u = url::Url::parse(&lab.url(page)).unwrap();
    let mut s = std::net::TcpStream::connect((u.host_str().unwrap(), u.port().unwrap())).unwrap();
    write!(
        s,
        "GET {} HTTP/1.0\r\nHost: {}\r\n\r\n",
        &u[url::Position::BeforePath..],
        u.host_str().unwrap()
    )
    .unwrap();
    let mut html = String::new();
    s.read_to_string(&mut html).unwrap();
    let at = html.find("/gen/").expect("a link on the page");
    let end = html[at..].find(['"', '<']).unwrap() + at;
    lab.url(&html[at..end].replace("&amp;", "&"))
}

/// Whether `file` holds the lab's file of `size` bytes, seed 0, whole and right.
fn whole(file: &Path, size: u64) -> bool {
    let Ok(got) = std::fs::read(file) else {
        return false;
    };
    let mut want = vec![0; size as usize];
    content::fill(0, 0, &mut want);
    got == want
}

/// The bytes the lab sent for the links whose address holds `link`.
fn sent_for(log: &[LogEntry], link: &str) -> u64 {
    log.iter()
        .filter(|e| e.path.starts_with("/gen/") && e.query.as_deref().unwrap_or("").contains(link))
        .map(|e| e.bytes_sent)
        .sum()
}

/// Start download `id` and wait for its expired link to fail it.
fn fails_on_its_expired_link(app: &mut Child, data: &Path, id: u64) {
    assert!(cli(data, &["start", &id.to_string()]).status.success());
    wait_until(
        app,
        data,
        "the expired link's failure",
        Duration::from_secs(60),
        || download(data, id)["status"] == "Error",
    );
}

/// Run `body` off the test's runtime (it waits on the app), its panic the test's.
async fn blocking(body: impl FnOnce() + Send + 'static) {
    if let Err(e) = tokio::task::spawn_blocking(body).await {
        std::panic::resume_unwind(e.into_panic());
    }
}

/// The old link expires after 1 MB of the 4 MB file, and nobody is there: DDM finds the fresh
/// link on the page by itself and goes on from where it was. One whose page has no link of the
/// file stays failed, its page not asked again.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real app (without a window); run with --ignored"]
async fn a_link_that_ran_out_is_replaced_by_itself() {
    let lab = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    let page = lab.url("/fresh?file=/gen/4M/lab.bin&budget=16M");
    let old = lab.url("/gen/4M/lab.bin?budget=1M&link=old&rate=2M");
    let other_page = lab.url("/fresh?file=/gen/2M/something-else.zip&budget=16M");
    let lost = lab.url("/gen/4M/lost.bin?budget=1M&link=lost&rate=2M");
    let data = data_with(
        dir.path(),
        &[
            item(1, &old, "lab.bin", &files, &page),
            item(2, &lost, "lost.bin", &files, &other_page),
        ],
        serde_json::json!({ "retry_failed": null }),
    );
    let lab = std::sync::Arc::new(lab);
    let l = lab.clone();
    blocking(move || {
        let mut app = headless(&data, &files, &[]);
        assert!(cli(&data, &["start", "1"]).status.success());
        wait_until(
            &mut app,
            &data,
            "the download complete",
            Duration::from_secs(90),
            || download(&data, 1)["status"] == "Complete",
        );
        assert!(
            whole(&files.join("lab.bin"), 4 * MB),
            "the file is whole and right"
        );
        let fresh = sent_for(&l.log(), "budget=16M");
        assert!(
            fresh > 0 && fresh <= 3 * MB + 256 * 1024,
            "the new link served the rest only: {fresh} bytes"
        );
        assert!(cli(&data, &["start", "2"]).status.success());
        wait_log(
            &mut app,
            &data,
            "no new link found by itself",
            Duration::from_secs(60),
        );
        std::thread::sleep(Duration::from_secs(3));
        assert_eq!(download(&data, 2)["status"], "Error");
        assert_eq!(
            log(&data).matches("no new link found by itself").count(),
            1,
            "looked for once"
        );
        quit(&mut app, &data);
    })
    .await;
}

/// The old link expires after 1 MB of the 4 MB file (403 from then on); Refresh download
/// address looks on the page it came from by itself, takes the fresh link there (the same name,
/// its server says the same size) and goes on from where it was: the new link serves the rest,
/// not the whole file again; the file is whole and right, said once in its event log.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real app (without a window); run with --ignored"]
async fn the_new_link_is_found_on_the_page_by_itself() {
    let lab = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    let page = lab.url("/fresh?file=/gen/4M/lab.bin&budget=16M");
    let old = lab.url("/gen/4M/lab.bin?budget=1M&link=old&rate=2M");
    let data = data_with(
        dir.path(),
        &[item(1, &old, "lab.bin", &files, &page)],
        serde_json::json!({}),
    );
    let lab = std::sync::Arc::new(lab);
    let l = lab.clone();
    blocking(move || {
        let mut app = headless(&data, &files, &[]);
        fails_on_its_expired_link(&mut app, &data, 1);
        assert!(
            l.log()
                .iter()
                .any(|e| e.status == 403 && e.outcome == "expired"),
            "the old link expired"
        );
        assert!(cli(&data, &["refresh", "1"]).status.success());
        wait_log(
            &mut app,
            &data,
            "a new link on its page",
            Duration::from_secs(30),
        );
        wait_until(
            &mut app,
            &data,
            "the download complete",
            Duration::from_secs(60),
            || download(&data, 1)["status"] == "Complete",
        );
        assert!(
            whole(&files.join("lab.bin"), 4 * MB),
            "the file is whole and right"
        );
        let served = l.log();
        let fresh = sent_for(&served, "budget=16M");
        assert!(
            fresh > 0 && fresh <= 3 * MB + 256 * 1024,
            "the new link served the rest ({fresh} bytes), not the whole file again"
        );
        assert!(
            served.iter().any(|e| e.path == "/fresh"),
            "the page was looked on"
        );
        assert_eq!(downloads(&data).len(), 1, "no second download");
        quit(&mut app, &data);
        let events = saved_log(&data, 1);
        assert_eq!(
            events
                .iter()
                .filter(|e| e.starts_with("New address taken: resuming"))
                .count(),
            1,
            "said once: {events:?}"
        );
        assert!(log(&data).contains("refresh: \"lab.bin\": new address taken from its page"));
    })
    .await;
}

/// The page makes its link with a script: nothing to find by itself, so the download waits.
/// The browser's download of the new link, handed over as the extension hands it (its cookies
/// and the page as referrer), takes its place: no second download, resumed with the browser's
/// request. A link of the same name and another size isn't taken (without a window nobody can
/// be asked: it is a download of its own, and the wait goes on).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real app (without a window); run with --ignored"]
async fn the_browsers_new_link_takes_the_waiting_downloads_place() {
    let lab = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    let page = lab.url("/fresh?file=/gen/4M/lab.bin&budget=16M&script=1");
    let old = lab.url("/gen/4M/lab.bin?budget=1M&link=old&rate=2M");
    let data = data_with(
        dir.path(),
        &[item(1, &old, "lab.bin", &files, &page)],
        serde_json::json!({}),
    );
    let lab = std::sync::Arc::new(lab);
    let l = lab.clone();
    blocking(move || {
        let mut app = headless(&data, &files, &[]);
        fails_on_its_expired_link(&mut app, &data, 1);
        assert!(cli(&data, &["refresh", "1"]).status.success());
        wait_log(
            &mut app,
            &data,
            "nothing found by itself; waiting",
            Duration::from_secs(30),
        );
        // Another file of that name: 5 MB.
        let other = l.url("/gen/5M/lab.bin?seed=0&link=other");
        hand_over(&data, from_browser(&other, &page, "lab.bin", 5 * MB));
        wait_until(
            &mut app,
            &data,
            "the other size added as its own",
            Duration::from_secs(30),
            || downloads(&data).len() == 2,
        );
        assert!(log(&data).contains("Differs"), "{}", log(&data));
        assert_eq!(download(&data, 1)["status"], "Error", "still waiting");
        // The page's fresh link, as the browser's click hands it over.
        let fresh = fresh_link(&l, "/fresh?file=/gen/4M/lab.bin&budget=16M&script=1");
        hand_over(&data, from_browser(&fresh, &page, "lab.bin", 4 * MB));
        wait_until(
            &mut app,
            &data,
            "the download complete",
            Duration::from_secs(60),
            || download(&data, 1)["status"] == "Complete",
        );
        assert!(whole(&files.join("lab.bin"), 4 * MB));
        assert_eq!(
            downloads(&data).len(),
            2,
            "no download of its own for the new link"
        );
        assert_eq!(
            download(&data, 1)["url"],
            fresh,
            "the new address is the download's"
        );
        let served = l.log();
        let resumed: Vec<&LogEntry> = served
            .iter()
            .filter(|e| {
                e.path == "/gen/4M/lab.bin"
                    && e.query.as_deref() != Some("budget=1M&link=old&rate=2M")
                    && e.range.as_deref() != Some("bytes=0-0")
            })
            .collect();
        assert!(!resumed.is_empty());
        assert!(
            resumed
                .iter()
                .all(|e| e.cookie.as_deref() == Some("session=fresh")
                    && e.referer.as_deref() == Some(page.as_str())),
            "the browser's request: {resumed:?}"
        );
        assert!(
            sent_for(&served, "budget=16M") <= 3 * MB + 256 * 1024,
            "resumed, not downloaded again"
        );
        quit(&mut app, &data);
        assert!(log(&data).contains("new address taken from the browser"));
    })
    .await;
}

/// Two downloads wait at once: each takes the link to its own file, whichever comes first.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real app (without a window); run with --ignored"]
async fn two_downloads_wait_at_once() {
    let lab = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    let page_a = lab.url("/fresh?file=/gen/3M/a.bin&budget=16M&script=1");
    let page_b = lab.url("/fresh?file=/gen/5M/b.bin&budget=16M&script=1");
    let data = data_with(
        dir.path(),
        &[
            item(
                1,
                &lab.url("/gen/3M/a.bin?budget=512K&link=old&rate=2M"),
                "a.bin",
                &files,
                &page_a,
            ),
            item(
                2,
                &lab.url("/gen/5M/b.bin?budget=512K&link=old&rate=2M"),
                "b.bin",
                &files,
                &page_b,
            ),
        ],
        serde_json::json!({}),
    );
    let lab = std::sync::Arc::new(lab);
    let l = lab.clone();
    blocking(move || {
        let mut app = headless(&data, &files, &[]);
        fails_on_its_expired_link(&mut app, &data, 1);
        fails_on_its_expired_link(&mut app, &data, 2);
        assert!(cli(&data, &["refresh", "1", "2"]).status.success());
        wait_until(
            &mut app,
            &data,
            "both waiting",
            Duration::from_secs(30),
            || {
                log(&data)
                    .matches("nothing found by itself; waiting")
                    .count()
                    == 2
            },
        );
        // b's first: a still waits.
        let b = fresh_link(&l, "/fresh?file=/gen/5M/b.bin&budget=16M&script=1");
        hand_over(&data, from_browser(&b, &page_b, "b.bin", 5 * MB));
        wait_until(
            &mut app,
            &data,
            "b complete",
            Duration::from_secs(60),
            || download(&data, 2)["status"] == "Complete",
        );
        assert_eq!(download(&data, 1)["status"], "Error", "a still waits");
        let a = fresh_link(&l, "/fresh?file=/gen/3M/a.bin&budget=16M&script=1");
        hand_over(&data, from_browser(&a, &page_a, "a.bin", 3 * MB));
        wait_until(
            &mut app,
            &data,
            "a complete",
            Duration::from_secs(60),
            || download(&data, 1)["status"] == "Complete",
        );
        assert_eq!(downloads(&data).len(), 2, "no download of their own");
        assert!(whole(&files.join("a.bin"), 3 * MB) && whole(&files.join("b.bin"), 5 * MB));
        quit(&mut app, &data);
    })
    .await;
}

/// A wait runs out by itself (a test's few seconds for the 15 minutes), says so in the event
/// log, and isn't left waiting: the link that comes afterwards is a download of its own.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real app (without a window); run with --ignored"]
async fn a_wait_runs_out_by_itself() {
    let lab = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    let page = lab.url("/fresh?file=/gen/2M/late.bin&budget=16M&script=1");
    let data = data_with(
        dir.path(),
        &[item(
            1,
            &lab.url("/gen/2M/late.bin?budget=256K&link=old&rate=2M"),
            "late.bin",
            &files,
            &page,
        )],
        serde_json::json!({}),
    );
    let lab = std::sync::Arc::new(lab);
    let l = lab.clone();
    blocking(move || {
        let mut app = headless(&data, &files, &[("MDM_REFRESH_WAIT_SECS", "3")]);
        fails_on_its_expired_link(&mut app, &data, 1);
        assert!(cli(&data, &["refresh", "1"]).status.success());
        wait_log(
            &mut app,
            &data,
            "nothing found by itself; waiting",
            Duration::from_secs(30),
        );
        let waiting_from = Instant::now();
        wait_log(
            &mut app,
            &data,
            "no new address came: no longer waiting",
            Duration::from_secs(30),
        );
        assert!(waiting_from.elapsed() < Duration::from_secs(15));
        let fresh = fresh_link(&l, "/fresh?file=/gen/2M/late.bin&budget=16M&script=1");
        hand_over(&data, from_browser(&fresh, &page, "late.bin", 2 * MB));
        wait_until(
            &mut app,
            &data,
            "the link added as its own",
            Duration::from_secs(30),
            || downloads(&data).len() == 2,
        );
        assert_eq!(
            download(&data, 1)["status"],
            "Error",
            "the old one as it was"
        );
        assert!(!log(&data).contains("new address taken"));
        quit(&mut app, &data);
        assert!(
            saved_log(&data, 1)
                .iter()
                .any(|e| e == "No new address came within 1 minute: no longer waiting"),
            "{:?}",
            saved_log(&data, 1)
        );
    })
    .await;
}

#[cfg(windows)]
mod window {
    use super::*;

    /// The app off the screens on `data`, a file of the test's standing in for the clipboard.
    pub fn start(data: &Path, clipboard: &Path) -> Process {
        let mut app = Process(
            Command::new(APP)
                .env("MDM_DATA_DIR", data)
                .env("MDM_OFFSCREEN", "1")
                .env("MDM_REMOTE", "off")
                .env("MDM_TEST_CLIPBOARD", clipboard)
                .spawn()
                .unwrap(),
        );
        wait_until(
            &mut app,
            data,
            "the app answering",
            Duration::from_secs(60),
            || cli(data, &["status"]).status.success(),
        );
        app
    }

    /// `/show <what>` to the app running on `data` (a second launch hands it over).
    pub fn show(data: &Path, what: &str) {
        let _ = Command::new(APP)
            .args(["/show", what])
            .env("MDM_DATA_DIR", data)
            .env("MDM_OFFSCREEN", "1")
            .status();
    }

    /// Press the button named `name` in one of process `pid`'s windows through UI Automation
    /// (AccessKit), as a screen reader does: the real pointer never moves.
    fn press(pid: u32, name: &str) -> bool {
        let script = r#"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]
$mine = New-Object System.Windows.Automation.PropertyCondition($A::ProcessIdProperty, PID)
$named = New-Object System.Windows.Automation.AndCondition(
  (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)),
  (New-Object System.Windows.Automation.PropertyCondition($A::NameProperty, 'NAME')))
foreach ($w in $A::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, $mine)) {
  $b = $w.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $named)
  if ($b) { $b.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke(); 'pressed'; break }
}
"#
        .replace("PID", &pid.to_string())
        .replace("NAME", &name.replace('\'', "''"));
        let out = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim() == "pressed"
    }

    /// Press `name` once it is there, failing after 20 s.
    pub fn press_when_there(app: &mut Child, data: &Path, name: &str) {
        let pid = app.id();
        wait_until(
            app,
            data,
            &format!("a button '{name}'"),
            Duration::from_secs(20),
            || press(pid, name),
        );
    }
}

/// With a window, off the screens: the page would open in the browser the download came from
/// (an off-screen run opens none, the log says where); a copied link (MDM_TEST_CLIPBOARD for the
/// clipboard, the clipboard monitor off: a waiting download watches it anyway) of another size
/// asks in DDM's window, and "Use it and start again" downloads that file from its start; a
/// second download takes the right copied link at once. No Download File Info opens.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
#[cfg(windows)]
async fn a_copied_link_and_the_size_question_with_a_window() {
    let lab = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    let clipboard = dir.path().join("clipboard.txt");
    std::fs::write(&clipboard, "nothing yet").unwrap();
    let page_a = lab.url("/fresh?file=/gen/3M/copied.bin&budget=16M&script=1");
    let page_b = lab.url("/fresh?file=/gen/2M/typed.bin&budget=16M&script=1");
    let a = item(
        1,
        &lab.url("/gen/3M/copied.bin?budget=512K&link=old&rate=2M"),
        "copied.bin",
        &files,
        &page_a,
    );
    let data = data_with(
        dir.path(),
        &[
            a,
            item(
                2,
                &lab.url("/gen/2M/typed.bin?budget=512K&link=old&rate=2M"),
                "typed.bin",
                &files,
                &page_b,
            ),
        ],
        serde_json::json!({ "show_start_dialog": true }),
    );
    let lab = std::sync::Arc::new(lab);
    let l = lab.clone();
    blocking(move || {
        let mut app = window::start(&data, &clipboard);
        fails_on_its_expired_link(&mut app, &data, 1);
        assert!(cli(&data, &["refresh", "1"]).status.success());
        wait_log(
            &mut app,
            &data,
            "would open in the system's browser (not in an off-screen run)",
            Duration::from_secs(30),
        );
        wait_log(
            &mut app,
            &data,
            "nothing found by itself; waiting for a new address (its page opened)",
            Duration::from_secs(30),
        );
        // Copied: a link of the same name, 4 MB instead of 3.
        let bigger = l.url("/gen/4M/copied.bin?seed=0&link=bigger");
        std::fs::write(&clipboard, &bigger).unwrap();
        wait_log(
            &mut app,
            &data,
            "window opened: refresh-size",
            Duration::from_secs(20),
        );
        assert!(log(&data).contains("a new download from the clipboard is looked at first"));
        window::press_when_there(&mut app, &data, "Use it and start again");
        wait_until(
            &mut app,
            &data,
            "the bigger file complete",
            Duration::from_secs(60),
            || download(&data, 1)["status"] == "Complete",
        );
        assert!(
            whole(&files.join("copied.bin"), 4 * MB),
            "the other size, from its start"
        );
        assert_eq!(download(&data, 1)["url"], bigger);

        // The second download: the right link, copied.
        fails_on_its_expired_link(&mut app, &data, 2);
        assert!(cli(&data, &["refresh", "2"]).status.success());
        wait_until(
            &mut app,
            &data,
            "the second waiting",
            Duration::from_secs(30),
            || {
                log(&data)
                    .matches("nothing found by itself; waiting")
                    .count()
                    == 2
            },
        );
        let typed = fresh_link(&l, "/fresh?file=/gen/2M/typed.bin&budget=16M&script=1");
        std::fs::write(&clipboard, &typed).unwrap();
        wait_until(
            &mut app,
            &data,
            "the second complete",
            Duration::from_secs(60),
            || download(&data, 2)["status"] == "Complete",
        );
        assert!(whole(&files.join("typed.bin"), 2 * MB));
        assert_eq!(downloads(&data).len(), 2, "no download of their own");
        assert!(
            !log(&data).contains("window opened: file-info"),
            "no Download File Info"
        );
        quit(&mut app, &data);
    })
    .await;
}

/// Add URL's OK, while a download waits: its address is looked at first and taken, with no
/// Download File Info (off the screens; Add URL's box takes the clipboard's address as it opens,
/// its OK pressed through UI Automation).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
#[cfg(windows)]
async fn add_urls_address_takes_the_waiting_downloads_place() {
    let lab = LabServer::start(Config::default()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    let clipboard = dir.path().join("clipboard.txt");
    std::fs::write(&clipboard, "nothing yet").unwrap();
    let page = lab.url("/fresh?file=/gen/2M/typed.bin&budget=16M&script=1");
    let data = data_with(
        dir.path(),
        &[item(
            1,
            &lab.url("/gen/2M/typed.bin?budget=512K&link=old&rate=2M"),
            "typed.bin",
            &files,
            &page,
        )],
        serde_json::json!({ "show_start_dialog": true }),
    );
    let lab = std::sync::Arc::new(lab);
    let l = lab.clone();
    blocking(move || {
        let mut app = window::start(&data, &clipboard);
        fails_on_its_expired_link(&mut app, &data, 1);
        // Add URL opens first, its box filled from the clipboard (the new link), as a person
        // pastes it; the wait begins after, so the clipboard's link is old news to its watch.
        let typed = fresh_link(&l, "/fresh?file=/gen/2M/typed.bin&budget=16M&script=1");
        std::fs::write(&clipboard, &typed).unwrap();
        // The clipboard's first look only notes what is there.
        std::thread::sleep(Duration::from_millis(1500));
        assert!(cli(&data, &["refresh", "1"]).status.success());
        wait_log(
            &mut app,
            &data,
            "nothing found by itself; waiting",
            Duration::from_secs(30),
        );
        std::thread::sleep(Duration::from_millis(1500));
        window::show(&data, "addurl");
        wait_log(
            &mut app,
            &data,
            "window opened: add-url",
            Duration::from_secs(20),
        );
        window::press_when_there(&mut app, &data, "OK");
        wait_log(
            &mut app,
            &data,
            "a new download from Add URL is looked at first",
            Duration::from_secs(20),
        );
        wait_until(
            &mut app,
            &data,
            "the download complete",
            Duration::from_secs(60),
            || download(&data, 1)["status"] == "Complete",
        );
        assert!(whole(&files.join("typed.bin"), 2 * MB));
        assert_eq!(downloads(&data).len(), 1, "no download of its own");
        assert!(
            !log(&data).contains("window opened: file-info"),
            "no Download File Info"
        );
        assert!(log(&data).contains("new address taken from Add URL"));
        quit(&mut app, &data);
    })
    .await;
}
