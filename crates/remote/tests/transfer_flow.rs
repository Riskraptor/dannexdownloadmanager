//! Files between a paired phone and this computer as one flow, every moment named, on 127.0.0.1:
//! a file followed from waiting to saved (how far, how it came, its checksum checked, a folder
//! kept as a folder, remembered); a damaged one dropped and sent again; a very large one asked
//! about first (taken, put off, refused, the phone told); whether a phone is here; a folder sent
//! to the phone as a folder, each file waiting, sending, delivered, saved on the phone, or
//! cancelled for it.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_ipc::phone::{OutboxItem, UploadPlace, UploadStatus};
use mdm_remote::receiving::{Stage, Via};
use mdm_remote::sent::Going;
use sha2::Digest;

mod common;
use common::{client, paired, start_answering};

/// Files this large are asked about first (the stand-in app's rule).
const BIG: u64 = 1 << 30;

/// The stand-in app's side of uploads: files go to `dir`, under the folder they came in; a file
/// of [`BIG`] bytes or more is asked about first unless the person said to take it.
fn app(dir: PathBuf, done: Arc<Mutex<Vec<mdm_ipc::phone::UploadDone>>>) -> common::Answers {
    Arc::new(move |cmd: &mdm_ipc::Command| {
        if let Some(ask) = &cmd.upload {
            let mut d = dir.clone();
            if let Some(f) = &ask.folder {
                for part in f.split('/') {
                    d = d.join(part);
                }
            }
            let place = UploadPlace {
                path: d.join(&ask.name).to_string_lossy().into_owned(),
                free: Some(1 << 40),
                confirm: (ask.size >= BIG && !ask.approved).then(|| "large".to_owned()),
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

fn data(n: usize) -> Vec<u8> {
    (0..n as u64).map(|i| (i * 7 % 253) as u8).collect()
}

async fn put(
    c: &reqwest::Client,
    base: &str,
    token: &str,
    id: &str,
    (from, bytes, size): (u64, Vec<u8>, u64),
) -> reqwest::Response {
    let last = from + bytes.len() as u64 - 1;
    c.put(format!("{base}api/upload/{id}"))
        .bearer_auth(token)
        .header("content-range", format!("bytes {from}-{last}/{size}"))
        .body(bytes)
        .send()
        .await
        .unwrap()
}

/// Waiting for the phone to start, receiving (how far, over the local network), saved: under
/// the folder it came in, its checksum the phone's, remembered with how it came.
#[test]
fn a_file_is_followed_from_waiting_to_saved() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let done = Arc::new(Mutex::new(Vec::new()));
    let (remote, base, _seen, _d) = start_answering(&rt, app(dir.path().to_owned(), done.clone()));
    let bytes = data(200_000);
    let sha = hex::encode(sha2::Sha256::digest(&bytes));
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let r = c
            .post(format!("{base}api/upload"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "name": "a.jpg", "size": 200_000, "mime": "image/jpeg",
                "folder": "../Trip/Day 1", "batch": "b1", "batch_files": 2, "sha256": sha,
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let s: UploadStatus = r.json().await.unwrap();
        assert_eq!(s.via.as_deref(), Some("local"), "how it came");
        let v = remote
            .receiving()
            .into_iter()
            .find(|v| v.id == s.id)
            .unwrap();
        assert_eq!(v.stage, Stage::Waiting, "waiting for the phone to start");
        assert_eq!(
            (v.folder.as_deref(), v.batch.as_deref(), v.batch_files),
            (Some("Trip/Day 1"), Some("b1"), Some(2)),
            "the folder kept inside, the files sent with it"
        );
        assert_eq!(v.via, Some(Via::Local));
        // Half of it: receiving, how far.
        let r = put(
            &c,
            &base,
            &token,
            &s.id,
            (0, bytes[..100_000].to_vec(), 200_000),
        )
        .await;
        assert_eq!(r.status(), 200);
        let v = remote
            .receiving()
            .into_iter()
            .find(|v| v.id == s.id)
            .unwrap();
        assert_eq!(
            (v.stage, v.have, v.size),
            (Stage::Receiving, 100_000, 200_000)
        );
        // The rest: checked against the phone's checksum, saved, told.
        let r = put(
            &c,
            &base,
            &token,
            &s.id,
            (100_000, bytes[100_000..].to_vec(), 200_000),
        )
        .await;
        assert_eq!(r.status(), 200);
        let s: UploadStatus = r.json().await.unwrap();
        assert!(s.complete);
        assert_eq!(
            s.sha256.as_deref(),
            Some(sha.as_str()),
            "the checksum it has"
        );
        assert_eq!(s.saved_in.as_deref(), Some("Day 1"));
        let landed = dir.path().join("Trip").join("Day 1").join("a.jpg");
        assert_eq!(std::fs::read(&landed).unwrap(), bytes);
        let v = remote
            .receiving()
            .into_iter()
            .find(|v| v.id == s.id)
            .unwrap();
        assert_eq!(v.stage, Stage::Saved);
        assert!(v.verified, "checked against the phone's own");
        assert_eq!(done.lock().unwrap().len(), 1, "the app lists it");
        // Remembered: what came, from whom, how.
        let h = remote.history();
        assert_eq!(h.len(), 1);
        assert_eq!(
            (
                h[0].name.as_str(),
                h[0].device_name.as_str(),
                h[0].folder.as_deref()
            ),
            ("a.jpg", "Test phone", Some("Trip/Day 1"))
        );
        assert_eq!(h[0].via.as_deref(), Some("local"));
        assert!(h[0].verified);
        assert_eq!(h[0].path, landed);
    });
}

/// A file whose checksum isn't the phone's: what came is dropped (422), it says so, and the
/// phone sends it again from the start; cancelled on the computer, the phone hears 404.
#[test]
fn a_damaged_file_is_dropped_and_sent_again() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (remote, base, _seen, _d) =
        start_answering(&rt, app(dir.path().to_owned(), Arc::default()));
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let s: UploadStatus = c
            .post(format!("{base}api/upload"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "name": "b.bin", "size": 1000, "sha256": "0".repeat(64) }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let r = put(&c, &base, &token, &s.id, (0, data(1000), 1000)).await;
        assert_eq!(r.status(), 422);
        let body: serde_json::Value = r.json().await.unwrap();
        assert_eq!(body["code"], "checksum-mismatch");
        let v = remote
            .receiving()
            .into_iter()
            .find(|v| v.id == s.id)
            .unwrap();
        assert_eq!(
            (v.stage, v.have),
            (Stage::Mismatch, 0),
            "dropped, to come again"
        );
        let again: UploadStatus = c
            .get(format!("{base}api/upload/{}", s.id))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            (again.have.as_str(), again.complete),
            ("", false),
            "everything again"
        );
        assert!(!dir.path().join("b.bin").exists(), "never put in place");
        // Cancelled on the computer: the phone's next piece hears it.
        remote.cancel_upload(&s.id);
        assert!(remote.receiving().iter().all(|v| v.id != s.id));
        let r = put(&c, &base, &token, &s.id, (0, data(10), 1000)).await;
        assert_eq!(r.status(), 404);
    });
}

/// A very large file: the person is asked first. Taken while the phone waits: it goes at once.
/// Not answered: `503 waiting-for-ok` (post again later). Refused: the phone hears it (an
/// event) and `403 refused` from then on.
#[test]
fn a_very_large_file_is_asked_about_first() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (remote, base, _seen, _d) =
        start_answering(&rt, app(dir.path().to_owned(), Arc::default()));
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let start = |name: &'static str| {
            let c = c.clone();
            let (base, token) = (base.clone(), token.clone());
            async move {
                c.post(format!("{base}api/upload"))
                    .bearer_auth(&token)
                    .timeout(Duration::from_secs(30))
                    .json(&serde_json::json!({ "name": name, "size": BIG }))
                    .send()
                    .await
                    .unwrap()
            }
        };
        // Taken while the phone's request waits.
        let answering = {
            let remote = remote.clone();
            tokio::spawn(async move {
                let end = Instant::now() + Duration::from_secs(5);
                loop {
                    if let Some(a) = remote.asks().first() {
                        assert_eq!((a.name.as_str(), a.size), ("movie.mkv", BIG));
                        assert_eq!(a.why, mdm_remote::asks::Why::Large);
                        remote.answer(&a.id, true);
                        return;
                    }
                    assert!(Instant::now() < end, "never asked");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            })
        };
        let r = start("movie.mkv").await;
        answering.await.unwrap();
        assert_eq!(r.status(), 200, "taken: it goes");
        assert!(remote.asks().is_empty());
        // Not answered: post again later.
        let t0 = Instant::now();
        let r = start("other.mkv").await;
        assert_eq!(r.status(), 503);
        assert_eq!(r.headers()["retry-after"], "5");
        let body: serde_json::Value = r.json().await.unwrap();
        assert_eq!(body["code"], "waiting-for-ok");
        assert!(
            t0.elapsed() >= Duration::from_secs(7),
            "it waited for the person first"
        );
        assert_eq!(remote.asks().len(), 1, "asked once");
        let again = start("other.mkv").await;
        assert_eq!(again.status(), 503);
        assert_eq!(remote.asks().len(), 1, "the same question");
        // Refused: the phone hears it at once, and is refused from then on.
        let mut events = c
            .get(format!("{base}api/events"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        remote.answer(&remote.asks()[0].id, false);
        let mut heard = String::new();
        let end = Instant::now() + Duration::from_secs(10);
        while !heard.contains("event: upload-answer") {
            assert!(Instant::now() < end, "never heard the answer: {heard}");
            if let Ok(Ok(Some(b))) =
                tokio::time::timeout(Duration::from_millis(500), events.chunk()).await
            {
                heard.push_str(&String::from_utf8_lossy(&b));
            }
        }
        assert!(
            heard.contains("\"ok\":false") && heard.contains("other.mkv"),
            "{heard}"
        );
        let r = start("other.mkv").await;
        assert_eq!(r.status(), 403);
        let body: serde_json::Value = r.json().await.unwrap();
        assert_eq!(body["code"], "refused");
    });
}

