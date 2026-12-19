//! One eD2k download (`Download`): its sources, its peers' blocks written into DDM's part file,
//! each part checked against its hash as it completes, its resume state, and the whole file
//! checked against the link's hash and put in place at the end.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::net::SocketAddrV4;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use mdm_engine::limiter::Limiter;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::client::{Client, ToServer};
use crate::link::FileLink;
use crate::parts::Parts;
use crate::server::Found;
use crate::state::Saved;
use crate::view::{Failure, PeerState, PeerView, Phase, View};
use crate::{Md4Hash, hash};

mod finish;
mod meter;
mod run;
mod sources;

use meter::Meter;
pub(crate) use sources::{Key, Source};

/// Events kept per download.
const EVENTS: usize = 50;

/// A download's own settings.
#[derive(Clone, Default)]
pub struct Options {
    /// Its own speed limit, bytes/s.
    pub limit: Option<u64>,
    /// The limit every download shares (the app's global one), when there is one.
    pub global: Option<Arc<Limiter>>,
}

/// What a download keeps while it runs, shared by its run, its peers and the server session.
pub(crate) struct Dl {
    pub link: FileLink,
    /// The file it becomes.
    pub dest: PathBuf,
    pub rt: tokio::runtime::Handle,
    pub file: Mutex<Option<std::fs::File>>,
    pub st: Mutex<St>,
    pub limit: Arc<Limiter>,
    pub global: Option<Arc<Limiter>>,
    pub stop: CancellationToken,
    pub wake: Notify,
}

pub(crate) struct St {
    pub phase: Phase,
    pub parts: Parts,
    /// One hash per part, once known (a one-part file's is the file's own).
    pub hashset: Option<Vec<Md4Hash>>,
    pub sources: HashMap<Key, Source>,
    pub peers: BTreeMap<u64, PeerView>,
    pub events: Events,
    pub no_servers: bool,
    pub down: Meter,
    pub up: Meter,
    pub uploaded: u64,
    /// Where its part file and resume state are.
    pub part_path: PathBuf,
    pub state_path: PathBuf,
    /// Where the file is once in place.
    pub placed: Option<PathBuf>,
    pub error: Option<String>,
    pub failure: Option<Failure>,
    /// Bytes or parts changed since the state was saved.
    pub dirty: bool,
    /// Whole-file checks that failed and sent parts to download again.
    pub rechecks: u32,
    /// The server should be told the files again (this one has its first checked part).
    pub reoffer: bool,
}

impl Dl {
    pub fn hash(&self) -> Md4Hash {
        self.link.hash
    }

    pub fn size(&self) -> u64 {
        self.link.size
    }

    pub fn name(&self) -> String {
        self.link.name.clone()
    }

    pub fn done(&self) -> bool {
        self.st.lock().unwrap().phase.ended()
    }

    pub fn stopping(&self) -> bool {
        self.stop.is_cancelled()
    }

    pub fn stop(&self) {
        self.stop.cancel();
        self.wake.notify_one();
    }

    pub fn event(&self, text: String) {
        let mut st = self.st.lock().unwrap();
        push_event(&mut st.events, text);
    }

    pub fn set_no_servers(&self, none: bool) {
        let mut st = self.st.lock().unwrap();
        st.no_servers = none && st.sources.is_empty();
    }

    /// The parts DDM has checked (what peers are told it has).
    pub fn verified(&self) -> Vec<bool> {
        self.st.lock().unwrap().parts.verified().to_vec()
    }

    pub fn hashset(&self) -> Option<Vec<Md4Hash>> {
        let st = self.st.lock().unwrap();
        st.hashset.clone().filter(|h| h.len() > 1)
    }

    /// A peer's hash set, taken when it makes the link's hash; the parts already there are
    /// checked with it. False when it doesn't.
    pub fn take_hashset(self: &Arc<Self>, hashes: &[Md4Hash]) -> bool {
        let Some(parts) = hash::check_hashset(&self.link.hash, self.size(), hashes) else {
            return false;
        };
        let unchecked = {
            let mut st = self.st.lock().unwrap();
            if st.hashset.is_some() {
                return true;
            }
            st.hashset = Some(parts);
            st.dirty = true;
            push_event(&mut st.events, "Got the parts' hashes".into());
            st.parts.unchecked()
        };
        for p in unchecked {
            self.check_part(p);
        }
        true
    }

    /// Whether DDM still needs a part `has` says the peer has.
    pub fn wants_any(&self, has: &[bool]) -> bool {
        let st = self.st.lock().unwrap();
        st.parts
            .wants_any(&|p| has.get(p).copied().unwrap_or(false))
    }

