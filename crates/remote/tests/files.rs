//! `GET /api/file/{id}`: a paired device plays a download's file from the computer. Ranges and
//! seeking, a file past 4 GiB, a file removed meanwhile, a download still running (its bytes as
//! they come, then the finished file), an unpaired device, and nothing but the list's files.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_ipc::api::{ErrorAnswer, FileAnswer, line};

mod common;
use common::{client, paired, start_answering};

/// The stand-in app's list: download id → its answer (a `FileAnswer` or an error line).
type Table = Arc<Mutex<std::collections::HashMap<u64, String>>>;

fn app(table: &Table) -> common::Answers {
    let table = table.clone();
    Arc::new(move |cmd: &mdm_ipc::Command| {
        (cmd.query.as_deref() == Some("file")).then(|| {
            assert!(cmd.remote, "asked for a paired device");
            let id = cmd.ids.first().copied().unwrap_or(0);
            table.lock().unwrap().get(&id).cloned().unwrap_or_else(|| {
                line(&ErrorAnswer {
                    error: "no such download".into(),
                    code: Some("no-such-download".into()),
                })
            })
        })
    })
}

fn finished(path: &Path, size: u64) -> String {
    line(&FileAnswer {
        file: path.file_name().unwrap().to_string_lossy().into_owned(),
        path: Some(path.to_string_lossy().into_owned()),
        part: None,
        size: Some(size),
    })
}

/// Bytes a file holds at `at` (a pattern no two places share).
fn pattern(at: u64, n: usize) -> Vec<u8> {
    (0..n as u64)
        .map(|i| {
            let x = at + i;
            (x ^ (x >> 8) ^ (x >> 16) ^ (x >> 24)) as u8
        })
        .collect()
}

#[test]
fn ranges_seeking_and_what_may_be_asked() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let table: Table = Arc::default();
    let (remote, base, _seen, dir) = start_answering(&rt, app(&table));
    let size = 1u64 << 20;
    let file = dir.path().join("Clip ü.mp4");
    std::fs::write(&file, pattern(0, size as usize)).unwrap();
    table.lock().unwrap().insert(7, finished(&file, size));
    rt.block_on(async {
        let c = client();
        // Unpaired: nothing.
        let r = c.get(format!("{base}api/file/7")).send().await.unwrap();
        assert_eq!(r.status(), 401);
        let body: serde_json::Value = r.json().await.unwrap();
        assert_eq!(body["code"], "not-paired");
        let token = paired(&remote, &base, &c).await;
        let get = |range: Option<&str>| {
            let mut req = c.get(format!("{base}api/file/7")).bearer_auth(&token);
            if let Some(r) = range {
                req = req.header("range", r);
            }
            req.send()
        };
        // Whole.
        let r = get(None).await.unwrap();
        assert_eq!(r.status(), 200);
        let h = r.headers().clone();
        assert_eq!(h["content-type"], "video/mp4");
        assert_eq!(h["accept-ranges"], "bytes");
        assert_eq!(h["content-length"], size.to_string());
        assert!(
            h["content-disposition"]
                .to_str()
                .unwrap()
                .starts_with("inline;")
        );
        let etag = h["etag"].to_str().unwrap().to_owned();
        assert_eq!(r.bytes().await.unwrap().to_vec(), pattern(0, size as usize));
        // A range, the last bytes, a range past the end, one that runs over.
        let r = get(Some("bytes=100-199")).await.unwrap();
        assert_eq!(r.status(), 206);
        assert_eq!(
            r.headers()["content-range"],
            format!("bytes 100-199/{size}")
        );
        assert_eq!(r.bytes().await.unwrap().to_vec(), pattern(100, 100));
        let r = get(Some("bytes=-10")).await.unwrap();
        assert_eq!(
            r.headers()["content-range"],
            format!("bytes {}-{}/{size}", size - 10, size - 1)
        );
        let r = get(Some(&format!("bytes={size}-"))).await.unwrap();
        assert_eq!(r.status(), 416);
        assert_eq!(r.headers()["content-range"], format!("bytes */{size}"));
        let r = get(Some(&format!("bytes={}-{}", size - 5, size + 100)))
            .await
            .unwrap();
        assert_eq!(r.status(), 206);
        assert_eq!(r.bytes().await.unwrap().len(), 5);
        // Seeking about, as a player does.
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..40 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let a = x % size;
            let r = get(Some(&format!("bytes={a}-"))).await.unwrap();
            assert_eq!(r.status(), 206);
            let got = r.bytes().await.unwrap();
            assert_eq!(got.len() as u64, size - a);
            assert_eq!(
                got[..got.len().min(4096)],
                pattern(a, got.len().min(4096))[..]
            );
        }
        // A file changed since the player began (If-Range): the whole new one.
        let r = c
            .get(format!("{base}api/file/7"))
            .bearer_auth(&token)
            .header("range", "bytes=10-")
            .header("if-range", "\"other\"")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let r = c
            .get(format!("{base}api/file/7"))
            .bearer_auth(&token)
            .header("range", "bytes=10-")
            .header("if-range", &etag)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 206);
        // Only a download's id: no path, nothing outside the list, nothing about where.
        for id in ["..%2F..%2Fsecret.txt", "C:%5Cx", "8", "-1", "7.0"] {
            let r = c
                .get(format!("{base}api/file/{id}"))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 404, "{id}");
            let text = r.text().await.unwrap();
            assert!(
                !text.contains(&dir.path().to_string_lossy().to_string()),
                "{text}"
            );
        }
        // Removed meanwhile: gone.
        std::fs::remove_file(&file).unwrap();
        let r = get(None).await.unwrap();
        assert_eq!(r.status(), 404);
        let body: serde_json::Value = r.json().await.unwrap();
        assert_eq!(body["code"], "gone");
        // A torrent's folder is no file either.
        table.lock().unwrap().insert(9, finished(dir.path(), 0));
        let r = c
            .get(format!("{base}api/file/9"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 404);
    });
}

