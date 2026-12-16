//! What comes in from outside: the command line, a second launch, the browser's native host
//! (`handle_command`), the automation API's questions and actions (`answer`, `act`) and the
//! downloads a paired device sends (`remote_add`).

use super::*;

impl App {
    /// A command from the command line, a second launch, or the browser (ipc.rs).
    pub(super) fn handle_command(&mut self, mut cmd: ipc::Command, ctx: &egui::Context) {
        name_by_title(&mut cmd);
        take_stream_keys(&cmd);
        if cmd.exit {
            self.run(Cmd::Exit, None, ctx);
            return;
        }
        // Files opened from the system in the Dannex Player (never a paired device's): played,
        // nothing else opens for them.
        if !cmd.play.is_empty() && !cmd.remote {
            self.play_opened(std::mem::take(&mut cmd.play));
            if cmd.url.is_none() && !cmd.start_queue && cmd.show.is_none() {
                return;
            }
        }
        // Without a window (#157): an address, magnet or .torrent is added as a paired device's
        // is (no Download File Info, no Add torrent); nothing else opens anything.
        if self.headless {
            if cmd.start_queue {
                self.start_queue(0);
            }
            if cmd.url.is_some() {
                let answer = self.remote_add(cmd);
                tracing::info!("headless: added: {answer}");
            }
            return;
        }
        // The startup entry's (#226): this start began in the tray (main.rs), or DDM already
        // ran; either way the window stays where it is.
        if cmd.startup {
            return;
        }
        if let Some(name) = cmd.show.as_deref() {
            self.show_window(ctx);
            self.show_named(name, ctx);
            return;
        }
        // The download button over a Google Drive file's player: the file itself, as it was
        // uploaded (segmented and resumable), not the player's re-encoded streams (#34).
        let mut cmd = cmd;
        if let Some(file) = drive_file_behind_player(&cmd) {
            cmd.video_page = None;
            cmd.url = Some(file);
        }
        // What arrives from outside (the browser, the clipboard, a drop, the command line) opens
        // its own window only: the main window stays where it is (in the notification area,
        // minimized, behind the program in front), as IDM's does. Dialogs are windows of their
        // own, lifted above the other programs' (dialogs::keep_theme), and not owned by a main
        // window that isn't in front (win32::dialog_owned_by_main), which would come up with them.
        //
        // The browser's download button over a video: the Download video window, looking the
        // page up at once.
        // A social site's post that may hold several photos and videos: Download a post looks
        // for each (one video goes on to Download video).
        if let Some(page) = cmd.video_page.clone() {
            if url::Url::parse(&page).is_ok_and(|u| mdm_tools::post::looked_up_first(&u)) {
                self.open_post(page, cmd);
            } else {
                self.open_video_page(page, cmd);
            }
            return;
        }
        // The extension's options page: Options → General → Keys... set there. Keys given twice
        // keep their first meaning (leave the link to the browser first).
        if let Some(k) = &cmd.click_keys {
            let rules = mdm_ipc::capture::CaptureRules {
                key_prevent: k.prevent.clone(),
                key_force: k.force.clone(),
                key_take: k.take.clone(),
                ..Default::default()
            };
            let (prevent, force, take) = rules.click_keys();
            self.settings.key_prevent = prevent.into();
            self.settings.key_force = force.into();
            self.settings.key_take = take.into();
            self.dirty = true;
            return;
        }
        // Its menu: never on this site.
        if let Some(host) = cmd.panel_hide_site.as_deref() {
            self.settings.video_panel_sites =
                mdm_ipc::capture::add_site(&self.settings.video_panel_sites, host);
            self.dirty = true;
            return;
        }
        // The browser's right-click menu: a page's (or a selection's) links, to tick in Import.
        if !cmd.links.is_empty() {
            // Each with the text the page shows for it, when the extension sent them.
            let texts = cmd
                .link_texts
                .iter()
                .map(String::as_str)
                .chain(std::iter::repeat(""));
            let found = cmd
                .links
                .iter()
                .zip(texts)
                .map(|(url, text)| crate::transfer::Imported {
                    url: url.clone(),
                    referer: cmd.referer.clone(),
                    cookies: page_data_for(url, cmd.referer.as_deref(), cmd.cookies.as_deref()),
                    user_agent: cmd.user_agent.clone(),
                    private: cmd.private,
                    text: text.trim().to_owned(),
                })
                .collect();
            // i18n: in Import, where the addresses came from: a page in the browser
            let source = crate::i18n::t("Links from the browser").to_owned();
            self.show_import(found, source);
            return;
        }
        // The browser's toolbar button: this site's downloads stay with the browser.
        if let Some(host) = cmd.exclude_site.as_deref() {
            self.settings.excluded_sites =
                mdm_ipc::capture::add_site(&self.settings.excluded_sites, host);
            self.dirty = true;
            return;
        }
        if cmd.start_queue {
            self.start_queue(0);
        }
        self.command_goes_on(cmd, None, ctx);
    }

