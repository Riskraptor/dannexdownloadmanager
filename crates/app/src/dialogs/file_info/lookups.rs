//! The address looked up: probed again as it will be downloaded (through a debrid account, after
//! an edit), a Metalink read and its choice applied.

use super::*;

/// Something asked of a server beside the window: where its answer lands. Dropped (the dialog
/// closed, another address asked), it is asked no further.
pub(in crate::dialogs) struct Asking<T> {
    slot: Arc<Mutex<Option<T>>>,
    task: Option<tokio::task::AbortHandle>,
}

impl<T> Default for Asking<T> {
    fn default() -> Self {
        Asking {
            slot: Default::default(),
            task: None,
        }
    }
}

impl<T> Drop for Asking<T> {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
    }
}

impl<T: Send + 'static> Asking<T> {
    /// `ask` run on `rt`; the window is drawn again once its answer is there.
    pub(in crate::dialogs) fn start(
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        ask: impl std::future::Future<Output = T> + Send + 'static,
    ) -> Self {
        let slot = Arc::new(Mutex::new(None));
        let (out, ctx) = (slot.clone(), ctx.clone());
        let task = rt.spawn(async move {
            let answer = ask.await;
            *out.lock().unwrap() = Some(answer);
            ctx.request_repaint();
            // In the window at once, the main window in the notification area too (#3).
            crate::starttime::nudge();
        });
        Asking {
            slot,
            task: Some(task.abort_handle()),
        }
    }

    /// Its answer, once it has come; given once.
    pub(in crate::dialogs) fn take(&self) -> Option<T> {
        self.slot.lock().unwrap().take()
    }
}

impl FileInfo {
    /// The network adapter changed while the dialog is open (`App::route_changed`): the download
    /// goes through it as it is now, and what came over the one before is let go: the look's open
    /// answer closed, a look under way ended and asked again (one that couldn't reach the server
    /// too). A name and size already known stay, the browser's own among them.
    pub(crate) fn follow_adapter(&mut self, route: &mdm_engine::Route, ctx: &egui::Context) {
        if self.request.opts.route == *route {
            return;
        }
        self.request.opts.route = route.clone();
        self.kept = None;
        if self.metalink.is_some() || self.metalink_error.take().is_some() {
            self.info = None;
            self.metalink = Some(start_metalink(&self.rt, ctx, &self.url, &self.request));
        } else if !self.probed() {
            self.info = None;
            self.probe = start_probe(&self.rt, ctx, &self.url, &self.request);
        }
        if self.preview.as_ref().is_some_and(Preview::waits) {
            self.preview = None;
            self.open_preview(ctx);
        }
    }

    /// Takes the look-up's answer once it has come: its size and the rest, and its name for
    /// Save As unless a name was chosen (typed, or given with the address: `edited`).
    pub(in crate::dialogs) fn follow_probe(&mut self) {
        if self.info.is_some() {
            return;
        }
        let Some(res) = self.probe.take() else {
            return;
        };
        let res = res.map(|(pi, kept)| {
            self.kept = kept;
            pi
        });
        tracing::info!(
            "start time: Download File Info: the address answered in {} ms ({})",
            crate::starttime::ms(self.opened),
            match &res {
                Ok(pi) if pi.size.is_some() => "its size known",
                Ok(_) => "no size",
                Err(_) => "an error",
            }
        );
        if let (Ok(pi), false) = (&res, self.edited) {
            let (category, dir) = self.place_of(&pi.file_name);
            self.category = category;
            self.save_as = self.place.name_in(&dir, &pi.file_name);
        }
        self.info = Some(res);
    }

    /// Look the address up again as it will now be downloaded: through the debrid account
    /// or directly (#44), its name and size can differ.
    pub(in crate::dialogs) fn look_again(&mut self, ctx: &egui::Context) {
        self.request.opts.unlocker = self.route.unlocker(&self.url, self.direct);
        self.through = self.route.through(&self.url);
        self.probe = start_probe(&self.rt, ctx, &self.url, &self.request);
        self.info = None;
        self.page = None;
        // The old way's answer is closed.
        self.kept = None;
    }