    /// The next block to ask `peer` for, among the parts it has.
    pub fn pick(&self, peer: u64, has: &[bool]) -> Option<(u64, u64)> {
        let mut st = self.st.lock().unwrap();
        let avail = sources::availability(&st.sources, st.parts.count());
        st.parts
            .pick(peer, &|p| has.get(p).copied().unwrap_or(false), &avail)
    }

    pub fn release(&self, peer: u64) {
        self.st.lock().unwrap().parts.release(peer);
    }

    /// Whether a part is being checked (one that fails downloads again).
    pub fn checking(&self) -> bool {
        let st = self.st.lock().unwrap();
        (0..st.parts.count()).any(|p| st.parts.is_checking(p))
    }

    /// Whether DDM has a checked part to share.
    pub fn shares_any(&self) -> bool {
        self.st.lock().unwrap().parts.verified().iter().any(|v| *v)
    }

    /// `data` from `peer` at `start`: written, counted, and the parts it completes checked.
    pub fn write(self: &Arc<Self>, peer: u64, start: u64, data: &[u8]) -> std::io::Result<()> {
        use std::io::{Seek, SeekFrom, Write};
        let end = start + data.len() as u64;
        if end > self.size() || data.is_empty() {
            return Err(crate::wire::bad("a block outside the file"));
        }
        if self.stopping() {
            return Ok(());
        }
        {
            let mut file = self.file.lock().unwrap();
            let f = file
                .as_mut()
                .ok_or_else(|| std::io::Error::other("the part file isn't open"))?;
            f.seek(SeekFrom::Start(start))?;
            f.write_all(data)?;
        }
        let complete = {
            let mut st = self.st.lock().unwrap();
            let complete = st.parts.received(start, end);
            st.down.add_for(peer, data.len() as u64);
            if let Some(p) = st.peers.get_mut(&peer) {
                p.downloaded += data.len() as u64;
            }
            st.dirty = true;
            complete
        };
        for p in complete {
            self.check_part(p);
        }
        Ok(())
    }

    /// Part `p` is all there: checked against its hash off the async threads, when its hash is
    /// known (else when the hash set comes, or with the whole file at the end).
    pub fn check_part(self: &Arc<Self>, p: usize) {
        let want = {
            let mut st = self.st.lock().unwrap();
            let Some(want) = st.hashset.as_ref().and_then(|h| h.get(p)).copied() else {
                return;
            };
            if st.parts.is_checking(p) || st.parts.is_verified(p) {
                return;
            }
            st.parts.checking(p, true);
            want
        };
        let me = self.clone();
        self.rt.spawn_blocking(move || {
            let (s, e) = me.st.lock().unwrap().parts.range(p);
            let got = {
                let file = me.file.lock().unwrap();
                file.as_ref().map(|f| hash::hash_range(f, s, e - s))
            };
            let mut st = me.st.lock().unwrap();
            match got {
                Some(Ok(h)) if h == want => {
                    st.parts.set_verified(p);
                    st.dirty = true;
                    // The first checked part: the file is offered from now on.
                    st.reoffer |= st.parts.verified().iter().filter(|v| **v).count() == 1;
                }
                Some(Ok(_)) => {
                    st.parts.failed(p);
                    st.dirty = true;
                    let n = p + 1;
                    push_event(
                        &mut st.events,
                        format!("Part {n}'s hash was wrong: it downloads again"),
                    );
                    tracing::info!("ed2k: part {n} of {:?} failed its hash", me.link.name);
                }
                // Not readable now (closed for the end, stopped): checked again later.
                _ => st.parts.checking(p, false),
            }
            drop(st);
            me.wake.notify_one();
        });
    }

    /// Bytes `[start, end)` when all of it is in checked parts (what DDM shares).
    pub fn read_verified(&self, start: u64, end: u64) -> Option<Vec<u8>> {
        use std::io::{Read, Seek, SeekFrom};
        if start >= end || end > self.size() {
            return None;
        }
        {
            let st = self.st.lock().unwrap();
            let (first, last) = (st.parts.part_of(start), st.parts.part_of(end - 1));
            if !(first..=last).all(|p| st.parts.is_verified(p)) {
                return None;
            }
        }
        let mut file = self.file.lock().unwrap();
        let f = file.as_mut()?;
        f.seek(SeekFrom::Start(start)).ok()?;
        let mut buf = vec![0u8; (end - start) as usize];
        f.read_exact(&mut buf).ok()?;
        Some(buf)
    }

    /// Sources a server named, or the link's.
    pub fn add_found(&self, found: &[Found], from: &str) {
        let mut st = self.st.lock().unwrap();
        let before = st.sources.len();
        for f in found {
            let key = match *f {
                Found::Direct(a) => Key::Addr(a),
                Found::Low(id) => Key::Low(id),
            };
            st.sources.entry(key).or_insert_with(Source::new);
        }
        let new = st.sources.len() - before;
        if new > 0 {
            st.no_servers = false;
            push_event(&mut st.events, format!("{new} source(s) from {from}"));
        }
        drop(st);
        self.wake.notify_one();
    }

