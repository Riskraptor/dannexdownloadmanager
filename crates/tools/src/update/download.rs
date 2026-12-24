//! The release file fetched as DDM downloads: its engine's several connections, each resuming
//! when cut off; a try the network ends tried again, resuming; a try gone quiet stopped and
//! resumed; the signed checksum list first, the file checked against it.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::Progress;
use super::place::{RETRY, io_error, retry_io};
use crate::{Error, signed_by_mdm, sum_for};

/// The longest the release's checksum list and its signature may take to come (two small
/// files): past it the try is given up (and tried again, [`TRIES`]).
pub const LIST_TIMEOUT: Duration = Duration::from_secs(60);
/// Tries of a download the network cuts off, each resuming where the last stopped, before the
/// update says the connection is the trouble.
pub const TRIES: u32 = 4;
/// No byte for this long: the try is stopped and the next one resumes. The engine's own
/// timeouts end a silent connection sooner (12 s, then its retries); this catches what else
/// hangs (every connection quiet, a proxy that holds them open).
pub const STALL: Duration = Duration::from_secs(90);
/// The engine's retries for each connection within a try (its default: 5): an update's
/// connections ride out a longer cut by themselves before the try ends.
const CONNECTION_RETRIES: u32 = 10;

/// Where a download's tries are, told to the caller (the update window's "Trying again").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Try {
    /// Try n (1 for the first) begins.
    Starting(u32),
    /// Try n was cut off; the next begins after this pause.
    Waiting(u32, Duration),
}

/// The pause after try `n` of a download the network cut off.
pub fn retry_wait(n: u32) -> Duration {
    Duration::from_secs(match n {
        0 | 1 => 3,
        2 => 10,
        _ => 30,
    })
}

/// Whether a failed try is worth another: the network's doing (no connection, cut off, gone
/// quiet, the adapter down for now) or a server busy for the moment. Never a file that doesn't
/// match its signed checksum, a missing file or a full disk.
pub fn worth_retrying(e: &Error) -> bool {
    use mdm_engine::Error as Engine;
    match e {
        Error::Http(h) => {
            h.is_connect()
                || h.is_timeout()
                || h.is_request()
                || h.is_body()
                || h.is_decode()
                || h.status()
                    .is_some_and(|s| s.is_server_error() || s.as_u16() == 429)
        }
        Error::Download(Engine::Throttled(..) | Engine::Net { .. } | Engine::Adapter(_)) => true,
        Error::Download(Engine::Status(s)) => s.is_server_error() || s.as_u16() == 429,
        Error::Download(d) => d.network_lost(),
        Error::Adapter(_) => true,
        _ => false,
    }
}

/// `op` tried up to `tries` times while its error is [`worth_retrying`], `on` told of each try
/// and pause.
async fn with_tries<T, F, Fut>(tries: u32, on: &(dyn Fn(Try) + Sync), mut op: F) -> Result<T, Error>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, Error>>,
{
    let mut n = 1;
    loop {
        on(Try::Starting(n));
        match op().await {
            Err(e) if n < tries && worth_retrying(&e) => {
                let wait = retry_wait(n);
                on(Try::Waiting(n, wait));
                tokio::time::sleep(wait).await;
                n += 1;
            }
            other => return other,
        }
    }
}

/// Download `url` into `path` and accept it only when its SHA-256 is `expected`, as robustly as
/// DDM downloads: through its own engine (several connections at once, each resuming when cut
/// off, with [`CONNECTION_RETRIES`]), a try that fails on the network tried again after a pause
/// up to `tries` times, resuming where it stopped, and a try with no byte for `stall` stopped
/// and tried again. `on` hears of each try.
#[allow(clippy::too_many_arguments)]
pub async fn download(
    url: &str,
    path: &Path,
    expected: [u8; 32],
    net: &mdm_engine::Options,
    progress: &Progress,
    tries: u32,
    stall: Duration,
    on: &(dyn Fn(Try) + Sync),
) -> Result<(), Error> {
    let net = mdm_engine::Options {
        max_retries: net.max_retries.max(CONNECTION_RETRIES),
        ..net.clone()
    };
    let net = &net;
    with_tries(tries, on, || async move {
        let_go(path).await;
        watch_stall(
            progress,
            stall,
            crate::fetch_verified(url, path, expected, net, Some(progress)),
        )
        .await
    })
    .await
}

