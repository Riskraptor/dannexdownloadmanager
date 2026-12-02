//! What the remote control's tests share: a remote control on 127.0.0.1 with a stand-in app,
//! and a client that takes its certificate.

// Each test file uses what it needs of these.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use mdm_remote::{Config, Remote, Status};

/// What a stand-in app answers a command with (None: the usual `{"seen": …}`).
pub type Answers = Arc<dyn Fn(&mdm_ipc::Command) -> Option<String> + Send + Sync>;

/// A remote control on 127.0.0.1, any port, with a stand-in app that answers every command
/// with `{"seen": …}` and records it.
pub fn start(
    rt: &tokio::runtime::Runtime,
) -> (
    Remote,
    String,
    Arc<Mutex<Vec<mdm_ipc::Command>>>,
    tempfile::TempDir,
) {
    start_answering(rt, Arc::new(|_: &mdm_ipc::Command| None))
}

/// [`start`], the stand-in app answering as `answers` says first.
pub fn start_answering(
    rt: &tokio::runtime::Runtime,
    answers: Answers,
) -> (
    Remote,
    String,
    Arc<Mutex<Vec<mdm_ipc::Command>>>,
    tempfile::TempDir,
) {
    let dir = tempfile::tempdir().unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<mdm_ipc::Incoming>();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        while let Ok(inc) = rx.recv() {
            let answer = answers(&inc.cmd).unwrap_or_else(|| {
                serde_json::json!({
                    "seen": inc.cmd.query.clone().or(inc.cmd.action.clone()).or(inc.cmd.url.clone()),
                    "remote": inc.cmd.remote,
                    "quality": inc.cmd.video_quality,
                })
                .to_string()
            });
            log.lock().unwrap().push(inc.cmd);
            if let Some(r) = inc.reply {
                let _ = r.send(answer);
            }
        }
    });
    let sink = mdm_ipc::Sink::new(tx, Arc::new(|| {}));
    let texts: mdm_remote::Texts = Arc::new(|lang: &str| mdm_remote::PageTexts {
        lang: if lang.starts_with("de") {
            "de".into()
        } else {
            "en".into()
        },
        rtl: false,
        texts: [("Pair".to_owned(), "Koppeln".to_owned())].into(),
    });
    let remote = Remote::new(rt.handle().clone(), dir.path().join("remote"), sink, texts);
    remote.apply(Config {
        on: true,
        port: 0,
        listen: "127.0.0.1".into(),
        hosts: vec!["mdm.example".into()],
    });
    let Status::Listening(addrs) = remote.status() else {
        panic!("not listening: {:?}", remote.status());
    };
    assert_eq!(addrs.len(), 1);
    assert!(addrs[0].ip().is_loopback());
    let base = format!("https://127.0.0.1:{}/", addrs[0].port());
    (remote, base, seen, dir)
}

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap()
}

/// A paired device's token (`remote` showing a code, the device typing it).
pub async fn paired(remote: &Remote, base: &str, c: &reqwest::Client) -> String {
    let code = remote.start_pairing();
    tokio::time::sleep(mdm_remote::pairing::PACE).await;
    let r = c
        .post(format!("{base}api/pair"))
        .json(&serde_json::json!({ "code": code, "name": "Test phone" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let body: serde_json::Value = r.json().await.unwrap();
    body["token"].as_str().unwrap().to_owned()
}
