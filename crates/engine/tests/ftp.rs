//! End-to-end over FTP and FTPS: the engine downloads from the lab FTP server and the file is
//! verified byte for byte against the generator.

use std::time::Duration;

use mdm_engine::{Destination, Download, Error, Options, Request};
use mdm_labserver::content;
use mdm_labserver::ftp::{FtpConfig, FtpServer, FtpTls};
use reqwest::header::{AUTHORIZATION, HeaderMap};

async fn server(config: FtpConfig) -> FtpServer {
    FtpServer::start("127.0.0.1:0".parse().unwrap(), config)
        .await
        .unwrap()
}

/// Fast retries; an FTPS server's test CA trusted and `localhost` at the server's address.
fn opts(s: &FtpServer) -> Options {
    Options {
        retry_delay: Duration::from_millis(50),
        extra_roots: s.ca_der().into_iter().collect(),
        hosts: vec![("localhost".into(), vec!["127.0.0.1".parse().unwrap()])],
        ..Options::default()
    }
}

fn request(url: String, headers: HeaderMap, dir: &std::path::Path) -> Request {
    Request {
        url: url.parse().unwrap(),
        headers,
        dest: Destination::Dir(dir.to_owned()),
    }
}

/// The file at `path` downloaded whole and right; its size.
async fn fetch(s: &FtpServer, path: &str, seed: u64, opts: Options, headers: HeaderMap) -> u64 {
    let dir = tempfile::tempdir().unwrap();
    let out = Download::start(request(s.url(path), headers, dir.path()), opts)
        .wait()
        .await
        .expect("download succeeds");
    check(&out.path, seed);
    out.size
}

fn check(path: &std::path::Path, seed: u64) {
    let data = std::fs::read(path).unwrap();
    let mut want = vec![0; data.len()];
    content::fill(seed, 0, &mut want);
    assert!(data == want, "content mismatch");
}

/// At 1 MB/s a session, the file lasts long enough for the connections to open even on a busy
/// machine (at 2 MB/s, it once finished on fewer than four while other builds ran).
#[tokio::test]
async fn a_file_comes_over_several_connections() {
    let s = server(FtpConfig {
        rate: Some(1 << 20),
        ..FtpConfig::default()
    })
    .await;
    let size = fetch(&s, "/gen/4M/s3/a.bin", 3, opts(&s), HeaderMap::new()).await;
    assert_eq!(size, 4 << 20);
    assert!(s.peak_transfers() >= 4, "parallel: {}", s.peak_transfers());
}

#[tokio::test]
async fn sessions_are_reused_between_parts() {
    // Every other session is slow: the fast ones finish early and take over the rest of the
    // slow ones' parts, on the sessions they already have (no new connect and login).
    let s = server(FtpConfig {
        rate: Some(4 << 20),
        slow_every: Some(2),
        slow_rate: 512 << 10,
        ..FtpConfig::default()
    })
    .await;
    let o = Options {
        max_connections: 4,
        ..opts(&s)
    };
    fetch(&s, "/gen/8M/s2/z.bin", 2, o, HeaderMap::new()).await;
    assert!(
        s.transfers() > s.sessions(),
        "{} sessions for {} transfers",
        s.sessions(),
        s.transfers()
    );
}

#[tokio::test]
async fn active_mode_works_too() {
    let s = server(FtpConfig {
        rate: Some(4 << 20),
        ..FtpConfig::default()
    })
    .await;
    let o = Options {
        ftp_passive: false,
        ..opts(&s)
    };
    assert_eq!(
        fetch(&s, "/gen/1M/s4/b.bin", 4, o, HeaderMap::new()).await,
        1 << 20
    );
}

