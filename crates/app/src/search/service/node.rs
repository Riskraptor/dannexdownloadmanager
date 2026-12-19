//! The DHT under the search while it is needed: our node started as it was last time, held to
//! the network DDM goes through (none while that one is down), stopped beside the service's
//! loop, and started again when the network changes.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_engine::{DnsChoice, Route};
use mdm_search::dht::{self, Dht, Rpc, Table};
use mdm_search::{Budget, Counters, Crawler, Id};
use tokio_util::sync::CancellationToken;

use super::{Shared, State};

/// How the DHT is reached now.
#[derive(Clone, Debug)]
pub struct Net {
    pub route: Route,
    pub dns: DnsChoice,
    /// The nodes asked first, by name.
    pub routers: Vec<String>,
}

/// Asked each time it matters: the adapter comes and goes while the service runs.
pub type NetNow = Arc<dyn Fn() -> Net + Send + Sync>;

impl Net {
    /// As DDM's other connections go (Options → Connection).
    pub fn own() -> Net {
        let own = crate::settings::own_net();
        Net {
            route: own.route,
            dns: own.dns,
            routers: dht::BOOTSTRAP.iter().map(|s| (*s).to_owned()).collect(),
        }
    }
}

/// What the crawl runs on while it runs.
pub struct Running {
    pub dht: Arc<Dht>,
    pub crawler: Option<Crawler>,
    pub stop: CancellationToken,
    /// When the DHT was last used for a lookup (it stays up a while after one).
    pub used: Instant,
}

pub struct Node {
    pub running: Option<Running>,
    /// A crawl or the DHT being stopped beside the loop (each of its tasks joined: a few ms
    /// measured, however long a task takes to see the stop): a search asked meanwhile, the
    /// phone's too, never waits for it. A new crawl starts once it is done (the old one's end
    /// would turn the node's answers off under the new one).
    stopping: Option<tokio::task::JoinHandle<()>>,
    counters: Arc<Counters>,
    budget: Arc<Budget>,
    dir: PathBuf,
    shared: Arc<Mutex<Shared>>,
    ctx: egui::Context,
    net: NetNow,
    /// No socket for the DHT at the last try.
    refused: bool,
}

impl Node {
    pub fn new(
        counters: Arc<Counters>,
        budget: Arc<Budget>,
        dir: PathBuf,
        shared: Arc<Mutex<Shared>>,
        ctx: egui::Context,
        net: NetNow,
    ) -> Node {
        Node {
            running: None,
            stopping: None,
            counters,
            budget,
            dir,
            shared,
            ctx,
            net,
            refused: false,
        }
    }

    /// The network DDM goes through isn't connected: nothing is asked meanwhile.
    pub fn down(&self) -> bool {
        matches!((self.net)().route, Route::Down { .. })
    }

    pub fn refused(&self) -> bool {
        self.refused
    }

    /// Stops what runs when DDM's connections go another way than it does: at once, its
    /// lookups with it. True when something was stopped.
    pub fn follow_network(&mut self) -> bool {
        let Some(r) = &self.running else { return false };
        if *r.dht.rpc.route() == (self.net)().route {
            return false;
        }
        r.stop.cancel();
        tracing::info!("search: the network changed: the DHT stops, and starts again through it");
        self.stop_beside()
    }

    /// The DHT, started if it isn't: its socket, the nodes saved last time, the routers asked.
    /// One still being stopped ends first: the new one takes its port and its nodes. None while
    /// the network is down.
    pub async fn ensure(&mut self) -> Option<&mut Running> {
        if self.running.is_none() {
            if let Some(h) = self.stopping.take() {
                let _ = h.await;
            }
            self.start().await;
        }
        self.running.as_mut()
    }

