//! The servers a download's ranges come from (`Sources`): the main address, a Metalink's mirrors
//! and the other servers found with the same file (`crate::sources`). Each connection takes one
//! for each part (`Sources::pick`, by `sources::schedule`'s rules), and its bytes are noted by
//! server while there are several (`note_written`), for the end's checks and repairs. A server
//! that fails, slows down or serves another file is left out (`drop_source`, `strike`), never the
//! download; the main address's resume rules and validators stay its own.

use super::*;
use crate::sources::schedule::{self, Slot};
use crate::sources::{Origin, live};

/// The address ranges are fetched from, with its own client and headers. `generation` counts
/// signed-link refreshes of the primary address.
#[derive(Clone)]
pub(super) struct Target {
    pub(super) client: Client,
    pub(super) url: Url,
    pub(super) headers: HeaderMap,
    /// A POST download's body for this address (None: GET; see `post_for`).
    pub(super) post: Option<Bytes>,
    pub(super) generation: u64,
}

/// Failures of another server mid-answer before it is left out (a cut answer, a stall).
const STRIKES: u32 = 2;

/// Connections move to a better server one at a time, at most this often (`should_move`): each
/// move costs a new request, and the next one is decided on what the last one brought.
const MOVE_EVERY: Duration = Duration::from_millis(100);

/// Byte ranges `[from, to)`, in order.
pub(super) type Ranges = Vec<(u64, u64)>;

/// Written ranges noted by server: the index of the bytes another server sent before a resume
/// (which one isn't known).
pub(super) const EARLIER: usize = usize::MAX;

/// One server the download's ranges may come from.
pub(super) struct Source {
    /// 0: the main address; others in the order they came.
    pub(super) index: usize,
    /// Where it came from (None: the main address).
    pub(super) origin: Option<Origin>,
    /// Another server's address, headers (its own, never the download's) and its connections'
    /// clients, one each (as the main address's `Lanes`). The main address's: `Ctx`'s.
    pub(super) target: Option<Target>,
    pub(super) lanes: Option<Lanes>,
    /// `host` or `host:port`, as shown.
    pub(super) place: String,
    pub(super) out: AtomicBool,
    pub(super) active: std::sync::atomic::AtomicU32,
    pub(super) cap: std::sync::atomic::AtomicU32,
    /// What one of its connections receives (a running average), bytes/s; 0 unknown.
    pub(super) speed: std::sync::atomic::AtomicU64,
    /// `speed` comes from this download's transfers, not only a probe.
    pub(super) measured: AtomicBool,
    /// The best one of its connections sustained (shedding a slow connection to it).
    /// Its quickest answer, ms (u64::MAX unknown).
    pub(super) setup_ms: std::sync::atomic::AtomicU64,
    pub(super) strikes: std::sync::atomic::AtomicU32,
    /// What it holds when only parts of the file (another DDM still downloading it).
    pub(super) have: Option<Arc<dyn crate::sources::Have>>,
    /// The hash its own copy has, as it says (`Candidate::vouched`).
    pub(super) vouched: Option<crate::verify::Hash>,
    /// Another computer's DDM, `place` its computer's name.
    pub(super) peer: bool,
}

impl Source {
    pub(super) fn new(
        index: usize,
        origin: Option<Origin>,
        target: Option<Target>,
        lanes: Option<Lanes>,
        place: String,
        cap: u32,
    ) -> Source {
        Source {
            index,
            origin,
            target,
            lanes,
            place,
            out: AtomicBool::new(false),
            active: Default::default(),
            cap: cap.into(),
            speed: Default::default(),
            measured: AtomicBool::new(false),
            setup_ms: u64::MAX.into(),
            strikes: Default::default(),
            have: None,
            vouched: None,
            peer: false,
        }
    }

    pub(super) fn is_main(&self) -> bool {
        self.index == 0
    }

    /// The ranges it holds now when only parts of the file; None: all of it.
    pub(super) fn holds(&self) -> Option<Vec<(u64, u64)>> {
        self.have.as_ref().and_then(|h| h.ranges())
    }

