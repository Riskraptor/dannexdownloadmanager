//! The nodes the crawler knows: which to ask for samples next (each once per the interval it
//! gave, BEP 51; those that track the most torrents first among the nodes due), which are
//! closest to a torrent's hash, which answered. Bounded: past its size, nodes that don't sample
//! make room first, then those that track the fewest.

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
    /// BEP 51's `num`: how many torrents it tracks (a big sample's node is worth asking).
    num: u32,
}

#[derive(Default)]
pub struct Table {
    nodes: HashMap<SocketAddrV4, Entry>,
    /// Never asked for samples, oldest first.
    fresh: VecDeque<SocketAddrV4>,
    /// Asked, and when they may be asked again.
    due: BinaryHeap<Reverse<(Instant, SocketAddrV4)>>,
    /// Due again now, waiting for a walker: the biggest first.
    ready: Vec<SocketAddrV4>,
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
                num: 0,
            },
        );
        self.fresh.push_back(n.addr);
        true
    }

    /// A node that sent us a query: it is there (learnt when new, its id as it says).
    pub fn heard_from(&mut self, n: Node) {
        if let Some(e) = self.nodes.get_mut(&n.addr) {
            e.id = n.id;
            e.fails = 0;
        } else {
            self.add(n);
        }
    }

    /// Makes room: a node that doesn't sample first, else the sampled one that tracks the
    /// fewest torrents (it won't be asked again for hours), never one waiting for its first
    /// question. Looks at a few only: the table is big and this runs often.
    fn evict(&mut self) -> bool {
        let victim = self
            .nodes
            .iter()
            .filter(|(_, e)| e.sampling != Sampling::Unknown)
            .take(64)
            .min_by_key(|(_, e)| (e.sampling == Sampling::Yes, e.num))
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

    /// It gave samples, of `num` torrents it tracks: asked again after `interval`.
    pub fn sampled(&mut self, addr: SocketAddrV4, interval: Duration, num: u64) {
        if let Some(e) = self.nodes.get_mut(&addr) {
            e.sampling = Sampling::Yes;
            e.num = num.min(u32::MAX as u64) as u32;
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
    /// answer; of those due, the one that tracks the most torrents), else one never asked.
    pub fn next_sample(&mut self) -> Option<SocketAddrV4> {
        let now = Instant::now();
        while let Some(Reverse((at, addr))) = self.due.peek().copied() {
            if at > now {
                break;
            }
            self.due.pop();
            if self.sampling(&addr) == Some(Sampling::Yes) {
                self.ready.push(addr);
            }
        }
        self.ready.retain(|a| {
            self.nodes
                .get(a)
                .is_some_and(|e| e.sampling == Sampling::Yes)
        });
        if let Some(i) = (0..self.ready.len()).max_by_key(|i| self.nodes[&self.ready[*i]].num) {
            return Some(self.ready.swap_remove(i));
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

    /// The `n` nodes closest to `target` among those that answered (what a `find_node` we
    /// answer gives: nodes known to be there); unanswered ones only when too few did.
    pub fn closest_answered(&self, target: &Id, n: usize) -> Vec<Node> {
        let mut all: Vec<(Id, Node)> = self
            .nodes
            .iter()
            .filter(|(_, e)| e.answered)
            .map(|(addr, e)| {
                (
                    e.id.distance(target),
                    Node {
                        id: e.id,
                        addr: *addr,
                    },
                )
            })
            .collect();
        if all.len() < n {
            return self.closest(target, n);
        }
        all.select_nth_unstable_by_key(n - 1, |a| a.0);
        all.truncate(n);
        all.sort_by_key(|a| a.0);
        all.into_iter().map(|(_, node)| node).collect()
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

    /// Up to `n` nodes that answered: the samplers that track the most torrents first (saved
    /// in this order, they are asked first at the next start).
    pub fn answered_nodes(&self, n: usize) -> Vec<Node> {
        let mut all: Vec<(&SocketAddrV4, &Entry)> =
            self.nodes.iter().filter(|(_, e)| e.answered).collect();
        all.sort_by_key(|(_, e)| Reverse((e.sampling == Sampling::Yes, e.num)));
        all.into_iter()
            .take(n)
            .map(|(a, e)| Node { id: e.id, addr: *a })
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
        t.sampled(a, Duration::from_secs(600), 10);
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
        t.sampled(a, DEFAULT_INTERVAL, 10);
        assert!(t.add(node(CAPACITY as u32 + 1)));
        assert_eq!(t.len(), CAPACITY);
    }

    #[tokio::test(start_paused = true)]
    async fn of_the_nodes_due_the_biggest_sampler_goes_first_and_is_kept_longest() {
        let mut t = Table::new((1..=3).map(node).collect());
        for num in [5u64, 5_000, 50] {
            let a = t.next_sample().unwrap();
            t.answered(a, node(1).id);
            t.sampled(a, Duration::from_secs(60), num);
        }
        tokio::time::advance(Duration::from_secs(61)).await;
        assert_eq!(t.next_sample(), Some(node(2).addr), "5,000 torrents");
        assert_eq!(t.next_sample(), Some(node(3).addr), "then 50");
        assert_eq!(t.next_sample(), Some(node(1).addr));
        // Saved in that order, they are asked in it at the next start.
        let saved: Vec<_> = t.answered_nodes(3).iter().map(|n| n.addr).collect();
        assert_eq!(saved, [node(2).addr, node(3).addr, node(1).addr]);
        // A node that queried us is learnt; the closest that answered come first.
        t.heard_from(node(9));
        assert_eq!(t.len(), 4);
        assert!(
            t.closest_answered(&node(9).id, 3)
                .iter()
                .all(|n| n.addr != node(9).addr)
        );
    }
}
