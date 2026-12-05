//! Files both ways between a paired phone and this computer, on 127.0.0.1: an upload resumed
//! after a cut, a 2 GiB one with memory staying flat, no room, an unpaired device refused; the
//! outbox sent, received and acknowledged; events heard as they happen.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mdm_ipc::phone::{OutboxItem, UploadPlace, UploadStatus};

mod common;
use common::{client, paired, start_answering};

/// The stand-in app's side of uploads: files go to `dir` (numbered when a name is taken), `free`
/// bytes there; the finished ones noted.
struct App {
    dir: PathBuf,
    free: Arc<Mutex<u64>>,
    done: Arc<Mutex<Vec<mdm_ipc::phone::UploadDone>>>,
}

fn app(a: &App) -> common::Answers {
    let (dir, free, done) = (a.dir.clone(), a.free.clone(), a.done.clone());
    Arc::new(move |cmd: &mdm_ipc::Command| {
        if let Some(ask) = &cmd.upload {
            let mut path = dir.join(&ask.name);
            let mut n = 1;
            while path.exists() {
                n += 1;
                path = dir.join(format!("{n} {}", ask.name));
            }
            let place = UploadPlace {
                path: path.to_string_lossy().into_owned(),
                free: Some(*free.lock().unwrap()),
                confirm: None,
            };
            return Some(serde_json::to_string(&place).unwrap());
        }
        if let Some(d) = &cmd.upload_done {
            done.lock().unwrap().push(d.clone());
            return Some("ok".into());
        }
        (cmd.query.as_deref() == Some("list")).then(|| r#"{"downloads":[],"speed":0}"#.to_owned())
    })
}

fn pattern(at: u64, n: usize) -> Vec<u8> {
    (0..n as u64).map(|i| ((at + i) * 31 % 251) as u8).collect()
}

async fn start_upload(
    c: &reqwest::Client,
    base: &str,
    token: &str,
    name: &str,
    size: u64,
) -> reqwest::Response {
    c.post(format!("{base}api/upload"))
        .bearer_auth(token)
        .json(&serde_json::json!({ "name": name, "size": size, "mime": "video/mp4" }))
        .send()
        .await
        .unwrap()
}

#[test]
fn an_upload_goes_on_after_a_cut_and_lands_whole() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let a = App {
        dir: dir.path().to_owned(),
        free: Arc::new(Mutex::new(1 << 40)),
        done: Arc::default(),
    };
    let (remote, base, _seen, _d) = start_answering(&rt, app(&a));
    std::fs::write(dir.path().join("clip.mp4"), b"taken").unwrap();
    rt.block_on(async {
        let c = client();
        // Not paired: nothing.
        let r = c
            .post(format!("{base}api/upload"))
            .json(&serde_json::json!({ "name": "x", "size": 1 }))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
        let token = paired(&remote, &base, &c).await;
        let size: u64 = 1 << 20;
        let r = start_upload(&c, &base, &token, "../../clip.mp4", size).await;
        assert_eq!(r.status(), 200);
        let s: UploadStatus = r.json().await.unwrap();
        assert_eq!(
            (s.name.as_str(), s.size, s.have.as_str()),
            ("clip.mp4", size, "")
        );
        // The second half first, then the first cut short by a dropped connection.
        let half = size / 2;
        let r = c
            .put(format!("{base}api/upload/{}", s.id))
            .bearer_auth(&token)
            .header("content-range", format!("bytes {half}-{}/{size}", size - 1))
            .body(pattern(half, half as usize))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        // 100 000 bytes go, then the network goes.
        let cut = futures::stream::unfold(0u8, |step| async move {
            match step {
                0 => Some((Ok::<_, std::io::Error>(pattern(0, 100_000)), 1)),
                1 => {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    Some((Err(std::io::Error::other("the network went")), 2))
                }
                _ => None,
            }
        });
        let _ = c
            .put(format!("{base}api/upload/{}", s.id))
            .bearer_auth(&token)
            .header("content-range", format!("bytes 0-{}/{size}", half - 1))
            .header("content-length", half.to_string())
            .body(reqwest::Body::wrap_stream(cut))
            .send()
            .await;
        // What came of it is kept: the phone sends the rest only.
        let mut got = 0;
        for _ in 0..50 {
            let s2: UploadStatus = c
                .get(format!("{base}api/upload/{}", s.id))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if let Some(first) = s2.have.split(',').next()
                && let Some((a, b)) = first.split_once('-')
                && a == "0"
            {
                got = b.parse::<u64>().unwrap() + 1;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(got > 0 && got <= 100_000, "{got}");
        // The same file asked again: the same upload, resumed.
        let again: UploadStatus = start_upload(&c, &base, &token, "clip.mp4", size)
            .await
            .json()
            .await
            .unwrap();
        assert_eq!(again.id, s.id);
        let r = c
            .put(format!("{base}api/upload/{}", s.id))
            .bearer_auth(&token)
            .header("content-range", format!("bytes {got}-{}/{size}", half - 1))
            .body(pattern(got, (half - got) as usize))
            .send()
            .await
            .unwrap();
        let s3: UploadStatus = r.json().await.unwrap();
        assert!(s3.complete);
        // In place under the next free name, whole; the app was told.
        let landed = dir.path().join("2 clip.mp4");
        assert_eq!(std::fs::read(&landed).unwrap(), pattern(0, size as usize));
        let done = a.done.lock().unwrap().clone();
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].device, "Test phone");
        assert!(
            !mdm_engine::naming::part_path(&landed).exists(),
            "no part left"
        );
    });
}