    /// [`Self::handle_command`] from its look for a magnet link or a .torrent file on: `file`,
    /// whether its `.torrent` path is a file, as looked at beside the window (#743: a path on a
    /// sleeping hard disk, a USB drive or a network share can take seconds to answer); None
    /// while not looked at yet: the command waits for the answer (`Beside::TorrentPath`).
    pub(super) fn command_goes_on(
        &mut self,
        cmd: ipc::Command,
        file: Option<bool>,
        ctx: &egui::Context,
    ) {
        // A Metalink file on this computer (command line, file association, a drop): read
        // beside the window, then its file in Download File Info or its files in Add Metalink.
        let url = cmd.url.clone().unwrap_or_default();
        if let Some(path) = crate::metalinkdlg::metalink_path(&url) {
            self.read_metalink_file(path);
            return;
        }
        // A magnet link or a .torrent file (browser, command line, file association): Add
        // torrent shows what it holds.
        let torrent = mdm_torrent::Source::magnet(&url).is_some()
            || match (torrent_path(&url), file) {
                (None, _) => false,
                (Some(path), None) => {
                    self.ask_beside(move || Beside::TorrentPath {
                        file: path.is_file(),
                        cmd: Box::new(cmd),
                    });
                    return;
                }
                (Some(_), Some(file)) => file,
            };
        if torrent {
            self.open_torrent_dialog(Some(url.trim().to_owned()), ctx);
            return;
        }
        // An eD2k link: a file's goes on as an address, its name and size the link's; a
        // server's or a server list's adds to Options → eD2k's servers.
        let mut cmd = cmd;
        let ed2k = match self.ed2k_command(&mut cmd) {
            super::ed2k_cmds::Ed2kCommand::Not => None,
            super::ed2k_cmds::Ed2kCommand::Done => return,
            super::ed2k_cmds::Ed2kCommand::File(url) => Some(url),
        };
        let url = ed2k.clone().or_else(|| {
            cmd.url
                .as_deref()
                .and_then(|u| url::Url::parse(u.trim()).ok())
                .filter(mdm_engine::supported)
        });
        let Some(url) = url else {
            if !cmd.start_queue {
                // A plain second launch brings the window to the front, as IDM does.
                self.show_window(ctx);
            }
            return;
        };
        // A .torrent on the web (#39; the browser's download of one): Add torrent fetches it with
        // the browser's request (its cookies) and shows what it holds. Silent (`/n`, a script's
        // command line) asks nothing: the .torrent itself is downloaded, as any file.
        let final_url = cmd
            .final_url
            .as_deref()
            .and_then(|u| url::Url::parse(u).ok());
        let torrent = |u: &url::Url| {
            crate::torrents::is_torrent_url(u, cmd.name.as_deref(), cmd.mime.as_deref())
        };
        if !cmd.silent
            && ed2k.is_none()
            && (torrent(&url) || final_url.as_ref().is_some_and(torrent))
        {
            let parts = self.request_parts(&url, None, &cmd, crate::debrid::browser_started(&cmd));
            self.open_torrent_dialog_with(
                Some(url.to_string()),
                Some(crate::torrents::Remote { url, parts }),
                ctx,
            );
            return;
        }
        // A social site's post (the browser's "Download with DDM" on a link to one, the command
        // line): every photo and video in it, in Download a post, or added whole with nothing
        // asked (`/n`: in 1080p at most, as a server's shared video).
        match post_goes(&url, &cmd) {
            Some(PostGoes::Window) => {
                self.open_post(url.to_string(), cmd);
                return;
            }
            Some(PostGoes::Quiet) => {
                let start_now = !cmd.later;
                self.look_post_quietly(
                    url.as_str(),
                    crate::postdlg::VideoQuality::named("1080"),
                    start_now,
                    cmd,
                    None,
                );
                return;
            }
            None => {}
        }
        // A download waits for a new address (Refresh download address): this one is looked at
        // first, and may be its new address (refreshing.rs).
        let from = if cmd.referer.is_some() || cmd.cookies.is_some() {
            "the browser"
        } else {
            "a link handed to DDM"
        };
        if self.refresh_takes(
            &url,
            Some(&cmd),
            || refreshing::Then::Command(Box::new(cmd.clone())),
            from,
        ) {
            return;
        }
        if !self.duplicate_gate(&url, || Pending::Command(Box::new(cmd.clone()))) {
            return;
        }
        // Options → Downloads → "Show start download dialog" off: start (or only queue) at once.
        // A Metalink's address still goes to Download File Info, which reads it (its file, or
        // its files for Add Metalink), as a .torrent's opens Add torrent; silent (`/n`) asks
        // nothing: the .meta4 itself is downloaded, as any file.
        let metalink = !cmd.silent
            && ed2k.is_none()
            && crate::metalinkdlg::is_metalink_url(&url, cmd.name.as_deref(), cmd.mime.as_deref());
        let skip_dialog = !self.settings.show_start_dialog && !metalink;
        if (cmd.later && !metalink) || cmd.silent || skip_dialog {
            let guessed = cmd.name.is_none();
            let name = cmd
                .name
                .clone()
                .unwrap_or_else(|| mdm_engine::naming::file_name(None, &url));
            let name = mdm_engine::naming::sanitize(&name);
            // The folder (`/p`) and the automation API's `category` (by its key) and `queue`
            // (by name), when given: as Download File Info takes them.
            let (given_dir, given_category) = dialogs::given_place(&cmd);
            let category = given_category.unwrap_or_else(|| Category::of(&name));
            let queue = cmd
                .queue
                .as_deref()
                .and_then(|n| self.queues.iter().position(|q| q.name == n))
                .unwrap_or(0);
            let dir =
                given_dir.unwrap_or_else(|| self.settings.category_dir(category, &self.downloads));
            // Its folder isn't looked at here (#743): `number_beside`.
            let dest = mdm_engine::naming::guess(&dir, &name);
            let later = cmd.later || (skip_dialog && self.settings.only_add_to_queue);
            let source = if cmd.referer.is_some() || cmd.cookies.is_some() {
                crate::i18n::mark("from the browser")
            } else {
                crate::i18n::mark("from the command line")
            };
            let size = cmd.size;
            let id = self.push_item(url, dest, category, String::new(), size, None, cmd, source);
            self.name_guessed(id, guessed);
            self.number_beside(&[id]);
            if later {
                self.queues[queue].items.push(id);
            } else {
                self.start(id, true);
            }
        } else {
            self.open_file_info(dialogs::NewUrl { url, login: None }, cmd, ctx);
        }
    }

