//! The networks as DDM uses and shows them: the adapters found, with what the person set for
//! each. Pure: the tests decide the adapters, the date and the bytes used.

use std::net::IpAddr;
use std::sync::Arc;

use chrono::NaiveDate;
use mdm_engine::Route;
use mdm_engine::networks::Given;

use super::{Adapter, Every, Found, Kind, Several, words};

/// The colours a network can have (`colour`).
pub const COLOURS: u8 = 8;

/// Whether a network can be used now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Ready,
    /// Up, but it leads nowhere (no address from a router, no way out).
    NoInternet,
    /// The system doesn't hold a connection to it (`mdm_engine::net::holds`).
    NotHeld,
    /// Not connected now.
    Gone,
}

/// One network.
#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// What the system calls it, and whether `name` is the person's own.
    pub system: String,
    pub called: bool,
    pub reach: Reach,
    /// The system saw no internet on it (it may be wrong: DDM tries).
    pub doubt: bool,
    pub address: Option<IpAddr>,
    pub metered: bool,
    /// What the computer uses for everything else.
    pub main: bool,
    /// Used for downloads.
    pub on: bool,
    /// Ticked by the person, not by DDM.
    pub chosen: bool,
    pub limit: Option<u64>,
    /// Its data allowance: bytes a period, those used in this one, and when the next starts.
    pub allowance: Option<u64>,
    pub every: Every,
    pub used: u64,
    pub again: NaiveDate,
    pub colour: u8,
    route: Route,
    dns: Vec<std::net::SocketAddr>,
}

impl Net {
    pub fn spent(&self) -> bool {
        self.allowance.is_some_and(|most| self.used >= most)
    }

    /// Downloads go through it now.
    pub fn works(&self) -> bool {
        self.on && self.reach == Reach::Ready && !self.spent()
    }
}

/// Why downloads go the usual way, over one connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Off {
    /// Not switched on.
    Switch,
    /// A network adapter is chosen in Options → Proxy / Socks: nothing goes around it.
    Adapter(String),
    /// A VPN carries the computer's internet: nothing goes around it.
    Vpn(String),
    /// No network is ticked.
    NoneOn,
}

/// What is worth knowing beside the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hint {
    /// Two networks of one router share its line.
    SameRouter(String, String),
    /// Windows is told to keep to one connection.
    Policy,
    /// The system doesn't hold connections to it.
    NotHeld(String),
    /// Only this one can be used now.
    OnlyOne(String),
}

/// The networks, what stands in the way, and what to say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub nets: Vec<Net>,
    pub off: Option<Off>,
    pub hints: Vec<Hint>,
}

impl Plan {
    pub fn get(&self, id: &str) -> Option<&Net> {
        self.nets.iter().find(|n| n.id == id)
    }

    /// Downloads go over several networks (or may, as soon as there are several).
    pub fn active(&self) -> bool {
        self.off.is_none()
    }

    /// The ids of the networks downloads use, those away too: they join when they are back.
    pub fn picked(&self) -> Vec<String> {
        let on = self.nets.iter().filter(|n| n.on);
        on.map(|n| n.id.clone()).collect()
    }

    /// The networks downloads go through now.
    pub fn working(&self) -> usize {
        match self.active() {
            true => self.nets.iter().filter(|n| n.works()).count(),
            false => 0,
        }
    }

    /// Every network now in use is metered, and DDM took them, not the person: a big download
    /// waits as it does on one metered connection. None: several networks aren't in use.
    pub fn metered(&self) -> Option<bool> {
        if !self.active() {
            return None;
        }
        let mut used = self.nets.iter().filter(|n| n.works()).peekable();
        used.peek()?;
        Some(used.all(|n| n.metered && !n.chosen))
    }

    /// The networks for the engine's board; `taken`: the bytes that came over one since DDM
    /// started, up to where `Net::used` counts them.
    pub fn given(&self, taken: impl Fn(&str) -> u64) -> Vec<Given> {
        let one = |n: &Net| Given {
            id: n.id.clone(),
            name: n.name.clone(),
            route: match n.reach {
                Reach::Ready => n.route.clone(),
                _ => Route::Down {
                    label: n.name.clone(),
                },
            },
            dns: n.dns.clone(),
            until: n.allowance.map(|most| match most.checked_sub(n.used) {
                Some(left) if left > 0 => taken(&n.id) + left,
                _ => 0,
            }),
            limit: n.limit,
        };
        self.nets.iter().map(one).collect()
    }
}

