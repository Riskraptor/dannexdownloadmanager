//! LAN Boost in a download's search for other servers (`mdm_engine::sources::Finder`): each
//! paired DDM that can be reached is asked whether it has the file (`/lan/find`); one that has
//! it, or holds enough of it while it downloads it, is a candidate (`Origin::Peer`): its own
//! address and token, its certificate authority, its computer's name; the parts it holds
//! (`Watch`, asked again while it is used); the SHA-256 of its finished copy. They are proven
//! and checked as any other server is. While the download runs, the DDMs that didn't have the
//! file are asked again now and then (`later`): one that starts the same file afterwards joins.

use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use futures::StreamExt as _;
use mdm_engine::sources::{Candidate, FileFacts, Found, Have, Later, Origin};
use reqwest::header::{HeaderMap, HeaderValue};
use serde::Deserialize;

use crate::Inner;
use crate::catalog::Ask;
use crate::peers::Peer;

/// A DDM still downloading the file is used once it holds this much of it (its first parts are
/// compared with the main server's; smaller would be asked too often for too little).
const ENOUGH: u64 = 1 << 20;

/// How often the paired DDMs that didn't have the file are asked again while it downloads
/// (at once when one of them asks this DDM for a file it downloads).
const ASK_AGAIN: Duration = Duration::from_secs(2);

/// A DDM that answers none of this many questions in a row is gone.
const GONE_AFTER: u32 = 3;

/// How often a DDM still downloading the file is asked which parts it holds while it is used.
const WATCH_EVERY: Duration = Duration::from_millis(300);

/// Byte ranges `[from, to)`, in order.
type Ranges = Vec<(u64, u64)>;

/// One download's finder (`Lan::finder` makes one for each).
#[derive(Debug)]
pub(crate) struct LanFinder {
    inner: Weak<Inner>,
    /// The DDMs already named for this download: never named twice.
    named: Arc<Mutex<Vec<String>>>,
}

impl LanFinder {
    pub(crate) fn new(inner: &Arc<Inner>) -> LanFinder {
        LanFinder {
            inner: Arc::downgrade(inner),
            named: Arc::default(),
        }
    }
}

impl std::fmt::Debug for Inner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LAN Boost")
    }
}

#[derive(Deserialize)]
struct FindBack {
    files: Vec<Told>,
}

#[derive(Deserialize)]
struct Told {
    id: String,
    complete: bool,
    have: String,
    #[serde(default)]
    coming: String,
    #[serde(default)]
    sha256: Option<String>,
}

#[derive(Deserialize)]
struct HaveBack {
    complete: bool,
    have: String,
    #[serde(default)]
    coming: String,
}

/// The question for `file`.
fn ask(file: &FileFacts) -> Ask {
    let sha256 = file
        .hash
        .as_ref()
        .filter(|h| h.algo == mdm_engine::verify::Algo::Sha256)
        .map(|h| hex::encode(&h.value));
    Ask {
        url: file.url.to_string(),
        final_url: file.final_url.to_string(),
        size: file.size,
        etag: file.etag.clone(),
        modified: file.modified.clone(),
        sha256,
    }
}

/// The headers this DDM's requests to `peer` carry: its token, and this DDM's port.
pub(crate) fn headers(inner: &Inner, peer: &Peer) -> HeaderMap {
    let mut h = HeaderMap::new();
    if let Ok(v) = HeaderValue::from_str(&crate::keys::authorization(
        &peer.key(),
        &inner.me.id,
        &peer.id,
    )) {
        h.insert(reqwest::header::AUTHORIZATION, v);
    }
    if let Some(port) = inner.port() {
        h.insert("x-ddm-port", HeaderValue::from(port));
    }
    h
}

/// Asks `peer` whether it has `file`: its candidate when it has it, or enough of it.
async fn ask_one(inner: &Arc<Inner>, peer: &Peer, file: &FileFacts) -> Option<Candidate> {
    let addr = inner.addr_of(&peer.id)?;
    let client = inner.client(peer)?;
    let h = headers(inner, peer);
    let r = client
        .post(format!("https://{addr}/lan/find"))
        .headers(h.clone())
        .json(&ask(file))
        .send()
        .await
        .ok()?;
    if !r.status().is_success() {
        return None;
    }
    let back: FindBack = r.json().await.ok()?;
    let told = back.files.into_iter().next()?;
    let have = if told.complete {
        None
    } else {
        let held = crate::ranges::parse(&told.have, file.size)?;
        if crate::ranges::total(&held) < ENOUGH {
            return None;
        }
        let coming = crate::ranges::parse(&told.coming, file.size).unwrap_or_default();
        Some(Watch::start(
            inner,
            peer,
            addr,
            &told.id,
            file.size,
            (held, coming),
        ))
    };
    let vouched = told
        .sha256
        .filter(|_| told.complete)
        .and_then(|s| hex::decode(s).ok())
        .filter(|v| v.len() == 32)
        .map(|value| mdm_engine::verify::Hash {
            algo: mdm_engine::verify::Algo::Sha256,
            value,
        });
    let url = format!("https://{addr}/lan/file/{}", told.id)
        .parse()
        .ok()?;
    let mut h = h;
    h.remove("x-ddm-port");
    Some(Candidate {
        headers: h,
        label: Some(peer.name.clone()),
        local: true,
        roots: vec![peer.ca()],
        have: have.map(|w| w as Arc<dyn Have>),
        vouched,
        ..Candidate::new(url, Origin::Peer)
    })
}

