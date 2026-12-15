//! Find subtitles end to end, on this computer: a video plays in the player (headless), D is
//! pressed and the app told which file plays; a fake OpenSubtitles finds its subtitle by the
//! file's hash; it is taken by itself, saved beside the video (where `media::subtitles_for` finds
//! it), and the player shows it at once (`sub-add`, selected).

use std::sync::Mutex;

use mdm_tools::subtitles_find::{Config, OpenSubtitles};
use tokio::io::AsyncReadExt;

use super::*;

const SRT: &str = "1\r\n00:00:00,500 --> 00:00:20,000\r\nThe dragon is gone.\r\n\r\n";

/// A fake OpenSubtitles: a search by `hash` finds one subtitle synced to the file (any other
/// search finds nothing), its download's link, the file. Every request's line, noted.
async fn fake_opensubtitles(hash: String) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let hits = Arc::new(Mutex::new(Vec::new()));
    let (h, b) = (hits.clone(), base.clone());
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let (hits, base, hash) = (h.clone(), b.clone(), hash.clone());
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&buf).into_owned();
                let line = head.lines().next().unwrap_or_default().to_owned();
                hits.lock().unwrap().push(line.clone());
                let path = line.split_whitespace().nth(1).unwrap_or_default();
                let keyed = head
                    .lines()
                    .any(|l| l.eq_ignore_ascii_case("api-key: test-key"));
                let (status, body) = if path.starts_with("/file/") {
                    (200, SRT.to_owned())
                } else if !keyed {
                    (403, "{}".to_owned())
                } else if path == format!("/subtitles?languages=en&moviehash={hash}") {
                    let item = json!({ "attributes": {
                        "language": "en", "download_count": 12, "release": "Sintel.2010.1080p",
                        "moviehash_match": true, "hearing_impaired": false,
                        "feature_details": { "feature_type": "Movie", "title": "Sintel", "year": 2010 },
                        "files": [ { "file_id": 77, "file_name": "Sintel.srt" } ],
                    }});
                    (200, json!({ "data": [item] }).to_string())
                } else if path.starts_with("/subtitles?") {
                    (200, json!({ "data": [] }).to_string())
                } else if path == "/download" {
                    (
                        200,
                        json!({ "link": format!("{base}/file/77.srt"), "remaining": 4 })
                            .to_string(),
                    )
                } else {
                    (404, "{}".to_owned())
                };
                let out = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(out.as_bytes()).await;
                let _ = s.shutdown().await;
            });
        }
    });
    (base, hits)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn subtitles_found_saved_and_shown_in_the_playing_player() {
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_test_writer()
        .try_init();
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let media_dir = dir.path().join("Sintel.2010.1080p.WEB-DL-GRP");
    std::fs::create_dir_all(&media_dir).unwrap();
    let video = media_dir.join("Sintel.2010.1080p.WEB-DL-GRP.mkv");
    encode(
        &player.exe,
        "av://lavfi:testsrc=duration=40:size=320x240:rate=25",
        &video,
        &["--ovc=mpeg4", "--of=matroska"],
    );
    let hash = mdm_tools::subtitles_find::moviehash_file(&video)
        .unwrap()
        .expect("long enough for a hash");
    let (base, hits) = fake_opensubtitles(hash).await;

    // It plays, without subtitles.
    let item = 9301;
    let plan = Plan {
        item,
        label: format!("e2e {item}"),
        entries: vec![file_entry(&video)],
        start: 0,
        torrent: None,
        remote: None,
        watch: false,
    };
    let data = dir.path().join("player-data");
    let (ipc_path, tx, task) = run(plan, &player, &data);
    let mut probe = Probe::connect(&ipc_path).await;
    probe
        .until(
            "it plays",
            "time-pos",
            Duration::from_secs(30),
            at_least(0.5),
        )
        .await;
    let tracks = probe.get("track-list").await.unwrap_or(Value::Null);
    assert!(sub_langs(&tracks, true).is_empty(), "{tracks}");
    // Its right-click menu (a player that reads DDM's menu.conf): Find subtitles is in it.
    match probe.get("menu-data").await.filter(|v| !v.is_null()) {
        Some(menu) => assert!(menu.to_string().contains("ddm-find-subs"), "{menu}"),
        None => eprintln!("this player has no menu-data: its right-click menu isn't checked"),
    }

    // D: the app is told which file plays.
    probe
        .send(&[json!("script-message"), json!("ddm-find-subs")])
        .await;
    let start = Instant::now();
    let from = loop {
        if let Some(from) = events_for(item).into_iter().find_map(|e| match e {
            Event::FindSubs { from, .. } => Some(from),
            _ => None,
        }) {
            break from;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "D was never heard"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(from, From::Disk(video.clone()));

    // Found by its hash, taken by itself, saved beside it.
    let ask = crate::subfind::Ask {
        item,
        video: crate::subfind::Video::File(video.clone()),
        playing: Some(from.clone()),
    };
    let target = crate::subfind::resolve(&ask).expect("a video");
    let cfg = Config {
        net: mdm_tools::net(mdm_engine::Proxy::None),
        gestdown: None,
        opensubtitles: Some(OpenSubtitles {
            base: base.clone(),
            key: "test-key".into(),
            user: String::new(),
            password: String::new(),
        }),
        cache: None,
        timeout: Duration::from_secs(5),
    };
    let (q, found) = crate::subfind::find(&cfg, &target, vec!["en".into()]).await;
    assert!(q.hash.is_some());
    assert!(found.clear, "{found:?}");
    assert!(found.candidates[0].hash_match);
    let prefs_dir = dir.path().join("subtitles");
    let saved = crate::subfind::take(&cfg, &q, &found.candidates[0], &video, Some(prefs_dir))
        .await
        .unwrap();
    assert_eq!(saved, media_dir.join("Sintel.2010.1080p.WEB-DL-GRP.en.srt"));
    assert!(
        std::fs::read_to_string(&saved)
            .unwrap()
            .contains("The dragon is gone.")
    );
    let files = [
        mdm_torrent::FileEntry {
            path: video.clone(),
            size: 1,
            padding: false,
        },
        mdm_torrent::FileEntry {
            path: saved.clone(),
            size: 1,
            padding: false,
        },
    ];
    assert_eq!(mdm_torrent::media::subtitles_for(0, &files), [1]);
    assert!(
        hits.lock()
            .unwrap()
            .iter()
            .any(|h| h.starts_with("POST /download"))
    );

    // Shown at once in the player playing it.
    tx.send(Order::AddSub {
        from,
        path: saved,
        lang: "en".into(),
        title: "English".into(),
        said: "Subtitles: English ✓".into(),
    })
    .unwrap();
    let tracks = probe
        .until(
            "the subtitle shown",
            "track-list",
            Duration::from_secs(15),
            |v| {
                v.as_array().into_iter().flatten().any(|t| {
                    t["type"] == "sub"
                        && t["external"] == true
                        && t["lang"] == "en"
                        && t["selected"] == true
                })
            },
        )
        .await;
    assert_eq!(sub_langs(&tracks, true), ["en"]);
    probe.send(&[json!("quit")]).await;
    let _ = tokio::time::timeout(Duration::from_secs(20), task).await;
}