    /// What its next request is expected to do, for the planner's paced splits.
    pub(super) fn pace(&self, fallback_setup: Duration) -> Option<crate::planner::Pace> {
        let speed = self.speed.load(Ordering::Relaxed);
        let setup = match self.setup_ms.load(Ordering::Relaxed) {
            u64::MAX => fallback_setup,
            ms => Duration::from_millis(ms),
        };
        (speed > 0).then_some(crate::planner::Pace { speed, setup })
    }

    /// One of its connections received at `speed` (bytes/s) for a while.
    pub(super) fn measure(&self, speed: u64) {
        if speed == 0 {
            return;
        }
        let old = if self.measured.swap(true, Ordering::Relaxed) {
            self.speed.load(Ordering::Relaxed)
        } else {
            0
        };
        self.speed
            .store(schedule::blend(old, speed), Ordering::Relaxed);
    }

    /// Connection `id`'s client for it (another server's).
    pub(super) fn client(&self, id: WorkerId) -> Option<Client> {
        self.lanes.as_ref().map(|l| l.client(id))
    }

    fn slot(&self) -> Slot {
        Slot {
            active: self.active.load(Ordering::Relaxed),
            cap: self.cap.load(Ordering::Relaxed),
            speed: self.speed.load(Ordering::Relaxed),
            measured: self.measured.load(Ordering::Relaxed),
            out: self.out.load(Ordering::Relaxed),
        }
    }
}

/// A connection's hold on a source for one part: let go when dropped.
pub(super) struct Picked {
    sources: Arc<Sources>,
    pub(super) src: Arc<Source>,
    id: WorkerId,
}

impl Picked {
    /// Its address: the main address's target now, or the other server's.
    pub(super) fn target(&self, ctx: &Ctx) -> Target {
        self.src.target.clone().unwrap_or_else(|| ctx.target())
    }

    /// The other server (None: the main address), as `request` takes it.
    pub(super) fn mirror(&self) -> Option<&Source> {
        (!self.src.is_main()).then_some(&*self.src)
    }
}

impl Source {
    /// The host it is on.
    pub(super) fn host(&self, ctx: &Ctx) -> String {
        match &self.target {
            Some(t) => t.url.host_str().unwrap_or("").to_owned(),
            None => ctx.host(),
        }
    }
}

impl Drop for Picked {
    fn drop(&mut self) {
        self.src.active.fetch_sub(1, Ordering::Relaxed);
        let mut w = self.sources.by_worker.lock().unwrap();
        if w.get(&self.id) == Some(&self.src.index) {
            w.remove(&self.id);
        }
    }
}

/// The download's sources (see the module).
pub(super) struct Sources {
    list: std::sync::RwLock<Vec<Arc<Source>>>,
    /// Proven servers waiting for one in use to be left out (indexed when they come in).
    spare: Mutex<Vec<Source>>,
    /// A source came in: the supervisor may open more connections.
    pub(super) changed: tokio::sync::Notify,
    /// What each source wrote (`[from, to)`, its index), while more than one was ever in.
    written: Mutex<Vec<(u64, u64, usize)>>,
    /// Each connection's source now.
    by_worker: Mutex<std::collections::HashMap<WorkerId, usize>>,
    /// More than one source was ever in.
    multi: AtomicBool,
    /// A hash found for the file while looking for servers (published by its project), and
    /// piece hashes: what proves the other servers' bytes when the download had none.
    pub(super) found: Mutex<(
        Option<crate::verify::Hash>,
        Option<Arc<crate::verify::Pieces>>,
    )>,
    /// The download's progress window shows its servers (`live`) while this is held.
    shown: Mutex<Option<live::Shown>>,
    /// When a connection last moved to another server (`should_move`).
    moved: Mutex<Option<std::time::Instant>>,
}

impl Sources {
    /// The main address alone (`place`).
    pub(super) fn new(place: String) -> Arc<Sources> {
        Arc::new(Sources {
            list: std::sync::RwLock::new(vec![Arc::new(Source::new(
                0,
                None,
                None,
                None,
                place,
                u32::MAX,
            ))]),
            spare: Default::default(),
            changed: Default::default(),
            written: Default::default(),
            by_worker: Default::default(),
            multi: AtomicBool::new(false),
            found: Default::default(),
            shown: Default::default(),
            moved: Default::default(),
        })
    }

    pub(super) fn get(&self, i: usize) -> Option<Arc<Source>> {
        self.list.read().unwrap().get(i).cloned()
    }

