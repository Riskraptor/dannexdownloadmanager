//! LAN Boost end to end: two computers (each its own data folder, its own listener on
//! 127.0.0.1, discovery between them on 127.0.0.1) paired through the real pairing, the lab
//! server as a slow internet, downloads through the real engine; every file checked byte for
//! byte. `cargo test -p mdm-lan --test e2e -- --nocapture` prints what each case measured.

mod common;

use std::time::Duration;

use common::*;

const MB: u64 = 1 << 20;

/// What the internet is in these tests: 512 KB/s per connection (8 connections: 4 MB/s).
const INTERNET: &str = "rate=512K";

/// (a) A computer gets a file another one finished from it, at the local network's speed; the
/// internet only answers the comparison's samples.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_second_computer_gets_a_finished_file_from_the_first() {
    let (a, b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    let net = lab(INTERNET).await;
    let url = file(&net, "16M", "big.iso", 61, "");
    let a_dest = a.downloads().join("big.iso");
    let da = finish(start(&a, &url, &a_dest), |_| {}).await;
    da.result.unwrap();
    assert_content(&a_dest, 61, 16 * MB);
    a.lan.set_catalog(vec![finished(
        &a_dest,
        &url,
        16 * MB,
        Some(sha256(&a_dest)),
    )]);
    net.clear_log();
    let b_dest = b.downloads().join("big.iso");
    let mut shown = None;
    let db = finish(start(&b, &url, &b_dest), |s| {
        if let Some(live) = s.file.as_deref().and_then(mdm_engine::sources::live::of) {
            shown.get_or_insert(live);
        }
    })
    .await;
    db.result.unwrap_or_else(|e| panic!("{e}: {:?}", db.events));
    assert_content(&b_dest, 61, 16 * MB);
    tokio::time::timeout(Duration::from_secs(10), net.settled())
        .await
        .unwrap();
    let internet = sent(&net.log());
    println!(
        "(a) after: alone {:.2} s, with LAN Boost {:.2} s; internet {} KiB of 16 MiB",
        da.took.as_secs_f64(),
        db.took.as_secs_f64(),
        internet >> 10
    );
    assert!(
        has(&db.events, "Also downloading from LIVING-ROOM-PC"),
        "{:?}",
        db.events
    );
    let live = shown.expect("the progress window shows the computer");
    assert_eq!(live.peers, vec!["LIVING-ROOM-PC".to_owned()]);
    assert!(internet < 4 * MB, "most came over the LAN: {internet}");
    assert!(db.took < da.took / 2, "{:?} vs {:?}", db.took, da.took);
    assert!(
        has(&db.events, "matches the other computer's copy"),
        "{:?}",
        db.events
    );
}

/// (b) Two computers on the same file at once: the second gets what the first has, and new
/// parts as they come; the internet sends less than the file twice.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_computers_at_once_share_the_work() {
    let (a, b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    let net = lab(INTERNET).await;
    let url = file(&net, "16M", "same.iso", 62, "");
    let (a_dest, b_dest) = (
        a.downloads().join("same.iso"),
        b.downloads().join("same.iso"),
    );
    a.lan.set_catalog(vec![running(&a_dest, &url, 16 * MB)]);
    b.lan.set_catalog(vec![running(&b_dest, &url, 16 * MB)]);
    let dl_a = start(&a, &url, &a_dest);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let dl_b = start(&b, &url, &b_dest);
    let (da, db) = tokio::join!(finish(dl_a, |_| {}), finish(dl_b, |_| {}));
    da.result
        .unwrap_or_else(|e| panic!("A: {e}: {:?}", da.events));
    db.result
        .unwrap_or_else(|e| panic!("B: {e}: {:?}", db.events));
    assert_content(&a_dest, 62, 16 * MB);
    assert_content(&b_dest, 62, 16 * MB);
    tokio::time::timeout(Duration::from_secs(10), net.settled())
        .await
        .unwrap();
    let internet = sent(&net.log());
    println!(
        "(b) at once: A {:.2} s, B {:.2} s (started 1.5 s later); internet {:.1} MiB for 2 × 16 MiB",
        da.took.as_secs_f64(),
        db.took.as_secs_f64(),
        internet as f64 / MB as f64
    );
    if std::env::var_os("LAN_EVENTS").is_some() {
        println!("A: {:#?}\nB: {:#?}", da.events, db.events);
    }
    assert!(
        has(&db.events, "Also downloading from LIVING-ROOM-PC"),
        "{:?}",
        db.events
    );
    assert!(internet < 30 * MB, "less than twice the file: {internet}");
}

