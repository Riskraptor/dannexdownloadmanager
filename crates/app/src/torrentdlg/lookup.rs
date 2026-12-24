//! A torrent looked up: the window opened, a magnet's file list asked of the swarm (what it
//! is doing and, after a while, what may be wrong, #92), the result shown and the files
//! chosen handed over.

use super::tree::build_tree;
use super::*;

/// How long a magnet's lookup goes on before it says what may be wrong (#92).
pub(super) const HINT_AFTER: u64 = 30;

/// What a magnet's lookup shows while it waits (#92): what is happening now, where the peers
/// came from, and after `HINT_AFTER` seconds, what may be wrong.
pub(super) fn lookup_lines(s: &LookupStatus, secs: u64) -> (String, String, Option<&'static str>) {
    use crate::i18n::{fmt, t, tn};
    let now = if s.connected > 0 {
        tn(
            s.connected as u64,
            // i18n: while a magnet link's file list is fetched; {n} = peers that answered
            "Connected to {n} peer, getting the file list...",
            "Connected to {n} peers, getting the file list...",
        )
    } else if s.peers > 0 {
        tn(
            s.peers as u64,
            // i18n: while a magnet link's file list is fetched; {n} = peers found so far (none answered yet)
            "Found {n} peer, connecting...",
            "Found {n} peers, connecting...",
        )
    } else {
        // i18n: while a magnet link's file list is fetched, before any peer is found
        t("Looking for peers...").to_owned()
    };
    // i18n: a number of peers (computers sharing a torrent), after where they came from
    let peers = |n: usize| tn(n as u64, "{n} peer", "{n} peers");
    let mut parts = vec![if s.trackers > 0 {
        fmt(
            &tn(
                s.trackers as u64,
                // i18n: where a magnet's peers came from: {n} = trackers asked; {peers} = "3 peers"
                "{n} tracker: {peers}",
                "{n} trackers: {peers}",
            ),
            &[("peers", &peers(s.from_trackers))],
        )
    } else {
        // i18n: the magnet link names no tracker (a server that lists a torrent's peers)
        t("No trackers").to_owned()
    }];
    parts.push(if s.dht {
        fmt(
            &tn(
                s.dht_nodes as u64,
                // i18n: where a magnet's peers came from: the DHT; {n} = the computers it knows now; {peers} = "3 peers"
                "DHT, {n} node: {peers}",
                "DHT, {n} nodes: {peers}",
            ),
            &[("peers", &peers(s.from_dht))],
        )
    } else {
        // i18n: the DHT (finding peers without trackers) is turned off in Torrent settings
        t("DHT off").to_owned()
    });
    if s.from_lsd > 0 {
        parts.push(fmt(
            // i18n: where a magnet's peers came from: computers on your own network; {peers} = "3 peers"
            t("Local network: {peers}"),
            &[("peers", &peers(s.from_lsd))],
        ));
    }
    // Torrent settings' "Also ask torrent cache websites": asked too, alongside the peers.
    match s.cache {
        CacheAsk::Off => {}
        // i18n: a magnet link's lookup: torrent cache websites (sites that keep torrents' files) are asked for its file list
        CacheAsk::Asking => parts.push(t("Cache websites: asking...").to_owned()),
        // i18n: a magnet link's lookup: no torrent cache website had its file list (the peers are still asked)
        CacheAsk::NotThere => parts.push(t("Cache websites: not there").to_owned()),
    }
    let sources = parts.join("   ·   ");
    let hint = if secs < HINT_AFTER {
        None
    } else if s.connected > 0 {
        // A peer that has the file list sends it in a second or two: those that answered and
        // still haven't don't have it (a peer still getting it, or one answering any torrent).
        // i18n: a magnet link's lookup, after 30 seconds: peers answered but none sent the file list
        Some(t(
            "The peers that answered haven't sent the file list: they may not have it yet. Few people may share this torrent.",
        ))
    } else if s.peers > 0 {
        // i18n: a magnet link's lookup, after 30 seconds: peers are known but none answered
        Some(t(
            "Peers were found, but none answered yet. A firewall or a VPN may be blocking the connections.",
        ))
    } else if !s.dht && s.trackers == 0 {
        // i18n: a magnet link's lookup, after 30 seconds: it can't find any peer at all
        Some(t(
            "This magnet link names no trackers and the DHT is off, so no peer can be found.",
        ))
    } else if s.dht && s.dht_nodes == 0 {
        // i18n: a magnet link's lookup, after 30 seconds: the DHT got no answer from anyone
        Some(t(
            "The DHT reached no one. A firewall, a VPN or the network may be blocking UDP, which the DHT and most trackers use.",
        ))
    } else {
        // i18n: a magnet link's lookup, after 30 seconds without a peer
        Some(t(
            "No peers yet. Few people may share this torrent, or a firewall, a VPN or the network may be blocking BitTorrent.",
        ))
    };
    (now, sources, hint)
}

