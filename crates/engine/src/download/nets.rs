//! A download over several networks at once (`Options::networks`, GitHub #12): its first request
//! goes over the first network that answers (`begin`), then every network opens connections of
//! its own, as many as the download may have on one (a server counts an address's connections),
//! over the one planner (`supervise`). The planner splits by what each network brings, so a slow
//! phone and a fast fibre end together; none is left out for being slower than another.
//!
//! A network is judged by its own connections only (`lane`):
//! - its first connection alone until it receives, then twice as many each time all of them do;
//! - a server that turns its extra connections away has shown how many it takes from that
//!   address (`Board::caps`); one more is tried every minute;
//! - when nothing comes through it any more it counts as unreachable: its parts go back to the
//!   others and it is tried with one connection every few seconds, until bytes flow again;
//! - disconnected, switched off for this download, or its data allowance used up, it waits
//!   without a connection, and is back as soon as that changes.
//!
//! The download fails only when every network it could use now has failed. With none to use it
//! waits. What is saved to resume is the same as ever: the parts, not who brought them.

use std::collections::HashMap;

use super::*;
use crate::networks::Board;

mod begin;
mod gain;
mod lane;
mod net;
mod room;
#[cfg(test)]
mod tests;

pub(super) use self::begin::{begin, proxy_of};
use self::gain::Gain;
use self::lane::{Doing, Lane, Said, judge};
pub(super) use self::net::{Net, Nets};
use self::room::Room;

/// How often the networks are looked at when nothing else asks for it.
const TICK: Duration = Duration::from_millis(250);
/// An unreachable network is tried again after this many `Options::retry_delay`s (5 s), a server
/// that turned a whole network away after twelve times that.
const TRY_AGAIN: u32 = 5;
const REFUSED_FOR: u32 = 12;
/// One more connection than a server was seen to take from an address is tried this often.
const HEAL: Duration = Duration::from_secs(60);
/// Between two looks for work by a network with nothing to do.
const REST: Duration = Duration::from_millis(500);
/// Ticks this far apart: the computer slept, what the clock said before means nothing.
const SLEPT: Duration = Duration::from_secs(10);

type Clock = std::time::Instant;

/// A connection running.
struct Running {
    lane: usize,
    stop: CancellationToken,
    /// What it had received when it started (its number is used again).
    had: u64,
}

struct Run {
    ctx: Arc<Ctx>,
    nets: Arc<Nets>,
    set: Workers,
    running: HashMap<WorkerId, Running>,
    /// Connection numbers no longer in use, by network.
    free: HashMap<usize, Vec<WorkerId>>,
    next_id: WorkerId,
    /// The networks, in `Notes::links`' order.
    lanes: Vec<Lane>,
    /// The connections each network may have (`Ctx::connections`).
    each: u32,
    /// The most connections a file of its size is worth.
    by_size: u32,
    /// A small file's first connection alone until its pace is known (`Ramp`).
    ramp: Option<Ramp>,
    /// One range request first (`Ctx::wait_for_ranges`): at most this many connections.
    held: Option<u32>,
    room: Room,
    ticked: Clock,
    wakes: u64,
    gain: Gain,
    waiting: bool,
}

