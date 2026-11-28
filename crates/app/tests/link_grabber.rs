//! Link grabber in the real app, off the screens, with a data folder and download folders of its
//! own: a page's 30 links sent as the browser's "Download all links" sends them (the page as
//! their referer, its cookies), looked up against the lab server: files named by their address,
//! by the server (Content-Disposition), by where a redirect or a page leading on ends; a split
//! archive; the same file twice; 404s; web pages; a file only the page's cookies and referer
//! reach. Then Download now: each file under its real name, at its size, in its category's
//! folder, the split archive's volumes together, nothing for the 404s, the pages or the copy.
//!
//! It opens windows, which needs OpenGL or Direct3D, so it runs on request:
//! `cargo test -p mdm-app --test link_grabber -- --ignored`.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const APP: &str = env!("CARGO_BIN_EXE_dannexdownloadmanager");

fn log(data: &Path) -> String {
    std::fs::read_to_string(data.join("logs").join("ddm.log")).unwrap_or_default()
}

fn second_launch(data: &Path, what: &str) {
    let status = Command::new(APP)
        .args(["/show", what])
        .env("MDM_DATA_DIR", data)
        .env("MDM_OFFSCREEN", "1")
        .status()
        .unwrap();
    assert!(status.success(), "/show {what}: {status}");
}