    pub(super) fn main(&self) -> Arc<Source> {
        self.list.read().unwrap()[0].clone()
    }

    /// Every source in, the main address first.
    pub(super) fn all(&self) -> Vec<Arc<Source>> {
        self.list.read().unwrap().clone()
    }

    /// The other servers (in use or left out).
    pub(super) fn others(&self) -> usize {
        self.list.read().unwrap().len() - 1
    }

    /// Whether more than one source was ever in.
    pub(super) fn is_multi(&self) -> bool {
        self.multi.load(Ordering::Relaxed)
    }

    /// Another server proven the same file (`make` given its index): in use if fewer than
    /// `schedule::IN_USE` are (returned), else a spare. Shows the download's servers in its
    /// progress window (`file`) from the first one on.
    pub(super) fn add(
        self: &Arc<Self>,
        file: Option<&Path>,
        make: impl FnOnce(usize) -> Source,
    ) -> Option<Arc<Source>> {
        let src = {
            let mut list = self.list.write().unwrap();
            let made = make(list.len());
            let in_use = list
                .iter()
                .filter(|s| !s.is_main() && !s.out.load(Ordering::Relaxed))
                .count();
            if in_use >= schedule::IN_USE {
                drop(list);
                self.spare.lock().unwrap().push(made);
                return None;
            }
            let src = Arc::new(made);
            list.push(src.clone());
            src
        };
        self.multi.store(true, Ordering::Relaxed);
        if let Some(file) = file {
            let mut shown = self.shown.lock().unwrap();
            if shown.is_none() {
                let view: Arc<dyn live::View> = self.clone();
                *shown = Some(live::show(file, Arc::downgrade(&view)));
            }
        }
        self.changed.notify_one();
        Some(src)
    }

    /// The source connection `id` asks for its next part (`schedule::choose`), held until the
    /// returned guard drops; the main address when `main_only` (the first answer's connection).
    /// The main address is left out only while another source is in. None: all are full.
    pub(super) fn pick(self: &Arc<Self>, id: WorkerId, main_only: bool) -> Option<Picked> {
        self.pick_with(id, main_only, None)
    }

    /// `pick`, any source but `except` (one that holds only parts of the file, none of them
    /// left to fetch now).
    pub(super) fn pick_except(self: &Arc<Self>, id: WorkerId, except: usize) -> Option<Picked> {
        self.pick_with(id, false, Some(except))
    }

    fn pick_with(
        self: &Arc<Self>,
        id: WorkerId,
        main_only: bool,
        except: Option<usize>,
    ) -> Option<Picked> {
        let list = self.list.read().unwrap();
        let chosen = if main_only || (list.len() == 1 && except.is_none()) {
            0
        } else {
            let mut slots: Vec<Slot> = list.iter().map(|s| s.slot()).collect();
            let others_in = slots[1..]
                .iter()
                .enumerate()
                .any(|(i, s)| !s.out && Some(i + 1) != except);
            if !others_in {
                slots[0].out = false;
            }
            if let Some(slot) = except.and_then(|i| slots.get_mut(i)) {
                slot.out = true;
            }
            schedule::choose(&slots)?
        };
        let src = list[chosen].clone();
        drop(list);
        src.active.fetch_add(1, Ordering::Relaxed);
        self.by_worker.lock().unwrap().insert(id, chosen);
        Some(Picked {
            sources: self.clone(),
            src,
            id,
        })
    }

    /// Source `i` is left out for the rest of the download, for `why` (said once); a spare
    /// takes its place.
    pub(super) fn drop_source(&self, i: usize, why: &str, shared: &Shared) {
        let Some(src) = self.get(i) else { return };
        if src.is_main() || src.out.swap(true, Ordering::Relaxed) {
            return;
        }
        let what = match src.origin {
            Some(Origin::Metalink) => "Metalink mirror",
            _ => "Other server",
        };
        shared.event(format!(
            "{what} {}: {why}; not used for the rest of this download",
            src.place
        ));
        let spare = self.spare.lock().unwrap().pop();
        if let Some(mut s) = spare {
            let mut list = self.list.write().unwrap();
            s.index = list.len();
            let place = s.place.clone();
            list.push(Arc::new(s));
            drop(list);
            shared.event(format!("Other server {place} used instead"));
            self.changed.notify_one();
        }
    }

