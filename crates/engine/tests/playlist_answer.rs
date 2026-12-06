//! A video stream's playlist where a file was asked for (`Options::streams`): an HLS playlist
//! served as a file at an address with no extension (a CDN's `/aes/0/<hex>`), or under its own
//! type, is `Error::GotStream`, never saved as the file; a small file of the same kind is still
//! downloaded, and without `streams` the playlist is a file as before.

use mdm_engine::{Destination, Download, Error, Options, Request};
use mdm_labserver::{Config, LabServer};
use sha2::Digest;

/// The players lab's address of stream `id`'s master playlist with no extension (`noext`),
/// its type `ptype`.
fn master(s: &LabServer, id: &str, ptype: &str) -> String {
    let hex = hex::encode(&sha2::Sha256::digest(id.as_bytes())[..24]);
    s.url(&format!(
        "/players/m/{id}/aes/0/{hex}?noext=1&ptype={ptype}"
    ))
}

fn opts(streams: bool) -> Options {
    Options {
        streams,
        retry_delay: std::time::Duration::from_millis(50),
        ..Options::default()
    }
}

async fn download(url: &str, streams: bool) -> (Result<Vec<u8>, Error>, usize) {
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: url.parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let out = Download::start(req, opts(streams))
        .wait()
        .await
        .map(|o| std::fs::read(o.path).unwrap());
    (out, std::fs::read_dir(dir.path()).unwrap().count())
}

#[tokio::test]
async fn a_playlist_served_as_a_file_is_a_stream_not_a_file() {
    let s = LabServer::start(Config::default()).await.unwrap();
    for ptype in ["octet", "none", "text", "mpegurl"] {
        let url = master(&s, &format!("pa-{ptype}"), ptype);
        let (out, files) = download(&url, true).await;
        assert!(
            matches!(out, Err(Error::GotStream)),
            "{ptype}: {:?}",
            out.map(|b| b.len())
        );
        assert_eq!(files, 0, "{ptype}: nothing saved");
        let probed =
            mdm_engine::probe_kept(url.parse().unwrap(), Default::default(), &opts(true)).await;
        assert!(
            matches!(probed, Err(Error::GotStream)),
            "{ptype}: {probed:?}"
        );
    }
    // Without `streams` (DDM's own fetches): the playlist, as asked.
    let (out, _) = download(&master(&s, "pa-off", "octet"), false).await;
    assert!(out.unwrap().starts_with(b"#EXTM3U"));
}

#[tokio::test]
async fn a_small_file_of_no_extension_is_still_a_file() {
    let s = LabServer::start(Config::default()).await.unwrap();
    // The stream's key: 16 bytes served as a file at an address with no extension, looked into,
    // then asked for again as the file it is.
    let url = s.url("/players/key/pa-key");
    let (out, files) = download(&url, true).await;
    assert_eq!(out.expect("downloaded"), b"ddm-players-key!");
    assert_eq!(files, 1);
    let (info, kept) =
        mdm_engine::probe_kept(url.parse().unwrap(), Default::default(), &opts(true))
            .await
            .expect("a file");
    assert_eq!(info.size, Some(16));
    assert!(
        kept.is_none(),
        "its answer went into the look: the download asks again"
    );
    // A piece of the stream: typed as one, never looked into.
    let hex = hex::encode(&sha2::Sha256::digest(b"pa-piece")[..24]);
    let url = s.url(&format!("/players/m/pa-piece/aes/2/{hex}/0?noext=1"));
    let (out, _) = download(&url, true).await;
    assert_eq!(out.expect("downloaded").first(), Some(&0x47));
}