    /// A peer's view, made or changed.
    pub fn peer(&self, id: u64, f: impl FnOnce(&mut PeerView)) {
        let mut st = self.st.lock().unwrap();
        if let Some(p) = st.peers.get_mut(&id) {
            f(p);
        }
    }

    pub fn peer_start(&self, id: u64, addr: std::net::SocketAddr, state: PeerState) {
        self.st.lock().unwrap().peers.insert(
            id,
            PeerView {
                id,
                addr,
                name: String::new(),
                state,
                speed: 0,
                downloaded: 0,
                uploaded: 0,
            },
        );
    }

    /// A peer shown in `state`: added when it isn't there yet.
    pub fn show_peer(&self, id: u64, addr: std::net::SocketAddr, state: PeerState) {
        let shown = {
            let mut st = self.st.lock().unwrap();
            st.peers.get_mut(&id).map(|p| p.state = state).is_some()
        };
        if !shown {
            self.peer_start(id, addr, state);
        }
    }

    pub fn peer_end(&self, id: u64) {
        let mut st = self.st.lock().unwrap();
        st.peers.remove(&id);
        st.down.forget(id);
        st.parts.release(id);
    }

    /// `n` bytes sent to peer `id`.
    pub fn uploaded(&self, id: u64, n: u64) {
        let mut st = self.st.lock().unwrap();
        st.uploaded += n;
        st.up.add(n);
        if let Some(p) = st.peers.get_mut(&id) {
            p.uploaded += n;
        }
    }

    /// The source `key` as a connection found it.
    pub fn source(&self, key: &Key, f: impl FnOnce(&mut Source)) {
        let mut st = self.st.lock().unwrap();
        if let Some(s) = st.sources.get_mut(key) {
            f(s);
        }
    }

    /// A connection from a client (its hello's user hash, address and client ID) that is one of
    /// this download's sources and not connected already: marked connected.
    pub fn claim(&self, user_hash: &Md4Hash, addr: SocketAddrV4, id: u32) -> Option<Key> {
        let mut st = self.st.lock().unwrap();
        let key = st
            .sources
            .iter()
            .find(|(k, s)| {
                !s.busy
                    && !s.bad
                    && (s.user_hash.as_ref() == Some(user_hash)
                        || **k == Key::Addr(addr)
                        || **k == Key::Low(id))
            })
            .map(|(k, _)| *k)?;
        let s = st.sources.get_mut(&key)?;
        s.busy = true;
        Some(key)
    }

    pub fn view(&self) -> View {
        let st = self.st.lock().unwrap();
        let queue_rank = st
            .peers
            .values()
            .filter_map(|p| match p.state {
                PeerState::Queued(r) => Some(r),
                _ => None,
            })
            .chain(st.sources.values().filter_map(|s| s.rank))
            .min();
        let mut peers: Vec<PeerView> = st.peers.values().cloned().collect();
        for p in &mut peers {
            p.speed = st.down.rate_of(p.id);
        }
        View {
            phase: st.phase,
            size: self.size(),
            done: st.parts.done.total(),
            verified: st.parts.verified_bytes(),
            ranges: st.parts.done.as_slice().to_vec(),
            speed: st.down.rate(),
            upload_speed: st.up.rate(),
            uploaded: st.uploaded,
            peers,
            sources: st.sources.values().filter(|s| !s.bad).count(),
            queue_rank,
            server: None,
            no_servers: st.no_servers,
            events: st.events.list.iter().cloned().collect(),
            events_total: st.events.total,
            file: st.placed.clone().unwrap_or_else(|| self.dest.clone()),
            error: st.error.clone(),
            failure: st.failure.clone(),
        }
    }
}

/// A download's last events, and how many there have been.
#[derive(Default)]
pub(crate) struct Events {
    list: VecDeque<(SystemTime, String)>,
    total: u64,
}

pub(crate) fn push_event(events: &mut Events, text: String) {
    if events.list.len() >= EVENTS {
        events.list.pop_front();
    }
    events.list.push_back((SystemTime::now(), text));
    events.total += 1;
}

/// A running eD2k download, as the app and the command line hold it.
pub struct Download {
    dl: Arc<Dl>,
    client: Client,
}

impl Client {
    /// Downloads `link` to `dest` (its part file and state in DDM's places for them, resumed
    /// when there).
    pub fn download(&self, link: FileLink, dest: PathBuf, opts: Options) -> Download {
        self.download_after(link, dest, opts, || {})
    }

