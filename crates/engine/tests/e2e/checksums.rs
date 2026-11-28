//! Checksums: a known one verified, a wrong one failing, a Metalink mirror rescuing; the event log.

use super::*;

/// The SHA-256 of generated content `seed` of `size` bytes.
fn sha256_of(seed: u64, size: usize) -> mdm_engine::verify::Hash {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("want");
    let mut want = vec![0; size];
    content::fill(seed, 0, &mut want);
    std::fs::write(&p, &want).unwrap();
    let algo = mdm_engine::verify::Algo::Sha256;
    mdm_engine::verify::Hash {
        algo,
        value: mdm_engine::verify::digest(&p, algo).unwrap(),
    }
}

#[tokio::test]
async fn a_known_checksum_is_verified() {
    let s = server("").await;
    let opts = Options {
        checksum: Some(sha256_of(27, 1 << 20)),
        ..fast_opts()
    };
    let (_, size) = fetch(&s, "/gen/1M/ok.bin?seed=27", 27, opts).await;
    assert_eq!(size, 1 << 20);
}

#[tokio::test]
async fn a_verified_metalink_mirror_rescues_an_unreachable_primary() {
    let mirror = server("").await;
    // Reserve then release a loopback port: a connection there is refused immediately, while
    // the mirror is the lab server.  This exercises first-byte failover rather than a retry of
    // the primary URL.
    let dead = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_port = dead.local_addr().unwrap().port();
    drop(dead);
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: format!("http://127.0.0.1:{dead_port}/gen/1M/app.bin?seed=83")
            .parse()
            .unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let mirror_url = mirror.url("/gen/1M/app.bin?seed=83").parse().unwrap();
    let opts = Options {
        mirrors: vec![mirror_url],
        checksum: Some(sha256_of(83, 1 << 20)),
        ..fast_opts()
    };
    let dl = Download::start(req, opts);
    let out = dl.wait().await.expect("the mirror completes the download");
    let mut want = vec![0; 1 << 20];
    content::fill(83, 0, &mut want);
    assert_eq!(std::fs::read(&out.path).unwrap(), want);
    tokio::time::timeout(SETTLE, mirror.settled())
        .await
        .expect("the mirror's response closes");
    assert!(
        !mirror.log().is_empty(),
        "the mirror receives the fallback download"
    );
}

#[tokio::test]
async fn a_wrong_checksum_fails_and_keeps_the_data() {
    let s = server("").await;
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/1M/bad.bin?seed=28").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let opts = Options {
        checksum: Some(sha256_of(99, 1 << 20)),
        ..fast_opts()
    };
    let err = Download::start(req, opts).wait().await.unwrap_err();
    assert!(
        matches!(err, mdm_engine::Error::ChecksumMismatch("SHA-256")),
        "{err}"
    );
    assert!(
        dir.path().join("bad.bin.ddm.part").exists(),
        "the data is kept"
    );
    assert!(!dir.path().join("bad.bin").exists());
}

#[tokio::test]
async fn the_event_log_tells_what_happened() {
    // Every response is cut after 300 KiB, so a retry is certain (#123). Cutting only every
    // third request left it to timing: on a busy machine that request could be a part under
    // 300 KiB, be taken over before it got there, or be cut after its part was already done,
    // and the download then had nothing to retry.
    let s = server("rate=8M&drop_after=300K").await;
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/4M/log.bin?seed=29").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let dl = Download::start(req, fast_opts());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let snap = loop {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let snap = dl.snapshot();
        if snap.state == mdm_engine::download::State::Done {
            break snap;
        }
        assert!(std::time::Instant::now() < deadline, "never finished");
    };
    let texts: Vec<&str> = snap.events.iter().map(|e| e.text.as_str()).collect();
    assert!(texts[0].starts_with("Connected to 127.0.0.1"), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("retrying")), "{texts:?}");
    assert!(texts.last().unwrap().starts_with("Complete"), "{texts:?}");
    assert!(snap.events.windows(2).all(|w| w[0].seq < w[1].seq));
}
