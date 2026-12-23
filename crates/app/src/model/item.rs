//! One row of the download list (`Item`): what it keeps, what the list shows of it, and the
//! addresses it takes.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    /// Added with "Download Later", never started.
    Queued,
    Downloading,
    /// Stopped by the user; resumable from its state file.
    Stopped,
    Complete,
    Error,
}

/// One row of the download list. The persisted part is everything but `live`.
#[derive(Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub url: Url,
    pub file_name: String,
    pub dest: PathBuf,
    pub size: Option<u64>,
    /// `size` is an estimate (a video's chosen quality: a bitrate × its length, a conversion's),
    /// written as one ("~1.2 GB") until the download knows the real size (#2).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub size_approx: bool,
    pub downloaded: u64,
    pub status: Status,
    pub category: Category,
    pub description: String,
    pub last_try: Option<String>,
    pub error: Option<String>,
    pub resumable: Option<bool>,
    /// The hash the finished file must have (Verify checksum…; beyond IDM, D-015).
    #[serde(default)]
    pub checksum: Option<mdm_engine::verify::Hash>,
    /// Alternate, integrity-checked locations from a Metalink document.  The first source stays
    /// in `url` for compatibility with the list, command line and resume state.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mirrors: Vec<Url>,
    /// A Metalink's piece hashes (`mdm_engine::Options::pieces`): a bad piece of the finished
    /// file is downloaded again, not the whole file. Kept until the download is complete.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pieces: Option<mdm_engine::verify::Pieces>,
    /// What the safety checks found once it finished: its SHA-256, what its bytes say it is,
    /// VirusTotal's verdict (crate::safety; File Properties shows them).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety: Option<crate::safety::Facts>,
    /// When the download was added ("Added" column), as `Last Try Date` is written. Downloads
    /// added before the column existed have none.
    #[serde(default)]
    pub added: Option<String>,
    /// Its own speed limit, bytes/s (progress window → Speed Limiter, "Remember Speed Limiter
    /// settings for this file on download stop/resume"): used again whenever it starts.
    #[serde(default)]
    pub own_limit: Option<u64>,
    /// The internet connections it goes over (their ids, crate::networks), chosen as it was
    /// added or in its progress window; None: those ticked in Options.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub networks: Option<Vec<String>>,
    /// How many connections it may open, chosen for it alone (its progress window's Speed Limiter
    /// tab); None: what Options says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connections: Option<u32>,
    /// What the person changed in its request (File Properties → Request...).
    #[serde(default, skip_serializing_if = "OwnRequest::unsaved")]
    pub request: OwnRequest,
    /// A video from a page, downloaded by yt-dlp (its `url` is the page).
    #[serde(default)]
    pub video: Option<VideoSpec>,
    /// A torrent or magnet (M15): its `url` is a magnet link, `dest` its folder or one file.
    #[serde(default)]
    pub torrent: Option<crate::torrents::TorrentSpec>,
    /// An eD2k link's file (mdm-ed2k): its `url` is the link without its sources, this the whole
    /// link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ed2k: Option<crate::ed2k::Ed2kSpec>,
    /// An image gallery downloaded by gallery-dl (#58): its `url` is the gallery's page, `dest`
    /// the folder its files go into.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gallery: Option<GallerySpec>,
    /// Some of a ZIP's files, without the rest of it (Download File Info's Preview): its `url` is
    /// the archive's, `dest` the folder they go into, its size what they take in the archive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zip: Option<crate::zippick::ZipPick>,
    /// The event log: (unix seconds, what happened), oldest first, the last `LOG` entries.
    #[serde(default)]
    pub log: Vec<(i64, String)>,
    /// `file_name` is only the address's guess (nobody named it: no browser, no answer, no
    /// user): the download starts into its folder, under the name the server gives (its
    /// Content-Disposition), as a browser does (#28). Cleared once the file is made.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub name_from_url: bool,
    /// Its name was given without waiting for its folder to be looked at (Download File Info:
    /// a sleeping drive or a network folder can take seconds to answer, #743): nothing of its
    /// own is on the disk yet, and it starts under that name or the next free numbered one, as
    /// the engine finds as it starts (`Destination::Free`). Cleared once the file is made.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub number_at_start: bool,
    /// The Link grabber package it came in (#37): its archives are extracted together once
    /// every volume is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<PackageTag>,
    /// Where its server was, as its last run saw it (#140): Properties shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<crate::whereis::Seen>,
    /// Downloaded directly, never through a debrid account (#44): the user's choice (Download
    /// File Info, File Properties), or the browser had already started it (the host was sending
    /// the file). Kept, so a download goes the same way after a restart.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub direct: bool,
    /// A torrent through a debrid account (#44): its `url` is the magnet link, `dest` its folder
    /// (or its one file, once known).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteSpec>,
    /// Safe deferred main name chosen in the progress window: applied in place once the
    /// download reaches `Status::Complete`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rename_on_complete: Option<String>,
    /// True when a folder download's destination already held files before DDM added it, so
    /// folder-level deferred rename refuses to sweep untracked files along.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub preexisting_folder: bool,
    /// The site's bot check refused its last run, even asked the way a browser connects (#376):
    /// the progress window and the right-click menu offer "Download with the browser"
    /// (crate::handback). Set and cleared as each run ends; kept, so it is still offered after a
    /// restart, in the same browser.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_check: Option<crate::handback::BotCheck>,
    /// It finished, but its file can't be vouched for (the server never said how long it is, or
    /// sent a checksum that isn't the file's): the list and Download complete say so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doubt: Option<mdm_engine::Doubt>,
    /// Its last run ended on an expired link (crate::refresh::expired): the progress window
    /// and the error offer Refresh download address. Set and cleared as each run ends; kept, so
    /// it is still offered after a restart.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub link_expired: bool,
    /// Redownload of a finished download, under way: the finished file it replaces (its `dest`
    /// then). The new copy takes that file's place once it is whole (`mdm_engine::Options::
    /// replaces`), instead of a numbered name beside it; until then the old file stays, so a
    /// redownload that fails or is stopped loses nothing. Kept, so a resume after a restart
    /// still replaces it; cleared once complete. A row moved elsewhere meanwhile replaces
    /// nothing there (the engine replaces only this very path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<PathBuf>,
    /// Started early behind Download File Info (Options → Downloads → "Start downloading
    /// immediately while displaying Download File Info"), its answer not given yet: not in the
    /// list (no row, nothing counted, nothing it sets off as it ends) until Start Download or
    /// Download Later, and gone without a trace on Cancel ([`Item::listed`]). Never written to the
    /// list: only its files are (`store`'s `unanswered`), removed at the next start when DDM
    /// ended with the dialog open.
    #[serde(skip)]
    pub provisional: bool,
    #[serde(skip)]
    pub live: Option<Live>,
    /// The session's temporary view while a torrent is being checked; never saved.
    #[serde(skip)]
    pub torrent_check: Option<(u64, u64)>,
    /// It failed and starts again by itself then (autoresume.rs), and what it waits for.
    #[serde(skip)]
    pub retry: Option<(std::time::Instant, crate::autoresume::Why)>,
    /// The engine's last view of this download (segments, connections).
    #[serde(skip)]
    pub snap: Option<mdm_engine::Snapshot>,
    /// "Log in to the server" login; kept in memory only, never written to disk.
    #[serde(skip)]
    pub login: Option<(String, String)>,
    /// Request context from the browser (Referer, Cookie, User-Agent). Only its Referer is
    /// written with the list (as `referer`): File Properties shows it after a restart, and a
    /// resume sends it as the first run did. The cookies, the User-Agent and the rest stay in
    /// memory.
    #[serde(
        rename = "referer",
        default,
        with = "saved_referer",
        skip_serializing_if = "saved_referer::none"
    )]
    pub context: mdm_ipc::Command,
    /// The web page the download came from (File Properties' "The web page from which this file
    /// was obtained"): the browser's page for its download, the page a site grabber project
    /// found the link on. Set once as it is added, never edited (the Referer box changes what
    /// is sent, not where it came from). None for a link added by hand, and for a video or a
    /// gallery, whose page is their own address ([`Item::web_page`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// What the Download complete window says besides (a video's subtitles the site refused,
    /// #68), in the interface language; memory only.
    #[serde(skip)]
    pub notices: Vec<String>,
    /// A video chosen in the browser's quality menu: the menu's look-up, for its first run only
    /// (taken then); memory only, never written (its links are signed).
    #[serde(skip)]
    pub preloaded: Option<mdm_tools::video::Preloaded>,
    /// A stream DDM read itself (the quality menu's reading, or Download video's) and when, for
    /// its download's first run while fresh; memory only.
    #[serde(skip)]
    pub direct_read: Option<(std::sync::Arc<mdm_tools::direct::Read>, std::time::Instant)>,
    /// Finished video / subtitle / gallery paths waiting to be marked as downloaded from the
    /// web once any deferred rename in `App::poll` has moved them to their final names.
    #[serde(skip)]
    pub(crate) pending_mark: Option<PendingMark>,
    /// Files known to belong to a gallery, some of a ZIP's, or debrid folder download, kept across
    /// restarts so a requeued or resumed folder rename still checks for untracked files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) written_files: Option<Vec<PathBuf>>,
    /// The topmost folder DDM made for this download when it started (none were there), removed
    /// with it once empty when it is deleted or cancelled; never one it found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_dir: Option<PathBuf>,
    /// It finished, and its archive was tested and is damaged (Options → Archives).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub damaged: bool,
    /// The person stopped it (`App::stopped_by_hand`, as last saved).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_hand: bool,
    /// A finished download whose file is no longer on disk ("File missing"), as the last look
    /// off the window's thread found it; memory only.
    #[serde(skip)]
    pub missing: bool,
    /// Bytes that came over the network since the app last took them (its statistics and speed
    /// graphs, beyond IDM: `stats::take_reads`); memory only.
    #[serde(skip)]
    pub arrived: u64,
    /// Its time at work and what came in it, its runs added up (crate::desk::finish): how long it
    /// took and its average speed, in the list's columns and in Download complete.
    #[serde(default, skip_serializing_if = "crate::desk::finish::Spent::is_empty")]
    pub spent: crate::desk::finish::Spent,
    /// How long the finished file plays, in seconds, once the list's Length column asked
    /// (app/lengths.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_s: Option<u32>,
}

