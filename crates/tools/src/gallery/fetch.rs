//! DDM's engine's downloads of a gallery's listed files (#769): several at once within one file's
//! connections, each resumed where it stopped, those refused left to gallery-dl.

use super::*;

/// A listed file's address, from gallery-dl (#769): the engine's [`Unlocker`] for it, so the
/// address and headers gallery-dl gave this run are the ones asked, a download continued after
/// a stop too (its address then may have expired). Asked again (the address stopped working),
/// it has no other: the file goes to gallery-dl.
#[derive(Debug)]
struct GalleryLink {
    name: String,
    first: Mutex<Option<Unlocked>>,
}

impl GalleryLink {
    fn new(f: &EngineFile) -> GalleryLink {
        GalleryLink {
            name: file_name(&f.dest),
            first: Mutex::new(Some(Unlocked {
                url: f.url.clone(),
                file_name: None,
                size: None,
                max_connections: None,
                headers: crate::streams::header_map(&f.headers),
            })),
        }
    }
}

impl Unlocker for GalleryLink {
    fn name(&self) -> &str {
        // Shown in errors and the list's status: DDM's, never the helper's (crate::words).
        "DDM"
    }

    fn unlock<'a>(
        &'a self,
        _url: &'a Url,
        _note: &'a (dyn Fn(String, Option<f32>) + Send + Sync),
        _cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<Option<Unlocked>, ServiceFault>> {
        Box::pin(async move {
            match self.first.lock().unwrap().take() {
                Some(u) => Ok(Some(u)),
                None => Err(ServiceFault::Other(format!(
                    "the gallery's address for {} stopped working",
                    self.name
                ))),
            }
        })
    }

    fn noted(&self, u: &Unlocked) -> String {
        format!(
            "The gallery's address for {}: from {}",
            self.name,
            u.url.host_str().unwrap_or("?")
        )
    }
}

/// How a listed file's download began.
enum Begun {
    /// Whole already, no resume state beside it: counted as there.
    There,
    /// Under way, and from where.
    Running(Download, Origin),
}

/// Where a listed file's download began.
enum Origin {
    Start,
    /// From its resume state.
    Resumed,
    /// From the start, its resume state unusable (why).
    Restarted(String),
}

/// One file under way.
pub(super) struct Running {
    file: EngineFile,
    dl: Download,
}

/// The engine's downloads of a gallery's files under way (#769).
pub(super) struct Fetch<'a> {
    engine: &'a crate::streams::Engine,
    limit: &'a Arc<Limiter>,
    agent: &'a str,
    /// As many connections as Options → Connection gives a file: that many files at once, a few
    /// files sharing them (`start_more`).
    budget: usize,
    pub(super) running: Vec<Running>,
}

impl<'a> Fetch<'a> {
    pub(super) fn new(
        engine: &'a crate::streams::Engine,
        limit: &'a Arc<Limiter>,
        agent: &'a str,
    ) -> Self {
        Fetch {
            engine,
            limit,
            agent,
            budget: engine.opts.connections().max(1) as usize,
            running: Vec::new(),
        }
    }

    /// Start the files waiting in `queue`, as many at once as the budget's connections: each
    /// gets its share of them as it starts (one each while many are left, more for the last
    /// few), so the gallery takes no more connections than one file would.
    pub(super) fn start_more(&mut self, queue: &mut VecDeque<EngineFile>, run: &Run) {
        while self.running.len() < self.budget {
            let Some(f) = queue.pop_front() else {
                break;
            };
            let left = queue.len() + 1 + self.running.len();
            let share = (self.budget / left.min(self.budget)).max(1);
            match self.begin(&f, share) {
                Begun::There => run.shared.lock().unwrap().there(f.dest),
                Begun::Running(dl, origin) => {
                    match origin {
                        Origin::Start => {}
                        Origin::Resumed => run.note(format!("{}: resuming", file_name(&f.dest))),
                        Origin::Restarted(why) => run.note(format!(
                            "{}: its saved progress couldn't be used ({why}): from the start",
                            file_name(&f.dest)
                        )),
                    }
                    self.running.push(Running { file: f, dl });
                }
            }
        }
    }

