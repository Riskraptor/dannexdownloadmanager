//! One network of a download (`Net`): how its connections are made and what they do, and the
//! download's context as a connection on it sees it (`Ctx::on_net`): the same file, planner and
//! address, with this network's clients, limits and speeds.

use std::collections::HashMap;

use super::super::*;
use crate::net::Binding;
use crate::networks::dial::{Dialer, Held};
use crate::networks::{Choice, Link};

/// A connection attempt over one of several networks gets no longer than this: the others go on
/// meanwhile, and it is tried again soon.
const CONNECT_MOST: Duration = Duration::from_secs(10);

/// The networks of a download, shared by its supervisor and its connections.
pub(in crate::download) struct Nets {
    pub(super) choice: Choice,
    /// The network its first request went over: the one opened fully from the start.
    pub(super) main: String,
    /// A connection's first bytes, or a slow disk: the supervisor looks again.
    pub(super) nudge: tokio::sync::Notify,
    /// No more connections than this, all networks together (a service's own limit).
    pub(super) most: std::sync::atomic::AtomicU32,
    /// A write kept a connection waiting for long (`SLOW_DISK`) since the supervisor looked.
    pub(super) disk_slow: AtomicBool,
    pub(super) notes: Mutex<Notes>,
    /// The networks met so far, kept for a repair's next round.
    made: Mutex<HashMap<String, Arc<Net>>>,
}

/// Who brought what.
#[derive(Default)]
pub(super) struct Notes {
    /// The networks in the order they came: `Networks::list`'s.
    pub(super) links: Vec<Arc<Link>>,
    /// Each connection's network: its place in `links`.
    pub(super) of: HashMap<WorkerId, usize>,
    /// `[from, to)` and the network that brought it.
    pub(super) brought: Vec<(u64, u64, usize)>,
    /// Each connection's last entry in `brought`, which grows while it goes on there.
    last: HashMap<WorkerId, usize>,
}

impl Notes {
    /// `link`'s place.
    pub(super) fn place(&mut self, link: &Arc<Link>) -> usize {
        match self.links.iter().position(|l| l.id() == link.id()) {
            Some(i) => {
                self.links[i] = link.clone();
                i
            }
            None => {
                self.links.push(link.clone());
                self.links.len() - 1
            }
        }
    }
}

/// Ranges kept for the coloured bar: a long download cut into very many parts shows the first
/// ones.
const BROUGHT: usize = 4096;

impl Nets {
    pub(super) fn new(choice: Choice, main: String) -> Nets {
        Nets {
            choice,
            main,
            nudge: Default::default(),
            most: u32::MAX.into(),
            disk_slow: Default::default(),
            notes: Default::default(),
            made: Default::default(),
        }
    }

    /// The server takes `most` connections of this download, however many networks.
    pub(in crate::download) fn at_most(&self, most: u32) {
        self.most.store(most.max(1), Ordering::Relaxed);
    }

    /// Whether connections `a` and `b` are on the same network.
    pub(in crate::download) fn same(&self, a: WorkerId, b: WorkerId) -> bool {
        let notes = self.notes.lock().unwrap();
        notes.of.get(&a) == notes.of.get(&b)
    }

    /// `link` as it is connected now.
    pub(super) fn net(&self, ctx: &Ctx, link: &Arc<Link>) -> Result<Arc<Net>, Error> {
        let binding = link.binding().ok_or_else(|| not_connected(link))?;
        let mut made = self.made.lock().unwrap();
        if let Some(net) = made.get(link.id())
            && net.binding == binding
            && Arc::ptr_eq(&net.link, link)
        {
            return Ok(net.clone());
        }
        let net = Arc::new(Net::new(ctx, self, link.clone(), binding)?);
        made.insert(link.id().to_owned(), net.clone());
        Ok(net)
    }
}

/// `link` isn't connected.
pub(super) fn not_connected(link: &Link) -> Error {
    Error::Net {
        kind: NetKind::Timeout,
        cause: format!("{} is not connected", link.name()),
    }
}

/// How a network's connections are made.
enum Way {
    /// DDM's own sockets, straight to the server (`networks::dial`).
    Straight(Arc<Dialer>, Mutex<HashMap<WorkerId, Held>>),
    /// Through a proxy: the usual clients, bound to the network's address.
    Proxied(Lanes),
    /// FTP's sessions.
    Ftp(Arc<crate::ftp::Site>),
}

/// One network of a download while it stays connected as it is.
pub(in crate::download) struct Net {
    pub(super) link: Arc<Link>,
    binding: Arc<Binding>,
    way: Way,
    /// As `Shared`'s of the same names, for this network alone.
    best_speed: std::sync::atomic::AtomicU64,
    range_ttfb: std::sync::atomic::AtomicU64,
    pub(super) got: std::sync::atomic::AtomicU64,
    /// What one of its connections receives (a running average), bytes/s; 0 unknown.
    each: std::sync::atomic::AtomicU64,
}

