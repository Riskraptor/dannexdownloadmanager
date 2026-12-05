//! Torrent search for paired devices end to end on this computer: the routes take a paired
//! device's token only, hand the app its question (marked remote), refuse bad ones before the
//! app sees them, and turn the app's answers into their statuses (409 `search-off`, 404).

use std::sync::{Arc, Mutex};

use mdm_ipc::api::{self, SearchAnswer, SearchDetails, SearchNowAnswer, SearchResult};
use mdm_remote::{Config, Remote, Status};

mod common;
use common::{client, paired};

/// A remote control with a stand-in app that answers torrent search as DDM would: "off" is a
/// search while it is off; the hash 00…0 isn't in the index.
fn start(
    rt: &tokio::runtime::Runtime,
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
            let c = &inc.cmd;
            let err = |code: &str| {
                api::line(&api::ErrorAnswer {
                    error: code.into(),
                    code: Some(code.into()),
                })
            };
            let result = SearchResult {
                hash: "08ada5a7a6183aae1e09d831df6748d566095a10".into(),
                name: "Sintel".into(),
                size: 129_241_752,
                files: 11,
                kind: "video".into(),
                seeds: Some(40),
                peers: Some(7),
                added: 1_800_000_000,
                checked: Some(1_800_000_100),
                magnet: "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel"
                    .into(),
            };
            let answer = if let Some(q) = &c.search {
                if q.q == "off" {
                    err(api::search::OFF)
                } else {
                    api::line(&SearchAnswer {
                        results: vec![result],
                        total: 1,
                        page: q.page,
                        pages: 1,
                        indexed: 12_345,
                        crawling: true,
                        state: "crawling".into(),
                        per_hour: 640,
                    })
                }
            } else if let Some(h) = &c.search_details {
                if h.chars().all(|c| c == '0') {
                    err(api::search::NOT_FOUND)
                } else {
                    api::line(&SearchDetails {
                        torrent: result,
                        files: vec![api::SearchFile {
                            path: "Sintel/Sintel.mp4".into(),
                            size: 129_000_000,
                        }],
                        trackers: Vec::new(),
                        verified: true,
                    })
                }
            } else if c.search_now.is_some() {
                api::line(&SearchNowAnswer {
                    started: api::search::LOOK_MORE.into(),
                    hash: None,
                    minutes: Some(10),
                })
            } else if c.search_ask_on.is_some() {
                api::line(&SearchNowAnswer {
                    started: api::search::ASKED.into(),
                    hash: None,
                    minutes: None,
                })
            } else {
                "{}".into()
            };
            log.lock().unwrap().push(inc.cmd);
            if let Some(r) = inc.reply {
                let _ = r.send(answer);
            }
        }
    });
    let sink = mdm_ipc::Sink::new(tx, Arc::new(|| {}));
    let texts: mdm_remote::Texts = Arc::new(|_: &str| mdm_remote::PageTexts {
        lang: "en".into(),
        rtl: false,
        texts: Default::default(),
    });
    let remote = Remote::new(rt.handle().clone(), dir.path().join("remote"), sink, texts);
    remote.apply(Config {
        on: true,
        port: 0,
        listen: "127.0.0.1".into(),
        hosts: vec![],
    });
    let Status::Listening(addrs) = remote.status() else {
        panic!("not listening: {:?}", remote.status());
    };
    let base = format!("https://127.0.0.1:{}/", addrs[0].port());
    (remote, base, seen, dir)
}

