//! What counts as the file, and as all of it: an answer that ends with its connection, one
//! compressed for the way, a server's wrong checksum, a site's words in the file's place, a form
//! answered with a page. Against a small server that answers byte for byte what a test gives it.

mod raw_server;

use std::io::Write;
use std::sync::{Arc, Mutex};

use mdm_engine::{Doubt, Error, Options};
use raw_server::*;

/// A file sent without its length ends when the connection does, which a connection cut half-way
/// does too: the server is asked for the byte after the last one.
#[tokio::test]
async fn a_file_without_a_length_is_whole_or_an_error() {
    let file = data(3000);
    let sends = |sent: usize, then: &'static str, rest: &'static [u8]| {
        let file = data(3000);
        Server::start(move |a| match a.from() {
            Some(_) => answer(then, rest),
            None => answer("200 OK\r\nContent-Type: application/zip", &file[..sent]),
        })
    };
    // Cut short: the server has more.
    let s = sends(
        2000,
        "206 Partial Content\r\nContent-Range: bytes 2000-2000/3000\r\nContent-Length: 1",
        b"x",
    )
    .await;
    let got = get(format!("{}/file.zip", s.base), Options::default()).await;
    assert!(
        matches!(got.out, Err(Error::ShortBody)),
        "{:?}",
        got.out.map(|b| b.len())
    );
    // Whole: it has none, or says how long the file is.
    for then in [
        "416 Range Not Satisfiable\r\nContent-Range: bytes */3000\r\nContent-Length: 0",
        "200 OK\r\nContent-Length: 3000",
    ] {
        let s = sends(3000, then, b"").await;
        let got = get(format!("{}/file.zip", s.base), Options::default()).await;
        assert!(got.file() == file, "{then}");
        assert_eq!(got.doubt, None, "{then}");
    }
    // It won't say: the file is kept, and the person told.
    let s = sends(3000, "200 OK", b"again").await;
    let got = get(format!("{}/file.zip", s.base), Options::default()).await;
    assert!(got.file() == file);
    assert_eq!(got.doubt, Some(Doubt::Size));
    // The person's checksum says it: nothing to ask.
    let s = sends(3000, "200 OK", b"again").await;
    let hash = sha256(&file);
    let opts = Options {
        checksum: Some(mdm_engine::verify::Hash::parse(&hash).unwrap()),
        ..Options::default()
    };
    let got = get(format!("{}/file.zip", s.base), opts).await;
    assert!(got.file() == file);
    assert_eq!((got.doubt, s.count()), (None, 1));
}

/// A radio station's stream has no end: ended by the person, what came is the file.
#[tokio::test]
async fn a_stream_without_an_end_is_kept_as_far_as_it_came() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/station.mp3", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut to, _)) = listener.accept().await {
            let _ = to.read(&mut [0; 4096]).await;
            let head = "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\n\r\n";
            let mut sent = to.write_all(head.as_bytes()).await;
            while sent.is_ok() {
                sent = to.write_all(&[7; 1000]).await;
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let req = mdm_engine::Request {
        url: url.parse().unwrap(),
        headers: Default::default(),
        dest: mdm_engine::Destination::Dir(dir.path().to_owned()),
    };
    let dl = mdm_engine::Download::start(req, Options::default());
    let came = async {
        while dl.snapshot().downloaded < 10_000 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    };
    let wait = std::time::Duration::from_secs(20);
    tokio::time::timeout(wait, came).await.unwrap();
    dl.keep_what_came();
    let out = tokio::time::timeout(wait, dl.wait()).await.unwrap();
    let out = out.unwrap();
    assert!(out.size >= 10_000, "{}", out.size);
    assert_eq!(out.path, dir.path().join("station.mp3"));
    let file = std::fs::read(&out.path).unwrap();
    assert_eq!(file.len() as u64, out.size);
    assert!(file.iter().all(|b| *b == 7));
    let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(left.len(), 1, "{left:?}");
}

fn sha256(data: &[u8]) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(data))
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut w = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    w.write_all(data).unwrap();
    w.finish().unwrap()
}

/// A server that compresses a file on the way, though DDM asks for it as it is.
#[tokio::test]
async fn a_file_compressed_for_the_way_is_saved_as_it_is() {
    let table: Vec<u8> = (0..20_000)
        .flat_map(|i| format!("{i};a row of the table\n").into_bytes())
        .collect();
    let packed = gzip(&table);
    let serve = |name: &'static str, body: Vec<u8>, says: usize| {
        Server::start(move |_| {
            answer(
                &format!(
                    "200 OK\r\nAccept-Ranges: bytes\r\nContent-Type: {name}\r\nContent-Encoding: gzip\r\nContent-Length: {says}"
                ),
                &body,
            )
        })
    };
    let s = serve("text/csv", packed.clone(), packed.len()).await;
    let got = get(format!("{}/table.csv", s.base), Options::default()).await;
    assert!(got.file() == table, "{} bytes", got.file().len());
    assert_eq!((got.doubt, s.count()), (None, 1));
    assert!(
        s.asked.lock().unwrap()[0]
            .0
            .contains("accept-encoding: identity"),
        "asked for as it is"
    );
    // The same cut off: an error, never half a table.
    let cut = packed[..packed.len() / 2].to_vec();
    let s = serve("text/csv", cut.clone(), cut.len()).await;
    let got = get(format!("{}/table.csv", s.base), Options::default()).await;
    assert!(got.out.is_err(), "{:?}", got.out.map(|b| b.len()));
    // A file that is itself compressed stays so.
    let s = serve("application/x-tar", packed.clone(), packed.len()).await;
    let got = get(format!("{}/table.tar.gz", s.base), Options::default()).await;
    assert!(got.file() == packed);
    // One only called compressed: as it is, its length known.
    let s = serve("application/zip", data(3000), 3000).await;
    let got = get(format!("{}/file.zip", s.base), Options::default()).await;
    assert!(got.file() == data(3000));
    assert_eq!(got.doubt, None);
}

