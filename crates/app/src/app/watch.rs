//! What DDM keeps an eye on beside the downloads: the network adapter and the route connections
//! take, debrid accounts, downloads to resume after a network failure, an assistive technology, the
//! clipboard and new versions.

use super::*;

impl App {
    /// At the start of every tick, before the commands waiting are handled, and as Options are
    /// applied: how DDM's connections leave this computer, shared with everything that opens one.
    /// The adapter first (what ran on another route stops), then the proxy (its configuration
    /// script asked for again when due, `pacfetch`), the DNS, and the torrent session's settings.
    pub(super) fn share_network(&mut self, ctx: &egui::Context) {
        self.network_adapter_tick(ctx);
        // A configuration script that couldn't be had at start (no network yet) is asked for
        // again, and one that arrived read again now and then (pacfetch.rs).
        if self.settings.proxy_mode == 2 {
            crate::pacfetch::tick(&self.settings.proxy_script, &self.rt);
        }
        // The system's own script too (proxy programs set one).
        if self.settings.uses_system_proxy() {
            crate::pacfetch::tick_system(&self.rt);
        }
        crate::settings::share_net(&self.settings, self.route.clone());
        self.torrent_host
            .set_config(crate::torrents::wanted_config(&self.settings));
    }

    /// Each frame (#44): the debrid accounts set up again when they, or DDM's network settings
    /// (the API calls take the same proxy, DNS and adapter), changed; then the services' host
    /// lists read, off the window's thread. No account: no request at all.
    pub(super) fn debrid_tick(&mut self) {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for a in self.settings.debrid_accounts.iter().filter(|a| a.enabled) {
            (a.id, a.service, &a.secret).hash(&mut h);
        }
        format!("{:?}", crate::settings::own_net().proxy).hash(&mut h);
        self.settings.dns().hash(&mut h);
        self.route.hash(&mut h);
        let from = h.finish();
        if from != self.debrid_from {
            self.debrid_from = from;
            let accounts: Vec<mdm_debrid::Account> = self
                .settings
                .debrid_accounts
                .iter()
                .filter(|a| a.enabled)
                .filter_map(crate::settings::DebridAccount::account)
                .collect();
            let Ok(http) = crate::debrid::http() else {
                return;
            };
            self.debrid.set_accounts(accounts, http);
            // Their lists asked for now (a set-up that changed asks at once).
            self.debrid_hosts_asked = None;
        }
        // The services' host lists: asked for once the accounts are set up, and again while one
        // didn't come (DDM started before the network: without them no link went through an
        // account for the whole run).
        use std::sync::atomic::Ordering;
        let asking = self.debrid_asking.load(Ordering::Acquire);
        if !hosts_due(
            self.debrid.accounts() > 0,
            self.debrid.hosts_known(),
            asking,
            self.debrid_hosts_asked,
            Instant::now(),
        ) {
            return;
        }
        self.debrid_hosts_asked = Some(Instant::now());
        self.debrid_asking.store(true, Ordering::Release);
        let (debrid, busy) = (self.debrid.clone(), self.debrid_asking.clone());
        self.rt.spawn(async move {
            if let Err(e) = debrid.refresh_hosts().await {
                tracing::warn!("debrid host lists: {e:?}");
            }
            busy.store(false, Ordering::Release);
        });
    }

    /// Which account downloads go through (#44), for the windows that show and change it.
    pub fn debrid_route(&self) -> crate::debrid::Route {
        crate::debrid::Route::new(&self.debrid, &self.settings)
    }