/// `connections::supervise` for a download over several networks.
pub(super) async fn supervise(
    ctx: Arc<Ctx>,
    nets: Arc<Nets>,
    first: Option<Body>,
) -> Result<(), Error> {
    let mut run = Run::new(ctx.clone(), nets.clone(), first.is_some());
    let mut changed = nets.choice.board().watch();
    run.look();
    if let Some(body) = first {
        run.take_first(body);
    }
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let out = loop {
        if ctx.shared.with_planner(|p| p.is_complete()) {
            break Ok(());
        }
        if let Err(e) = run.step() {
            break Err(e);
        }
        run.show();
        let far = tokio::time::Instant::now() + Duration::from_secs(86_400);
        let ramp_at = run.ramp.as_ref().map_or(far, |r| r.at);
        tokio::select! {
            () = ctx.cancel.cancelled() => break Err(Error::Cancelled),
            Some(joined) = run.set.join_next(), if !run.set.is_empty() => {
                let (id, ended) = joined.expect("worker panicked");
                if let Err(e) = run.ended(id, ended) {
                    break Err(e);
                }
            }
            // The board lives as long as the choice: it never closes.
            _ = changed.changed() => {}
            () = nets.nudge.notified() => {}
            () = ctx.range_answered.notified(), if run.held.is_some() => run.held = None,
            () = tokio::time::sleep_until(ramp_at), if run.ramp.is_some() => run.ramp_look(),
            _ = tick.tick() => run.tick(),
        }
    };
    stop_connections(&ctx, &mut run.set).await;
    run.running.clear();
    run.show();
    out
}

impl Run {
    fn new(ctx: Arc<Ctx>, nets: Arc<Nets>, fresh: bool) -> Run {
        let size = ctx.shared.with_planner(|p| p.size());
        let by_size = u32::try_from(size.div_ceil(INITIAL_PIECE)).unwrap_or(u32::MAX);
        let one_first = if ctx.target().post.is_some() { 1 } else { 2 };
        let held = ctx.wait_for_ranges.then_some(one_first);
        let ramps = fresh && held.is_none() && size <= RAMP_SIZE;
        let ramp = ramps.then(|| Ramp::new(&ctx, tokio::time::Instant::now()));
        let now = Clock::now();
        // A repair's next round knows the networks of the last one.
        let known = nets.notes.lock().unwrap().links.clone();
        let lanes = known
            .into_iter()
            .map(|link| {
                let main = link.id() == nets.main;
                Lane::new(link, main, now)
            })
            .collect();
        Run {
            set: Workers::new(),
            running: HashMap::new(),
            free: HashMap::new(),
            next_id: 0,
            lanes,
            each: ctx.connections(),
            by_size: by_size.max(1),
            ramp,
            held,
            room: Room::default(),
            ticked: now,
            wakes: nets.choice.board().wakes(),
            gain: Gain::default(),
            waiting: false,
            ctx,
            nets,
        }
    }

    /// Connection 0 goes on with the first answer, on the network it came over (gone meanwhile,
    /// its answer goes too).
    fn take_first(&mut self, body: Body) {
        let main = self
            .lanes
            .iter()
            .position(|l| l.link.id() == self.nets.main);
        let Some(main) = main.filter(|i| self.lanes[*i].net.is_some()) else {
            return;
        };
        // The probe's body is byte 0 onward: reserve that segment for connection 0 before any
        // other connection can split or take it.
        self.ctx.shared.with_planner(|p| p.assign(0, None));
        self.next_id = 1;
        self.spawn(main, 0, Some(body));
    }

    /// The board and the choice as they are now: each network's state follows them.
    fn look(&mut self) {
        let now = Clock::now();
        let links = self.nets.choice.board().links();
        for link in &links {
            let i = self.nets.notes.lock().unwrap().place(link);
            if i >= self.lanes.len() {
                let main = link.id() == self.nets.main;
                self.lanes.push(Lane::new(link.clone(), main, now));
            }
            self.lanes[i].link = link.clone();
        }
        for i in 0..self.lanes.len() {
            let link = self.lanes[i].link.clone();
            let there = links.iter().any(|l| Arc::ptr_eq(l, &link));
            let mut doing = if !there || !self.nets.choice.uses(link.id()) {
                Doing::Off
            } else if link.spent() {
                Doing::Spent
            } else if link.binding().is_none() {
                Doing::Offline
            } else if self.lanes[i].doing.usable() {
                // Its connections say how it does.
                self.lanes[i].doing.clone()
            } else {
                Doing::Fine
            };
            let mut net = None;
            if doing.usable() {
                match self.nets.net(&self.ctx, &link) {
                    Ok(made) => net = Some(made),
                    Err(_) => doing = Doing::Offline,
                }
            }
            let same = match (&net, &self.lanes[i].net) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            if same && doing == self.lanes[i].doing {
                continue;
            }
            // Another address, or a state without connections: those it has are over.
            if !same {
                self.stop_lane(i);
            }
            let was = self.lanes[i].doing.usable();
            let is = doing.usable();
            self.lanes[i].starts(net, doing, now, self.ctx.connections());
            if was != is {
                let name = link.name();
                self.ctx.shared.event(match self.lanes[i].doing {
                    Doing::Off => format!("{name}: not used any more"),
                    Doing::Spent => format!("{name}: its data limit is reached"),
                    Doing::Offline => format!("{name}: disconnected"),
                    _ => format!("{name}: in use"),
                });
            }
        }
    }