    /// Preview: the archive's list of files asked of the server where the look found the file
    /// (after its redirects), with the download's own request. The browser's cookie and a login
    /// go only to the address's own site.
    pub(in crate::dialogs) fn open_preview(&mut self, ctx: &egui::Context) {
        let at = match &self.info {
            Some(Ok(pi)) => pi.final_url.clone(),
            _ => self.url.clone(),
        };
        let mut request = self.request.clone();
        if at.origin() != self.url.origin() {
            request.headers.remove(reqwest::header::COOKIE);
            request.headers.remove(reqwest::header::AUTHORIZATION);
        }
        let name = Path::new(&self.save_as)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Pressed again: the window comes back to the front with its list.
        if self.preview.is_some() {
            raise(ctx, dialog_viewport(&preview_id(self.slot)));
            return;
        }
        self.preview = Some(Preview::start(
            &self.rt,
            ctx,
            &at,
            &request,
            &name,
            preview_id(self.slot),
        ));
    }

    /// Takes a completed Metalink read. One file: its first source is this dialog's address,
    /// looked up as any address is, the others its mirrors, its hashes checked. Several: they
    /// go to Add Metalink (`handoff`; the app closes this dialog and opens that window).
    pub(in crate::dialogs) fn follow_metalink(&mut self, ctx: &egui::Context) {
        let Some(look) = &self.metalink else { return };
        let Some(result) = look.take() else {
            return;
        };
        self.metalink = None;
        match result {
            Ok(manifest) if manifest.files.len() > 1 => {
                self.handoff = Some(crate::metalinkdlg::Opened {
                    manifest,
                    origin: self.url.to_string(),
                });
            }
            Ok(mut manifest) => {
                let file = manifest.files.remove(0);
                let pick =
                    crate::metalinkdlg::Pick::of(&file, crate::regional::country().as_deref());
                self.apply_metalink(pick, ctx);
            }
            Err(error) => {
                self.metalink_error = Some(error.clone());
                self.info = Some(Err(error));
            }
        }
    }

    /// The one file of a Metalink (`pick`, its sources in the order to use them) is what this
    /// dialog downloads: from its first source, the others its mirrors, its hashes checked, and
    /// looked up as any address is. Browser credentials deliberately do not cross from the
    /// descriptor to a potentially unrelated mirror.
    pub fn apply_metalink(&mut self, pick: crate::metalinkdlg::Pick, ctx: &egui::Context) {
        let Some(primary) = pick.urls.first().cloned() else {
            return;
        };
        self.mirrors = pick.urls[1..].to_vec();
        self.checksum = pick.checksum;
        self.pieces = pick.pieces;
        self.url = primary.clone();
        self.url_text = primary.to_string();
        self.url_bad = false;
        self.metalink_error = None;
        self.kept = None;
        self.info = None;
        // A manifest's mirrors are independently chosen locations, not a redirect from the
        // browser page that supplied the descriptor. Never leak its cookies, form body or HTTP
        // authorization to them.
        self.context.cookies = None;
        self.context.referer = None;
        self.context.name = None;
        self.context.size = None;
        self.context.mime = None;
        self.context.final_url = None;
        self.context.post = None;
        self.context.post_type = None;
        self.request.headers = Default::default();
        self.request.opts.unlocker = None;
        self.request.opts.browser_final = None;
        self.request.opts.post = None;
        self.request.opts.expected_type = None;
        self.request.opts.mirrors = self.mirrors.clone();
        self.request.opts.checksum = self.checksum.clone();
        self.request.opts.pieces = self.pieces.clone().map(Arc::new);
        // Metalink locations are direct file URLs; an account that happens to recognise the
        // descriptor's host must not replace them with a different download.
        self.direct = true;
        self.through = None;
        let name = pick
            .path
            .file_name()
            .map(|n| mdm_engine::naming::sanitize(&n.to_string_lossy()))
            .unwrap_or_default();
        if !name.is_empty() && !self.edited {
            let (category, folder) = self.place_of(&name);
            self.category = category;
            self.save_as = self.place.name_in(&folder, &name);
        }
        self.probe = start_probe(&self.rt, ctx, &primary, &self.request);
    }

    /// The account that takes the address appeared or changed (the services' host lists are
    /// read when DDM starts, and Options may change them while the dialog is open): looked up
    /// again its way. A download the browser had started keeps the browser's answer, and goes
    /// directly unless the line is ticked.
    pub(in crate::dialogs) fn follow_route(&mut self, ctx: &egui::Context) {
        let through = self.route.through(&self.url);
        if through == self.through {
            return;
        }
        if self.direct {
            self.through = through;
        } else {
            self.look_again(ctx);
        }
    }