    /// Source `i` failed a request (`why`): left out at its `STRIKES`th.
    pub(super) fn strike(&self, i: usize, why: &str, shared: &Shared) {
        if let Some(src) = self.get(i)
            && !src.is_main()
            && src.strikes.fetch_add(1, Ordering::Relaxed) + 1 >= STRIKES
        {
            self.drop_source(i, why, shared);
        }
    }

    /// The connections the sources in allow together, at most `wanted`; and on top, those of
    /// other computers' DDMs on the home network (they take nothing from the internet's).
    pub(super) fn workers(&self, wanted: u32) -> u32 {
        let list = self.list.read().unwrap();
        let slots: Vec<Slot> = list.iter().filter(|s| !s.peer).map(|s| s.slot()).collect();
        let lan: u32 = list
            .iter()
            .filter(|s| s.peer && !s.out.load(Ordering::Relaxed))
            .map(|s| s.cap.load(Ordering::Relaxed))
            .fold(0, u32::saturating_add);
        schedule::workers(wanted, &slots).saturating_add(lan)
    }

    /// The connections on servers that aren't another computer's DDM now.
    pub(super) fn internet_active(&self) -> u32 {
        self.list
            .read()
            .unwrap()
            .iter()
            .filter(|s| !s.peer)
            .map(|s| s.active.load(Ordering::Relaxed))
            .sum()
    }

    /// Whether a connection on source `i` receiving `speed` (`measured`: for long enough)
    /// should end its request and go on with its part on a better server
    /// (`schedule::move_to`); one connection per `MOVE_EVERY`.
    pub(super) fn should_move(&self, i: usize, speed: u64, measured: bool) -> bool {
        // Never to a server that holds only parts of the file: the part may not be there.
        let slots = self.slots_but_partial(i);
        if schedule::move_to(&slots, i, speed, measured).is_none() {
            return false;
        }
        let mut moved = self.moved.lock().unwrap();
        if moved.is_some_and(|t| t.elapsed() < MOVE_EVERY) {
            return false;
        }
        *moved = Some(std::time::Instant::now());
        true
    }

    /// Whether source `i` is too slow to keep (`schedule::too_slow`), beside the others that
    /// hold the whole file (a DDM next door that holds parts of it doesn't make a server slow).
    pub(super) fn too_slow(&self, i: usize) -> bool {
        schedule::too_slow(&self.slots_but_partial(i), i)
    }

    /// Every source's slot, those holding only parts of the file left out (but `i`).
    fn slots_but_partial(&self, i: usize) -> Vec<Slot> {
        self.list
            .read()
            .unwrap()
            .iter()
            .map(|s| {
                let mut slot = s.slot();
                if s.index != i && s.have.is_some() && s.holds().is_some() {
                    slot.out = true;
                }
                slot
            })
            .collect()
    }

    /// Connection `id` waits for source `i` (another DDM) to get more of the file: the progress
    /// window shows it as that source's until it picks again.
    pub(super) fn note_waiting(&self, id: WorkerId, i: usize) {
        self.by_worker.lock().unwrap().insert(id, i);
    }

    /// Whether a source in use holds only parts of the file now: it may get more.
    pub(super) fn awaits_parts(&self) -> bool {
        self.list
            .read()
            .unwrap()
            .iter()
            .any(|s| !s.out.load(Ordering::Relaxed) && s.holds().is_some())
    }

    /// What the sources in use that hold only parts of the file have, and what their own
    /// connections are fetching (`Planner::assign_avoiding`), each merged. Those that went
    /// away are left out first.
    pub(super) fn left_to_others(&self, shared: &Shared) -> (Ranges, Ranges) {
        let partial: Vec<Arc<Source>> = self
            .all()
            .into_iter()
            .filter(|s| !s.out.load(Ordering::Relaxed) && s.have.is_some())
            .collect();
        let (mut theirs, mut coming) = (Vec::new(), Vec::new());
        for s in partial {
            let Some(have) = &s.have else { continue };
            if have.gone() {
                self.drop_source(s.index, "it went away", shared);
                continue;
            }
            if let Some(h) = have.ranges() {
                theirs.extend(h);
                coming.extend(have.coming());
            }
        }
        (
            crate::sources::proof::merged(theirs),
            crate::sources::proof::merged(coming),
        )
    }