/// A file past 4 GiB (sparse: it takes no room on the disk): its ranges and lengths are right
/// past 32 bits.
#[test]
fn a_file_past_four_gib() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let table: Table = Arc::default();
    let (remote, base, _seen, dir) = start_answering(&rt, app(&table));
    let file = dir.path().join("big.mkv");
    std::fs::write(&file, b"").unwrap();
    // Windows allocates the whole length of a file that isn't sparse.
    #[cfg(windows)]
    {
        let ok = std::process::Command::new("fsutil")
            .args(["sparse", "setflag"])
            .arg(&file)
            .output()
            .is_ok_and(|o| o.status.success());
        if !ok {
            eprintln!("skipped: this volume makes no sparse files");
            return;
        }
    }
    let size = (5u64 << 30) + 123;
    let f = std::fs::OpenOptions::new().write(true).open(&file).unwrap();
    f.set_len(size).unwrap();
    {
        use std::io::{Seek, SeekFrom, Write};
        let mut f = &f;
        f.seek(SeekFrom::Start(size - 16)).unwrap();
        f.write_all(b"the end is here!").unwrap();
    }
    drop(f);
    table.lock().unwrap().insert(1, finished(&file, size));
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let r = c
            .get(format!("{base}api/file/1"))
            .bearer_auth(&token)
            .header("range", format!("bytes={}-", size - 16))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 206);
        assert_eq!(r.headers()["content-type"], "video/x-matroska");
        assert_eq!(
            r.headers()["content-range"],
            format!("bytes {}-{}/{size}", size - 16, size - 1)
        );
        assert_eq!(&r.bytes().await.unwrap()[..], b"the end is here!");
        let r = c
            .get(format!("{base}api/file/1"))
            .bearer_auth(&token)
            .header("range", "bytes=4294967290-4294967300")
            .send()
            .await
            .unwrap();
        assert_eq!(r.headers()["content-length"], "11");
        assert_eq!(r.bytes().await.unwrap().len(), 11);
        // Its whole length is told without reading it.
        let r = c
            .head(format!("{base}api/file/1"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.headers()["content-length"], size.to_string());
    });
}

