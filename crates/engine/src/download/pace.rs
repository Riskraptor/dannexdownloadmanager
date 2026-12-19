//! How fast a connection goes, and what follows from it: how small a split may be, whether one
//! is stalled or far slower than it could be. A connection is only ever measured against those
//! that go the same way (`Way`): over its own network, to its own server.

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use super::*;

/// A connection is judged by what it received in the last while, this long at most.
const PACE_OVER: Duration = Duration::from_secs(5);

/// How long bytes that had piled up before they were read (`Meter::piled`) may come at once, at
/// no pace of the connection's.
const SETTLE: Duration = Duration::from_secs(1);

/// How often a connection looks at its own pace.
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// Slow connections opened again in a row without going faster, before the next ones wait, and
/// how long the first wait is (doubled each time, six times at most): what holds them back is
/// the line or the server, and opening them again only costs.
const SHED_TRIES: u32 = 3;
const SHED_REST: Duration = Duration::from_secs(5);

/// A split's part ends this much of the download's time so far sooner, at least (a hundredth, a
/// second at most): less isn't worth another request to the server.
const WORTH_PART: u32 = 100;
const WORTH_MOST: Duration = Duration::from_secs(1);

/// One answer's pace as it comes in, its waits for the disk left out: a connection isn't slow
/// for those (#361), it wasn't reading the network then.
pub(super) struct Meter {
    started: Instant,
    looked: Instant,
    on_disk: Duration,
    received: u64,
    pace: Pacing,
}

/// What a look at a connection's pace says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Look {
    /// Bytes per second, lately.
    pub(super) speed: u64,
    /// How long it has been measured for without a break.
    pub(super) over: Duration,
    /// It says something of the connection: not bytes that had piled up.
    pub(super) sound: bool,
}

impl Meter {
    /// `piled`: the answer had been waiting to be read (the first one, while the download's
    /// window was open).
    pub(super) fn new(piled: bool) -> Meter {
        let now = Instant::now();
        Meter {
            started: now,
            looked: now,
            on_disk: Duration::ZERO,
            received: 0,
            pace: Pacing::new(piled),
        }
    }

    pub(super) fn got(&mut self, n: u64) {
        self.received += n;
    }

    /// Nothing received yet.
    pub(super) fn fresh(&self) -> bool {
        self.received == 0
    }

    fn on_net(&self) -> Duration {
        self.started.elapsed().saturating_sub(self.on_disk)
    }

    /// The pace now, every `LOOK_EVERY`.
    pub(super) fn due(&mut self) -> Option<Look> {
        if self.looked.elapsed() < LOOK_EVERY {
            return None;
        }
        self.looked = Instant::now();
        Some(self.pace.look(self.on_net(), self.received))
    }

    /// The pace of the whole answer, at its end: None when it was too little to say anything.
    pub(super) fn ended(&self) -> Option<u64> {
        let secs = self.on_net().as_secs_f64();
        (self.received >= 256 * 1024 && !self.pace.piled && secs > 0.0)
            .then(|| (self.received as f64 / secs) as u64)
    }

    /// The disk kept the connection waiting for `d`.
    pub(super) fn waited(&mut self, d: Duration) {
        self.on_disk += d;
        if d >= SLOW_DISK {
            let on_net = self.on_net();
            self.pace.again(on_net, self.received);
        }
    }
}

/// `Meter`'s reckoning, by the time spent on the network.
struct Pacing {
    /// The looks lately: when, and what had come by then.
    looks: VecDeque<(Duration, u64)>,
    /// Since when it is measured without a break.
    since: Duration,
    /// Bytes had piled up before they were read (while the download's window was open, while the
    /// disk held the connection up): what comes first comes at once, from this computer's memory
    /// (a server's single connection looked so fast at first that it was dropped as slow ever
    /// after).
    piled: bool,
}

impl Pacing {
    fn new(piled: bool) -> Pacing {
        Pacing {
            looks: VecDeque::from([(Duration::ZERO, 0)]),
            since: Duration::ZERO,
            piled,
        }
    }

    /// Measured afresh from `at` on, when `received` bytes had come.
    fn again(&mut self, at: Duration, received: u64) {
        self.looks = VecDeque::from([(at, received)]);
        self.since = at;
        self.piled = true;
    }

