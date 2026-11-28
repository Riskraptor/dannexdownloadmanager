//! The initiator's side of a pairing (`protocol` says why in this order): it commits to all of
//! its own values, learns all of the other side's, reveals its own (both screens show the code),
//! then, once its person clicked Pair, tells the other side and waits for the other person's
//! click. Its connection trusts no certificate yet (there is none to trust before pairing): the
//! code covers the certificate it saw, so a device in the middle shows another code.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use serde::Deserialize;

use super::protocol::{self, Ephemeral, Side, Transcript};
use super::{Failure, Found, id_of};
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
    // Only its own session (it may have been closed or cancelled meanwhile).
    let mut p = inner.pairing.lock().unwrap();
    if p.session
        .as_ref()
        .is_some_and(|s| s.peer.id == found.id && s.initiator)
    {
        match why {
            // The other side's values didn't hold together: counted.
            Err2::Broken => p.fail_counted(),
            Err2::Failed(why) => p.fail(why),
        }
    }
}

/// How an exchange failed.
enum Err2 {
    Failed(Failure),
    /// The other side sent what doesn't hold together (an authority that isn't one).
    Broken,
}

impl From<Failure> for Err2 {
    fn from(f: Failure) -> Self {
        Err2::Failed(f)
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

async fn exchange(inner: &Arc<Inner>, found: &Found) -> Result<(), Err2> {
    let c = client().ok_or(Failure::Unreachable)?;
    let (Some(own_ca), Some(port)) = (inner.remote.authority(), inner.port()) else {
        return Err(Failure::Unreachable.into());
    };
    let own_name = inner.name();
    let eph = Ephemeral::new();
    let nonce = crate::keys::random(16);
    let own = Side {
        id: &inner.me.id,
        name: &own_name,
        key: eph.public(),
        ca: &own_ca,
    };
    let commit = protocol::commitment(&own, &nonce);
    // 1. The commitment; all of the other side's values, and the certificate its connection
    //    showed.
    let r = c
        .post(url(found.addr, "hello"))
        .json(&serde_json::json!({
            "id": inner.me.id, "name": own_name, "commit": hex::encode(commit), "port": port,
        }))
        .send()
        .await
        .map_err(|_| Failure::Unreachable)?;
    if !r.status().is_success() {
        return Err(Failure::Refused.into());
    }
    let cert = r
        .extensions()
        .get::<reqwest::tls::TlsInfo>()
        .and_then(|t| t.peer_certificate())
        .map(mdm_remote::certs::fingerprint)
        .ok_or(Failure::Unreachable)?;
    let back: HelloBack = r.json().await.map_err(|_| Failure::Refused)?;
    let their_key = hex::decode(&back.key).map_err(|_| Failure::Refused)?;
    let their_ca = b64().decode(&back.ca).map_err(|_| Failure::Refused)?;
    if id_of(&back.id).as_deref() != Some(found.id.as_str()) {
        return Err(Failure::Refused.into());
    }
    if !protocol::ca_ok(&their_ca) || mdm_remote::devices::clean_name(&back.name) != back.name {
        return Err(Err2::Broken);
    }
    // 2. This side's values revealed.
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
        return Err(Failure::Refused.into());
    }
    let shared = eph.agree(&their_key).ok_or(Err2::Broken)?;
    let agreed = protocol::agree(
        &shared,
        &Transcript {
            initiator: own,
            responder: Side {
                id: &found.id,
                name: &back.name,
                key: &their_key,
                ca: &their_ca,
            },
            commit: &commit,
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
        s.peer.name = back.name.clone();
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
            return Err(Failure::Refused.into());
        }
        let back: ConfirmBack = r.json().await.map_err(|_| Failure::Refused)?;
        match back.state.as_str() {
            "waiting" => {}
            "paired" => {
                let theirs = hex::decode(&back.mac).unwrap_or_default();
                let want = protocol::confirmation(&agreed.key, "responder");
                if !crate::keys::same(&theirs, &want) {
                    return Err(Failure::Refused.into());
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
            _ => return Err(Failure::Refused.into()),
        }
    }
}

/// Tells the DDM at `addr` that the pairing with it is cancelled (the window closed here, or
/// the codes differ), signed with the pair's `key` once there is one.
pub(crate) fn cancel(inner: &Arc<Inner>, addr: SocketAddr, key: Option<[u8; 32]>) {
    let id = inner.me.id.clone();
    let mac = key
        .map(|k| hex::encode(protocol::confirmation(&k, "cancel")))
        .unwrap_or_default();
    inner.rt.spawn(async move {
        if let Some(c) = client() {
            let _ = c
                .post(url(addr, "cancel"))
                .json(&serde_json::json!({ "id": id, "mac": mac }))
                .send()
                .await;
        }
    });
}
