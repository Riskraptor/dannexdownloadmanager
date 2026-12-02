//! The walk: node after node asked for a sample of the torrents it tracks (BEP 51), each
//! toward a random target so the walk spreads over the whole space; the nodes in each answer
//! feed the next questions. A node that doesn't know the question still gives its nodes (it
//! answers it as `find_node`, or with error 204 and is asked `find_node` once).

use super::*;

/// An info hash a node said it tracks: that node has its peers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub hash: Id,
    pub from: SocketAddrV4,
}

/// One step: the next node asked; its samples. None when no node was waiting (the caller
/// bootstraps or waits).
pub async fn step(dht: &Dht) -> Option<Vec<Sample>> {
    let next = dht.table.lock().unwrap().next_sample();
    let addr = next?;
    match dht
        .rpc
        .query(addr, Query::SampleInfohashes(Id::random()))
        .await
    {
        Ok(reply) => return Some(take_reply(dht, addr, reply)),
        Err(QueryError::Refused(_)) => {
            dht.table.lock().unwrap().no_sampling(addr);
            Counters::add(&dht.rpc.counters.non_sampling_nodes, 1);
            // It is there and knows other nodes: asked for them instead.
            if let Ok(reply) = dht.rpc.query(addr, Query::FindNode(Id::random())).await {
                let mut t = dht.table.lock().unwrap();
                t.answered(addr, reply.id);
                reply.nodes.into_iter().for_each(|n| {
                    t.add(n);
                });
            }
        }
        Err(QueryError::Stopped) => {}
        Err(_) => dht.table.lock().unwrap().failed(addr),
    }
    Some(Vec::new())
}

/// A node's answer to `sample_infohashes`: its nodes learnt, whether it samples, when to ask
/// it again; its samples.
fn take_reply(dht: &Dht, addr: SocketAddrV4, reply: Reply) -> Vec<Sample> {
    let mut t = dht.table.lock().unwrap();
    t.answered(addr, reply.id);
    for n in &reply.nodes {
        t.add(*n);
    }
    let samples_it = reply.num.is_some() || reply.interval.is_some() || !reply.samples.is_empty();
    if samples_it {
        let interval = reply
            .interval
            .map(Duration::from_secs)
            .unwrap_or(table::DEFAULT_INTERVAL);
        t.sampled(addr, interval);
        Counters::add(&dht.rpc.counters.sampling_nodes, 1);
    } else {
        t.no_sampling(addr);
        Counters::add(&dht.rpc.counters.non_sampling_nodes, 1);
    }
    drop(t);
    Counters::add(&dht.rpc.counters.samples, reply.samples.len() as u64);
    reply
        .samples
        .into_iter()
        .map(|hash| Sample { hash, from: addr })
        .collect()
}
