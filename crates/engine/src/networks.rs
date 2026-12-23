//! Several internet connections at once (GitHub #12): one download over Wi-Fi, a cable and a
//! phone together, each connection held to one network ([`crate::net::Binding`]).
//!
//! The app keeps one [`Board`]: the networks downloads may use now, with each one's name, route,
//! DNS servers, speed limit, and whether its data allowance is used up. It sets the board again
//! whenever something changes (a cable pulled out, a phone plugged in, a limit moved), and the
//! downloads running follow at once. A download is given a [`Choice`] (`Options::networks`): the
//! board and which of its networks it may use, which can change while it runs.
//!
//! `download::nets` shares a download's parts between its networks; [`dial`] opens their
//! connections, with names looked up by each network's own DNS servers. Without a `Choice`
//! (nearly everyone) none of this runs.

use std::collections::{BTreeSet, HashMap};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use tokio::sync::watch;

use crate::hosts::HostLimits;
use crate::limiter::Limiter;
use crate::net::{Binding, Route};

pub(crate) mod dial;

/// One network as the app sees it now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Given {
    /// The same for the same adapter every time it comes back.
    pub id: String,
    /// As people know it ("Wi-Fi", "Ethernet", "Phone").
    pub name: String,
    /// `Bound`: connected; `Down`: not now.
    pub route: Route,
    /// The DNS servers the network itself gave, asked through it.
    pub dns: Vec<SocketAddr>,
    /// Where its data allowance ends: once this many bytes came over it since DDM started
    /// (`Link::limiter`'s `taken`), nothing more goes through it until that changes.
    pub until: Option<u64>,
    /// Bytes a second for everything DDM does on it (None: no limit).
    pub limit: Option<u64>,
}

/// A network of the [`Board`], the same object while DDM runs: its limit and its count of bytes
/// are shared by every download on it.
#[derive(Debug)]
pub struct Link {
    id: String,
    now: RwLock<Given>,
    limiter: Limiter,
    /// Its own DNS servers didn't answer: the system's are asked until it changes.
    dns_failed: AtomicBool,
}

