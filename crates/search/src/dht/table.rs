//! The nodes the crawler knows: which to ask for samples next (each once per the interval it
//! gave, BEP 51), which are closest to a torrent's hash, which answered. Bounded: past its size,
//! nodes already sampled make room for new ones.

use super::*;

/// The nodes kept: enough to walk and to look torrents up, about a megabyte.
pub const CAPACITY: usize = 10_000;

/// When a node that gave no interval may be sampled again (libtorrent's default interval).
pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(6 * 3600);

/// Failures before a node is dropped: one that never answered goes at the first.
const MAX_FAILS: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sampling {
    /// Not asked yet.
    Unknown,
    /// Gave samples; asked again after its interval.
    Yes,
    /// Doesn't know `sample_infohashes`: kept for lookups.
    No,
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    id: Id,
    answered: bool,
    fails: u8,
    sampling: Sampling,
}

#[derive(Default)]
pub struct Table {
    nodes: HashMap<SocketAddrV4, Entry>,
    /// Never asked for samples, oldest first.
    fresh: VecDeque<SocketAddrV4>,
    /// Asked, and when they may be asked again.
    due: BinaryHeap<Reverse<(Instant, SocketAddrV4)>>,
}

impl Table {
    pub fn new(saved: Vec<Node>) -> Table {
        let mut t = Table::default();
        for n in saved {
            t.add(n);
        }
        t
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Learns a node; false when it was known or there is no room.
    pub fn add(&mut self, n: Node) -> bool {
        if self.nodes.contains_key(&n.addr) {
            return false;
        }
        if self.nodes.len() >= CAPACITY && !self.evict() {
            return false;
        }
        self.nodes.insert(
            n.addr,
            Entry {
                id: n.id,
                answered: false,
                fails: 0,
                sampling: Sampling::Unknown,
            },
        );
        self.fresh.push_back(n.addr);
        true
    }

    /// Makes room: a node already sampled (it won't be asked again for hours) or one that
    /// doesn't sample, never one waiting for its first question.
    fn evict(&mut self) -> bool {
        let victim = self
            .nodes
            .iter()
            .find(|(_, e)| e.sampling != Sampling::Unknown)
            .map(|(a, _)| *a);
        match victim {
            Some(a) => {
                self.nodes.remove(&a);
                true
            }
            None => false,
        }
    }

    pub fn answered(&mut self, addr: SocketAddrV4, id: Id) {
        match self.nodes.get_mut(&addr) {
            Some(e) => {
                e.answered = true;
                e.fails = 0;
                e.id = id;
            }
            None => {
                if self.add(Node { id, addr }) {
                    self.nodes.get_mut(&addr).expect("added").answered = true;
                }
            }
        }
    }

    pub fn failed(&mut self, addr: SocketAddrV4) {
        if let Some(e) = self.nodes.get_mut(&addr) {
            e.fails += 1;
            if !e.answered || e.fails >= MAX_FAILS {
                self.nodes.remove(&addr);
            }
        }
    }

    /// It gave samples: asked again after `interval`.
    pub fn sampled(&mut self, addr: SocketAddrV4, interval: Duration) {
        if let Some(e) = self.nodes.get_mut(&addr) {
            e.sampling = Sampling::Yes;
            let interval = interval.clamp(Duration::from_secs(60), Duration::from_secs(86_400));
            self.due.push(Reverse((Instant::now() + interval, addr)));
        }
    }

    pub fn no_sampling(&mut self, addr: SocketAddrV4) {
        if let Some(e) = self.nodes.get_mut(&addr) {
            e.sampling = Sampling::No;
        }
    }

    pub fn sampling(&self, addr: &SocketAddrV4) -> Option<Sampling> {
        self.nodes.get(addr).map(|e| e.sampling)
    }

    /// The next node to ask for samples: one whose interval has passed first (it is known to
    /// answer), else one never asked.
    pub fn next_sample(&mut self) -> Option<SocketAddrV4> {
        let now = Instant::now();
        while let Some(Reverse((at, addr))) = self.due.peek().copied() {
            if at > now {
                break;
            }
            self.due.pop();
            if self.sampling(&addr) == Some(Sampling::Yes) {
                return Some(addr);
            }
        }
        while let Some(addr) = self.fresh.pop_front() {
            if self.sampling(&addr) == Some(Sampling::Unknown) {
                return Some(addr);
            }
        }
        None
    }

    /// How many nodes wait for their first question.
    pub fn fresh(&self) -> usize {
        self.fresh.len()
    }

    /// The `n` known nodes closest to `target`, answered ones first among equals.
    pub fn closest(&self, target: &Id, n: usize) -> Vec<Node> {
        let mut all: Vec<(Id, bool, Node)> = self
            .nodes
            .iter()
            .map(|(addr, e)| {
                (
                    e.id.distance(target),
                    !e.answered,
                    Node {
                        id: e.id,
                        addr: *addr,
                    },
                )
            })
            .collect();
        let n = n.min(all.len());
        if n == 0 {
            return Vec::new();
        }
        all.select_nth_unstable_by(n - 1, |a, b| (a.0, a.1).cmp(&(b.0, b.1)));
        all.truncate(n);
        all.sort_by_key(|a| (a.0, a.1));
        all.into_iter().map(|(_, _, node)| node).collect()
    }

    /// Up to `n` nodes, those that answered first.
    pub fn some(&self, n: usize) -> Vec<Node> {
        let mut out: Vec<Node> = self.answered_nodes(n);
        let seen: HashSet<SocketAddrV4> = out.iter().map(|n| n.addr).collect();
        out.extend(
            self.nodes
                .iter()
                .filter(|(a, _)| !seen.contains(a))
                .map(|(a, e)| Node { id: e.id, addr: *a })
                .take(n.saturating_sub(seen.len())),
        );
        out
    }

    pub fn answered_nodes(&self, n: usize) -> Vec<Node> {
        self.nodes
            .iter()
            .filter(|(_, e)| e.answered)
            .map(|(a, e)| Node { id: e.id, addr: *a })
            .take(n)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(i: u32) -> Node {
        let mut id = [0u8; 20];
        id[..4].copy_from_slice(&i.to_be_bytes());
        Node {
            id: Id(id),
            addr: SocketAddrV4::new(std::net::Ipv4Addr::from(0x0101_0000 + i), 6881),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn each_node_is_sampled_once_per_interval() {
        let mut t = Table::new(vec![node(1), node(2)]);
        let a = t.next_sample().unwrap();
        t.answered(a, node(1).id);
        t.sampled(a, Duration::from_secs(600));
        let b = t.next_sample().unwrap();
        assert_ne!(a, b);
        t.no_sampling(b);
        assert_eq!(t.next_sample(), None, "both asked, neither due");
        tokio::time::advance(Duration::from_secs(601)).await;
        assert_eq!(t.next_sample(), Some(a), "due again after its interval");
        assert_eq!(
            t.next_sample(),
            None,
            "the one that doesn't sample isn't asked again"
        );
    }

    #[test]
    fn closest_orders_by_distance() {
        let t = Table::new((0..100).map(node).collect());
        let mut target = [0u8; 20];
        target[..4].copy_from_slice(&42u32.to_be_bytes());
        let c = t.closest(&Id(target), 3);
        assert_eq!(c[0], node(42));
        assert_eq!(c.len(), 3);
        assert!(c[1].id.distance(&Id(target)) <= c[2].id.distance(&Id(target)));
    }

    #[test]
    fn a_node_that_never_answered_goes_at_its_first_failure() {
        let mut t = Table::new(vec![node(1), node(2)]);
        t.failed(node(1).addr);
        assert_eq!(t.len(), 1);
        t.answered(node(2).addr, node(2).id);
        t.failed(node(2).addr);
        t.failed(node(2).addr);
        assert_eq!(t.len(), 1, "one that answered gets three chances");
        t.failed(node(2).addr);
        assert!(t.is_empty());
    }

    #[test]
    fn a_full_table_makes_room_from_nodes_already_sampled() {
        let mut t = Table::new((0..CAPACITY as u32).map(node).collect());
        assert!(
            !t.add(node(CAPACITY as u32)),
            "nothing sampled yet: no room"
        );
        let a = t.next_sample().unwrap();
        t.sampled(a, DEFAULT_INTERVAL);
        assert!(t.add(node(CAPACITY as u32 + 1)));
        assert_eq!(t.len(), CAPACITY);
    }
}
