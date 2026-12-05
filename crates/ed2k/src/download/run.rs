//! A download's run: its part file opened (or resumed), its sources tried within the peer limit,
//! its phase kept, its state saved now and then, and its end.

use std::time::{Duration, Instant};

use super::finish::{End, finish};
use super::*;
use crate::client::Inner;
use crate::parts::Ranges;

/// How often the state is saved while bytes come.
const SAVE_EVERY: Duration = Duration::from_secs(10);

pub(super) async fn run(client: Client, inner: Arc<Inner>, dl: Arc<Dl>) {
    let opened = {
        let dl = dl.clone();
        tokio::task::spawn_blocking(move || open(&dl)).await
    };
    if let Err(e) = opened.map_err(std::io::Error::other).and_then(|r| r) {
        fail(
            &dl,
            Failure::Disk(e.to_string()),
            format!("The part file: {e}"),
        );
        return;
    }
    // Registered: the server session offers it and asks for its sources.
    let hash = dl.hash();
    inner.downloads.lock().unwrap().insert(hash, dl.clone());
    client.ensure_running();
    inner.wake.notify_one();
    tell(&client, ToServer::Sources(hash));
    tell(&client, ToServer::Offer);
    if !dl.link.part_hashes.is_empty() && !dl.take_hashset(&dl.link.part_hashes) {
        dl.event("The link's part hashes don't make its hash: left out".into());
    }
    for source in dl.link.sources.clone() {
        let dl = dl.clone();
        inner.rt.spawn(async move {
            let found = tokio::net::lookup_host((source.host.as_str(), source.port))
                .await
                .map(|addrs| {
                    addrs
                        .filter_map(|a| match a {
                            std::net::SocketAddr::V4(v4) => Some(Found::Direct(v4)),
                            std::net::SocketAddr::V6(_) => None,
                        })
                        .take(1)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            dl.add_found(&found, "the link");
        });
    }
    {
        let mut st = dl.st.lock().unwrap();
        if st.phase == Phase::Starting {
            st.phase = Phase::Searching;
        }
    }

    let mut saved_at = Instant::now();
    loop {
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(1)) => {}
            () = dl.wake.notified() => {}
            () = dl.stop.cancelled() => {}
        }
        if dl.stopping() {
            break;
        }
        if ready(&dl) {
            match finish(&dl).await {
                End::Again => continue,
                End::Done | End::Failed => break,
            }
        }
        connect(&client, &inner, &dl);
        phase(&dl);
        if std::mem::take(&mut dl.st.lock().unwrap().reoffer) {
            tell(&client, ToServer::Offer);
        }
        if saved_at.elapsed() >= SAVE_EVERY {
            saved_at = Instant::now();
            save(&dl);
        }
    }

    // The end: what is there kept for a later run, the connections ended.
    let ended = dl.st.lock().unwrap().phase;
    if !ended.ended() {
        save(&dl);
        dl.st.lock().unwrap().phase = Phase::Stopped;
    }
    dl.stop.cancel();
    *dl.file.lock().unwrap() = None;
    inner
        .downloads
        .lock()
        .unwrap()
        .retain(|h, d| *h != hash || !Arc::ptr_eq(d, &dl));
    tell(&client, ToServer::Offer);
}

/// The part file opened, and the state of an earlier run of this file taken when there; a new
/// part file is sparse and the file's size.
fn open(dl: &Dl) -> std::io::Result<()> {
    let (part, state, saved) = places(&dl.dest, &dl.link.hash, dl.size());
    mdm_engine::naming::make_folder_of(&part)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&part)?;
    let len = file.metadata()?.len();
    let mut st = dl.st.lock().unwrap();
    let saved = saved.filter(|_| len == dl.size());
    match saved {
        Some(saved) => {
            let size = dl.size();
            let ranges = saved
                .done
                .iter()
                .map(|&(s, e)| (s.min(size), e.min(size)))
                .collect();
            st.parts.done = Ranges::from_vec(ranges);
            if let Some(h) = saved.hashes() {
                st.hashset = hash::check_hashset(&dl.link.hash, size, &h);
            }
            for p in saved.verified {
                if p < st.parts.count() && st.parts.complete(p) {
                    st.parts.set_verified(p);
                }
            }
            let (done, total) = (st.parts.done.total(), size);
            push_event(
                &mut st.events,
                format!("Resuming: {done} of {total} bytes already here"),
            );
        }
        None => {
            file.set_len(0)?;
            if dl.size() >= mdm_engine::sparse::MIN_SIZE {
                mdm_engine::sparse::set(&file, true);
            }
            file.set_len(dl.size())?;
            push_event(&mut st.events, "Started".into());
        }
    }
    if st.parts.count() == 1 {
        st.hashset = Some(vec![dl.link.hash]);
    }
    st.part_path = part;
    st.state_path = state;
    drop(st);
    *dl.file.lock().unwrap() = Some(file);
    Ok(())
}