/// An item's request context as the list writes it: its Referer alone (`Item::context`), a
/// web address. Read back into an otherwise empty context.
mod saved_referer {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn none(c: &mdm_ipc::Command) -> bool {
        c.referer.as_deref().is_none_or(str::is_empty)
    }

    pub fn serialize<S: Serializer>(c: &mdm_ipc::Command, s: S) -> Result<S::Ok, S::Error> {
        match &c.referer {
            Some(r) => s.serialize_some(r),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<mdm_ipc::Command, D::Error> {
        let referer = Option::<String>::deserialize(d)?.filter(|r| super::web_address(r));
        Ok(mdm_ipc::Command {
            referer,
            ..Default::default()
        })
    }
}

/// Whether `s` is a web page's address (http or https): what a page or a Referer may be.
pub fn web_address(s: &str) -> bool {
    Url::parse(s.trim()).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
}

/// The page a download handed over with `context` came from: the one its tab showed, else its
/// Referer, which browsers often cut to the site's address (a refresh would look on its home page).
pub fn page_from(context: &mdm_ipc::Command) -> Option<String> {
    [&context.web_page, &context.referer]
        .into_iter()
        .flatten()
        .find(|p| web_address(p))
        .cloned()
}

/// Files saved by `yt-dlp` or `gallery-dl` waiting for Mark-of-the-Web after deferred rename.
#[derive(Clone, Debug)]
pub(crate) struct PendingMark {
    pub main_file: Option<PathBuf>,
    pub side_files: Vec<PathBuf>,
    pub gallery_files: Vec<PathBuf>,
    pub url: String,
    pub referer: Option<String>,
}

/// A Link grabber package, as each of its downloads keeps it (#37).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageTag {
    /// The same for every download of the package.
    pub id: u64,
    pub name: String,
    /// Extract its archives when they are all downloaded.
    pub extract: bool,
    /// Then move them to the Recycle Bin (the Trash).
    pub delete_after: bool,
    /// The archives' password, typed in Link grabber: memory only, never written to disk.
    #[serde(skip)]
    pub password: Option<String>,
}

impl Item {
    /// Add an app-side event (added, started, stopped …) to the log.
    pub fn note(&mut self, text: impl Into<String>) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        push_log(&mut self.log, now, text.into());
    }

