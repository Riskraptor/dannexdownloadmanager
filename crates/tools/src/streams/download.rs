//! A choice's streams downloaded with the engine, one after another, each followed to its end.

use super::*;

/// Download `plan`'s streams with the engine, one after another, each over every connection it
/// may open, into the files yt-dlp looks for. A stream already whole is kept; one with a resume
/// state continues (its address asked for again through `relink`). `page` stands for every
/// stream's address in the list and the resume state (its own address expires).
pub fn fetch(
    plan: &Plan,
    engine: &Engine,
    page: &Url,
    relink: &Relink,
    current: &Current,
    report: &dyn Report,
) -> Fetched {
    let mut known: Vec<Option<u64>> = vec![None; plan.streams.len()];
    for (i, s) in plan.streams.iter().enumerate() {
        if report.stopped() {
            return Fetched::Stopped;
        }
        // An earlier run's files under their former names (`.mdm.*`) go on as today's.
        mdm_engine::state::migrate_legacy(&s.path);
        let state = mdm_engine::state::state_path(&s.path);
        // Whole already (an earlier run's, its merge not done): yt-dlp takes it as it is.
        if !state.exists() && s.path.is_file() {
            known[i] = std::fs::metadata(&s.path).ok().map(|m| m.len());
            continue;
        }
        if let Some(dir) = s.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let chunk = match &s.kind {
            Kind::File { chunk } => *chunk,
            Kind::Hls { .. } | Kind::Dash(_) => {
                match fetch_pieces(plan, i, &mut known, engine, relink, current, report) {
                    Fetched::Done => continue,
                    other => return other,
                }
            }
        };
        let mut opts = engine.opts.clone();
        opts.unlocker = Some(Arc::new(StreamLink::new(s, relink.clone())));
        opts.request_cap = chunk;
        opts.speed_limit = current.limit();
        // yt-dlp's headers are the stream's: no other User-Agent, address, type or form.
        if let Some((_, ua)) = s
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        {
            opts.speak_as(ua.clone());
        }
        opts.agent_fallback = None;
        opts.browser_final = None;
        opts.expected_type = None;
        opts.post = None;
        opts.checksum = None;
        opts.on_file_created = None;
        let dl = {
            let _rt = engine.handle.enter();
            if state.exists() {
                match Download::resume(state.clone(), HeaderMap::new(), opts.clone()) {
                    Ok(dl) => dl,
                    Err(e) => {
                        // A state that can't be read (another release's, damaged): the stream
                        // starts again rather than the video failing.
                        report.note(format!(
                            "Format {}: its saved progress can't be continued ({e}); starting it again",
                            s.format_id
                        ));
                        let _ = std::fs::remove_file(&state);
                        let _ = std::fs::remove_file(mdm_engine::naming::part_path(&s.path));
                        fresh(page, s, opts)
                    }
                }
            } else {
                fresh(page, s, opts)
            }
        };
        current.busy.store(true, Ordering::Release);
        *current.dl.lock().unwrap() = Some(dl);
        let ended = follow(plan, i, &mut known, current, report);
        let dl = current.dl.lock().unwrap().take();
        let out = dl.map(|dl| engine.handle.block_on(dl.wait()));
        current.busy.store(false, Ordering::Release);
        match (ended, out) {
            (DlState::Done, Some(Ok(o))) if o.path == s.path => known[i] = Some(o.size),
            (DlState::Done, Some(Ok(o))) => {
                return Fetched::Failed(format!(
                    "the stream was saved as {} instead of {}",
                    o.path.display(),
                    s.path.display()
                ));
            }
            (DlState::Cancelled, _) | (_, Some(Err(mdm_engine::Error::Cancelled))) => {
                return Fetched::Stopped;
            }
            (_, Some(Err(e))) => return Fetched::Failed(e.to_string()),
            (_, _) => return Fetched::Failed("the engine stopped".into()),
        }
    }
    Fetched::Done
}

fn fresh(page: &Url, s: &Stream, opts: mdm_engine::Options) -> Download {
    Download::start(
        Request {
            url: page.clone(),
            headers: HeaderMap::new(),
            dest: Destination::File(s.path.clone()),
        },
        opts,
    )
}

/// Follow stream `i`'s engine download until it ends, reporting the whole choice's progress;
/// Stop cancels it. Its state at the end.
fn follow(
    plan: &Plan,
    i: usize,
    known: &mut [Option<u64>],
    current: &Current,
    report: &dyn Report,
) -> DlState {
    let mut seen = 0u64;
    let mut cancelled = false;
    loop {
        let Some(s) = current.dl.lock().unwrap().as_ref().map(Download::snapshot) else {
            return DlState::Failed;
        };
        let from = seen;
        for e in s.events.iter().filter(|e| e.seq > from) {
            seen = e.seq;
            report.note(e.text.clone());
        }
        if s.size.is_some() {
            known[i] = s.size;
        }
        let sizes = sizes(plan, known);
        let before: u64 = sizes[..i].iter().map(|s| s.unwrap_or(0)).sum();
        let total = sizes.iter().copied().sum::<Option<u64>>();
        let speed: u64 = s.connections.iter().map(|c| c.speed).sum();
        report.progress(
            before + s.downloaded,
            total,
            sizes_exact(plan, known, None),
            speed as f64,
            View {
                segments: segments(&sizes, i, &s.segments),
                connections: s.connections.clone(),
                server: s.server.clone(),
            },
        );
        if matches!(
            s.state,
            DlState::Done | DlState::Failed | DlState::Cancelled
        ) {
            return s.state;
        }
        if report.stopped() && !cancelled {
            cancelled = true;
            current.cancel();
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}
