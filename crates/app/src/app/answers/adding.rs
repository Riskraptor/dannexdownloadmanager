//! The windows that add downloads, answered: the duplicate question, the Link grabber, Add URL
//! (an address that is a magnet, a .torrent, a video's or a gallery's page goes to its own
//! window), Add Metalink, the gallery's, Download video, Batch download and Download File Info,
//! each with the next one that waited for it.

use super::*;

impl App {
    /// The duplicate question, the next one in turn.
    pub(super) fn duplicate_answer(&mut self, ctx: &egui::Context) {
        // The next question in turn; one about a download that has left the list meanwhile is
        // checked afresh instead (it may ask again, about another).
        while self.duplicate.is_none()
            && let Some((dup, pending, d)) = self.duplicates_waiting.pop_front()
        {
            if self.items.iter().any(|i| i.id == dup) {
                self.duplicate = Some((dup, pending, d));
            } else {
                self.duplicate_again(pending, ctx);
            }
        }
        if let Some((_, _, d)) = &mut self.duplicate {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.duplicate = None,
                Outcome::Done((choice, remember)) => {
                    // "Remember my choice": Options' answer from then on (no question).
                    if remember {
                        self.settings.duplicate_action = choice as u8;
                        self.dirty = true;
                    }
                    if let Some((dup, pending, _)) = self.duplicate.take() {
                        self.resolve_duplicate(dup, pending, choice, ctx);
                    }
                    // The ones waiting their turn go as it now says, unasked.
                    if remember {
                        for (_, pending, _) in std::mem::take(&mut self.duplicates_waiting) {
                            self.duplicate_again(pending, ctx);
                        }
                    }
                }
            }
        }
    }

    /// The Link grabber: its packages added.
    pub(super) fn grabber_answer(&mut self, ctx: &egui::Context) {
        if let Some(d) = &mut self.grabber {
            let out = d.show(ctx);
            // The page's own list asked for: Download video lists it; with nothing left to do
            // here, in this window's place.
            if let Some((list, idle)) = d.take_list_asked() {
                if idle {
                    self.grabber = None;
                }
                let url = list.url.clone();
                self.open_video_page(url, list.context());
                return;
            }
            let (close, picked) = match out {
                Outcome::Open => return self.grabber_asks(ctx),
                Outcome::Closed => (Vec::new(), None),
                Outcome::Done((start, mut picked)) => {
                    (std::mem::take(&mut picked.close), Some((start, picked)))
                }
            };
            if let Some(g) = self.grabber.take() {
                self.tabs_over(&g, close);
            }
            if let Some((start, picked)) = picked {
                self.add_grabbed(start, picked);
            }
        }
    }

    /// Add URL: the address goes to the window that takes it.
    pub(super) fn add_url_answer(&mut self, ctx: &egui::Context) {
        if let Some(d) = &mut self.add_url {
            let out = d.show(ctx, |url| self.settings.site_login(url));
            // Every address that goes on is remembered for the Address drop list (an eD2k link
            // as it was typed).
            if let Outcome::Done(new) = &out {
                let typed = d.address.trim().to_owned();
                let kept = if new.url.scheme() == "ed2k" {
                    typed.as_str()
                } else {
                    new.url.as_str()
                };
                crate::settings::remember(&mut self.settings.url_history, kept);
                self.dirty = true;
            }
            match out {
                Outcome::Open => {}
                // Subscribe: the address followed instead (its settings asked).
                Outcome::Closed => {
                    if let Some(address) = self.add_url.take().and_then(|d| d.subscribe_to) {
                        self.subs_open(Some(address));
                    }
                }
                // An eD2k link: a file's goes on as an address handed to DDM (Download File
                // Info, its name and size the link's); a server's or a server list's adds to
                // Options → eD2k.
                Outcome::Done(new) if new.url.scheme() == "ed2k" => {
                    let text = self
                        .add_url
                        .take()
                        .map(|d| d.address.trim().to_owned())
                        .unwrap_or_else(|| new.url.to_string());
                    let cmd = ipc::Command {
                        url: Some(text),
                        ..Default::default()
                    };
                    self.command_goes_on(cmd, None, ctx);
                }
                Outcome::Done(new) if new.url.scheme() == "magnet" => {
                    self.add_url = None;
                    self.open_torrent_dialog(Some(new.url.to_string()), ctx);
                }
                // A .torrent's address (#39): Add torrent fetches it and shows what it holds.
                Outcome::Done(new) if crate::torrents::is_torrent_url(&new.url, None, None) => {
                    self.add_url = None;
                    let parts = self.request_parts(
                        &new.url,
                        new.login.as_ref(),
                        &Default::default(),
                        false,
                    );
                    let remote = crate::torrents::Remote {
                        url: new.url.clone(),
                        parts,
                    };
                    self.open_torrent_dialog_with(Some(new.url.to_string()), Some(remote), ctx);
                }
                // A social site's post (Facebook, Instagram, X, TikTok…): every photo and video
                // in it, looked up first (one video then goes on to Download video, one photo to
                // Download File Info).
                Outcome::Done(new) if mdm_tools::post::looked_up_first(&new.url) => {
                    self.add_url = None;
                    self.open_post(new.url.to_string(), Default::default());
                }
                // A video's page, not a file (YouTube, Vimeo…), or a list of them (a channel):
                // the video window looks it up.
                Outcome::Done(new)
                    if mdm_tools::pages::is_video_page(&new.url)
                        || mdm_tools::lists::is_list_page(&new.url) =>
                {
                    self.add_url = None;
                    // After the one open, if one is (never in its place).
                    self.open_video_page(new.url.to_string(), Default::default());
                }
                // An image gallery's page (Wikimedia Commons, Flickr…): gallery-dl (#58).
                Outcome::Done(new) if mdm_tools::pages::is_gallery_page(&new.url) => {
                    self.add_url = None;
                    let dir = self
                        .settings
                        .category_dir(Category::General, &self.downloads);
                    self.gallery_dlg =
                        Some(crate::gallerydlg::GalleryDialog::new(dir, new.url.as_str()));
                }
                // A folder of files: Link grabber lists them to tick.
                Outcome::Done(new) if crate::grabber::is_folder(&new.url) => {
                    self.add_url = None;
                    let mut url = new.url;
                    // The login typed for it goes with each of its files' addresses.
                    if let Some((user, pass)) = new.login.filter(|_| mdm_engine::ftp::is_ftp(&url))
                    {
                        let _ = url.set_username(&user);
                        let _ = url.set_password(Some(&pass));
                    }
                    self.open_folder(&url, &Default::default());
                }
                Outcome::Done(new) => {
                    self.add_url = None;
                    self.add_url_goes_on(new, ctx);
                }
            }
        }
    }

    /// Add URL's address for a file: looked at first while a download waits for a new address
    /// (it may be that one's, refreshing.rs); else its duplicate check, then Download File Info.
    pub(in crate::app) fn add_url_goes_on(&mut self, new: dialogs::NewUrl, ctx: &egui::Context) {
        let url = new.url.clone();
        let again = || {
            refreshing::Then::AddUrl(dialogs::NewUrl {
                url: new.url.clone(),
                login: new.login.clone(),
            })
        };
        if self.refresh_takes(&url, None, again, "Add URL") {
            return;
        }
        if self.duplicate_gate(&url, None, || {
            Pending::Url(dialogs::NewUrl {
                url: new.url.clone(),
                login: new.login.clone(),
            })
        }) {
            self.open_file_info(new, Default::default(), ctx);
        }
    }

    /// Add Metalink, and the next Metalink that waited for it.
    pub(super) fn metalink_answer(&mut self, ctx: &egui::Context) {
        // The next Metalink handed over while Add Metalink was open, a frame after it closed (as
        // Add torrent's waiting torrents).
        if self.metalink_dlg.is_none() && !self.metalink_waiting.is_empty() {
            if std::mem::take(&mut self.metalink_closed) {
                ctx.request_repaint();
            } else if let Some(opened) = self.metalink_waiting.pop_front() {
                self.open_metalink(opened, ctx);
            }
        }
        if let Some(m) = &mut self.metalink_dlg {
            let out = m.show(ctx);
            if !matches!(out, Outcome::Open) {
                self.metalink_dlg = None;
                self.metalink_closed = true;
                ctx.request_repaint();
            }
            if let Outcome::Done(add) = out {
                self.add_metalink(add);
            }
        }
    }

    /// An image gallery's window (gallery-dl): its images added.
    pub(super) fn gallery_answer(&mut self, ctx: &egui::Context) {
        if let Some(g) = &mut self.gallery_dlg {
            match g.show(ctx, &self.rt) {
                Outcome::Open => {}
                Outcome::Closed => self.gallery_dlg = None,
                Outcome::Done(add) => {
                    self.gallery_dlg = None;
                    self.add_gallery(add);
                }
            }
        }
    }

    /// Download video, and the next video page that waited for it.
    pub(super) fn video_answer(&mut self, ctx: &egui::Context) {
        // The next video page handed over while Download video was open, a frame after it closed
        // (opened in the same frame, the closed window would only change its contents), as Add
        // torrent's waiting torrents.
        if self.video_dlg.is_none()
            && !(self.video_waiting.is_empty() && self.grabbed_videos.is_empty())
        {
            if std::mem::take(&mut self.video_closed) {
                ctx.request_repaint();
            } else if let Some((page, cmd, pick)) = self.video_waiting.pop_front() {
                let dlg = self.video_dialog(Some((&page, cmd)));
                self.video_dlg = Some(match pick {
                    Some(p) => dlg.chosen(*p),
                    None => dlg,
                });
            } else if let Some((videos, folder)) = self.grabbed_videos.pop_front() {
                self.video_dlg = Some(self.grabbed_dialog(videos, folder));
            }
        }
        let grabbed = self.grabbed_videos.iter().map(|(v, _)| v.videos.len());
        let behind = self.video_waiting.len() + grabbed.sum::<usize>();
        if let Some(v) = &mut self.video_dlg {
            v.set_behind(behind);
            match v.show(ctx, &self.rt) {
                Outcome::Open => {}
                Outcome::Closed => {
                    self.video_dlg = None;
                    self.video_closed = true;
                    ctx.request_repaint();
                }
                Outcome::Done(out) => {
                    self.video_closed = true;
                    ctx.request_repaint();
                    // Options' "Change folder for this category on last selected", which
                    // Download File Info follows through its box (#475): Music's for a
                    // sound-only choice (#611).
                    if self.settings.change_folder_on_last
                        && self.settings.keep_category_dir(
                            v.category(),
                            &v.save_folder(),
                            &self.downloads,
                        )
                    {
                        self.dirty = true;
                    }
                    self.video_dlg = None;
                    match out {
                        crate::videodlg::VideoOut::One(add) => {
                            self.add_video_checked(*add);
                        }
                        crate::videodlg::VideoOut::Many(add) => self.add_playlist(*add),
                    }
                }
            }
        }
    }

    /// Batch download: its addresses added.
    pub(super) fn batch_answer(&mut self, ctx: &egui::Context) {
        if let Some(b) = &mut self.batch {
            match b.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.batch = None,
                Outcome::Done(added) => {
                    self.batch = None;
                    self.add_batch(added);
                }
            }
        }
    }

    /// The Download File Info windows (and the downloads they started early), and the next
    /// downloads that waited for one to close.
    pub(super) fn file_info_answer(&mut self, ctx: &egui::Context) {
        let mut i = 0;
        while i < self.file_infos.len() {
            let mut fi = self.file_infos.remove(i);
            self.start_early(&mut fi);
            // The downloads waiting their turn behind this one (a browser selection's arrive
            // one by one): Cancel asks whether they are cancelled too (#394).
            fi.waiting = self.file_info_waiting.len();
            // The file it is downloading into already is no file in its way.
            fi.own = fi
                .early
                .and_then(|id| self.item(id))
                .map(|i| i.dest.clone());
            let out = fi.show(ctx, &mut self.icons);
            if std::mem::take(&mut fi.new_category) {
                self.category_for_file_info = Some(fi.slot);
                self.run(Cmd::AddCategory, None, ctx);
            }
            // The folder a download goes to is remembered for the Save As drop list.
            if matches!(out, Outcome::Done(_))
                && let Some(dir) = fi.dest().parent()
            {
                crate::settings::remember(
                    &mut self.settings.folder_history,
                    &dir.display().to_string(),
                );
                self.dirty = true;
            }
            if let Some(id) = fi.early {
                self.set_networks(id, fi.networks.as_ref());
            }
            // The address was edited after the early start, or "Download through" changed (#44):
            // that download is the old one's. It goes; the new one starts early in its turn
            // (start_early).
            if let Some(id) = fi.early
                && self
                    .item(id)
                    .is_some_and(|i| i.url != fi.url || i.direct != fi.direct)
            {
                self.stop(id);
                self.after_stop.push((id, None));
                self.held_finished.retain(|h| *h != id);
                fi.early = None;
            }
            match out {
                Outcome::Open => {
                    self.file_infos.insert(i, fi);
                    i += 1;
                }
                // The address was a Metalink of several files: Add Metalink lists them.
                Outcome::Closed if fi.handoff.is_some() => {
                    if let Some(opened) = fi.handoff.take() {
                        self.open_metalink(opened, ctx);
                    }
                }
                Outcome::Closed => {
                    if fi.cancel_all {
                        // #394: "Yes" to "Cancel them too?": the browser's links waiting
                        // behind this one are cancelled with it (the browser gave its own copy
                        // up, and Download File Info was their step).
                        self.file_info_waiting.clear();
                    }
                    // Cancel: the download started early goes with its files, never having
                    // been in the list (no row, no queue, nothing counted).
                    if let Some(id) = fi.early {
                        self.stop(id);
                        self.after_stop.push((id, None));
                        self.held_finished.retain(|h| *h != id);
                    }
                    // Its address is a web page: the links on it, to choose from.
                    if let Some(found) = fi.page_links.take() {
                        let source = fi.url.host_str().unwrap_or_default().to_owned();
                        self.show_import(found, source, false);
                    }
                }
                Outcome::Done(start) => match (fi.zip_pick.take(), fi.early) {
                    // Some of its files only: the archive that had started coming goes.
                    (Some(pick), early) => {
                        if let Some(id) = early {
                            self.stop(id);
                            self.after_stop.push((id, None));
                            self.held_finished.retain(|h| *h != id);
                        }
                        self.add_zip_pick(&fi, pick);
                    }
                    (None, Some(id)) => self.adopt_early(&fi, id, start),
                    (None, None) => self.add(&mut fi, start),
                },
            }
        }
        // The next downloads that waited for a Download File Info to close.
        while self.file_infos.len() < super::super::windows::MAX_FILE_INFOS
            && let Some((new, context, pick)) = self.file_info_waiting.pop_front()
        {
            self.open_file_info_with(new, context, pick, ctx);
        }
    }
}