    fn look(&mut self, at: Duration, received: u64) -> Look {
        while self.looks.len() > 1 && at.saturating_sub(self.looks[1].0) >= PACE_OVER {
            self.looks.pop_front();
        }
        let (then, before) = self.looks[0];
        let secs = at.saturating_sub(then).as_secs_f64().max(1e-3);
        let look = Look {
            speed: ((received - before) as f64 / secs) as u64,
            over: at.saturating_sub(self.since),
            sound: !self.piled,
        };
        if self.piled && look.over >= SETTLE {
            self.again(at, received);
            self.piled = false;
        } else {
            self.looks.push_back((at, received));
        }
        look
    }
}

/// Connections that can be compared: over the same network (0: the download uses one), to the
/// same of its servers.
pub(super) type Way = (usize, usize);

/// What the download's connections go at, side by side (`Shared::side`).
#[derive(Default)]
pub(super) struct Side {
    /// Those receiving now: their way, and their pace once measured.
    now: HashMap<WorkerId, (Way, Option<u64>)>,
    ways: HashMap<Way, Usual>,
    /// Connections opened again for being slow, and the pace they had.
    shed: HashMap<WorkerId, u64>,
}

/// What a connection that goes one way usually gets.
#[derive(Clone, Copy, Default)]
struct Usual {
    /// Bytes per second: what most of its connections went at when last measured together; until
    /// then (`measured`), the best of the answers that ended.
    speed: u64,
    measured: bool,
    /// The most that received at once.
    most: usize,
    /// Slow connections opened again in a row that were no faster, and until when no more are.
    futile: u32,
    rest: Option<Instant>,
}

impl Side {
    /// Connection `id` receives.
    fn began(&mut self, id: WorkerId, way: Way) {
        self.now.entry(id).or_insert((way, None)).0 = way;
        let now = self.now.values().filter(|v| v.0 == way).count();
        let usual = self.ways.entry(way).or_default();
        usual.most = usual.most.max(now);
    }

    /// The paces of the connections that go `way` now, but `except`'s.
    fn paces(&self, way: Way, except: Option<WorkerId>) -> Vec<u64> {
        let others = self.now.iter().filter(|(id, _)| Some(**id) != except);
        let same = others.filter(|(_, v)| v.0 == way);
        same.filter_map(|(_, v)| v.1).collect()
    }

    /// Connection `id` goes at `speed`.
    fn note(&mut self, id: WorkerId, way: Way, speed: u64) {
        self.began(id, way);
        self.now.insert(id, (way, Some(speed)));
        let paces = self.paces(way, None);
        let usual = self.ways.entry(way).or_default();
        if paces.len() * 2 > usual.most {
            usual.speed = middle(paces);
            usual.measured = true;
        }
    }

    /// An answer too short to be measured came at `speed`.
    fn ended(&mut self, way: Way, speed: u64) {
        let usual = self.ways.entry(way).or_default();
        if !usual.measured {
            usual.speed = usual.speed.max(speed);
        }
    }

    /// What a connection that goes `way` gets; 0 unknown.
    fn usual(&self, way: Way) -> u64 {
        self.ways.get(&way).map_or(0, |u| u.speed)
    }

    /// What the connections beside `id` get now; once most of them are done, what they got
    /// together (the few left can all be stuck). None when it never was one of several: there
    /// is nothing to compare it with (a server that allows one connection must not lose it).
    fn beside(&self, id: WorkerId, way: Way) -> Option<u64> {
        let usual = self.ways.get(&way).filter(|u| u.most > 1)?;
        let others = self.paces(way, Some(id));
        Some(
            if (others.len() + 1) * 2 > usual.most && !others.is_empty() {
                middle(others)
            } else {
                usual.speed
            },
        )
    }

    /// Connection `id`, when it was opened again for being slow, goes at `speed` now: whether
    /// that helped.
    fn after_shed(&mut self, id: WorkerId, way: Way, speed: u64, now: Instant) {
        let Some(was) = self.shed.remove(&id) else {
            return;
        };
        let usual = self.ways.entry(way).or_default();
        if speed >= was.saturating_mul(2) {
            usual.futile = 0;
            usual.rest = None;
            return;
        }
        usual.futile += 1;
        if let Some(n) = usual.futile.checked_sub(SHED_TRIES) {
            usual.rest = Some(now + SHED_REST * 2u32.pow(n.min(6)));
        }
    }

    fn resting(&self, way: Way, now: Instant) -> bool {
        let rest = self.ways.get(&way).and_then(|u| u.rest);
        rest.is_some_and(|until| now < until)
    }
}

/// The middle one of `paces` (the upper of the middle two); 0 of none.
fn middle(mut paces: Vec<u64>) -> u64 {
    paces.sort_unstable();
    paces.get(paces.len() / 2).copied().unwrap_or(0)
}

