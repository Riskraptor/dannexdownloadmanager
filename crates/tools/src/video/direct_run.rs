//! A video downloaded without yt-dlp: a stream the browser played, read by DDM itself
//! ([`VideoJob::begin_direct`], `crate::direct`), and a download that goes on from what an
//! earlier run kept ([`kept_first`]: its streams' pieces on the disk, the very streams it had),
//! before yt-dlp is asked anything.

use std::sync::atomic::AtomicBool;

use super::*;
use crate::direct::{Again, Asked, Ran, Saved};

/// What a download of a stream DDM read starts with.
pub struct DirectStart {
    /// The stream's manifest (the download's address).
    pub manifest: url::Url,
    /// The quality menu's reading, while fresh: the manifest isn't read again for the first run.
    pub read: Option<crate::direct::Read>,
    /// The choice's selector (`resolve::choices`).
    pub selector: String,
    pub asked: Asked,
    /// What an earlier run kept: gone on with when its streams are begun on the disk.
    pub saved: Option<Saved>,
    pub ffmpeg: Option<PathBuf>,
    /// yt-dlp and the page the stream played on, with the browser's context for yt-dlp: asked
    /// only when the stream's own manifest is dead.
    pub page: Option<(PathBuf, String, crate::proc::FromBrowser)>,
    pub engine: crate::streams::Engine,
    /// The size the choice was shown with.
    pub expected: Option<u64>,
    /// The subtitles wanted, of those its manifest lists.
    pub subs: Subs,
}

impl VideoJob {
    /// Download the stream `s` names into the file `place` says (looked for on the job's own
    /// thread, its folder made there, #743), with no yt-dlp unless the stream's manifest dies.
    pub fn begin_direct(
        s: DirectStart,
        place: impl FnOnce() -> PathBuf + Send + 'static,
    ) -> VideoJob {
        let job = VideoJob::running(false, Some(&s.engine), "", &Take::default(), None);
        let (progress, current, stop) =
            (job.progress.clone(), job.current.clone(), job.stop.clone());
        progress.lock().unwrap().total = s.expected;
        std::thread::Builder::new()
            .name("ddm-video-direct".into())
            .spawn(move || {
                let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    direct(s, place, &progress, &current, &stop)
                }));
                let mut p = progress.lock().unwrap_or_else(|e| e.into_inner());
                if ran.is_err() && p.state == State::Running {
                    current.cancel();
                    p.speed = 0.0;
                    p.state =
                        State::Failed("the video download stopped on an internal error".into());
                    p.failure = Some(Failure::Tool("internal error".into()));
                }
            })
            .ok();
        job
    }
}

