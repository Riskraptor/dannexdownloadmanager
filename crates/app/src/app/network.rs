//! The network side of the main window (`crate::network`): which downloads wait for the network
//! (metered, cheap hours, a cap) and starting them again when they may, the data plan's usage,
//! the latency probe's targets and "Leave room for other apps"' limit, and "Why is it slow?".

use super::*;
use crate::network::{self as net, Reason};

/// The network's commands (menus, the Speed Limiter's menu).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum NetCmd {
    /// Right-click → Why is it slow?
    WhySlow,
    /// Right-click → Download anyway (a download waiting for the network).
    Anyway,
    /// Right-click → Wait for cheap hours (a check item).
    Cheap,
    /// Downloads → Speed Limiter → Leave room for other apps (a check item).
    LeaveRoom,
}

/// How often the waiting downloads are weighed again and the network side publishes.
const TICK: Duration = Duration::from_secs(1);

impl App {
    /// What the network side does at every frame: the probe's samples taken, and once a second
    /// the waiting downloads weighed again, the probe told where to ask, what changed saved and
    /// published.
    pub(super) fn network_tick(&mut self, ctx: &egui::Context) {
        for (at, addr, rtt) in self.net.prober.take() {
            self.net.delays.push(at, addr, rtt);
            self.net.fresh |= rtt.is_some();
        }
        for id in net::take_why() {
            self.open_why(id);
        }
        // A download whose size has just become known stops at once on a metered connection
        // (or under the data plan), not up to a second later: a fast line moves a lot in that.
        if self.net.cost().metered() || self.settings.network.plan.on {
            self.stop_running_that_must_wait();
        }
        if self.net.ticked.is_some_and(|t| t.elapsed() < TICK) {
            return;
        }
        self.net.ticked = Some(Instant::now());
        self.track_running();
        self.weigh_holds();
        self.restart_tick();
        self.aim_probe();
        let today = crate::clock::now().date_naive();
        if self
            .net
            .compacted
            .is_none_or(|t| t.elapsed() > Duration::from_secs(60))
        {
            self.net.compacted = Some(Instant::now());
            let ids: std::collections::HashSet<u64> = self.items.iter().map(|i| i.id).collect();
            self.net
                .store()
                .saved
                .compact(today, |id| ids.contains(&id));
        }
        self.net.store().tick();
        self.publish_network();
        if self.net.why.is_some() || !self.net.holds.is_empty() {
            ctx.request_repaint_after(TICK);
        }
    }

    /// When each running download started running (for "Why is it slow?").
    fn track_running(&mut self) {
        let now = Instant::now();
        let live: Vec<u64> = self
            .items
            .iter()
            .filter(|i| i.live.is_some())
            .map(|i| i.id)
            .collect();
        self.net.running_since.retain(|id, _| live.contains(id));
        for id in live {
            self.net.running_since.entry(id).or_insert(now);
        }
    }

    // ---- holding downloads --------------------------------------------------------------

    /// The data plan's caps now.
    pub(super) fn plan_room(&mut self) -> net::Room {
        let plan = self.settings.network.plan.clone();
        let today = crate::clock::now().date_naive();
        let start = net::cycle_start(today, plan.month_day);
        let saved = &self.net.store().saved;
        net::Room {
            month_used: saved.between(start, today, plan.metered_only),
            month_limit: plan.month_limit(),
            day_used: saved.between(today, today, plan.metered_only),
            day_limit: plan.day_limit(),
        }
    }

    /// What the gate knows of download `i`.
    fn gate_item(&mut self, id: u64) -> Option<net::GateItem> {
        let (remaining, running) = self.items.iter().find(|i| i.id == id).map(|i| {
            (
                i.size.map(|s| s.saturating_sub(i.downloaded)),
                i.live.is_some(),
            )
        })?;
        let saved = &self.net.store().saved;
        Some(net::GateItem {
            remaining,
            anyway: saved.anyway.contains(&id),
            chosen: saved.cheap.contains(&id),
            running,
        })
    }

    /// Why download `id` must wait now, if it must.
    fn reason_now(&mut self, id: u64) -> Option<Reason> {
        let item = self.gate_item(id)?;
        let room = self.plan_room();
        let plan = self.settings.network.plan.clone();
        net::hold(
            &item,
            &net::GateNow {
                metered: self.net.cost().metered(),
                metered_over: self.settings.network.metered_over(),
                plan: &plan,
                room,
                at: crate::clock::now().naive_local(),
            },
        )
    }