/// Connection `id`'s place among those receiving (`Side::now`), until its answer ends.
pub(super) struct Receiving<'a>(pub(super) &'a Ctx, pub(super) WorkerId);

impl Drop for Receiving<'_> {
    fn drop(&mut self) {
        self.0.shared.side.lock().unwrap().now.remove(&self.1);
    }
}

impl Ctx {
    /// The way a connection to `src` goes.
    fn way(&self, src: &Source) -> Way {
        let net = self.net.as_ref().map_or(0, |n| Arc::as_ptr(n) as usize);
        (net, src.index)
    }

    /// The disk can't keep up: it is being flushed, or a write kept a connection waiting a
    /// moment ago. What connections do then says nothing of the network.
    pub(super) fn disk_behind(&self) -> bool {
        self.shared.flushing.load(Ordering::Acquire) || {
            let late = *self.shared.disk_late.lock().unwrap();
            late.is_some_and(|at| at.elapsed() < PACE_OVER)
        }
    }
}

/// Connection `id`, receiving from `src`, goes as `look` says.
pub(super) fn note_pace(ctx: &Ctx, id: WorkerId, src: &Source, look: &Look) {
    if look.sound && look.over >= MEASURE_AFTER && !limited(ctx) {
        let mut side = ctx.shared.side.lock().unwrap();
        side.note(id, ctx.way(src), look.speed);
    }
}

/// Connection `id` got its first bytes from `src`.
pub(super) fn note_first(ctx: &Ctx, id: WorkerId, src: &Source) {
    let mut side = ctx.shared.side.lock().unwrap();
    side.began(id, ctx.way(src));
}

/// An answer from `src` ended, having come at `speed`.
pub(super) fn note_ended(ctx: &Ctx, src: &Source, speed: u64) {
    if !limited(ctx) {
        let mut side = ctx.shared.side.lock().unwrap();
        side.ended(ctx.way(src), speed);
    }
}

/// How much sooner a split has to end its part (`WORTH_PART`): a short download is shared out to
/// its last moment, a long one isn't cut into dozens of tiny requests at its end.
pub(super) fn worth(ctx: &Ctx) -> Duration {
    (ctx.shared.began.elapsed() / WORTH_PART).min(WORTH_MOST)
}

/// The smallest half a split of `src`'s may leave now (`Planner::set_split_floor`): what one
/// connection receives while a range request waits for its answer (the quickest one seen), or in
/// the time a split must be worth. A smaller half would arrive sooner where it is: splitting it
/// only costs the server a request and, over HTTP/1.1, the shortened connection. 0 until a
/// connection's pace is known.
pub(super) fn split_floor(ctx: &Ctx, src: &Source) -> u64 {
    let wait = match ctx.range_ttfb().load(Ordering::Relaxed) {
        u64::MAX => Duration::ZERO,
        ms => Duration::from_millis(ms),
    };
    let each = ctx.shared.side.lock().unwrap().usual(ctx.way(src));
    (each as f64 * wait.max(worth(ctx)).as_secs_f64()) as u64
}

/// How long a request waits for its first byte: the quickest range answer seen, else the first
/// request's.
pub(super) fn quickest_answer(ctx: &Ctx) -> Duration {
    match ctx.range_ttfb().load(Ordering::Relaxed) {
        u64::MAX => ctx.ttfb,
        ms => Duration::from_millis(ms),
    }
}

/// A connection that heard nothing for `Options::read_timeout` (its waits for the disk left
/// out): as reqwest words its own timeout.
pub(super) fn silent_error() -> Error {
    Error::Net {
        kind: NetKind::Timeout,
        cause: String::new(),
    }
}

/// A speed limit makes this download's connections slow on purpose: the limiter, not the
/// connection, holds them back.
pub(super) fn limited(ctx: &Ctx) -> bool {
    ctx.shared.limiter.get().is_some() || ctx.opts.shared_limits().any(|l| l.get().is_some())
}

/// What a speed limit leaves one connection when all of them receive, bytes a second; None
/// without a limit. The best speed one sustained says nothing then: the first bytes of a limited
/// download come in one burst, and the limit may have been set since.
pub(super) fn share(ctx: &Ctx) -> Option<u64> {
    ctx.opts
        .shared_limits()
        .filter_map(|l| l.get())
        .chain(ctx.shared.limiter.get())
        .min()
        .map(|limit| (limit / u64::from(ctx.most_connections().max(1))).max(1))
}