impl Net {
    fn new(ctx: &Ctx, nets: &Nets, link: Arc<Link>, binding: Arc<Binding>) -> Result<Net, Error> {
        let opts = on_link(&ctx.opts, &link, &binding);
        let target = ctx.target();
        let seen = ctx.shared.seen.get_or_init(Default::default).clone();
        let way = if let Some(site) = &ctx.ftp {
            Way::Ftp(Arc::new(site.through(&opts)))
        } else if super::begin::proxy_of(&opts, &target.url).is_some() {
            Way::Proxied(lanes_for(
                &opts,
                &target.url,
                &ctx.as_get,
                &seen,
                client(&opts, &target.url, &ctx.as_get, &seen)?,
                false,
            ))
        } else {
            let board = nets.choice.board().clone();
            Way::Straight(
                Dialer::new(board, link.clone(), &opts, seen, POOL_IDLE)?,
                Default::default(),
            )
        };
        Ok(Net {
            link,
            binding,
            way,
            best_speed: Default::default(),
            range_ttfb: u64::MAX.into(),
            got: Default::default(),
            each: Default::default(),
        })
    }

    /// What its next request is expected to do, for the planner's splits; None until one of its
    /// connections was measured.
    pub(in crate::download) fn pace(
        &self,
        fallback_setup: Duration,
    ) -> Option<crate::planner::Pace> {
        let speed = self.each.load(Ordering::Relaxed);
        let setup = match self.range_ttfb.load(Ordering::Relaxed) {
            u64::MAX => fallback_setup,
            ms => Duration::from_millis(ms),
        };
        (speed > 0).then_some(crate::planner::Pace { speed, setup })
    }
}

/// `opts` for a connection on `link`.
pub(super) fn on_link(opts: &Options, link: &Arc<Link>, binding: &Arc<Binding>) -> Options {
    let mut opts = opts.clone();
    opts.route = net::Route::Bound(binding.clone());
    opts.link = Some(link.clone());
    opts.connect_timeout = opts.connect_timeout.min(CONNECT_MOST);
    opts
}

impl Ctx {
    /// This download as connection `id` on `net` sees it, stopped by `cancel`.
    pub(super) fn on_net(&self, net: &Arc<Net>, cancel: CancellationToken) -> Ctx {
        Ctx {
            validators: self.validators.clone(),
            target: self.target.clone(),
            sources: self.sources.clone(),
            origin: self.origin.clone(),
            refreshed: self.refreshed.clone(),
            size: self.size,
            file: self.file.clone(),
            opts: on_link(&self.opts, &net.link, &net.binding),
            shared: self.shared.clone(),
            cancel,
            ranges: self.ranges.clone(),
            advertised: self.advertised,
            wait_for_ranges: self.wait_for_ranges,
            range_answered: self.range_answered.clone(),
            as_get: self.as_get.clone(),
            web_page_ok: self.web_page_ok,
            ftp: match &net.way {
                Way::Ftp(site) => Some(site.clone()),
                _ => None,
            },
            browser: None,
            lanes: self.lanes.clone(),
            ttfb: self.ttfb,
            state_file: self.state_file.clone(),
            nets: self.nets.clone(),
            net: Some(net.clone()),
        }
    }

    /// Asks `req` on connection `id`: its own client's connection, on its network.
    pub(in crate::download) async fn send(
        &self,
        id: WorkerId,
        req: RequestBuilder,
    ) -> Result<Response, Error> {
        let Some(net) = &self.net else {
            return Ok(req.send().await?);
        };
        match &net.way {
            Way::Straight(dialer, held) => {
                let mine = {
                    let mut held = held.lock().unwrap();
                    held.entry(id).or_insert_with(|| Held::new(dialer)).clone()
                };
                let jar = self.opts.cookies.clone();
                mine.send(req.build()?, |headers, from, to| {
                    let mut headers = scoped_headers(headers, from, to);
                    if jar_hop(jar.as_deref(), from, to)
                        && let Some(jar) = &jar
                    {
                        jar.attach(&mut headers, to);
                    }
                    headers
                })
                .await
            }
            Way::Proxied(lanes) => Ok(lanes.client(id).execute(req.build()?).await?),
            Way::Ftp(_) => Ok(req.send().await?),
        }
    }

    /// Connection `id`'s next request opens a new connection (`Lanes::renew`).
    pub(in crate::download) fn renew(&self, id: WorkerId) {
        match self.net.as_ref().map(|n| &n.way) {
            None => self.lanes.renew(id),
            Some(Way::Straight(_, held)) => {
                held.lock().unwrap().remove(&id);
            }
            Some(Way::Proxied(lanes)) => lanes.renew(id),
            Some(Way::Ftp(_)) => {}
        }
    }

    /// Whether a silence is timed here (`Lanes::timed_here`).
    pub(in crate::download) fn timed_here(&self) -> bool {
        match self.net.as_ref().map(|n| &n.way) {
            None => self.lanes.timed_here(),
            Some(Way::Straight(..)) => true,
            Some(Way::Proxied(lanes)) => lanes.timed_here(),
            Some(Way::Ftp(_)) => false,
        }
    }