    fn stop_lane(&self, lane: usize) {
        for r in self.running.values().filter(|r| r.lane == lane) {
            r.stop.cancel();
        }
    }

    /// The connections network `lane` has (those told to stop not counted).
    fn on_lane(&self, lane: usize) -> u32 {
        let on = self.running.values().filter(|r| r.lane == lane);
        on.filter(|r| !r.stop.is_cancelled()).count() as u32
    }

    /// Every network brought up to date and given the connections it may have now. An error:
    /// nothing is left that could bring the file.
    fn step(&mut self) -> Result<(), Error> {
        self.look();
        let now = Clock::now();
        self.disk(now);
        let (open, zero, receiving) = self.ctx.shared.with_planner(|p| {
            let segs = p.segments();
            let open = segs.iter().any(|s| s.worker.is_none() && s.cursor < s.end);
            let on = segs.iter().filter(|s| s.receiving);
            let on: Vec<WorkerId> = on.filter_map(|s| s.worker).collect();
            (open, p.holds(0), on)
        });
        // A server without ranges: only the first answer can bring the file.
        if self.ctx.ranges.load(Ordering::SeqCst) == RANGES_NO {
            let first_goes_on = zero && self.running.contains_key(&0);
            return first_goes_on.then_some(()).ok_or(Error::NoRanges);
        }
        let each = self.ctx.connections();
        if each != self.each {
            self.ctx.shared.event(format!(
                "At most {each} connection(s) on each network from now on, {} before",
                self.each
            ));
            self.each = each;
        }
        for i in 0..self.lanes.len() {
            // Fewer wanted since (`Download::set_connections`): those too many end.
            for _ in each..self.on_lane(i) {
                self.stop_on(i);
            }
            let on = self.on_lane(i);
            let ours = |id: &&WorkerId| self.running.get(id).is_some_and(|r| r.lane == i);
            let got = receiving.iter().filter(ours).count() as u32;
            let lane = &mut self.lanes[i];
            lane.grow(on, got, each, now);
            if open || lane.looking.is_some_and(|id| receiving.contains(&id)) {
                lane.resting = false;
            }
        }
        self.give_up()?;
        let mut most = self.by_size.min(self.nets.most.load(Ordering::Relaxed));
        if self.ramp.is_some() {
            most = 1;
        }
        most = most.min(self.held.unwrap_or(u32::MAX));
        most = most.min(self.room.most().unwrap_or(u32::MAX));
        let mut total: u32 = (0..self.lanes.len()).map(|i| self.on_lane(i)).sum();
        // One each in turn, so that a small limit still leaves every network some.
        let turn = self.by_turn();
        loop {
            let before = total;
            for &i in &turn {
                let on = self.on_lane(i);
                let may = self.lanes[i].may_have(on, each, self.cap(&self.lanes[i]), now);
                if total < most && on < may {
                    let id = self.number(i);
                    self.spawn(i, id, None);
                    total += 1;
                }
            }
            if total == before {
                return Ok(());
            }
        }
    }