/// The direct download's run.
fn direct(
    s: DirectStart,
    place: impl FnOnce() -> PathBuf,
    progress: &Mutex<Progress>,
    current: &Arc<crate::streams::Current>,
    stop: &AtomicBool,
) {
    let fail = |e: String| {
        let mut p = progress.lock().unwrap();
        if p.state != State::Stopped {
            p.speed = 0.0;
            p.failure = Some(failure_of(&e));
            p.events
                .push((std::time::SystemTime::now(), format!("Failed: {e}")));
            p.state = State::Failed(e);
        }
    };
    let dest = place();
    if progress.lock().unwrap().state != State::Running {
        return;
    }
    progress.lock().unwrap().place = Some(dest.clone());
    if let Some(dir) = dest.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let first: Arc<Mutex<Option<crate::direct::Read>>> = Arc::new(Mutex::new(s.read.clone()));
    let again = Again {
        manifest: s.manifest.clone(),
        asked: s.asked.clone(),
        opts: s.engine.opts.clone(),
        handle: s.engine.handle.clone(),
        page: s.page.as_ref().and_then(|(exe, page, b)| {
            let (args, _cookies) = b.args(page).ok()?;
            // A cookie file isn't kept for a later look-up: the page's header and context only.
            Some((exe.clone(), page.clone(), args))
        }),
        first: first.clone(),
    };
    // The languages wanted that the stream has nothing in.
    let mut missing = Vec::new();
    // What an earlier run of this download kept, when it began on the disk: gone on with.
    let saved = match s
        .saved
        .filter(|k| k.begun() && same_place(&k.output, &dest))
    {
        Some(k) => {
            note(
                progress,
                "Going on with the stream it had: nothing is asked again".into(),
            );
            k
        }
        None => {
            let had = first.lock().unwrap().clone();
            let read = match had {
                Some(r) => r,
                None => match s.engine.handle.block_on(crate::direct::read(
                    &s.manifest,
                    &s.asked,
                    &s.engine.opts,
                )) {
                    Ok(r) => {
                        *first.lock().unwrap() = Some(r.clone());
                        r
                    }
                    Err(crate::direct::Unread::Refused(crate::direct::Refused::Dead(st))) => {
                        // The stream's address is dead before it began: the page, if there is one.
                        return fail(match &again.page {
                            Some(_) => format!(
                                "the stream's addresses expired: its manifest answered {st}; look the page up again"
                            ),
                            None => format!(
                                "the stream's addresses expired: its manifest answered {st}, and there is no page to ask"
                            ),
                        });
                    }
                    Err(e) => return fail(format!("the stream can't be read ({e:?})")),
                },
            };
            let Some(mut k) = read.saved(&s.selector, &dest, &s.asked) else {
                return fail(format!(
                    "the stream no longer offers the quality chosen ({})",
                    s.selector
                ));
            };
            (k.captions, missing) = captions::chosen(&s.subs, &read.captions);
            // The pieces as the reading read them (DASH's, an HLS playlist's), for the streams'
            // first run: nothing asked twice.
            for st in &mut k.streams {
                if crate::pieces::saved_for(&st.path).is_none()
                    && let Some((p, source)) = read.pieces_of(&st.format_id)
                {
                    let dir = crate::pieces::folder(&st.path);
                    let _ = std::fs::create_dir_all(&dir);
                    crate::pieces::save_list(&dir, source.as_ref(), &p);
                }
            }
            k
        }
    };
    // The browser's cookies for each host, this run's (a kept download's were never written).
    let mut saved = saved;
    if let Some(b) = s.asked.browser() {
        for st in saved.streams.iter_mut().filter(|st| st.browser.is_none()) {
            st.browser = Some(b.clone());
        }
    }
    {
        let mut p = progress.lock().unwrap();
        p.saved = Some(saved.clone());
        if let Some(t) = saved.streams.iter().map(|s| s.size).sum::<Option<u64>>() {
            p.total = Some(t);
            p.exact = Some(false);
        }
    }
    let streams = saved.streams.len();
    let how = match &saved.finish {
        crate::direct::Finish::Merge => "its picture and its sound joined",
        crate::direct::Finish::Convert(_) => "its sound converted",
        crate::direct::Finish::Remux => "one stream, put in an MP4",
        crate::direct::Finish::One => "one stream",
    };
    note(
        progress,
        format!("Read by DDM itself: {streams} stream(s), {how}"),
    );
    let relink = crate::direct::relinker(again);
    // Its subtitles come beside its pieces, and are waited for before its file is made: a stop
    // then leaves the pieces to go on with.
    let coming = std::cell::RefCell::new(captions::ask(
        saved.captions.clone(),
        saved.manifest.clone().unwrap_or(s.manifest.clone()),
        s.asked.clone(),
        &s.engine,
    ));
    let had = std::cell::RefCell::new(None);
    let ran = crate::direct::run_saved(
        &saved,
        &s.engine,
        current,
        &relink,
        s.ffmpeg.as_deref(),
        &Reporter(progress),
        &|| {
            progress.lock().unwrap().finishing = true;
            if let Some(c) = coming.take() {
                had.replace(c.wait(&s.engine.handle, stop));
            }
        },
        stop,
    );
    if let Ran::Done(f) = &ran {
        let mut end = captions::Ended::default();
        if !saved.captions.is_empty() {
            end = captions::give_to(f, had.take(), s.subs.embed, s.ffmpeg.as_deref(), stop);
        }
        for m in &missing {
            end.notes
                .push(format!("No subtitles in {}: the stream lists none", m.code));
        }
        end.notes.into_iter().for_each(|n| note(progress, n));
        let mut p = progress.lock().unwrap();
        p.side_files = end.beside;
        p.sub_problems = end.problems;
        p.sub_problems.extend(missing);
    }
    end_with(ran, progress);
}