    async fn start(&mut self) {
        let net = (self.net)();
        if matches!(net.route, Route::Down { .. }) {
            return;
        }
        let stop = CancellationToken::new();
        // Our node as last time (its id and port: the nodes that keep it find it again), else
        // a new one.
        let me = Dht::load_myself(&self.dir.join("node.json"));
        let id = me.map_or_else(Id::random, |m| m.id);
        let mut rpc = None;
        for port in [me.map_or(0, |m| m.port), 0] {
            match Rpc::bind_as(
                SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)),
                &net.route,
                id,
                self.counters.clone(),
                self.budget.clone(),
                false,
                stop.clone(),
            )
            .await
            {
                Ok(r) => {
                    rpc = Some(r);
                    break;
                }
                Err(e) if port == 0 => {
                    // Tried again every second while the crawl is on: said once.
                    if !std::mem::replace(&mut self.refused, true) {
                        tracing::warn!("search: no UDP socket for the DHT: {e}");
                    }
                }
                Err(_) => {}
            }
        }
        let Some(rpc) = rpc else { return };
        self.refused = false;
        let saved = Dht::load(&self.dir.join("nodes.json"), false);
        let n = saved.len();
        let d = Arc::new(Dht::new(rpc, Table::new(saved), net.routers).with_dns(net.dns));
        self.shared.lock().unwrap().state = State::Starting;
        self.ctx.request_repaint();
        // The routers asked beside the service's loop: a search typed meanwhile never waits for
        // the network.
        let boot = d.clone();
        boot.save_myself(&self.dir.join("node.json"));
        tokio::spawn(async move {
            let found = boot.bootstrap().await;
            tracing::info!("search: the DHT started ({n} saved nodes, {found} known after asking)");
        });
        self.running = Some(Running {
            dht: d,
            crawler: None,
            stop,
            used: Instant::now(),
        });
    }

    /// Something is still being stopped beside the loop.
    pub fn stopping(&self) -> bool {
        self.stopping.as_ref().is_some_and(|h| !h.is_finished())
    }

    /// The DHT and its crawl stopped beside the loop; false when none ran.
    pub fn stop_beside(&mut self) -> bool {
        let Some(r) = self.running.take() else {
            return false;
        };
        let dir = self.dir.clone();
        self.beside(async move { end(r, &dir).await });
        true
    }

    /// The crawl alone stopped beside the loop (lookups go on); false when none ran.
    pub fn stop_crawl(&mut self) -> bool {
        let Some(cr) = self.running.as_mut().and_then(|r| r.crawler.take()) else {
            return false;
        };
        self.beside(async move {
            let t = Instant::now();
            cr.stop().await;
            let ms = t.elapsed().as_millis();
            tracing::info!("search: the crawl stopped (in {ms} ms, beside the loop)");
        });
        true
    }

    /// Everything stopped, waited for (the index emptied, the service ending).
    pub async fn stop(&mut self) {
        if let Some(h) = self.stopping.take() {
            let _ = h.await;
        }
        if let Some(r) = self.running.take() {
            end(r, &self.dir).await;
        }
    }

    /// `stop` run beside the service's loop, after what was being stopped already: the DHT's
    /// port and nodes are let go in order, before a new crawl or DHT takes them.
    fn beside(&mut self, stop: impl Future<Output = ()> + Send + 'static) {
        let before = self.stopping.take();
        self.stopping = Some(tokio::spawn(async move {
            if let Some(h) = before {
                let _ = h.await;
            }
            stop.await;
        }));
    }
}

async fn end(r: Running, dir: &Path) {
    if let Some(c) = r.crawler {
        c.stop().await;
    }
    r.dht.save(&dir.join("nodes.json"));
    r.dht.save_myself(&dir.join("node.json"));
    r.stop.cancel();
}

/// Waits until the DHT knows enough nodes to look a torrent up (asking the routers again when
/// it knows none), for at most a few seconds.
pub async fn ready(dht: &Dht) {
    // A lookup asks the eight closest nodes it knows.
    const READY_NODES: usize = 8;
    let until = Instant::now() + Duration::from_secs(8);
    let wait = async {
        while dht.nodes() < READY_NODES && Instant::now() < until {
            if dht.nodes() == 0 {
                dht.bootstrap().await;
            } else {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }
    };
    // A DHT stopped meanwhile asks no one.
    tokio::select! {
        _ = wait => {}
        _ = dht.rpc.stopped() => {}
    }
}