    /// Each frame (#35): the route connections take, from the adapter watch. When it changes,
    /// everything running stops (its connections were held to the route before, or to none;
    /// sockets that are bound can't leak, this is so they don't wait for a timeout) and the
    /// torrent session with it; what was stopped so starts again once the route lets it.
    fn network_adapter_tick(&mut self, ctx: &egui::Context) {
        let route = self.netwatch.route(&self.settings.net_adapter, ctx);
        crate::settings::share_route(route.clone());
        if route != self.route {
            let before = std::mem::replace(&mut self.route, route.clone());
            self.route_changed(&before);
        }
        if matches!(self.route, mdm_engine::Route::Down { .. }) || self.adapter_paused.is_empty() {
            return;
        }
        // Started again once their jobs have ended.
        let ready: Vec<u64> = self
            .adapter_paused
            .iter()
            .copied()
            .filter(|id| model::row(&self.items, *id).is_some_and(|i| i.live.is_none()))
            .collect();
        self.adapter_paused
            .retain(|id| model::row(&self.items, *id).is_some() && !ready.contains(id));
        for id in ready {
            self.start(id, false);
        }
    }

    /// A download that failed on something that passes starts again by itself (beyond IDM, which
    /// leaves it failed; autoresume.rs): the network, a server that is down, a site's bot check.
    /// One a running queue holds is the queue's to retry, but for the bot check: its whole site
    /// rests (siterest.rs), the queue's downloads too.
    pub(super) fn schedule_auto_resume(&mut self, id: u64, now: Instant) {
        use crate::autoresume::Why;
        let queue = self
            .queues
            .iter()
            .find(|q| q.running && q.items.contains(&id));
        let limit = match queue {
            Some(q) => q.schedule.retries,
            None => self.settings.retry_failed,
        };
        let in_queue = queue.is_some();
        let by_hand = self.stopped_by_hand.contains(&id);
        let Some(item) = model::row_mut(&mut self.items, id) else {
            return;
        };
        item.retry = None;
        let why = match item.snap.as_ref().and_then(|s| s.failure.as_ref()) {
            Some(mdm_engine::Error::BotCheck) => {
                let site = crate::stats::site_of(item);
                self.site_rests.refused(&site, now).map(Why::Site)
            }
            _ if in_queue => None,
            Some(e) if e.server_down() => Some(Why::Server(e.asked_to_wait())),
            Some(e) if e.network_lost() => Some(Why::Network),
            _ => None,
        };
        let retry = why.filter(|_| !by_hand).and_then(|why| {
            let retry = self
                .auto_resume
                .failed(id, item.downloaded, why, limit, now)?;
            Some((why, retry))
        });
        let Some((why, retry)) = retry else {
            self.auto_resume.forget(id);
            return;
        };
        item.retry = self.auto_resume.waits(id);
        let secs = retry.wait.as_secs().to_string();
        let mins = (retry.wait.as_secs() / 60).to_string();
        let time = model::time(retry.wait.as_secs_f64());
        item.note(match why {
            Why::Network if retry.slowing => crate::i18n::fmt(
                // i18n: event log entry: the download has failed on the network for about an hour; it keeps trying by itself, every {minutes} minutes, and at once when the network is back
                crate::i18n::t(
                    "The network has been out for an hour; trying again every {minutes} minutes, and at once when it is back",
                ),
                &[("minutes", &mins)],
            ),
            Why::Network => crate::i18n::fmt(
                // i18n: event log entry: the download failed because the network did (no connection, one gone quiet); it starts again by itself after {seconds} seconds
                crate::i18n::t("The network failed; trying again in {seconds} s"),
                &[("seconds", &secs)],
            ),
            Why::Server(_) => crate::i18n::fmt(
                // i18n: event log entry: the download's server is down or too busy; it starts again by itself after {time}, e.g. "5 min 0 sec"
                crate::i18n::t("The server is down or too busy; trying again in {time}"),
                &[("time", &time)],
            ),
            Why::Site(_) => crate::i18n::fmt(
                // i18n: event log entry: the site refused the download because it takes DDM for a robot (a bot check); none of this site's downloads asks it again for {time}, e.g. "2 min 0 sec"
                crate::i18n::t(
                    "The site takes DDM for a robot; its downloads wait {time} and then try again",
                ),
                &[("time", &time)],
            ),
        });
        self.dirty = true;
    }

