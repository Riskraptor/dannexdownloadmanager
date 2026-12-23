//! DDM's engine for a video's streams (#769): the formats yt-dlp chose downloaded into the files it
//! looks for, and what the engine's part of a run ended with.

use super::*;

/// DDM's engine for a video's streams (#769): the engine itself, the arguments yt-dlp chooses
/// the formats with (`choose`) and the same choice as DDM makes it (`pick`), and the download's
/// engine part under way.
pub(crate) struct ByEngine {
    pub(super) engine: crate::streams::Engine,
    pub(super) choose: Vec<String>,
    pub(super) pick: Pick,
    pub(super) current: Arc<crate::streams::Current>,
    /// The choice's conversion (an MP3's selector), kept with its streams.
    pub(super) convert: Option<String>,
    /// When the download was asked for: the log's "start time:" lines count from it.
    pub(super) born: Instant,
}

/// How the engine's part of a run ended.
pub(super) enum Engined {
    /// Every stream is in place: the choice (yt-dlp's `-O "%()j"`, or DDM's in its form) and
    /// its streams.
    Ready(Box<(Value, crate::streams::Plan)>),
    /// yt-dlp downloads this choice itself.
    Helper(crate::streams::Helper),
    Stopped,
    Failed(String),
}

/// The engine's progress into the download's (`Progress`).
pub(super) struct Reporter<'a>(pub(super) &'a Mutex<Progress>);

impl crate::streams::Report for Reporter<'_> {
    fn progress(
        &self,
        downloaded: u64,
        total: Option<u64>,
        exact: bool,
        speed: f64,
        view: crate::streams::View,
    ) {
        let mut p = self.0.lock().unwrap();
        p.downloaded = downloaded;
        p.total = total;
        p.exact = total.map(|_| exact);
        p.speed = speed;
        p.engine = Some(view);
    }

    fn note(&self, text: String) {
        note(self.0, text);
    }

    fn waits(&self, until: Option<u64>) {
        self.0.lock().unwrap().waits = until;
    }

    fn missing(&self, ms: u64) {
        // The picture's and its sound's: mostly the same seconds.
        let mut p = self.0.lock().unwrap();
        p.missing = Some(p.missing.unwrap_or(0).max(ms));
    }

    fn stopped(&self) -> bool {
        self.0.lock().unwrap().state == State::Stopped
    }
}

/// The engine's report, its first bytes said in DDM's log with their time since the download
/// was asked for.
struct FirstBytes<'a> {
    inner: &'a dyn crate::streams::Report,
    born: Instant,
    said: AtomicBool,
}

impl crate::streams::Report for FirstBytes<'_> {
    fn progress(
        &self,
        downloaded: u64,
        total: Option<u64>,
        exact: bool,
        speed: f64,
        view: crate::streams::View,
    ) {
        if downloaded > 0 && !self.said.swap(true, Ordering::AcqRel) {
            tracing::info!(
                "start time: video: first bytes {} ms after the download was asked for",
                self.born.elapsed().as_millis()
            );
        }
        self.inner.progress(downloaded, total, exact, speed, view);
    }

    fn note(&self, text: String) {
        self.inner.note(text);
    }

    fn waits(&self, until: Option<u64>) {
        self.inner.waits(until);
    }

    fn missing(&self, ms: u64) {
        self.inner.missing(ms);
    }

    fn stopped(&self) -> bool {
        self.inner.stopped()
    }
}