    /// Download with the browser (#376): a download the site's bot check refused opens in the
    /// browser it came from (or the system's), and the browser's download that follows stays
    /// the browser's (crate::handback). The row stays as it is, held as one stopped by hand: a
    /// queue's retries leave it (one getting through would download the file a second time),
    /// until it is started again.
    pub(super) fn download_with_browser(&mut self, id: u64) {
        let Some(item) = self.item(id) else { return };
        if !crate::handback::offered(item) {
            return;
        }
        let ask = crate::handback::Ask::of(item);
        self.stopped_by_hand.insert(id);
        let Some(item) = self.item(id) else { return };
        // i18n: event log entry, past tense: "Download with the browser" opened the download's address in the web browser, which downloads the file itself (the site lets only browsers through)
        item.note(crate::i18n::t(
            "Opened in the browser, which downloads it itself",
        ));
        self.dirty = true;
        crate::handback::open(ask);
    }

    /// The automation API's answer (a JSON line, shaped by `ipc::api`): `api` turns it on or
    /// off; `query: "list"` gives every download and the total speed, `action` acts on
    /// downloads ([`App::act`]) — only while it is on.
    ///
    /// A paired device's command (the remote control, #141) is answered while Options → Remote
    /// is on, whatever the automation API's switch: it may list, add and act, and ask where a
    /// download's file is (`file`: the remote control streams it, never saying where), nothing
    /// else.
    pub(super) fn answer(&mut self, cmd: &ipc::Command) -> String {
        use ipc::api::{ApiAnswer, DownloadInfo, ErrorAnswer, ListAnswer, line};
        take_stream_keys(cmd);
        // The browser's quality menu (its native host asks): whatever the automation API's
        // switch, and never for a paired device.
        if !cmd.remote
            && (cmd.video_lookup.is_some()
                || cmd.video_poll.is_some()
                || cmd.video_pick.is_some()
                || cmd.video_cancel.is_some())
        {
            return line(&self.quality_menu(cmd));
        }
        if cmd.pair && !cmd.remote && !cmd.aria2 {
            return self.pair_answer();
        }
        // An aria2 program's (crates/remote aria2.rs): while Options → Remote → aria2
        // programs... is on, whatever the automation API's switch; it adds, lists and acts.
        if cmd.aria2 {
            if !self.settings.aria2_on {
                return line(&ErrorAnswer {
                    error: "aria2 programs are turned off in DDM".into(),
                    code: Some("aria2-off".into()),
                });
            }
            if cmd.url.is_some() || cmd.torrent_file.is_some() {
                return self.remote_add(cmd.clone());
            }
        } else if cmd.remote {
            if !self.settings.remote_on {
                return line(&ErrorAnswer {
                    error: "the remote control is off".into(),
                    code: Some("remote-off".into()),
                });
            }
            if cmd.url.is_some() || cmd.torrent_file.is_some() {
                return self.remote_add(cmd.clone());
            }
            // Files a paired device sends (crates/remote uploads.rs): where, and done.
            if let Some(ask) = &cmd.upload {
                return self.upload_place(ask);
            }
            if let Some(done) = &cmd.upload_done {
                return self.upload_landed(done);
            }
        } else if let Some(on) = cmd.api {
            self.settings.automation_api = on;
            self.dirty = true;
            return line(&ApiAnswer { api: on });
        } else if !self.settings.automation_api {
            return line(&ErrorAnswer {
                error: "the automation API is off (Options → Remote, or dannexdownloadmanager-cli api on)".into(),
                code: Some(ipc::api::API_OFF.into()),
            });
        }
        // Open folder shows a window on this computer, Refresh download address may open a page
        // in its browser: never for a paired device.
        if (cmd.remote || cmd.aria2) && matches!(cmd.action.as_deref(), Some("folder" | "refresh"))
        {
            return line(&ErrorAnswer {
                error: format!(
                    "unknown action {:?}",
                    cmd.action.as_deref().unwrap_or_default()
                ),
                code: None,
            });
        }
        if let Some(action @ ("start_queue" | "stop_queue")) = cmd.action.as_deref() {
            let at = cmd
                .queue
                .as_deref()
                .and_then(|n| self.queues.iter().position(|q| q.name == n));
            let Some(q) = at else {
                return line(&ErrorAnswer {
                    error: "no such queue".into(),
                    code: Some("unknown-queue".into()),
                });
            };
            if action == "start_queue" {
                self.start_queue(q);
            } else {
                self.stop_queue(q);
            }
            self.dirty = true;
            return line(&ipc::api::ActAnswer::default());
        }
        if let Some(action) = cmd.action.as_deref() {
            return match self.act(action, &cmd.ids) {
                Ok(done) => line(&done),
                Err(e) => line(&e),
            };
        }
        match cmd.query.as_deref() {
            Some("list") => {
                // The list's downloads (not one waiting for Download File Info's answer).
                let downloads = self
                    .items
                    .iter()
                    .filter(|i| i.listed())
                    .map(|i| DownloadInfo {
                        id: i.id,
                        file: i.file_name.clone(),
                        // A paired device sees no folder of the computer's, nor a password in
                        // an address.
                        url: if cmd.remote {
                            let mut u = i.url.clone();
                            let _ = u.set_password(None);
                            u.to_string()
                        } else {
                            i.url.to_string()
                        },
                        path: if cmd.remote {
                            String::new()
                        } else {
                            i.dest.to_string_lossy().into_owned()
                        },
                        status: format!("{:?}", i.status),
                        size: i.size,
                        downloaded: i.downloaded,
                        speed: if i.live.is_some() { i.rate() as u64 } else { 0 },
                        added: i.added.clone(),
                        category: i.category.key().into_owned(),
                        error: i
                            .error
                            .as_deref()
                            .filter(|_| i.status == Status::Error)
                            .map(|e| mdm_tools::words::own(e).into_owned()),
                    })
                    .collect();
                let speed: f64 = self
                    .items
                    .iter()
                    .filter(|i| i.live.is_some() && i.listed())
                    .map(|i| i.rate())
                    .sum();
                let queues = self
                    .queues
                    .iter()
                    .map(|q| ipc::api::QueueInfo {
                        name: q.name.clone(),
                        running: q.running,
                        ids: q.items.clone(),
                    })
                    .collect();
                let categories = Category::all()
                    .into_iter()
                    .map(|c| ipc::api::CategoryInfo {
                        key: c.key().into_owned(),
                        name: c.label().into_owned(),
                    })
                    .collect();
                line(&ListAnswer {
                    downloads,
                    speed: speed as u64,
                    queues,
                    categories,
                    free: self.free_space(),
                })
            }
            Some("file") => file_answer::file_answer(&self.items, cmd.ids.first().copied()),
            other => line(&ErrorAnswer {
                error: format!("unknown query {other:?}"),
                code: None,
            }),
        }
    }