impl mdm_engine::sources::Finder for LanFinder {
    fn name(&self) -> &str {
        "LAN Boost"
    }

    fn find<'a>(
        &'a self,
        file: &'a FileFacts,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Found> + Send + 'a>> {
        Box::pin(async move {
            let Some(inner) = self.inner.upgrade().filter(|i| i.on()) else {
                return Found::default();
            };
            let peers = inner.peers.lock().unwrap().list();
            let inner = &inner;
            let asks = peers
                .iter()
                .map(|p| async move { ask_one(inner, p, file).await.map(|c| (p.id.clone(), c)) });
            let mut candidates = Vec::new();
            for (id, c) in futures::future::join_all(asks).await.into_iter().flatten() {
                self.named.lock().unwrap().push(id);
                candidates.push(c);
            }
            Found {
                candidates,
                ..Found::default()
            }
        })
    }

    fn later(&self, file: &FileFacts) -> Option<Later> {
        let (inner, named) = (self.inner.clone(), self.named.clone());
        let file = file.clone();
        let stream = futures::stream::unfold((), move |()| {
            let (inner, file, named) = (inner.clone(), file.clone(), named.clone());
            async move {
                loop {
                    {
                        let woken = inner.upgrade()?;
                        let asked = woken.asked.notified();
                        tokio::select! {
                            () = tokio::time::sleep(ASK_AGAIN) => {}
                            () = asked => {}
                        }
                    }
                    let inner = inner.upgrade().filter(|i| i.on())?;
                    // Only those heard from lately: one that is off isn't asked again and again.
                    let peers = inner.peers.lock().unwrap().list();
                    for p in peers.into_iter().filter(|p| inner.is_online(&p.id)) {
                        if named.lock().unwrap().contains(&p.id) {
                            continue;
                        }
                        if let Some(c) = ask_one(&inner, &p, &file).await {
                            named.lock().unwrap().push(p.id.clone());
                            return Some((c, ()));
                        }
                    }
                }
            }
        });
        Some(stream.boxed())
    }
}

/// What a DDM still downloading the file holds: asked again every `WATCH_EVERY` while the
/// download uses it (the task ends once it is dropped, or the other DDM has all of it).
#[derive(Debug)]
struct Watch {
    held: Mutex<Option<Vec<(u64, u64)>>>,
    coming: Mutex<Vec<(u64, u64)>>,
    gone: std::sync::atomic::AtomicBool,
}

impl Have for Watch {
    fn ranges(&self) -> Option<Vec<(u64, u64)>> {
        self.held.lock().unwrap().clone()
    }

    fn coming(&self) -> Vec<(u64, u64)> {
        self.coming.lock().unwrap().clone()
    }

    fn gone(&self) -> bool {
        self.gone.load(std::sync::atomic::Ordering::Relaxed)
    }
}

impl Watch {
    fn start(
        inner: &Arc<Inner>,
        peer: &Peer,
        addr: std::net::SocketAddr,
        id: &str,
        size: u64,
        (held, coming): (Ranges, Ranges),
    ) -> Arc<Watch> {
        let w = Arc::new(Watch {
            held: Mutex::new(Some(held)),
            coming: Mutex::new(coming),
            gone: Default::default(),
        });
        let weak = Arc::downgrade(&w);
        let (client, h) = (inner.client(peer), headers(inner, peer));
        let url = format!("https://{addr}/lan/have/{id}");
        inner.rt.spawn(async move {
            let Some(client) = client else { return };
            let mut failed = 0;
            loop {
                tokio::time::sleep(WATCH_EVERY).await;
                if weak.strong_count() == 0 {
                    return;
                }
                let back = match client.get(&url).headers(h.clone()).send().await {
                    Ok(r) if r.status().is_success() => r.json::<HaveBack>().await.ok(),
                    _ => None,
                };
                let Some(w) = weak.upgrade() else { return };
                let Some(back) = back else {
                    failed += 1;

                    if failed >= GONE_AFTER {
                        w.gone.store(true, std::sync::atomic::Ordering::Relaxed);
                        return;
                    }
                    continue;
                };
                failed = 0;
                if back.complete {
                    *w.held.lock().unwrap() = None;
                    w.coming.lock().unwrap().clear();
                    return;
                }
                *w.coming.lock().unwrap() =
                    crate::ranges::parse(&back.coming, size).unwrap_or_default();
                // Only ever more: a DDM whose parts shrink (its download started over) keeps
                // what it said, and its next answer that lacks them fails and drops it.
                if let Some(now) = crate::ranges::parse(&back.have, size) {
                    let mut held = w.held.lock().unwrap();
                    if let Some(old) = held.as_ref()
                        && crate::ranges::total(&now) >= crate::ranges::total(old)
                    {
                        *held = Some(now);
                    }
                }
            }
        });
        w
    }
}