/// Whether a connection silent for `silent` is stalled: nothing for `STALL_AFTER` (or four of
/// the quickest range answer's time, when longer: a slow server's own pace) while the download's
/// other connections got `OTHERS_GOT` bytes since its last (`got_then`: the download's total
/// then; they may have finished since, and this one holds the end). Then the path or the
/// server's slot this connection got is stuck, not the line: a new connection asks for the rest
/// of its part at once instead of after `Options::read_timeout`. When every connection went
/// silent together (the line, the server) none reconnects, and the read timeout decides. Where
/// the others are done and nothing more can tell ([`last_one`]), twice that silence does, once
/// this answer `brought` something (a server that never answers is the read timeout's). Never
/// under a speed limit, which holds connections back on purpose, nor while the disk does.
pub(super) fn stalled(
    ctx: &Ctx,
    id: WorkerId,
    silent: Duration,
    got_then: u64,
    brought: bool,
) -> bool {
    if !ctx.opts.shed_slow || limited(ctx) || ctx.disk_behind() {
        return false;
    }
    let ttfb = ctx.range_ttfb().load(Ordering::Relaxed);
    let wait = match ttfb {
        u64::MAX => STALL_AFTER,
        ms => STALL_AFTER.max(Duration::from_millis(ms.saturating_mul(4))),
    };
    let others_got = ctx.got().load(Ordering::Relaxed).saturating_sub(got_then);
    if others_got >= OTHERS_GOT {
        return silent >= wait;
    }
    brought
        && silent >= wait * 2
        && ctx.ranges.load(Ordering::SeqCst) == RANGES_YES
        && last_one(&ctx.shared.view.lock().unwrap().connections, id)
}

/// Connection `id` has the end of the download: every other one finished its work.
fn last_one(connections: &[ConnView], id: WorkerId) -> bool {
    connections.len() > 1
        && connections
            .iter()
            .all(|c| c.id == id || matches!(c.status, ConnStatus::Finished))
}