    /// `{"pair": true}` (`dannexdownloadmanager-cli pair`, #157): a new pairing code, the
    /// page's addresses and a QR code for a terminal; an error while the remote control is off
    /// or not listening.
    pub fn pair_answer(&mut self) -> String {
        use ipc::api::{ErrorAnswer, PairAnswer, line};
        let mut urls = self.remote.as_ref().map(|r| r.urls()).unwrap_or_default();
        // A container knows only its own address: the one people open, when given.
        if let Some(public) = crate::remote::public_url()
            && !urls.is_empty()
        {
            urls.insert(0, public);
        }
        let (Some(remote), Some(first)) = (&self.remote, urls.first()) else {
            return line(&ErrorAnswer {
                error: "the remote control isn't listening (Options → Remote)".into(),
                code: Some("remote-off".into()),
            });
        };
        let code = remote.start_pairing();
        line(&PairAnswer {
            // The authority pinned beside the code, as Pair a device's QR code has it.
            qr: crate::remote::qr_text(&remote.pairing_link(first, &code)),
            code,
            minutes: (mdm_remote::pairing::VALID.as_secs() / 60) as u32,
            urls,
        })
    }

    /// Free space where downloads go (General's folder), looked up off this thread at most every
    /// 10 s (a network share can be slow to answer).
    pub(super) fn free_space(&mut self) -> Option<u64> {
        let (checked, free) = *self.free_space.lock().unwrap();
        if checked.is_none_or(|t| t.elapsed() >= Duration::from_secs(10)) {
            self.free_space.lock().unwrap().0 = Some(Instant::now());
            let dir = self
                .settings
                .category_dir(Category::General, &self.downloads);
            let slot = self.free_space.clone();
            crate::launch::blocking(&self.rt, move || {
                // The folder may not exist yet: its nearest existing parent's volume.
                let at = dir
                    .ancestors()
                    .find(|d| d.is_dir())
                    .map(std::path::Path::to_owned);
                let free = at
                    .and_then(|d| mdm_engine::disk::volume_of(&d))
                    .map(|v| v.free);
                slot.lock().unwrap().1 = free;
            });
        }
        free
    }