    /// The networks, the first request's first.
    fn by_turn(&self) -> Vec<usize> {
        let mut all: Vec<usize> = (0..self.lanes.len()).collect();
        all.sort_by_key(|i| self.lanes[*i].link.id() != self.nets.main);
        all
    }

    /// The download's server as `lane`'s address meets it (`Board::caps`).
    fn key(&self, lane: &Lane) -> String {
        let target = self.ctx.target();
        Board::key(target.url.host_str().unwrap_or(""), &lane.link)
    }

    /// How many connections the server takes from that network, if learned: those the other
    /// downloads have there left out.
    fn cap(&self, lane: &Lane) -> Option<u32> {
        let who = self.ctx.shared.number();
        self.nets.choice.board().caps.room(&self.key(lane), who)
    }

    /// A number for a new connection on network `lane`: one of its own that ended, so that the
    /// progress window's rows stay few.
    fn number(&mut self, lane: usize) -> WorkerId {
        if let Some(id) = self.free.get_mut(&lane).and_then(Vec::pop) {
            return id;
        }
        self.next_id += 1;
        self.next_id - 1
    }

    fn spawn(&mut self, lane: usize, id: WorkerId, first: Option<Body>) {
        let Some(net) = self.lanes[lane].net.clone() else {
            return;
        };
        if self.lanes[lane].resting {
            self.lanes[lane].looking = Some(id);
        }
        let stop = self.ctx.cancel.child_token();
        let ctx = Arc::new(self.ctx.on_net(&net, stop.clone()));
        let mut had = 0;
        self.ctx.shared.conn(id, |c| had = c.downloaded);
        self.nets.notes.lock().unwrap().of.insert(id, lane);
        self.running.insert(id, Running { lane, stop, had });
        self.set
            .spawn(async move { (id, worker(ctx, id, first).await) });
    }

    /// Connection `id` ended. An error ends the download.
    fn ended(&mut self, id: WorkerId, ended: Result<(), Error>) -> Result<(), Error> {
        let Some(was) = self.running.remove(&id) else {
            return Ok(());
        };
        self.free.entry(was.lane).or_default().push(id);
        // Whatever it held goes back (told to stop between two of its steps).
        self.ctx.shared.with_planner(|p| {
            if p.holds(id) {
                p.release(id);
            }
        });
        let stopped = was.stop.is_cancelled();
        let mut now_has = 0;
        self.ctx.shared.conn(id, |c| {
            now_has = c.downloaded;
            if stopped {
                c.status = ConnStatus::Finished;
            }
        });
        let now = Clock::now();
        let e = match ended {
            Err(e) if e.ends_all(stopped) => return Err(e),
            Err(e) if !stopped => e,
            Ok(()) if !stopped => {
                let lane = &mut self.lanes[was.lane];
                lane.resting = true;
                lane.rest_until = now + REST;
                return Ok(());
            }
            // Stopped here, for a reason its network's state says.
            _ => return Ok(()),
        };
        let lane = &self.lanes[was.lane];
        let mut others = self.ctx.receiving_on(&self.nets, &lane.link);
        // The server counts what DDM's other downloads have from that address too.
        if full(&e) {
            let caps = &self.nets.choice.board().caps;
            others = others.max(caps.held(&self.key(lane)));
        }
        self.failed(was.lane, e, now_has > was.had, others, now);
        Ok(())
    }

