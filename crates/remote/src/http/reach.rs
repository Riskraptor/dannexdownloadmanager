//! Where a paired device finds this DDM now (`GET /api/reach`, and `POST /api/node`'s answer):
//! its iroh NodeId with its relay and its direct addresses (the local network's and the public
//! ones iroh found), and the remote control's own addresses on the local network.
//!
//! A phone that dials the NodeId alone needs n0's address lookup, which holds the relay only and
//! is fed by this DDM publishing to it over HTTPS; on a lossy network that publishing fails for
//! hours (`os error 10060`) and the phone can't find the computer, or finds it through a relay
//! when it sits on the same Wi-Fi. Told all of this while it can ask, the phone dials the whole
//! address (straight to the computer from the first packet when a direct path is there, the
//! relay at once otherwise, no lookup), and at home it tries the computer's current addresses
//! when the one it kept stops answering. Paired devices only: nothing here is published.

use std::net::SocketAddr;

use axum::response::Response;

use super::{Paired, S, json};
use crate::{Inner, Status};

/// The answer: `node` (null while reach is off), `relay` (null without one), `addrs` (iroh's
/// direct addresses, `ip:port`) and `home` (the remote control's, `ip:port`, never loopback).
pub(crate) fn info(inner: &Inner) -> serde_json::Value {
    let node = inner
        .reach
        .lock()
        .unwrap()
        .running
        .as_ref()
        .map(|r| (r.node_id(), r.addr()));
    let home: Vec<String> = match &inner.state.lock().unwrap().status {
        Some(Status::Listening(a)) => home(a),
        _ => Vec::new(),
    };
    let (id, relay, addrs) = match node {
        Some((id, addr)) => (
            Some(id),
            addr.relay_urls().next().map(|u| u.to_string()),
            addr.ip_addrs().map(SocketAddr::to_string).collect(),
        ),
        None => (None, None, Vec::new()),
    };
    serde_json::json!({ "node": id, "relay": relay, "addrs": addrs, "home": home })
}

/// The remote control's addresses a device elsewhere on the network can use.
fn home(listening: &[SocketAddr]) -> Vec<String> {
    listening
        .iter()
        .filter(|a| !a.ip().is_loopback())
        .map(SocketAddr::to_string)
        .collect()
}

pub(super) async fn reach(s: S, Paired(_): Paired) -> Response {
    json(info(&s.inner).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_leaves_this_computer_out() {
        let a: Vec<SocketAddr> = ["127.0.0.1:8090", "192.168.88.10:8090", "[fd00::5]:8090"]
            .iter()
            .map(|s| s.parse().unwrap())
            .collect();
        assert_eq!(home(&a), ["192.168.88.10:8090", "[fd00::5]:8090"]);
    }
}