    /// A client for the requests beside the download's own (a link's refresh).
    pub(in crate::download) fn plain_client(&self) -> Client {
        let target = self.target();
        if self.net.is_none() {
            return target.client;
        }
        let url = self.origin.as_ref().map_or(&target.url, |(u, _)| u);
        client(&self.opts, url, &self.as_get, &Default::default()).unwrap_or(target.client)
    }

    /// The most connections the download may have, its networks together.
    pub(in crate::download) fn most_connections(&self) -> u32 {
        let each = self.opts.connections();
        match &self.nets {
            None => each,
            Some(nets) => {
                let networks = nets.notes.lock().unwrap().links.len().max(1) as u32;
                each.saturating_mul(networks)
            }
        }
    }

    /// `Shared::best_speed`, or its network's.
    pub(in crate::download) fn best_speed(&self) -> &std::sync::atomic::AtomicU64 {
        match &self.net {
            None => &self.shared.best_speed,
            Some(net) => &net.best_speed,
        }
    }

    /// `Shared::range_ttfb`, or its network's.
    pub(in crate::download) fn range_ttfb(&self) -> &std::sync::atomic::AtomicU64 {
        match &self.net {
            None => &self.shared.range_ttfb,
            Some(net) => &net.range_ttfb,
        }
    }

    /// `Shared::got`, or its network's.
    pub(in crate::download) fn got(&self) -> &std::sync::atomic::AtomicU64 {
        match &self.net {
            None => &self.shared.got,
            Some(net) => &net.got,
        }
    }

    /// `n` bytes came: the new count (`Ctx::got`).
    pub(in crate::download) fn got_more(&self, n: u64) -> u64 {
        let all = self.shared.got.fetch_add(n, Ordering::Relaxed) + n;
        match &self.net {
            None => all,
            Some(net) => net.got.fetch_add(n, Ordering::Relaxed) + n,
        }
    }

    /// A connection's first bytes of a part: how many its server takes at once, at least, and
    /// over several networks the sign to open more.
    pub(in crate::download) fn first_bytes(&self) {
        let host = self.target().url.host_str().unwrap_or("").to_owned();
        let Some((nets, net)) = self.nets.as_ref().zip(self.net.as_ref()) else {
            let now = self.shared.with_planner(|p| p.receiving_workers()) as u32;
            self.host_limits().working(&host, now);
            return;
        };
        let now = self.receiving_on(nets, &net.link);
        let board = nets.choice.board();
        board
            .caps
            .working(&crate::networks::Board::key(&host, &net.link), now);
        nets.nudge.notify_one();
    }

    /// The connections receiving on `link`.
    pub(super) fn receiving_on(&self, nets: &Nets, link: &Arc<Link>) -> u32 {
        let ids: Vec<WorkerId> = self.shared.with_planner(|p| {
            let held = p.segments().iter().filter(|s| s.receiving);
            held.filter_map(|s| s.worker).collect()
        });
        let mut notes = nets.notes.lock().unwrap();
        let place = notes.place(link);
        ids.iter()
            .filter(|id| notes.of.get(id) == Some(&place))
            .count() as u32
    }

    /// Connection `id` receives at `speed` after `on_net`: over several networks the planner
    /// splits by it, and its network's connections are expected to do as much.
    pub(in crate::download) fn going_at(&self, id: WorkerId, speed: u64, on_net: Duration) {
        let Some(net) = &self.net else { return };
        if on_net < MEASURE_AFTER || speed == 0 {
            return;
        }
        self.shared.with_planner(|p| p.set_speed(id, speed));
        let old = net.each.load(Ordering::Relaxed);
        let new = crate::sources::schedule::blend(old, speed);
        net.each.store(new, Ordering::Relaxed);
    }

    /// Connection `id` received `n` bytes of the file at `at`, its own to write.
    pub(in crate::download) fn brought(&self, id: WorkerId, at: u64, n: u64) {
        let Some(nets) = self.nets.as_ref().filter(|_| self.net.is_some() && n > 0) else {
            return;
        };
        let mut notes = nets.notes.lock().unwrap();
        let Some(&place) = notes.of.get(&id) else {
            return;
        };
        if let Some(&i) = notes.last.get(&id)
            && let Some(last) = notes.brought.get_mut(i)
            && last.1 == at
            && last.2 == place
        {
            last.1 = at + n;
            return;
        }
        if notes.brought.len() < BROUGHT {
            let i = notes.brought.len();
            notes.brought.push((at, at + n, place));
            notes.last.insert(id, i);
        }
    }

    /// A write kept the connection waiting for `waited`: over several networks, which can
    /// together outrun a disk, the supervisor opens fewer connections for a while.
    pub(in crate::download) fn disk_took(&self, waited: Duration) {
        if waited < SLOW_DISK || self.shared.flushing.load(Ordering::Acquire) {
            return;
        }
        if let Some(nets) = self.nets.as_ref().filter(|_| self.net.is_some()) {
            nets.disk_slow.store(true, Ordering::Relaxed);
            nets.nudge.notify_one();
        }
    }
}

/// A write this late says the disk can't keep up with the networks.
const SLOW_DISK: Duration = Duration::from_millis(500);
