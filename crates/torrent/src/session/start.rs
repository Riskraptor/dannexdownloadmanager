//! A session started as Torrent settings say: its listener, its DHT (and how it is doing, in
//! DDM's log), its port kept for the next one, and the saved torrents checked before librqbit
//! restores them.

use super::*;

/// Torrents checking their files at once (librqbit's default is 3). A torrent waits for a free
/// one before it downloads anything: behind three big torrents restored at start and checked
/// again, a new one stayed "starting" for minutes. Most checks are short (fastresume reads a
/// sample), so more at once cost little.
pub(crate) const CONCURRENT_CHECKS: usize = 8;

/// How long a connection to a peer may take (librqbit's default is 10 s). A swarm's address
/// list is full of peers gone or behind a firewall, and each attempt holds one of the
/// torrent's peer slots until it fails: shorter, the live peers are reached sooner. A peer that
/// answers does in well under a second.
pub(crate) const PEER_CONNECT_TIMEOUT: Duration = Duration::from_secs(4);

/// Peers per torrent (librqbit's default is 128), connected or being tried.
pub(crate) const PEER_LIMIT: usize = 200;

/// The session's blocking permits (librqbit's default is 8): every piece written takes one for
/// as long as it writes, and every file stream holds one for as long as it lives (librqbit's
/// `FileStream`). With eight, the Dannex Player's streams (a seek opens another, subtitles one
/// each, two players at once) could hold them all, and no piece that came could be written, so
/// nothing more ever came. The player keeps at most half of these (crates/app player/server.rs
/// `STREAMS`); the rest are for the writes, more than all eight were.
pub const BLOCKING_PERMITS: usize = 24;

/// The DHT's first nodes on the internet (#650): the public routers BitTorrent clients use. Any
/// one that answers is enough; they are asked together, and the rest no more once one has
/// answered. librqbit's own two alone left the DHT empty where neither answered (a name
/// resolving to an old address, a network blocking one), and magnet links without trackers
/// then found no peer. Later starts begin with the nodes saved in `dht.json`.
pub const DHT_BOOTSTRAP: &[&str] = &[
    "dht.libtorrent.org:25401",
    "dht.transmissionbt.com:6881",
    "router.bittorrent.com:6881",
    "router.utorrent.com:6881",
];

/// The DHT's first nodes: the ones a test names, else [`DHT_BOOTSTRAP`].
pub(crate) fn bootstrap_nodes(cfg: &Config) -> Vec<String> {
    cfg.dht_bootstrap
        .clone()
        .unwrap_or_else(|| DHT_BOOTSTRAP.iter().map(|a| (*a).to_owned()).collect())
}

/// How the listener takes peers: TCP and uTP (BEP 29) on the same port, TCP alone when uTP is
/// off, uTP alone in a test that turned TCP off.
pub(crate) fn transport(cfg: &Config) -> librqbit::ListenerMode {
    match (cfg.tcp, cfg.utp) {
        (_, false) => librqbit::ListenerMode::TcpOnly,
        (true, true) => librqbit::ListenerMode::TcpAndUtp,
        (false, true) => librqbit::ListenerMode::UtpOnly,
    }
}

/// The nodes the DHT knows once it is usable: a lookup asks the 8 closest to a torrent.
pub(crate) const DHT_READY_NODES: usize = 8;

/// How long the DHT may know fewer than [`DHT_READY_NODES`] before DDM's log says it reaches no
/// one: a working network gets there in a second or two.
pub(crate) const DHT_SILENT_AFTER: Duration = Duration::from_secs(30);

/// How the DHT is doing, in DDM's log: once it knows enough nodes to look torrents up, or that
/// it still doesn't after [`DHT_SILENT_AFTER`] (and later when it does). librqbit's own warnings
/// can't tell: "error in bootstrap" names each public router that didn't answer, also while
/// another one did, and its "no successful lookups, 0 errors" is the router's IPv6 lookup (no
/// IPv6 address) standing in for the IPv4 one that timed out. Those are left out of the log
/// (`mdm_crash::logs`); this says what matters, whether the DHT works.
pub(crate) fn watch_dht(session: &Session) {
    let Some(dht) = session.get_dht().cloned() else {
        return;
    };
    let stop = session.cancellation_token().child_token();
    tokio::spawn(async move {
        let t0 = std::time::Instant::now();
        let mut silent = false;
        loop {
            let every = if silent { 5 } else { 1 };
            tokio::select! {
                _ = stop.cancelled() => return,
                _ = tokio::time::sleep(Duration::from_millis(500 * every)) => {}
            }
            let s = dht.stats();
            let nodes = s.routing_table_size + s.routing_table_size_v6;
            let secs = t0.elapsed().as_secs_f64();
            if nodes >= DHT_READY_NODES {
                tracing::info!("torrents: DHT ready, {nodes} nodes after {secs:.1} s");
                return;
            }
            if !silent && t0.elapsed() >= DHT_SILENT_AFTER {
                silent = true;
                tracing::warn!(
                    "torrents: the DHT knows {nodes} nodes after {secs:.0} s: no DHT node \
                     answers (UDP blocked by a firewall, a VPN or the network?); magnet links \
                     without trackers can't find peers"
                );
            }
        }
    });
}

