//! A torrent cache website on this computer, for tests: `GET /<how>/<HASH>.torrent` answers as
//! `<how>` says, and every path asked is kept.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The fake cache: its address and the paths asked.
pub(crate) struct FakeCache {
    pub addr: SocketAddr,
    asked: Arc<Mutex<Vec<String>>>,
}

/// How long `slow` waits before its answer.
pub(crate) const SLOW: Duration = Duration::from_secs(30);

impl FakeCache {
    /// It serves `torrents`; `wrong` is what `/wrong/` sends for any hash.
    pub(crate) async fn start(torrents: Vec<Vec<u8>>, wrong: Vec<u8>) -> FakeCache {
        let have: Vec<(String, Vec<u8>)> = torrents
            .into_iter()
            .map(|t| {
                let h = librqbit::torrent_from_bytes(&t).unwrap().info_hash;
                (h.as_string().to_ascii_uppercase(), t)
            })
            .collect();
        let l = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let addr = l.local_addr().unwrap();
        let asked: Arc<Mutex<Vec<String>>> = Default::default();
        let (seen, have, wrong) = (asked.clone(), Arc::new(have), Arc::new(wrong));
        tokio::spawn(async move {
            while let Ok((s, _)) = l.accept().await {
                let (seen, have, wrong) = (seen.clone(), have.clone(), wrong.clone());
                tokio::spawn(async move { answer(s, addr, &seen, &have, &wrong).await });
            }
        });
        FakeCache { addr, asked }
    }

    /// The template of its `how` answers ([`super::CACHES`]' form).
    pub(crate) fn template(&self, how: &str) -> String {
        format!("http://{}/{how}/{{HASH}}.torrent", self.addr)
    }

    /// The paths asked so far.
    pub(crate) fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

async fn answer(
    mut s: tokio::net::TcpStream,
    addr: SocketAddr,
    seen: &Mutex<Vec<String>>,
    have: &[(String, Vec<u8>)],
    wrong: &[u8],
) {
    let mut req = Vec::new();
    let mut buf = [0u8; 2048];
    while !req.windows(4).any(|w| w == b"\r\n\r\n") {
        match s.read(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(n) => req.extend_from_slice(&buf[..n]),
        }
    }
    let head = String::from_utf8_lossy(&req).into_owned();
    let path = head.split(' ').nth(1).unwrap_or("").to_owned();
    seen.lock().unwrap().push(path.clone());
    let mut parts = path.trim_start_matches('/').splitn(2, '/');
    let how = parts.next().unwrap_or("");
    let hash = parts.next().unwrap_or("").trim_end_matches(".torrent");
    let torrent = |t: &[u8]| {
        let mut r = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/x-bittorrent\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n",
            t.len()
        )
        .into_bytes();
        r.extend_from_slice(t);
        r
    };
    let page = |status: &str| {
        let body = "<!DOCTYPE html><html><head><title>Just a moment...</title></head></html>";
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=UTF-8\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    };
    let reply = match how {
        "ok" => match have.iter().find(|(h, _)| h == hash) {
            Some((_, t)) => torrent(t),
            None => page("404 Not Found"),
        },
        "wrong" => torrent(wrong),
        // A web page where a torrent was asked (200), a challenge page (403).
        "html" => page("200 OK"),
        "challenge" => page("403 Forbidden"),
        // An unknown hash sent elsewhere: to its file over HTTP here, never to be followed.
        "moved" => format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{addr}/ok/{hash}.torrent\r\n\
             Content-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .into_bytes(),
        "slow" => {
            tokio::time::sleep(SLOW).await;
            have.first().map(|(_, t)| torrent(t)).unwrap_or_default()
        }
        // Bigger than any .torrent DDM takes, its length not said: counted as it comes.
        "big" => {
            let _ = s
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/x-bittorrent\r\n\
                      Connection: close\r\n\r\n",
                )
                .await;
            let chunk = vec![b'd'; 1 << 20];
            for _ in 0..(crate::MAX_TORRENT_FILE >> 20) + 2 {
                if s.write_all(&chunk).await.is_err() {
                    return;
                }
            }
            return;
        }
        _ => page("404 Not Found"),
    };
    let _ = s.write_all(&reply).await;
    let _ = s.shutdown().await;
}
