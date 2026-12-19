//! The stream's file written while its pieces come (`pieces/run/joined.rs`).

use super::*;

/// The stream's file is written while its pieces come, each of them on the disk once: a run cut
/// off leaves the beginning of the video in it, the next goes on behind that, and nothing is
/// copied once more at the end.
#[test]
fn the_file_is_written_as_its_pieces_come() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let base = url::Url::parse(&lab.url("/tube/grows/video.m3u8")).unwrap();
    let pieces: Vec<mdm_tools::pieces::Piece> = (0..40)
        .map(|i| mdm_tools::pieces::Piece {
            url: base
                .join(&format!("s_{i}.ts?pieces=40&ext=ts&slow_ms=60"))
                .unwrap(),
            range: None,
            key: None,
            ms: None,
        })
        .collect();
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("Grows.ts");
    let shared = Arc::new(mdm_tools::pieces::Shared::default());
    let cancel = tokio_util::sync::CancellationToken::new();
    let run = |shared: &Arc<mdm_tools::pieces::Shared>, cancel: &_| {
        rt.spawn(mdm_tools::pieces::download(mdm_tools::pieces::Job {
            pieces: pieces.clone(),
            path: path.clone(),
            headers: Default::default(),
            cookie_host: None,
            browser: None,
            opts: engine(&rt, 2).opts,
            limiter: Arc::new(mdm_engine::limiter::Limiter::new(None)),
            cancel: tokio_util::sync::CancellationToken::clone(cancel),
            shared: shared.clone(),
            relist: Arc::new(|| Err("no list".into())),
            reread: None,
            source: None,
            patience: Duration::from_secs(5),
            // Two pieces and a little.
            batch: 2 * 188 * 32 + 1,
        }))
    };
    let first = run(&shared, &cancel);
    let end = Instant::now() + Duration::from_secs(30);
    while shared.downloaded() < 15 * 188 * 32 {
        assert!(Instant::now() < end, "no pieces came");
        std::thread::sleep(Duration::from_millis(10));
    }
    cancel.cancel();
    let ended = rt.block_on(first).unwrap();
    assert!(
        matches!(ended, mdm_tools::pieces::Ended::Stopped),
        "{ended:?}"
    );
    let dir = mdm_tools::pieces::folder(&path);
    let whole = plain_tube(&rt, &lab, "grows", 40);
    let there = std::fs::read(dir.join("joined")).unwrap();
    assert!(there.len() > 5 * 188 * 32, "{} bytes", there.len());
    assert!(whole.starts_with(&there), "the video's beginning");
    assert!(!dir.join("000000").exists(), "the first piece, once");
    let asked = requests(&lab, "/tube/grows/s_0.ts").len();
    let shared = Arc::new(mdm_tools::pieces::Shared::default());
    let ended = rt.block_on(run(&shared, &Default::default())).unwrap();
    assert!(
        matches!(ended, mdm_tools::pieces::Ended::Done(n) if n == whole.len() as u64),
        "{ended:?}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), whole);
    assert!(!dir.exists());
    assert_eq!(
        requests(&lab, "/tube/grows/s_0.ts").len(),
        asked,
        "the first piece isn't asked for again"
    );
}