    /// The URL box changed: a new address DDM downloads is the one to download (looked up
    /// again; its file name too, unless Save As was edited); anything else holds Start and
    /// Later back.
    pub(in crate::dialogs) fn url_edited(&mut self, ctx: &egui::Context) {
        // An explicit edit wins over a Metalink read still finishing in the background.
        self.metalink = None;
        self.metalink_error = None;
        self.mirrors.clear();
        self.checksum = None;
        self.pieces = None;
        self.request.opts.mirrors.clear();
        self.request.opts.checksum = None;
        self.request.opts.pieces = None;
        match crate::model::parse_address(&self.url_text) {
            Ok(url) if mdm_engine::supported(&url) => {
                self.url_bad = false;
                if url == self.url {
                    return;
                }
                let from_browser = crate::debrid::browser_started(&self.context);
                if !self.edited {
                    let name = mdm_engine::naming::file_name(None, &url);
                    let (category, dir) = self.place_of(&name);
                    self.category = category;
                    self.save_as = self.place.name_in(&dir, &name);
                }
                // Another address: the browser's name, size and form are not its own, and on
                // another site neither are its cookies and page (never sent there).
                if url.origin() != self.url.origin() {
                    self.context.cookies = None;
                    self.context.referer = None;
                    self.request.headers.remove(reqwest::header::COOKIE);
                    self.request.headers.remove(reqwest::header::REFERER);
                }
                self.context.name = None;
                self.context.size = None;
                self.context.mime = None;
                self.context.final_url = None;
                self.context.post = None;
                self.context.post_type = None;
                self.request.opts.post = None;
                self.request.opts.browser_final = None;
                self.request.headers.remove(reqwest::header::CONTENT_TYPE);
                // Another address isn't the download the browser had started: it goes through
                // the debrid account that takes its host (#44), unless the user unticked it.
                if from_browser {
                    self.direct = false;
                }
                self.url = url;
                self.look_again(ctx);
            }
            _ => self.url_bad = true,
        }
    }
}

/// Look `url` up in the background (name, size) as the download will ask it (`request`), the
/// answer landing in the slot returned.
/// A look's result: what it learned, and its open answer when the download can read it.
pub(in crate::dialogs) type Probed = Result<(ProbeInfo, Option<mdm_engine::KeptAnswer>), String>;

/// A finished descriptor read, held for the interface thread to apply.
pub(in crate::dialogs) type MetalinkRead = Result<mdm_engine::metalink::Manifest, String>;

/// Reads one remote Metalink before Download File Info goes on with its file (one), or hands
/// its files to Add Metalink (several). Bounded before parsing (`MAX_MANIFEST`, also without a
/// `Content-Length`), through the same TLS, DNS and proxy route as downloads, with the
/// descriptor's own request (the browser's cookies); its errors in the interface language.
pub(in crate::dialogs) fn start_metalink(
    rt: &tokio::runtime::Handle,
    ctx: &egui::Context,
    url: &Url,
    request: &crate::app::RequestParts,
) -> Asking<MetalinkRead> {
    use mdm_engine::metalink::{MAX_MANIFEST, MetalinkError};
    let url = url.clone();
    let (headers, opts) = (request.headers.clone(), request.opts.clone());
    Asking::start(rt, ctx, async move {
        let net = |e: reqwest::Error| crate::errors::describe(&mdm_engine::Error::from(e));
        let too_large = || crate::metalinkdlg::describe(&MetalinkError::TooLarge);
        let client =
            mdm_engine::http_client(&opts, &url).map_err(|e| crate::errors::describe(&e))?;
        let mut response = client.get(url).headers(headers).send().await.map_err(net)?;
        if !response.status().is_success() {
            let status = mdm_engine::Error::Status(response.status());
            return Err(crate::errors::describe(&status));
        }
        if response.content_length().is_some_and(|n| n > MAX_MANIFEST) {
            return Err(too_large());
        }
        let source = response.url().clone();
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(net)? {
            bytes.extend_from_slice(&chunk);
            if bytes.len() as u64 > MAX_MANIFEST {
                return Err(too_large());
            }
        }
        mdm_engine::metalink::parse_bytes(&bytes, &source)
            .map_err(|e| crate::metalinkdlg::describe(&e))
    })
}

pub(in crate::dialogs) fn start_probe(
    rt: &tokio::runtime::Handle,
    ctx: &egui::Context,
    url: &Url,
    request: &crate::app::RequestParts,
) -> Asking<Probed> {
    let url = url.clone();
    let (headers, mut opts) = (request.headers.clone(), request.opts.clone());
    // A video stream's playlist is said, never sized as the file (the download goes on as a
    // video: `App::as_stream`).
    opts.streams = true;
    Asking::start(rt, ctx, async move {
        // In the interface language (the engine's own words are English).
        mdm_engine::probe_kept(url, headers, &opts)
            .await
            .map_err(|e| crate::errors::describe(&e))
    })
}