    /// A connection of network `i` failed with `e`, `got` something before it, `others` of the
    /// same network receiving.
    fn failed(&mut self, i: usize, e: Error, got: bool, others: u32, now: Clock) {
        let key = self.key(&self.lanes[i]);
        let lane = &mut self.lanes[i];
        let said = judge(&e, got, others);
        match said {
            Said::Again => {
                lane.failures = 0;
                lane.turned_away = 0;
                // All of them gone at once: the next one shows whether it still works.
                if others == 0 && e.network_lost() {
                    lane.want = 1;
                }
            }
            Said::Extra => {
                lane.turned_away += 1;
                lane.heal_at = now + HEAL;
                // A server that still counts a connection just closed takes the next one: a
                // limit is one that holds. In silence, one more has to say so. When the others
                // are all another download's, it waits longer each time (`turns`).
                let mine = self.ctx.receiving_on(&self.nets, &lane.link);
                lane.next_try = now
                    + match mine {
                        0 => pause(lane.turned_away - 1),
                        _ => self.ctx.opts.retry_delay.min(Duration::from_secs(1)),
                    };
                let needed = match () {
                    () if e.link_dead() => 1,
                    () if e.refused() => 2,
                    () => 3,
                };
                let caps = &self.nets.choice.board().caps;
                if lane.turned_away >= needed
                    && caps.cap(&key).is_none()
                    && let Some(cap) = caps.refused(&key, others)
                {
                    self.ctx.shared.event(format!(
                        "{}: {} allows {cap} connection(s) (learned)",
                        lane.link.name(),
                        key.split('\n').next().unwrap_or_default(),
                    ));
                }
            }
            Said::Network | Said::Server => {
                lane.failures += 1;
                lane.want = 1;
                lane.last = Some(e.clone());
                // Another try won't change it; the other networks' word is heard first.
                lane.dead = said == Said::Server && !e.transient();
                let pause = self.ctx.opts.retry_delay * TRY_AGAIN;
                // The first failure is tried again at once, as a connection's always was.
                if lane.failures == 1 && !lane.dead {
                    return;
                }
                lane.next_try = now
                    + match lane.dead {
                        true => pause * REFUSED_FOR,
                        false => retry_wait(&self.ctx.opts, lane.failures, &e)
                            .unwrap_or_default()
                            .max(pause),
                    };
                let doing = match said {
                    Said::Server => Doing::Refused(e.to_string()),
                    _ => Doing::Unreachable,
                };
                if lane.doing != doing {
                    self.ctx.shared.event(format!("{}: {e}", lane.link.name()));
                }
                lane.doing = doing;
            }
        }
    }

    /// The download has failed when every network it could use has, each more often than a
    /// connection may (`Options::max_retries`) or for good.
    fn give_up(&mut self) -> Result<(), Error> {
        if !self.running.is_empty() {
            return Ok(());
        }
        let usable: Vec<&Lane> = self.lanes.iter().filter(|l| l.doing.usable()).collect();
        if usable.is_empty() {
            if !self.waiting {
                self.waiting = true;
                self.ctx
                    .shared
                    .event("None of its networks can be used now; it goes on when one can");
            }
            return Ok(());
        }
        self.waiting = false;
        let over = |l: &&Lane| l.dead || l.failures > self.ctx.opts.max_retries;
        if !usable.iter().all(over) {
            return Ok(());
        }
        // The server's word before a network's silence.
        let said = usable.iter().filter(|l| l.dead).chain(usable.iter());
        let last = said.filter_map(|l| l.last.clone()).next();
        Err(match last {
            Some(Error::Status(_)) if self.ctx.origin.is_some() => Error::LinkExpired,
            Some(e) => e,
            None => Error::ShortBody,
        })
    }

    /// Fewer connections while the disk can't keep up (`Room`).
    fn disk(&mut self, now: Clock) {
        let slow = self.nets.disk_slow.swap(false, Ordering::Relaxed);
        let on: u32 = (0..self.lanes.len()).map(|i| self.on_lane(i)).sum();
        let all = self.ctx.most_connections();
        if let Some(most) = self.room.look(slow, on, all, now) {
            self.ctx.shared.event(format!(
                "The disk can't keep up: {most} connection(s) for now"
            ));
            for _ in most..on {
                self.stop_one();
            }
        }
    }

