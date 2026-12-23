//! A file on a server read in place (`mdm_engine::remote`): only the parts read are asked for, a
//! connection that breaks goes on where it was, and parts of two versions never mix.

use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;

use mdm_engine::limiter::Limiter;
use mdm_engine::remote::RemoteFile;

use super::*;

/// `path` of `s` opened and `use_it` run with it, on a thread that may wait.
async fn read<T: Send + 'static>(
    s: &LabServer,
    path: &str,
    opts: Options,
    use_it: impl FnOnce(RemoteFile) -> T + Send + 'static,
) -> Result<T, mdm_engine::Error> {
    let rt = tokio::runtime::Handle::current();
    let url = s.url(path).parse().unwrap();
    tokio::task::spawn_blocking(move || {
        let limiter = Arc::new(Limiter::new(None));
        let file = RemoteFile::open(
            rt,
            url,
            Default::default(),
            opts,
            limiter,
            Default::default(),
        );
        file.map(use_it)
    })
    .await
    .unwrap()
}

/// `n` bytes from `at`, compared with what the server's file has there.
fn part(f: &mut RemoteFile, seed: u64, at: u64, n: usize) {
    let (mut got, mut want) = (vec![0; n], vec![0; n]);
    f.seek(SeekFrom::Start(at)).unwrap();
    f.read_exact(&mut got).unwrap();
    content::fill(seed, at, &mut want);
    assert!(got == want, "another {n} bytes at {at}");
}

#[tokio::test]
async fn only_the_parts_read_are_asked_for() {
    let s = server("").await;
    let size = 64 << 20;
    let reading = read(&s, "/gen/64M?seed=31", fast_opts(), move |mut f| {
        assert_eq!(f.size(), size);
        assert!(f.version().is_some());
        // The end, kept from the opening, then two parts far apart.
        part(&mut f, 31, size - 22, 22);
        f.reading().expect_until((5 << 20) + 300_000);
        part(&mut f, 31, 5 << 20, 300_000);
        f.reading().expect_until(0);
        part(&mut f, 31, 40 << 20, 1000);
        // A little further on: in the same answer.
        part(&mut f, 31, (40 << 20) + 3000, 1000);
        assert_eq!(f.seek(SeekFrom::End(0)).unwrap(), size);
        assert_eq!(f.read(&mut [0; 4]).unwrap(), 0, "the end");
        f.reading()
    })
    .await
    .unwrap();
    assert!(reading.came() < 1 << 20, "{} bytes came", reading.came());
    let ranges: Vec<_> = s.log().into_iter().filter_map(|e| e.range).collect();
    assert!(
        ranges.contains(&format!("bytes={}-{}", 5 << 20, (5 << 20) + 299_999)),
        "one request, as long as what is wanted: {ranges:?}"
    );
    assert_eq!(ranges.len(), 4, "{ranges:?}");
}

#[tokio::test]
async fn a_broken_connection_goes_on_where_it_was() {
    let s = server("drop_after=256K").await;
    read(&s, "/gen/8M?seed=32", fast_opts(), |mut f| {
        f.reading().expect_until(3 << 20);
        part(&mut f, 32, 1 << 20, 2 << 20);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn another_version_is_never_mixed_in() {
    let s = server("").await;
    let path = "/gen/8M?seed=33";
    let faults = s.faults();
    let (open, opened) = std::sync::mpsc::channel();
    let (go, gone) = std::sync::mpsc::channel::<()>();
    let reading = read(&s, path, fast_opts(), move |mut f| {
        open.send(()).unwrap();
        gone.recv().unwrap();
        let mut buf = vec![0; 1000];
        let e = f.read_exact(&mut buf).unwrap_err();
        f.why(e)
    });
    let change = async {
        tokio::task::spawn_blocking(move || opened.recv().unwrap())
            .await
            .unwrap();
        // Every request brings another version from now on.
        s.set_faults(Faults {
            etag_change_every: Some(1),
            ..faults
        });
        go.send(()).unwrap();
    };
    let (why, ()) = tokio::join!(reading, change);
    assert!(matches!(why, Ok(mdm_engine::Error::FileChanged)), "{why:?}");
}

#[tokio::test]
async fn an_etag_of_every_answer_is_passed_over() {
    let s = server("etag=per-request").await;
    read(&s, "/gen/4M?seed=34", fast_opts(), |mut f| {
        part(&mut f, 34, 1 << 20, 5000);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn a_server_without_parts_is_said() {
    let s = server("no_range=true").await;
    let got = read(&s, "/gen/4M?seed=35", fast_opts(), |_| ()).await;
    assert!(matches!(got, Err(mdm_engine::Error::NoRanges)), "{got:?}");
}

/// A list that says it is longer than it can be isn't read for ever.
#[tokio::test]
async fn no_more_comes_than_was_allowed() {
    let s = server("").await;
    let why = read(&s, "/gen/8M?seed=36", fast_opts(), |mut f| {
        f.reading().allow(Some(100_000));
        f.reading().expect_until(8 << 20);
        let e = f.read_exact(&mut vec![0; 1 << 20]).unwrap_err();
        f.why(e)
    })
    .await
    .unwrap();
    assert!(matches!(why, mdm_engine::Error::BadState(_)), "{why:?}");
}