    /// `start`'s question: must download `id` wait for the network? Then it waits and true is
    /// returned; a cap it would pass asks first, and so does a wait for one the person started
    /// (`show`): Download anyway or Wait.
    pub(super) fn network_holds(&mut self, id: u64, show: bool) -> bool {
        // Not one started early behind Download File Info: its answer decides.
        if !self.items.iter().any(|i| i.id == id && i.listed()) {
            return false;
        }
        let Some(reason) = self.reason_now(id) else {
            return false;
        };
        if (show || matches!(reason, Reason::WouldPass(_)))
            && !self.net.asks.contains(&id)
            && self.net.ask.as_ref().is_none_or(|a| a.id != id)
        {
            self.net.asks.push_back(id);
            self.net.ticked = None;
        }
        self.hold(id, reason);
        true
    }

    /// Download `id` waits for the network, for `reason`.
    fn hold(&mut self, id: u64, reason: Reason) {
        let told = self.net.holds.insert(id, reason) != Some(reason);
        let store = self.net.store();
        if !store.saved.waiting.contains(&id) {
            store.saved.waiting.push(id);
            store.changed(true);
        }
        if let Some(item) = self.item(id) {
            if item.live.is_none() {
                item.status = Status::Queued;
            }
            if told {
                item.note(net::reason_long(reason));
            }
        }
        self.dirty = true;
        // The list says why at the next frame, not a second later.
        if told {
            self.net.ticked = None;
        }
    }

    /// Download `id` may go: started, or left to its running queue to start in its turn.
    fn release(&mut self, id: u64) {
        self.net.holds.remove(&id);
        self.net.ticked = None;
        let store = self.net.store();
        store.saved.waiting.retain(|x| *x != id);
        store.changed(true);
        let queued = self
            .queues
            .iter()
            .any(|q| q.running && q.items.contains(&id));
        let Some(item) = self.item(id) else { return };
        if item.status == Status::Complete || item.live.is_some() {
            return;
        }
        // i18n: event log entry: a download that waited for the network (metered, cheap hours, a cap) may go on now
        item.note(crate::i18n::t("The network allows it now: going on"));
        if queued {
            item.status = Status::Queued;
        } else {
            self.start(id, false);
        }
        self.dirty = true;
    }

    /// Once a second: the waiting downloads weighed again (released when they may), and the
    /// running ones that must now wait stopped (a metered connection, cheap hours over, a cap).
    fn weigh_holds(&mut self) {
        // Waiting before DDM last closed: weighed below with the others (one that may go now
        // starts; one gone from the list is forgotten). The reason here is only a placeholder.
        let saved: Vec<u64> = self.net.store().saved.waiting.clone();
        for id in saved {
            self.net.holds.entry(id).or_insert(Reason::Metered);
        }
        let held: Vec<(u64, Reason)> = self.net.holds.iter().map(|(a, b)| (*a, *b)).collect();
        for (id, was) in held {
            let gone = self
                .items
                .iter()
                .find(|i| i.id == id)
                .is_none_or(|i| i.status == Status::Complete);
            // Stopped by hand meanwhile: it stays stopped, waiting for nothing.
            if gone || self.stopped_by_hand.contains(&id) {
                self.net.holds.remove(&id);
                let store = self.net.store();
                store.saved.waiting.retain(|x| *x != id);
                store.changed(true);
                continue;
            }
            match self.reason_now(id) {
                Some(now) => {
                    if now != was {
                        self.hold(id, now);
                    } else if let Some(item) = self.item(id)
                        && item.live.is_none()
                        && item.status != Status::Queued
                    {
                        item.status = Status::Queued;
                    }
                }
                None => self.release(id),
            }
        }
        self.stop_running_that_must_wait();
        // The next question in turn.
        if self.net.ask.is_none()
            && let Some(id) = self.net.asks.pop_front()
        {
            self.net.ask = self.wait_question(id);
        }
    }

    /// The running downloads that must wait now (a metered connection and a size now known,
    /// cheap hours over, a cap reached): stopped, to go on by themselves when they may.
    fn stop_running_that_must_wait(&mut self) {
        let running: Vec<u64> = self
            .items
            .iter()
            .filter(|i| i.live.is_some() && i.listed() && !self.net.holds.contains_key(&i.id))
            .map(|i| i.id)
            .collect();
        let mut reached = None;
        for id in running {
            if let Some(reason) = self.reason_now(id) {
                if let Reason::Cap(cap) = reason {
                    reached = Some(cap);
                }
                self.stop(id);
                self.hold(id, reason);
            }
        }
        if let Some(cap) = reached {
            self.tell_cap(cap);
        }
    }

