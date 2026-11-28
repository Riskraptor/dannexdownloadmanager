//! The disk: a missing folder, a path too long, a drive too small, the server's date on the file,
//! a slow flush (#361).

use super::*;

#[tokio::test]
async fn a_missing_folder_is_reported_and_nothing_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("unplugged");
    let err = Download::resume(gone.join("a.bin.ddm.json"), Default::default(), fast_opts())
        .err()
        .expect("refused");
    assert!(
        matches!(&err, mdm_engine::Error::DestinationUnavailable(p) if *p == gone),
        "{err}"
    );
}

#[cfg(windows)]
#[tokio::test]
async fn a_path_too_long_for_windows_is_refused_before_anything_is_created() {
    let s = server("").await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join(format!("{}.bin", "n".repeat(250)));
    let req = Request {
        url: s.url("/gen/64K/x.bin").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::File(dest),
    };
    let err = Download::start(req, fast_opts()).wait().await.unwrap_err();
    assert!(matches!(err, mdm_engine::Error::PathTooLong(_)), "{err}");
    assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none());
}

#[tokio::test]
async fn a_file_bigger_than_the_drive_is_refused_before_it_starts() {
    let s = server("").await;
    let dir = tempfile::tempdir().unwrap();
    // 1 PiB: no test machine has that free.
    let req = Request {
        url: s.url("/gen/1125899906842624/huge.bin").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let err = Download::start(req, fast_opts()).wait().await.unwrap_err();
    assert!(matches!(err, mdm_engine::Error::NoSpace { .. }), "{err}");
    assert!(
        std::fs::read_dir(dir.path()).unwrap().next().is_none(),
        "nothing is left behind"
    );
}

#[tokio::test]
async fn the_finished_file_can_take_the_servers_date() {
    // Options → Downloads → "Set file creation date as provided by the server": the lab server
    // dates its files 1_790_000_000 s after the epoch.
    let s = server("").await;
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/1M/dated.bin?seed=40").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let opts = Options {
        server_time: true,
        ..fast_opts()
    };
    let out = Download::start(req, opts)
        .wait()
        .await
        .expect("download succeeds");
    let meta = std::fs::metadata(&out.path).unwrap();
    let server = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);
    assert_eq!(meta.modified().unwrap(), server);
    #[cfg(windows)]
    assert_eq!(meta.created().unwrap(), server);
    // Without the option the file keeps the time it was written.
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/1M/undated.bin?seed=41").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let out = Download::start(req, fast_opts()).wait().await.unwrap();
    assert_ne!(
        std::fs::metadata(&out.path).unwrap().modified().unwrap(),
        server
    );
}

/// A download watched from outside while it runs (`a_slow_flush_does_not_stop_the_transfer`).
struct Watched {
    /// From the start until every byte had arrived (`Snapshot::downloaded` counts the bytes
    /// waiting in memory for the disk too): the transfer, without what the disk takes after it.
    received: std::time::Duration,
    /// While the first slow flush held the writes (`gate` taken exclusively): the bytes that
    /// arrived meanwhile, and the bytes still to come when it began.
    during_flush: Option<(u64, u64)>,
}