/// The kept output and this run's file are the same download's (its stem).
fn same_place(kept: &Path, dest: &Path) -> bool {
    kept.parent() == dest.parent() && kept.file_stem() == dest.file_stem()
}

/// A run's end into the progress.
fn end_with(ran: Ran, progress: &Mutex<Progress>) {
    let mut p = progress.lock().unwrap();
    if p.state == State::Stopped {
        return;
    }
    p.speed = 0.0;
    match ran {
        Ran::Done(f) => {
            if let Ok(m) = std::fs::metadata(&f) {
                p.total = Some(m.len());
                p.exact = Some(true);
                p.downloaded = m.len();
            }
            p.saved = None;
            p.state = State::Done(f);
        }
        Ran::Stopped => p.state = State::Stopped,
        // The key refused even after a fresh list: said plainly (the browser can hand it over).
        Ran::Helper(crate::streams::Helper::KeyRefused) => {
            let e = "the stream's key was refused to DDM".to_owned();
            p.failure = Some(Failure::KeyRefused);
            p.events
                .push((std::time::SystemTime::now(), format!("Failed: {e}")));
            p.state = State::Failed(e);
        }
        // Its server's refusal, said as any server's error is.
        Ran::Helper(crate::streams::Helper::Refused) => {
            let e = "the server answered 403: it refuses DDM".to_owned();
            p.failure = Some(failure_of(&e));
            p.events
                .push((std::time::SystemTime::now(), format!("Failed: {e}")));
            p.state = State::Failed(e);
        }
        Ran::Helper(h) => {
            let e = format!("DDM's own downloader can't take it: {}", h.english());
            p.failure = Some(Failure::Tool(e.clone()));
            p.state = State::Failed(e);
        }
        Ran::Failed(e) => {
            p.failure = Some(failure_of(&e));
            p.events
                .push((std::time::SystemTime::now(), format!("Failed: {e}")));
            p.state = State::Failed(e);
        }
    }
}

/// A yt-dlp download that an earlier run began in pieces (its kept streams on the disk): gone on
/// with them, as they were, before yt-dlp is asked anything. Some(true) when the download ended
/// so (done, stopped, or a failure no new look-up mends: the page gone, the network, the disk);
/// Some(false)/None: the run goes on as usual, looking the page up.
#[allow(clippy::too_many_arguments)]
pub(super) fn kept_first(
    saved: &Saved,
    dest: &Path,
    exe: &Path,
    url: &str,
    browser: &[String],
    choose: &[String],
    by_engine: &ByEngine,
    progress: &Mutex<Progress>,
    after: &After,
) -> bool {
    if !saved.begun() || !saved.in_pieces() || !same_place(&saved.output, dest) {
        return false;
    }
    note(
        progress,
        "Going on with the streams it had: the page isn't looked up again unless their addresses died".into(),
    );
    progress.lock().unwrap().saved = Some(saved.clone());
    let relink: crate::streams::Relink = {
        let (exe, url, browser, choose, pick) = (
            exe.to_owned(),
            url.to_owned(),
            browser.to_vec(),
            choose.to_vec(),
            by_engine.pick.clone(),
        );
        Arc::new(move |id: &str| {
            relink(
                &exe,
                &url,
                &browser,
                &choose,
                &pick,
                &Default::default(),
                true,
                id,
            )
        })
    };
    let ran = crate::direct::run_saved(
        saved,
        &by_engine.engine,
        &by_engine.current,
        &relink,
        after.ffmpeg.as_deref(),
        &Reporter(progress),
        &|| progress.lock().unwrap().finishing = true,
        &after.stop,
    );
    if let Ran::Done(f) = &ran {
        give(f, &saved.extras, after);
        per_chapter(f, &saved.extras, after, progress);
    }
    match ran {
        Ran::Failed(e)
            if !matches!(
                failure_of(&e),
                Failure::PageGone(_) | Failure::Network | Failure::Disk | Failure::Expired
            ) =>
        {
            note(progress, format!("{e}; looking the page up again"));
            progress.lock().unwrap().finishing = false;
            false
        }
        Ran::Helper(_) => false,
        ran => {
            end_with(ran, progress);
            true
        }
    }
}
