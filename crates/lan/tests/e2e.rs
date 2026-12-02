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
    // Pairing with the Pair window closed: the person will be asked (a prompt), and nothing
    // shows on the screen before the code is there (the reveal), nor is anything given but
    // what any pairing begins with.
    tokio::time::sleep(mdm_lan::HELLO_EVERY).await;
    let r = c
        .post(format!("{base}/lan/pair/hello"))
        .json(&serde_json::json!({ "id": "cd".repeat(16), "name": "x", "commit": "00".repeat(32), "port": 1 }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let body: serde_json::Value = r.json().await.unwrap();
    assert_eq!(body["asked"], true);
    assert!(a.lan.request().is_none(), "no prompt before the code");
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
        None,
    );
    assert_eq!(again.id(), a.lan.id());
    let peers = again.peers();
    assert_eq!(peers.len(), 1);
    assert_eq!(
        (peers[0].id.as_str(), peers[0].name.as_str()),
        (b.lan.id().as_str(), "WORK-PC")
    );
}

/// A client that takes any certificate (as an initiator's pairing connection does).
fn any_cert() -> reqwest::Client {
    reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .build()
        .unwrap()
}

fn base_of(m: &Machine) -> String {
    let mdm_remote::Status::Listening(addrs) = m.remote.status() else {
        panic!("not listening");
    };
    format!("https://127.0.0.1:{}", addrs[0].port())
}

/// A certificate authority as DDM makes one.
fn a_ca(name: &str) -> Vec<u8> {
    let mut p = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    p.distinguished_name
        .push(rcgen::DnType::CommonName, name.to_owned());
    p.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Constrained(1));
    let key = rcgen::KeyPair::generate().unwrap();
    p.self_signed(&key).unwrap().der().to_vec()
}

/// Finding: SAS grinding. A device in the middle that has seen the responder's key and authority
/// can't swap in another authority (to try codes until they match): the commitment it had to
/// send first covers its authority, and the responder refuses the reveal (and holds its address
/// back).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_authority_changed_after_the_commitment_is_refused() {
    use base64::Engine as _;
    use mdm_lan::pair::protocol::{Ephemeral, Side, commitment};
    let a = Machine::new("LIVING-ROOM-PC", free_udp(), Vec::new());
    a.lan.open_pairing();
    let base = base_of(&a);
    let c = any_cert();
    let b64 = base64::engine::general_purpose::STANDARD;
    let id = "ab".repeat(16);
    let (ca_committed, ca_swapped) = (a_ca("M"), a_ca("M2"));
    let eph = Ephemeral::new();
    let nonce = [5u8; 16];
    let commit = commitment(
        &Side {
            id: &id,
            name: "WORK-PC",
            key: eph.public(),
            ca: &ca_committed,
        },
        &nonce,
    );
    let hello = |commit: [u8; 32]| {
        c.post(format!("{base}/lan/pair/hello"))
            .json(&serde_json::json!({
                "id": id, "name": "WORK-PC", "commit": hex::encode(commit), "port": 9,
            }))
            .send()
    };
    let r = hello(commit).await.unwrap();
    assert_eq!(r.status(), 200);
    let back: serde_json::Value = r.json().await.unwrap();
    // The responder's authority comes with its key, before anything is revealed.
    assert!(back["ca"].as_str().is_some_and(|s| !s.is_empty()), "{back}");
    let reveal = |ca: &[u8]| {
        c.post(format!("{base}/lan/pair/reveal"))
            .json(&serde_json::json!({
                "id": id, "key": hex::encode(eph.public()), "nonce": hex::encode(nonce),
                "ca": b64.encode(ca),
            }))
            .send()
    };
    let r = reveal(&ca_swapped).await.unwrap();
    assert_eq!(
        r.status(),
        403,
        "another authority than the one committed to"
    );
    assert!(matches!(a.lan.pairing(), mdm_lan::PairView::Looking(_)));
    // The same exchange revealing what it committed to goes through (once its address may say
    // hello again).
    tokio::time::sleep(mdm_lan::AFTER_BAD).await;
    a.lan.open_pairing();
    assert_eq!(hello(commit).await.unwrap().status(), 200);
    assert_eq!(reveal(&ca_committed).await.unwrap().status(), 204);
    assert!(matches!(a.lan.pairing(), mdm_lan::PairView::Code { .. }));
}