    /// A download a paired device sent (#141): an address added as a silent command line's is,
    /// or a magnet link or .torrent file as Add torrent's Download Now with every file, in the
    /// category and queue it chose (by file type, and started now, when it chose none). No
    /// window opens. Answered with its id, or `pending` while a torrent's files are looked up.
    pub(super) fn remote_add(&mut self, mut cmd: ipc::Command) -> String {
        use ipc::api::{AddAnswer, ErrorAnswer, line};
        let fail = |code: &str, error: &str| {
            line(&ErrorAnswer {
                error: error.into(),
                code: Some(code.into()),
            })
        };
        let category = match cmd.category.as_deref() {
            None => None,
            Some(key) => match Category::all().into_iter().find(|c| c.key() == key) {
                Some(c) => Some(c),
                None => return fail("unknown-category", "no such category"),
            },
        };
        let queue = match cmd.queue.as_deref() {
            None => None,
            Some(name) => match self.queues.iter().position(|q| q.name == name) {
                Some(q) => Some(q),
                None => return fail("unknown-queue", "no such queue"),
            },
        };
        // Later: in the queue chosen, else the main queue; else started now.
        let queue = cmd.later.then(|| queue.unwrap_or(0));
        let text = cmd.url.clone().unwrap_or_default();
        let torrent = match cmd.torrent_file.take() {
            Some(bytes) => Some((mdm_torrent::Source::File(bytes), false)),
            None => mdm_torrent::Source::magnet(text.trim()).map(|m| (m, true)),
        };
        if let Some((source, from_magnet)) = torrent {
            let slot: crate::remote::Slot = Default::default();
            let (out, host, known) = (
                slot.clone(),
                self.torrent_host.clone(),
                self.session_hashes(),
            );
            self.rt.spawn(async move {
                let res = match host.session(known).await {
                    Ok(t) => t
                        .metadata(&source, crate::torrentdlg::METADATA_WAIT, None)
                        .await
                        .map_err(|e| crate::errors::torrent(&e)),
                    Err(e) => Err(e),
                };
                *out.lock().unwrap() = Some(res);
            });
            self.remote_torrents.push(crate::remote::Lookup {
                slot,
                category,
                queue,
                from_magnet,
            });
            return line(&AddAnswer {
                id: None,
                pending: true,
            });
        }
        // A social site's post shared from the phone: every photo and video in it, its videos in
        // the quality the phone chose (post_cmds.rs).
        if let Some(answer) = self.remote_post(&cmd) {
            return answer;
        }
        // A video's page shared from the phone: in the quality it chose (after_cmds.rs).
        if let Some(answer) = self.remote_video(&cmd) {
            return answer;
        }
        let Some(url) = url::Url::parse(text.trim())
            .ok()
            .filter(mdm_engine::supported)
        else {
            return fail("unsupported", "not an address DDM downloads");
        };
        // A download waits for a new address: this one is looked at first (refreshing.rs).
        let from = if cmd.remote {
            "a paired device"
        } else if cmd.aria2 {
            "an aria2 program"
        } else if cmd.referer.is_some() || cmd.cookies.is_some() {
            "the browser"
        } else {
            "a link handed to DDM"
        };
        if self.refresh_takes(
            &url,
            Some(&cmd),
            || refreshing::Then::Remote(Box::new(cmd.clone())),
            from,
        ) {
            return line(&AddAnswer {
                id: None,
                pending: true,
            });
        }
        // Already in the list: no one at the computer to ask, so Options' choice, with "ask"
        // taken as "add it again" (under a numbered name). Overwrite: the one there leaves the
        // list now, its files go beside the window (#743), and the new one's folder is looked at,
        // and it starts, once they are gone (`number_beside_after`).
        let mut removal = None;
        if let Some(dup) = self
            .items
            .iter()
            .find(|i| i.url == url && i.listed())
            .map(|i| i.id)
        {
            match self.settings.duplicate_action {
                2 => {
                    removal = replacement(&self.items, dup, true);
                    if removal.is_some() {
                        self.delete(dup);
                    }
                }
                3 => {
                    return line(&AddAnswer {
                        id: Some(dup),
                        pending: false,
                    });
                }
                _ => {}
            }
        }
        // An aria2 program may say where and as what (aria2's `dir` and `out`), on this computer.
        let given_name = cmd
            .name
            .as_deref()
            .filter(|_| cmd.aria2)
            .map(mdm_engine::naming::sanitize)
            .filter(|n| !n.is_empty());
        // Its folder only inside the download folders (DDM's, a category's own, a custom
        // category's): any program on this computer may talk to the aria2 address, and a
        // folder of its choosing (the Startup folder, a program's) would have let it write a
        // file anywhere this person may.
        let given_dir = cmd
            .dir
            .as_deref()
            .filter(|d| cmd.aria2 && std::path::Path::new(d).is_absolute())
            .map(PathBuf::from)
            .filter(|d| self.within_download_folders(d));
        let guessed = given_name.is_none();
        let name = given_name.unwrap_or_else(|| {
            mdm_engine::naming::sanitize(&mdm_engine::naming::file_name(None, &url))
        });
        let category = category.unwrap_or_else(|| Category::of(&name));
        let dir =
            given_dir.unwrap_or_else(|| self.settings.category_dir(category, &self.downloads));
        // Its folder isn't looked at here (#743): `number_beside`.
        let dest = mdm_engine::naming::guess(&dir, &name);
        let how = if cmd.aria2 {
            // i18n: where a download came from (its Properties): a program made for the aria2 download program (AriaNg, a browser add-on) sent it; keep "aria2" as it is
            crate::i18n::mark("from an aria2 program")
        } else {
            // i18n: where a download came from (its Properties): a phone or computer paired in Options → Remote
            crate::i18n::mark("from a paired device")
        };
        cmd.remote = false;
        cmd.aria2 = false;
        let id = self.push_item(url, dest, category, String::new(), None, None, cmd, how);
        self.name_guessed(id, guessed);
        self.number_beside_after(&[id], removal);
        match queue {
            Some(q) => self.queues[q].items.push(id),
            None => self.start(id, false),
        }
        self.dirty = true;
        line(&AddAnswer {
            id: Some(id),
            pending: false,
        })
    }