/// What a magnet's lookup that ran out of time shows (`TorrentDialog::ended`): what it found,
/// where from, and what may be wrong.
pub(super) fn ended_lines(s: &LookupStatus) -> (String, String, Option<&'static str>) {
    use crate::i18n::{t, tn};
    let (_, sources, hint) = lookup_lines(s, HINT_AFTER);
    let (found, hint) = if s.connected > 0 {
        (
            tn(
                s.connected as u64,
                // i18n: a magnet link's lookup ran out of time; {n} = peers that answered
                "{n} peer answered, but it didn't send the file list.",
                "{n} peers answered, but none sent the file list.",
            ),
            // i18n: a magnet link's lookup ran out of time: the peers that answered had no file list
            Some(t(
                "The peers that answered may not have the file list yet. Look up again later, when more people share this torrent.",
            )),
        )
    } else if s.peers > 0 {
        (
            tn(
                s.peers as u64,
                // i18n: a magnet link's lookup ran out of time; {n} = peers found
                "{n} peer was found, but it didn't answer.",
                "{n} peers were found, but none answered.",
            ),
            // i18n: a magnet link's lookup ran out of time: peers were found, but none answered
            Some(t(
                "A firewall, a VPN or the network may be blocking the connections to peers. Look up again later: other peers may answer then.",
            )),
        )
    } else {
        // i18n: a magnet link's lookup ran out of time without finding any peer
        (t("No peers were found.").to_owned(), hint)
    };
    (found, sources, hint)
}

/// A torrent as it is asked for, before its file list is known.
pub enum Sought {
    /// A magnet link, or a .torrent's bytes.
    Here(Source),
    /// A .torrent on the web.
    Web(Box<crate::torrents::Remote>),
    /// A .torrent file.
    File(PathBuf),
}

impl Sought {
    /// What `text` names: a magnet link, a web address (asked for with `remote`'s request when it
    /// is that one, else as DDM's own downloads are, #39) or a file.
    pub fn of(text: &str, remote: Option<&crate::torrents::Remote>) -> Sought {
        let text = text.trim();
        if let Some(magnet) = Source::magnet(text) {
            return Sought::Here(magnet);
        }
        let web = url::Url::parse(text)
            .ok()
            .filter(|u| matches!(u.scheme(), "http" | "https"));
        match web {
            Some(url) => Sought::Web(Box::new(match remote.filter(|r| r.url == url) {
                Some(r) => r.clone(),
                None => crate::torrents::Remote {
                    url,
                    parts: crate::app::RequestParts {
                        headers: Default::default(),
                        opts: crate::settings::own_net(),
                    },
                },
            })),
            None => Sought::File(text.trim_matches('"').into()),
        }
    }

    pub fn is_magnet(&self) -> bool {
        matches!(self, Sought::Here(Source::Magnet(_)))
    }

    /// The magnet link or the .torrent's bytes; or why there are none, in words.
    pub async fn read(self) -> Result<Source, String> {
        let path = match self {
            Sought::Here(source) => return Ok(source),
            Sought::Web(remote) => {
                return crate::torrents::fetch_torrent(*remote)
                    .await
                    .map(Source::File);
            }
            Sought::File(path) => path,
        };
        // At most mdm_torrent::MAX_TORRENT_FILE (#40): a bigger file isn't a torrent.
        match crate::launch::blocking_here(move || mdm_torrent::read_file(&path)).await {
            Ok(Ok(bytes)) => Ok(Source::File(bytes)),
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::InvalidData => Err(
                crate::errors::torrent(&mdm_torrent::TorrentError::NotATorrent),
            ),
            _ => Err(crate::i18n::t("Enter a magnet link or choose a .torrent file").to_owned()),
        }
    }
}

impl TorrentDialog {
    /// The magnet link, .torrent path or address in its box.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The torrent, once read (#44: the debrid service is asked about it then, so Download Now
    /// has the answer already).
    pub fn meta(&self) -> Option<&Meta> {
        self.meta.as_ref()
    }

    /// Watch now, pressed by itself once the torrent's files are there (torrent search's Watch
    /// now); a torrent with nothing to play stays open for the person to choose.
    pub fn watch_when_ready(&mut self) {
        self.watch_ready = true;
    }

    /// The torrent asked for with Watch now, when the list has it already.
    pub fn take_here(&mut self) -> Option<String> {
        self.here.take()
    }

