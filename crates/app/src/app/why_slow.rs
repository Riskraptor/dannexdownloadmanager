//! "Why is it slow?" in the main window (`crate::network`): its window opened from the
//! right-click menu or a progress window, the facts it is given, its quick sample, its fixes;
//! its other half for a download that doesn't connect ("Why doesn't it connect?");
//! and the network's other menu items and commands.

use super::*;
use crate::network as net;

/// What "Why is it slow?" is given each frame: the facts, the download's bytes so far, and its
/// connections' disk wait with how many receive.
type WhyNow = (net::Facts, u64, Option<(Duration, usize)>);

/// Options' Connection and Proxy / Socks pages (as `/show options:connection` opens them).
const CONNECTION_PAGE: usize = 4;
const PROXY_PAGE: usize = 5;

/// Those of `items` that come from `one`'s site. A torrent has none.
fn of_one_site<'a>(one: &Item, items: impl Iterator<Item = &'a Item>) -> Vec<u64> {
    let site = crate::stats::site_of(one);
    if site == crate::stats::NO_SITE {
        return Vec::new();
    }
    let its = items.filter(|i| crate::stats::site_of(i) == site);
    its.map(|i| i.id).collect()
}

impl App {
    // ---- menus and commands ---------------------------------------------------------------

    /// The right-click menu's network items for the downloads `chosen`.
    pub(super) fn network_menu(&self, chosen: &[&Item]) -> Vec<MenuEntry<Cmd>> {
        use MenuEntry::Item as I;
        let one = (chosen.len() == 1).then(|| chosen[0]);
        let waiting = chosen.iter().any(|i| self.net.holds.contains_key(&i.id));
        let unconnected = one.is_some_and(Item::unconnected);
        let mut out = vec![I(
            if unconnected {
                // i18n: right-click menu of a download: opens the window that says what keeps it from its server
                "Why doesn't it connect?"
            } else {
                // i18n: right-click menu of a download: opens the window that says what holds it back
                "Why is it slow?"
            },
            Cmd::Net(NetCmd::WhySlow),
            unconnected
                || one.is_some_and(|i| i.live.is_some() || self.net.holds.contains_key(&i.id)),
            false,
        )];
        if waiting {
            out.push(I("Download anyway", Cmd::Net(NetCmd::Anyway), true, false));
        }
        if one.is_some_and(|i| self.to_pause_with(i).len() > 1) {
            // i18n: right-click menu of a download: pauses it and every other download from the same web site (running ones, and ones waiting to start)
            out.push(I(
                "Pause all from this site",
                Cmd::Net(NetCmd::PauseSite),
                true,
                false,
            ));
        }
        let plan = &self.settings.network.plan;
        if plan.on && plan.cheap_on {
            let chosen_cheap = self
                .net
                .store
                .as_ref()
                .is_some_and(|s| chosen.iter().all(|i| s.saved.cheap.contains(&i.id)));
            // i18n: right-click menu of a download, a check item: it waits for the data plan's cheap hours (Scheduler → Data plan)
            out.push(I(
                "Wait for cheap hours",
                Cmd::Net(NetCmd::Cheap),
                chosen.iter().any(|i| i.status != Status::Complete),
                chosen_cheap && !chosen.is_empty(),
            ));
        }
        out
    }

    /// A network command on the downloads selected (`target`: the one right-clicked).
    pub(super) fn network_command(&mut self, c: NetCmd, target: Option<u64>) {
        let ids: Vec<u64> = self.targets(target);
        match c {
            NetCmd::WhySlow => {
                if let Some(id) = target.or(ids.first().copied()) {
                    self.open_why(id);
                }
            }
            NetCmd::Anyway => {
                for id in ids {
                    if self.net.holds.contains_key(&id) {
                        self.download_anyway(id);
                    }
                }
            }
            NetCmd::Cheap => {
                let store = self.net.store();
                let cheap = &mut store.saved.cheap;
                let chosen: std::collections::HashSet<u64> = ids.iter().copied().collect();
                let all = cheap.iter().filter(|x| chosen.contains(*x)).count() >= chosen.len();
                cheap.retain(|x| !chosen.contains(x));
                if !all {
                    cheap.extend(ids);
                }
                store.changed(true);
                // Weighed at once: a running one outside cheap hours stops now.
                self.net.ticked = None;
            }
            NetCmd::PauseSite => {
                let one = target.or(ids.first().copied());
                let one = one.and_then(|id| self.items.iter().find(|i| i.id == id));
                for id in one.map_or(Vec::new(), |i| self.to_pause_with(i)) {
                    self.stop_by_hand(id);
                    // One whose turn hadn't come stays where it is too.
                    if let Some(item) = self.item(id)
                        && item.live.is_none()
                        && item.status == Status::Queued
                    {
                        item.status = Status::Stopped;
                        self.dirty = true;
                    }
                }
            }
            NetCmd::LeaveRoom => {
                self.settings.network.leave_room = !self.settings.network.leave_room;
                self.dirty = true;
            }
        }
    }