    /// The automation API's actions on downloads by id: pause one running, start one stopped,
    /// queued or failed (or a finished gallery), remove one (its file kept) or delete it with its file; one that runs
    /// is paused first by the caller. `folder` shows one in the file manager, as Open folder.
    pub(super) fn act(
        &mut self,
        action: &str,
        ids: &[u64],
    ) -> Result<ipc::api::ActAnswer, ipc::api::ErrorAnswer> {
        if !matches!(
            action,
            "pause" | "start" | "remove" | "delete" | "folder" | "refresh"
        ) {
            return Err(ipc::api::ErrorAnswer {
                error: format!("unknown action {action:?}"),
                code: None,
            });
        }
        let mut answer = ipc::api::ActAnswer::default();
        // Their files removed beside the window once all are off the list (#743).
        let mut deleting = Vec::new();
        for &id in ids {
            let Some(item) = self.item(id) else {
                answer.skipped.push(ipc::api::Skipped {
                    id,
                    why: "no such download".into(),
                });
                continue;
            };
            let running = item.live.is_some();
            // As Resume: a finished gallery may start again (#58).
            let startable = running || item.can_start();
            // As Open folder (a finished download's row).
            if action == "folder" {
                dialogs::show_in_folder(&item.dest);
                answer.done.push(id);
                continue;
            }
            // As Refresh download address (refreshing.rs).
            if action == "refresh" {
                let why = if running {
                    Some("running")
                } else if item.status == Status::Complete {
                    Some("complete")
                } else {
                    None
                };
                match why {
                    Some(why) => answer.skipped.push(ipc::api::Skipped {
                        id,
                        why: why.into(),
                    }),
                    None => {
                        self.refresh_address(id);
                        answer.done.push(id);
                    }
                }
                continue;
            }
            let why = match action {
                "pause" if !running => Some("not running"),
                "pause" => {
                    self.stop_by_hand(id);
                    None
                }
                "start" if running => Some("already running"),
                "start" if !startable => Some("complete"),
                "start" => {
                    self.start(id, false);
                    None
                }
                _ if running => Some("running: pause it first"),
                _ => {
                    deleting.extend(self.remove_download(id, action == "delete"));
                    None
                }
            };
            match why {
                Some(why) => answer.skipped.push(ipc::api::Skipped {
                    id,
                    why: why.into(),
                }),
                None => answer.done.push(id),
            }
        }
        self.delete_beside(deleting);
        Ok(answer)
    }
}