    /// The last `n` log entries as tooltip lines ("14:02:11  Connected to …").
    pub fn log_lines(&self, n: usize) -> String {
        self.log
            .iter()
            .rev()
            .take(n)
            .rev()
            .map(|(at, text)| {
                // In the interface's way (English month names in every language before).
                // With the offset of now (crate::clock, #536).
                let t = crate::clock::local_at(*at)
                    .map(|t| when_text(t.naive_local()))
                    .unwrap_or_default();
                // A helper's words in DDM's name (mdm_tools::words), never its own.
                format!("{t}  {}", mdm_tools::words::own(text))
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// What tells where this row's files are (its place, its kind, the files it wrote), for a
    /// look at the disk on a thread other than the window's (#743): no live download, no log.
    pub fn place_copy(&self) -> Item {
        let mut c = Item::new(self.id, self.url.clone(), self.dest.clone(), self.category);
        c.file_name.clone_from(&self.file_name);
        c.status = self.status;
        c.downloaded = self.downloaded;
        c.video.clone_from(&self.video);
        c.torrent.clone_from(&self.torrent);
        c.ed2k.clone_from(&self.ed2k);
        c.gallery.clone_from(&self.gallery);
        c.zip.clone_from(&self.zip);
        c.remote.clone_from(&self.remote);
        c.preexisting_folder = self.preexisting_folder;
        c.written_files.clone_from(&self.written_files);
        c.made_dir.clone_from(&self.made_dir);
        c
    }

    /// A new, not yet started download (queued state, nothing on disk).
    pub fn new(id: u64, url: Url, dest: PathBuf, category: Category) -> Self {
        Item {
            id,
            url,
            file_name: dest
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            dest,
            size: None,
            size_approx: false,
            downloaded: 0,
            status: Status::Queued,
            category,
            description: String::new(),
            last_try: None,
            error: None,
            resumable: None,
            checksum: None,
            mirrors: Vec::new(),
            pieces: None,
            safety: None,
            added: Some(now_stamp()),
            own_limit: None,
            networks: None,
            connections: None,
            request: OwnRequest::default(),
            video: None,
            torrent: None,
            ed2k: None,
            gallery: None,
            zip: None,
            log: Vec::new(),
            name_from_url: false,
            number_at_start: false,
            package: None,
            server: None,
            direct: false,
            remote: None,
            rename_on_complete: None,
            preexisting_folder: false,
            bot_check: None,
            doubt: None,
            link_expired: false,
            replaces: None,
            provisional: false,
            live: None,
            torrent_check: None,
            retry: None,
            snap: None,
            login: None,
            context: Default::default(),
            page: None,
            notices: Vec::new(),
            preloaded: None,
            direct_read: None,
            pending_mark: None,
            written_files: None,
            made_dir: None,
            damaged: false,
            by_hand: false,
            missing: false,
            arrived: 0,
            spent: Default::default(),
            length_s: None,
        }
    }

    /// Whether its address is the web page of a video or a gallery, where DDM finds what to
    /// download; not a stream's that DDM reads itself (`VideoSpec::direct`), unless Refresh
    /// download address gave it the page it plays on.
    fn at_its_page(&self) -> bool {
        let here = self.url.as_str();
        self.gallery.is_some()
            || self.video.as_ref().is_some_and(|v| {
                v.direct
                    .as_deref()
                    .is_none_or(|d| d != here && !crate::videolookup::stream_address(here))
            })
    }

    /// Where its file comes from, as DDM's windows show it ("Address"): a video's stream, as its
    /// last run found it on its page (the page until one has; its sound's own stream isn't
    /// named), an eD2k file's whole link (its address can't hold one), else its address.
    pub fn file_address(&self) -> String {
        if let Some(e) = &self.ed2k {
            return e.link.clone();
        }
        self.video
            .as_ref()
            .filter(|_| self.at_its_page())
            .and_then(|v| {
                // The manifest the streams were read from, when there is one: DASH's are pieces.
                let from = v
                    .saved
                    .as_ref()
                    .and_then(|s| s.manifest.as_ref().or(s.streams.first().map(|s| &s.url)));
                from.map(Url::to_string).or_else(|| v.direct.clone())
            })
            .unwrap_or_else(|| self.url.to_string())
    }

    /// The web page this download came from (File Properties): a video's or a gallery's own
    /// page (its address, the page yt-dlp or gallery-dl reads); else the page it was added from
    /// ([`Item::page`]), or for a list saved before that was kept, the Referer it was sent with.
    /// None for a link added by hand (or a torrent or an eD2k file, which come from no page).
    pub fn web_page(&self) -> Option<String> {
        if self.at_its_page() {
            return Some(self.url.to_string());
        }
        if self.torrent.is_some() || self.remote.is_some() || self.ed2k.is_some() {
            return self.page.clone();
        }
        self.page
            .clone()
            .or_else(|| self.context.referer.clone())
            .filter(|p| web_address(p))
    }

    /// In the list: shown, counted and acted on as the user's download. Not one started early
    /// behind Download File Info whose answer hasn't come ([`Item::provisional`]).
    pub fn listed(&self) -> bool {
        !self.provisional
    }

    /// A torrent opened with Watch now and not saved: it is cleared away again by itself.
    pub fn only_watched(&self) -> bool {
        self.torrent
            .as_ref()
            .is_some_and(|t| crate::app::player::watch::unsaved(&t.hash))
    }

    /// This row's resume state is at its place. `downloaded` can't say: after a crash the list
    /// holds what it held at its last save, often nothing.
    pub fn owns_resume_state(&self) -> bool {
        // An eD2k download's state is its own kind, of its file's hash and size.
        if let Some(link) = self.ed2k.as_ref().and_then(|e| e.file_link()) {
            return mdm_ed2k::saved_progress(&self.dest, &link).is_some();
        }
        let state = mdm_engine::state::state_path(&self.dest);
        mdm_engine::state::ResumeState::load(&state).is_ok_and(|s| s.url == self.url)
    }

    /// Whether this row has its place on the disk: running, part-way (its pieces and resume
    /// state are there), or finished with the file still there. A row not started yet holds
    /// nothing: several may wait under one name, and the first to start keeps it.
    pub fn holds_place(&self) -> bool {
        self.live.is_some()
            || if self.status == Status::Complete {
                self.dest.exists()
            } else {
                self.downloaded > 0 || self.owns_resume_state()
            }
    }

    /// Why yt-dlp downloads this running video itself (#769), once it has found out: DDM's engine
    /// downloads every other one.
    pub fn video_helper(&self) -> Option<mdm_tools::streams::Helper> {
        match &self.live {
            Some(Live {
                dl: Job::Video { job, .. },
                ..
            }) => job.helper(),
            _ => None,
        }
    }

    /// How long the site has this running video wait before it gives it out (none: not at all).
    pub fn video_waits_for(&self) -> Option<std::time::Duration> {
        match &self.live {
            Some(Live {
                dl: Job::Video { job, .. },
                ..
            }) => job.waits_for(),
            _ => None,
        }
    }

    /// A live broadcast this download records: for how long so far (none for any other, and
    /// once it is being kept).
    pub fn recording_for(&self) -> Option<std::time::Duration> {
        match &self.live {
            Some(Live {
                dl: Job::Video { job, .. },
                ..
            }) => job.recording_for(),
            _ => None,
        }
    }

    /// It downloads a file whose end isn't known (the server gave no length; a radio station's
    /// has none): what has come can be kept as the file.
    pub fn has_no_end(&self) -> bool {
        let file = matches!(&self.live, Some(l) if matches!(l.dl, Job::File(_)));
        file && self.status == Status::Downloading && self.size.is_none() && self.downloaded > 0
    }

    /// It saves its files into a folder of its own ([`Item::dest`]), not one file: a gallery's,
    /// or some of a ZIP's.
    pub fn fills_folder(&self) -> bool {
        self.gallery.is_some() || self.zip.is_some()
    }

    /// How that recording goes: the gaps in it, and whether it waits for the broadcast.
    pub fn on_air(&self) -> mdm_tools::video::OnAir {
        match &self.live {
            Some(Live {
                dl: Job::Video { job, .. },
                ..
            }) => job.on_air(),
            _ => Default::default(),
        }
    }

    /// How far this running gallery is by its files (#769): listed by gallery-dl, done, and
    /// those gallery-dl downloads itself. The files picked out of a ZIP the same way.
    pub fn gallery_files(&self) -> Option<mdm_tools::gallery::Files> {
        match (&self.live, &self.zip) {
            (
                Some(Live {
                    dl: Job::Gallery { job, .. },
                    ..
                }),
                _,
            ) => Some(job.files()),
            (Some(_), Some(zip)) => Some(mdm_tools::gallery::Files {
                done: zip.files.iter().filter(|f| f.saved.is_some()).count() as u64,
                listed: Some(zip.files.len() as u64),
                ..Default::default()
            }),
            _ => None,
        }
    }

    /// The name and size its file has on its server: another address of it has the same.
    pub fn on_server(&self) -> (String, Option<u64>) {
        match &self.zip {
            Some(zip) => (
                mdm_engine::naming::file_name(None, &self.url),
                Some(zip.archive),
            ),
            None => (self.file_name.clone(), self.size),
        }
    }

    /// Redownload: from the start again. A finished row's file is the one its new copy replaces
    /// once whole, under the same name ([`Item::replaces`]); a row already being redownloaded
    /// (stopped, or failed) keeps replacing the same file. Any other row replaces nothing: a
    /// file at its place isn't its own (the engine writes it there only once complete). A
    /// gallery's, a ZIP's or a debrid torrent's folder isn't one file: theirs fetch what isn't there. An
    /// eD2k file's new copy is saved beside it (mdm-ed2k never writes over a file).
    pub fn start_over(&mut self) {
        if self.status == Status::Complete
            && !self.fills_folder()
            && self.remote.is_none()
            && self.ed2k.is_none()
        {
            self.replaces = Some(self.dest.clone());
        }
        self.downloaded = 0;
        self.status = Status::Stopped;
        self.error = None;
    }

    /// It runs, or failed and starts again by itself: Stop is for it.
    pub fn can_stop(&self) -> bool {
        self.live.is_some() || self.retry.is_some()
    }

    /// The time until it starts again by itself, after a failure.
    pub fn again_in(&self) -> Option<String> {
        let (at, _) = self.retry.filter(|_| self.live.is_none())?;
        let left = at.saturating_duration_since(std::time::Instant::now());
        Some(super::time(left.as_secs_f64().ceil()))
    }

    /// Resume / Download Now may start it: not running, and not finished (a gallery finished
    /// may start again: it fetches the files not there yet, #58; so may some of a ZIP's).
    pub fn can_start(&self) -> bool {
        self.live.is_none()
            && (matches!(
                self.status,
                Status::Queued | Status::Stopped | Status::Error
            ) || (self.status == Status::Complete && self.fills_folder()))
    }

    /// Whether it is a file DDM's engine asks its server for: a video, a torrent, a gallery,
    /// some of a ZIP's files, an eD2k link and a phone's file have their own ways.
    pub fn is_engine_file(&self) -> bool {
        self.video.is_none()
            && self.torrent.is_none()
            && !self.fills_folder()
            && self.ed2k.is_none()
            && self.remote.is_none()
    }

    /// It doesn't get through to its server: it failed on that, or its connections try again and
    /// none receives. After a restart what a failed one failed on isn't known: it may have.
    pub fn unconnected(&self) -> bool {
        use mdm_engine::download::ConnStatus as C;
        let concerns = crate::network::connect::concerns;
        if !self.is_engine_file() {
            return false;
        }
        match (&self.snap, self.status) {
            (None, Status::Error) => true,
            (Some(s), Status::Error) => s.failure.as_ref().is_none_or(concerns),
            (Some(s), Status::Downloading) => {
                let of = |c: &C| match c {
                    C::Retrying(e) | C::Failed(e) => concerns(e),
                    _ => false,
                };
                let mut all = s.connections.iter().map(|c| &c.status);
                !all.clone().any(|c| matches!(c, C::Receiving)) && all.any(of)
            }
            _ => false,
        }
    }

    /// Partly downloaded, its data can go along to another folder (`mdm_engine::relocate`): one
    /// file the engine or the eD2k client fetches. A video's pieces and a gallery's files belong
    /// to their helpers, a torrent's to its session.
    pub fn data_can_move(&self) -> bool {
        self.live.is_none()
            && self.video.is_none()
            && !self.fills_folder()
            && self.torrent.is_none()
            && self.remote.is_none()
    }

    pub fn rate(&self) -> f64 {
        if self.finishing() {
            return 0.0;
        }
        match &self.live {
            // A torrent downloading: the bytes arriving from its peers and web seeds. Its
            // Downloaded figure counts checked pieces only, which come whole (a few MB each
            // in a big torrent): measured from it, the speed was 0 while the first piece came
            // and jumped as each one was checked.
            Some(Live {
                dl: Job::Torrent(run),
                speed,
                ..
            }) => run.receiving().unwrap_or(speed.rate),
            Some(l) => l.speed.rate,
            None => 0.0,
        }
    }

    /// How much has come, 0 to 1, or None without a size to take a share of (a live stream,
    /// some HLS, a server that doesn't say): no percentage rather than 0 %. A video reads at
    /// most 99.9 % until the file is finished: another stream or the merge may still follow
    /// (#344), and the sizes beside it stay the real ones.
    pub fn fraction(&self) -> Option<f64> {
        let total = self.size.filter(|t| *t > 0)?;
        let f = (self.downloaded as f64 / total as f64).clamp(0.0, 1.0);
        Some(if self.video.is_some() && self.status != Status::Complete {
            f.min(mdm_tools::video::MAX_WHILE_RUNNING)
        } else {
            f
        })
    }

    /// The Status column: `13.38%`, `Complete`, `Error`, or blank.
    /// A torrent at its debrid service (#44), before its files come, or a file-host link whose file
    /// the service fetches first (TorBox): "45% at Real-Debrid" (the percentage first: the list's
    /// Status column is narrow).
    pub fn at_service(&self) -> Option<String> {
        let (service, progress) = match &self.live {
            Some(Live {
                dl: Job::Remote(r), ..
            }) => match r.at_service() {
                Some((s, p)) => (s.to_owned(), p),
                // One the service has already (#44), until its first file comes: where from.
                None => {
                    let service = r.preparing()?;
                    return self.remote.as_ref().filter(|s| s.cached).map(|_| {
                        crate::i18n::fmt(
                            // i18n: a torrent's status for a moment as it starts: the user's debrid service already has it and DDM gets its files from there; {service} the service ("TorBox")
                            crate::i18n::t("From {service}'s cache"),
                            &[("service", service)],
                        )
                    });
                }
            },
            Some(_) => self.snap.as_ref()?.at_service.clone()?,
            None => return None,
        };
        // A video's or a gallery's page looked up again for its stream's new address: DDM's
        // own work, never a helper named (mdm_tools::words).
        if self.video.is_some() || self.gallery.is_some() {
            return Some(crate::i18n::t("Looking the page up again for a new address").into());
        }
        let service = service.as_str();
        Some(crate::i18n::fmt(
            // i18n: a torrent's status while the user's debrid service downloads it, before DDM gets its files; {service} the service ("Real-Debrid"), {percent} how far it is ("45%")
            crate::i18n::t("{percent} at {service}"),
            &[
                ("service", service),
                (
                    "percent",
                    &progress.map_or_else(|| "...".to_owned(), |p| percent(p as f64)),
                ),
            ],
        ))
    }

    /// "Checking 42%" while a torrent's files are read and checked (added over files already
    /// there, Recheck): a running one from its live numbers (librqbit counts the bytes checked),
    /// one not running from the session's (`torrent_check`, every 2 s). Whole percents: the
    /// list's Status column is narrow.
    pub fn torrent_checking(&self) -> Option<String> {
        self.torrent.as_ref()?;
        let (checked, total) = match (&self.live, &self.snap) {
            (Some(live), Some(s)) if s.state == State::Verifying => match &live.dl {
                Job::Torrent(run) => run.checking()?,
                _ => return None,
            },
            (Some(_), _) => return None,
            (None, _) => self.torrent_check?,
        };
        let ratio = if total > 0 {
            checked as f64 / total as f64
        } else {
            0.0
        };
        Some(crate::i18n::fmt(
            // i18n: a torrent's status while its files are read and checked; {percent} is how much is checked, e.g. "42%"
            crate::i18n::t("Checking {percent}"),
            &[("percent", &crate::i18n::percent(ratio.min(1.0), 0))],
        ))
    }

    pub fn status_text(&self) -> String {
        if let Some(at) = self.at_service() {
            return at;
        }
        // An eD2k download looking for sources or waiting in a queue says so.
        if let Some(said) = crate::ed2k::item_status(self) {
            return said;
        }
        if let Some(checking) = self.torrent_checking() {
            return checking;
        }
        if self
            .snap
            .as_ref()
            .is_some_and(|s| s.state == State::Verifying)
        {
            return crate::i18n::t("Verifying...").into();
        }
        if self.finishing() {
            // i18n: a download's status: every part has come, and its file is being made from them now (a video's picture and sound joined into one file, an MP3 made); nothing more downloads
            return crate::i18n::t("Finishing...").into();
        }
        match self.status {
            // i18n: a download's status: it finished, but its file is no longer on the disk (deleted or moved by another program); right-click → Redownload gets it again
            Status::Complete if self.missing => crate::i18n::t("File missing").into(),
            // i18n: a download's status: it finished, but its archive was tested and some of its files can't be opened
            Status::Complete if self.damaged => crate::i18n::t("Damaged").into(),
            // A warning stands against its file: said where it is seen before Open.
            Status::Complete => crate::safety::status_note(self).unwrap_or_else(|| {
                match self.doubt {
                    // i18n: a finished download's status in the list, short: the server never said how long the file is, so DDM can't tell whether all of it came
                    Some(Doubt::Size) => crate::i18n::t("Complete, size not confirmed"),
                    // i18n: a finished download's status in the list, short: the checksum the server sent with the file isn't the file's (often the server's mistake)
                    Some(Doubt::Checksum) => crate::i18n::t("Complete, checksum differs"),
                    // i18n: a download's status (state it is in, not a command): finished
                    None => crate::i18n::t("Complete"),
                }
                .into()
            }),
            Status::Error => match self.again_in() {
                Some(time) => crate::i18n::fmt(
                    // i18n: the list's Status column, short: the download failed (the network, a server that is down, a site that refused) and starts again by itself; {time} is the time until then, e.g. "1 min 25 sec"
                    crate::i18n::t("Again in {time}"),
                    &[("time", &time)],
                ),
                // i18n: a download's status (state it is in, not a command): it failed
                None => crate::i18n::t("Error").into(),
            },
            // Where IDM leaves the cell blank (nothing yet, or no size to take a share of), it
            // says what the download is doing.
            // i18n: a download's status (state it is in, not a command): waiting in a queue for its turn
            Status::Queued if self.downloaded == 0 => crate::i18n::t("Waiting").into(),
            _ => match (self.fraction(), self.status) {
                (Some(f), _) => percent(f),
                // i18n: a download's status (state it is in, not a command): stopped by the user
                (_, Status::Stopped) => crate::i18n::t("Stopped").into(),
                (_, Status::Queued) => crate::i18n::t("Waiting").into(),
                // No size to take a share of: how much has come (it looked idle).
                (_, Status::Downloading) if self.downloaded > 0 => size(self.downloaded),
                _ => String::new(),
            },
        }
    }

    /// Every part has come and its file is being made from them (`State::Completing`: a video's
    /// streams joined, merged, made an MP3): no share, no time left, no speed.
    pub fn finishing(&self) -> bool {
        self.live.is_some()
            && self
                .snap
                .as_ref()
                .is_some_and(|s| s.state == State::Completing)
    }

    pub fn time_left(&self) -> String {
        match (self.status, self.size) {
            _ if self.finishing() => String::new(),
            (Status::Downloading, Some(t)) if self.rate() > 1.0 => {
                time((t.saturating_sub(self.downloaded)) as f64 / self.rate())
            }
            _ => String::new(),
        }
    }
}

/// An address as typed: `www.example.com/a.zip` (no scheme, as browsers take it) is read as
/// https; anything else as written.
pub fn parse_address(typed: &str) -> Result<url::Url, url::ParseError> {
    let typed = typed.trim();
    match url::Url::parse(typed) {
        Err(url::ParseError::RelativeUrlWithoutBase)
            if !typed.contains(char::is_whitespace)
                && typed
                    .split('/')
                    .next()
                    .is_some_and(|host| host.contains('.')) =>
        {
            url::Url::parse(&format!("https://{typed}"))
        }
        other => other,
    }
}

/// A finished download whose file was moved or deleted (#342), alone or with its folder. Not when
/// its drive may be unplugged, nor when the system can't say (no permission, a server out of
/// reach): the file may come back.
pub fn finished_file_gone(status: Status, dest: &std::path::Path) -> bool {
    status == Status::Complete
        && matches!(dest.try_exists(), Ok(false))
        && dest
            .parent()
            .is_some_and(|folder| folder.is_dir() || deleted_with_its_drive_there(folder))
}

/// `folder` isn't there, and a folder it was in is: it was deleted. With nothing but the top of its
/// drive left it may be another drive under the same letter; and where Linux and macOS mount
/// drives, the folder goes with its drive, or is left empty.
fn deleted_with_its_drive_there(folder: &std::path::Path) -> bool {
    const MOUNTS: [&str; 4] = ["/media", "/run/media", "/mnt", "/Volumes"];
    if cfg!(not(windows)) && MOUNTS.iter().any(|m| folder.starts_with(m)) {
        return false;
    }
    folder
        .ancestors()
        .find(|a| a.is_dir())
        .filter(|a| a.parent().is_some())
        .is_some_and(|a| std::fs::read_dir(a).is_ok_and(|mut inside| inside.next().is_some()))
}