/// Whether the whole file can be checked: every part checked, or every byte there with no hash
/// set to check parts by (the whole file's hash decides then).
fn ready(dl: &Arc<Dl>) -> bool {
    let unchecked = {
        let st = dl.st.lock().unwrap();
        if st.parts.all_verified() {
            return true;
        }
        if !st.parts.all_complete() {
            return false;
        }
        if st.hashset.is_none() {
            return (0..st.parts.count()).all(|p| !st.parts.is_checking(p));
        }
        st.parts.unchecked()
    };
    // Complete parts not checked yet (their hashes came late): checked now.
    for p in unchecked {
        dl.check_part(p);
    }
    false
}

/// Connections to sources due, within the peer limit; a low-ID source asked to call back (when
/// DDM can take its connection).
fn connect(client: &Client, inner: &Arc<Inner>, dl: &Arc<Dl>) {
    let cfg = inner.cfg();
    let t = cfg.timings;
    let mut st = dl.st.lock().unwrap();
    let busy = st.sources.values().filter(|s| s.busy).count();
    if busy >= cfg.max_peers {
        return;
    }
    let now = Instant::now();
    let mut ready: Vec<(Key, u32)> = st
        .sources
        .iter()
        .filter(|(_, s)| !s.busy && !s.bad && s.next_try <= now)
        .map(|(k, s)| (*k, s.fails))
        .collect();
    // Those that never failed first, direct ones before callbacks.
    ready.sort_by_key(|(k, fails)| (*fails, matches!(k, Key::Low(_))));
    for (key, _) in ready.into_iter().take(cfg.max_peers - busy) {
        let Some(s) = st.sources.get_mut(&key) else {
            continue;
        };
        match key {
            Key::Addr(addr) => {
                s.busy = true;
                inner
                    .rt
                    .spawn(crate::peer::to_source(inner.clone(), dl.clone(), key, addr));
            }
            Key::Low(id) => {
                s.next_try = now + t.retry_source;
                if inner.high_id() {
                    tell(client, ToServer::Callback(id));
                }
            }
        }
    }
}

/// The phase from the peers: downloading from any, else waiting in a queue, else searching.
fn phase(dl: &Dl) {
    let mut st = dl.st.lock().unwrap();
    if matches!(st.phase, Phase::Verifying) || st.phase.ended() {
        return;
    }
    let downloading = st.peers.values().any(|p| p.state == PeerState::Downloading);
    let queued = st
        .peers
        .values()
        .any(|p| matches!(p.state, PeerState::Queued(_)))
        || st.sources.values().any(|s| s.rank.is_some() && !s.bad);
    st.phase = if downloading {
        Phase::Downloading
    } else if queued {
        Phase::Queued
    } else {
        Phase::Searching
    };
}

/// The state written when something changed (the part file's bytes on the disk first: the state
/// never names bytes that aren't there).
pub(super) fn save(dl: &Dl) {
    let (saved, path) = {
        let mut st = dl.st.lock().unwrap();
        if !st.dirty {
            return;
        }
        st.dirty = false;
        let mut saved = Saved::new(&dl.link.hash, dl.size(), st.part_path.clone());
        saved.done = st.parts.done.as_slice().to_vec();
        saved.verified = (0..st.parts.count())
            .filter(|p| st.parts.is_verified(*p))
            .collect();
        if let Some(h) = st.hashset.as_ref().filter(|h| h.len() > 1) {
            saved.set_hashes(h);
        }
        (saved, st.state_path.clone())
    };
    if let Some(f) = dl.file.lock().unwrap().as_ref()
        && let Err(e) = f.sync_data()
    {
        tracing::warn!("ed2k: flushing the part file: {e}");
        return;
    }
    if let Err(e) = saved.write(&path) {
        tracing::warn!("ed2k: saving {}: {e}", path.display());
        dl.st.lock().unwrap().dirty = true;
    }
}

/// The download failed: said, and it ends.
pub(super) fn fail(dl: &Dl, failure: Failure, text: String) {
    let mut st = dl.st.lock().unwrap();
    tracing::warn!("ed2k: {}: {text}", dl.link.name);
    push_event(&mut st.events, text.clone());
    st.error = Some(text);
    st.failure = Some(failure);
    st.phase = Phase::Failed;
    drop(st);
    dl.stop.cancel();
}
