//! A fake eD2k network beside the HTTP lab (`--ed2k`): mdm-ed2k's own test network (its `lab`
//! feature) with one generated file, for trying eD2k downloads, and taking their screenshots,
//! with nothing from the Internet.

use std::io;
use std::net::SocketAddrV4;
use std::sync::Arc;
use std::time::Duration;

use mdm_ed2k::fake::{Named, Peer, server_on};
use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};

/// What a link's file name may not hold as it is.
const IN_LINK: &AsciiSet = &CONTROLS.add(b' ').add(b'|').add(b'%').add(b'/');

/// The fake network, running.
pub struct Ed2kLab {
    /// The server's address (`ed2k://|server|IP|PORT|/`).
    pub server: SocketAddrV4,
    /// The file's link (`ed2k://|file|NAME|SIZE|HASH|/`).
    pub link: String,
}

/// A server on `bind` ("DDM lab server") that names two clients with one `size`-byte file
/// (`content::fill`'s, held in memory) for any file asked about: one sends it at about `rate`
/// bytes a second, the other keeps DDM in its upload queue (12th) for a day. `name` is the
/// file's name in its link.
pub async fn start(bind: SocketAddrV4, name: &str, size: u64, rate: u64) -> io::Result<Ed2kLab> {
    let len = usize::try_from(size).map_err(|_| io::Error::other("too large"))?;
    let mut data = vec![0; len];
    crate::content::fill(0xED2C, 0, &mut data);
    let mut sender = Peer::new(Arc::new(data));
    // A packet carries 10 KiB: the wait after each makes the rate.
    sender.pace = Duration::from_secs_f64(10.0 * 1024.0 / rate.max(1) as f64);
    let mut queued = sender.clone();
    queued.user_hash = mdm_ed2k::new_user_hash();
    queued.queue = Some((12, Duration::from_secs(24 * 3600)));
    let hash = sender.hash;
    let a = sender.listen().await;
    let b = queued.listen().await;
    let named = vec![Named::Direct(a), Named::Direct(b)];
    let server = server_on(bind, "DDM lab server", named).await?;
    let link = format!(
        "ed2k://|file|{}|{size}|{}|/",
        utf8_percent_encode(name, IN_LINK),
        hex::encode_upper(hash)
    );
    Ok(Ed2kLab { server, link })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The link names the file as DDM reads it, and the server takes logins.
    #[tokio::test]
    async fn the_link_is_the_files() {
        let lab = start(
            "127.0.0.1:0".parse().unwrap(),
            "lab file.iso",
            300_000,
            1 << 20,
        )
        .await
        .unwrap();
        let link = mdm_ed2k::FileLink::parse(&lab.link).unwrap();
        assert_eq!((link.name.as_str(), link.size), ("lab file.iso", 300_000));
        let mut data = vec![0; 300_000];
        crate::content::fill(0xED2C, 0, &mut data);
        let mut h = mdm_ed2k::hash::Hasher::default();
        h.update(&data);
        assert_eq!(link.hash, h.finish().root);
        assert!(tokio::net::TcpStream::connect(lab.server).await.is_ok());
    }
}