/// A download under way plays as it comes: what its server sent so far at once, the rest as it
/// arrives, then from the finished file; a part it doesn't hold yet is waited for.
#[test]
fn a_running_download_plays_as_it_comes() {
    use mdm_labserver::{Config, Faults, LabServer, content};
    let rt = tokio::runtime::Runtime::new().unwrap();
    let table: Table = Arc::default();
    let (remote, base, _seen, dir) = start_answering(&rt, app(&table));
    let size: u64 = 3 << 20;
    rt.block_on(async {
        // Slow enough to be read while it runs (about 2 s), one connection: its file grows
        // from the start.
        let lab = LabServer::start(Config {
            faults: Faults::parse("rate=1536K").unwrap(),
            ..Config::default()
        })
        .await
        .unwrap();
        let url: url::Url = format!(
            "http://127.0.0.1:{}/gen/{size}/clip.mp4?seed=5",
            lab.addr().port()
        )
        .parse()
        .unwrap();
        let dest: PathBuf = dir.path().join("clip.mp4");
        let dl = mdm_engine::Download::start(
            mdm_engine::Request {
                url,
                headers: Default::default(),
                dest: mdm_engine::Destination::File(dest.clone()),
            },
            mdm_engine::Options {
                max_connections: 1,
                retry_delay: Duration::from_millis(50),
                ..mdm_engine::Options::default()
            },
        );
        // Its part file, once it runs.
        let end = Instant::now() + Duration::from_secs(10);
        let part = loop {
            let s = dl.snapshot();
            if let Some(f) = s.file.clone()
                && s.downloaded > 0
                && mdm_engine::sharing::of(&f).is_some()
            {
                break f;
            }
            assert!(Instant::now() < end, "it never ran: {:?}", s.state);
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        table.lock().unwrap().insert(
            3,
            line(&FileAnswer {
                file: "clip.mp4".into(),
                path: None,
                part: Some(part.to_string_lossy().into_owned()),
                size: Some(size),
            }),
        );
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let asked = Instant::now();
        let r = c
            .get(format!("{base}api/file/3"))
            .bearer_auth(&token)
            .timeout(Duration::from_secs(60))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(r.headers()["content-length"], size.to_string());
        assert!(asked.elapsed() < Duration::from_secs(2), "headers at once");
        // The app says the file is finished once it is (the part file is renamed then).
        let finished_answer = finished(&dest, size);
        let t = table.clone();
        let waiter = tokio::spawn(async move {
            let done = dl.wait().await;
            t.lock().unwrap().insert(3, finished_answer);
            done
        });
        let mut r = r;
        let mut body = r.chunk().await.unwrap().unwrap().to_vec();
        assert!(
            !dest.exists(),
            "the first bytes came while it was downloading"
        );
        while let Some(b) = r.chunk().await.unwrap() {
            body.extend_from_slice(&b);
        }
        assert!(waiter.await.unwrap().is_ok());
        let mut want = vec![0u8; size as usize];
        content::fill(5, 0, &mut want);
        assert_eq!(body.len(), want.len());
        assert!(body[..] == want[..], "the bytes as the server sent them");
        // From the finished file now, a range.
        let r = c
            .get(format!("{base}api/file/3"))
            .bearer_auth(&token)
            .header("range", "bytes=1000-1999")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 206);
        assert_eq!(r.bytes().await.unwrap()[..], want[1000..2000]);
    });
}

/// A download that isn't running (paused, or one whose bytes aren't read as they come): not
/// ready, and no path said.
#[test]
fn a_download_not_running_is_not_ready() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let table: Table = Arc::default();
    let (remote, base, _seen, dir) = start_answering(&rt, app(&table));
    let part = dir.path().join("paused.mp4.ddm.part");
    std::fs::write(&part, b"abc").unwrap();
    table.lock().unwrap().insert(
        4,
        line(&FileAnswer {
            file: "paused.mp4".into(),
            path: None,
            part: Some(part.to_string_lossy().into_owned()),
            size: Some(10),
        }),
    );
    table.lock().unwrap().insert(
        5,
        line(&ErrorAnswer {
            error: "not downloaded yet".into(),
            code: Some("not-ready".into()),
        }),
    );
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        for id in [4, 5] {
            let r = c
                .get(format!("{base}api/file/{id}"))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 404);
            let body: serde_json::Value = r.json().await.unwrap();
            assert_eq!(body["code"], "not-ready");
            assert!(!body.to_string().contains("paused"), "no path, no name");
        }
    });
}
