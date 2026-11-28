//! The initiator's side of a pairing: it commits to its key, learns the other's, reveals its own
//! (both screens show the code), then, once its person clicked Pair, tells the other side and
//! waits for the other person's click. Its connection trusts no certificate yet (there is none
//! to trust before pairing): the code covers the certificate it saw, so a device in the middle
//! shows another code.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use serde::Deserialize;

use super::protocol::{self, Ephemeral, Transcript};
use super::{Failure, Found};
use crate::Inner;

/// How often the other side is asked whether its person clicked Pair.
const ASK_EVERY: Duration = Duration::from_millis(400);

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

/// The client a pairing talks through: any certificate accepted, and the one seen kept
/// (`tls_info`), no proxy.
fn client() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .tls_info(true)
        .no_proxy()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(10))
        .build()
        .ok()
}

fn url(addr: SocketAddr, path: &str) -> String {
    format!("https://{addr}/lan/pair/{path}")
}

#[derive(Deserialize)]
struct HelloBack {
    id: String,
    name: String,
    key: String,
}

#[derive(Deserialize)]
struct RevealBack {
    ca: String,
}

#[derive(Deserialize)]
struct ConfirmBack {
    state: String,
    #[serde(default)]
    mac: String,
}

/// Pairs with `found` (see the module); the pairing's state says how it ends.
pub(crate) async fn run(inner: Arc<Inner>, found: Found) {
    let why = match exchange(&inner, &found).await {
        Ok(()) => return,
        Err(why) => why,
    };
    // Only its own session (it may have become the answering side meanwhile).
    let mut p = inner.pairing.lock().unwrap();
    if p.session
        .as_ref()
        .is_some_and(|s| s.peer.id == found.id && s.initiator)
    {
        p.fail(why);
    }
}

/// Whether the pairing with `found` is still this one (not closed, cancelled or replaced).
fn current(inner: &Inner, found: &Found) -> bool {
    inner
        .pairing
        .lock()
        .unwrap()
        .session
        .as_ref()
        .is_some_and(|s| s.peer.id == found.id && s.initiator)
}

async fn exchange(inner: &Arc<Inner>, found: &Found) -> Result<(), Failure> {
    let c = client().ok_or(Failure::Unreachable)?;
    let (Some(own_ca), Some(port)) = (inner.remote.authority(), inner.port()) else {
        return Err(Failure::Unreachable);
    };
    let eph = Ephemeral::new();
    let nonce = crate::keys::random(16);
    let commit = protocol::commitment(eph.public(), &nonce);
    // 1. The commitment; the other side's key, and the certificate its connection showed.
    let r = c
        .post(url(found.addr, "hello"))
        .json(&serde_json::json!({
            "id": inner.me.id, "name": inner.name(), "commit": hex::encode(commit), "port": port,
        }))
        .send()
        .await
        .map_err(|_| Failure::Unreachable)?;
    if !r.status().is_success() {
        return Err(Failure::Refused);
    }
    let cert = r
        .extensions()
        .get::<reqwest::tls::TlsInfo>()
        .and_then(|t| t.peer_certificate())
        .map(mdm_remote::certs::fingerprint)
        .ok_or(Failure::Unreachable)?;
    let back: HelloBack = r.json().await.map_err(|_| Failure::Refused)?;
    let their_key = hex::decode(&back.key).map_err(|_| Failure::Refused)?;
    if back.id != found.id {
        return Err(Failure::Refused);
    }
    // 2. This side's key revealed; the other side's authority.
    let r = c
        .post(url(found.addr, "reveal"))
        .json(&serde_json::json!({
            "id": inner.me.id, "key": hex::encode(eph.public()), "nonce": hex::encode(&nonce),
            "ca": b64().encode(own_ca.as_slice()),
        }))
        .send()
        .await
        .map_err(|_| Failure::Unreachable)?;
    if !r.status().is_success() {
        return Err(Failure::Refused);
    }
    let back_ca: RevealBack = r.json().await.map_err(|_| Failure::Refused)?;
    let their_ca = b64().decode(&back_ca.ca).map_err(|_| Failure::Refused)?;
    let shared = eph.agree(&their_key).ok_or(Failure::Refused)?;
    let agreed = protocol::agree(
        &shared,
        &Transcript {
            initiator: &inner.me.id,
            responder: &found.id,
            commit: &commit,
            initiator_key: eph.public(),
            responder_key: &their_key,
            initiator_ca: &own_ca,
            responder_ca: &their_ca,
            responder_cert: &cert,
        },
    );
    {
        let mut p = inner.pairing.lock().unwrap();
        let Some(s) = p
            .session
            .as_mut()
            .filter(|s| s.peer.id == found.id && s.initiator)
        else {
            return Ok(());
        };
        s.agreed = Some(agreed.clone());
        s.peer_ca = their_ca;
        s.peer.name = mdm_remote::devices::clean_name(&back.name);
    }
    // 3. This side's person approves; then the other's is waited for.
    let mac = hex::encode(protocol::confirmation(&agreed.key, "initiator"));
    loop {
        tokio::time::sleep(ASK_EVERY).await;
        if !current(inner, found) {
            return Ok(());
        }
        let here = inner
            .pairing
            .lock()
            .unwrap()
            .session
            .as_ref()
            .is_some_and(|s| s.here);
        if !here {
            continue;
        }
        let r = c
            .post(url(found.addr, "confirm"))
            .json(&serde_json::json!({ "id": inner.me.id, "mac": mac }))
            .send()
            .await
            .map_err(|_| Failure::Unreachable)?;
        if !r.status().is_success() {
            return Err(Failure::Refused);
        }
        let back: ConfirmBack = r.json().await.map_err(|_| Failure::Refused)?;
        match back.state.as_str() {
            "waiting" => {
                if let Some(s) = inner.pairing.lock().unwrap().session.as_mut() {
                    s.there = false;
                }
            }
            "paired" => {
                let theirs = hex::decode(&back.mac).unwrap_or_default();
                let want = protocol::confirmation(&agreed.key, "responder");
                if !crate::keys::same(&theirs, &want) {
                    return Err(Failure::Refused);
                }
                let peer = {
                    let mut p = inner.pairing.lock().unwrap();
                    if let Some(s) = p.session.as_mut() {
                        s.there = true;
                    }
                    p.finish()
                };
                if let Some(peer) = peer {
                    inner.paired(peer);
                }
                return Ok(());
            }
            _ => return Err(Failure::Refused),
        }
    }
}

/// Tells the DDM at `addr` that the pairing with it is cancelled (the window closed here).
pub(crate) fn cancel(inner: &Arc<Inner>, addr: SocketAddr) {
    let id = inner.me.id.clone();
    inner.rt.spawn(async move {
        if let Some(c) = client() {
            let _ = c
                .post(url(addr, "cancel"))
                .json(&serde_json::json!({ "id": id }))
                .send()
                .await;
        }
    });
}