    /// A cap was reached: said once a cycle (the plan's "warn" setting).
    fn tell_cap(&mut self, cap: net::Cap) {
        let plan = self.settings.network.plan.clone();
        let today = crate::clock::now().date_naive();
        let cycle = match cap {
            net::Cap::Month => net::cycle_start(today, plan.month_day),
            net::Cap::Day => today,
        };
        if !plan.warn || self.headless || self.net.told == Some((cap, cycle)) {
            return;
        }
        self.net.told = Some((cap, cycle));
        let (limit, when) = match cap {
            net::Cap::Month => (
                plan.month_limit().unwrap_or(0),
                crate::regional::short_date(net::next_cycle(today, plan.month_day)),
            ),
            net::Cap::Day => (plan.day_limit().unwrap_or(0), String::new()),
        };
        self.net.notice = Some(net::CapNotice::new(cap, limit, &when));
    }

    /// The question for download `id`, which waits: its size would take a cap past its limit,
    /// or the person started it and it must wait (Download anyway or Wait).
    fn wait_question(&mut self, id: u64) -> Option<net::CapAsk> {
        if self.headless {
            return None;
        }
        let reason = self.net.holds.get(&id).copied()?;
        let Reason::WouldPass(cap) = reason else {
            let item = self.items.iter().find(|i| i.id == id)?;
            let left = item.size.map(|s| s.saturating_sub(item.downloaded));
            return Some(net::CapAsk::waiting(id, &item.file_name, left, reason));
        };
        let room = self.plan_room();
        let item = self.items.iter().find(|i| i.id == id)?;
        let left = item.size?.saturating_sub(item.downloaded);
        let (used, limit) = match cap {
            net::Cap::Month => (room.month_used, room.month_limit?),
            net::Cap::Day => (room.day_used, room.day_limit?),
        };
        Some(net::CapAsk::new(
            id,
            &item.file_name,
            left,
            cap,
            used + left,
            limit,
        ))
    }

    /// Downloads stopped to start again with their new connections, once they have stopped.
    fn restart_tick(&mut self) {
        let ready: Vec<u64> = self
            .net
            .restart
            .iter()
            .copied()
            .filter(|id| self.items.iter().any(|i| i.id == *id && i.live.is_none()))
            .collect();
        self.net.restart.retain(|id| !ready.contains(id));
        for id in ready {
            self.start(id, false);
        }
    }

    /// Download anyway: download `id` never waits for the network again.
    pub(super) fn download_anyway(&mut self, id: u64) {
        let store = self.net.store();
        if !store.saved.anyway.contains(&id) {
            store.saved.anyway.push(id);
        }
        store.changed(true);
        self.release(id);
        if self.item(id).is_some_and(|i| i.live.is_none()) {
            self.start(id, true);
        }
    }

    // ---- usage, the line, the probe, the limit ---------------------------------------

    /// The bytes this pass's reads found, counted by day and site (the data plan's usage).
    pub(super) fn network_usage(&mut self, reads: &[crate::stats::Read]) {
        if !reads.iter().any(|r| r.bytes > 0) {
            return;
        }
        let metered = self.net.cost().metered();
        let today = crate::clock::now().date_naive();
        let store = self.net.store();
        for r in reads.iter().filter(|r| r.bytes > 0) {
            store.saved.add(today, &r.site, r.bytes, metered);
        }
        store.changed(false);
    }

    /// All downloads' total speed now (`apply_global_limit`): the line's best is what it kept
    /// up for five seconds.
    pub(super) fn network_line(&mut self, total: f64) {
        let now = Instant::now();
        let totals = &mut self.net.totals;
        totals.push_back((now, total));
        while totals
            .front()
            .is_some_and(|(t, _)| now.duration_since(*t) > Duration::from_secs(5))
        {
            totals.pop_front();
        }
        let span = totals
            .front()
            .map_or(Duration::ZERO, |(t, _)| now.duration_since(*t));
        if span < Duration::from_millis(4500) {
            return;
        }
        let kept = totals.iter().map(|(_, s)| *s).fold(f64::MAX, f64::min);
        if kept < 64.0 * 1024.0 {
            return;
        }
        let today = crate::clock::now().date_naive();
        let store = self.net.store();
        let before = store.saved.line_best(today).unwrap_or(0);
        if kept as u64 > before {
            store.saved.line_seen(today, kept as u64);
            store.changed(false);
        }
    }