/// A command's address as a .torrent file's path (a command line, a file association): one
/// ending in `.torrent`, its quotes taken off; whether it is a file is the disk's to say.
/// A player's file the browser handed over named after its title (`video_title` beside its
/// name, from the download button's menu or the toolbar's list, never a video window's look-up):
/// named as a video is, the site's name and the page's words off (`naming::title_stem`), in the
/// type its name says; a title that names nothing ("(3) Facebook", a bare id) leaves the
/// browser's name.
pub(super) fn name_by_title(cmd: &mut ipc::Command) {
    if cmd.video_page.is_some() || cmd.video_lookup.is_some() {
        return;
    }
    let (Some(title), Some(name)) = (cmd.video_title.as_deref(), cmd.name.as_deref()) else {
        return;
    };
    let Some(ext) = std::path::Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .filter(|e| !e.is_empty())
    else {
        return;
    };
    let page = cmd.referer.as_deref().or(cmd.url.as_deref());
    let addresses: Vec<&str> = cmd.url.as_deref().into_iter().collect();
    let Some(stem) = mdm_engine::naming::title_stem([title], page, &addresses) else {
        return;
    };
    cmd.name = Some(format!("{stem}.{ext}"));
}

pub(super) fn torrent_path(u: &str) -> Option<PathBuf> {
    u.to_ascii_lowercase()
        .ends_with(".torrent")
        .then(|| PathBuf::from(u.trim_matches('"')))
}

/// The Google Drive file whose player the browser's video button was clicked over (#34): the
/// page itself when it is a Drive file's (`video_page`), or, when the button sent the player's
/// own stream (on Google's hosts), the page it came from (`referer`). None for any other video.
pub(super) fn drive_file_behind_player(cmd: &ipc::Command) -> Option<String> {
    use mdm_engine::sites::gdrive;
    let drive_file = |s: &str| {
        url::Url::parse(s)
            .ok()
            .and_then(|u| gdrive::parse(&u))
            .is_some_and(|l| l.kind == gdrive::Kind::File)
    };
    let page = cmd.video_page.as_deref()?;
    if drive_file(page) {
        return Some(page.to_owned());
    }
    let googles = url::Url::parse(page).ok().and_then(|u| {
        u.host_str().map(|h| {
            let h = h.to_ascii_lowercase();
            [
                ".google.com",
                ".googleapis.com",
                ".googlevideo.com",
                ".googleusercontent.com",
            ]
            .iter()
            .any(|d| h.ends_with(d))
        })
    });
    cmd.referer
        .as_deref()
        .filter(|r| googles == Some(true) && drive_file(r))
        .map(str::to_owned)
}

/// What the browser's quality menu leaves to the Download video window (the button's click, as
/// before it): everything in a run without a window, a Google Drive file's player (#34: the
/// file itself, as uploaded, which the click's command downloads), and an address not on the
/// web (the browser's host sends none).
pub(super) fn menu_needs_window(cmd: &ipc::Command, headless: bool) -> bool {
    headless
        || cmd.video_lookup.as_ref().is_some_and(|ask| {
            !(ask.address.starts_with("http://") || ask.address.starts_with("https://"))
                || drive_file_behind_player(&ipc::Command {
                    video_page: Some(ask.address.clone()),
                    referer: cmd.referer.clone(),
                    ..Default::default()
                })
                .is_some()
        })
}

impl App {
    /// Whether folder `dir` (absolute) is one of the download folders or inside one: DDM's
    /// downloads folder, a category's own folder, a custom category's. `..` never counts, and
    /// letter case doesn't on Windows and macOS.
    fn within_download_folders(&self, dir: &std::path::Path) -> bool {
        use std::path::Component;
        if dir.components().any(|c| matches!(c, Component::ParentDir)) {
            return false;
        }
        let mut roots = vec![self.downloads.clone()];
        roots.extend(
            self.settings
                .category_dirs
                .iter()
                .map(|(_, d)| PathBuf::from(d)),
        );
        roots.extend(
            self.settings
                .custom_categories
                .iter()
                .filter_map(|c| c.folder.as_deref().map(PathBuf::from)),
        );
        roots
            .iter()
            .filter(|r| r.is_absolute())
            .any(|r| folder_within(dir, r))
    }
}

/// Whether `dir` is `root` or inside it, component by component (`C:\Downloads2` is not inside
/// `C:\Downloads`), letter case aside where the file system ignores it.
fn folder_within(dir: &std::path::Path, root: &std::path::Path) -> bool {
    let fold = |p: &std::path::Path| -> Vec<String> {
        p.components()
            .filter(|c| !matches!(c, std::path::Component::CurDir))
            .map(|c| {
                let s = c.as_os_str().to_string_lossy().into_owned();
                if cfg!(any(windows, target_os = "macos")) {
                    s.to_lowercase()
                } else {
                    s
                }
            })
            .collect()
    };
    let (d, r) = (fold(dir), fold(root));
    !r.is_empty() && d.len() >= r.len() && d[..r.len()] == r[..]
}