/// (c) A computer whose copy is damaged (its bytes no longer what its hash says) is caught:
/// at the comparison, by the end's spot checks or by its own SHA-256; what it sent comes again
/// from the internet, and the file is right.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lying_computer_is_caught() {
    let (a, b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    let net = lab(INTERNET).await;
    let url = file(&net, "8M", "liar.iso", 63, "");
    let a_dest = a.downloads().join("liar.iso");
    finish(start(&a, &url, &a_dest), |_| {})
        .await
        .result
        .unwrap();
    let honest = sha256(&a_dest);
    // A megabyte in the middle damaged after its hash was read.
    let mut data = std::fs::read(&a_dest).unwrap();
    for x in &mut data[(3 * MB) as usize..(4 * MB) as usize] {
        *x ^= 0x5a;
    }
    std::fs::write(&a_dest, &data).unwrap();
    a.lan
        .set_catalog(vec![finished(&a_dest, &url, 8 * MB, Some(honest))]);
    let b_dest = b.downloads().join("liar.iso");
    let db = finish(start(&b, &url, &b_dest), |_| {}).await;
    db.result.unwrap_or_else(|e| panic!("{e}: {:?}", db.events));
    assert_content(&b_dest, 63, 8 * MB);
    let caught = [
        "it has another file",
        "its bytes differ from the main server's",
        "differs from the other computer's copy",
    ];
    let how = caught.iter().find(|c| has(&db.events, c));
    println!(
        "(c) lying: caught by \"{}\"; the file is right",
        how.unwrap_or(&"?")
    );
    assert!(how.is_some(), "{:?}", db.events);
}

/// (d) The computer a download takes parts from goes away midway (its download stopped, LAN
/// Boost off): the download goes on from the internet and finishes, right.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_computer_that_goes_away_midway_is_left_out() {
    let (a, b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    let net = lab(INTERNET).await;
    let url = file(&net, "16M", "gone.iso", 64, "");
    let (a_dest, b_dest) = (
        a.downloads().join("gone.iso"),
        b.downloads().join("gone.iso"),
    );
    a.lan.set_catalog(vec![running(&a_dest, &url, 16 * MB)]);
    let dl_a = start(&a, &url, &a_dest);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let dl_b = start(&b, &url, &b_dest);
    let watch = async {
        // Once B takes parts from A: A stops, and is gone from the network.
        loop {
            let s = dl_b.snapshot();
            if s.events
                .iter()
                .any(|e| e.text.contains("Also downloading from"))
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        dl_a.cancel();
        a.off();
    };
    tokio::time::timeout(Duration::from_secs(30), watch)
        .await
        .expect("B never took parts from A");
    let db = finish(dl_b, |_| {}).await;
    db.result.unwrap_or_else(|e| panic!("{e}: {:?}", db.events));
    assert_content(&b_dest, 64, 16 * MB);
    let noticed = has(&db.events, "not used for the rest of this download");
    println!(
        "(d) gone midway: B finished in {:.2} s, the rest from the internet ({})",
        db.took.as_secs_f64(),
        if noticed {
            "the computer left out"
        } else {
            "its parts were all taken before it went"
        }
    );
    assert!(
        has(&db.events, "Also downloading from LIVING-ROOM-PC"),
        "{:?}",
        db.events
    );
    assert!(db.took < Duration::from_secs(20), "{:?}", db.took);
}

/// Nothing for a computer that isn't paired: every LAN Boost request but pairing's is refused,
/// the list of files too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unpaired_computer_gets_nothing() {
    let (a, _b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    let mdm_remote::Status::Listening(addrs) = a.remote.status() else {
        panic!("A doesn't listen");
    };
    let base = format!("https://127.0.0.1:{}", addrs[0].port());
    let c = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .build()
        .unwrap();
    let find = serde_json::json!({ "url": "http://x.test/f", "size": 1 });
    for (req, what) in [
        (c.post(format!("{base}/lan/find")).json(&find), "find"),
        (
            c.post(format!("{base}/lan/find"))
                .header(
                    "authorization",
                    format!("DDM-Peer {} {}", "ab".repeat(16), "00".repeat(32)),
                )
                .json(&find),
            "find with a made-up token",
        ),
        (c.get(format!("{base}/lan/have/00")), "have"),
        (c.get(format!("{base}/lan/file/00")), "file"),
    ] {
        let r = req.send().await.unwrap();
        assert_eq!(r.status(), 401, "{what}");
    }
    // Pairing only while the Pair window is open.
    let r = c
        .post(format!("{base}/lan/pair/hello"))
        .json(&serde_json::json!({ "id": "cd".repeat(16), "name": "x", "commit": "00".repeat(32), "port": 1 }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    // The phone page isn't served while the remote control is off.
    let r = c.get(format!("{base}/")).send().await.unwrap();
    assert_eq!(r.status(), 404);
}

/// A pairing is kept: the same DDM after a restart (its data folder read again) still knows the
/// other, under the same id of its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pairing_is_kept_across_a_restart() {
    let (a, b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    let again = mdm_lan::Lan::new(
        tokio::runtime::Handle::current(),
        a.dir.path().join("lan"),
        a.remote.clone(),
    );
    assert_eq!(again.id(), a.lan.id());
    let peers = again.peers();
    assert_eq!(peers.len(), 1);
    assert_eq!(
        (peers[0].id.as_str(), peers[0].name.as_str()),
        (b.lan.id().as_str(), "WORK-PC")
    );
}