    /// "Leave room for other apps"' limit for DDM's total speed now (None: none), from the
    /// line's delay and what DDM moves (`throughput`, bytes/s).
    pub(super) fn backoff_limit(&mut self, throughput: f64) -> Option<u64> {
        let running = self.items.iter().any(|i| i.live.is_some());
        if !self.settings.network.leave_room || !running {
            self.net.controller.reset();
            self.net.limit = None;
            return None;
        }
        let now = Instant::now();
        let queue = std::mem::take(&mut self.net.fresh)
            .then(|| self.net.delays.queue(now))
            .flatten();
        #[cfg(windows)]
        let away = crate::win32::idle_seconds() >= 300;
        #[cfg(not(windows))]
        let away = false;
        let today = crate::clock::now().date_naive();
        let line_best = self.net.store().saved.line_best(today).map(|b| b as f64);
        let limit = self.net.controller.update(net::Input {
            now,
            queue,
            throughput,
            target: if away {
                net::TARGET_AWAY
            } else {
                net::TARGET_ACTIVE
            },
            line_best,
        });
        if limit.is_some() != self.net.limit.is_some() {
            match limit {
                Some(l) => tracing::info!(
                    "leave room: the line's delay rose ({:?}); DDM holds to {} KB/s",
                    self.net.delays.queue(now),
                    l / 1024
                ),
                None => tracing::info!("leave room: the line is free; no limit"),
            }
        }
        self.net.limit = limit;
        limit
    }

    /// Where the probe asks: the server of the fastest file download (its own measure of the
    /// round trip as a hint), then the gateways and DNS servers; nowhere while nothing runs or
    /// "Leave room for other apps" is off.
    fn aim_probe(&mut self) {
        let running = self.items.iter().any(|i| i.live.is_some());
        if !self.settings.network.leave_room || !running {
            self.net.prober.want(Vec::new(), &self.route, &self.rt);
            return;
        }
        let mut targets: Vec<std::net::SocketAddr> = Vec::new();
        let mut hints = Vec::new();
        let mut files: Vec<&Item> = self
            .items
            .iter()
            .filter(|i| matches!(i.live.as_ref().map(|l| &l.dl), Some(model::Job::File(_))))
            .collect();
        files.sort_by(|a, b| b.rate().total_cmp(&a.rate()));
        for i in files {
            let Some(server) = i.snap.as_ref().and_then(|s| s.server.clone()) else {
                continue;
            };
            let (Some(ip), false) = (server.ip, server.proxied) else {
                continue;
            };
            if ip.is_loopback() && !cfg!(test) {
                continue;
            }
            let Some(port) = i.url.port_or_known_default() else {
                continue;
            };
            let addr = std::net::SocketAddr::new(ip, port);
            if !targets.contains(&addr) {
                targets.push(addr);
                if let Some(rtt) = server.rtt {
                    hints.push((addr, rtt));
                }
            }
            if targets.len() >= 2 {
                break;
            }
        }
        for (addr, rtt) in hints {
            self.net.delays.hint(addr, rtt);
        }
        let stale = self
            .net
            .fallback
            .as_ref()
            .is_none_or(|(t, _)| t.elapsed() > Duration::from_secs(60));
        if stale {
            #[cfg(windows)]
            let found = crate::win32::probe_targets();
            #[cfg(unix)]
            let found = crate::unix::probe_targets();
            self.net.fallback = Some((Instant::now(), found));
        }
        if let Some((_, ips)) = &self.net.fallback {
            for ip in ips {
                for port in [53, 80, 443] {
                    targets.push(std::net::SocketAddr::new(*ip, port));
                }
            }
        }
        self.net.delays.prune(&targets);
        self.net.prober.want(targets, &self.route, &self.rt);
    }

    /// What the windows and the list read of the network now.
    fn publish_network(&mut self) {
        let plan = self.settings.network.plan.clone();
        let today = crate::clock::now().date_naive();
        let room = plan.on.then(|| self.plan_room());
        let start = net::cycle_start(today, plan.month_day);
        let cost = self.net.cost();
        let now = Instant::now();
        let queue = self.net.delays.queue(now);
        let yielding = self.net.controller.yielding();
        let holds = self.net.holds.clone();
        let saved = &self.net.store().saved;
        net::publish(net::Status {
            cost,
            held: holds,
            yielding,
            queue,
            room,
            sites: saved.sites(start, today, 5),
            days: saved
                .last_days(today, 30)
                .into_iter()
                .map(|d| d.1)
                .collect(),
            today: saved.between(today, today, false),
            cycle: saved.between(start, today, false),
        });
    }
}