/// A phone is here while its app listens; a folder goes to it as a folder, each file waiting,
/// sending, delivered, saved on the phone, or cancelled for it.
#[test]
fn a_folder_goes_to_the_phone_as_a_folder() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (remote, base, _seen, _d) =
        start_answering(&rt, app(dir.path().to_owned(), Arc::default()));
    let top = dir.path().join("Photos");
    std::fs::create_dir_all(top.join("2024")).unwrap();
    std::fs::write(top.join("a.jpg"), data(5_000)).unwrap();
    std::fs::write(top.join("2024").join("b.jpg"), data(7_000)).unwrap();
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let device = remote.devices()[0].id.clone();
        let p = remote.presence(&device).unwrap();
        assert!(!p.listening);
        let _events = c
            .get(format!("{base}api/events"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        while !remote.presence(&device).unwrap().listening {
            assert!(Instant::now() < end, "its app listens: here");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            remote
                .presence(&device)
                .unwrap()
                .here(mdm_remote::devices::now())
        );
        assert_eq!(remote.offer_folder_to(&top, &device).unwrap(), 2);
        let items: Vec<OutboxItem> = c
            .get(format!("{base}api/outbox"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let mut folders: Vec<(String, Option<String>)> = items
            .iter()
            .map(|i| (i.name.clone(), i.folder.clone()))
            .collect();
        folders.sort();
        assert_eq!(
            folders,
            [
                ("a.jpg".to_owned(), Some("Photos".to_owned())),
                ("b.jpg".into(), Some("Photos/2024".into())),
            ]
        );
        let going = |id: &str| {
            remote
                .sends()
                .into_iter()
                .find(|s| s.id == id)
                .map(|s| s.going)
        };
        let a = items.iter().find(|i| i.name == "a.jpg").unwrap().id.clone();
        let b = items.iter().find(|i| i.name == "b.jpg").unwrap().id.clone();
        assert_eq!(going(&a), Some(Going::Waiting));
        // Every byte went: delivered; the phone says it saved it: saved on the phone.
        let got = c
            .get(format!("{base}api/outbox/{a}"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap();
        assert_eq!(got.len(), 5_000);
        assert_eq!(going(&a), Some(Going::Delivered));
        c.delete(format!("{base}api/outbox/{a}"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(going(&a), Some(Going::Received));
        // Cancelled for it: gone from its outbox.
        remote.send_cancel(&b, &device);
        assert_eq!(going(&b), None);
        let r = c
            .get(format!("{base}api/outbox/{b}"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 404);
    });
}