/// The file in the state folder that keeps the port picked when Torrent settings name none
/// (#650): the next session listens on it again, so peers that learned it, and a router's or
/// firewall's rule for it, still reach DDM.
pub(crate) const PORT_FILE: &str = "listen-port";

pub(crate) fn saved_port(state_dir: &Path) -> Option<u16> {
    std::fs::read_to_string(state_dir.join(PORT_FILE))
        .ok()?
        .trim()
        .parse()
        .ok()
        .filter(|p| *p != 0)
}

/// Where the session listens, in DDM's log (#650): a listener on every address is one IPv6
/// socket that takes IPv4 too, which Windows' `netstat -p tcp` (IPv4 only) doesn't list.
/// `saved_nodes`: the DHT started from the nodes the last session saved (`dht.json`).
pub(crate) fn log_network(session: &Session, saved_nodes: bool, mode: librqbit::ListenerMode) {
    let on = match mode {
        librqbit::ListenerMode::TcpOnly => "TCP",
        librqbit::ListenerMode::UtpOnly => "uTP (UDP)",
        librqbit::ListenerMode::TcpAndUtp => "TCP and uTP (UDP)",
    };
    match session.listen_addr() {
        Some(a) if a.ip().is_unspecified() && a.is_ipv6() => tracing::info!(
            "torrents: listening for peers on {on} port {} (every address, IPv4 and IPv6: {a})",
            a.port()
        ),
        Some(a) => tracing::info!("torrents: listening for peers on {on} {a}"),
        None => tracing::info!("torrents: not listening for peers (Torrent settings or a proxy)"),
    }
    if let Some(dht) = session.get_dht() {
        tracing::info!(
            "torrents: DHT on UDP {}, starting from {}",
            dht.listen_addr(),
            if saved_nodes {
                "the nodes the last session saved, and the bootstrap nodes"
            } else {
                "the bootstrap nodes"
            }
        );
    }
}

