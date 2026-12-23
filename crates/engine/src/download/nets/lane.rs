//! One network while its download runs (`Lane`): how many connections it may have, whether it
//! still works, and what a connection's failure says of it (`judge`). Judged by its own
//! connections and the clock only, never by how fast another network is.

use std::collections::VecDeque;

use super::super::*;
use super::{Clock, HEAL, Net};
use crate::networks::Link;

/// A network none of whose connections got anything for this long, while the others received
/// `OTHERS_GOT`, is unreachable (a connection's own read timeout takes longer).
const SILENT: Duration = Duration::from_secs(8);
/// A network's speed is measured over this long.
const SPEED_OVER: Duration = Duration::from_secs(3);

/// How a network does, for its supervisor.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Doing {
    /// Receiving, or starting to.
    Fine,
    /// Nothing comes through it: one connection at a time, from `Lane::next_try` on.
    Unreachable,
    /// The server answers it with a refusal.
    Refused(String),
    Offline,
    Spent,
    Off,
}

impl Doing {
    /// It may have connections now.
    pub(super) fn usable(&self) -> bool {
        matches!(self, Doing::Fine | Doing::Unreachable | Doing::Refused(_))
    }

    pub(super) fn view(&self) -> NetworkState {
        match self {
            Doing::Fine => NetworkState::Active,
            Doing::Unreachable => NetworkState::Unreachable,
            Doing::Refused(why) => NetworkState::Refused(why.clone()),
            Doing::Offline => NetworkState::Offline,
            Doing::Spent => NetworkState::LimitReached,
            Doing::Off => NetworkState::Off,
        }
    }
}

/// A network of the download.
pub(super) struct Lane {
    pub(super) link: Arc<Link>,
    pub(super) net: Option<Arc<Net>>,
    pub(super) doing: Doing,
    /// How many connections it may have now (it grows, `grow`).
    pub(super) want: u32,
    /// It had all its connections receiving in this run, or took the first request: back from a
    /// pause it opens them all at once.
    pub(super) proven: bool,
    /// Failures in a row, with nothing received in between.
    pub(super) failures: u32,
    /// Extra connections turned away in a row while others received.
    pub(super) turned_away: u32,
    pub(super) last: Option<Error>,
    /// The last failure is one that another try won't change.
    pub(super) dead: bool,
    pub(super) next_try: Clock,
    /// Nothing was left for it to do: one connection looks for work again from `rest_until` on.
    pub(super) resting: bool,
    pub(super) rest_until: Clock,
    pub(super) looking: Option<WorkerId>,
    /// One connection above the learned limit, from then on.
    pub(super) heal_at: Clock,
    /// Bytes received before its present `net`.
    before: u64,
    /// When it last received, what it had then, and what all networks had.
    heard: Clock,
    heard_got: u64,
    all_then: u64,
    /// The count at each tick, for its speed.
    counts: VecDeque<(Clock, u64)>,
    pub(super) speed: u64,
}

impl Lane {
    pub(super) fn new(link: Arc<Link>, main: bool, now: Clock) -> Lane {
        Lane {
            link,
            net: None,
            doing: Doing::Off,
            want: 1,
            proven: main,
            failures: 0,
            turned_away: 0,
            last: None,
            dead: false,
            next_try: now,
            resting: false,
            rest_until: now,
            looking: None,
            heal_at: now + HEAL,
            before: 0,
            heard: now,
            heard_got: 0,
            all_then: 0,
            counts: VecDeque::new(),
            speed: 0,
        }
    }

    /// It is `doing` now, over `net`: judged afresh.
    pub(super) fn starts(&mut self, net: Option<Arc<Net>>, doing: Doing, now: Clock, each: u32) {
        let same = match (&net, &self.net) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        if !same {
            // What it brought stays counted; a net kept from an earlier round counts on.
            let had = self.got();
            let begun = net.as_ref().map_or(0, |n| n.got.load(Ordering::Relaxed));
            self.before = had.saturating_sub(begun);
        }
        self.net = net;
        self.doing = doing;
        self.want = if self.proven { each } else { 1 };
        self.forget(now);
    }