    /// The downloads to pause with `one`: its site's that run, or start by themselves (after a
    /// failure, in a running queue, once the network allows).
    fn to_pause_with(&self, one: &Item) -> Vec<u64> {
        let queues = self.queues.iter().filter(|q| q.running);
        let turns: std::collections::HashSet<u64> =
            queues.flat_map(|q| q.items.iter().copied()).collect();
        let goes = |i: &Item| {
            i.can_stop()
                || (i.status != Status::Complete
                    && !self.stopped_by_hand.contains(&i.id)
                    && (turns.contains(&i.id) || self.net.holds.contains_key(&i.id)))
        };
        of_one_site(one, self.items.iter().filter(|i| i.listed() && goes(i)))
    }

    // ---- "Why is it slow?" ------------------------------------------------------------------

    /// Open "Why is it slow?" for download `id`, its quick sample started when one can be; "Why
    /// doesn't it connect?" for one that doesn't, its look started.
    pub(super) fn open_why(&mut self, id: u64) {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        let name = item.file_name.clone();
        let before = item.rate();
        self.net.why = Some(if item.unconnected() && !self.net.holds.contains_key(&id) {
            net::WhyWindow::unconnected(id, name, self.start_why_look(item))
        } else {
            let sample = self.start_why_sample(id);
            net::WhyWindow::new(id, name, before, sample)
        });
        dialogs::raise(&self.ui_ctx, dialogs::dialog_viewport("why-slow"));
    }

    /// The look for what keeps `item` from its server, asked as the download asks.
    fn start_why_look(&self, item: &Item) -> net::connect::look::Running {
        let snap = item.snap.as_ref();
        let retrying = snap.and_then(|s| {
            s.connections.iter().find_map(|c| match &c.status {
                mdm_engine::download::ConnStatus::Retrying(e)
                | mdm_engine::download::ConnStatus::Failed(e) => Some(e),
                _ => None,
            })
        });
        let failure = snap.and_then(|s| s.failure.as_ref()).or(retrying);
        let url = net::connect::failed_at(&item.url, failure);
        let (login, direct) = (item.login.as_ref(), item.direct);
        let parts = self.request_parts(&item.url, login, &item.context, direct);
        net::connect::look::start(&self.rt, url, parts.opts)
    }

    /// The quick sample for a file download whose server sends parts, from a part no
    /// connection has reached.
    fn start_why_sample(&mut self, id: u64) -> Option<net::SampleRunning> {
        let item = self.items.iter().find(|i| i.id == id)?;
        if !matches!(item.live.as_ref()?.dl, model::Job::File(_)) || item.resumable == Some(false) {
            return None;
        }
        let segments: Vec<(u64, u64, u64)> = item
            .snap
            .as_ref()?
            .segments
            .iter()
            .map(|s| (s.start, s.cursor, s.end))
            .collect();
        let offset = net::sample_offset(&segments)?;
        let (url, login, context, direct) = (
            item.url.clone(),
            item.login.clone(),
            item.context.clone(),
            item.direct,
        );
        let parts = self.request_parts(&url, login.as_ref(), &context, direct);
        let cap = if self.net.cost().metered() {
            2 << 20
        } else {
            16 << 20
        };
        Some(net::start_sample(
            &self.rt,
            url,
            parts.headers,
            parts.opts,
            offset,
            cap,
        ))
    }

