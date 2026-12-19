//! Torrents through the service (#44): a magnet link goes to the user's account, the service
//! downloads the torrent on its own servers, and its files then come over HTTP through DDM's
//! engine (every connection, resume). Nothing connects to peers from this computer. A `.torrent`
//! file is sent as its magnet link (the app makes it: its hash, name and trackers).
//!
//! Each service from its public API documentation (read 2026-11-06):
//! - Real-Debrid: `torrents/addMagnet`, `torrents/info/{id}`, `torrents/selectFiles/{id}`
//!   (`files=all`, or the ticked ones' ids), `torrents/delete/{id}`; the finished torrent's `links` are its own hoster
//!   links, unrestricted as any (`unrestrict/link`).
//! - AllDebrid: `v4/magnet/upload` (`magnets[]`), `v4.1/magnet/status` (`statusCode` 0–3 working,
//!   4 ready, 5 and up failed), `v4/magnet/files` (`id[]`, a tree of `n`/`s`/`l`/`e`),
//!   `v4/magnet/delete`; the files' links are unlocked as any (`link/unlock`).
//! - Premiumize: `transfer/create` (`src`), `transfer/list`, `folder/list` (walked) or
//!   `item/details` for a single file, `transfer/delete`; its files' links are direct links to
//!   the user's own cloud.
//! - TorBox: `torrents/createtorrent` (`magnet`), `torrents/mylist?id=`, `torrents/requestdl` for
//!   each file (a direct link), `torrents/controltorrent` (`delete`).

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mdm_engine::download::{SegmentView, State};
use mdm_engine::{Destination, Download, ServiceFault, Snapshot};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::{Debrid, Fault, ServiceKind, Session, alldebrid, premiumize, realdebrid, torbox};

mod answers;
mod files;
mod play;
pub(crate) use answers::*;
pub(crate) use files::pick;
pub use files::{Wanted, Written};
pub use play::PlayFile;

/// How the service is doing with a torrent.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Still at it: how far (0 to 1, when it says), and its own word for it ("downloading").
    Working {
        progress: Option<f32>,
        what: String,
    },
    /// Done on its servers: the torrent's name and files.
    Ready {
        name: String,
        files: Vec<RemoteFile>,
    },
    Failed(ServiceFault),
}

/// One finished file at the service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteFile {
    /// Its path in the torrent, `/`-separated (empty: the service names it when it is unlocked).
    pub path: String,
    /// 0: unknown.
    pub size: u64,
    /// The service's link to it: unlocked through the account (Real-Debrid, AllDebrid) or a direct
    /// link to the user's cloud (Premiumize). Never shown.
    pub link: String,
}

impl Session {
    /// Send `magnet` to the service: its id for the torrent there.
    async fn torrent_add(&self, magnet: &str) -> Result<String, Fault> {
        match self.account.service {
            ServiceKind::RealDebrid => {
                let t = self.with_token(|t| async move {
                    realdebrid::add_magnet(&self.http, &t, magnet).await
                });
                t.await
            }
            ServiceKind::AllDebrid => {
                alldebrid::add_magnet(&self.http, &self.token(false).await?, magnet).await
            }
            ServiceKind::Premiumize => {
                premiumize::create(&self.http, &self.token(false).await?, magnet).await
            }
            ServiceKind::TorBox => {
                let key = self.token(false).await?;
                let id = torbox::create(&self.http, &key, torbox::Kind::Torrent, "magnet", magnet)
                    .await?;
                Ok(id.to_string())
            }
        }
    }

    /// How torrent `id` is doing; `wanted`: the files ticked of it (None: all).
    async fn torrent_status(&self, id: &str, wanted: Option<&[Wanted]>) -> Result<Status, Fault> {
        let status = self.status_of(id, wanted).await?;
        Ok(match status {
            Status::Ready { name, files } => Status::Ready {
                name,
                files: files::keep(wanted, files),
            },
            s => s,
        })
    }

