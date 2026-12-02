//! The responder's side of a pairing, on its listener (`protocol` says why in this order):
//! `/lan/pair/hello` (the initiator's commitment; answered with all of this side's values),
//! `reveal` (the initiator's values, checked against the commitment in full; both screens show
//! the code), `confirm` (the initiator's person approved; answered "waiting" until this side's
//! has too, then "paired"), `cancel` (from the same address, with the pair's key once there is
//! one). While this DDM's Pair window is open, or else asking its person by a prompt (`asked`:
//! LAN Boost is on, its routes are there), never while locked, one pairing at a time, never while
//! this side is the initiator of its own, as often as `limit` lets each network (a network whose
//! request was declined asks no more for a while).

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Instant;

use axum::Json;
use axum::extract::{ConnectInfo, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use serde::Deserialize;

use super::protocol::{self, Ephemeral, Side, Transcript};
use super::{Failure, Found, Session, id_of};
use crate::Inner;

type S = State<Arc<Inner>>;

fn refuse(status: StatusCode, code: &str) -> Response {
    (status, Json(serde_json::json!({ "error": code }))).into_response()
}

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

/// A name as it may be given: already clean (no control characters, trimmed, short), not empty.
fn name_ok(name: &str) -> bool {
    !name.is_empty() && mdm_remote::devices::clean_name(name) == name
}

#[derive(Deserialize)]
pub(crate) struct Hello {
    id: String,
    name: String,
    commit: String,
    /// Its listener's port (where it is reached once paired).
    port: u16,
}

pub(crate) async fn hello(
    s: S,
    ConnectInfo(from): ConnectInfo<mdm_remote::Peer>,
    Json(b): Json<Hello>,
) -> Response {
    let commit = hex::decode(&b.commit).unwrap_or_default();
    let Some(id) = id_of(&b.id).filter(|id| *id != s.me.id) else {
        return refuse(StatusCode::BAD_REQUEST, "bad-request");
    };
    if commit.len() != 32 || b.port == 0 || !name_ok(&b.name) {
        return refuse(StatusCode::BAD_REQUEST, "bad-request");
    }
    let ip = from.0.ip();
    if !s.hellos.lock().unwrap().hello(ip, Instant::now()) {
        return refuse(StatusCode::TOO_MANY_REQUESTS, "too-soon");
    }
    let Some(own_ca) = s.remote.authority() else {
        return refuse(StatusCode::SERVICE_UNAVAILABLE, "no-certificate");
    };
    let own_name = s.name();
    let mut p = s.pairing.lock().unwrap();
    // The Pair window closed: its person is asked by a prompt (`State::request`).
    let asked = !p.is_open();
    if p.locked().is_some() {
        return refuse(StatusCode::FORBIDDEN, "locked");
    }
    // One at a time, whoever asks: a session under way is never replaced, and this side never
    // answers while it is the initiator of its own.
    if p.session.as_ref().is_some_and(|x| !x.stale()) {
        return refuse(StatusCode::CONFLICT, "busy");
    }
    let eph = Ephemeral::new();
    let key = hex::encode(eph.public());
    p.session = Some(Session {
        peer: Found {
            id,
            name: b.name.clone(),
            addr: std::net::SocketAddr::new(ip, b.port),
        },
        eph: Some(eph),
        commit,
        own_name: own_name.clone(),
        initiator: false,
        agreed: None,
        peer_ca: Vec::new(),
        here: false,
        there: false,
        since: Instant::now(),
        asked,
        engaged: false,
        prompted: false,
    });
    drop(p);
    Json(serde_json::json!({
        "id": s.me.id, "name": own_name, "key": key, "ca": b64().encode(own_ca.as_slice()),
        "asked": asked,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub(crate) struct Reveal {
    id: String,
    key: String,
    nonce: String,
    ca: String,
}

/// The session for `id` from `ip` (the address its hello came from, or it was found at), this
/// side answering it (`answering`) or either way.
fn session_of<'a>(
    p: &'a mut super::State,
    id: &str,
    ip: IpAddr,
    answering: bool,
) -> Option<&'a mut Session> {
    let id = id_of(id)?;
    p.session
        .as_mut()
        .filter(|x| x.peer.id == id && x.peer.addr.ip() == ip && !(answering && x.initiator))
}

pub(crate) async fn reveal(
    s: S,
    ConnectInfo(from): ConnectInfo<mdm_remote::Peer>,
    Json(b): Json<Reveal>,
) -> Response {
    let (Ok(key), Ok(nonce), Ok(ca)) = (
        hex::decode(&b.key),
        hex::decode(&b.nonce),
        b64().decode(&b.ca),
    ) else {
        return refuse(StatusCode::BAD_REQUEST, "bad-request");
    };
    let (Some(own_ca), Some(own_cert)) = (s.remote.authority(), s.remote.fingerprint()) else {
        return refuse(StatusCode::SERVICE_UNAVAILABLE, "no-certificate");
    };
    let mut p = s.pairing.lock().unwrap();
    let Some(x) = session_of(&mut p, &b.id, from.0.ip(), true).filter(|x| x.agreed.is_none())
    else {
        return refuse(StatusCode::GONE, "no-pairing");
    };
    let theirs = Side {
        id: &x.peer.id,
        name: &x.peer.name,
        key: &key,
        ca: &ca,
    };
    // Every value it reveals must be the one it committed to before it saw this side's, and
    // its authority one.
    let holds = protocol::opens(&x.commit, &theirs, &nonce) && protocol::ca_ok(&ca);
    let agreed = holds
        .then(|| x.eph.take())
        .flatten()
        .and_then(|e| e.agree(&key).map(|shared| (e, shared)));
    let Some((eph, shared)) = agreed else {
        // No code was shown: not the Pair window's try (anyone could send this), but its
        // network waits longer before its next hello.
        p.fail(Failure::Refused);
        drop(p);
        s.hellos.lock().unwrap().bad(from.0.ip(), Instant::now());
        return refuse(StatusCode::FORBIDDEN, "commitment");
    };
    let Some(x) = p.session.as_mut() else {
        return refuse(StatusCode::GONE, "no-pairing");
    };
    let t = Transcript {
        initiator: Side {
            id: &x.peer.id,
            name: &x.peer.name,
            key: &key,
            ca: &ca,
        },
        responder: Side {
            id: &s.me.id,
            name: &x.own_name,
            key: eph.public(),
            ca: &own_ca,
        },
        commit: &x.commit,
        responder_cert: &own_cert,
    };
    x.agreed = Some(protocol::agree(&shared, &t));
    x.peer_ca = ca;
    let asked = x.asked;
    drop(p);
    // The prompt shows now, whatever the app is doing.
    if asked {
        s.remote.wake();
    }
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
pub(crate) struct Confirm {
    id: String,
    mac: String,
}

pub(crate) async fn confirm(
    s: S,
    ConnectInfo(from): ConnectInfo<mdm_remote::Peer>,
    Json(b): Json<Confirm>,
) -> Response {
    let mac = hex::decode(&b.mac).unwrap_or_default();
    let Some(id) = id_of(&b.id) else {
        return refuse(StatusCode::BAD_REQUEST, "bad-request");
    };
    let mut p = s.pairing.lock().unwrap();
    // Paired already (this side's click came last): said again.
    if let Some((rid, key)) = p.recent.clone().filter(|(rid, _)| *rid == id)
        && p.session.as_ref().is_none_or(|x| x.peer.id != rid)
    {
        if !crate::keys::same(&mac, &protocol::confirmation(&key, "initiator")) {
            return refuse(StatusCode::FORBIDDEN, "wrong-confirmation");
        }
        let mac = hex::encode(protocol::confirmation(&key, "responder"));
        return Json(serde_json::json!({ "state": "paired", "mac": mac })).into_response();
    }
    let Some(x) = session_of(&mut p, &id, from.0.ip(), true) else {
        return refuse(StatusCode::GONE, "no-pairing");
    };
    let Some(agreed) = x.agreed.clone() else {
        return refuse(StatusCode::GONE, "no-pairing");
    };
    if !crate::keys::same(&mac, &protocol::confirmation(&agreed.key, "initiator")) {
        return refuse(StatusCode::FORBIDDEN, "wrong-confirmation");
    }
    x.there = true;
    if !x.here {
        return Json(serde_json::json!({ "state": "waiting" })).into_response();
    }
    let peer = p.finish();
    drop(p);
    if let Some(peer) = peer {
        s.paired(peer);
    }
    let mac = hex::encode(protocol::confirmation(&agreed.key, "responder"));
    Json(serde_json::json!({ "state": "paired", "mac": mac })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct Cancel {
    id: String,
    /// Once the codes are shown: `confirmation(key, "cancel")`.
    #[serde(default)]
    mac: String,
}

pub(crate) async fn cancel(
    s: S,
    ConnectInfo(from): ConnectInfo<mdm_remote::Peer>,
    Json(b): Json<Cancel>,
) -> Response {
    let mac = hex::decode(&b.mac).unwrap_or_default();
    let mut p = s.pairing.lock().unwrap();
    // Only the session's own other side, from its own address; with the pair's key once there
    // is one.
    let allowed = session_of(&mut p, &b.id, from.0.ip(), false).is_some_and(|x| match &x.agreed {
        None => true,
        Some(a) => crate::keys::same(&mac, &protocol::confirmation(&a.key, "cancel")),
    });
    if !allowed {
        return refuse(StatusCode::FORBIDDEN, "not-yours");
    }
    p.fail(Failure::Refused);
    StatusCode::NO_CONTENT.into_response()
}