impl ByEngine {
    /// Choose the formats on the page at hand (`info`; `selector`, the run's) and download their
    /// streams with the engine; a stream's address that dies is asked for again with a new
    /// look-up (`url`, as the browser asked, `browser`; servers moved as this run moved them).
    /// `lazy`: the streams' servers weren't checked before (`moved`): they are checked beside
    /// the download ([`Watch`]), and one found dead moves the streams and starts them again.
    /// True with it when the run moved links to other servers.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fetch(
        &self,
        exe: &Path,
        url: &str,
        browser: &[String],
        selector: &str,
        info: &mut Value,
        file: &mut InfoFile,
        progress: &Mutex<Progress>,
        dead: &mut std::collections::BTreeSet<String>,
        reroute: bool,
        lazy: bool,
    ) -> (Engined, bool) {
        let Ok(page) = url::Url::parse(url) else {
            return (Engined::Failed("not a web address".into()), false);
        };
        let mut choose = with_selector(&self.choose, selector);
        // The run leaves the browser's cookies out (`Cookies`): so does choosing.
        if browser.iter().any(|a| a == proc::NO_COOKIES) {
            choose = proc::without_cookies(&choose);
        }
        let pick = self.pick.with(selector);
        let mut rerouted = false;
        loop {
            let chosen = match chosen(exe, &choose, &pick, info, file) {
                Ok(c) => c,
                Err(e) => return (Engined::Failed(e), rerouted),
            };
            if progress.lock().unwrap().state == State::Stopped {
                return (Engined::Stopped, rerouted);
            }
            let plan = match crate::streams::plan(&chosen) {
                Ok(p) => p,
                Err(why) => return (Engined::Helper(why), rerouted),
            };
            {
                let mut p = progress.lock().unwrap();
                p.helper = None;
                // Kept with the download: a later run goes on with these streams.
                p.saved = Some(crate::direct::Saved {
                    extras: Extras::of(info, None),
                    ..crate::direct::Saved::of_plan(&plan, self.convert.as_deref())
                });
                if let Some(total) = plan.total() {
                    p.total = Some(total);
                    p.exact = Some(plan.streams.iter().all(|s| s.exact));
                }
            }
            let relink: crate::streams::Relink = {
                let (exe, url, browser) = (exe.to_owned(), url.to_owned(), browser.to_vec());
                let (choose, pick, dead) = (choose.clone(), pick.clone(), dead.clone());
                Arc::new(move |id: &str| {
                    relink(&exe, &url, &browser, &choose, &pick, &dead, reroute, id)
                })
            };
            let watch = if lazy {
                Watch::start(&plan, dead, self.current.clone())
            } else {
                None
            };
            let out = {
                let reporter = Reporter(progress);
                let watched = watch.as_ref().map(|w| w.report(&reporter));
                let first = FirstBytes {
                    inner: watched
                        .as_ref()
                        .map_or(&reporter as &dyn crate::streams::Report, |w| w),
                    born: self.born,
                    said: AtomicBool::new(false),
                };
                crate::streams::fetch(&plan, &self.engine, &page, &relink, &self.current, &first)
            };
            let gone = watch.map(Watch::end).unwrap_or_default();
            progress.lock().unwrap().speed = 0.0;
            let stopped = progress.lock().unwrap().state == State::Stopped;
            if !gone.is_empty() && matches!(out, crate::streams::Fetched::Stopped) && !stopped {
                // Nothing came from them: what the engine began is started again elsewhere.
                for s in &plan.streams {
                    if mdm_engine::state::state_path(&s.path).exists() {
                        mdm_engine::naming::remove_files_of(&s.path);
                    }
                }
                for h in &gone {
                    note(
                        progress,
                        format!("The server {h} can't be reached; moving to another"),
                    );
                }
                dead.extend(gone);
                // The choice's streams only: the page's other ones aren't asked (one by one,
                // they took seconds before the download went on).
                let ids = plan.streams.iter().map(|s| s.format_id.clone()).collect();
                let changed = moved_only(info, dead, &ids);
                say_moved(progress, &changed);
                file.changed();
                rerouted = true;
                continue;
            }
            let ended = match out {
                crate::streams::Fetched::Done => Engined::Ready(Box::new((chosen, plan))),
                crate::streams::Fetched::Stopped => Engined::Stopped,
                crate::streams::Fetched::Failed(e) => Engined::Failed(e),
                crate::streams::Fetched::Helper(why) => {
                    // yt-dlp downloads it from its start: the pieces DDM had are no use to it.
                    for s in &plan.streams {
                        let _ = std::fs::remove_dir_all(crate::pieces::folder(&s.path));
                    }
                    progress.lock().unwrap().missing = None;
                    Engined::Helper(why)
                }
            };
            return (ended, rerouted);
        }
    }
}

/// What moving links to other servers changed, in the download's log.
pub(super) fn say_moved(progress: &Mutex<Progress>, changed: &servers::Rerouted) {
    for (gone, alt) in &changed.swaps {
        note(
            progress,
            format!("The server {gone} can't be reached; downloading from {alt}"),
        );
    }
    if !changed.left_out.is_empty() {
        note(
            progress,
            format!(
                "Not served by the servers this computer can reach, so left out: {}",
                changed.left_out.join(", ")
            ),
        );
    }
}