    async fn status_of(&self, id: &str, wanted: Option<&[Wanted]>) -> Result<Status, Fault> {
        match self.account.service {
            ServiceKind::RealDebrid => {
                self.with_token(|t| async move {
                    realdebrid::torrent_status(&self.http, &t, id, wanted).await
                })
                .await
            }
            ServiceKind::AllDebrid => {
                alldebrid::magnet_status(&self.http, &self.token(false).await?, id).await
            }
            ServiceKind::Premiumize => {
                premiumize::transfer_status(&self.http, &self.token(false).await?, id).await
            }
            ServiceKind::TorBox => {
                let (kind, n) = (torbox::Kind::Torrent, torbox::torrent_id(id)?);
                let key = self.token(false).await?;
                let i = torbox::item(&self.http, &key, kind, n).await?;
                match torbox::state(&i) {
                    Some(s) => Ok(s),
                    None => Ok(Status::Ready {
                        files: torbox::files(&self.http, &key, kind, n, &i, wanted).await?,
                        name: i.name,
                    }),
                }
            }
        }
    }

    pub(crate) async fn torrent_delete(&self, id: &str) -> Result<(), Fault> {
        match self.account.service {
            ServiceKind::RealDebrid => {
                self.with_token(
                    |t| async move { realdebrid::torrent_delete(&self.http, &t, id).await },
                )
                .await
            }
            ServiceKind::AllDebrid => {
                alldebrid::magnet_delete(&self.http, &self.token(false).await?, id).await
            }
            ServiceKind::Premiumize => {
                premiumize::transfer_delete(&self.http, &self.token(false).await?, id).await
            }
            ServiceKind::TorBox => {
                let n = torbox::torrent_id(id)?;
                torbox::delete(
                    &self.http,
                    &self.token(false).await?,
                    torbox::Kind::Torrent,
                    n,
                )
                .await
            }
        }
    }
}

impl Debrid {
    /// The account torrents go to: the first one (every service takes magnets).
    pub fn torrent_account(&self) -> Option<(u64, ServiceKind)> {
        self.sessions
            .read()
            .unwrap()
            .first()
            .map(|s| (s.account.id, s.account.service))
    }

    pub(crate) fn session(&self, id: u64) -> Option<Arc<Session>> {
        self.sessions
            .read()
            .unwrap()
            .iter()
            .find(|s| s.account.id == id)
            .cloned()
    }
}