    /// File `f`'s download, over `share` connections: continued from its resume state when there
    /// is one, else from the start; none when it is whole already.
    fn begin(&self, f: &EngineFile, share: usize) -> Begun {
        // An earlier run's files under their former names (`.mdm.*`) go on as today's.
        mdm_engine::state::migrate_legacy(&f.dest);
        let state = mdm_engine::state::state_path(&f.dest);
        if !state.exists() && f.dest.is_file() {
            return Begun::There;
        }
        if let Some(dir) = f.dest.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut opts = self.engine.opts.clone();
        opts.max_connections = share as u32;
        // The gallery's limit is for all its files together; the one for all downloads stays.
        opts.speed_limit = None;
        opts.group = Some(self.limit.clone());
        opts.unlocker = Some(Arc::new(GalleryLink::new(f)));
        // gallery-dl's User-Agent, unless its extractor names another for the file: no other.
        let agent = f
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
            .map_or(self.agent, |(_, v)| v.as_str());
        opts.speak_as(agent.to_owned());
        opts.agent_fallback = None;
        opts.browser_final = None;
        opts.expected_type = None;
        opts.post = None;
        opts.checksum = None;
        opts.request_cap = None;
        let _rt = self.engine.handle.enter();
        let mut origin = Origin::Start;
        if state.exists() {
            match Download::resume(state.clone(), HeaderMap::new(), opts.clone()) {
                Ok(dl) => return Begun::Running(dl, Origin::Resumed),
                // A state that can't be read (another release's, damaged): from the start, and
                // said why.
                Err(e) => {
                    mdm_engine::naming::remove_files_of(&f.dest);
                    origin = Origin::Restarted(e.to_string());
                }
            }
        }
        Begun::Running(
            Download::start(
                Request {
                    url: f.url.clone(),
                    headers: HeaderMap::new(),
                    dest: Destination::File(f.dest.clone()),
                },
                opts,
            ),
            origin,
        )
    }

    /// The downloads that ended: a file saved is counted; one the engine couldn't download goes
    /// to gallery-dl, from the start (the engine's part file and resume state go).
    pub(super) fn poll(&mut self, run: &Run) {
        let mut i = 0;
        while i < self.running.len() {
            let state = self.running[i].dl.snapshot().state;
            if !matches!(state, DlState::Done | DlState::Failed | DlState::Cancelled) {
                i += 1;
                continue;
            }
            let Running { file, dl } = self.running.remove(i);
            match self.engine.handle.block_on(dl.wait()) {
                Ok(o) => run.shared.lock().unwrap().saved(o.path, o.size, false),
                Err(e) => {
                    mdm_engine::naming::remove_files_of(&file.dest);
                    run.leave(file.dest, Why::Refused(e.to_string()));
                }
            }
        }
    }

    /// The gallery's progress: the bytes of its files saved and under way, the speed and the
    /// connections of those under way (numbered one after another).
    pub(super) fn report(&self, shared: &Mutex<Shared>) {
        let mut connections: Vec<ConnView> = Vec::new();
        let (mut under_way, mut speed) = (0u64, 0u64);
        for r in &self.running {
            let s = r.dl.snapshot();
            under_way += s.downloaded;
            for c in s.connections {
                speed += c.speed;
                connections.push(ConnView {
                    id: connections.len() as _,
                    ..c
                });
            }
        }
        let mut sh = shared.lock().unwrap();
        sh.progress.downloaded = sh.bytes + under_way;
        sh.progress.speed = speed as f64;
        sh.progress.engine = Some(crate::streams::View {
            segments: Vec::new(),
            connections,
            server: None,
        });
    }

    /// Stop: each download keeps where it got to (its resume state saved) before this returns;
    /// returned are the places of their files.
    pub(super) fn stop(&mut self) -> Vec<PathBuf> {
        for r in &self.running {
            r.dl.cancel();
        }
        let stopped = self.running.drain(..).map(|r| {
            let _ = self.engine.handle.block_on(r.dl.wait());
            r.file.dest
        });
        stopped.collect()
    }
}