/// Waits until no other download has `path`: a try given up ([`watch_stall`]) still writes down
/// how far it got, on a busy disk longer than the pause before the next try, which would find
/// the file in use by it. A minute at most: what holds it then says so.
async fn let_go(path: &Path) {
    let since = std::time::Instant::now();
    while mdm_engine::naming::is_reserved(path) && since.elapsed() < Duration::from_secs(60) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// `fetch`, given up (dropped: the engine stops, its resume state saved) once no byte has come
/// for `stall`.
async fn watch_stall(
    progress: &Progress,
    stall: Duration,
    fetch: impl std::future::Future<Output = Result<(), Error>>,
) -> Result<(), Error> {
    tokio::pin!(fetch);
    let tick = (stall / 10).clamp(Duration::from_millis(100), Duration::from_secs(1));
    let mut seen = (
        progress.got.load(Ordering::Relaxed),
        std::time::Instant::now(),
    );
    loop {
        tokio::select! {
            got = &mut fetch => return got,
            _ = tokio::time::sleep(tick) => {
                let got = progress.got.load(Ordering::Relaxed);
                if got != seen.0 {
                    seen = (got, std::time::Instant::now());
                } else if seen.1.elapsed() >= stall {
                    return Err(Error::Download(mdm_engine::Error::Net {
                        kind: mdm_engine::NetKind::Timeout,
                        cause: format!("no data for {} s", stall.as_secs()),
                    }));
                }
            }
        }
    }
}

/// Fetch release file `name` from `assets` (name, download address) into `dir` with DDM's own
/// engine and connection settings (`net`: Options' proxy, DNS and network adapter), after
/// checking the release's SHA256SUMS.txt is signed by DDM's key, and check the file against it
/// ([`download`]: tried again when the network cuts it off, the list too). Returns the file. A
/// file of that name already in `dir` that matches the signed list (an update downloaded before
/// whose setup didn't finish) is taken as it is; one cut off resumes.
pub async fn fetch(
    assets: &[(String, String)],
    name: &str,
    dir: &Path,
    net: &mdm_engine::Options,
    progress: &Progress,
) -> Result<PathBuf, Error> {
    fetch_with(assets, name, dir, net, progress, &|_| {}).await
}

/// [`fetch`], `on` told of each try.
pub async fn fetch_with(
    assets: &[(String, String)],
    name: &str,
    dir: &Path,
    net: &mdm_engine::Options,
    progress: &Progress,
    on: &(dyn Fn(Try) + Sync),
) -> Result<PathBuf, Error> {
    let url = |file: &str| {
        assets
            .iter()
            .find(|(n, _)| n == file)
            .map(|(_, u)| u.clone())
            .ok_or_else(|| Error::Missing(file.to_owned()))
    };
    let sums_url = url("SHA256SUMS.txt")?;
    let sig_url = url("SHA256SUMS.txt.sig")?;
    // The connection a download has (the proxy too: the list went around it before, so a
    // network that needs one never got the update).
    let client = crate::release_client(net, &sums_url)?;
    let sums = with_tries(TRIES, on, || async {
        let list = crate::signed_list(&client, &sums_url, &sig_url, signed_by_mdm);
        tokio::time::timeout(LIST_TIMEOUT, list)
            .await
            .map_err(|_| {
                Error::Download(mdm_engine::Error::Net {
                    kind: mdm_engine::NetKind::Timeout,
                    cause: "the release's checksum list took too long".into(),
                })
            })?
    })
    .await?;
    let expected =
        sum_for(&sums, name).ok_or_else(|| Error::Missing(format!("checksum for {name}")))?;
    std::fs::create_dir_all(dir)?;
    let file = dir.join(name);
    if file.is_file() && crate::sha256_of(&file).ok() == Some(expected) {
        let len = std::fs::metadata(&file)?.len();
        progress.total.store(len, Ordering::Relaxed);
        progress.got.store(len, Ordering::Relaxed);
        return Ok(file);
    }
    // Downloaded under a name of its own, renamed once it checks out.
    let part = dir.join(format!("{name}.download"));
    download(
        &url(name)?,
        &part,
        expected,
        net,
        progress,
        TRIES,
        STALL,
        on,
    )
    .await?;
    // An antivirus scanning the new file holds it a moment.
    retry_io(|| std::fs::rename(&part, &file), RETRY).map_err(|e| io_error(e, &file))?;
    crate::mark_downloaded(&file, &url(name)?);
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::{single_folder, unzip};

    /// A server for `files` (published name → fixture file), one answer per connection.
    fn serve(files: Vec<(&'static str, &'static str)>) -> String {
        use std::io::{BufRead, BufReader, Write};
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let mut line = String::new();
                BufReader::new(&conn).read_line(&mut line).unwrap();
                let path = line
                    .split(' ')
                    .nth(1)
                    .unwrap_or("/")
                    .trim_start_matches('/');
                let body = files
                    .iter()
                    .find(|(name, _)| *name == path)
                    .and_then(|(_, f)| std::fs::read(dir.join(f)).ok());
                let mut out = &conn;
                match body {
                    Some(b) => {
                        let head = format!(
                            "HTTP/1.1 200 OK
Content-Length: {}
Connection: close

",
                            b.len()
                        );
                        let _ = out.write_all(head.as_bytes());
                        let _ = out.write_all(&b);
                    }
                    None => {
                        let _ = out.write_all(
                            b"HTTP/1.1 404 Not Found
Content-Length: 0
Connection: close

",
                        );
                    }
                }
            }
        });
        base
    }

    #[tokio::test]
    async fn a_release_file_is_taken_only_from_a_list_signed_by_mdm() {
        // A list signed by Dannex's release key (tests/fixtures; a file is taken only as the
        // signed list names it).
        let zip = "DannexDownloadManager-9.9.9-x64.zip";
        let setup = "DannexDownloadManager-9.9.9-setup.exe";
        let assets = |base: &str| -> Vec<(String, String)> {
            ["SHA256SUMS.txt", "SHA256SUMS.txt.sig", zip, setup]
                .iter()
                .map(|n| (n.to_string(), format!("{base}/{n}")))
                .collect()
        };
        let base = serve(vec![
            ("SHA256SUMS.txt", "mdm-SHA256SUMS.txt"),
            ("SHA256SUMS.txt.sig", "mdm-SHA256SUMS.txt.sig"),
            (zip, zip),
            // Not what the signed list says it is.
            (setup, "mdm-SHA256SUMS.txt"),
        ]);
        let dir = tempfile::tempdir().unwrap();
        // Through DDM's own engine, as the app fetches it.
        let net = crate::net(mdm_engine::Proxy::None);
        let progress = Progress::default();
        let file = fetch(&assets(&base), zip, dir.path(), &net, &progress)
            .await
            .unwrap();
        let len = std::fs::metadata(&file).unwrap().len();
        assert_eq!(progress.got.load(Ordering::Relaxed), len);
        assert_eq!(progress.fraction(), Some(1.0));
        let out = dir.path().join("out");
        unzip(&file, &out).unwrap();
        assert_eq!(
            std::fs::read(single_folder(&out).join("dannexdownloadmanager.exe")).unwrap(),
            b"new program"
        );
        // A file that isn't the one the signed list names is refused, and not kept.
        let err = fetch(
            &assets(&base),
            setup,
            dir.path(),
            &net,
            &Progress::default(),
        )
        .await;
        assert!(matches!(err, Err(Error::BadChecksum)), "{err:?}");
        assert!(!dir.path().join(setup).exists());
        // Nothing of it is left behind (its part file, its resume state).
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(setup))
            .collect();
        assert!(left.is_empty(), "{left:?}");
        // A list signed by another key (yt-dlp's real one) is refused.
        let base = serve(vec![
            ("SHA256SUMS.txt", "SHA2-256SUMS"),
            ("SHA256SUMS.txt.sig", "SHA2-256SUMS.sig"),
            (zip, zip),
        ]);
        let err = fetch(&assets(&base), zip, dir.path(), &net, &Progress::default()).await;
        assert!(matches!(err, Err(Error::BadSignature)), "{err:?}");
    }

    /// An update downloaded before (its setup didn't finish, the panel was closed after the
    /// download) is taken again as it is once it matches the signed list: no second download
    /// (the server no longer has the file here).
    #[tokio::test]
    async fn a_finished_update_file_is_taken_again_without_a_download() {
        let zip = "DannexDownloadManager-9.9.9-x64.zip";
        let assets = |base: &str| -> Vec<(String, String)> {
            ["SHA256SUMS.txt", "SHA256SUMS.txt.sig", zip]
                .iter()
                .map(|n| (n.to_string(), format!("{base}/{n}")))
                .collect()
        };
        let dir = tempfile::tempdir().unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        std::fs::copy(fixture.join(zip), dir.path().join(zip)).unwrap();
        let base = serve(vec![
            ("SHA256SUMS.txt", "mdm-SHA256SUMS.txt"),
            ("SHA256SUMS.txt.sig", "mdm-SHA256SUMS.txt.sig"),
        ]);
        let net = crate::net(mdm_engine::Proxy::None);
        let progress = Progress::default();
        let file = fetch(&assets(&base), zip, dir.path(), &net, &progress)
            .await
            .unwrap();
        assert_eq!(file, dir.path().join(zip));
        assert_eq!(progress.fraction(), Some(1.0));
        // Not the signed one: downloaded again (here: refused, the server has no file).
        std::fs::write(dir.path().join(zip), "tampered").unwrap();
        let err = fetch(&assets(&base), zip, dir.path(), &net, &Progress::default()).await;
        assert!(err.is_err(), "{err:?}");
    }

    /// The SHA-256 of the lab server's `/gen/<len>?seed=<seed>`.
    fn lab_sha256(seed: u64, len: u64) -> [u8; 32] {
        use sha2::Digest;
        let mut hash = sha2::Sha256::new();
        let mut buf = vec![0u8; 1 << 16];
        let mut at = 0;
        while at < len {
            let n = ((len - at) as usize).min(buf.len());
            mdm_labserver::content::fill(seed, at, &mut buf[..n]);
            hash.update(&buf[..n]);
            at += n as u64;
        }
        hash.finalize().into()
    }

    /// A network that cuts every connection after 256 KB: the update still comes whole, checked
    /// (the engine's connections resume where each was cut).
    #[tokio::test]
    async fn a_network_that_keeps_cutting_still_brings_the_update() {
        let lab = mdm_labserver::LabServer::start(Default::default())
            .await
            .unwrap();
        let url = lab.url("/gen/3M/update.bin?seed=7&drop_after=256K&rate=8M");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("update.bin.download");
        let net = crate::net(mdm_engine::Proxy::None);
        let progress = Progress::default();
        download(
            &url,
            &path,
            lab_sha256(7, 3 << 20),
            &net,
            &progress,
            TRIES,
            STALL,
            &|_| {},
        )
        .await
        .unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 3 << 20);
        assert_eq!(progress.fraction(), Some(1.0));
    }

    /// A connection that goes quiet and that the engine would wait on (here a minute): the try is
    /// stopped once nothing has come for a while, and the next one resumes where it stopped.
    #[tokio::test]
    async fn a_try_gone_quiet_is_stopped_and_the_next_resumes() {
        let lab = mdm_labserver::LabServer::start(Default::default())
            .await
            .unwrap();
        // Every answer goes quiet after 600 KB; one connection, so the file needs two tries.
        let url = lab.url("/gen/1M/update.bin?seed=9&stall_every=1&stall_after=600K");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("update.bin.download");
        let net = mdm_engine::Options {
            max_connections: 1,
            read_timeout: Duration::from_secs(60),
            ..crate::net(mdm_engine::Proxy::None)
        };
        let started = std::time::Instant::now();
        let seen = std::sync::Mutex::new(Vec::new());
        download(
            &url,
            &path,
            lab_sha256(9, 1 << 20),
            &net,
            &Progress::default(),
            TRIES,
            Duration::from_secs(1),
            &|t| seen.lock().unwrap().push((t, started.elapsed())),
        )
        .await
        .unwrap();
        let seen = seen.into_inner().unwrap();
        let tries: Vec<Try> = seen.iter().map(|(t, _)| *t).collect();
        // (Seldom more: on a busy disk the second try takes longer than this test's second to
        // open the file again.)
        assert!(
            tries.starts_with(&[
                Try::Starting(1),
                Try::Waiting(1, retry_wait(1)),
                Try::Starting(2)
            ]),
            "{seen:?}"
        );
        // Not the engine's minute: the stall was seen within seconds.
        assert!(seen[1].1 < Duration::from_secs(30), "{seen:?}");
        // The second try asked for the rest only (a range from where the first stopped).
        let ranged = lab
            .log()
            .iter()
            .filter(|e| {
                e.range
                    .as_deref()
                    .is_some_and(|r| !r.starts_with("bytes=0-"))
            })
            .count();
        assert!(ranged >= 1, "{:?}", lab.log());
    }

    /// Only what the network did is tried again, less often each time; a file that isn't the
    /// signed one, a missing file or a full disk never.
    /// A try given up that still has the file (its state being written to a busy disk): the next
    /// one waits for it instead of ending the update with "in use".
    #[tokio::test]
    async fn the_next_try_waits_for_the_one_before_to_let_go() {
        let lab = mdm_labserver::LabServer::start(Default::default())
            .await
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("update.bin.download");
        let before = mdm_engine::naming::reserve(&path).unwrap();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(700)).await;
            drop(before);
        });
        download(
            &lab.url("/gen/1M/update.bin?seed=5"),
            &path,
            lab_sha256(5, 1 << 20),
            &crate::net(mdm_engine::Proxy::None),
            &Progress::default(),
            1,
            STALL,
            &|_| {},
        )
        .await
        .unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 1 << 20);
    }

    #[test]
    fn only_the_networks_failures_are_tried_again() {
        use mdm_engine::Error as Engine;
        let waits: Vec<u64> = (1..TRIES).map(|n| retry_wait(n).as_secs()).collect();
        assert_eq!(waits, [3, 10, 30]);
        assert!(STALL >= Duration::from_secs(60));
        for e in [
            Error::Download(Engine::Net {
                kind: mdm_engine::NetKind::Lost,
                cause: String::new(),
            }),
            Error::Download(Engine::ShortBody),
            Error::Download(Engine::Status(reqwest::StatusCode::BAD_GATEWAY)),
            Error::Download(Engine::Throttled(
                reqwest::StatusCode::SERVICE_UNAVAILABLE,
                None,
            )),
        ] {
            assert!(worth_retrying(&e), "{e:?}");
        }
        for e in [
            Error::BadChecksum,
            Error::BadSignature,
            Error::Missing("x".into()),
            Error::Download(Engine::DiskFull),
            Error::Download(Engine::Status(reqwest::StatusCode::NOT_FOUND)),
            Error::Download(Engine::Cancelled),
            Error::InUse("x".into()),
        ] {
            assert!(!worth_retrying(&e), "{e:?}");
        }
    }

    /// Update now cancelled while it downloads: the download stops with it (it ran on by itself,
    /// and the next attempt resumed into the file it was still writing). A server that trickles
    /// its answer sees the connection close soon after.
    #[tokio::test]
    async fn a_cancelled_download_stops() {
        use std::io::{BufRead, BufReader, Write};
        use std::sync::atomic::AtomicBool;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/big.bin", listener.local_addr().unwrap());
        let closed = std::sync::Arc::new(AtomicBool::new(false));
        let seen = closed.clone();
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let mut reader = BufReader::new(&conn);
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let mut out = &conn;
                let head = "HTTP/1.1 200 OK\r\nContent-Length: 50000000\r\n\r\n";
                if out.write_all(head.as_bytes()).is_err() {
                    continue;
                }
                let chunk = [7u8; 1024];
                for _ in 0..2000 {
                    if out.write_all(&chunk).and_then(|_| out.flush()).is_err() {
                        seen.store(true, Ordering::SeqCst);
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("big.bin.download");
        let net = crate::net(mdm_engine::Proxy::None);
        let task = tokio::spawn({
            let part = part.clone();
            async move {
                let progress = Progress::default();
                crate::fetch_verified(&url, &part, [0; 32], &net, Some(&progress)).await
            }
        });
        tokio::time::sleep(Duration::from_millis(800)).await;
        task.abort();
        let _ = task.await;
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while !closed.load(Ordering::SeqCst) && std::time::Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            closed.load(Ordering::SeqCst),
            "the download went on after it was cancelled"
        );
    }
}