#[test]
fn no_room_and_bad_pieces_are_said_plainly() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let a = App {
        dir: dir.path().to_owned(),
        free: Arc::new(Mutex::new(1000)),
        done: Arc::default(),
    };
    let (remote, base, _seen, _d) = start_answering(&rt, app(&a));
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let r = start_upload(&c, &base, &token, "big.iso", 5_000_000).await;
        assert_eq!(r.status(), 507);
        let body: serde_json::Value = r.json().await.unwrap();
        assert_eq!(body["why"], "no-space");
        assert_eq!(body["free"], 1000);
        *a.free.lock().unwrap() = 1 << 40;
        let s: UploadStatus = start_upload(&c, &base, &token, "a.bin", 10)
            .await
            .json()
            .await
            .unwrap();
        for (range, what) in [
            ("bytes 0-10/10", "past the end"),
            ("bytes 0-4/11", "another size"),
            ("x", "no range"),
        ] {
            let r = c
                .put(format!("{base}api/upload/{}", s.id))
                .bearer_auth(&token)
                .header("content-range", range)
                .body(vec![0u8; 5])
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 416, "{what}");
        }
        // Longer than its range: refused, what fit is kept.
        let r = c
            .put(format!("{base}api/upload/{}", s.id))
            .bearer_auth(&token)
            .header("content-range", "bytes 0-4/10")
            .body(vec![1u8; 9])
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 400);
        // Cancelled: gone, its part too.
        let r = c
            .delete(format!("{base}api/upload/{}", s.id))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 204);
        assert!(!mdm_engine::naming::part_path(&dir.path().join("a.bin")).exists());
    });
}

/// The peak memory of this process (Windows: its peak working set; Linux: VmHWM), when the
/// system tells it.
fn peak_memory() -> Option<u64> {
    #[cfg(windows)]
    {
        let pid = std::process::id();
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(format!("(Get-Process -Id {pid}).PeakWorkingSet64"))
            .output()
            .ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse().ok()
    }
    #[cfg(target_os = "linux")]
    {
        let s = std::fs::read_to_string("/proc/self/status").ok()?;
        let kb: u64 = s
            .lines()
            .find(|l| l.starts_with("VmHWM:"))?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()?;
        Some(kb * 1024)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

/// A 2 GiB upload, sent in 256 MiB pieces made as they go: the memory stays flat (each piece is
/// written as it comes, never held).
#[test]
fn a_two_gib_upload_keeps_memory_flat() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let a = App {
        dir: dir.path().to_owned(),
        free: Arc::new(Mutex::new(1 << 40)),
        done: Arc::default(),
    };
    let (remote, base, _seen, _d) = start_answering(&rt, app(&a));
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let size: u64 = 2 << 30;
        let s: UploadStatus = start_upload(&c, &base, &token, "big.bin", size)
            .await
            .json()
            .await
            .unwrap();
        let before = peak_memory();
        let piece: u64 = 256 << 20;
        let mut at = 0;
        while at < size {
            let n = piece.min(size - at);
            let chunks = (0..n / (1 << 20)).map(|_| Ok::<_, std::io::Error>(vec![7u8; 1 << 20]));
            let r = c
                .put(format!("{base}api/upload/{}", s.id))
                .bearer_auth(&token)
                .header("content-range", format!("bytes {at}-{}/{size}", at + n - 1))
                .header("content-length", n.to_string())
                .timeout(Duration::from_secs(600))
                .body(reqwest::Body::wrap_stream(futures::stream::iter(chunks)))
                .send()
                .await
                .unwrap();
            assert!(r.status().is_success(), "{}", r.status());
            at += n;
        }
        let landed = dir.path().join("big.bin");
        assert_eq!(std::fs::metadata(&landed).unwrap().len(), size);
        if let (Some(b), Some(after)) = (before, peak_memory()) {
            let grew = after.saturating_sub(b);
            eprintln!("peak memory grew by {} MiB for a 2 GiB upload", grew >> 20);
            assert!(grew < 200 << 20, "memory grew by {} MiB", grew >> 20);
        }
        let _ = std::fs::remove_file(&landed);
    });
}