    /// What "Why is it slow?" knows of download `id` now: the facts, its bytes so far, and its
    /// connections' disk wait with how many receive.
    pub(super) fn why_facts(&self, id: u64) -> Option<WhyNow> {
        let item = self.items.iter().find(|i| i.id == id)?;
        let job = item.live.as_ref().map(|l| &l.dl);
        let snap = item.snap.as_ref();
        let conns: Vec<net::Conn> = snap.map_or(Vec::new(), |s| {
            s.connections
                .iter()
                .map(|c| net::Conn {
                    speed: c.speed,
                    receiving: matches!(c.status, mdm_engine::download::ConnStatus::Receiving),
                })
                .collect()
        });
        let retries = snap.map_or(0, |s| {
            s.connections
                .iter()
                .filter(|c| {
                    matches!(
                        c.status,
                        mdm_engine::download::ConnStatus::Retrying(_)
                            | mdm_engine::download::ConnStatus::Failed(_)
                    )
                })
                .count()
        });
        let retired = snap.and_then(|s| {
            s.connections.iter().find_map(|c| match &c.status {
                mdm_engine::download::ConnStatus::Retired { cap, .. } => Some(*cap),
                _ => None,
            })
        });
        let host = item.url.host_str().unwrap_or("");
        let torrent = match (job, &item.torrent) {
            (Some(model::Job::Torrent(_)), Some(spec)) => self
                .torrent_host
                .get()
                .and_then(|t| t.seen(&spec.hash))
                .map(|s| net::Swarm {
                    live: s.peers_live,
                    seen: s.peers_seen,
                }),
            _ => None,
        };
        let (own_limit, disk) = match job {
            Some(model::Job::File(dl)) => (
                dl.speed_limit(),
                Some((dl.disk_wait(), conns.iter().filter(|c| c.receiving).count())),
            ),
            _ => (None, None),
        };
        let today = crate::clock::now().date_naive();
        let s = &self.settings;
        let facts = net::Facts {
            running: item.live.is_some(),
            held: self.net.holds.get(&id).copied(),
            engine: matches!(job, Some(model::Job::File(_))),
            torrent,
            rate: item.rate(),
            total: self.items.iter().map(Item::rate).sum(),
            conns,
            max_conns: item
                .connections
                .unwrap_or_else(|| s.connections_for(&item.url))
                .min(s.connection_limit()),
            ceiling: s.connection_limit(),
            server_cap: retired.or_else(|| self.host_limits.cap(host)),
            resumable: item.resumable,
            retries,
            own_limit,
            all_limit: s.global_limit_on.then(|| s.global_limit_kb.max(1) * 1024),
            yielding: self.net.controller.yielding(),
            line_best: self
                .net
                .store
                .as_ref()
                .and_then(|st| st.saved.line_best(today)),
            disk_share: None,
            sample: None,
            running_for: self
                .net
                .running_since
                .get(&id)
                .map_or(Duration::ZERO, |t| t.elapsed()),
            // What its connections met: the name's look-up, a proxy between (the engine's).
            dns: snap.and_then(|s| s.server.as_ref()).and_then(|s| s.dns),
            proxied: snap
                .and_then(|s| s.server.as_ref())
                .is_some_and(|s| s.proxied),
            wifi: net::wifi_now(),
        };
        Some((facts, item.downloaded, disk))
    }

