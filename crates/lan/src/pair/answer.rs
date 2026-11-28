//! The responder's side of a pairing, on its listener: `/lan/pair/hello` (the initiator's
//! commitment; answered with this side's key), `reveal` (its key, checked against the commitment;
//! both screens show the code), `confirm` (the initiator's person approved; answered "waiting"
//! until this side's has too, then "paired"), `cancel`. Only while this DDM's Pair window is
//! open; one pairing at a time.

use std::sync::Arc;
use std::time::Instant;

use axum::Json;
use axum::extract::{ConnectInfo, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use serde::Deserialize;

use super::protocol::{self, Ephemeral, Transcript};
use super::{Found, Session};
use crate::Inner;

type S = State<Arc<Inner>>;

fn refuse(status: StatusCode, code: &str) -> Response {
    (status, Json(serde_json::json!({ "error": code }))).into_response()
}

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

/// A hex id of 32 digits.
fn id_ok(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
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
    if !id_ok(&b.id) || b.id == s.me.id || commit.len() != 32 || b.port == 0 {
        return refuse(StatusCode::BAD_REQUEST, "bad-request");
    }
    let mut p = s.pairing.lock().unwrap();
    if !p.is_open() {
        return refuse(StatusCode::FORBIDDEN, "not-pairing");
    }
    if p.session
        .as_ref()
        .is_some_and(|x| !x.stale() && x.peer.id != b.id)
    {
        return refuse(StatusCode::CONFLICT, "busy");
    }
    // Both sides picked each other at once: the one with the lower id goes on as the
    // initiator, the other answers.
    if p.session
        .as_ref()
        .is_some_and(|x| !x.stale() && x.initiator && s.me.id < b.id)
    {
        return refuse(StatusCode::CONFLICT, "busy");
    }
    let eph = Ephemeral::new();
    let key = hex::encode(eph.public());
    p.session = Some(Session {
        peer: Found {
            id: b.id.to_ascii_lowercase(),
            name: mdm_remote::devices::clean_name(&b.name),
            addr: std::net::SocketAddr::new(from.0.ip(), b.port),
        },
        eph: Some(eph),
        commit,
        initiator: false,
        agreed: None,
        peer_ca: Vec::new(),
        here: false,
        there: false,
        since: Instant::now(),
    });
    drop(p);
    Json(serde_json::json!({ "id": s.me.id, "name": s.name(), "key": key })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct Reveal {
    id: String,
    key: String,
    nonce: String,
    ca: String,
}

pub(crate) async fn reveal(s: S, Json(b): Json<Reveal>) -> Response {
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
    let Some(x) = p
        .session
        .as_mut()
        .filter(|x| x.peer.id == b.id && x.agreed.is_none())
    else {
        return refuse(StatusCode::GONE, "no-pairing");
    };
    // Its key must be the one it committed to before it saw this side's.
    let committed = crate::keys::same(&protocol::commitment(&key, &nonce), &x.commit);
    let agreed = committed
        .then(|| x.eph.take())
        .flatten()
        .and_then(|e| e.agree(&key).map(|shared| (e, shared)));
    let Some((eph, shared)) = agreed else {
        p.fail(super::Failure::Refused);
        return refuse(StatusCode::FORBIDDEN, "commitment");
    };
    let Some(x) = p.session.as_mut() else {
        return refuse(StatusCode::GONE, "no-pairing");
    };
    let t = Transcript {
        initiator: &x.peer.id,
        responder: &s.me.id,
        commit: &x.commit,
        initiator_key: &key,
        responder_key: eph.public(),
        initiator_ca: &ca,
        responder_ca: &own_ca,
        responder_cert: &own_cert,
    };
    x.agreed = Some(protocol::agree(&shared, &t));
    x.peer_ca = ca;
    drop(p);
    Json(serde_json::json!({ "ca": b64().encode(own_ca.as_slice()) })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct Confirm {
    id: String,
    mac: String,
}

pub(crate) async fn confirm(s: S, Json(b): Json<Confirm>) -> Response {
    let mac = hex::decode(&b.mac).unwrap_or_default();
    let mut p = s.pairing.lock().unwrap();
    // Paired already (this side's click came last): said again.
    if let Some((id, key)) = p.recent.clone().filter(|(id, _)| *id == b.id)
        && p.session.as_ref().is_none_or(|x| x.peer.id != id)
    {
        if !crate::keys::same(&mac, &protocol::confirmation(&key, "initiator")) {
            return refuse(StatusCode::FORBIDDEN, "wrong-confirmation");
        }
        let mac = hex::encode(protocol::confirmation(&key, "responder"));
        return Json(serde_json::json!({ "state": "paired", "mac": mac })).into_response();
    }
    let Some(x) = p.session.as_mut().filter(|x| x.peer.id == b.id) else {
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
}

pub(crate) async fn cancel(s: S, Json(b): Json<Cancel>) -> Response {
    let mut p = s.pairing.lock().unwrap();
    if p.session.as_ref().is_some_and(|x| x.peer.id == b.id) {
        p.fail(super::Failure::Refused);
    }
    StatusCode::NO_CONTENT.into_response()
}