/// A checksum the server got wrong is told, and the file kept; the person's fails the download.
#[tokio::test]
async fn only_the_persons_checksum_fails_a_download() {
    let wrong = "0".repeat(64);
    let digest = format!("sha-256=:{}:", base64(&[0; 32]));
    let s = Server::start(move |_| {
        answer(
            &format!(
                "200 OK\r\nContent-Type: application/zip\r\nRepr-Digest: {digest}\r\nContent-Length: 3000"
            ),
            &data(3000),
        )
    })
    .await;
    let url = format!("{}/file.zip", s.base);
    let got = get(url.clone(), Options::default()).await;
    assert!(got.file() == data(3000));
    assert_eq!(got.doubt, Some(Doubt::Checksum), "{:?}", got.events);
    let opts = |hash: &str| Options {
        checksum: Some(mdm_engine::verify::Hash::parse(hash).unwrap()),
        ..Options::default()
    };
    let got = get(url.clone(), opts(&wrong)).await;
    assert!(matches!(got.out, Err(Error::ChecksumMismatch(_))));
    let got = get(url, opts(&sha256(&data(3000)))).await;
    assert!(got.file() == data(3000));
    assert_eq!(got.doubt, None);
}

fn base64(data: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(data)
}

/// A page or a few words under the film's own name and type, saved as the film before.
#[tokio::test]
async fn a_sites_words_are_not_the_film() {
    let film = |body: &'static [u8], mime: &'static str| {
        Server::start(move |_| {
            answer(
                &format!(
                    "200 OK\r\nContent-Type: {mime}\r\nContent-Disposition: attachment; filename=film.mp4\r\nContent-Length: {}",
                    body.len()
                ),
                body,
            )
        })
    };
    let s = film(b"{\"error\": \"This link has expired\"}", "video/mp4").await;
    let got = get(format!("{}/get?id=1", s.base), Options::default()).await;
    match got.out {
        Err(Error::GotMessage(m)) => assert_eq!(m, "{\"error\": \"This link has expired\"}"),
        other => panic!("{:?}", other.map(|b| b.len())),
    }
    let s = film(
        b"\n<!DOCTYPE html><html><body>Please sign in</body></html>",
        "application/octet-stream",
    )
    .await;
    let got = get(format!("{}/get?id=1", s.base), Options::default()).await;
    assert!(matches!(got.out, Err(Error::GotWebPage)));
    // The file's information window is told the same.
    let url = format!("{}/get?id=1", s.base).parse().unwrap();
    let looked = mdm_engine::probe_kept(url, Default::default(), &Options::default()).await;
    assert!(matches!(looked, Err(Error::GotWebPage)), "{looked:?}");
    // Films, however short, and texts under their own names, are files.
    let s = film(b"\0\0\0\x18ftypmp42", "video/mp4").await;
    let got = get(format!("{}/get?id=1", s.base), Options::default()).await;
    assert_eq!(got.file(), b"\0\0\0\x18ftypmp42");
    let s = Server::start(|_| answer("200 OK\r\nContent-Length: 2", b"ok")).await;
    let got = get(format!("{}/notes.txt", s.base), Options::default()).await;
    assert_eq!(got.file(), b"ok");
}

/// A form is sent once: its answer may be a page (it wasn't taken), and a server that failed on
/// the way may have done what it asks for already.
#[tokio::test]
async fn a_form_is_not_sent_twice() {
    let form = || Options {
        post: Some(bytes::Bytes::from_static(b"file=1")),
        expected_type: Some("application/zip".into()),
        ..Options::default()
    };
    let s = Server::start(|_| {
        answer(
            "200 OK\r\nContent-Type: text/html\r\nContent-Length: 31",
            b"<html>Your session ended</html>",
        )
    })
    .await;
    let got = get(format!("{}/export", s.base), form()).await;
    assert!(
        matches!(got.out, Err(Error::GotWebPage)),
        "{:?}",
        got.out.map(|b| b.len())
    );
    assert_eq!(s.count(), 1);
    let s = Server::start(|_| answer("500 Oops\r\nContent-Length: 0", b"")).await;
    let got = get(format!("{}/export", s.base), form()).await;
    assert!(got.out.is_err());
    assert_eq!(s.count(), 1, "{:?}", got.events);
    // Turned away unread: asked again.
    let turns = Mutex::new(0);
    let s = Server::start(move |_| {
        let mut n = turns.lock().unwrap();
        *n += 1;
        match *n {
            1 => answer("503 Busy\r\nRetry-After: 0\r\nContent-Length: 0", b""),
            _ => answer(
                "200 OK\r\nContent-Type: application/zip\r\nContent-Length: 3000",
                &data(3000),
            ),
        }
    })
    .await;
    let got = get(format!("{}/export", s.base), form()).await;
    assert!(got.file() == data(3000));
    assert_eq!(s.count(), 2);
    assert!(s.asked.lock().unwrap().iter().all(Asked::is_post));
}
