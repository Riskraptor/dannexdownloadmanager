//! The pieces fetched from one web seed for one torrent (`super::serve` answers librqbit's
//! blocks from them): each fetched whole by HTTP ranges, once however many of its blocks are
//! asked for, checked against the torrent's SHA-1, the latest kept from one connection to the
//! next.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{OnceCell, Semaphore};
use url::Url;

use super::{CACHE_BYTES, FETCHES_MAX, FETCHES_MIN, IN_FLIGHT, Layout};

/// The pieces fetched from one web seed for one torrent, each fetched once however many of its
/// blocks are asked for, a few at once, the latest kept (`CACHE_BYTES`) from one connection to
/// the next; and those it has otherwise than the torrent.
pub(super) struct Pieces {
    layout: Arc<Layout>,
    seed: Url,
    client: reqwest::Client,
    fetching: Semaphore,
    /// Each piece asked for (fetched or being fetched), and their order, oldest first.
    kept: Mutex<(HashMap<u32, Fetched>, VecDeque<u32>)>,
    /// The pieces whose bytes on the web seed aren't the torrent's (their SHA-1 differs): no
    /// longer offered.
    pub(super) lacks: Mutex<HashSet<u32>>,
    /// Pieces fetched whole and good so far: whether a connection worked before it failed.
    good: AtomicU64,
}

/// Why a piece can't be had from a web seed.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Miss {
    /// The web seed failed (why).
    Failed(String),
    /// Its bytes there aren't the torrent's.
    Differs,
}

/// A piece's bytes once fetched (or why not), shared by the blocks asked of it.
type Fetched = Arc<OnceCell<Result<Arc<Vec<u8>>, Miss>>>;

/// A web seed's failure in words, with its causes and without its address (`http::failure`).
fn plain(e: reqwest::Error) -> String {
    crate::http::failure(e)
}

impl Pieces {
    pub(super) fn new(layout: Arc<Layout>, seed: Url, client: reqwest::Client) -> Pieces {
        let at_once = IN_FLIGHT
            .div_ceil(layout.piece_length.max(1))
            .clamp(FETCHES_MIN as u64, FETCHES_MAX as u64) as usize;
        Pieces {
            layout,
            seed,
            client,
            fetching: Semaphore::new(at_once),
            kept: Default::default(),
            lacks: Default::default(),
            good: AtomicU64::new(0),
        }
    }

    /// How many pieces came whole and good from the web seed so far.
    pub(super) fn fetched(&self) -> u64 {
        self.good.load(Ordering::Relaxed)
    }

    /// Piece `i`'s bytes, fetched once and checked against the torrent's SHA-1. One the web
    /// seed has otherwise joins `lacks` (logged once for each); a failure isn't kept (the next
    /// connection asks again).
    pub(super) async fn get(&self, i: u32) -> Result<Arc<Vec<u8>>, Miss> {
        let cell = {
            let mut kept = self.kept.lock().unwrap();
            let (map, order) = &mut *kept;
            let cell = map.entry(i).or_insert_with(|| {
                order.push_back(i);
                Default::default()
            });
            let cell = cell.clone();
            // The oldest go once the kept pieces pass the budget (two at least).
            let keep = (CACHE_BYTES / self.layout.piece_length.max(1)).max(2) as usize;
            while order.len() > keep {
                if let Some(old) = order.pop_front() {
                    map.remove(&old);
                }
            }
            cell
        };
        let got = cell
            .get_or_init(|| async {
                let _slot = self
                    .fetching
                    .acquire()
                    .await
                    .map_err(|_| Miss::Failed("stopped".to_owned()))?;
                let data = Arc::new(self.fetch(i).await.map_err(Miss::Failed)?);
                let (layout, bytes) = (self.layout.clone(), data.clone());
                let good = tokio::task::spawn_blocking(move || layout.matches(i, &bytes))
                    .await
                    .unwrap_or(false);
                if good {
                    self.good.fetch_add(1, Ordering::Relaxed);
                    Ok(data)
                } else {
                    Err(Miss::Differs)
                }
            })
            .await
            .clone();
        match &got {
            Err(Miss::Differs) => {
                let mut lacks = self.lacks.lock().unwrap();
                if lacks.insert(i) {
                    tracing::info!(
                        "torrents: a web seed has a piece otherwise than the torrent (its file \
                         changed since); {} such piece(s) left to the other peers",
                        lacks.len()
                    );
                }
            }
            Err(Miss::Failed(_)) => {
                let mut kept = self.kept.lock().unwrap();
                if kept.0.get(&i).is_some_and(|c| Arc::ptr_eq(c, &cell)) {
                    kept.0.remove(&i);
                    kept.1.retain(|p| *p != i);
                }
            }
            Ok(_) => {}
        }
        got
    }