/// A path from the service, made safe to write under the torrent's folder: each part a file
/// name DDM accepts, no `..`, no root, nothing empty. None: nothing usable is left.
pub fn safe_path(path: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in path.split(['/', '\\']) {
        let part = part.trim();
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return None;
        }
        let clean = mdm_engine::naming::sanitize(part);
        if clean.is_empty()
            || Path::new(&clean)
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
        {
            return None;
        }
        out.push(clean);
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

/// How many times a torrent the service calls ready is asked for its files while it lists none.
const EMPTY_LISTS: u32 = 24;

/// How many times in a row a service that doesn't answer is asked again, each time after twice
/// the wait (about ten minutes in all, asked every 5 s).
const UNANSWERED: u32 = 6;

/// What the app gives a torrent through the service.
#[derive(Clone, Debug)]
pub struct Order {
    /// The account it goes to.
    pub account: u64,
    /// The magnet link (also the list's address).
    pub magnet: Url,
    /// Its id at the service, when it was sent already (a resumed download).
    pub transfer: Option<String>,
    /// Its folder: the files go under it, in their paths.
    pub folder: PathBuf,
    /// The files ticked of a torrent of several (None: all of them).
    pub wanted: Option<Vec<Wanted>>,
    /// The files its earlier runs wrote (`RemoteTorrent::written`). None: it was added before DDM
    /// kept them, and a file of the right length is taken for its own.
    pub written: Option<Vec<Written>>,
    /// The downloads' options (connections, proxy, DNS, adapter, speed limit); the unlocker is
    /// set here.
    pub net: mdm_engine::Options,
    /// How often the service is asked while it works.
    pub poll: Duration,
}

#[derive(Default)]
struct Shared {
    state: Option<State>,
    transfer: Option<String>,
    /// The event log: its own notes and the finished files' events, in order (stable, so the
    /// list copies each once); the running file's follow.
    events: Vec<(std::time::SystemTime, String)>,
    error: Option<String>,
    failure: Option<ServiceFault>,
    /// The service's name, for the failure.
    service: &'static str,
    /// The service at work on it: how far, when it says (`at_service`).
    working: Option<Option<f32>>,
    /// Bytes of the files done, and of all of them.
    done: u64,
    total: Option<u64>,
    current: Option<Download>,
    folder: Option<PathBuf>,
    saved_files: Vec<PathBuf>,
    /// Which file each of the service's goes to, this run's and the earlier ones'.
    written: Vec<Written>,
    preexisting_folder: bool,
    /// The service's files once it has them (the player's playlist), each one's place on the
    /// disk once it is whole, and the one downloading now.
    files: Vec<RemoteFile>,
    paths: Vec<Option<PathBuf>>,
    at: Option<usize>,
}

/// A torrent going through the service, then its files downloading: what the list shows as one
/// download.
#[derive(Clone)]
pub struct RemoteTorrent {
    shared: Arc<Mutex<Shared>>,
    cancel: CancellationToken,
    url: Url,
    /// Its account (the player's links are asked through it).
    session: Option<Arc<Session>>,
    /// Each file's link as the player reads it, once asked ([`play`]).
    links: Arc<Mutex<std::collections::HashMap<usize, play::Link>>>,
}

impl std::fmt::Debug for RemoteTorrent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RemoteTorrent")
    }
}

impl RemoteTorrent {
    /// Start (or continue) `order` through `debrid`'s account. Runs on the current tokio runtime.
    pub fn start(debrid: &Debrid, order: Order) -> RemoteTorrent {
        let shared = Arc::new(Mutex::new(Shared {
            state: Some(State::Probing),
            transfer: order.transfer.clone(),
            written: order.written.clone().unwrap_or_default(),
            ..Default::default()
        }));
        let session = debrid.session(order.account);
        let me = RemoteTorrent {
            shared,
            cancel: CancellationToken::new(),
            url: order.magnet.clone(),
            session: session.clone(),
            links: Arc::default(),
        };
        if let Some(s) = &session {
            me.shared.lock().unwrap().service = s.account.service.name();
        }
        let run = me.clone();
        tokio::spawn(async move {
            let out = match session {
                Some(s) => run.run(s, order).await,
                None => Err(Fault::Service(ServiceFault::SignIn)),
            };
            let mut sh = run.shared.lock().unwrap();
            sh.current = None;
            match out {
                Ok(()) => sh.state = Some(State::Done),
                Err(_) if run.cancel.is_cancelled() => sh.state = Some(State::Cancelled),
                Err(f) => {
                    let f = f.service();
                    sh.error = Some(f.to_string());
                    sh.failure = Some(f);
                    sh.state = Some(State::Failed);
                }
            }
        });
        me
    }

    fn note(&self, text: String) {
        self.shared
            .lock()
            .unwrap()
            .events
            .push((std::time::SystemTime::now(), text));
    }