/// Before librqbit restores its saved torrents (`session.json` and a `<hash>.torrent` for each,
/// in `dir`), take out the ones the name check refuses, and those saved without their .torrent
/// (whose names it can't check): the app adds those again itself, through `add` and its own
/// copy. So are those that were whole and whose files have gone (`share::lost`): restored, they
/// would fetch them all again with nobody asking. The rest keep only the trackers DDM may contact (`trackers`, `proxied`), in the list and
/// in their .torrent; an Internet Archive item added before DDM knew them gets the Archive's web
/// seed and trackers in its .torrent (`archive::with_known`). Rewritten through a temporary file; a list that can't be read is left to
/// librqbit. Each one kept tells `parking` its chosen files and folder (its files are opened as
/// the session restores it).
pub(crate) fn prepare_saved(
    dir: &Path,
    proxied: bool,
    parking: &parking::Registry,
    archive: &url::Url,
) {
    let db = dir.join("session.json");
    let Ok(text) = std::fs::read_to_string(&db) else {
        return;
    };
    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(&text) else {
        return;
    };
    let Some(saved) = doc.get_mut("torrents").and_then(|t| t.as_object_mut()) else {
        return;
    };
    let mut changed = false;
    saved.retain(|_, entry| {
        let Some(hash) = entry.get("info_hash").and_then(|h| h.as_str()) else {
            changed = true;
            return false;
        };
        let hash = hash.to_ascii_lowercase();
        let file = dir.join(format!("{hash}.torrent"));
        let bytes = std::fs::read(&file).ok().filter(|b| check_bytes(b).is_ok());
        let Some(bytes) = bytes else {
            for ext in ["torrent", "bitv"] {
                let _ = std::fs::remove_file(dir.join(format!("{hash}.{ext}")));
            }
            changed = true;
            return false;
        };
        let known = archive::with_known(&bytes, archive);
        let wanted = known.as_deref().unwrap_or(&bytes);
        if let Some(filtered) = trackers::filter_torrent(wanted, proxied).filter(|f| *f != bytes) {
            let _ = std::fs::write(&file, filtered);
        }
        if let Some(list) = entry.get_mut("trackers").and_then(|t| t.as_array_mut()) {
            let before = list.len();
            list.retain(|t| t.as_str().is_some_and(|t| trackers::allowed(t, proxied)));
            changed |= list.len() != before;
        }
        if let Some(folder) = entry.get("output_folder").and_then(|f| f.as_str()) {
            let files = entry.get("only_files").and_then(|f| f.as_array()).map(|f| {
                f.iter()
                    .filter_map(|i| i.as_u64().map(|i| i as usize))
                    .collect()
            });
            let folder = PathBuf::from(folder);
            let files: Option<Vec<usize>> = files;
            // Its piece map stays: should the files come back (a drive plugged in again), they
            // are checked on a sample, not in full.
            if std::fs::read(dir.join(format!("{hash}.bitv")))
                .is_ok_and(|map| share::lost(&bytes, &folder, files.as_deref(), &map))
            {
                tracing::info!("torrents: {hash} was whole and its files have gone: not restored");
                let _ = std::fs::remove_file(&file);
                changed = true;
                return false;
            }
            parking.want(&hash, files, folder);
        }
        true
    });
    if !changed {
        return;
    }
    let Ok(out) = serde_json::to_string(&doc) else {
        return;
    };
    let tmp = dir.join("session.json.ddm-tmp");
    if std::fs::write(&tmp, &out).is_ok()
        && std::fs::read_to_string(&tmp).is_ok_and(|back| back == out)
    {
        let _ = std::fs::rename(&tmp, &db);
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

impl Torrents {
    pub async fn start(cfg: Config) -> Result<Torrents, TorrentError> {
        std::fs::create_dir_all(&cfg.state_dir).map_err(engine)?;
        let proxied = cfg.proxy.is_some();
        let v4_only = cfg.bind.as_ref().is_some_and(Bind::v4_only);
        let bind_ip = match &cfg.bind {
            Some(Bind::Address(ip)) => Some(*ip),
            _ => None,
        };
        // Offline only without one named: a test's DHT on loopback is still on.
        let dht_on = cfg.dht && !proxied && (!cfg.offline || cfg.dht_bootstrap.is_some());
        let dht = || {
            dht_on.then(|| librqbit::DhtSessionConfig {
                bootstrap_addrs: Some(bootstrap_nodes(&cfg)),
                persistence: Some(librqbit::dht::DhtPersistenceConfig {
                    dump_interval: None,
                    config_filename: Some(cfg.state_dir.join("dht.json")),
                }),
                ..Default::default()
            })
        };
        // Offline (tests): loopback only. A set address: that one (with the port asked for).
        // Bound to an address: on it.
        let ip = cfg.listen_ip.or(bind_ip).or(cfg
            .offline
            .then_some(std::net::IpAddr::V4(Ipv4Addr::LOCALHOST)));
        let listening = cfg.listen && !proxied;
        // No port in Torrent settings: the one the last session listened on, when there was one.
        let saved = if listening && cfg.port.is_none() {
            saved_port(&cfg.state_dir)
        } else {
            None
        };
        let listen = |port: u16| ListenerOptions {
            // uTP (BEP 29) on the same port as TCP: libtorrent's and µTorrent's peers try it
            // first. librqbit's outgoing uTP connections leave from this listener's socket.
            mode: transport(&cfg),
            listen_addr: match ip {
                Some(ip) => (ip, port).into(),
                None => {
                    let mut any = ListenerOptions::default().listen_addr;
                    any.set_port(port);
                    any
                }
            },
            // UPnP forwards a port on the router: not through a chosen adapter (#35), and
            // pointless (and noisy) on loopback.
            enable_upnp_port_forwarding: cfg.upnp
                && !cfg.offline
                && cfg.bind.is_none()
                && ip.is_none_or(|i| !i.is_loopback()),
            ipv4_only: cfg.offline || v4_only || ip.is_some_and(|i| i.is_ipv4()),
            ..Default::default()
        };
        // A list librqbit can't read would stop the session from starting: only a file there.
        let parking = Arc::new(parking::Registry::new(cfg.state_dir.join(PARTS)));
        let blocklist_url = cfg
            .blocklist
            .as_deref()
            .filter(|p| p.is_file())
            .and_then(|p| url::Url::from_file_path(p).ok())
            .map(|u| u.to_string());
        let opts = |port: u16| SessionOptions {
            dht: dht(),
            listen: listening.then(|| listen(port)),
            // Through a proxy, its own handshake comes first: librqbit's timeout then.
            connect: Some(ConnectionOptions {
                proxy_url: cfg.proxy.clone(),
                // TCP off only where uTP can carry the connections (a test of uTP alone).
                enable_tcp: cfg.tcp || !listening || !cfg.utp,
                peer_opts: Some(PeerConnectionOptions {
                    connect_timeout: (!proxied).then_some(PEER_CONNECT_TIMEOUT),
                    ..Default::default()
                }),
            }),
            concurrent_init_limit: Some(CONCURRENT_CHECKS),
            runtime_worker_threads: Some(BLOCKING_PERMITS),
            peer_limit: Some(PEER_LIMIT),
            blocklist_url: blocklist_url.clone(),
            disable_trackers: cfg.offline,
            // Behind a proxy, UDP trackers are dropped (they would go around it): their client
            // sends from loopback, so no UDP can leave. A set listen address: that one (tests,
            // on loopback). Else librqbit's choice (every address, or loopback offline).
            udp_tracker_bind_ip: if proxied {
                Some(std::net::IpAddr::V4(Ipv4Addr::LOCALHOST))
            } else {
                cfg.listen_ip
            },
            disable_local_service_discovery: cfg.offline
                || !cfg.lsd
                || proxied
                || cfg.bind.is_some(),
            ipv4_only: cfg.offline || v4_only,
            // Every socket of the session held to the chosen adapter (#35, #143).
            bind_device_name: match &cfg.bind {
                Some(Bind::Device { name, .. }) => Some(name.clone()),
                _ => None,
            },
            bind_ip,
            fastresume: true,
            // Only the files ticked reach the torrent's folder (`parking`).
            default_storage_factory: Some(librqbit::storage::StorageFactoryExt::boxed(
                parking::Factory(parking.clone()),
            )),
            persistence: Some(SessionPersistenceConfig::Json {
                folder: Some(cfg.state_dir.join("session")),
            }),
            // Major and minor only: the exact build would help someone aiming at one (#40).
            client_name_and_version: Some(format!(
                "DannexDownloadManager/{}.{}",
                env!("CARGO_PKG_VERSION_MAJOR"),
                env!("CARGO_PKG_VERSION_MINOR")
            )),
            // Its HTTP clients (trackers, UPnP) with DDM's TLS setup: on a system without CA
            // certificates librqbit's own can't be built and the session wouldn't start; with
            // it, plain HTTP trackers work and HTTPS ones fail saying why (mdm_engine::tls).
            configure_http_client: Some(Arc::new(mdm_engine::tls::configure)),
            ..Default::default()
        };
        let archive = cfg
            .archive
            .clone()
            .unwrap_or_else(|| url::Url::parse(archive::ARCHIVE).expect("the Archive's address"));
        prepare_saved(&cfg.state_dir.join("session"), proxied, &parking, &archive);
        let saved_nodes = dht_on && cfg.state_dir.join("dht.json").is_file();
        let output = cfg.state_dir.join("unsorted");
        let port = cfg.port.or(saved).unwrap_or(0);
        let session = match Session::new_with_opts(output.clone(), opts(port)).await {
            // The saved port taken (another program has it now): any other one. A port set in
            // Torrent settings is kept, and its error says why.
            Err(e) if saved.is_some() => {
                tracing::warn!(
                    "torrents: can't listen on port {port} again ({e:#}); taking another one"
                );
                Session::new_with_opts(output, opts(0)).await
            }
            started => started,
        }
        // With its causes: "error starting listeners: error binding: …" says why (an adapter's
        // address gone, #143).
        .map_err(|e| engine(format!("{e:#}")))?;
        log_network(&session, saved_nodes, transport(&cfg));
        watch_dht(&session);
        // The torrents' web seeds (BEP 19), served to the session as peers of DDM's own.
        webseed::start(&session, &cfg);
        if let (true, None, Some(addr)) = (listening, cfg.port, session.listen_addr())
            && saved != Some(addr.port())
        {
            let _ = std::fs::write(cfg.state_dir.join(PORT_FILE), addr.port().to_string());
        }
        let api = Api::new(session.clone(), None);
        let checks: Arc<Checks> = Default::default();
        let rates: Arc<PeerRates> = Default::default();
        // The first reading here, so the torrents restored are known from the start.
        let first = read_all(&session, &api, &checks, &rates, &HashSet::new());
        let watch = {
            let (session, api, checks) = (session.clone(), api.clone(), checks.clone());
            watch::Watch::start(first, watch::EVERY, move |wanted| {
                read_all(&session, &api, &checks, &rates, wanted)
            })
        };
        Ok(Torrents {
            session,
            api,
            proxied,
            local: cfg.offline,
            http: crate::http::client(&cfg, cfg.offline, true),
            // A set listen address (tests, on loopback) is where UDP goes from too.
            udp: crate::scrape::Udp {
                route: cfg.bind.as_ref().map(Bind::route).unwrap_or_default(),
                from: cfg.listen_ip,
            },
            adding: tokio::sync::Mutex::new(()),
            session_dir: cfg.state_dir.join("session"),
            checks,
            watch,
            pause_after_check: Default::default(),
            parking,
            files_cache: Default::default(),
            archive,
            cache_on: AtomicBool::new(false),
            caches: cfg
                .caches
                .clone()
                .unwrap_or_else(|| cache::CACHES.iter().map(|c| (*c).to_owned()).collect()),
            cache_http: crate::http::no_redirects(&cfg),
        })
    }
}