    /// Connection `id` wrote `[at, at + n)`: noted under its source while there are several.
    pub(super) fn note_written(&self, id: WorkerId, at: u64, n: u64) {
        if n == 0 || !self.is_multi() {
            return;
        }
        let src = self
            .by_worker
            .lock()
            .unwrap()
            .get(&id)
            .copied()
            .unwrap_or(0);
        let mut w = self.written.lock().unwrap();
        // The connection's last range, continued.
        if let Some(last) = w
            .iter_mut()
            .rev()
            .take(64)
            .find(|r| r.2 == src && r.1 == at)
        {
            last.1 = at + n;
        } else {
            w.push((at, at + n, src));
        }
    }

    /// Bytes another server sent before a resume (`ResumeState::foreign`).
    pub(super) fn note_earlier(&self, ranges: &[(u64, u64)]) {
        if ranges.is_empty() {
            return;
        }
        self.multi.store(true, Ordering::Relaxed);
        self.written
            .lock()
            .unwrap()
            .extend(ranges.iter().map(|&(a, b)| (a, b, EARLIER)));
    }

    /// What each source other than the main address wrote, merged, by source.
    pub(super) fn foreign(&self) -> Vec<(usize, Vec<(u64, u64)>)> {
        let w = self.written.lock().unwrap();
        let mut by: std::collections::BTreeMap<usize, Vec<(u64, u64)>> = Default::default();
        for &(a, b, s) in w.iter().filter(|r| r.2 != 0) {
            by.entry(s).or_default().push((a, b));
        }
        by.into_iter()
            .map(|(s, r)| (s, crate::sources::proof::merged(r)))
            .collect()
    }

    /// Every byte another server wrote, merged (for the resume state).
    pub(super) fn foreign_ranges(&self) -> Vec<(u64, u64)> {
        crate::sources::proof::merged(self.foreign().into_iter().flat_map(|(_, r)| r).collect())
    }

    /// `ranges` are fetched again: what was written there is no one's any more.
    pub(super) fn forget(&self, ranges: &[(u64, u64)]) {
        let mut w = self.written.lock().unwrap();
        let mut kept = Vec::with_capacity(w.len());
        for &(a, b, s) in w.iter() {
            let mut parts = vec![(a, b)];
            for &(x, y) in ranges {
                parts = parts
                    .into_iter()
                    .flat_map(|(p, q)| {
                        if y <= p || q <= x {
                            vec![(p, q)]
                        } else {
                            [(p, x.max(p)), (y.min(q), q)]
                                .into_iter()
                                .filter(|(m, n)| n > m)
                                .collect()
                        }
                    })
                    .collect();
            }
            kept.extend(parts.into_iter().map(|(p, q)| (p, q, s)));
        }
        *w = kept;
    }

    /// Pieces `bad` failed their check: the other servers that wrote any of them are left out;
    /// when only the main address did, it is (while another source is still in), so that they
    /// come from elsewhere next time.
    pub(super) fn blame(
        &self,
        bad: &[usize],
        pieces: &crate::verify::Pieces,
        size: u64,
        shared: &Shared,
    ) {
        let mut who = HashSet::new();
        for &(from, to, at) in self.written.lock().unwrap().iter() {
            if bad.iter().any(|&p| {
                let (start, end) = pieces.range(p, size);
                from < end && start < to
            }) {
                who.insert(at);
            }
        }
        for at in &who {
            if *at > 0 && *at != EARLIER {
                self.drop_source(*at, "it sent data that failed the piece check", shared);
            }
        }
        let main = self.main();
        if who.len() == 1 && who.contains(&0) && !main.out.swap(true, Ordering::Relaxed) {
            shared.event(
                "The main address sent data that failed the piece check; those pieces come \
                 from the other servers"
                    .to_owned(),
            );
        }
    }

    /// Every other server left out (their bytes are fetched again from the main address).
    pub(super) fn only_main(&self, why: &str, shared: &Shared) {
        for s in self.all().iter().skip(1) {
            self.drop_source(s.index, why, shared);
        }
        self.spare.lock().unwrap().clear();
        self.main().out.store(false, Ordering::Relaxed);
    }
}

