//! A small server that answers byte for byte what a test gives it, and a download from it.

#![allow(dead_code)] // each test uses its part

use std::sync::{Arc, Mutex};
use std::time::Duration;

use mdm_engine::download::State;
use mdm_engine::{Destination, Doubt, Download, Error, Options, Request};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A request as the server got it: its first line and header lines, in lower case.
pub struct Asked(pub String);

impl Asked {
    /// The start of the range it asks for.
    pub fn from(&self) -> Option<u64> {
        let (_, range) = self.0.split_once("range: bytes=")?;
        range.split('-').next()?.parse().ok()
    }

    /// The value of the header `name` (in lower case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.0
            .lines()
            .filter_map(|l| l.split_once(':'))
            .find_map(|(n, v)| (n == name).then(|| v.trim()))
    }

    pub fn is_post(&self) -> bool {
        self.0.starts_with("post ")
    }
}

pub struct Server {
    pub base: String,
    pub asked: Arc<Mutex<Vec<Asked>>>,
}

impl Server {
    /// Answers each request with the bytes `answer` makes of it, then closes the connection.
    pub async fn start(answer: impl Fn(&Asked) -> Vec<u8> + Send + Sync + 'static) -> Server {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        Server::on(listener, answer)
    }

    pub fn on(
        listener: tokio::net::TcpListener,
        answer: impl Fn(&Asked) -> Vec<u8> + Send + Sync + 'static,
    ) -> Server {
        let base = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (log, answer) = (asked.clone(), Arc::new(answer));
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let (log, answer) = (log.clone(), answer.clone());
                tokio::spawn(async move {
                    let mut got = Vec::new();
                    let mut buf = [0; 4096];
                    // Its head, and the form's body after it (short: it comes with the head, or
                    // right behind it).
                    while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                        match sock.read(&mut buf).await {
                            Ok(n) if n > 0 => got.extend_from_slice(&buf[..n]),
                            _ => return,
                        }
                    }
                    let one = Asked(String::from_utf8_lossy(&got).to_lowercase());
                    if one.is_post() {
                        let _ =
                            tokio::time::timeout(Duration::from_millis(50), sock.read(&mut buf))
                                .await;
                    }
                    let bytes = answer(&one);
                    log.lock().unwrap().push(one);
                    let _ = sock.write_all(&bytes).await;
                    let _ = sock.shutdown().await;
                });
            }
        });
        Server { base, asked }
    }

    pub fn count(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

pub fn answer(head: &str, body: &[u8]) -> Vec<u8> {
    let mut all = format!("HTTP/1.1 {head}\r\nConnection: close\r\n\r\n").into_bytes();
    all.extend_from_slice(body);
    all
}

pub struct Got {
    pub out: Result<Vec<u8>, Error>,
    pub doubt: Option<Doubt>,
    pub events: Vec<String>,
}

impl Got {
    pub fn file(&self) -> &[u8] {
        match &self.out {
            Ok(b) => b,
            Err(e) => panic!("{e}; {:?}", self.events),
        }
    }
}

pub async fn get(url: String, opts: Options) -> Got {
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: url.parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let opts = Options {
        retry_delay: Duration::from_millis(20),
        ..opts
    };
    let d = Download::start(req, opts);
    while !matches!(d.snapshot().state, State::Done | State::Failed) {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let events = d.snapshot().events.into_iter().map(|e| e.text).collect();
    let doubt = d.doubt();
    let out = d.wait().await.map(|o| std::fs::read(o.path).unwrap());
    // A failed download leaves no file that looks finished.
    if out.is_err() {
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .filter(|n| n == "film.mp4" || n == "file.zip")
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }
    Got { out, doubt, events }
}

/// Bytes that are no text.
pub fn data(len: usize) -> Vec<u8> {
    (0..len).map(|i| ((i * 7919) >> 3) as u8).collect()
}
