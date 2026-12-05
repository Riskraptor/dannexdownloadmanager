//! Reach from anywhere (crates/reach): while the remote control is on and Options → Remote says
//! so, DDM's iroh node runs, and a paired device whose NodeId DDM knows (given when it paired, or
//! later: `/api/node`) reaches the same HTTPS from any network. Each stream is served as a TCP
//! connection is: TLS with DDM's own certificate (the device pins its authority), then the page's
//! routes, the same tokens; a request over it must carry the token of the device whose NodeId
//! connected. LAN Boost's routes stay on the local network (the stand-in address isn't local).

use std::sync::{Arc, Weak};
use std::time::Duration;

use axum::extract::ConnectInfo;

use crate::{Inner, Peer};

/// Reach's settings: on or off, and where it relays.
#[derive(Clone, Debug)]
pub struct Settings {
    pub on: bool,
    pub config: mdm_reach::Config,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            on: true,
            config: mdm_reach::Config::default(),
        }
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) settings: Settings,
    pub(crate) running: Option<Arc<mdm_reach::Reach>>,
    /// Starting now (the node binds and finds its relay off the caller's thread).
    starting: bool,
    /// Bumped at each start or stop: a start that ended after a newer one is closed.
    generation: u64,
}

/// The NodeId a request came over (an extension each reach stream's requests carry).
#[derive(Clone, Debug)]
pub struct ReachNode(pub String);

/// Starts or stops the node as `on` (the listener runs with the page) and the settings say.
pub(crate) fn apply(this: &Arc<Inner>, on: bool) {
    let mut r = this.reach.lock().unwrap();
    let want = on && r.settings.on;
    if !want {
        r.generation += 1;
        r.starting = false;
        if let Some(n) = r.running.take() {
            let rt = this.rt.clone();
            rt.spawn(async move {
                if let Ok(n) = Arc::try_unwrap(n) {
                    n.close().await;
                }
            });
        }
        return;
    }
    if r.running.is_some() || r.starting {
        return;
    }
    r.starting = true;
    r.generation += 1;
    let generation = r.generation;
    let config = r.settings.config.clone();
    let via = relays_said(&config.relays);
    let key = mdm_reach::load_key(&this.dir.join("reach").join("node.key"));
    let weak = Arc::downgrade(this);
    this.rt.spawn(async move {
        let allowed: mdm_reach::Allowed = {
            let weak = weak.clone();
            Arc::new(move |node: &str| {
                weak.upgrade().is_some_and(|i| {
                    i.devices.lock().unwrap().list().iter().any(|d| {
                        d.node
                            .as_deref()
                            .is_some_and(|n| n.eq_ignore_ascii_case(node))
                    })
                })
            })
        };
        let serve: mdm_reach::Serve = {
            let weak = weak.clone();
            Arc::new(move |io, node| Box::pin(serve(weak.clone(), io, node)))
        };
        let started = mdm_reach::Reach::start(key, config, allowed, serve).await;
        let Some(this) = weak.upgrade() else { return };
        // Kept when it is still the one wanted; else closed (off, or started again meanwhile).
        let late = {
            let mut r = this.reach.lock().unwrap();
            r.starting = false;
            match started {
                Ok(node) if r.generation == generation => {
                    tracing::info!(
                        "reach: on, as node {}…, through {via} when no direct path works",
                        &node.node_id()[..8]
                    );
                    r.running = Some(Arc::new(node));
                    None
                }
                Ok(node) => Some(node),
                Err(e) => {
                    tracing::warn!("reach: can't start ({e}); the local network only");
                    return;
                }
            }
        };
        match late {
            Some(node) => node.close().await,
            None => {
                // Its NodeId joins the records and the pairing link.
                let st = this.state.lock().unwrap();
                Inner::advertise(&this, &st);
            }
        }
    });
}

/// The relays "reach: on" names in the log: the user's own by its origin only (no path).
fn relays_said(relays: &mdm_reach::Relays) -> String {
    match relays {
        mdm_reach::Relays::Public => "iroh's public relays".into(),
        mdm_reach::Relays::Own(u) => format!("the relay at {}", u.origin().ascii_serialization()),
        mdm_reach::Relays::Map(_) => "the relays given".into(),
        mdm_reach::Relays::Off => "no relay".into(),
    }
}

/// One stream from paired device `node`: TLS with DDM's certificate, then the page's routes.
async fn serve(weak: Weak<Inner>, io: mdm_reach::Stream, node: String) {
    let Some(this) = weak.upgrade() else { return };
    let (tls, app) = {
        let st = this.state.lock().unwrap();
        let Some(tls) = st.tls.clone() else { return };
        if !st.config.on {
            return;
        }
        let state = crate::http::State::new(this.clone(), st.config.hosts.clone(), st.generation);
        (tls, crate::http::app(state, true, None))
    };
    drop(this);
    let acceptor = tokio_rustls::TlsAcceptor::from(tls);
    let Ok(Ok(stream)) = tokio::time::timeout(Duration::from_secs(10), acceptor.accept(io)).await
    else {
        return;
    };
    let app = app
        .layer(axum::Extension(ConnectInfo(Peer(
            mdm_reach::stand_in_addr(),
        ))))
        .layer(axum::Extension(ReachNode(node)));
    let service = hyper_util::service::TowerToHyperService::new(app);
    let _ = hyper::server::conn::http1::Builder::new()
        .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
        .await;
}