async fn watch(
    d: Download,
    size: u64,
    gate: Option<std::sync::Arc<std::sync::RwLock<()>>>,
) -> (Result<mdm_engine::Outcome, mdm_engine::Error>, Watched) {
    use mdm_engine::download::State;
    let started = std::time::Instant::now();
    let mut received = None;
    // `downloaded` when the flush was first seen holding the gate.
    let mut flush_began: Option<u64> = None;
    let mut during_flush = None;
    loop {
        let v = d.snapshot();
        let flushing = gate.as_ref().is_some_and(|g| g.try_read().is_err());
        if flushing && flush_began.is_none() && during_flush.is_none() {
            flush_began = Some(v.downloaded);
        } else if !flushing && let Some(at) = flush_began.take() {
            during_flush = Some((v.downloaded - at, size - at));
        }
        if received.is_none() && v.downloaded >= size {
            received = Some(started.elapsed());
        }
        if matches!(v.state, State::Done | State::Failed | State::Cancelled) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    let received = received.unwrap_or_else(|| started.elapsed());
    (
        d.wait().await,
        Watched {
            received,
            during_flush,
        },
    )
}

/// #361: a flush that holds up every write (as on NTFS) must not hold up the download: the
/// connections keep receiving meanwhile and none of them reconnects for it. Before: the
/// connections stood still during each 1.5 s flush, one per save tick, and were then told apart
/// as slow (reconnections, on top of the stalls).
///
/// It measures the transfer, not the disk: the bytes received while the flush runs, and the
/// time until every byte arrived. The time until the download completes also counts the real
/// disk taking in 160 MB: on GitHub's Windows runners that alone took 1 s to over 13 s (Windows
/// held the writes into its cache to the disk's pace: 19 MB writes took up to 5.9 s with no
/// flush running), and failed the old wall-clock bound now and then (#518): 7.9 s against
/// 2.6 s, with every byte received in 1.4 s against 1.0 s.
#[tokio::test]
async fn a_slow_flush_does_not_stop_the_transfer() {
    const SIZE: u64 = 160 << 20;
    let s = server("rate=20M").await; // 8 connections, about 160 MB/s together
    let dir = tempfile::tempdir().unwrap();
    // The same download with a disk that never stalls, on this machine at this moment: the
    // yardstick the slow flush is measured against (#518: a fixed limit failed on busy runners).
    let (done, yardstick) = watch(
        Download::start(
            Request {
                url: s.url("/gen/160M/a.bin?seed=518").parse().unwrap(),
                headers: Default::default(),
                dest: Destination::Dir(dir.path().to_owned()),
            },
            Options {
                save_interval: std::time::Duration::from_millis(100),
                ..fast_opts()
            },
        ),
        SIZE,
        None,
    )
    .await;
    done.expect("the yardstick download succeeds");
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("every request ends");
    let before = s.log().len();
    let slow = mdm_engine::download::SlowFlush {
        takes: std::time::Duration::from_millis(1500),
        gate: Default::default(),
    };
    let gate = slow.gate.clone();
    let opts = Options {
        save_interval: std::time::Duration::from_millis(100),
        slow_flush: Some(slow),
        ..fast_opts()
    };
    let (out, slowed) = watch(
        Download::start(
            Request {
                url: s.url("/gen/160M/a.bin?seed=361").parse().unwrap(),
                headers: Default::default(),
                dest: Destination::Dir(dir.path().to_owned()),
            },
            opts,
        ),
        SIZE,
        Some(gate),
    )
    .await;
    let out = out.expect("download succeeds");
    assert_eq!(out.size, SIZE);
    let data = std::fs::read(&out.path).unwrap();
    let mut want = vec![0; data.len()];
    content::fill(361, 0, &mut want);
    assert!(data == want, "content mismatch");
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("every request ends");
    let log = s.log().split_off(before);
    // The connections kept receiving while the flush held their writes: 16 MiB in its 1.5 s
    // (or the rest of the file), where connections waiting for the disk take in a batch each at
    // most (8 x 256 KiB). Measured: 143 MB; with the connections writing during the flush, 0.6
    // to 2.8 MB (and every byte in 2.2 s against 1.0 s, which the bound below lets through).
    let (grew, left) = slowed
        .during_flush
        .expect("a slow flush ran while the connections received");
    assert!(
        grew >= (16 << 20).min(left),
        "{grew} bytes received during the slow flush ({left} left when it began)"
    );
    // Every byte arrived about as soon as without the slow flush, with room for a busy machine:
    // 4.5 s more, or most of the yardstick again when it is long (a busy runner slows this run as
    // much as the yardstick's). Before the fix every tick's flush stalled all writes for 1.5 s,
    // one per 0.1 s tick: 7.6 s measured against about 1 s.
    let allowed = (yardstick.received + std::time::Duration::from_millis(4500))
        .max(yardstick.received.mul_f64(1.8) + std::time::Duration::from_millis(1500));
    assert!(
        slowed.received < allowed,
        "every byte in {:?}, the same download without the slow flush {:?}",
        slowed.received,
        yardstick.received
    );
    // No connection reconnected because of the disk's stall: the probe, seven more, and the
    // planner's closing splits only.
    assert!(log.len() < 48, "{} requests: {log:?}", log.len());
}