/// A stream's keys as the browser's page got them (`stream_keys`, with the video button's
/// look-up or a stream handed over): kept for its pieces. Never a paired device's word.
fn take_stream_keys(cmd: &ipc::Command) {
    if cmd.remote {
        return;
    }
    // Its manifest and playlists as the page read them: DDM's reading takes them first.
    if !cmd.manifests.is_empty() {
        let texts: Vec<(String, String, String)> = cmd
            .manifests
            .iter()
            .map(|m| (m.url.clone(), m.base.clone(), m.text.clone()))
            .collect();
        let kept = mdm_tools::direct::give_texts(&texts);
        tracing::info!("The browser handed over {kept} stream playlist(s)");
    }
    if cmd.stream_keys.is_empty() {
        return;
    }
    let keys: Vec<(String, String, String)> = cmd
        .stream_keys
        .iter()
        .map(|k| (k.url.clone(), k.key.clone(), k.list.clone()))
        .collect();
    let kept = mdm_tools::pieces::give_list_keys(&keys);
    tracing::info!("The browser handed over {kept} stream key(s)");
}

#[cfg(test)]
mod title_tests {
    use super::*;

    /// An aria2 program's folder counts only inside a download folder: the folder itself or one
    /// under it, never one merely named alike, nor out of it by `..`.
    #[test]
    fn an_aria2_folder_inside_the_download_folders_only() {
        let root = if cfg!(windows) {
            std::path::Path::new(r"C:\Users\a\Downloads")
        } else {
            std::path::Path::new("/home/a/Downloads")
        };
        assert!(folder_within(root, root));
        assert!(folder_within(&root.join("Music").join("Albums"), root));
        assert!(!folder_within(
            &root.with_file_name("Downloads2").join("x"),
            root
        ));
        assert!(!folder_within(root.parent().unwrap(), root));
        if cfg!(windows) {
            assert!(folder_within(
                std::path::Path::new(r"c:\users\A\downloads\Video"),
                root
            ));
        }
    }

    /// A player's file the browser named after the page's title is named as a video is: the
    /// site's name and the page's words off, in the type its name says; a plain download's name,
    /// or a video window's look-up, is left alone.
    #[test]
    fn a_players_file_is_named_after_its_title_made_nice() {
        let mut cmd = ipc::Command {
            url: Some("https://cdn.example/a/9f8e.mp3".into()),
            referer: Some("https://www.boomplay.com/artists/1".into()),
            name: Some("Search_ SAMBA LAZARO _ Boomplay Music.mp3".into()),
            video_title: Some("Search: SAMBA LAZARO | Boomplay Music".into()),
            ..Default::default()
        };
        name_by_title(&mut cmd);
        assert_eq!(cmd.name.as_deref(), Some("SAMBA LAZARO.mp3"));
        let mut plain = ipc::Command {
            url: Some("https://x.example/setup.exe".into()),
            name: Some("setup.exe".into()),
            ..Default::default()
        };
        name_by_title(&mut plain);
        assert_eq!(plain.name.as_deref(), Some("setup.exe"));
        let mut window = ipc::Command {
            name: Some("a.mp4".into()),
            video_title: Some("Talk | YouTube".into()),
            video_page: Some("https://www.youtube.com/watch?v=x".into()),
            ..Default::default()
        };
        name_by_title(&mut window);
        assert_eq!(window.name.as_deref(), Some("a.mp4"));
    }

    /// A Facebook video's file, named by the browser after its number: the page's title names
    /// it (a count of unread items and the site's name off); a title that is only the site's
    /// name leaves the browser's name as it was.
    #[test]
    fn a_numbered_file_takes_its_pages_title() {
        let fb = |title: &str| ipc::Command {
            url: Some("https://video.fbcdn.example/v/t42/1459196862990387_n.mp4?oh=1".into()),
            referer: Some("https://www.facebook.com/watch/?v=1459196862990387".into()),
            name: Some("1459196862990387.mp4".into()),
            video_title: Some(title.into()),
            ..Default::default()
        };
        let mut cmd = fb("(3) Sunset over the lake | Facebook");
        name_by_title(&mut cmd);
        assert_eq!(cmd.name.as_deref(), Some("Sunset over the lake.mp4"));
        for nothing in [
            "(3) Facebook",
            "Facebook",
            "1459196862990387",
            "videoplayback",
        ] {
            let mut cmd = fb(nothing);
            name_by_title(&mut cmd);
            assert_eq!(
                cmd.name.as_deref(),
                Some("1459196862990387.mp4"),
                "{nothing}"
            );
        }
    }
}