    /// What the clock and its failures said is forgotten.
    pub(super) fn forget(&mut self, now: Clock) {
        self.failures = 0;
        self.turned_away = 0;
        self.dead = false;
        self.last = None;
        self.next_try = now;
        self.resting = false;
        self.rest_until = now;
        self.looking = None;
        self.heard = now;
        self.heard_got = self.got();
        self.counts.clear();
        self.speed = 0;
        if self.doing.usable() {
            self.doing = Doing::Fine;
        }
    }

    /// Bytes it received in this run.
    pub(super) fn got(&self) -> u64 {
        let net = self.net.as_ref();
        self.before + net.map_or(0, |n| n.got.load(Ordering::Relaxed))
    }

    /// With `on` connections, `receiving` of them: twice as many once all receive, at most
    /// `each`; all at once when bytes flow again through a network that had them.
    pub(super) fn grow(&mut self, on: u32, receiving: u32, each: u32, now: Clock) {
        if receiving == 0 {
            return;
        }
        let back = self.doing != Doing::Fine && self.doing.usable();
        if back {
            self.doing = Doing::Fine;
            self.next_try = now;
        }
        self.failures = 0;
        self.dead = false;
        if back && self.proven {
            self.want = each;
        } else if on >= self.want && receiving >= on {
            self.want = (self.want * 2).min(each);
        }
        self.proven |= self.want >= each;
    }

    /// How many connections it may have now, at most `each`, with `on` and the server taking
    /// `cap` from it.
    pub(super) fn may_have(&self, on: u32, each: u32, cap: Option<u32>, now: Clock) -> u32 {
        if !self.doing.usable() || now < self.next_try {
            return on;
        }
        if self.doing != Doing::Fine {
            return 1;
        }
        let cap = match cap {
            Some(cap) if now >= self.heal_at => cap + 1,
            Some(cap) => cap,
            None => u32::MAX,
        };
        let want = self.want.min(cap).min(each).max(1);
        match self.resting {
            true if now < self.rest_until => on,
            true => want.min(on + 1),
            false => want,
        }
    }

    /// Its speed over the last seconds.
    pub(super) fn measure(&mut self, now: Clock) {
        let got = self.got();
        self.counts.push_back((now, got));
        while self.counts.len() > 2 && now - self.counts[0].0 > SPEED_OVER {
            self.counts.pop_front();
        }
        let (then, had) = self.counts[0];
        let secs = (now - then).as_secs_f64();
        self.speed = match secs < 0.2 {
            true => 0,
            false => (got.saturating_sub(had) as f64 / secs) as u64,
        };
    }

    /// Whether it went silent while the others went on (`all`: what every network received so
    /// far).
    pub(super) fn silent(&mut self, now: Clock, all: u64, connected: bool) -> bool {
        let got = self.got();
        if got != self.heard_got || !connected {
            self.heard = now;
            self.heard_got = got;
            self.all_then = all;
            return false;
        }
        now - self.heard >= SILENT && all.saturating_sub(self.all_then) >= OTHERS_GOT
    }
}

impl Error {
    /// A connection's failure that ends the whole download over several networks: one no other
    /// network can make good. `stopped`: the connection was told to stop.
    pub(super) fn ends_all(&self, stopped: bool) -> bool {
        match self {
            // This network's own: another may still have the file as it was, or a way there.
            Error::FileChanged | Error::Adapter(_) | Error::NoCertificates => false,
            Error::Cancelled => !stopped,
            e => e.is_fatal(),
        }
    }
}

/// What a connection's failure says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Said {
    /// Nothing: it had received. A new one in its place at once.
    Again,
    /// The server takes no more than the others of its network.
    Extra,
    /// Its network doesn't reach the server now.
    Network,
    /// The server answered its network with a refusal.
    Server,
}

/// What failure `e` of a connection says, which `got` something before it, while `others` of the
/// same network were receiving.
pub(super) fn judge(e: &Error, got: bool, others: u32) -> Said {
    // Another version of the file: not this network's to bring.
    if matches!(e, Error::FileChanged) {
        Said::Server
    } else if got && !e.link_dead() {
        Said::Again
    } else if others > 0 {
        // Turned away in words (403, 429, 503, a refused connection) or in silence.
        Said::Extra
    } else if e.network_lost() || matches!(e, Error::Adapter(_)) {
        Said::Network
    } else {
        Said::Server
    }
}
