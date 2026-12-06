//! A torrent's peers: first from the node that sampled it (it tracks the torrent, so one
//! question usually does), else by the usual lookup toward the hash (BEP 5), three questions
//! at a time; with BEP 33's estimate of how many seed it and how many download it.

use super::*;

/// What a lookup found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Peers {
    pub peers: Vec<SocketAddrV4>,
    /// BEP 33's estimates, from the nodes' filters joined; None when no node sent one.
    pub seeds: Option<u32>,
    pub leechers: Option<u32>,
    pub queries: u32,
}

/// Peers enough to get a torrent's metadata from (most addresses a node gives are gone or
/// behind a firewall).
pub const ENOUGH_PEERS: usize = 16;

/// Questions at once.
const ALPHA: usize = 3;

/// A question unanswered this long is slow: one more goes out beside it, up to ALPHA more,
/// and the slow one may still answer until its timeout (libtorrent's way). Measured, about a
/// third of the questions never answer: three of them held a lookup for a whole timeout.
/// The questions a lookup may cost stay the same; it only waits less. (Also giving up the
/// slow ones once nothing is left to ask was tried: more questions a second, no more
/// torrents, a quarter more bytes a torrent.)
const SLOW: std::time::Duration = std::time::Duration::from_secs(1);

/// The nodes a lookup keeps asking toward the hash.
const WIDTH: usize = 8;

/// `max_queries`: what one lookup may cost (a lookup of the whole way is about 20 to 30).
pub async fn get_peers(
    dht: &Dht,
    hash: Id,
    first: Option<SocketAddrV4>,
    max_queries: u32,
    scrape: bool,
) -> Peers {
    let mut out = Peers::default();
    let mut seen_peers: HashSet<SocketAddrV4> = HashSet::new();
    let mut seeds_bloom = [0u8; 256];
    let mut peers_bloom = [0u8; 256];
    let (mut any_seeds, mut any_peers) = (false, false);
    let mut asked: HashSet<SocketAddrV4> = HashSet::new();
    // Candidates by distance to the hash; the node that sampled it before any.
    let mut queue: Vec<(Id, SocketAddrV4)> = Vec::new();
    if let Some(f) = first {
        queue.push((Id::default(), f));
    }
    for n in dht.table.lock().unwrap().closest(&hash, WIDTH) {
        queue.push((n.id.distance(&hash), n.addr));
    }
    let mut answered: Vec<Id> = Vec::new();
    let mut running = tokio::task::JoinSet::new();
    // Questions out past SLOW with no answer since: as many more may go out.
    let mut slow = 0;
    loop {
        queue.sort_by_key(|c| std::cmp::Reverse(c.0));
        queue.dedup_by_key(|c| c.1);
        // The farthest distance still worth asking: the WIDTH-th closest that answered.
        let bound = {
            let mut a = answered.clone();
            a.sort();
            a.get(WIDTH - 1).copied()
        };
        while running.len() < ALPHA + slow && out.queries < max_queries {
            let Some((d, addr)) = queue.pop() else { break };
            if !asked.insert(addr) || bound.is_some_and(|b| d > b) {
                continue;
            }
            out.queries += 1;
            let rpc = dht.rpc.clone();
            running.spawn(async move {
                let q = Query::GetPeers {
                    info_hash: hash,
                    scrape,
                };
                (addr, rpc.query(addr, q).await)
            });
            // One question to the node that sampled it before the others.
            if first == Some(addr) {
                break;
            }
        }
        let next = match tokio::time::timeout(SLOW, running.join_next()).await {
            Ok(next) => {
                slow = 0;
                next
            }
            Err(_) => {
                slow = (slow + 1).min(ALPHA);
                continue;
            }
        };
        let Some(Ok((addr, answer))) = next else {
            break;
        };
        let reply = match answer {
            Ok(r) => r,
            Err(QueryError::Stopped) => break,
            Err(_) => {
                dht.table.lock().unwrap().failed(addr);
                continue;
            }
        };
        answered.push(reply.id.distance(&hash));
        {
            let mut t = dht.table.lock().unwrap();
            t.answered(addr, reply.id);
            for n in &reply.nodes {
                t.add(*n);
            }
        }
        for p in reply.peers {
            if seen_peers.insert(p) {
                out.peers.push(p);
            }
        }
        for (dst, src, any) in [
            (&mut seeds_bloom, &reply.seeds_bloom, &mut any_seeds),
            (&mut peers_bloom, &reply.peers_bloom, &mut any_peers),
        ] {
            if let Some(b) = src {
                *any = true;
                dst.iter_mut().zip(b.iter()).for_each(|(d, s)| *d |= s);
            }
        }
        if out.peers.len() >= ENOUGH_PEERS && (!scrape || any_seeds) {
            break;
        }
        for n in reply.nodes {
            queue.push((n.id.distance(&hash), n.addr));
        }
    }
    running.abort_all();
    out.seeds = any_seeds.then(|| krpc::bloom_count(&seeds_bloom));
    out.leechers = any_peers.then(|| krpc::bloom_count(&peers_bloom));
    Counters::add(&dht.rpc.counters.lookups, 1);
    if !out.peers.is_empty() {
        Counters::add(&dht.rpc.counters.with_peers, 1);
    }
    out
}