#[test]
fn the_outbox_is_sent_received_and_acknowledged_and_heard() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let a = App {
        dir: dir.path().to_owned(),
        free: Arc::new(Mutex::new(1 << 40)),
        done: Arc::default(),
    };
    let (remote, base, _seen, _d) = start_answering(&rt, app(&a));
    let file = dir.path().join("song.mp3");
    std::fs::write(&file, pattern(0, 300_000)).unwrap();
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let device = remote.devices()[0].id.clone();
        // Listening first: its outbox at once (empty), then each change.
        let mut events = c
            .get(format!("{base}api/events"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(events.headers()["content-type"], "text/event-stream");
        let mut heard = String::new();
        let mut next = async |heard: &mut String, what: &str| {
            let end = std::time::Instant::now() + Duration::from_secs(10);
            while !heard.contains(what) {
                assert!(
                    std::time::Instant::now() < end,
                    "never heard {what}: {heard}"
                );
                if let Ok(Ok(Some(b))) =
                    tokio::time::timeout(Duration::from_millis(500), events.chunk()).await
                {
                    heard.push_str(&String::from_utf8_lossy(&b));
                }
            }
        };
        next(&mut heard, "event: outbox\ndata: []").await;
        let id = remote.offer_to(&file, &device).unwrap();
        let link = remote
            .offer_link("https://example.com/talk.mp4?x=1", Some(&device))
            .unwrap();
        next(&mut heard, &format!("\"id\":\"{id}\"")).await;
        next(&mut heard, "talk.mp4").await;
        let items: Vec<OutboxItem> = c
            .get(format!("{base}api/outbox"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(items.len(), 2);
        let f = items.iter().find(|i| i.id == id).unwrap();
        assert_eq!(
            (f.kind.as_str(), f.size, f.mime.as_deref()),
            ("file", Some(300_000), Some("audio/mpeg"))
        );
        let l = items.iter().find(|i| i.id == link).unwrap();
        assert_eq!(
            (l.kind.as_str(), l.url.as_deref()),
            ("link", Some("https://example.com/talk.mp4?x=1"))
        );
        assert!(
            remote
                .sends()
                .iter()
                .all(|s| s.going == mdm_remote::sent::Going::Waiting)
        );
        // Taken in two parts, as a phone that lost the network does.
        let r = c
            .get(format!("{base}api/outbox/{id}"))
            .bearer_auth(&token)
            .header("range", "bytes=0-99999")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 206);
        assert_eq!(r.bytes().await.unwrap()[..], pattern(0, 100_000)[..]);
        let going = remote
            .sends()
            .into_iter()
            .find(|s| s.id == id)
            .unwrap()
            .going;
        assert_eq!(going, mdm_remote::sent::Going::Sending(100_000, 300_000));
        let r = c
            .get(format!("{base}api/outbox/{id}"))
            .bearer_auth(&token)
            .header("range", "bytes=100000-")
            .send()
            .await
            .unwrap();
        assert_eq!(r.bytes().await.unwrap()[..], pattern(100_000, 200_000)[..]);
        // It has it: received, and no longer in its outbox.
        let r = c
            .delete(format!("{base}api/outbox/{id}"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 204);
        let going = remote
            .sends()
            .into_iter()
            .find(|s| s.id == id)
            .unwrap()
            .going;
        assert_eq!(going, mdm_remote::sent::Going::Received);
        let r = c
            .get(format!("{base}api/outbox/{id}"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 404);
        // Sent again (it failed on the phone): in its outbox once more.
        remote.send_again(&id);
        let items: Vec<OutboxItem> = c
            .get(format!("{base}api/outbox"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(items.iter().any(|i| i.id == id));
        // An upload's end is heard too, and the list.
        let s: UploadStatus = start_upload(&c, &base, &token, "note.txt", 3)
            .await
            .json()
            .await
            .unwrap();
        c.put(format!("{base}api/upload/{}", s.id))
            .bearer_auth(&token)
            .header("content-range", "bytes 0-2/3")
            .body(b"abc".to_vec())
            .send()
            .await
            .unwrap();
        next(&mut heard, "event: upload").await;
        next(&mut heard, "event: list").await;
        // Another device's outbox isn't this one's; an unpaired device hears nothing.
        let r = c.get(format!("{base}api/events")).send().await.unwrap();
        assert_eq!(r.status(), 401);
    });
}