#[test]
fn a_paired_device_searches_reads_a_torrent_and_asks_the_dht_now() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (remote, base, seen, _dir) = start(&rt);
    rt.block_on(async {
        let c = client();
        // Nothing without pairing.
        let r = c
            .get(format!("{base}api/search?q=sintel"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
        let token = paired(&remote, &base, &c).await;

        // A search, as the Search view's: the app gets the question marked remote.
        let r = c
            .get(format!(
                "{base}api/search?q=sintel&type=video&min=1000&sort=-size&page=2"
            ))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let a: SearchAnswer = r.json().await.unwrap();
        assert_eq!(a.results[0].name, "Sintel");
        assert!(a.results[0].magnet.starts_with("magnet:?xt=urn:btih:"));
        {
            let log = seen.lock().unwrap();
            let cmd = log.last().unwrap();
            assert!(cmd.remote);
            let q = cmd.search.as_ref().unwrap();
            assert_eq!(q.q, "sintel");
            assert_eq!(q.kind.as_deref(), Some("video"));
            assert_eq!((q.min, q.max, q.page), (Some(1000), None, 2));
            assert_eq!(q.sort.as_deref(), Some("-size"));
        }
        // Torrent search off in DDM: 409, why it is.
        let r = c
            .get(format!("{base}api/search?q=off"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 409);
        let body: serde_json::Value = r.json().await.unwrap();
        assert_eq!(body["why"], "search-off");
        // Bad questions never reach the app.
        let before = seen.lock().unwrap().len();
        for bad in ["", "?q=", "?q=x&type=films", "?q=x&sort=popularity"] {
            let r = c
                .get(format!("{base}api/search{bad}"))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 400, "{bad}");
        }
        assert_eq!(seen.lock().unwrap().len(), before);

        // A torrent's files and trackers.
        let r = c
            .get(format!(
                "{base}api/search/08ADA5A7A6183AAE1E09D831DF6748D566095A10"
            ))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let d: SearchDetails = r.json().await.unwrap();
        assert_eq!(d.files[0].path, "Sintel/Sintel.mp4");
        assert!(d.trackers.is_empty());
        assert_eq!(
            seen.lock()
                .unwrap()
                .last()
                .unwrap()
                .search_details
                .as_deref(),
            Some("08ada5a7a6183aae1e09d831df6748d566095a10"),
            "lower case for the app"
        );
        let r = c
            .get(format!("{base}api/search/{}", "0".repeat(40)))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 404);
        let r = c
            .get(format!("{base}api/search/not-a-hash"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 400);

        // Asking the DHT now.
        let r = c
            .post(format!("{base}api/search/now"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "q": "big buck bunny" }))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let n: SearchNowAnswer = r.json().await.unwrap();
        assert_eq!(
            (n.started.as_str(), n.minutes),
            (api::search::LOOK_MORE, Some(10))
        );
        assert_eq!(
            seen.lock().unwrap().last().unwrap().search_now.as_deref(),
            Some("big buck bunny")
        );

        // Asking for search to be turned on: the app hears it with the phone's name and asks
        // the person; nothing is turned on from the request itself.
        let r = c
            .post(format!("{base}api/search/ask-on"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let n: SearchNowAnswer = r.json().await.unwrap();
        assert_eq!(n.started, api::search::ASKED);
        let asked = seen.lock().unwrap().last().unwrap().clone();
        assert!(asked.remote);
        assert!(
            asked
                .search_ask_on
                .as_deref()
                .is_some_and(|name| !name.is_empty()),
            "{asked:?}"
        );
        // Not without pairing.
        let r = c
            .post(format!("{base}api/search/ask-on"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
    });
    remote.stop();
}

/// A phone typing fast: the app answers one search of a device at a time; one still waiting
/// when a newer one comes is answered 503 `superseded` and never reaches the app; a phone's
/// numbers put a search that arrived late behind the newer one; another device isn't held up.
#[test]
fn a_devices_searches_go_one_at_a_time_and_the_newest_wins() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    // A slow index: each search takes 700 ms.
    let answers: common::Answers = Arc::new(|c: &mdm_ipc::Command| {
        let q = c.search.as_ref()?;
        std::thread::sleep(std::time::Duration::from_millis(700));
        Some(api::line(&SearchAnswer {
            results: Vec::new(),
            total: 0,
            page: q.page,
            pages: 0,
            indexed: 1,
            crawling: false,
            state: "off".into(),
            per_hour: 0,
        }))
    });
    let (remote, base, seen, _dir) = common::start_answering(&rt, answers);
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let ask = |q: &'static str, n: Option<u64>| {
            let (c, base, token) = (c.clone(), base.clone(), token.clone());
            async move {
                let n = n.map(|n| format!("&n={n}")).unwrap_or_default();
                let r = c
                    .get(format!("{base}api/search?q={q}{n}"))
                    .bearer_auth(&token)
                    .send()
                    .await
                    .unwrap();
                let status = r.status().as_u16();
                let body: serde_json::Value = r.json().await.unwrap();
                (status, body)
            }
        };
        let pause = || tokio::time::sleep(std::time::Duration::from_millis(150));
        // "ub" goes to the app; "ubu" waits; "ubun" replaces it.
        let first = tokio::spawn(ask("ub", None));
        pause().await;
        let second = tokio::spawn(ask("ubu", None));
        pause().await;
        let third = tokio::spawn(ask("ubun", None));
        let (s1, _) = first.await.unwrap();
        let (s2, b2) = second.await.unwrap();
        let (s3, _) = third.await.unwrap();
        assert_eq!((s1, s3), (200, 200));
        assert_eq!(s2, 503);
        assert_eq!(b2["code"], api::search::SUPERSEDED);
        let searched: Vec<String> = seen
            .lock()
            .unwrap()
            .iter()
            .filter_map(|c| c.search.as_ref().map(|q| q.q.clone()))
            .collect();
        assert_eq!(searched, ["ub", "ubun"]);

        // Numbered: 12 waits behind 10; 11, arriving after 12, is turned away at once and 12
        // keeps its place.
        let first = tokio::spawn(ask("deb", Some(10)));
        pause().await;
        let newer = tokio::spawn(ask("debian", Some(12)));
        pause().await;
        let (late, body) = ask("debi", Some(11)).await;
        assert_eq!(late, 503);
        assert_eq!(body["code"], api::search::SUPERSEDED);
        assert_eq!(first.await.unwrap().0, 200);
        assert_eq!(newer.await.unwrap().0, 200);
        let searched: Vec<String> = seen
            .lock()
            .unwrap()
            .iter()
            .filter_map(|c| c.search.as_ref().map(|q| q.q.clone()))
            .collect();
        assert_eq!(searched, ["ub", "ubun", "deb", "debian"]);
    });
    remote.stop();
}