    /// The network's windows: "Why is it slow?", a cap's question and its note.
    pub(super) fn network_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(mut why) = self.net.why.take() {
            if let Some((facts, bytes, disk)) = self.why_facts(why.id) {
                why.observe(facts, bytes, disk);
            }
            match why.show(ctx) {
                net::WhyAction::None => self.net.why = Some(why),
                net::WhyAction::Close => {}
                net::WhyAction::Again => self.open_why(why.id),
                net::WhyAction::Fix(net::Fix::Certificate) => self.ask_certificate(&why),
                net::WhyAction::Fix(fix) => {
                    let id = why.id;
                    self.apply_fix(id, fix, ctx);
                    // Asked again after the fix, to show what it changed.
                    if matches!(
                        fix,
                        net::Fix::DownloadAnyway
                            | net::Fix::LimiterOff
                            | net::Fix::TakeAllSpeed
                            | net::Fix::Connections(_)
                    ) {
                        self.open_why(id);
                    }
                }
            }
        }
        if let Some(ask) = &mut self.net.certificate {
            match ask.show(ctx) {
                Outcome::Open => {}
                Outcome::Done(true) => {
                    let (id, print) = (ask.id, ask.fingerprint());
                    self.settings.site_mut(&ask.host).certificate = print;
                    self.net.certificate = None;
                    self.dirty = true;
                    self.run(Cmd::Resume, Some(id), ctx);
                }
                Outcome::Done(false) | Outcome::Closed => self.net.certificate = None,
            }
        }
        if let Some(ask) = &mut self.net.ask {
            match ask.show(ctx) {
                Outcome::Open => {}
                Outcome::Done(true) => {
                    let id = ask.id;
                    self.net.ask = None;
                    self.download_anyway(id);
                }
                Outcome::Done(false) | Outcome::Closed => self.net.ask = None,
            }
        }
        if let Some(n) = &mut self.net.notice
            && !matches!(n.show(ctx), Outcome::Open)
        {
            self.net.notice = None;
        }
    }

    /// Show the certificate that keeps `why`'s download from its server, to allow it or not.
    fn ask_certificate(&mut self, why: &net::WhyWindow) {
        self.net.certificate = why.certificate().map(|mut ask| {
            let its = self.settings.sites.iter();
            let mut its = its.filter(|s| s.site.trim().eq_ignore_ascii_case(&ask.host));
            ask.changed = its.any(|s| !s.certificate.is_empty());
            ask
        });
    }

    /// "Why is it slow?"'s fix for download `id`.
    fn apply_fix(&mut self, id: u64, fix: net::Fix, ctx: &egui::Context) {
        match fix {
            net::Fix::DownloadAnyway => self.download_anyway(id),
            net::Fix::LimiterOff => {
                let own = self.item(id).is_some_and(|i| i.own_limit.is_some());
                if own {
                    if let Some(i) = self.item(id) {
                        i.own_limit = None;
                    }
                    self.helper_own.remove(&id);
                } else {
                    self.settings.speed_limit_on = false;
                }
                self.apply_speed_limit();
                self.dirty = true;
            }
            net::Fix::AllLimitSettings => self.run(Cmd::LimiterSettings, None, ctx),
            net::Fix::TakeAllSpeed => {
                self.settings.network.leave_room = false;
                self.dirty = true;
            }
            net::Fix::Connections(n) => {
                let Some(host) = self
                    .items
                    .iter()
                    .find(|i| i.id == id)
                    .and_then(|i| i.url.host_str().map(str::to_ascii_lowercase))
                else {
                    return;
                };
                self.settings.site_mut(&host).connections = n;
                // The download opens them at once, beside those it has.
                self.set_connections(id, n);
            }
            net::Fix::AddTrackers => self.run(Cmd::TorrentTrackers, Some(id), ctx),
            // Options at its page, with the window that holds the setting.
            net::Fix::DnsSettings => self.options_at(CONNECTION_PAGE, "dns", ctx),
            net::Fix::ProxySettings => self.options_at(PROXY_PAGE, "", ctx),
            net::Fix::ConnectionSettings => self.options_at(CONNECTION_PAGE, "", ctx),
            // Asked in a window of its own (`ask_certificate`).
            net::Fix::Certificate => {}
            net::Fix::SignIn => crate::launch::open(net::connect::look::sign_in_page()),
            net::Fix::System(page) => crate::launch::open_system_page(page),
            net::Fix::TryAgain => self.run(Cmd::Resume, Some(id), ctx),
        }
    }

    /// Options open at `page`, with its window `window` over it ("" none): a fix's settings.
    fn options_at(&mut self, page: usize, window: &str, ctx: &egui::Context) {
        self.run(Cmd::Options, None, ctx);
        self.options = self
            .options
            .take()
            .map(|o| o.on_page(page).with_window(window));
        self.raise_options = true;
    }

    /// `/show` for the network's windows: `why-slow` (the last download's), `why-slow:<case>`
    /// with a sample of measured findings (screenshots), `cert-ask`, `cap-ask`, `wait-ask`,
    /// `cap-notice`.
    pub(super) fn show_network(&mut self, window: &str, tab: &str) {
        match window {
            "why-slow" => {
                let Some((id, name)) = self.items.last().map(|i| (i.id, i.file_name.clone()))
                else {
                    return;
                };
                if tab.is_empty() {
                    self.open_why(id);
                } else if let Some(seen) = sample_seen(tab) {
                    self.net.why = Some(net::WhyWindow::with_seen(id, name, seen));
                } else {
                    let w = net::WhyWindow::new(id, name, 0.0, None);
                    self.net.why = Some(w.with_findings(sample_facts(tab)));
                }
            }
            "cert-ask" => {
                if let (Some(i), Some(seen)) = (self.items.last(), sample_seen("certificate")) {
                    let name = i.file_name.clone();
                    let mut why = net::WhyWindow::with_seen(i.id, name, seen);
                    why.looked();
                    self.ask_certificate(&why);
                    if let Some(ask) = &mut self.net.certificate {
                        ask.changed = tab == "changed";
                    }
                }
            }
            "cap-ask" => {
                if let Some(i) = self.items.last() {
                    self.net.ask = Some(net::CapAsk::new(
                        i.id,
                        &i.file_name,
                        i.size.unwrap_or(1_500 << 20),
                        net::Cap::Month,
                        (20 << 30) + (900 << 20),
                        20 << 30,
                    ));
                }
            }
            "wait-ask" => {
                if let Some(i) = self.items.last() {
                    self.net.ask = Some(net::CapAsk::waiting(
                        i.id,
                        &i.file_name,
                        i.size,
                        net::Reason::Metered,
                    ));
                }
            }
            "cap-notice" => {
                let when = crate::regional::short_date(net::next_cycle(
                    crate::clock::now().date_naive(),
                    1,
                ));
                self.net.notice = Some(net::CapNotice::new(net::Cap::Month, 20 << 30, &when));
            }
            _ => {}
        }
    }
}