/// Whether connection `id` (next byte `at`), which goes as `look` says, should reconnect: far
/// slower than those beside it now (`Side::beside`), with a lot left at its pace. Measured
/// against the best one ever did, connections that share a line all looked slow once there were
/// several, and were opened again every few seconds. Never while a speed limit or the disk makes
/// connections slow, nor under `request_cap`: each request ends soon by itself, and the server's
/// pace varies from one to the next (YouTube's, #769: reconnecting cost more than it won); and
/// not for a while once it didn't help (`SHED_TRIES`).
pub(super) fn should_shed(ctx: &Ctx, id: WorkerId, src: &Source, look: &Look, at: u64) -> bool {
    if !ctx.opts.shed_slow
        || limited(ctx)
        || ctx.opts.cap().is_some()
        || ctx.disk_behind()
        || !look.sound
        || look.over < SHED_GRACE
    {
        return false;
    }
    let left = ctx.shared.with_planner(|p| p.room(id, at)).unwrap_or(0);
    let way = ctx.way(src);
    let now = Instant::now();
    let mut side = ctx.shared.side.lock().unwrap();
    side.after_shed(id, way, look.speed, now);
    let slow = side
        .beside(id, way)
        .is_some_and(|usual| look.speed.saturating_mul(SHED_RATIO) < usual);
    let lasts = left as f64 / look.speed.max(1) as f64 > SHED_LEFT.as_secs_f64();
    if !slow || !lasts || side.resting(way, now) {
        return false;
    }
    side.shed.insert(id, look.speed);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;
    const WAY: Way = (0, 0);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Row l.485: an answer that had waited to be read (4 MB in this computer's memory) comes at
    /// once; only what follows its first second is the connection's pace.
    #[test]
    fn bytes_that_piled_up_are_no_pace() {
        let mut p = Pacing::new(true);
        assert!(!p.look(ms(500), 4 * MB).sound);
        assert!(!p.look(ms(1000), 4 * MB + MB / 4).sound);
        let l = p.look(ms(2000), 4 * MB + 3 * MB / 4);
        assert!(l.sound);
        assert_eq!((l.speed, l.over), (MB / 2, ms(1000)));
        // An answer read as it comes counts from its first byte.
        let mut p = Pacing::new(false);
        let l = p.look(ms(1000), MB);
        assert_eq!((l.speed, l.sound), (MB, true));
        // The disk held it up at 1 s: measured afresh, what piled up meanwhile left out.
        p.again(ms(1000), MB);
        assert!(!p.look(ms(1500), 9 * MB).sound);
        assert!(!p.look(ms(2000), 9 * MB + MB / 2).sound);
        let l = p.look(ms(3000), 10 * MB + MB / 2);
        assert_eq!((l.speed, l.over, l.sound), (MB, ms(1000), true));
    }

    /// The pace is the last seconds': a connection that slowed down is seen to.
    #[test]
    fn the_pace_is_what_came_lately() {
        let mut p = Pacing::new(false);
        let mut at = Duration::ZERO;
        let mut got = 0;
        for _ in 0..20 {
            at += ms(500);
            got += 5 * MB;
            p.look(at, got);
        }
        let mut last = 0;
        for _ in 0..11 {
            at += ms(500);
            got += MB / 2;
            last = p.look(at, got).speed;
        }
        assert_eq!(last, MB);
    }

    /// Row l.512: the last connection, gone quiet with the others done; not the only one, nor
    /// while another still works or waits to try again.
    #[test]
    fn the_last_connection_is_told_from_the_only_one() {
        let conn = |id, status| ConnView {
            id,
            downloaded: 0,
            status,
            speed: 0,
        };
        let mine = || conn(0, ConnStatus::Receiving);
        assert!(!last_one(&[mine()], 0));
        assert!(last_one(&[mine(), conn(1, ConnStatus::Finished)], 0));
        for busy in [
            ConnStatus::Receiving,
            ConnStatus::Connecting,
            ConnStatus::Retrying(Error::ShortBody),
        ] {
            let all = [mine(), conn(1, ConnStatus::Finished), conn(2, busy)];
            assert!(!last_one(&all, 0));
        }
    }

    /// Row l.485: the only connection is never compared with itself at its best.
    #[test]
    fn the_only_connection_has_none_beside_it() {
        let mut s = Side::default();
        s.note(0, WAY, 50 * MB);
        s.note(0, WAY, MB);
        assert_eq!(s.beside(0, WAY), None);
        assert_eq!(s.usual(WAY), MB, "a split's floor follows what it does now");
    }

    /// Row l.864: connections that share a line go slower the more there are; each is compared
    /// with the others now, not with what the first did alone.
    #[test]
    fn connections_are_compared_with_those_beside_them_now() {
        let mut s = Side::default();
        s.note(0, WAY, 16 * MB);
        for id in 0..8 {
            s.note(id, WAY, 2 * MB);
        }
        assert_eq!(s.beside(3, WAY), Some(2 * MB));
        // One on a slow path.
        s.note(5, WAY, MB / 8);
        assert_eq!(s.beside(5, WAY), Some(2 * MB));
        // The others are done: it still holds the end, at an eighth of what they did.
        for id in [0, 1, 2, 3, 4, 6, 7] {
            s.now.remove(&id);
            s.note(5, WAY, MB / 8);
        }
        assert_eq!(s.beside(5, WAY), Some(2 * MB));
        // Another server's connections are no measure for this one's.
        assert_eq!(s.beside(9, (0, 1)), None);
    }

    /// A small file's fast answers end before they are measured; two of its eight connections
    /// are left, both stuck on slow paths: neither is the other's measure.
    #[test]
    fn the_few_left_are_not_measured_against_each_other() {
        let mut s = Side::default();
        for id in 0..8 {
            s.began(id, WAY);
        }
        for id in 2..8 {
            s.ended(WAY, 8 * MB);
            s.now.remove(&id);
        }
        s.note(0, WAY, 1024);
        s.note(1, WAY, 1024);
        assert_eq!(s.beside(0, WAY), Some(8 * MB));
        assert_eq!(s.usual(WAY), 8 * MB);
    }

    /// Opening a slow connection again that doesn't go faster for it: after three in a row the
    /// next one waits, longer each time.
    #[test]
    fn slow_connections_are_not_opened_again_for_nothing() {
        let mut s = Side::default();
        let t = Instant::now();
        let mut again = |speed, at| {
            s.shed.insert(1, MB);
            s.after_shed(1, WAY, speed, at);
            (s.resting(WAY, at), s.resting(WAY, at + SHED_REST))
        };
        assert_eq!(again(MB, t), (false, false));
        assert_eq!(again(MB, t), (false, false));
        assert_eq!(again(MB, t), (true, false));
        assert_eq!(again(MB + 1, t), (true, true), "twice as long");
        assert_eq!(again(8 * MB, t), (false, false), "it helped");
        assert_eq!(again(MB, t), (false, false));
    }
}