fn wait_for(what: &str, data: &Path, secs: u64, done: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(secs);
    while !done() {
        assert!(Instant::now() < until, "no {what}:\n{}", log(data));
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn json(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// One command to the running app over its channel (ipc.json), as the browser's native host
/// sends it; its answer line.
fn send(data: &Path, mut cmd: serde_json::Value) -> String {
    let ep = json(&data.join("ipc.json")).expect("ipc.json");
    cmd["token"] = ep["token"].clone();
    let port = ep["port"].as_u64().unwrap() as u16;
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    writeln!(s, "{cmd}").unwrap();
    let mut answer = String::new();
    let _ = BufReader::new(s).read_line(&mut answer);
    answer.trim().to_owned()
}

const CATEGORIES: [&str; 6] = [
    "Compressed",
    "Documents",
    "Music",
    "Programs",
    "Video",
    "Torrents",
];

/// The app with a list of its own, off the screens, each category's folder under `dl`; `run`
/// while it runs, then it is closed.
fn with_app(run: impl FnOnce(&Path, &Path)) {
    let dir = tempfile::tempdir().unwrap();
    let (data, dl) = (dir.path().join("data"), dir.path().join("dl"));
    for d in [&data, &dl] {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut dirs = vec![serde_json::json!(["General", dl.display().to_string()])];
    for c in CATEGORIES {
        dirs.push(serde_json::json!([c, dl.join(c).display().to_string()]));
    }
    let settings = serde_json::json!({
        "language": "en", "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "clipboard_autostart": false, "torrent_dht": false,
        "torrent_lsd": false, "torrent_upnp": false, "torrent_incoming": false,
        "category_dirs": dirs,
    });
    std::fs::write(
        data.join("downloads.json"),
        serde_json::json!({ "next_id": 1, "items": [], "version": 2, "settings": settings })
            .to_string(),
    )
    .unwrap();
    let mut app = Command::new(APP)
        .env("MDM_DATA_DIR", &data)
        .env("MDM_OFFSCREEN", "1")
        .env("MDM_DOWNLOADS", &dl)
        .spawn()
        .unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_for("main window", &data, 60, || {
            log(&data).contains("window opened: main")
        });
        run(&data, &dl);
    }));
    let _ = Command::new(APP)
        .arg("/exit")
        .env("MDM_DATA_DIR", &data)
        .env("MDM_OFFSCREEN", "1")
        .status();
    let until = Instant::now() + Duration::from_secs(15);
    while app.try_wait().unwrap().is_none() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = app.kill();
    let _ = app.wait();
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

/// A link of the page: its path on the lab server, its text, and the download it should make
/// (its name, size and category folder: "" for General), or None when it makes none.
struct Case {
    path: String,
    text: &'static str,
    file: Option<(&'static str, u64, &'static str)>,
}

fn case(path: &str, text: &'static str, file: Option<(&'static str, u64, &'static str)>) -> Case {
    Case {
        path: path.to_owned(),
        text,
        file,
    }
}

fn kib(n: u64) -> u64 {
    n * 1024
}

/// The page's 30 links.
fn page(referer_prefix: &str) -> Vec<Case> {
    let cookie_file = format!(
        "/gen/17K/members.zip?seed=30&require_cookie=sid=lab42&require_referer={}",
        url_escape(referer_prefix)
    );
    vec![
        // Named by their address.
        case(
            "/gen/48K/trailer.mp4?seed=1",
            "Trailer",
            Some(("trailer.mp4", kib(48), "Video")),
        ),
        case(
            "/gen/12K/theme-song.mp3?seed=2",
            "Theme",
            Some(("theme-song.mp3", kib(12), "Music")),
        ),
        case(
            "/gen/20K/manual.pdf?seed=3",
            "Manual",
            Some(("manual.pdf", kib(20), "Documents")),
        ),
        case(
            "/gen/16K/setup.exe?seed=4",
            "Installer",
            Some(("setup.exe", kib(16), "Programs")),
        ),
        case(
            "/gen/24K/photos.zip?seed=5",
            "Photos",
            Some(("photos.zip", kib(24), "Compressed")),
        ),
        case(
            "/gen/8K/poster.jpg?seed=6",
            "Poster",
            Some(("poster.jpg", kib(8), "")),
        ),
        case(
            "/gen/10K/notes.txt?seed=7",
            "Notes",
            Some(("notes.txt", kib(10), "")),
        ),
        // A split archive: its volumes together.
        case(
            "/gen/30K/holiday.part1.rar?seed=8",
            "Part 1",
            Some(("holiday.part1.rar", kib(30), "Compressed")),
        ),
        case(
            "/gen/30K/holiday.part2.rar?seed=9",
            "Part 2",
            Some(("holiday.part2.rar", kib(30), "Compressed")),
        ),
        case(
            "/gen/5K/holiday.part3.rar?seed=10",
            "Part 3",
            Some(("holiday.part3.rar", kib(5), "Compressed")),
        ),
        // Named by the server.
        case(
            "/gen/14K/download?seed=11&cd=Annual%20Report%202026.pdf",
            "Report",
            Some(("Annual Report 2026.pdf", kib(14), "Documents")),
        ),
        case(
            "/gen/18K/download?seed=12&cd=Font%20Pack.zip",
            "Fonts",
            Some(("Font Pack.zip", kib(18), "Compressed")),
        ),
        case(
            "/gen/22K/file?seed=13&cd=Episode%201.mp4",
            "Episode",
            Some(("Episode 1.mp4", kib(22), "Video")),
        ),
        case(
            "/gen/9K/get.php?seed=14&cd=Invoice%2042.pdf",
            "Invoice",
            Some(("Invoice 42.pdf", kib(9), "Documents")),
        ),
        case(
            "/gen/11K/dl?seed=15&cdstar=K%C3%BCche.zip",
            "Küche",
            Some(("K\u{fc}che.zip", kib(11), "Compressed")),
        ),
        case(
            "/gen/3K/x?seed=16&cd=readme.txt",
            "Read me",
            Some(("readme.txt", kib(3), "")),
        ),
        // Named by where a redirect ends.
        case(
            "/redirect?to=/gen/26K/driver-v2.exe%3Fseed%3D17",
            "Driver",
            Some(("driver-v2.exe", kib(26), "Programs")),
        ),
        case(
            "/redirect?to=/gen/13K/album.zip%3Fseed%3D18",
            "Album",
            Some(("album.zip", kib(13), "Compressed")),
        ),
        case(
            "/redirect?to=/gen/7K/slides.pptx%3Fseed%3D19",
            "Slides",
            Some(("slides.pptx", kib(7), "Documents")),
        ),
        case(
            "/redirect?to=/gen/15K/podcast-17.mp3%3Fseed%3D20",
            "Podcast",
            Some(("podcast-17.mp3", kib(15), "Music")),
        ),
        case(
            "/redirect?code=301&to=/gen/6K/map.png%3Fseed%3D21",
            "Map",
            Some(("map.png", kib(6), "")),
        ),
        // The manual again, behind a redirect: shown once, downloaded once.
        case(
            "/redirect?to=/gen/20K/manual.pdf%3Fseed%3D3",
            "Manual (mirror)",
            None,
        ),
        // Pages that lead on to their file.
        case(
            "/hop?how=meta&to=/gen/12K/leadon-tool.zip%3Fseed%3D23",
            "Tool",
            Some(("leadon-tool.zip", kib(12), "Compressed")),
        ),
        case(
            "/hop?how=header&to=/gen/4K/leadon-doc.pdf%3Fseed%3D24",
            "Doc",
            Some(("leadon-doc.pdf", kib(4), "Documents")),
        ),
        // Not there.
        case("/gen/4K/missing-a.zip?seed=25&refuse=404", "Gone A", None),
        case("/gen/4K/missing-b.pdf?seed=26&refuse=404", "Gone B", None),
        case(
            "/redirect?to=/gen/4K/gone.mp4%3Frefuse%3D410",
            "Gone C",
            None,
        ),
        // Web pages.
        case("/page?link=/gen/1K/x.bin", "Another page", None),
        case("/web/", "The site", None),
        // Only with the page's cookies and referer.
        case(
            &cookie_file,
            "Members",
            Some(("members.zip", kib(17), "Compressed")),
        ),
    ]
}

fn url_escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[test]
#[ignore = "opens windows; run on request"]
fn a_pages_links_are_named_sized_and_saved_each_to_its_folder() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt
        .block_on(mdm_labserver::LabServer::start(Default::default()))
        .unwrap();
    let referer = lab.url("/downloads/index.html");
    let cases = page(&lab.url("/downloads/"));
    assert_eq!(cases.len(), 30);
    with_app(|data, dl| {
        let links: Vec<String> = cases.iter().map(|c| lab.url(&c.path)).collect();
        let texts: Vec<&str> = cases.iter().map(|c| c.text).collect();
        let sent = Instant::now();
        let answer = send(
            data,
            serde_json::json!({
                "links": links, "link_texts": texts, "referer": referer, "cookies": "sid=lab42",
            }),
        );
        assert!(answer.contains("ok"), "{answer}");
        // Every link looked up (the window says so in the log, with how long it took).
        wait_for("the look-ups", data, 30, || {
            log(data).contains("link grabber: 30 links looked up")
        });
        let took = sent.elapsed();
        let line = log(data)
            .lines()
            .find(|l| l.contains("link grabber: 30 links looked up"))
            .unwrap()
            .to_owned();
        eprintln!("{line} (sent to looked up: {took:?})");
        assert!(took < Duration::from_secs(5), "looked up in {took:?}");

        second_launch(data, "grabber-start");
        let want: Vec<(&str, u64, &str)> = cases.iter().filter_map(|c| c.file).collect();
        assert_eq!(want.len(), 24);
        let items = || {
            json(&data.join("downloads.json"))
                .and_then(|j| j["items"].as_array().cloned())
                .unwrap_or_default()
        };
        wait_for("every download's end", data, 90, || {
            let items = items();
            items.len() >= want.len()
                && items
                    .iter()
                    .all(|i| i["status"] == "Complete" || i["status"] == "Error")
        });
        let items = items();
        let names: Vec<&str> = items
            .iter()
            .map(|i| i["file_name"].as_str().unwrap())
            .collect();
        assert_eq!(items.len(), want.len(), "{names:?}");
        for (name, size, folder) in &want {
            let item = items
                .iter()
                .find(|i| i["file_name"] == *name)
                .unwrap_or_else(|| panic!("no {name} in {names:?}"));
            assert_eq!(item["status"], "Complete", "{item}");
            assert_eq!(item["size"], *size, "{name}");
            let dir = if folder.is_empty() {
                dl.to_path_buf()
            } else {
                dl.join(folder)
            };
            let dest = PathBuf::from(item["dest"].as_str().unwrap());
            assert_eq!(dest, dir.join(name), "{name}");
            assert_eq!(std::fs::metadata(&dest).unwrap().len(), *size, "{name}");
            // Each keeps the page's text as its description.
            assert!(!item["description"].as_str().unwrap().is_empty(), "{item}");
        }
        // The split archive's volumes are one set, to extract together; the others none.
        let tagged: Vec<&str> = items
            .iter()
            .filter(|i| !i["package"].is_null())
            .map(|i| i["file_name"].as_str().unwrap())
            .collect();
        assert_eq!(
            tagged,
            [
                "holiday.part1.rar",
                "holiday.part2.rar",
                "holiday.part3.rar"
            ]
        );
        // The members' file came with the page's cookies and referer, look-up and download.
        let members: Vec<_> = lab
            .log()
            .into_iter()
            .filter(|e| e.path.ends_with("/members.zip"))
            .collect();
        assert!(members.len() >= 2, "{} requests", members.len());
        assert!(members.iter().all(|e| e.status == 200 || e.status == 206));
        // No window for any of them.
        assert!(
            !log(data).contains("window opened: complete-"),
            "a Download complete window opened"
        );
    });
}