    /// Piece `i` from the web seed: one range request for each file it touches; a padding
    /// file's bytes are zeros, never asked for.
    async fn fetch(&self, i: u32) -> Result<Vec<u8>, String> {
        let (from, to) = self.layout.piece(i);
        let mut out = Vec::with_capacity((to - from) as usize);
        for f in &self.layout.files {
            let (start, end) = (f.offset.max(from), (f.offset + f.len).min(to));
            if start >= end {
                continue;
            }
            if f.padding {
                out.resize(out.len() + (end - start) as usize, 0);
                continue;
            }
            let url = self
                .layout
                .url(&self.seed, f)
                .ok_or_else(|| "its address can't name the file".to_owned())?;
            self.span(&url, start - f.offset, end - f.offset, &mut out)
                .await?;
        }
        Ok(out)
    }

    /// Bytes `a..b` of the file at `url`, onto `out`. An answer cut short (archive.org's servers
    /// drop long ones under load: "early eof") goes on from the byte it got to, with a range of
    /// its own, instead of failing the piece and leaving the seed alone for a while; only tries
    /// that bring nothing count, [`CUT_TRIES`] in a row and it fails.
    async fn span(&self, url: &Url, a: u64, b: u64, out: &mut Vec<u8>) -> Result<(), String> {
        let mut at = a;
        let mut barren = 0u32;
        loop {
            let (got, cut) = self.range(url, at, b, a, out).await;
            at += got;
            if at >= b {
                return Ok(());
            }
            let why = match cut {
                Cut::Refused(why) => return Err(why),
                Cut::Broken(why) => why,
            };
            barren = if got > 0 { 0 } else { barren + 1 };
            if barren >= CUT_TRIES {
                return Err(why);
            }
            tokio::time::sleep(CUT_PAUSE * barren).await;
        }
    }

    /// One request for bytes `at..b` (of a span that started at `first`): how many came onto
    /// `out`, and why it stopped short when it did.
    async fn range(&self, url: &Url, at: u64, b: u64, first: u64, out: &mut Vec<u8>) -> (u64, Cut) {
        let resp = match self
            .client
            .get(url.clone())
            .header(reqwest::header::RANGE, format!("bytes={at}-{}", b - 1))
            .send()
            .await
        {
            Ok(resp) => resp,
            Err(e) => return (0, Cut::Broken(plain(e))),
        };
        // A server that ignores ranges sends the whole file: usable only from its start, for a
        // span that starts there and before anything of it came.
        let whole_from_start = resp.status() == reqwest::StatusCode::OK && at == 0 && first == 0;
        if resp.status() != reqwest::StatusCode::PARTIAL_CONTENT && !whole_from_start {
            return (0, Cut::Refused(format!("it answered {}", resp.status())));
        }
        let want = b - at;
        let mut got = 0u64;
        let mut resp = resp;
        while got < want {
            match resp.chunk().await {
                Ok(Some(chunk)) => {
                    let take = (chunk.len() as u64).min(want - got) as usize;
                    out.extend_from_slice(&chunk[..take]);
                    got += take as u64;
                }
                Ok(None) => return (got, Cut::Broken("it sent less than asked".into())),
                Err(e) => return (got, Cut::Broken(plain(e))),
            }
        }
        (got, Cut::Broken(String::new()))
    }
}

/// Why a web seed's answer stopped short.
enum Cut {
    /// It refused (a status that isn't the range asked for): asking again won't help.
    Refused(String),
    /// The connection broke or the answer ended early: worth going on from there.
    Broken(String),
}

/// Tries in a row that bring nothing before a piece fails (a cut that brought bytes doesn't
/// count), and the pause after each, growing.
const CUT_TRIES: u32 = 3;
const CUT_PAUSE: Duration = Duration::from_millis(300);