impl Link {
    fn new(given: Given) -> Link {
        Link {
            id: given.id.clone(),
            limiter: Limiter::new(given.limit),
            now: RwLock::new(given),
            dns_failed: AtomicBool::new(false),
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> String {
        self.now.read().unwrap().name.clone()
    }

    pub fn route(&self) -> Route {
        self.now.read().unwrap().route.clone()
    }

    /// The adapter while it is connected.
    pub fn binding(&self) -> Option<Arc<Binding>> {
        match &self.now.read().unwrap().route {
            Route::Bound(b) => Some(b.clone()),
            _ => None,
        }
    }

    /// Its data allowance is used up.
    pub fn spent(&self) -> bool {
        let until = self.now.read().unwrap().until;
        until.is_some_and(|end| self.limiter.taken() >= end)
    }

    /// Its speed limit, and (`taken`) the bytes that came over it since DDM started.
    pub fn limiter(&self) -> &Limiter {
        &self.limiter
    }

    /// Its own DNS servers, unless they didn't answer before.
    fn dns(&self) -> Vec<SocketAddr> {
        if self.dns_failed.load(Ordering::Relaxed) {
            return Vec::new();
        }
        self.now.read().unwrap().dns.clone()
    }

    /// `host`'s addresses, asked the way connections over this network ask (`dns::through`): its
    /// own DNS servers, until they prove silent.
    pub(crate) async fn look_up(
        &self,
        choice: &crate::dns::DnsChoice,
        host: &str,
        port: u16,
        extra_roots: &[Vec<u8>],
        route: &Route,
    ) -> Result<Vec<IpAddr>, crate::dns::DnsError> {
        let own = self.dns();
        let (found, silent) =
            crate::dns::through(choice, &own, host, port, extra_roots, route).await;
        if silent {
            self.dns_failed.store(true, Ordering::Relaxed);
        }
        found
    }

    fn set(&self, given: Given) -> bool {
        self.limiter.set(given.limit);
        let mut now = self.now.write().unwrap();
        if *now == given {
            return false;
        }
        if now.dns != given.dns || now.route != given.route {
            self.dns_failed.store(false, Ordering::Relaxed);
        }
        *now = given;
        true
    }
}

/// How long the address a server answered at through a network is tried first.
const REMEMBER: Duration = Duration::from_secs(600);

/// The networks downloads may use, and what was learned on them.
#[derive(Debug)]
pub struct Board {
    links: RwLock<Vec<Arc<Link>>>,
    /// How many connections a server takes from each network's address, as learned
    /// ([`Board::key`]): a server that allows two per address allows two on each.
    pub(crate) caps: Arc<HostLimits>,
    /// The address that last answered, by network and server.
    good: Mutex<HashMap<(String, String), (IpAddr, Instant)>>,
    /// Goes up when the computer woke: timings from before say nothing now.
    woke: AtomicU64,
    changed: watch::Sender<u64>,
}

impl Default for Board {
    fn default() -> Board {
        Board {
            links: Default::default(),
            caps: Default::default(),
            good: Default::default(),
            woke: Default::default(),
            changed: watch::Sender::new(0),
        }
    }
}

impl Board {
    pub fn new() -> Arc<Board> {
        Arc::new(Board::default())
    }

    /// The networks as they are now. One left out is gone from the list; the downloads on it
    /// see it as off.
    pub fn set(&self, given: Vec<Given>) {
        let mut links = self.links.write().unwrap();
        let mut moved = links.len() != given.len();
        let mut next = Vec::with_capacity(given.len());
        for (i, g) in given.into_iter().enumerate() {
            match links.iter().position(|l| l.id == g.id) {
                Some(at) => {
                    moved |= links[at].set(g) || at != i;
                    next.push(links[at].clone());
                }
                None => {
                    moved = true;
                    next.push(Arc::new(Link::new(g)));
                }
            }
        }
        *links = next;
        drop(links);
        if moved {
            self.tell();
        }
    }

    pub fn links(&self) -> Vec<Arc<Link>> {
        self.links.read().unwrap().clone()
    }

    /// The computer slept, or its networks all came back at once: what was judged by the clock
    /// before (a silence, a refusal) is forgotten, and every network is tried afresh.
    pub fn woke(&self) {
        self.woke.fetch_add(1, Ordering::Relaxed);
        self.good.lock().unwrap().clear();
        self.tell();
    }

    pub(crate) fn wakes(&self) -> u64 {
        self.woke.load(Ordering::Relaxed)
    }

    fn tell(&self) {
        self.changed.send_modify(|n| *n += 1);
    }

    pub(crate) fn watch(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// `host` as `link`'s address meets it, for [`Board::caps`].
    pub(crate) fn key(host: &str, link: &Link) -> String {
        format!("{host}\n{}", link.id)
    }

    fn good(&self, link: &Link, server: &str) -> Option<IpAddr> {
        let good = self.good.lock().unwrap();
        good.get(&(link.id.clone(), server.to_owned()))
            .filter(|(_, at)| at.elapsed() < REMEMBER)
            .map(|(ip, _)| *ip)
    }

    fn note_good(&self, link: &Link, server: &str, ip: Option<IpAddr>) {
        let key = (link.id.clone(), server.to_owned());
        let mut good = self.good.lock().unwrap();
        match ip {
            Some(ip) => {
                // Bounded however many servers a long run meets.
                if good.len() >= 4096 {
                    good.retain(|_, (_, at)| at.elapsed() < REMEMBER);
                }
                good.insert(key, (ip, Instant::now()));
            }
            None => {
                good.remove(&key);
            }
        }
    }
}

/// Which of the board's networks a download may use; clones share it, so a switch thrown in the
/// progress window reaches the download running.
#[derive(Clone, Debug)]
pub struct Choice {
    board: Arc<Board>,
    /// None: all of them, one that appears later too.
    picked: Arc<RwLock<Option<BTreeSet<String>>>>,
}

impl Choice {
    pub fn new(board: Arc<Board>, picked: Option<impl IntoIterator<Item = String>>) -> Choice {
        Choice {
            board,
            picked: Arc::new(RwLock::new(picked.map(|p| p.into_iter().collect()))),
        }
    }

    /// Every network of the board.
    pub fn all(board: Arc<Board>) -> Choice {
        Choice::new(board, None::<Vec<String>>)
    }

    pub fn board(&self) -> &Arc<Board> {
        &self.board
    }

    /// The networks picked by name (None: all).
    pub fn picked(&self) -> Option<Vec<String>> {
        let picked = self.picked.read().unwrap();
        picked.as_ref().map(|p| p.iter().cloned().collect())
    }

    pub fn uses(&self, id: &str) -> bool {
        let picked = self.picked.read().unwrap();
        picked.as_ref().is_none_or(|p| p.contains(id))
    }

    /// Network `id` on or off for this download from now on.
    pub fn switch(&self, id: &str, on: bool) {
        {
            let mut picked = self.picked.write().unwrap();
            let set = picked.get_or_insert_with(|| {
                let all = self.board.links();
                all.iter().map(|l| l.id.clone()).collect()
            });
            if on {
                set.insert(id.to_owned());
            } else {
                set.remove(id);
            }
        }
        self.board.tell();
    }

    /// The networks it can use now: picked, connected, with data left.
    pub fn ready(&self) -> Vec<Arc<Link>> {
        let mut links = self.board.links();
        links.retain(|l| self.uses(&l.id) && l.binding().is_some() && !l.spent());
        links
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn given(id: &str, up: bool) -> Given {
        Given {
            id: id.into(),
            name: id.to_uppercase(),
            route: if up {
                Route::Bound(Arc::new(Binding {
                    label: id.into(),
                    ..Binding::default()
                }))
            } else {
                Route::Down { label: id.into() }
            },
            dns: Vec::new(),
            until: None,
            limit: None,
        }
    }

    /// A network that goes and comes back is the same one, with its count and limit; the
    /// downloads are told only of real changes.
    #[test]
    fn links_stay_themselves_and_changes_are_told() {
        let board = Board::new();
        let seen = board.watch();
        board.set(vec![given("wifi", true), given("cable", true)]);
        let wifi = board.links()[0].clone();
        let first = *seen.borrow();
        board.set(vec![given("wifi", true), given("cable", true)]);
        assert_eq!(*seen.borrow(), first, "nothing changed");
        board.set(vec![given("wifi", false), given("cable", true)]);
        assert_ne!(*seen.borrow(), first);
        assert!(wifi.binding().is_none());
        board.set(vec![given("wifi", true), given("cable", true)]);
        assert!(Arc::ptr_eq(&wifi, &board.links()[0]));
        assert!(wifi.binding().is_some());
    }

    /// A choice of all networks takes one that appears later; switching one off leaves the
    /// others on; used-up data and a pulled cable leave a network out of those ready.
    #[test]
    fn a_choice_says_which_networks_are_ready() {
        let board = Board::new();
        board.set(vec![given("wifi", true)]);
        let all = Choice::all(board.clone());
        let one = Choice::new(board.clone(), Some(vec!["wifi".to_owned()]));
        board.set(vec![given("wifi", true), given("phone", true)]);
        assert_eq!(all.ready().len(), 2);
        assert_eq!(one.ready().len(), 1);
        all.switch("wifi", false);
        assert_eq!(all.picked(), Some(vec!["phone".to_owned()]));
        let mut spent = given("phone", true);
        spent.until = Some(0);
        board.set(vec![given("wifi", true), spent]);
        assert!(all.ready().is_empty());
        all.switch("wifi", true);
        assert_eq!(all.ready()[0].id(), "wifi");
    }
}