    async fn run(&self, s: Arc<Session>, order: Order) -> Result<(), Fault> {
        let service = s.account.service.name();
        let cancelled = || Fault::Service(ServiceFault::Other("cancelled".into()));
        let known = self.shared.lock().unwrap().transfer.clone();
        let mut sent = known.is_none();
        let mut id = match known {
            Some(id) => id,
            None => self.send(&s, &order).await?,
        };
        // The service at work: asked every `poll`, the event log told when its word or the
        // percentage (by tens) changes.
        let mut said = String::new();
        let (mut empty, mut unanswered) = (0, 0);
        let (name, files) = loop {
            let mut wait = order.poll;
            let status = s.torrent_status(&id, order.wanted.as_deref()).await;
            if status.is_ok() {
                unanswered = 0;
            }
            match status {
                // Ready, its file list still to come. It stays at the service whatever happens.
                Ok(Status::Ready { files, .. }) if files.is_empty() => {
                    empty += 1;
                    if empty > EMPTY_LISTS {
                        return Err(Fault::Service(ServiceFault::NoFiles));
                    }
                    let line = format!("{service} has the torrent, but lists no files yet");
                    if line != said {
                        self.note(line.clone());
                        said = line;
                    }
                }
                Ok(Status::Ready { name, files }) => break (name, files),
                // No longer on the account's list (finished once and downloaded again, or taken
                // off there): it goes there anew.
                Ok(Status::Failed(ServiceFault::FileUnavailable))
                | Err(Fault::Service(ServiceFault::FileUnavailable))
                    if !sent =>
                {
                    sent = true;
                    id = self.send(&s, &order).await?;
                    continue;
                }
                Ok(Status::Failed(f)) => return Err(Fault::Service(f)),
                // Down or too busy for a moment: the torrent goes on there meanwhile.
                Err(Fault::Service(f)) if f.retry_wait().is_some() && unanswered < UNANSWERED => {
                    unanswered += 1;
                    wait *= 1 << unanswered;
                    if let ServiceFault::TooManyRequests(Some(asked)) = &f {
                        wait = wait.max(*asked);
                    }
                    self.note(format!(
                        "{service}: {f}; asking again in {} s",
                        wait.as_secs().max(1)
                    ));
                }
                Err(e) => return Err(e),
                Ok(Status::Working { progress, what }) => {
                    self.shared.lock().unwrap().working = Some(progress);
                    let line = match progress {
                        Some(p) => format!(
                            "{service} is downloading the torrent: {what}, {}%",
                            ((p.clamp(0.0, 1.0) * 10.0).floor() * 10.0) as u32
                        ),
                        None => format!("{service} is downloading the torrent: {what}"),
                    };
                    if line != said {
                        self.note(line.clone());
                        said = line;
                    }
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = self.cancel.cancelled() => return Err(cancelled()),
            }
        };
        self.shared.lock().unwrap().working = None;
        self.note(format!(
            "{service} has the torrent: {} file(s), downloading them",
            files.len()
        ));
        if let Some(w) = order.wanted.as_ref().filter(|w| w.len() != files.len()) {
            self.note(format!(
                "{} file(s) are ticked; {service} gives {}",
                w.len(),
                files.len()
            ));
        }
        let total: u64 = files.iter().map(|f| f.size).sum();
        {
            let mut sh = self.shared.lock().unwrap();
            sh.total = (total > 0).then_some(total);
            sh.files = files.clone();
            sh.paths = vec![None; files.len()];
        }
        // Real-Debrid's and AllDebrid's links are their hoster links: unlocked through the
        // account, as any. Premiumize's and TorBox's are direct.
        let unlocker = match s.account.service {
            ServiceKind::Premiumize | ServiceKind::TorBox => None,
            _ => Some(Arc::new(crate::AccountUnlocker { session: s.clone() })
                as Arc<dyn mdm_engine::Unlocker>),
        };
        // As torrent programs do: a torrent of one file goes into the folder itself, one of
        // several into a folder named after it, whatever was ticked (a path that already starts
        // with that name isn't doubled).
        let alone = files.len() == 1 && order.wanted.is_none();
        let folder = if alone {
            order.folder.clone()
        } else {
            order
                .folder
                .join(safe_path(&name).unwrap_or_else(|| PathBuf::from("torrent")))
        };
        let within = |path: &str| {
            let t = path.trim_start_matches(['/', '\\']);
            // The one file by its name, whatever folder the service keeps it in (TorBox's
            // `<torrent>/<file>`).
            if alone {
                return t.rsplit(['/', '\\']).next().unwrap_or(t).to_owned();
            }
            match t.split_once(['/', '\\']) {
                Some((first, rest)) if first.trim() == name.trim() => rest.to_owned(),
                _ => t.to_owned(),
            }
        };
        if !alone
            && order.transfer.is_none()
            && std::fs::read_dir(&folder).is_ok_and(|mut rd| rd.next().is_some())
        {
            self.shared.lock().unwrap().preexisting_folder = true;
        }
        std::fs::create_dir_all(&folder)
            .map_err(|e| Fault::Service(ServiceFault::Other(e.to_string())))?;
        for (i, f) in files.iter().enumerate() {
            let link = Url::parse(&f.link).map_err(|_| {
                Fault::Service(ServiceFault::Other(
                    "the service gave a link DDM can't read".into(),
                ))
            })?;
            let dest = match safe_path(&within(&f.path)) {
                Some(rel) => {
                    let path = folder.join(rel);
                    if let Some(dir) = path.parent() {
                        std::fs::create_dir_all(dir)
                            .map_err(|e| Fault::Service(ServiceFault::Other(e.to_string())))?;
                    }
                    path
                }
                // No usable path: the service's own name for it, in the folder.
                None if f.path.trim().is_empty() => PathBuf::new(),
                None => return Err(Fault::Service(ServiceFault::UnsafeName(f.path.clone()))),
            };
            let key = files::key(i, f);
            let recorded = {
                let sh = self.shared.lock().unwrap();
                let w = sh.written.iter().find(|w| w.of == key);
                w.map(|w| w.file.clone())
            };
            let mut dest = recorded.clone().unwrap_or(dest);
            // An earlier run's files under their former names (`.mdm.*`) go on as today's.
            if !dest.as_os_str().is_empty() {
                mdm_engine::state::migrate_legacy(&dest);
            }
            let there = std::fs::metadata(&dest).ok().filter(|m| m.is_file());
            if let Some(m) = there
                && !mdm_engine::state::state_path(&dest).exists()
            {
                let ours = recorded.is_some() || order.written.is_none();
                if ours && (f.size == 0 || m.len() == f.size) {
                    // Done in an earlier run.
                    let mut sh = self.shared.lock().unwrap();
                    sh.done += m.len();
                    sh.paths[i] = Some(dest.clone());
                    sh.saved_files.push(dest);
                    continue;
                }
                // Another file under this name: it stays, this one gets a number.
                if let (Some(dir), Some(name)) = (dest.parent(), dest.file_name()) {
                    let name = name.to_string_lossy().into_owned();
                    dest = mdm_engine::naming::unique_path(dir, &name);
                    self.note(format!(
                        "{name} is another file already: saved with a number"
                    ));
                }
            }
            if !dest.as_os_str().is_empty() {
                self.writes(&key, &dest);
            }
            let opts = mdm_engine::Options {
                unlocker: unlocker.clone(),
                ..order.net.clone()
            };
            let state = mdm_engine::state::state_path(&dest);
            let dl = if !dest.as_os_str().is_empty() && state.exists() {
                Download::resume(state, Default::default(), opts.clone())
                    .unwrap_or_else(|_| Download::start(request(&link, &dest, &folder), opts))
            } else {
                Download::start(request(&link, &dest, &folder), opts)
            };
            {
                let mut sh = self.shared.lock().unwrap();
                sh.current = Some(dl);
                sh.at = Some(i);
            }
            // Until it ends (the snapshot reads it meanwhile); then its events join the log. A
            // cancel is passed on once: then it waits for the download to end (a cancellation
            // asked again at once on every turn would never let it).
            let mut told = false;
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(200)) => {}
                    _ = self.cancel.cancelled(), if !told => {
                        told = true;
                        if let Some(d) = &self.shared.lock().unwrap().current {
                            d.cancel();
                        }
                    }
                }
                let sh = self.shared.lock().unwrap();
                let ended = sh.current.as_ref().is_none_or(|d| {
                    matches!(
                        d.snapshot().state,
                        State::Done | State::Failed | State::Cancelled
                    )
                });
                if ended {
                    break;
                }
            }
            let dl = {
                let mut sh = self.shared.lock().unwrap();
                let dl = sh.current.take().expect("the file's download");
                sh.at = None;
                let last = dl.snapshot();
                sh.events
                    .extend(last.events.into_iter().map(|e| (e.at, e.text)));
                // Where it was writing: not always `dest`, when a file of that name was there.
                if last.state != State::Done
                    && let Some(file) = last.file
                {
                    sh.saved_files.push(file);
                }
                dl
            };
            if self.cancel.is_cancelled() {
                let _ = dl.wait().await;
                return Err(cancelled());
            }
            let out = dl.wait().await.map_err(|e| match e {
                mdm_engine::Error::Refused(mdm_engine::Refusal::Service { fault, .. }) => {
                    Fault::Service(fault)
                }
                e => Fault::Service(ServiceFault::Other(e.to_string())),
            })?;
            let mut sh = self.shared.lock().unwrap();
            sh.done += out.size;
            sh.at = None;
            sh.paths[i] = Some(out.path.clone());
            sh.saved_files.push(out.path.clone());
            drop(sh);
            self.writes(&key, &out.path);
            // One file: the download is that file.
            if alone {
                self.shared.lock().unwrap().folder = Some(out.path);
            }
        }
        // Everything is here: the torrent goes from the account's list (Premiumize: the record
        // only; the files stay in the user's cloud).
        match s.torrent_delete(&id).await {
            Ok(()) => self.note(format!("Removed from {service}'s list")),
            Err(e) => self.note(format!(
                "Not removed from {service}'s list: {}",
                e.service()
            )),
        }
        let mut sh = self.shared.lock().unwrap();
        if sh.folder.is_none() {
            // The one file done in an earlier run, or the torrent's folder.
            let one = sh.saved_files.first().filter(|_| alone).cloned();
            sh.folder = Some(one.unwrap_or(folder));
        }
        Ok(())
    }

    /// Send the torrent to the service: its id there.
    async fn send(&self, s: &Session, order: &Order) -> Result<String, Fault> {
        let id = s.torrent_add(order.magnet.as_str()).await?;
        self.note(format!("Sent to {}", s.account.service.name()));
        self.shared.lock().unwrap().transfer = Some(id.clone());
        Ok(id)
    }

    /// The service's file `of` goes to `file`.
    fn writes(&self, of: &str, file: &Path) {
        let mut sh = self.shared.lock().unwrap();
        match sh.written.iter_mut().find(|w| w.of == of) {
            Some(w) => w.file = file.to_owned(),
            None => sh.written.push(Written {
                of: of.to_owned(),
                file: file.to_owned(),
            }),
        }
    }

    /// Where its files go, for the next run ([`Order::written`]): more than `known`, or changed.
    pub fn written(&self, known: Option<&[Written]>) -> Option<Vec<Written>> {
        let sh = self.shared.lock().unwrap();
        (known != Some(sh.written.as_slice())).then(|| sh.written.clone())
    }

    /// The files written for this torrent, and the one a stop or a failure cut short: for
    /// checking whether its folder holds untracked files, and to delete them with it.
    pub fn saved_files(&self) -> Vec<PathBuf> {
        self.shared.lock().unwrap().saved_files.clone()
    }

    /// True when the multi-file folder already existed with files before this transfer started.
    pub fn preexisting_folder(&self) -> bool {
        self.shared.lock().unwrap().preexisting_folder
    }

    /// Its id at the service, once sent (the app keeps it, to continue after a restart).
    pub fn transfer(&self) -> Option<String> {
        self.shared.lock().unwrap().transfer.clone()
    }

    /// While the service downloads the torrent (before any file comes): its name, and how far
    /// it is (0 to 1) when it says.
    pub fn at_service(&self) -> Option<(&'static str, Option<f32>)> {
        let sh = self.shared.lock().unwrap();
        let running = matches!(sh.state, Some(State::Probing));
        sh.working.filter(|_| running).map(|p| (sh.service, p))
    }

    /// Its service's name while it gets the torrent's files ready and none has started yet (a
    /// torrent the service has already: the list says where it comes from meanwhile).
    pub fn preparing(&self) -> Option<&'static str> {
        let sh = self.shared.lock().unwrap();
        (matches!(sh.state, Some(State::Probing)) && sh.current.is_none() && sh.working.is_none())
            .then_some(sh.service)
    }

    /// Why it stopped, in the service's terms.
    pub fn failure(&self) -> Option<ServiceFault> {
        self.shared.lock().unwrap().failure.clone()
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
        if let Some(d) = &self.shared.lock().unwrap().current {
            d.cancel();
        }
    }

    pub fn set_speed_limit(&self, rate: Option<u64>) {
        if let Some(d) = &self.shared.lock().unwrap().current {
            d.set_speed_limit(rate);
        }
    }

    /// As one download: the service's work first (no bytes yet), then its files' bytes in all.
    pub fn snapshot(&self) -> Snapshot {
        let sh = self.shared.lock().unwrap();
        let cur = sh.current.as_ref().map(Download::snapshot);
        let downloaded = sh.done + cur.as_ref().map_or(0, |c| c.downloaded);
        let state = sh.state.unwrap_or(State::Probing);
        let state = match (state, &cur) {
            (State::Probing, Some(_)) => State::Downloading,
            (s, _) => s,
        };
        // A file whose link the service prepares (AllDebrid's delayed links).
        let at_service = cur.as_ref().and_then(|c| c.at_service.clone());
        let (connections, server, running) = match cur {
            Some(c) => (
                c.connections,
                c.server,
                c.events.into_iter().map(|e| (e.at, e.text)).collect(),
            ),
            None => (Vec::new(), None, Vec::new()),
        };
        let events = sh
            .events
            .iter()
            .cloned()
            .chain(running)
            .enumerate()
            .map(|(i, (at, text))| mdm_engine::download::Event {
                seq: i as u64 + 1,
                at,
                text,
            })
            .collect();
        Snapshot {
            state,
            url: self.url.clone(),
            file: sh.folder.clone(),
            size: sh.total,
            downloaded,
            resumable: Some(true),
            segments: sh
                .total
                .map(|t| {
                    vec![SegmentView {
                        start: 0,
                        cursor: downloaded.min(t),
                        end: t,
                    }]
                })
                .unwrap_or_default(),
            connections,
            error: sh.error.clone(),
            // Said in the interface language by the app, as a link's refusal is.
            failure: sh.failure.clone().map(|fault| {
                mdm_engine::Error::Refused(mdm_engine::Refusal::Service {
                    service: sh.service.to_owned(),
                    fault,
                })
            }),
            events,
            server,
            at_service,
        }
    }
}