/// The plan for the settings `s` and the adapters `found`; `adapter`: the one every connection
/// is held to (Options → Proxy / Socks), "" none; `used`: the bytes network id brought since a
/// day, that day too.
pub fn plan(
    s: &Several,
    found: &Found,
    adapter: &str,
    today: NaiveDate,
    used: impl Fn(&str, NaiveDate) -> u64,
) -> Plan {
    let mut all: Vec<&Adapter> = found.all.iter().collect();
    // The computer's own choice first.
    all.sort_by_key(|a| !a.main);
    let mut nets: Vec<Net> = Vec::new();
    for a in all {
        let binding = a.binding();
        // A virtual machine's switch that leads nowhere is no internet connection.
        if a.kind == Kind::Virtual && binding.is_none() && s.of(&a.id).is_none() {
            continue;
        }
        let reach = match &binding {
            None => Reach::NoInternet,
            Some(_) if found.not_held.contains(&a.id) => Reach::NotHeld,
            Some(_) => Reach::Ready,
        };
        let mut net = net(s, &a.id, a.kind, &a.system, today, &used);
        let costs = matches!(a.kind, Kind::Phone | Kind::Mobile);
        net.reach = reach;
        net.doubt = a.internet == Some(false);
        net.metered = a.metered.unwrap_or(costs) || costs;
        net.main = a.main;
        let by_itself = a.main || (a.kind.by_itself() && !net.metered);
        let set = s.of(&a.id).and_then(|o| o.on);
        net.on = set.unwrap_or(by_itself) && reach != Reach::NotHeld;
        net.dns = a.dns_servers();
        if let Some(b) = binding {
            net.address = b.v4.map(IpAddr::V4).or(b.v6.map(IpAddr::V6));
            net.route = Route::Bound(Arc::new(mdm_engine::net::Binding {
                label: net.name.clone(),
                ..b
            }));
        }
        nets.push(net);
    }
    // Those away: seen since DDM started, or with settings of their own.
    let away = found.away.iter().map(|(id, k, n)| (id, *k, n));
    let kept = s.own.iter().filter(|o| !o.plain());
    for (id, kind, system) in away.chain(kept.map(|o| (&o.id, o.kind, &o.system))) {
        if nets.iter().any(|n| n.id == *id) {
            continue;
        }
        let mut net = net(s, id, kind, system, today, &used);
        let set = s.of(id).and_then(|o| o.on);
        net.on = set.unwrap_or(kind.by_itself());
        nets.push(net);
    }
    give_colours(s, &mut nets);
    let main = nets.iter().find(|n| n.main);
    let off = if !s.on {
        Some(Off::Switch)
    } else if !adapter.trim().is_empty() {
        Some(Off::Adapter(adapter.trim().to_owned()))
    } else if let Some(vpn) = main.filter(|n| n.kind == Kind::Vpn) {
        Some(Off::Vpn(vpn.name.clone()))
    } else if !nets.iter().any(|n| n.on) {
        Some(Off::NoneOn)
    } else {
        None
    };
    let hints = hints(found, &nets);
    Plan { nets, off, hints }
}

/// Network `id` with its settings, not connected.
fn net(
    s: &Several,
    id: &str,
    kind: Kind,
    system: &str,
    today: NaiveDate,
    used: &impl Fn(&str, NaiveDate) -> u64,
) -> Net {
    let mut own = s.of(id).cloned().unwrap_or_default();
    // Without a limit of its own, the month's data is what there is to say.
    if !own.data_on {
        (own.every, own.day) = (Every::Month, 1);
    }
    Net {
        id: id.to_owned(),
        name: words::name(kind, system, &own.called),
        kind,
        system: system.to_owned(),
        called: !own.called.trim().is_empty(),
        reach: Reach::Gone,
        doubt: false,
        address: None,
        metered: matches!(kind, Kind::Phone | Kind::Mobile),
        main: false,
        on: false,
        chosen: own.on == Some(true),
        limit: own.limit(),
        allowance: own.allowance(),
        every: own.every,
        used: used(id, own.every.start(today, own.day)),
        again: own.every.next(today, own.day),
        colour: own.colour.unwrap_or(u8::MAX),
        route: Route::Down {
            label: system.to_owned(),
        },
        dns: Vec::new(),
    }
}

/// A colour each: the one picked; else its kind's, when no other network has it; else the first
/// free one.
fn give_colours(s: &Several, nets: &mut [Net]) {
    let mut taken: Vec<u8> = Vec::new();
    for n in nets.iter_mut() {
        if let Some(c) = s.of(&n.id).and_then(|o| o.colour) {
            n.colour = c % COLOURS;
            taken.push(n.colour);
        }
    }
    for n in nets.iter_mut().filter(|n| n.colour == u8::MAX) {
        let home = match n.kind {
            Kind::Wifi => 0,
            Kind::Cable => 1,
            Kind::Phone => 2,
            Kind::Mobile => 3,
            Kind::Vpn => 4,
            Kind::Virtual => 5,
        };
        let free = |c: &u8| !taken.contains(c);
        let first = (0..COLOURS).find(free);
        n.colour = Some(home).filter(free).or(first).unwrap_or(home);
        taken.push(n.colour);
    }
}

fn hints(found: &Found, nets: &[Net]) -> Vec<Hint> {
    let mut out = Vec::new();
    for n in nets.iter().filter(|n| n.reach == Reach::NotHeld) {
        out.push(Hint::NotHeld(n.name.clone()));
    }
    let used: Vec<(&Net, &Adapter)> = nets
        .iter()
        .filter(|n| n.on && n.reach == Reach::Ready)
        .filter_map(|n| Some((n, found.all.iter().find(|a| a.id == n.id)?)))
        .collect();
    'pairs: for (i, (a, at)) in used.iter().enumerate() {
        for (b, other) in &used[i + 1..] {
            if at.same_line(other) {
                out.push(Hint::SameRouter(a.name.clone(), b.name.clone()));
                break 'pairs;
            }
        }
    }
    if found.policy {
        out.push(Hint::Policy);
    }
    if let [(only, _)] = used[..] {
        out.push(Hint::OnlyOne(only.name.clone()));
    }
    out
}