/// Finding: anyone on the network could lock the person out of pairing, a hello and a reveal
/// that doesn't hold together three times over. Such a reveal never counts (no code was shown)
/// and leaves the Pair window as it was; its address waits longer for its next hello instead.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn junk_reveals_never_lock_pairing() {
    let a = Machine::new("LIVING-ROOM-PC", free_udp(), Vec::new());
    a.lan.open_pairing();
    let base = base_of(&a);
    let c = any_cert();
    let id = "ab".repeat(16);
    let mut held = 0;
    for _ in 0..mdm_lan::pair::TRIES {
        let r = c
            .post(format!("{base}/lan/pair/hello"))
            .json(&serde_json::json!({
                "id": id, "name": "X", "commit": "11".repeat(32), "port": 9,
            }))
            .send()
            .await
            .unwrap();
        if r.status() == 429 {
            held += 1;
        } else {
            assert_eq!(r.status(), 200);
            let r = c
                .post(format!("{base}/lan/pair/reveal"))
                .json(&serde_json::json!({
                    "id": id, "key": "22".repeat(32), "nonce": "33".repeat(16), "ca": "AAAA",
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 403);
        }
        assert!(
            matches!(a.lan.pairing(), mdm_lan::PairView::Looking(_)),
            "{:?}",
            a.lan.pairing()
        );
        tokio::time::sleep(mdm_lan::HELLO_EVERY + Duration::from_millis(100)).await;
    }
    assert!(held > 0, "its address is held back after a bad reveal");
}

/// Finding: a computer whose clock is far off stopped being found, silently. Its announcements
/// still aren't taken (too far from this clock), but it is asked its time, found where it is,
/// and Options says its clock is off, until it is set right.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_clock_far_off_is_said_and_the_computer_still_found() {
    let (a, b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    let clock_off = |a: &Machine| a.lan.peers()[0].clock_off;
    assert_eq!(clock_off(&a), None);
    b.lan.shift_clock(30 * 60);
    b.lan.announce();
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while clock_off(&a) != Some(30) {
        assert!(std::time::Instant::now() < until, "{:?}", a.lan.peers());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(a.lan.peers()[0].online);
    // Set right: its next announcement is taken, and the hint goes.
    b.lan.shift_clock(0);
    b.lan.announce();
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while clock_off(&a).is_some() {
        assert!(std::time::Instant::now() < until, "{:?}", a.lan.peers());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Finding: anyone could replace or cancel a pairing under way, flood it, or send it large
/// bodies. Now: a session under way is never replaced (not even by a hello naming its own DDM's
/// id), a cancel needs the pair's key once codes are shown, an address says hello once every
/// few seconds, bodies are small, and the routes answer the local network only.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pairing_under_way_is_guarded() {
    let (ua, ub) = (free_udp(), free_udp());
    let a = Machine::new("LIVING-ROOM-PC", ua, vec![ub]);
    let b = Machine::new("WORK-PC", ub, vec![ua]);
    a.lan.open_pairing();
    b.lan.open_pairing();
    let until = std::time::Instant::now() + Duration::from_secs(10);
    let found = loop {
        if let mdm_lan::PairView::Looking(l) = b.lan.pairing()
            && let Some(f) = l.into_iter().find(|f| f.id == a.lan.id())
        {
            break f;
        }
        assert!(std::time::Instant::now() < until);
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    b.lan.pair_with(&found);
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !matches!(a.lan.pairing(), mdm_lan::PairView::Code { .. }) {
        assert!(std::time::Instant::now() < until, "{:?}", a.lan.pairing());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let base = base_of(&a);
    let c = any_cert();
    tokio::time::sleep(mdm_lan::HELLO_EVERY).await;
    // A hello naming B's own id (from the same address, after its wait): busy, B's session stays.
    let r = c
        .post(format!("{base}/lan/pair/hello"))
        .json(&serde_json::json!({
            "id": b.lan.id(), "name": "WORK-PC", "commit": "00".repeat(32), "port": 9,
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 409);
    // And again at once: too soon for this address.
    let r = c
        .post(format!("{base}/lan/pair/hello"))
        .json(&serde_json::json!({
            "id": "cd".repeat(16), "name": "X", "commit": "00".repeat(32), "port": 9,
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 429);
    // A cancel naming B without the pair's key: refused.
    let r = c
        .post(format!("{base}/lan/pair/cancel"))
        .json(&serde_json::json!({ "id": b.lan.id().to_ascii_uppercase() }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    assert!(matches!(a.lan.pairing(), mdm_lan::PairView::Code { .. }));
    // A large body: refused before it is read.
    let r = c
        .post(format!("{base}/lan/pair/confirm"))
        .header("content-type", "application/json")
        .body(format!(
            "{{\"id\":\"{}\",\"mac\":\"{}\"}}",
            b.lan.id(),
            "0".repeat(64 << 10)
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 413);
    // The codes match, and both pair: the session was never disturbed.
    a.lan.approve();
    b.lan.approve();
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !matches!(b.lan.pairing(), mdm_lan::PairView::Paired(_)) {
        assert!(std::time::Instant::now() < until, "{:?}", b.lan.pairing());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Finding: a played-back announcement could point a paired DDM at another address. An address
/// an announcement claims is believed only once that DDM answered there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_announced_address_is_believed_only_once_checked() {
    let (a, b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    let real = a.lan.address_of(&b.lan.id()).expect("known since pairing");
    // An address where nothing answers (as a played-back hello would claim).
    let nobody: std::net::SocketAddr = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap()
    };
    a.lan.hint(&b.lan.id(), nobody);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(a.lan.address_of(&b.lan.id()), Some(real), "not believed");
    // Another DDM's listener (A's own, which doesn't know B's token): not believed either.
    let a_itself: std::net::SocketAddr =
        base_of(&a).trim_start_matches("https://").parse().unwrap();
    a.lan.hint(&b.lan.id(), a_itself);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(a.lan.address_of(&b.lan.id()), Some(real));
}

/// Bytes from another computer's DDM don't count against the speed limit (it leaves room on the
/// internet line, which they never cross): a download limited to 256 KB/s takes a 16 MiB file
/// from the other computer in seconds.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_speed_limit_holds_the_internet_back_not_the_lan() {
    let (a, b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    let net = lab(INTERNET).await;
    let url = file(&net, "16M", "limited.iso", 65, "");
    let a_dest = a.downloads().join("limited.iso");
    finish(start(&a, &url, &a_dest), |_| {})
        .await
        .result
        .unwrap();
    a.lan.set_catalog(vec![finished(
        &a_dest,
        &url,
        16 * MB,
        Some(sha256(&a_dest)),
    )]);
    let b_dest = b.downloads().join("limited.iso");
    let dl = mdm_engine::Download::start(
        mdm_engine::Request {
            url: url.clone(),
            headers: Default::default(),
            dest: mdm_engine::Destination::File(b_dest.clone()),
        },
        mdm_engine::Options {
            speed_limit: Some(256 << 10),
            ..opts(&b)
        },
    );
    let d = finish(dl, |_| {}).await;
    d.result.unwrap_or_else(|e| panic!("{e}: {:?}", d.events));
    assert_content(&b_dest, 65, 16 * MB);
    println!(
        "limited to 256 KB/s: 16 MiB in {:.1} s",
        d.took.as_secs_f64()
    );
    assert!(
        d.took < Duration::from_secs(20),
        "{:?}: {:?}",
        d.took,
        d.events
    );
}

/// A torrent started on one computer finds the other at once when that one shares it: asked
/// over LAN Boost (no announcement the router could drop), its torrent port given; a torrent it
/// doesn't share, or LAN Boost off, gives none.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_torrent_finds_the_paired_computer_that_shares_it() {
    let (a, b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    let hash = "C0FFEE00C0FFEE00C0FFEE00C0FFEE00C0FFEE00";
    b.lan.set_torrents(Some(51413), [hash.to_owned()]);
    let at = a.lan.address_of(&b.lan.id()).expect("known since pairing");
    assert_eq!(
        a.lan.torrent_peers(&hash.to_lowercase()).await,
        vec![std::net::SocketAddr::new(at.ip(), 51413)]
    );
    assert!(a.lan.torrent_peers(&"ab".repeat(20)).await.is_empty());
    // Its torrent session not listening: nothing to connect to.
    b.lan.set_torrents(None, [hash.to_owned()]);
    assert!(a.lan.torrent_peers(hash).await.is_empty());
    b.lan.set_torrents(Some(51413), [hash.to_owned()]);
    a.off();
    assert!(a.lan.torrent_peers(hash).await.is_empty(), "LAN Boost off");
}