fn request(link: &Url, dest: &Path, folder: &Path) -> mdm_engine::Request {
    mdm_engine::Request {
        url: link.clone(),
        headers: Default::default(),
        dest: if dest.as_os_str().is_empty() {
            Destination::Dir(folder.to_owned())
        } else {
            Destination::File(dest.to_owned())
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_from_the_service_stay_in_the_torrents_folder() {
        assert_eq!(
            safe_path("Show/S01/e1.mkv"),
            Some(PathBuf::from("Show").join("S01").join("e1.mkv"))
        );
        assert_eq!(
            safe_path("/Show/e1.mkv"),
            Some(PathBuf::from("Show").join("e1.mkv"))
        );
        assert_eq!(
            safe_path("a\\b.txt"),
            Some(PathBuf::from("a").join("b.txt"))
        );
        assert_eq!(safe_path("../evil.exe"), None);
        assert_eq!(safe_path("ok/../../evil"), None);
        assert_eq!(safe_path(""), None);
        assert_eq!(safe_path("///"), None);
        // Each part a name DDM writes: no drive, no reserved characters.
        let p = safe_path("C:/x<y>.txt").unwrap();
        assert!(
            p.components().all(|c| matches!(c, Component::Normal(_))),
            "{p:?}"
        );
    }
}