    /// Starts the downloads [`Self::schedule_auto_resume`] waits for, once their time comes and
    /// the network is there.
    pub(super) fn auto_resume_tick(&mut self, now: Instant, ctx: &egui::Context) {
        self.sites_let_through();
        if !self.auto_resume.is_waiting() {
            return;
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        if matches!(self.route, mdm_engine::Route::Down { .. }) {
            return;
        }
        for id in self.auto_resume.due(now) {
            let Some(at) = model::row_at(&self.items, id) else {
                self.auto_resume.forget(id);
                continue;
            };
            let item = &self.items[at];
            let waiting = item.status == Status::Error && item.live.is_none();
            if !waiting || self.stopped_by_hand.contains(&id) {
                self.items[at].retry = None;
                self.auto_resume.forget(id);
                continue;
            }
            // Another of its site goes first, or the site rests again meanwhile.
            if !self.site_rests.is_empty()
                && let Err(until) = self.site_rests.ask(&crate::stats::site_of(item), now)
            {
                self.auto_resume.put_off(id, until);
                self.items[at].retry = self.auto_resume.waits(id);
                continue;
            }
            self.items[at].retry = None;
            if self
                .queues
                .iter()
                .any(|q| q.running && q.items.contains(&id))
            {
                // Its queue starts it in its turn.
                self.items[at].status = Status::Queued;
            } else {
                self.start(id, false);
            }
        }
    }

    /// A site that had refused sends the download that went first after its rest: the others
    /// follow at once.
    fn sites_let_through(&mut self) {
        if self.site_rests.is_empty() {
            return;
        }
        for (site, id) in self.site_rests.first_ones() {
            let sends = model::row(&self.items, id).is_some_and(|i| {
                i.status == Status::Complete || (i.live.is_some() && i.rate() > 0.0)
            });
            if sends {
                self.site_rests.let_through(&site);
            }
        }
    }

    /// Whether download `item` waits in its running queue because its site refused DDM a moment
    /// ago.
    pub(super) fn site_holds(&self, item: &Item, now: Instant) -> bool {
        item.retry.is_some()
            || (!self.site_rests.is_empty()
                && self
                    .site_rests
                    .ask(&crate::stats::site_of(item), now)
                    .is_err())
    }

    pub(super) fn route_changed(&mut self, before: &mdm_engine::Route) {
        // The network is back (an adapter has an address again): the downloads it failed go on
        // now, not at the end of their wait.
        if matches!(before, mdm_engine::Route::Down { .. })
            && !matches!(self.route, mdm_engine::Route::Down { .. })
        {
            self.auto_resume.network_back(Instant::now());
        }
        let note = match &self.route {
            mdm_engine::Route::Down { label } => crate::i18n::fmt(
                // i18n: event log entry: the download stopped because the chosen network adapter (a VPN's, usually) went away; {adapter} its name
                crate::i18n::t("Stopped: {adapter} is not connected; it goes on when it is back"),
                &[("adapter", label)],
            ),
            // i18n: event log entry: the download stopped to start again through the network adapter as it is now (a VPN reconnected, another adapter chosen)
            _ => crate::i18n::t("Stopped: the network adapter changed; starting again").to_owned(),
        };
        let mut stopped = Vec::new();
        for i in &mut self.items {
            if let Some(l) = &i.live {
                l.dl.cancel();
                i.note(note.clone());
                stopped.push(i.id);
            }
        }
        for id in stopped {
            if !self.adapter_paused.contains(&id) {
                self.adapter_paused.push(id);
            }
        }
        // Answers kept open for downloads not started yet came over the route before: closed, the
        // download asks again. An open Download File Info looks its address up again too.
        self.kept_answers.clear();
        let ctx = self.ui_ctx.clone();
        for fi in &mut self.file_infos {
            fi.follow_adapter(&self.route, &ctx);
        }
        if !self.settings.net_adapter.trim().is_empty() {
            self.grab_adapter_changed();
        }
        self.search.network_changed();
        // The eD2k client would stay a minute more on the adapter before.
        self.ed2k_host.shutdown();
        // The torrent session's sockets were bound as things were.
        if !before.is_any() || !self.route.is_any() {
            self.torrent_host.stop_now(&self.rt);
            self.share_waits = true;
        }
        self.dirty = true;
    }

    /// DDM's windows come back with it (the owner: its panels stay with the app): as the main
    /// window gets the keyboard, its progress windows and dialogs on the screen are put back above
    /// it (`win32::raise_own_windows`). Linux and macOS: winit can't raise a window without
    /// giving it the keyboard; their window managers raise an app's windows together (macOS's
    /// Dock icon, the desktops' app switchers). Not in off-screen test runs.
    pub(super) fn bring_windows_with_main(&mut self, ctx: &egui::Context) {
        let focused = ctx.input_for(egui::ViewportId::ROOT, |i| i.viewport().focused) == Some(true);
        let came = focused && !self.main_focused;
        self.main_focused = focused;
        #[cfg(windows)]
        if came && !crate::offscreen() {
            crate::win32::raise_own_windows();
        }
        #[cfg(not(windows))]
        let _ = came;
    }

    /// While an assistive technology is listening (a screen reader running, #131), every window
    /// builds its accessibility tree with each frame, so the first time one is read it answers
    /// with its contents rather than an empty window (egui keeps the last tree for that). Asked
    /// once a second; never turned off here (the platform says when nobody listens any more).
    pub(super) fn follow_assistive_technology(&mut self, ctx: &egui::Context) {
        if self
            .assistive_checked
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        self.assistive_checked = Some(Instant::now());
        #[cfg(windows)]
        let listening = crate::win32::assistive_technology_listening();
        #[cfg(not(windows))]
        let listening = crate::unix::assistive_technology_listening();
        if listening {
            ctx.enable_accesskit();
        }
    }

    /// Options → General → "Offer to download links copied to the clipboard": a newly copied
    /// link to a listed file type (Options → File types) is handled as if a browser had sent
    /// it, so Download File Info opens with it (unless that window is turned off). Only read,
    /// never written; on by default.
    pub(super) fn watch_clipboard(&mut self, ctx: &egui::Context) {
        // Read off the window's thread (clipboard.rs): the program that owns the clipboard may
        // hang, and a read that waits for it took the window with it (#418). The reader looks
        // every second by itself while this is on and wakes the window only when the text
        // changed: an idle clipboard costs no frames (it took two a second, MDM_FRAME_STATS).
        // A download waiting for a new address takes a copied link too (Refresh download
        // address: "or copy it"), the monitor off or not.
        let watching = self.settings.clipboard_autostart || self.refreshing.waits.any_open();
        crate::clipboard::monitor(watching);
        if !watching {
            self.clip_seen = None;
            self.clip_asked = None;
            return;
        }
        // The first look only notes what is there: turning it on doesn't grab an old link. It
        // is a read asked for now, not one from before it was turned on. An ask that is never
        // answered just means no look at the clipboard.
        let Some(before) = self.clip_seen.clone() else {
            match self.clip_asked {
                // One that couldn't be read (another program holds it, no clipboard at all) waits
                // for the reader's own next look that can be made, which wakes the window: asked
                // for again here, every answer brought the next ask, and the window drew several
                // times a second for as long as that lasted.
                Some(ask) => {
                    if let Some(crate::clipboard::Found::Holds(text)) = crate::clipboard::found(ask)
                    {
                        self.clip_asked = None;
                        self.clip_seen = Some(text.map(|t| t.trim().to_owned()));
                    }
                }
                None => self.clip_asked = Some(crate::clipboard::ask()),
            }
            return;
        };
        let Some(text) = crate::clipboard::last_read() else {
            return;
        };
        let text = text.map(|t| t.trim().to_owned());
        if text == before {
            return;
        }
        self.clip_seen = Some(text.clone());
        let Some(text) = text else {
            return;
        };
        let catches = self.settings.clipboard_autostart && clipboard_catches(&self.settings, &text);
        let cmd = ipc::Command {
            url: Some(text.clone()),
            ..Default::default()
        };
        // A waiting download's new address, maybe: looked at first; one the monitor wouldn't
        // take (another type, the monitor off) goes no further when it isn't.
        if let Ok(url) = url::Url::parse(&text) {
            let then = if catches {
                refreshing::Then::Command(Box::new(cmd.clone()))
            } else {
                refreshing::Then::Pasted
            };
            if self.refresh_takes(&url, None, || then, "the clipboard") {
                return;
            }
        }
        // One DDM has already, whole or on its way, isn't asked about again.
        if catches && !self.has_link(&text) {
            self.handle_command(cmd, ctx);
            return;
        }
        // Several links copied together: to tick in Link grabber.
        if self.settings.clipboard_autostart {
            let mut links = copied_links(&self.settings, &text);
            links.retain(|l| !self.has_link(l));
            if links.len() > 1 {
                let found = links
                    .into_iter()
                    .map(|url| crate::transfer::Imported {
                        url,
                        ..Default::default()
                    })
                    .collect();
                // i18n: in Import, where the addresses came from: copied to the clipboard
                let source = crate::i18n::t("Copied links").to_owned();
                self.show_import(found, source, false);
            }
        }
    }

    /// Whether a copied link needs no asking: the list has its download, finished with its file
    /// still there, on its way or waiting its turn. One that failed, was stopped or whose file is
    /// gone may be what it was copied for.
    fn has_link(&self, link: &str) -> bool {
        self.items
            .iter()
            .any(|i| i.url.as_str() == link && in_good_hands(i, self.waits_its_turn(i.id)))
    }

    /// Whether download `id` waits in a queue that runs.
    fn waits_its_turn(&self, id: u64) -> bool {
        self.queues
            .iter()
            .any(|q| q.running && q.items.contains(&id))
    }

    /// IDM looks for a new version once a week; so do we (off: the switch in Check for updates). Found: the
    /// update window says so; otherwise nothing shows.
    /// The automatic update check: a few seconds after every start, then once a day while DDM
    /// runs (it was at most once a week). A new version's window comes to the front, as apps
    /// announce theirs. Not in off-screen test runs (their windows stay as asked).
    pub(super) fn auto_update_check(&mut self, ctx: &egui::Context) {
        let now = chrono::Utc::now().timestamp();
        let first = self.update_checked_this_run.is_none()
            && self.started.elapsed() >= crate::help::CHECK_AFTER_START;
        let again = self
            .update_checked_this_run
            .is_some_and(|t| now - t >= crate::help::CHECK_EVERY);
        if self.auto_update.is_none()
            && self.settings.update_check
            // Off-screen test runs check only when told where (MDM_UPDATE_FEED: their own feed).
            && (!crate::offscreen() || std::env::var_os("MDM_UPDATE_FEED").is_some())
            && (first || again)
        {
            self.update_checked_this_run = Some(now);
            self.settings.update_checked = now;
            self.dirty = true;
            self.auto_update = Some(crate::help::check(&self.rt, ctx));
        }
        if self.updates.is_some() {
            if self.raise_updates && crate::dialogs::focus_when_shown(ctx, "updates") {
                self.raise_updates = false;
            }
        } else {
            self.raise_updates = false;
        }
        if self.options.is_some() {
            if self.raise_options && crate::dialogs::focus_when_shown(ctx, "options") {
                self.raise_options = false;
            }
        } else {
            self.raise_options = false;
        }
        // Until the check at start is due.
        if self.update_checked_this_run.is_none() && self.settings.update_check {
            ctx.request_repaint_after(crate::help::CHECK_AFTER_START);
        }
        // A new version's window waits as the others that come by themselves do (desk::hold).
        let ready = self.auto_update.as_ref().is_some_and(|s| s.ready());
        let done = if ready && !self.windows_wait() {
            self.auto_update.as_ref().and_then(crate::help::Slot::take)
        } else {
            None
        };
        if let Some(res) = done {
            self.auto_update = None;
            if res.is_err() {
                let now = chrono::Utc::now().timestamp();
                self.update_checked_this_run =
                    Some(now - crate::help::CHECK_EVERY + crate::help::CHECK_AGAIN);
            }
            if let (Ok(crate::help::Found::Newer(rel)), None) = (res, &self.updates) {
                tracing::info!("update available: {}", rel.version);
                self.updates = Some(crate::help::Updates::found(rel));
                self.raise_updates = true;
            }
        }
    }
}

/// Whether the clipboard monitor takes a copied text (trimmed): an address DDM downloads of a
/// type it takes, or a magnet link (Add torrent) when torrents are among those types, as a
/// .torrent's address is.
pub(super) fn clipboard_catches(settings: &crate::settings::Settings, text: &str) -> bool {
    // Several copied together are no address (the parser drops line breaks, and all of them ran
    // together into one): `copied_links`. A long one a mail broke over two lines is.
    if text.lines().skip(1).any(|l| l.contains("://")) {
        return false;
    }
    if mdm_torrent::Source::magnet(text).is_some() {
        return settings.clipboard_type("magnet.torrent");
    }
    // An eD2k file's link, of a type it takes (a server's isn't added unasked).
    if mdm_ed2k::link::is_ed2k(text) {
        return mdm_ed2k::FileLink::parse(text).is_ok_and(|f| settings.clipboard_type(&f.name));
    }
    let Ok(url) = url::Url::parse(text) else {
        return false;
    };
    let name = mdm_engine::naming::file_name(None, &url);
    mdm_engine::supported(&url) && settings.clipboard_type(&name)
}

/// The most links taken from one copied text.
const COPIED_LINKS: usize = 5_000;

/// The links copied together, one on each line and nothing else (a text with links in it is
/// reading matter, not a list): the ones of the types the clipboard monitor takes, each once.
/// Fewer than two are none.
pub(super) fn copied_links(settings: &crate::settings::Settings, text: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut links = Vec::new();
    let lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    for line in lines.take(COPIED_LINKS) {
        if line.contains(char::is_whitespace) {
            return Vec::new();
        }
        let Ok(url) = url::Url::parse(line) else {
            return Vec::new();
        };
        if mdm_engine::supported(&url)
            && clipboard_catches(settings, line)
            && seen.insert(url.to_string())
        {
            links.push(line.to_owned());
        }
    }
    if links.len() < 2 {
        links.clear();
    }
    links
}

/// Whether download `item` is whole, its file there, on its way, or `waiting` its turn.
pub(super) fn in_good_hands(item: &Item, waiting: bool) -> bool {
    match item.status {
        Status::Complete => !item.missing,
        Status::Error => false,
        _ => item.live.is_some() || waiting,
    }
}

/// A debrid service's host list that didn't come is asked for again after this long.
pub(super) const HOSTS_RETRY: Duration = Duration::from_secs(2 * 60);
/// Lists that came are read again after this long (the services add hosts).
pub(super) const HOSTS_REFRESH: Duration = Duration::from_secs(24 * 60 * 60);

/// Are the debrid services' host lists to be asked for now? With accounts (`any`) and no ask
/// under way: never asked since the accounts were set up, else after [`HOSTS_RETRY`] while one
/// is missing, after [`HOSTS_REFRESH`] once all came.
pub(super) fn hosts_due(
    any: bool,
    known: bool,
    asking: bool,
    asked: Option<Instant>,
    now: Instant,
) -> bool {
    let wait = if known { HOSTS_REFRESH } else { HOSTS_RETRY };
    any && !asking && asked.is_none_or(|at| now.saturating_duration_since(at) >= wait)
}
