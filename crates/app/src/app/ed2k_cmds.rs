//! eD2k's side of the main window (crate::ed2k): an eD2k link handed to DDM (a file's goes on as
//! any address, its name and size the link's; a server's or a server list's adds to Options →
//! eD2k's servers), an eD2k download started, the client following the settings, the server
//! lists fetched.

use super::*;

/// What an eD2k link handed to DDM came to (`App::ed2k_command`).
pub(super) enum Ed2kCommand {
    /// Not an eD2k link: the command goes on as it was.
    Not,
    /// Done with: a server added, a server list being fetched, a link that can't be used said.
    Done,
    /// A file's link: the command goes on with this address (`Item::url`), its name and size the
    /// link's, its whole link in `cmd.url`.
    File(url::Url),
}

impl App {
    /// An eD2k link in `cmd` (the browser, the command line, the clipboard, Add URL, a drop):
    /// a file's makes `cmd` an address DDM downloads; a server's or a server list's adds to the
    /// servers.
    pub(super) fn ed2k_command(&mut self, cmd: &mut ipc::Command) -> Ed2kCommand {
        let Some(text) = cmd.url.clone().filter(|u| mdm_ed2k::link::is_ed2k(u)) else {
            return Ed2kCommand::Not;
        };
        match mdm_ed2k::Link::parse(&text) {
            Ok(mdm_ed2k::Link::File(f)) => {
                let url = f.to_url();
                if cmd.name.is_none() {
                    cmd.name = Some(mdm_engine::naming::sanitize(&f.name));
                }
                cmd.size = Some(f.size);
                cmd.url = Some(f.to_link());
                Ed2kCommand::File(url)
            }
            Ok(mdm_ed2k::Link::Server(a)) => {
                self.add_ed2k_servers(&[a.to_string()], &a.to_string());
                Ed2kCommand::Done
            }
            Ok(mdm_ed2k::Link::ServerList(address)) => {
                tracing::info!("ed2k: fetching the server list {address}");
                self.ed2k_host.fetch_servers(&self.rt, address);
                Ed2kCommand::Done
            }
            Err(e) => {
                tracing::info!("ed2k: link not taken: {e}");
                let why = match e {
                    // i18n: why an eD2k link can't be used: it is of a kind DDM doesn't take (a search's, a friend's)
                    mdm_ed2k::LinkError::Unsupported(_) => {
                        crate::i18n::t("DDM takes links to files, servers and server lists")
                    }
                    // i18n: why an eD2k link can't be used: it is cut or mistyped (its name, size or hash is missing or wrong)
                    _ => crate::i18n::t("it is incomplete or mistyped"),
                };
                dialogs::tell(
                    // i18n: title of the message about an eD2k link DDM couldn't use
                    crate::i18n::mark("eD2k link"),
                    crate::i18n::fmt(
                        // i18n: an eD2k link handed to DDM can't be used; {reason} = why
                        crate::i18n::t("This eD2k link can't be used: {reason}."),
                        &[("reason", why)],
                    ),
                );
                Ed2kCommand::Done
            }
        }
    }

    /// Servers ("host:port") from a server's link or a server list (`from`, for the log) added to
    /// Options → eD2k's, after those there; the client running tries them too. Said, as the
    /// person handed the link over.
    pub(super) fn add_ed2k_servers(&mut self, servers: &[String], from: &str) {
        let added = self.settings.add_ed2k_servers(servers);
        tracing::info!(
            "ed2k: {added} new server(s) of {} from {from}",
            servers.len()
        );
        self.ed2k_host.apply(&self.settings);
        self.dirty = true;
        let text = if added == 0 {
            // i18n: after an eD2k server's link (or a server list's): every server it names was already in Options → eD2k
            crate::i18n::t("Its servers are already in Options → eD2k.").to_owned()
        } else {
            crate::i18n::fmt(
                // i18n: after an eD2k server's link (or a server list's): {n} servers were added to the list in Options → eD2k
                &crate::i18n::tn(
                    added as u64,
                    "{n} server added to Options → eD2k.",
                    "{n} servers added to Options → eD2k.",
                ),
                &[("n", &crate::i18n::integer(added as u64))],
            )
        };
        // i18n: title of the message after an eD2k server's or server list's link
        dialogs::tell(crate::i18n::mark("eD2k servers"), text);
    }

    /// Every 2 s: the server lists fetched since are added; the client stops a minute after the
    /// last eD2k download.
    pub(super) fn ed2k_tick(&mut self) {
        for f in self.ed2k_host.take_fetched() {
            match f {
                crate::ed2k::Fetched::Servers(list, from) => self.add_ed2k_servers(&list, &from),
                crate::ed2k::Fetched::Failed(address, why) => {
                    tracing::info!("ed2k: server list {address} not read: {why}");
                    dialogs::tell(
                        crate::i18n::mark("eD2k servers"),
                        crate::i18n::fmt(
                            // i18n: an eD2k server list (server.met) couldn't be fetched or read; {address} = its web address, {reason} = why
                            crate::i18n::t(
                                "The server list at {address} couldn't be read: {reason}.",
                            ),
                            &[("address", &crate::i18n::ltr(&address)), ("reason", &why)],
                        ),
                    );
                }
            }
        }
        let busy = self
            .items
            .iter()
            .any(|i| i.ed2k.is_some() && i.live.is_some());
        self.ed2k_host.stop_if_idle(busy);
    }

    /// Start (or resume, from its part file) eD2k download `id`.
    pub(super) fn start_ed2k(&mut self, id: u64, show: bool) {
        // Redownload's removal of its part file and state first (it is quick: a moment at most).
        if let Some(clearing) = self.clearing.remove(&id) {
            let _ = clearing.recv_timeout(Duration::from_secs(2));
        }
        self.settings.ensure_ed2k_user_hash();
        // The row changes either way (started, or its error), and the identity may be new.
        self.dirty = true;
        let cfg = self.settings.ed2k_config();
        let limit = self.settings.speed_limit();
        let (rt, global, host) = (self.rt.clone(), self.global.clone(), self.ed2k_host.clone());
        let Some(item) = self.item(id) else { return };
        let link = item.ed2k.as_ref().and_then(|e| e.file_link());
        let fail = |item: &mut Item, why: String| {
            item.status = Status::Error;
            item.error = Some(why);
            item.last_try = Some(model::now_stamp());
        };
        let (link, cfg) = match (link, cfg) {
            (Some(link), Ok(cfg)) => (link, cfg),
            // i18n: an error: the eD2k link kept with the download can't be read
            (None, _) => return fail(item, crate::i18n::t("its eD2k link isn't valid").into()),
            (_, Err(why)) => return fail(item, why),
        };
        let client = host.client(&rt, || cfg);
        // Its own remembered limit first, as a file download's.
        let limit = item.own_limit.or(limit);
        item.replaces = None;
        let run = crate::ed2k::Run::start(
            &client,
            &rt,
            link,
            item.dest.clone(),
            item.url.clone(),
            limit,
            global,
        );
        item.note(if item.downloaded > 0 {
            // i18n: event log entry, past tense: the download resumed (just now)
            crate::i18n::t("Resumed")
        } else {
            // i18n: event log entry, past tense: the download started (just now)
            crate::i18n::t("Started")
        });
        item.live = Some(Live::new(model::Job::Ed2k(run), item.downloaded));
        item.status = Status::Downloading;
        item.error = None;
        item.last_try = Some(model::now_stamp());
        if show {
            self.open_started_progress(id);
        }
    }
}