impl live::View for Sources {
    fn live(&self) -> live::Live {
        let list = self.list.read().unwrap();
        let by = self.by_worker.lock().unwrap();
        let mut used: Vec<usize> = by.values().copied().collect();
        used.sort_unstable();
        used.dedup();
        let servers = used
            .iter()
            .filter_map(|&i| list.get(i).map(|s| s.place.clone()))
            .collect();
        let mut connections: Vec<(u32, String)> = by
            .iter()
            .filter_map(|(&id, &i)| list.get(i).map(|s| (id, s.place.clone())))
            .collect();
        connections.sort_unstable();
        let peers = list
            .iter()
            .filter(|s| s.peer)
            .map(|s| s.place.clone())
            .collect();
        live::Live {
            servers,
            connections,
            peers,
        }
    }
}

/// `host` or `host:port` of `url`.
pub(super) fn place_of(url: &Url) -> String {
    let host = url.host_str().unwrap_or("?");
    match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    }
}

/// The headers another server is asked with: its own (a peer's token), the download's
/// User-Agent, nothing else of the download's (no cookie, login, referrer or the browser's
/// headers: they belong to the main address).
pub(super) fn mirror_headers(own: &HeaderMap, main: &HeaderMap) -> HeaderMap {
    let mut h = own.clone();
    if let Some(agent) = main.get(header::USER_AGENT) {
        h.entry(header::USER_AGENT).or_insert(agent.clone());
    }
    h
}

/// Another server's source at `index`: a client of its own for each connection (its DNS, proxy
/// and adapter checks are its own), at most `cap` connections.
pub(super) fn mirror_source(
    opts: &Options,
    index: usize,
    origin: Origin,
    url: &Url,
    headers: HeaderMap,
    seen: &Arc<crate::server::ServerSeen>,
    cap: u32,
) -> Option<Source> {
    let first = client(opts, url, &AsGet::default(), seen).ok()?;
    let lanes = lanes_for(opts, url, &AsGet::default(), seen, first.clone(), false);
    Some(Source::new(
        index,
        Some(origin),
        Some(Target {
            client: first,
            url: url.clone(),
            headers,
            post: None,
            generation: 0,
        }),
        Some(lanes),
        place_of(url),
        cap,
    ))
}

/// A verified Metalink's alternate locations as the download's other sources, from the start.
///
/// Each location gets clients built for that location, since its port, proxy path, DNS answer
/// and adapter route may differ from the primary. Mirrors do not inherit cookies or HTTP
/// authentication across origins (`scoped_headers`). An unsigned mirror list deliberately stays
/// inactive: a size and an ETag alone are not a content-integrity guarantee.
#[allow(clippy::too_many_arguments)]
pub(super) fn metalink_sources(
    sources: &Arc<Sources>,
    opts: &Options,
    verified: bool,
    origin: &Url,
    primary: &Url,
    headers: &HeaderMap,
    seen: &Arc<crate::server::ServerSeen>,
) {
    // Over several networks (`nets`) the download stays with its own server: servers are
    // compared by speed, which would be the networks' then.
    if !verified || opts.post.is_some() || opts.link.is_some() {
        return;
    }
    let mut known = HashSet::new();
    for url in opts
        .mirrors
        .iter()
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .filter(|url| **url != *origin && **url != *primary)
        .filter(|url| known.insert(url.to_string()))
    {
        let h = scoped_headers(headers, origin, url);
        let cap = opts.connections();
        let made = mirror_source(opts, 0, Origin::Metalink, url, h, seen, cap);
        if let Some(made) = made {
            sources.add(None, |index| Source { index, ..made });
        }
    }
}