    /// The latest connection of the network with the most of them stops; its part goes back.
    fn stop_one(&self) {
        if let Some(busiest) = (0..self.lanes.len()).max_by_key(|i| self.on_lane(*i)) {
            self.stop_on(busiest);
        }
    }

    /// The latest connection of network `lane` stops; its part goes back.
    fn stop_on(&self, lane: usize) {
        let of = self.running.iter().filter(|(_, r)| r.lane == lane);
        let last = of
            .filter(|(_, r)| !r.stop.is_cancelled())
            .max_by_key(|(id, _)| **id);
        if let Some((_, r)) = last {
            r.stop.cancel();
        }
    }

    /// A small file's connections, once its first one's pace says how many (`Ramp`): as many as
    /// bring something, whichever networks they are on.
    fn ramp_look(&mut self) {
        let ready = self
            .lanes
            .iter()
            .filter(|l| l.doing.usable())
            .count()
            .max(1) as u32;
        let max = (self.ctx.connections() * ready).min(self.by_size);
        if let Some(want) = self.ramp.as_mut().and_then(|r| r.look(&self.ctx, max)) {
            self.ramp = None;
            self.by_size = self.by_size.min(want.max(1));
        }
    }

    /// What a quarter of a second changed: the speeds, the silences.
    fn tick(&mut self) {
        let now = Clock::now();
        let wakes = self.nets.choice.board().wakes();
        if now - self.ticked > SLEPT || wakes != self.wakes {
            self.wakes = wakes;
            for lane in &mut self.lanes {
                lane.forget(now);
            }
        }
        self.ticked = now;
        let opts = &self.ctx.opts;
        let held_back = self.ctx.shared.limiter.get().is_some()
            || [&opts.group, &opts.global]
                .into_iter()
                .flatten()
                .any(|l| l.get().is_some());
        let all: u64 = self.lanes.iter().map(Lane::got).sum();
        for i in 0..self.lanes.len() {
            let on = self.on_lane(i);
            let lane = &mut self.lanes[i];
            lane.measure(now);
            let silent = lane.silent(now, all, on > 0);
            let slow_on_purpose = held_back || lane.link.limiter().get().is_some();
            if silent && !slow_on_purpose && lane.doing == Doing::Fine {
                lane.failures += 1;
                lane.want = 1;
                lane.doing = Doing::Unreachable;
                lane.last = Some(silent_error());
                lane.next_try = now + self.ctx.opts.retry_delay * TRY_AGAIN;
                let name = lane.link.name();
                self.ctx
                    .shared
                    .event(format!("{name}: nothing comes through it now"));
                self.stop_lane(i);
            }
        }
        let speeds: Vec<u64> = self.lanes.iter().map(|l| l.speed).collect();
        let held_back = held_back
            || self.room.most().is_some()
            || self.lanes.iter().any(|l| l.link.limiter().get().is_some());
        self.gain.look(now, &speeds, held_back);
    }

    /// What the progress window shows (`Download::networks`).
    fn show(&self) {
        let list = (0..self.lanes.len())
            .map(|i| {
                let l = &self.lanes[i];
                NetworkView {
                    id: l.link.id().to_owned(),
                    name: l.link.name(),
                    state: l.doing.view(),
                    downloaded: l.got(),
                    speed: if l.doing.usable() { l.speed } else { 0 },
                    connections: self.on_lane(i),
                    receiving: self.ctx.receiving_on(&self.nets, &l.link),
                    cap: self.cap(l),
                    limit: l.link.limiter().get(),
                }
            })
            .collect();
        let notes = self.nets.notes.lock().unwrap();
        let mut of: Vec<(WorkerId, usize)> = notes.of.iter().map(|(id, n)| (*id, *n)).collect();
        of.sort_unstable();
        let view = Networks {
            list,
            of,
            brought: notes.brought.clone(),
            no_gain: self.gain.none(),
        };
        drop(notes);
        *self.ctx.shared.networks.lock().unwrap() = Some(view);
    }
}