    /// `source`: a magnet link, a .torrent path or a .torrent's web address (`remote`: how to
    /// ask for it) to look up at once, or None (the clipboard's magnet, if any, is offered and
    /// looked up on the frame it comes: the clipboard is read off the window's thread).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        source: Option<String>,
        remote: Option<crate::torrents::Remote>,
        host: Host,
        known: HashSet<String>,
        downloads: PathBuf,
        category_dirs: Vec<(String, String)>,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
    ) -> Self {
        let clip = if source.is_none() {
            crate::clipboard::Prefill::ask()
        } else {
            Default::default()
        };
        let source = source.unwrap_or_default();
        let folder = category_folder(Category::Torrents, &downloads, &category_dirs);
        let mut d = TorrentDialog {
            source,
            folder: folder.display().to_string(),
            folder_edited: false,
            downloads,
            category_dirs,
            known,
            here: None,
            series: None,
            host,
            lookup: None,
            lookup_task: None,
            started: None,
            progress: None,
            ended: None,
            meta: None,
            chosen: Vec::new(),
            contents: Contents::default(),
            quick: false,
            rows: Default::default(),
            tree: Vec::new(),
            open: Vec::new(),
            find: Default::default(),
            error: None,
            from_magnet: false,
            focused: false,
            start_now: None,
            in_order: false,
            asking: Default::default(),
            asking_files: Default::default(),
            remote,
            clip,
            space: Default::default(),
            watch_ready: false,
            one_copy: false,
            skip: String::new(),
            name: Default::default(),
            others: 0,
            same: false,
            more_files: Vec::new(),
            more_trackers: None,
            card: None,
        };
        if !d.source.is_empty() {
            d.look_up(rt, ctx);
        } else {
            // The session starts now, while a magnet link is pasted: its DHT finds its nodes
            // meanwhile, and Look up asks peers at once instead of after the session's start.
            let (host, known) = (d.host.clone(), d.known.clone());
            rt.spawn(async move {
                let _ = host.session(known).await;
            });
        }
        d
    }

    /// A sample magnet link being looked up, never answered (`/show torrent-looking`: the
    /// file list to come, as bones, in the screenshots; nothing asked of the network).
    pub fn show_sample_looking(&mut self) {
        self.source = "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10".into();
        self.from_magnet = true;
        self.lookup = Some(Default::default());
        self.progress = Some(Arc::new(Lookup::default()));
        self.started = Some(Instant::now());
    }

    /// The clipboard's magnet link in the box, when it holds one and the box is still empty
    /// (nothing typed meanwhile); whether it was put there (and is to be looked up).
    pub(super) fn fill_from_clipboard(&mut self, clip: &str) -> bool {
        let fill = self.source.is_empty() && Source::magnet(clip).is_some();
        if fill {
            clip.trim().clone_into(&mut self.source);
        }
        fill
    }

    pub(super) fn look_up(&mut self, rt: &tokio::runtime::Handle, ctx: &egui::Context) {
        // An info hash alone: the magnet link it stands for, in the box too.
        if let Some(Source::Magnet(link)) = Source::typed(&self.source)
            && link != self.source.trim()
        {
            self.source = link;
        }
        let text = self.source.trim().to_owned();
        let sought = Sought::of(&text, self.remote.as_ref());
        self.from_magnet = sought.is_magnet();
        let slot: Slot = Arc::new(Mutex::new(None));
        let progress = Arc::new(Lookup::default());
        let (out, host, known, ctx, watch) = (
            slot.clone(),
            self.host.clone(),
            self.known.clone(),
            ctx.clone(),
            progress.clone(),
        );
        let task = rt.spawn(async move {
            // A .torrent file is read here too, off the window's thread (a path on a slow share
            // froze every window).
            let src = match sought.read().await {
                Ok(src) => src,
                Err(e) => {
                    *out.lock().unwrap() = Some(Err((e, false)));
                    ctx.request_repaint();
                    return;
                }
            };
            let res = host
                .metadata(known, &src, METADATA_WAIT, Some(&watch))
                .await;
            *out.lock().unwrap() = Some(res);
            ctx.request_repaint();
        });
        self.lookup = Some(slot);
        self.lookup_task = Some(task);
        self.started = Some(Instant::now());
        self.progress = Some(progress);
        self.ended = None;
        self.meta = None;
        self.card = None;
        self.rows = Default::default();
        self.error = None;
    }

    /// The names left unticked when its files come (`Settings::torrent_skip`).
    pub fn leave_out(&mut self, names: &str) {
        self.skip = names.to_owned();
    }

    /// The new trackers a torrent of the list is to be given, once: its hash, and them.
    pub fn take_trackers(&mut self) -> Option<(String, Vec<String>)> {
        self.more_trackers.take()
    }

    /// The look-up's answer: the torrent's files, ticked, or what went wrong.
    pub(super) fn answered(&mut self, res: Result<Meta, (String, bool)>) {
        self.lookup = None;
        self.started = None;
        match res {
            Ok(meta) if self.known.contains(&meta.info_hash) => {
                if self.watch_ready {
                    self.here = Some(meta.info_hash.clone());
                }
                let fresh = crate::torrents::new_trackers(&meta);
                self.error = Some(if fresh.is_empty() {
                    crate::i18n::t("This torrent is already in the download list").into()
                } else {
                    let n = fresh.len() as u64;
                    self.more_trackers = Some((meta.info_hash.clone(), fresh));
                    crate::i18n::tn(
                        n,
                        // i18n: Add torrent, of a torrent the list has: this copy of it names {n} trackers the list's didn't have; they were added to it
                        "This torrent is already in the download list. {n} new tracker was added to it.",
                        "This torrent is already in the download list. {n} new trackers were added to it.",
                    )
                });
            }
            Ok(meta) => {
                // A magnet link's own choice (`so=`, BEP 53), else every file.
                self.chosen = match &meta.selected {
                    Some(sel) => {
                        let mut on = vec![false; meta.files.len()];
                        for i in sel {
                            if let Some(c) = on.get_mut(*i) {
                                *c = !meta.files[*i].padding;
                            }
                        }
                        on
                    }
                    None => {
                        let out = mdm_torrent::find::left_out(&self.skip, &meta.files);
                        let mut on: Vec<bool> = meta.files.iter().map(|f| !f.padding).collect();
                        for i in out.into_iter().flatten() {
                            on[i] = false;
                        }
                        on
                    }
                };
                self.contents = media::contents(&meta.files);
                self.quick = false;
                self.tree = build_tree(&meta);
                self.find.clear();
                // Open the first two levels; deeper folders start closed.
                self.open = self.tree.iter().map(|n| n.depth < 2).collect();
                if !self.folder_edited {
                    let dir =
                        category_folder(category_of(&meta), &self.downloads, &self.category_dirs);
                    self.folder = dir.display().to_string();
                }
                self.know(&meta);
                self.name = super::naming::Name::of(&meta);
                self.meta = Some(meta);
                if self.one_copy {
                    self.tick_copy();
                }
            }
            Err((e, late)) => {
                self.error = Some(e);
                self.ended = late
                    .then(|| self.progress.as_ref().map(|p| p.status()))
                    .flatten();
            }
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        rt: &tokio::runtime::Handle,
        films: &mut crate::films::FilmSettings,
        later: &mut crate::movies::Later,
    ) -> Outcome<TorrentAdd> {
        if let Some(clip) = self.clip.take()
            && self.fill_from_clipboard(&clip)
        {
            self.look_up(rt, ctx);
        }
        let looked = self.lookup.as_ref().and_then(|s| s.lock().unwrap().take());
        if let Some(res) = looked {
            self.answered(res);
        }
        let out = window(
            ctx,
            "add-torrent",
            "Add torrent",
            [self.width(ctx), self.height()],
            false,
            winui::BG(),
            |ui, o| {
                self.film(ui, o, films, later);
                self.body(ui, o, rt)
            },
        );
        let folder = crate::dialogs::resolve_path(&self.folder);
        let out = crate::dialogs::ensure_folder(ctx, &mut self.asking, out, &folder);
        // Then: files of the torrent's names already there would be written into (#40).
        // Looked for off the window's thread (#743), with what the torrent holds as it is now.
        let meta = &self.meta;
        let out =
            crate::dialogs::ensure_files_free(ctx, &mut self.asking_files, out, &folder, || {
                let (meta, there) = (meta.clone(), folder.clone());
                move || meta.map_or_else(Vec::new, |m| m.existing_in(&there))
            });
        match out {
            Outcome::Open => Outcome::Open,
            Outcome::Closed => Outcome::Closed,
            Outcome::Done(()) => self.add().map_or(Outcome::Closed, Outcome::Done),
        }
    }

    /// What the window's choices add (the torrent goes with it).
    pub(super) fn add(&mut self) -> Option<TorrentAdd> {
        let meta = self.meta.take()?;
        let all = self
            .chosen
            .iter()
            .zip(&meta.files)
            .all(|(c, f)| *c || f.padding);
        let files = (!all).then(|| {
            self.chosen
                .iter()
                .enumerate()
                .filter(|(_, c)| **c)
                .map(|(i, _)| i)
                .collect()
        });
        Some(TorrentAdd {
            category: category_of(&meta),
            meta,
            dir: crate::dialogs::resolve_path(&self.folder),
            files,
            start_now: self.start_now.unwrap_or(true),
            from_magnet: self.from_magnet,
            in_order: self.in_order,
            queue: None,
            quiet: false,
            name: self.name.chosen(),
        })
    }
}