    /// [`Self::download`], `first` done before its part file is opened, on the thread that opens
    /// it: what waits for an earlier run's files to be gone waits there, never its caller.
    pub fn download_after(
        &self,
        link: FileLink,
        dest: PathBuf,
        opts: Options,
        first: impl FnOnce() + Send + 'static,
    ) -> Download {
        let st = St {
            phase: Phase::Starting,
            parts: Parts::new(link.size),
            hashset: None,
            sources: HashMap::new(),
            peers: BTreeMap::new(),
            events: Events::default(),
            no_servers: false,
            down: Meter::default(),
            up: Meter::default(),
            uploaded: 0,
            part_path: PathBuf::new(),
            state_path: PathBuf::new(),
            placed: None,
            error: None,
            failure: None,
            dirty: false,
            rechecks: 0,
            reoffer: false,
        };
        let dl = Arc::new(Dl {
            link,
            dest,
            rt: self.inner.rt.clone(),
            file: Mutex::new(None),
            st: Mutex::new(st),
            limit: Arc::new(Limiter::new(opts.limit)),
            global: opts.global,
            stop: CancellationToken::new(),
            wake: Notify::new(),
        });
        self.inner.rt.spawn(run::run(
            self.clone(),
            self.inner.clone(),
            dl.clone(),
            Box::new(first),
        ));
        Download {
            dl,
            client: self.clone(),
        }
    }
}

impl Download {
    /// How it is now; never waits on the network.
    pub fn view(&self) -> View {
        let mut v = self.dl.view();
        if !v.phase.ended() {
            v.server = self.client.server();
        }
        v
    }

    /// Stops it where it is: its part file and state stay for a later run.
    pub fn stop(&self) {
        self.dl.stop();
    }

    pub fn set_speed_limit(&self, bps: Option<u64>) {
        self.dl.limit.set(bps);
    }

    pub fn speed_limit(&self) -> Option<u64> {
        self.dl.limit.get()
    }

    /// The link it downloads.
    pub fn link(&self) -> &FileLink {
        &self.dl.link
    }

    /// Waits until it is done, failed or stopped.
    pub async fn finished(&self) -> Phase {
        loop {
            let phase = self.dl.st.lock().unwrap().phase;
            if phase.ended() {
                return phase;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
    }
}

/// The bytes of `link`'s file already in a part file for `dest` (an earlier run's, by its state);
/// None when there is none. What a list shows before the download runs again.
pub fn saved_progress(dest: &Path, link: &FileLink) -> Option<u64> {
    let (_, _, saved) = places(dest, &link.hash, link.size);
    saved.map(|s| s.done.iter().map(|(a, b)| b.saturating_sub(*a)).sum())
}

/// What came in of `link`'s file for `from` goes on as `to`, as `mdm_engine::relocate` moves the
/// engine's own downloads. False: nothing of it is on the disk.
pub fn move_unfinished(
    from: &Path,
    to: &Path,
    link: &FileLink,
    mark: Option<&mdm_engine::FileHook>,
) -> Result<bool, mdm_engine::relocate::Stayed> {
    use mdm_engine::naming;
    use mdm_engine::relocate::{Moving, Stayed};
    let _from = naming::reserve(from).ok_or(Stayed::Running)?;
    let _to = naming::reserve(to).ok_or(Stayed::Taken)?;
    let (_, old_state, Some(mut saved)) = places(from, &link.hash, link.size) else {
        return Ok(false);
    };
    if mdm_engine::state::find_state(to).is_some() {
        return Err(Stayed::Taken);
    }
    let moved = Moving::start(&saved.part, to, &saved.done, mark)?;
    saved.part = moved.part().to_owned();
    let new_state = naming::new_state_path(to);
    let written = naming::make_folder_of(&new_state).and_then(|()| saved.write(&new_state));
    if let Err(e) = written {
        moved.back();
        return Err(e.into());
    }
    let _ = std::fs::remove_file(&old_state);
    naming::tidy_folder_of(&old_state);
    moved.done();
    Ok(true)
}

/// Where a download of `dest` keeps its part file and state: those of an earlier run of this
/// file when there, else new ones in DDM's places.
pub(crate) fn places(dest: &Path, hash: &Md4Hash, size: u64) -> (PathBuf, PathBuf, Option<Saved>) {
    for state in mdm_engine::naming::state_paths(dest) {
        if let Some(saved) = Saved::load(&state, hash, size) {
            return (saved.part.clone(), state, Some(saved));
        }
    }
    (
        mdm_engine::naming::part_path(dest),
        mdm_engine::naming::new_state_path(dest),
        None,
    )
}

/// Tells the server session something, ignoring a session that ended.
pub(crate) fn tell(client: &Client, what: ToServer) {
    let _ = client.inner.to_server.send(what);
}