/// What was seen of downloads that don't connect, for `/show why-slow:<case>`.
fn sample_seen(case: &str) -> Option<net::connect::Seen> {
    use net::connect::{Page, Reach, Seen};
    let seen = Seen {
        host: "files.example.com".into(),
        ..Seen::default()
    };
    let silent = Some(Reach::Silent);
    let certificate = |by: &str| {
        Some(mdm_engine::tls::shown::Shown {
            issuer: by.into(),
            owner: "files.example.com".into(),
            until: Some(std::time::UNIX_EPOCH + Duration::from_secs(1_830_297_599)),
            fingerprint: std::array::from_fn(|i| (i as u8).wrapping_mul(37).wrapping_add(11)),
        })
    };
    Some(match case {
        "sign-in" => Seen {
            page: Page::SignIn,
            server: silent,
            ..seen
        },
        "firewall" => Seen {
            page: Page::Closed(Reach::Forbidden),
            server: Some(Reach::Forbidden),
            rule: true,
            ..seen
        },
        "proxy" => Seen {
            page: Page::Closed(Reach::Silent),
            proxy: Some(("10.0.0.1:3128".into(), Reach::Silent)),
            server: silent,
            ..seen
        },
        "server" => Seen {
            server: silent,
            vpn: Some("Home VPN".into()),
            ..seen
        },
        "opened" => Seen {
            fault: Some(mdm_engine::CertFault::UnknownIssuer),
            certificate: certificate("Example Antivirus Web Shield Root"),
            same_issuer: true,
            ..seen
        },
        "certificate" => Seen {
            fault: Some(mdm_engine::CertFault::UnknownIssuer),
            certificate: certificate("files.example.com"),
            ..seen
        },
        _ => return None,
    })
}

/// Measured situations for `/show why-slow:<case>` (the screenshots): the facts as the lab
/// measured them.
fn sample_facts(case: &str) -> net::Facts {
    const KB: u64 = 1024;
    let conns = |speeds: &[u64]| {
        speeds
            .iter()
            .map(|s| net::Conn {
                speed: *s * KB,
                receiving: true,
            })
            .collect::<Vec<_>>()
    };
    let base = net::Facts {
        running: true,
        engine: true,
        max_conns: 8,
        ceiling: 32,
        resumable: Some(true),
        running_for: Duration::from_secs(30),
        line_best: Some(11_800 * KB),
        ..net::Facts::default()
    };
    match case {
        "line" => net::Facts {
            rate: 11_500.0 * KB as f64,
            total: 11_600.0 * KB as f64,
            conns: conns(&[1500, 1400, 1450, 1500, 1350, 1450, 1400, 1450]),
            sample: Some(net::Sample::Took {
                extra: 1300 * KB,
                before: 11_500 * KB,
                during: 10_300 * KB,
            }),
            ..base
        },
        "apps" => net::Facts {
            rate: 2_400.0 * KB as f64,
            total: 2_400.0 * KB as f64,
            conns: conns(&[300, 310, 290, 305, 300, 295, 300, 300]),
            yielding: Some(net::Yielding {
                limit: 2_500 * KB,
                queue: Duration::from_millis(92),
            }),
            ..base
        },
        // The lab server's rate=200K, two connections.
        _ => net::Facts {
            rate: 400.0 * KB as f64,
            total: 400.0 * KB as f64,
            max_conns: 2,
            conns: conns(&[201, 198]),
            sample: Some(net::Sample::Took {
                extra: 196 * KB,
                before: 400 * KB,
                during: 397 * KB,
            }),
            ..base
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sites_downloads_are_paused_together() {
        let item = |id: u64, url: &str| {
            let url = url.parse().unwrap();
            Item::new(id, url, format!("{id}.zip").into(), Category::Compressed)
        };
        let all = [
            item(1, "https://www.files.test/a.zip"),
            item(2, "https://files.test/b.zip"),
            item(3, "https://other.test/files.test/c.zip"),
            item(
                4,
                "magnet:?xt=urn:btih:0000000000000000000000000000000000000000",
            ),
            item(
                5,
                "magnet:?xt=urn:btih:1111111111111111111111111111111111111111",
            ),
        ];
        assert_eq!(of_one_site(&all[0], all.iter()), [1, 2]);
        assert_eq!(of_one_site(&all[2], all.iter()), [3]);
        assert!(of_one_site(&all[3], all.iter()).is_empty(), "no site");
    }
}