/// `GET` bytes `[from, to)` of another server (`src`) on connection `id`. Its copy is proven by
/// the file's hashes or the main server's samples, so no `If-Range` goes with it (another
/// server's dates and ETags are its own). A busy answer (429, 503) while it has other
/// connections lowers its cap; anything else but that range of a file of this size (a refusal,
/// no answer, a whole file, a web page) leaves the server out (`Sources::drop_source`): it never
/// changes what the download knows of the main address (its ranges, its validators) nor stops it.
pub(super) async fn mirror_request(
    ctx: &Ctx,
    id: WorkerId,
    src: &Source,
    from: u64,
    to: u64,
) -> Result<Body, Error> {
    let (Some(target), Some(client)) = (&src.target, src.client(id)) else {
        return Err(Error::MirrorDropped);
    };
    let req = build(
        &client,
        target.url.clone(),
        None,
        &target.headers,
        ctx.opts.site_agent(),
    )
    .header(header::RANGE, format!("bytes={from}-{}", to - 1));
    let asked = std::time::Instant::now();
    let wait = ctx.opts.read_timeout;
    let sent = cancellable(&ctx.cancel, async {
        match tokio::time::timeout(wait, req.send()).await {
            Ok(sent) => Ok(sent?),
            Err(_) => Err(silent_error()),
        }
    })
    .await;
    let resp = match sent {
        Ok(resp) => resp,
        Err(Error::Cancelled) => return Err(Error::Cancelled),
        Err(e) => {
            ctx.sources
                .drop_source(src.index, &e.to_string(), &ctx.shared);
            return Err(Error::MirrorDropped);
        }
    };
    let status = resp.status();
    if matches!(status.as_u16(), 429 | 503) && src.active.load(Ordering::Relaxed) > 1 {
        let fewer = src.active.load(Ordering::Relaxed) - 1;
        if src.cap.swap(fewer, Ordering::Relaxed) > fewer {
            ctx.shared.event(format!(
                "Other server {}: busy; {fewer} connection(s) to it",
                src.place
            ));
        }
        return Err(Error::MirrorDropped);
    }
    let why = if status != StatusCode::PARTIAL_CONTENT {
        format!("it answered {status}")
    } else if !ctx.web_page_ok && is_web_page(resp.headers()) {
        "it sent a web page".to_owned()
    } else {
        match parse_content_range(resp.headers()) {
            Ok((start, _, total)) if start == from && total.is_none_or(|t| t == ctx.size) => {
                src.setup_ms
                    .fetch_min(asked.elapsed().as_millis() as u64, Ordering::Relaxed);
                return Ok(Body::Http(resp));
            }
            _ => "it sent another part or a file of another size".to_owned(),
        }
    };
    ctx.sources.drop_source(src.index, &why, &ctx.shared);
    Err(Error::MirrorDropped)
}

/// A full answer that still describes the file being downloaded: the same length and, when the
/// download has validators, the same one it would send (one of them, when the site has several
/// copies of the file).
pub(super) fn same_file(ctx: &Ctx, resp: &Head) -> bool {
    let host = resp.url.host_str();
    let v = ctx.validators.lock().unwrap();
    let h = &resp.headers;
    if !v.copies.is_empty() {
        return resp.len == Some(ctx.size) && v.knows(&tag_of(h));
    }
    let theirs = match v.if_range(host) {
        None => return resp.len == Some(ctx.size),
        Some(ours) if Some(ours) == v.etag.as_deref() => header_str(h, header::ETAG),
        Some(_) => header_str(h, header::LAST_MODIFIED),
    };
    resp.len == Some(ctx.size) && theirs.is_some() && theirs == v.if_range(host)
}