#[tokio::test]
async fn the_login_comes_from_the_address_or_the_authorization_header() {
    let s = server(FtpConfig {
        login: Some(("ann".into(), "p@ss".into())),
        ..FtpConfig::default()
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let url = s
        .url("/gen/256K/c.bin")
        .replace("ftp://", "ftp://ann:p%40ss@");
    let out = Download::start(request(url, HeaderMap::new(), dir.path()), opts(&s))
        .wait()
        .await
        .expect("logged in from the address");
    check(&out.path, 0);
    // "Use authorization" / Sites Logins arrive as a Basic header.
    let mut h = HeaderMap::new();
    h.insert(AUTHORIZATION, "Basic YW5uOnBAc3M=".parse().unwrap()); // ann:p@ss
    fetch(&s, "/gen/256K/d.bin", 0, opts(&s), h).await;
    // A wrong login fails at once, without retrying.
    let started = std::time::Instant::now();
    let err = Download::start(
        request(s.url("/gen/256K/e.bin"), HeaderMap::new(), dir.path()),
        opts(&s),
    )
    .wait()
    .await
    .unwrap_err();
    assert!(matches!(err, Error::FtpReply { code: 530, .. }), "{err}");
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn a_missing_file_says_so() {
    let s = server(FtpConfig::default()).await;
    let dir = tempfile::tempdir().unwrap();
    let err = Download::start(
        request(s.url("/nothing/here.bin"), HeaderMap::new(), dir.path()),
        opts(&s),
    )
    .wait()
    .await
    .unwrap_err();
    assert!(matches!(err, Error::FtpReply { code: 550, .. }), "{err}");
}

#[tokio::test]
async fn transfers_cut_short_are_continued() {
    let s = server(FtpConfig {
        cut: Some(200 << 10),
        ..FtpConfig::default()
    })
    .await;
    assert_eq!(
        fetch(&s, "/gen/2M/s5/f.bin", 5, opts(&s), HeaderMap::new()).await,
        2 << 20
    );
}

/// Slow enough that the download asks for more sessions than the server allows before it ends
/// (as above).
#[tokio::test]
async fn a_connection_limit_is_respected() {
    let s = server(FtpConfig {
        max_sessions: Some(2),
        rate: Some(1 << 20),
        ..FtpConfig::default()
    })
    .await;
    assert_eq!(
        fetch(&s, "/gen/2M/s6/g.bin", 6, opts(&s), HeaderMap::new()).await,
        2 << 20
    );
    assert!(s.refused() > 0, "the limit was hit");
}

#[tokio::test]
async fn a_server_without_rest_sends_the_file_on_one_connection() {
    let s = server(FtpConfig {
        rest: false,
        rate: Some(4 << 20),
        ..FtpConfig::default()
    })
    .await;
    assert_eq!(
        fetch(&s, "/gen/1M/s8/h.bin", 8, opts(&s), HeaderMap::new()).await,
        1 << 20
    );
}

/// A server that never says a file's size (no SIZE, no REST) and cuts every transfer off (426):
/// the download never ends as complete with what came before the cut. Its data connection
/// closing looks like an end; the server's word on its control connection says it wasn't.
#[tokio::test]
async fn a_transfer_cut_off_without_a_size_is_never_complete() {
    let s = server(FtpConfig {
        rest: false,
        size: false,
        cut: Some(300 << 10),
        ..FtpConfig::default()
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let mut o = opts(&s);
    o.max_retries = 2;
    let out = tokio::time::timeout(
        Duration::from_secs(60),
        Download::start(
            request(s.url("/gen/1M/s9/cut.bin"), HeaderMap::new(), dir.path()),
            o,
        )
        .wait(),
    )
    .await
    .expect("it ends");
    assert!(
        out.is_err(),
        "a cut-off transfer reported complete: {out:?}"
    );
    // And whole when nothing cuts it: no SIZE, the server's 226 is the end.
    let s = server(FtpConfig {
        rest: false,
        size: false,
        ..FtpConfig::default()
    })
    .await;
    assert_eq!(
        fetch(&s, "/gen/1M/s9/whole.bin", 9, opts(&s), HeaderMap::new()).await,
        1 << 20
    );
}

/// Start a download of `path`, stop it once some data is on disk: the state file.
async fn paused(s: &FtpServer, path: &str, dir: &std::path::Path) -> std::path::PathBuf {
    let o = Options {
        save_interval: Duration::from_millis(100),
        ..opts(s)
    };
    let dl = Download::start(request(s.url(path), HeaderMap::new(), dir), o);
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let file = loop {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let snap = dl.snapshot();
        if let Some(f) = snap.file.filter(|_| snap.downloaded > 0) {
            break f;
        }
        assert!(std::time::Instant::now() < deadline, "never started");
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    dl.cancel();
    let r = dl.wait().await;
    assert!(matches!(r, Err(Error::Cancelled)), "{r:?}");
    mdm_engine::state::state_path(&file)
}

#[tokio::test]
async fn pause_and_resume_continues_where_it_stopped() {
    let s = server(FtpConfig {
        rate: Some(256 << 10),
        ..FtpConfig::default()
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let state = paused(&s, "/gen/4M/s9/r.bin", dir.path()).await;
    let saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    assert!(saved.downloaded() > 0 && saved.downloaded() < 4 << 20);
    assert!(saved.validators.last_modified.is_some(), "MDTM kept");
    let out = Download::resume(state.clone(), HeaderMap::new(), opts(&s))
        .unwrap()
        .wait()
        .await
        .expect("resumed");
    check(&out.path, 9);
    assert!(!state.exists());
}

#[tokio::test]
async fn resume_detects_a_changed_file() {
    let s = server(FtpConfig {
        rate: Some(256 << 10),
        ..FtpConfig::default()
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let state = paused(&s, "/gen/4M/s10/x.bin", dir.path()).await;
    s.set_modified("20261001090000");
    let err = Download::resume(state.clone(), HeaderMap::new(), opts(&s))
        .unwrap()
        .wait()
        .await
        .unwrap_err();
    assert!(matches!(err, Error::FileChanged), "{err}");
    // Unless modification times are to be ignored.
    let o = Options {
        ignore_mtime: true,
        ..opts(&s)
    };
    let out = Download::resume(state, HeaderMap::new(), o)
        .unwrap()
        .wait()
        .await
        .expect("resumed despite the new date");
    check(&out.path, 10);
}

#[tokio::test]
async fn the_password_is_not_written_to_the_resume_state() {
    let s = server(FtpConfig {
        login: Some(("ann".into(), "secret".into())),
        rate: Some(256 << 10),
        ..FtpConfig::default()
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let url = s
        .url("/gen/4M/s11/p.bin")
        .replace("ftp://", "ftp://ann:secret@");
    let o = Options {
        save_interval: Duration::from_millis(100),
        ..opts(&s)
    };
    let dl = Download::start(request(url, HeaderMap::new(), dir.path()), o);
    let state = loop {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let snap = dl.snapshot();
        if let Some(f) = snap.file.filter(|_| snap.downloaded > 0) {
            break mdm_engine::state::state_path(&f);
        }
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    dl.cancel();
    let _ = dl.wait().await;
    let text = std::fs::read_to_string(&state).unwrap();
    assert!(!text.contains("secret"), "{text}");
    // Resumed with the login given again, as the app does.
    let mut h = HeaderMap::new();
    h.insert(AUTHORIZATION, "Basic YW5uOnNlY3JldA==".parse().unwrap()); // ann:secret
    let out = Download::resume(state, h, opts(&s))
        .unwrap()
        .wait()
        .await
        .expect("resumed with the login");
    check(&out.path, 11);
}

#[tokio::test]
async fn explicit_ftps_secures_control_and_data() {
    // 4 MiB at 2 MB/s a session: 2 s on the first one alone, long enough for others to be worth
    // their login (a small file stays on one session: the engine's `ramp`).
    let s = server(FtpConfig {
        tls: FtpTls::Explicit,
        rate: Some(2 << 20),
        ..FtpConfig::default()
    })
    .await;
    assert!(s.url("/").starts_with("ftpes://localhost:"));
    assert_eq!(
        fetch(&s, "/gen/4M/s12/t.bin", 12, opts(&s), HeaderMap::new()).await,
        4 << 20
    );
    assert!(s.peak_transfers() >= 2);
}

#[tokio::test]
async fn implicit_ftps_works() {
    let s = server(FtpConfig {
        tls: FtpTls::Implicit,
        ..FtpConfig::default()
    })
    .await;
    assert_eq!(
        fetch(&s, "/gen/512K/s13/u.bin", 13, opts(&s), HeaderMap::new()).await,
        512 << 10
    );
}

#[tokio::test]
async fn an_untrusted_certificate_is_refused() {
    let s = server(FtpConfig {
        tls: FtpTls::Explicit,
        ..FtpConfig::default()
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let o = Options {
        extra_roots: Vec::new(),
        ..opts(&s)
    };
    let err = Download::start(
        request(s.url("/gen/64K/v.bin"), HeaderMap::new(), dir.path()),
        o,
    )
    .wait()
    .await
    .unwrap_err();
    assert!(
        matches!(
            err,
            Error::Certificate {
                fault: mdm_engine::CertFault::UnknownIssuer,
                ..
            }
        ),
        "{err}"
    );
}

#[tokio::test]
async fn probe_tells_size_and_name() {
    let s = server(FtpConfig::default()).await;
    let info = mdm_engine::probe(
        s.url("/gen/300K/s1/name.iso").parse().unwrap(),
        HeaderMap::new(),
        &opts(&s),
    )
    .await
    .unwrap();
    assert_eq!(info.size, Some(300 << 10));
    assert_eq!(info.file_name, "name.iso");
}

/// A folder's address lists the files in it and in the folders inside it, by either of the two
/// lists servers give; each one's address downloads it.
#[tokio::test]
async fn a_whole_folder_is_listed() {
    let tree = [
        ("pub/read me.txt", 12),
        ("pub/iso/one.iso", 70_000),
        ("pub/iso/50% #2/two.iso", 5),
        ("other/not here.txt", 3),
    ];
    for mlsd in [false, true] {
        let s = server(FtpConfig {
            tree: tree.map(|(path, n)| (path.to_owned(), n)).to_vec(),
            mlsd,
            ..FtpConfig::default()
        })
        .await;
        let url = s.url("/pub/").parse().unwrap();
        let none = HeaderMap::new();
        let opts = opts(&s);
        let found = mdm_engine::ftp::list_folder(&url, &none, &opts, 100);
        let found = found.await.unwrap();
        assert!(!found.cut);
        let files: Vec<_> = (found.files.iter())
            .map(|f| (f.folders.join("/"), f.name.as_str(), f.size))
            .collect();
        let want = [
            (String::new(), "read me.txt", Some(12)),
            ("iso".to_owned(), "one.iso", Some(70_000)),
            ("iso/50% #2".to_owned(), "two.iso", Some(5)),
        ];
        assert_eq!(files, want, "MLSD {mlsd}");
        for file in &found.files {
            let dir = tempfile::tempdir().unwrap();
            let req = request(file.url.to_string(), HeaderMap::new(), dir.path());
            let out = Download::start(req, opts(&s)).wait().await.unwrap();
            assert_eq!(Some(out.size), file.size);
            assert_eq!(out.path.file_name().unwrap(), file.name.as_str());
            check(&out.path, 0);
        }
        // No more than asked for, and said so.
        let few = mdm_engine::ftp::list_folder(&url, &none, &opts(&s), 2).await;
        let few = few.unwrap();
        assert_eq!((few.files.len(), few.cut), (2, true));
        // Written without its slash it is the same folder; a file or nothing there is none.
        let url = s.url("/pub").parse().unwrap();
        let same = mdm_engine::ftp::list_folder(&url, &none, &opts(&s), 100).await;
        assert_eq!(same.unwrap(), found);
        let url = s.url("/nowhere/").parse().unwrap();
        let gone = mdm_engine::ftp::list_folder(&url, &none, &opts(&s), 100).await;
        assert!(
            matches!(gone, Err(Error::FtpReply { code: 550, .. })),
            "{gone:?}"
        );
    }
}