/// A full answer to an ETag `If-Range` that still matches by length and Last-Modified: the
/// ETag differs per node (CDNs, mirrors), not the file. The ETag is dropped for the rest of the
/// download, so the next request validates with the date (and the overlap check).
pub(super) fn per_node_etag(ctx: &Ctx, sent: Option<&HeaderValue>, resp: &Head) -> bool {
    let mut v = ctx.validators.lock().unwrap();
    // Sent with an ETag (dates never start with a quote) — possibly one another connection has
    // just dropped, so don't compare it with the current one.
    let sent_etag = sent.is_some_and(|s| s.as_bytes().starts_with(b"\""));
    // Another node's ETag differs from the one sent. The same ETag is that too only from a
    // server that advertised ranges: one that didn't, answering in full, has no ranges (#136),
    // and is told so at once rather than after a round of retries.
    let theirs = header_str(&resp.headers, header::ETAG);
    let other_node = ctx.advertised
        || (theirs.is_some() && theirs.map(str::as_bytes) != sent.map(HeaderValue::as_bytes));
    let same = sent_etag
        && other_node
        && resp.len == Some(ctx.size)
        && v.last_modified.is_some()
        && header_str(&resp.headers, header::LAST_MODIFIED) == v.last_modified.as_deref();
    if same {
        v.etag = None;
        v.etag_host = None;
    }
    same
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared() -> Arc<Shared> {
        let dl = Download::spawn("http://main.test/f".parse().unwrap(), |_, _| async {
            Err(Error::Cancelled)
        });
        dl.shared.clone()
    }

    fn other(sources: &Arc<Sources>, place: &str, cap: u32) -> Option<Arc<Source>> {
        sources.add(None, |i| {
            Source::new(i, Some(Origin::Network), None, None, place.into(), cap)
        })
    }

    #[tokio::test]
    async fn bytes_are_noted_by_server_and_forgotten_when_fetched_again() {
        let s = Sources::new("main.test".into());
        // One source: nothing noted.
        s.note_written(0, 0, 100);
        assert!(s.foreign().is_empty());
        let m = other(&s, "m1.test", 4).unwrap();
        assert!(s.is_multi());
        let p0 = s.pick(0, true).unwrap();
        let p1 = s.pick(1, false).unwrap();
        assert_eq!(p1.src.index, m.index, "the untried server first");
        s.note_written(0, 0, 100);
        s.note_written(1, 1000, 500);
        s.note_written(1, 1500, 500);
        assert_eq!(s.foreign(), vec![(1, vec![(1000, 2000)])]);
        s.forget(&[(1200, 1300)]);
        assert_eq!(s.foreign_ranges(), vec![(1000, 1200), (1300, 2000)]);
        drop((p0, p1));
        assert_eq!(m.active.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn a_failing_server_is_left_out_and_a_spare_takes_its_place() {
        let sh = shared();
        let s = Sources::new("main.test".into());
        let a = other(&s, "a.test", 4).unwrap();
        for p in ["b.test", "c.test", "d.test", "spare.test"] {
            other(&s, p, 4);
        }
        assert_eq!(s.others(), 4, "four in use, one spare");
        s.strike(a.index, "cut", &sh);
        assert!(!a.out.load(Ordering::Relaxed), "one strike");
        s.strike(a.index, "cut", &sh);
        assert!(a.out.load(Ordering::Relaxed));
        assert_eq!(s.others(), 5, "the spare came in");
        assert!(s.all().last().unwrap().place == "spare.test");
        // The main address is never dropped.
        s.drop_source(0, "x", &sh);
        assert!(!s.main().out.load(Ordering::Relaxed));
        s.only_main("y", &sh);
        assert!(
            s.all()
                .iter()
                .skip(1)
                .all(|x| x.out.load(Ordering::Relaxed))
        );
    }

    /// A connection waiting for another DDM's next parts is shown as that DDM's.
    #[tokio::test]
    async fn a_connection_waiting_for_a_peer_is_shown_as_its() {
        let s = Sources::new("main.test".into());
        let peer = s
            .add(None, |i| Source {
                peer: true,
                ..Source::new(
                    i,
                    Some(Origin::Peer),
                    None,
                    None,
                    "LIVING-ROOM-PC".into(),
                    4,
                )
            })
            .unwrap();
        let _main = s.pick(0, true).unwrap();
        s.note_waiting(1, peer.index);
        let live = live::View::live(&*s);
        assert_eq!(live.peers, vec!["LIVING-ROOM-PC".to_owned()]);
        assert!(
            live.servers.contains(&"LIVING-ROOM-PC".to_owned()),
            "{live:?}"
        );
        assert!(live.connections.contains(&(1, "LIVING-ROOM-PC".to_owned())));
        assert_eq!(
            peer.active.load(Ordering::Relaxed),
            0,
            "not counted as active"
        );
    }

    #[test]
    fn other_servers_get_no_cookie_login_or_referrer() {
        let mut main = HeaderMap::new();
        main.insert(header::COOKIE, "sid=1".parse().unwrap());
        main.insert(header::AUTHORIZATION, "Basic x".parse().unwrap());
        main.insert(header::REFERER, "https://site.example/".parse().unwrap());
        main.insert(header::USER_AGENT, "Agent/1".parse().unwrap());
        let mut own = HeaderMap::new();
        own.insert("x-peer-token", "t".parse().unwrap());
        let h = mirror_headers(&own, &main);
        assert_eq!(h.len(), 2);
        assert_eq!(h.get(header::USER_AGENT).unwrap(), "Agent/1");
        assert!(h.get(header::COOKIE).is_none() && h.get(header::REFERER).is_none());
    }
}
