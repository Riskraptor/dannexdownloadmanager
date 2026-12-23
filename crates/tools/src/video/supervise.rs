//! yt-dlp run and supervised: its arguments (`Plan`), the format selector and the nearest quality,
//! the attempts of a run and how each ended, its progress read as it goes, and yt-dlp and what it
//! started ended whenever the download is given up.

use super::*;

pub(super) type Child = proc::Kept;

/// How one run of yt-dlp ended.
pub(super) enum Attempt {
    /// The video saved, the subtitles that didn't come with it, and the quality yt-dlp chose
    /// (`137+251 1920x1080`).
    Done(PathBuf, Vec<SubProblem>, Option<String>),
    Stopped,
    /// `rerouted`: links were moved to other servers for this run.
    Failed {
        error: String,
        rerouted: bool,
    },
}

/// The most the bar shows while yt-dlp still works: all the bytes in is not the end, another
/// stream or the merge may follow (#344). The window's percentage takes it from here; the sizes
/// stay what they are.
pub const MAX_WHILE_RUNNING: f64 = 0.999;

/// How one yt-dlp run on the looked-up page ended.
pub(super) struct Ran {
    pub(super) status: std::io::Result<std::process::ExitStatus>,
    /// Where it said it saved the file (`MDMF`).
    pub(super) saved: Option<PathBuf>,
    /// The quality it chose (`MDMQ`).
    pub(super) quality: Option<String>,
    pub(super) warnings: Vec<String>,
    /// What it said when it failed.
    pub(super) failure: String,
}

/// yt-dlp's choice as a line of JSON: `MDMJ {…}` (`filename` and the chosen formats in it).
pub(super) const CHOICE: &str = "MDMJ %()j";

/// Our progress line: `MDMP <downloaded> <total> <estimate> <speed> <format id>` (`NA` when
/// unknown; the format id is the stream's, `NA` for a subtitle file).
pub(super) const PROGRESS: &str = "download:MDMP %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s %(progress.speed)s %(info.format_id)s";

/// yt-dlp's steps after the download (joining, merging, making an MP3): `MDMS <step> <status>`.
pub(super) const FINISHING: &str =
    "postprocess:MDMS %(progress.postprocessor)s %(progress.status)s";

/// The final file: `MDMF <path>`.
pub(super) const FINAL: &str = "after_move:MDMF %(filepath)s";

/// The quality yt-dlp chose, before it downloads: `MDMQ <format id> <resolution>` (the log names
/// it when it isn't the one asked for, #94).
pub(super) const QUALITY: &str = "video:MDMQ %(format_id)s %(resolution)s";

/// What a run passes yt-dlp, made from where it goes (`dir/<stem>`): its own arguments, those
/// it chooses the engine's formats with (#769), the subtitles' second run (#68), and the size
/// the progress starts from.
pub(super) struct Plan {
    pub(super) ours: Vec<String>,
    pub(super) choose: Vec<String>,
    /// The same choice as DDM makes it on the page at hand ([`Pick`]), yt-dlp not asked.
    pub(super) pick: Pick,
    pub(super) subs: SubsAsked,
    pub(super) expected: Option<u64>,
    /// Whether the download is a live broadcast's recording: what earlier runs recorded is then
    /// kept with it.
    pub(super) recording: Option<Arc<Recording>>,
    /// What finishes its file.
    pub(super) after: After,
}

impl Plan {
    /// For format `selector` into `dir/<stem>.<ext>` (`VideoJob::start_with`'s arguments),
    /// with what the browser's request carried (`theirs`); refused when an argument isn't one
    /// yt-dlp may be given (`proc::safe`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        selector: &str,
        dir: &Path,
        stem: &str,
        rate: Option<u64>,
        ffmpeg: Option<&Path>,
        expected: Option<u64>,
        subs: &Subs,
        theirs: &[String],
        engine: bool,
        take: &Take,
    ) -> Result<Plan, ProcError> {
        // A part is cut by ffmpeg as it comes: without it, said plainly rather than by yt-dlp.
        if take.section.is_some() && ffmpeg.is_none() {
            return Err(ProcError::Failed {
                tool: "yt-dlp".into(),
                message: "saving a part of a video needs the joining and converting helper".into(),
            });
        }
        let output = dir.join(format!("{}.%(ext)s", template_text(stem)));
        // A stream kept in the MPEG-TS its site sends, or put in an MKV.
        let (selector, file) = crate::resolve::file_of(selector);
        let sent = file == Some(crate::resolve::File::Sent);
        let holder = match file {
            Some(crate::resolve::File::Mkv) => "mkv",
            _ => "mp4",
        };
        // The subtitles alone: any format there is, or none, and none of it downloaded.
        let words = crate::resolve::subtitles_alone(selector);
        let selector = if words { "b*" } else { selector };
        // An MP3, Opus or FLAC choice (#32, #70): the best sound, converted by ffmpeg.
        let convert = crate::resolve::audio_conversion(selector);
        let format = if convert.is_some() { "ba/b" } else { selector };
        // In the languages chosen, of a video that has several.
        let format = &crate::resolve::heard_in(format, &take.sounds);
        // A format that comes as a file before an HLS stream: one request, not thousands of
        // small ones, on YouTube a third of the size, and without ffmpeg the only one saved as
        // a proper file (#569).
        let format = crate::resolve::files_first(format);
        // The sound in stereo when the site has it, not its 5.1 at two to three times the size.
        let format = crate::resolve::stereo_first(&format);
        // What comes down is the sound as the site has it, not the file the choice's size
        // estimated: the progress follows yt-dlp's own total.
        let expected = expected.filter(|_| convert.is_none() && !words);
        // Subtitles go with a picture only (none for a sound).
        let with_subs = convert.is_none() && !subs.langs.is_empty();
        let subs = &Subs {
            embed: subs.embed && !words,
            ..subs.clone()
        };
        // How yt-dlp chooses the formats for the engine (#769): the same choice, merge and
        // conversion as the download's run, without downloading.
        let mut choose: Vec<String> = vec![
            "-f".into(),
            format.clone(),
            "-o".into(),
            output.to_string_lossy().into_owned(),
            "--no-playlist".into(),
        ];
        choose.extend(take.choosing().map(String::from));
        let mut ours: Vec<String> = vec![
            "-f".into(),
            format,
            "-o".into(),
            output.to_string_lossy().into_owned(),
            "--no-playlist".into(),
            "--newline".into(),
            // `--print` makes yt-dlp quiet; this keeps the progress lines.
            "--progress".into(),
            "--continue".into(),
            "--no-mtime".into(),
            "--progress-template".into(),
            PROGRESS.into(),
            "--progress-template".into(),
            FINISHING.into(),
            "--print".into(),
            FINAL.into(),
            "--print".into(),
            QUALITY.into(),
        ];
        ours.extend(limit_args(rate));
        if words {
            ours.extend(["--skip-download".into(), "--ignore-no-formats-error".into()]);
        }
        // A part of the video, a live broadcast from its start (take.rs).
        ours.extend(take.args());
        // A subtitles-only second run, for the ones a site refuses (#68): the same output name.
        let mut retry_base: Vec<String> = vec![
            "-o".into(),
            output.to_string_lossy().into_owned(),
            "--no-playlist".into(),
        ];
        match convert {
            Some(a) => {
                let x = ["-x".into(), "--audio-format".into(), a.format.into()];
                ours.extend(x.clone());
                choose.extend(x);
                if let Some(q) = a.quality {
                    ours.extend(["--audio-quality".into(), q]);
                }
            }
            // Languages wanted on any video are asked for once this one's are known
            // (`SubsAsked::on`).
            None if subs.wanted => {}
            None => ours.extend(subtitle_args(subs, ffmpeg.is_some())),
        }
        retry_base.extend(theirs.iter().cloned());
        ours.extend(theirs.iter().cloned());
        choose.extend(theirs.iter().cloned());
        if let Some(dir) = ffmpeg.and_then(Path::parent) {
            let merge = [
                "--ffmpeg-location".into(),
                dir.to_string_lossy().into_owned(),
                "--merge-output-format".into(),
                holder.into(),
            ];
            ours.extend(merge.clone());
            // One file that carries both is put in it too, nothing encoded again.
            if holder == "mkv" {
                ours.extend(["--remux-video".into(), holder.into()]);
            }
            choose.extend(merge);
            retry_base.extend([
                "--ffmpeg-location".into(),
                dir.to_string_lossy().into_owned(),
            ]);
        }
        // With the engine, every HLS stream is yt-dlp's hlsnative's (`--hls-prefer-native`): the
        // engine joins its pieces as hlsnative does, and yt-dlp's fixups after it then follow
        // (a live one hlsnative hands to ffmpeg, as before).
        if engine {
            ours.push("--hls-prefer-native".into());
            choose.push("--hls-prefer-native".into());
        }
        let retry = with_subs.then(|| SubsRetry {
            automatic: subs.automatic,
            with_uploaders: subs.with_uploaders,
            embed: subs.embed && ffmpeg.is_some(),
            ffmpeg: ffmpeg.is_some(),
            base: retry_base,
        });
        for a in retry.iter().flat_map(|r| r.base.iter()) {
            proc::safe(a)?;
        }
        for a in ours.iter().chain(&choose) {
            proc::safe(a)?;
        }
        // The engine's streams are there before yt-dlp's run: it fixes them up all the same
        // (`--fixup force`; by default only what it downloaded itself), as after its own
        // download: a DASH M4A sound, HLS pieces' MPEG-TS in an MP4.
        // Not a stream wanted as it is sent: it is named for what it holds then.
        if sent || engine {
            let fix = if sent { "never" } else { "force" };
            ours.extend(["--fixup".into(), fix.into()]);
        }
        let pick = Pick {
            selector: selector_of(&choose).unwrap_or_default().to_owned(),
            dir: dir.to_owned(),
            stem: stem.to_owned(),
            merge: ffmpeg.and_then(Path::parent).is_some(),
        };
        let wish = retry.as_ref().filter(|_| subs.wanted);
        let subs = SubsAsked {
            wish: wish.map(|_| subs.clone()),
            retry,
        };
        Ok(Plan {
            ours,
            choose,
            pick,
            subs,
            expected,
            recording: None,
            after: After::default(),
        })
    }
}

/// End yt-dlp and everything it started (#79): whenever the download is given up, nothing may
/// go on downloading unseen (Windows: its job, the launcher's child and ffmpeg with it).
pub(super) fn end(child: &Child) {
    let mut slot = child.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(mut s) = slot.take() {
        s.kill();
    }
}

/// The format selector in yt-dlp's arguments (`-f <selector>`).
pub(super) fn selector_of(ours: &[String]) -> Option<&str> {
    ours.iter()
        .position(|a| a == "-f")
        .and_then(|i| ours.get(i + 1))
        .map(String::as_str)
}

/// `ours` with another format selector.
pub(super) fn with_selector(ours: &[String], selector: &str) -> Vec<String> {
    let mut out = ours.to_vec();
    if let Some(i) = out.iter().position(|a| a == "-f")
        && let Some(s) = out.get_mut(i + 1)
    {
        *s = selector.to_owned();
    }
    out
}

/// The nearest quality to a choice from the window (`bv*[height=1080]+ba/b[height=1080]`) when
/// that one isn't offered (#94: the servers this PC reaches don't serve it): the best at or below
/// that height, else the best video there is, always a video (`b` alone would take a sound-only
/// format when no video is left; live 2026-11-05). None when the choice names no height.
pub(super) fn relaxed(selector: &str) -> Option<String> {
    selector.contains("[height=").then(|| {
        let below = selector.replace("[height=", "[height<=");
        let any = crate::resolve::stereo_first(&crate::resolve::files_first("bv*+ba"));
        format!("{below}/{any}/bv*")
    })
}

/// Runs the download, and again when a run fails in a way a new look-up can mend:
/// - a media server yt-dlp couldn't reach (it resolved when looked up, then didn't: #94) is
///   treated as dead, so its streams move to an alternative;
/// - a run whose links had to be moved to other servers gets one fresh look-up (new links, often
///   other servers: YouTube's alternatives refuse some streams some of the time);
/// - the chosen quality not offered at all (left out by the move, #94) falls back to the nearest
///   one below it, said in the log; never the whole download's failure while another quality
///   is there;
/// - no video left at all after the move: once more on the page's own servers, unmoved;
/// - a live broadcast's recording that broke off, or seems over: on_air.rs;
/// - the site refuses the streams of a page looked up with the browser's cookies (YouTube ties
///   them to the session): once more without them.
///
/// Whenever it is given up, yt-dlp's whole job is ended (#79).
#[allow(clippy::too_many_arguments)]
pub(super) fn supervise(
    exe: &Path,
    url: &str,
    ours: &[String],
    browser: &[String],
    progress: &Mutex<Progress>,
    child: &Child,
    expected: Option<u64>,
    subs: &SubsAsked,
    preloaded: Option<Preloaded>,
    engine: Option<&ByEngine>,
    recording: Option<&Arc<Recording>>,
    after: &After,
) {
    // The first run only: a run after it looks the page up afresh (links expire).
    let mut preloaded = preloaded;
    let mut ours = ours.to_vec();
    let mut dead: std::collections::BTreeSet<String> = Default::default();
    let mut looked_again = false;
    let mut relaxed_to: Option<String> = None;
    let mut cut_off = 0u32;
    let mut reroute = true;
    let mut cookies = Cookies::default();
    let mut extras = Extras::default();
    let mut last = String::from("yt-dlp stopped");
    let mut breaks = on_air::Breaks::default();
    let mut tries = 0;
    while tries < 5 {
        tries += 1;
        let page = preloaded.take();
        match attempt(
            exe,
            url,
            &ours,
            browser,
            progress,
            child,
            expected,
            subs,
            &mut dead,
            reroute,
            page.as_ref(),
            engine,
            recording,
            &mut cookies,
            &mut extras,
            after,
        ) {
            Attempt::Stopped => return,
            Attempt::Done(f, problems, quality) => {
                end(child);
                if let Some(rec) = recording.filter(|r| r.on()) {
                    if rec.holds_all() {
                        return ended(rec, f, problems, progress);
                    }
                    // Not proof that the broadcast is over (on_air.rs).
                    rec.finished(f, problems);
                    last = "it broke off again and again".into();
                    match breaks.next(rec, None, progress) {
                        on_air::Next::Again => tries = 0,
                        on_air::Next::Stopped => return,
                        _ => break,
                    }
                    continue;
                }
                // Named for what it holds (#569): HLS pieces joined without ffmpeg.
                let f = named_for_content(f);
                progress.lock().unwrap().finishing = true;
                extras.heard(quality.as_deref());
                give(&f, &extras, after);
                per_chapter(&f, &extras, after, progress);
                if relaxed_to.is_some()
                    && let Some(q) = quality
                {
                    note(progress, format!("Downloaded {q} instead"));
                }
                // The saved file's own size: a merged video or a converted MP3 isn't the size
                // of what came down.
                let saved = std::fs::metadata(&f).ok().map(|m| m.len());
                let side = beside(&f, &ours);
                let mut p = progress.lock().unwrap();
                if p.state != State::Stopped {
                    p.speed = 0.0;
                    p.side_files = side;
                    p.sub_problems = problems;
                    if let Some(len) = saved {
                        p.total = Some(len);
                        p.exact = Some(true);
                        p.downloaded = len;
                    }
                    p.state = State::Done(f);
                }
                return;
            }
            Attempt::Failed { error, rerouted } => {
                end(child);
                let error = match recording.filter(|r| r.on()) {
                    Some(rec) => rec.why(error),
                    None => error,
                };
                let gone: Vec<String> = servers::unreachable_in(&error)
                    .into_iter()
                    .filter(|h| !dead.contains(h))
                    .collect();
                if let Some(rec) = recording.filter(|r| r.on())
                    && !servers::format_unavailable(&error)
                {
                    if recorded::broadcast_over(&error) {
                        last = error;
                        break;
                    }
                    let next = breaks.next(rec, Some(&error), progress);
                    last.clone_from(&error);
                    match next {
                        on_air::Next::Again => {
                            tries = 0;
                            dead.extend(gone);
                            continue;
                        }
                        on_air::Next::Stopped => return,
                        on_air::Next::Enough => break,
                        on_air::Next::Failed => {}
                    }
                }
                // On the page's own servers (no moving any more), an unreachable one is the end:
                // another look-up would go to it again (live 2026-11-05).
                if !gone.is_empty() && reroute {
                    for h in &gone {
                        note(
                            progress,
                            format!(
                                "The server {h} couldn't be reached; looking the page up again without it"
                            ),
                        );
                    }
                    dead.extend(gone);
                } else if servers::format_unavailable(&error) && rerouted && !looked_again {
                    looked_again = true;
                    note(progress, format!("{error}; looking the page up again"));
                } else if servers::format_unavailable(&error)
                    && relaxed_to.is_none()
                    && let Some(sel) = selector_of(&ours).and_then(relaxed)
                {
                    note(
                        progress,
                        "The chosen quality isn't offered by the servers this computer can reach; downloading the nearest quality below it".into(),
                    );
                    ours = with_selector(&ours, &sel);
                    relaxed_to = Some(sel);
                } else if servers::format_unavailable(&error) && rerouted && reroute {
                    note(
                        progress,
                        "No video the servers this computer can reach serve is left; trying the page's own servers".into(),
                    );
                    reroute = false;
                } else if servers::cut_off(&error) && cut_off < CUT_OFF {
                    cut_off += 1;
                    note(
                        progress,
                        "The connection was cut off; going on with what came".into(),
                    );
                    if !pause(CUT_WAIT * cut_off, progress) {
                        return;
                    }
                } else if rerouted && !looked_again {
                    looked_again = true;
                    note(progress, format!("{error}; looking the page up again"));
                } else if cookies.refused_with(&error, browser) {
                    cookies.left_out = true;
                    note(
                        progress,
                        format!("{error}; looking the page up again without your sign-in"),
                    );
                } else {
                    last = error;
                    break;
                }
                last = error;
            }
        }
    }
    end(child);
    // What was recorded of a broadcast is the download, not a failure.
    let recorded = recording.filter(|r| r.on());
    if recorded.is_some_and(|rec| over(rec, &last, progress)) {
        return;
    }
    let mut p = progress.lock().unwrap();
    p.finishing = false;
    if p.state != State::Stopped {
        p.speed = 0.0;
        p.failure = Some(match recorded {
            Some(_) => failure_of_recording(&last),
            None => failure_of(&last),
        });
        // Its words, details and all, in the download's log; the person reads plain words.
        p.events
            .push((std::time::SystemTime::now(), format!("Failed: {last}")));
        p.state = State::Failed(last);
    }
}

/// The browser's cookies in a download's runs.
#[derive(Default)]
pub(super) struct Cookies {
    /// Left out from here on: the site refused them, or they can't be read.
    left_out: bool,
    /// This run had its page: a refusal after it is the streams', not the page's (whose look-up
    /// has tried without them already).
    page: bool,
}

impl Cookies {
    /// Whether `error` is a refusal that may not come without the cookies these runs have.
    fn refused_with(&self, error: &str, browser: &[String]) -> bool {
        !self.left_out
            && self.page
            && proc::with_cookies(browser, proc::browser_cookies().as_ref())
            && proc::Cookieless::of(error) == Some(proc::Cookieless::Refused)
    }

    /// `args` as this run gives them.
    fn args(&self, args: &[String]) -> Vec<String> {
        if self.left_out {
            proc::without_cookies(args)
        } else {
            args.to_vec()
        }
    }
}

/// Run yt-dlp with `ours` on the page looked up into `file`, following its progress with
/// `meter`. None: stopped before or while it ran.
pub(super) fn run(
    exe: &Path,
    ours: &[String],
    file: &Path,
    progress: &Mutex<Progress>,
    child: &Child,
    mut meter: Option<&mut Meter>,
) -> Result<Option<Ran>, String> {
    let stdout = {
        // Under the child's lock: stop() either came first (nothing starts) or finds the child
        // to kill.
        let mut slot = child.lock().unwrap();
        if progress.lock().unwrap().state == State::Stopped {
            return Ok(None);
        }
        let spawned =
            proc::ytdlp_info(exe, &[], ours, file).and_then(|cmd| proc::spawn(cmd, "yt-dlp"));
        match spawned {
            Ok(mut s) => {
                let out = s.child.stdout.take().expect("piped");
                *slot = Some(s);
                out
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let mut saved = None;
    let mut quality = None;
    // Every line to the end, read as bytes (#79): a line that isn't UTF-8 (a title in a legacy
    // code page) used to end the reading there, while yt-dlp went on; it is read leniently now,
    // and the saved file is also found by its name (`attempt`).
    // (No longer than the helper runs: what it started may keep its output open.)
    let mut reader = BufReader::new(proc::reading(stdout, proc::has_ended(child)));
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let text = String::from_utf8_lossy(&buf);
        let line = text.trim_end_matches(['\r', '\n']);
        if let Some(rest) = line.strip_prefix("MDMF ") {
            saved = Some(PathBuf::from(rest.trim()));
        } else if let Some(rest) = line.strip_prefix("MDMQ ") {
            if let Some(m) = meter.as_deref_mut() {
                m.quality(rest);
            }
            quality = Some(rest.trim().to_owned());
        } else if line.starts_with("MDMS ") {
            let mut p = progress.lock().unwrap();
            p.finishing = true;
            p.speed = 0.0;
        } else if let Some(rest) = line.strip_prefix("MDMP ")
            && let Some(m) = meter.as_deref_mut()
        {
            m.line(rest, &mut progress.lock().unwrap());
        }
    }
    // Poll (the lock is free in between, so stop() can still kill it).
    let status = loop {
        let mut slot = child.lock().unwrap();
        let Some(s) = slot.as_mut() else {
            break Err(std::io::Error::other("yt-dlp is gone"));
        };
        match s.child.try_wait() {
            Ok(Some(s)) => break Ok(s),
            Ok(None) => {}
            Err(e) => break Err(e),
        }
        drop(slot);
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    std::thread::sleep(std::time::Duration::from_millis(50));
    if progress.lock().unwrap().state == State::Stopped {
        return Ok(None);
    }
    let slot = child.lock().unwrap();
    let (warnings, failure) = slot.as_ref().map_or_else(
        || (Vec::new(), "yt-dlp stopped".to_owned()),
        |s| (s.warnings(), s.failure().to_string()),
    );
    Ok(Some(Ran {
        status,
        saved,
        quality,
        warnings,
        failure,
    }))
}

/// How often a download whose connection was cut off goes on by itself, and how long it waits
/// before the first time (twice that before the next).
const CUT_OFF: u32 = 2;
const CUT_WAIT: Duration = Duration::from_secs(2);

/// Wait `d`, or less if the download is stopped meanwhile (false then).
pub(super) fn pause(d: std::time::Duration, progress: &Mutex<Progress>) -> bool {
    let end = std::time::Instant::now() + d;
    while std::time::Instant::now() < end {
        if progress.lock().unwrap().state != State::Running {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    progress.lock().unwrap().state == State::Running
}

/// One run: look the page up (or take the quality menu's look-up, `preloaded`), move links off
/// unreachable servers (and off `dead`, the ones an earlier run couldn't reach), download from
/// that list. Subtitles the site refused are asked for again after a pause ([`Settle`]), beside
/// the video; the ones still refused, and those wanted that it hasn't got, are reported with it,
/// never failing it.
#[allow(clippy::too_many_arguments)]
pub(super) fn attempt(
    exe: &Path,
    url: &str,
    ours: &[String],
    browser: &[String],
    progress: &Mutex<Progress>,
    child: &Child,
    expected: Option<u64>,
    subs: &SubsAsked,
    dead: &mut std::collections::BTreeSet<String>,
    reroute: bool,
    preloaded: Option<&Preloaded>,
    engine: Option<&ByEngine>,
    recording: Option<&Arc<Recording>>,
    cookies: &mut Cookies,
    extras: &mut Extras,
    after: &After,
) -> Attempt {
    let failed = |error: String, rerouted: bool| Attempt::Failed { error, rerouted };
    let t = Instant::now();
    let menu = preloaded.and_then(|p| preloaded_page(p, progress));
    let from_menu = menu.is_some();
    let page = match menu {
        Some(page) => Ok(page),
        // Stopped while waiting for it: nothing more to do.
        None if progress.lock().unwrap().state == State::Stopped => return Attempt::Stopped,
        None => look_up(exe, url, &cookies.args(browser)),
    };
    cookies.page = page.is_ok();
    let mut info = match page {
        Ok((v, without_cookies)) => {
            if let Some(why) = without_cookies {
                if let Some(text) = why.note() {
                    note(progress, text.into());
                }
                cookies.left_out |= why.for_all();
            }
            v
        }
        Err(e) => return failed(e, false),
    };
    if let Some(rec) = recording {
        if rec.is_over(&info, after.engine.as_ref()) {
            return failed(on_air::OVER.into(), false);
        }
        rec.page(&info);
    }
    *extras = Extras::of(&info, after.section);
    tracing::info!(
        "start time: video: page at hand in {} ms ({})",
        t.elapsed().as_millis(),
        if from_menu {
            "the quality menu's look-up"
        } else {
            "looked up"
        }
    );
    // With DDM's engine the servers are checked beside its first connections (`Watch`), not
    // before them: a server that answers costs the start nothing.
    let lazy = engine.is_some() && reroute && dead.is_empty();
    let mut rerouted = false;
    if !lazy {
        let t = Instant::now();
        let changed = moved(&mut info, dead, reroute);
        if reroute {
            tracing::info!(
                "start time: video: media servers checked in {} ms",
                t.elapsed().as_millis()
            );
        }
        say_moved(progress, &changed);
        rerouted = !changed.is_empty();
    }
    // Languages wanted on any video: what this one has of them.
    let browser = cookies.args(browser);
    let browser = browser.as_slice();
    let SubsHere {
        ours,
        mut retry,
        missing,
    } = subs.on(&cookies.args(ours), &info);
    if let Some(r) = &mut retry {
        r.base = cookies.args(&r.base);
    }
    let ours = ours.as_slice();
    // Written only once yt-dlp is to read it.
    let mut file = InfoFile::new();
    // DDM's engine downloads the streams (#769); yt-dlp then finds them in place.
    let mut by_engine = false;
    if let Some(e) = engine {
        let selector = selector_of(ours).unwrap_or_default();
        let (engined, moved_now) = e.fetch(
            exe, url, browser, selector, &mut info, &mut file, progress, dead, reroute, lazy,
        );
        rerouted |= moved_now;
        match engined {
            Engined::Ready(ready) => {
                let (chosen, plan) = *ready;
                by_engine = true;
                // The streams are in place: what is left is joining them.
                progress.lock().unwrap().finishing = true;
                if let Some(done) = finished(&chosen, &plan, ours, extras, after, progress) {
                    return without(done, missing, progress);
                }
            }
            Engined::Helper(why) => {
                note(
                    progress,
                    format!(
                        "This video is downloaded without DDM's own downloader: {}",
                        why.english()
                    ),
                );
                if let Some(rec) = recording.filter(|_| why == crate::streams::Helper::Live) {
                    rec.turn_on();
                }
                progress.lock().unwrap().helper = Some(why);
            }
            Engined::Stopped => return Attempt::Stopped,
            Engined::Failed(error) => return failed(error, rerouted),
        }
    }
    let file = match file.of(&info) {
        Ok(f) => f,
        Err(e) => return failed(e, rerouted),
    };
    let mut meter = Meter::new(expected);
    // The streams are in place: what yt-dlp says of them isn't the download's progress.
    let meter = (!by_engine).then_some(&mut meter);
    // A machine translation asked for (YouTube's English of an Indonesian video's captions)
    // comes with the captions it translates, in the same run: YouTube refuses its translations
    // to programs more often than not, and those are then saved in its place (or into the video,
    // as asked).
    let originals = translation_originals(ours, &info);
    let mut ours = with_originals(ours, &originals);
    // Translations are asked for in turn, one video at a time (`pace`); a site refusing them all
    // isn't asked for this one's.
    let site = pace::site_of(&ours, &info);
    let mut skipped: Vec<String> = Vec::new();
    let turn = match site.as_deref().map(|s| pace::ask(s, progress)) {
        Some(pace::Ask::Now(turn)) => Some(turn),
        Some(pace::Ask::Not) => {
            skipped = originals.iter().map(|o| o.translated.clone()).collect();
            ours = without_codes(&ours, &skipped);
            None
        }
        Some(pace::Ask::Stopped) => return Attempt::Stopped,
        None => None,
    };
    // Held while the run fetches them, not for as long as a whole video takes.
    let turn = turn.filter(|_| by_engine);
    // Before each run: it would record over what an earlier one left.
    if let Some(rec) = recording.filter(|r| r.on()) {
        ours = match rec.begin_run(ours, &info) {
            Ok(Some(ours)) => ours,
            Ok(None) => return Attempt::Stopped,
            Err(e) => return failed(e, false),
        };
    }
    let ours = ours.as_slice();
    let t = Instant::now();
    let ran = match run(exe, ours, &file, progress, child, meter) {
        Ok(Some(r)) => r,
        Ok(None) => return Attempt::Stopped,
        Err(e) => return failed(e, rerouted),
    };
    drop(turn);
    if by_engine {
        tracing::info!(
            "start time: video: the helper's run after the streams took {} ms",
            t.elapsed().as_millis()
        );
    }
    let quality = ran.quality.clone();
    if let Some(rec) = recording {
        rec.took(quality.as_deref());
    }
    let words = alone(ours);
    let video = match (&ran.status, ran.saved) {
        (Ok(s), _) if s.success() && words => match named_in(ours) {
            Some((dir, stem)) => dir.join(format!("{stem}.srt")),
            None => return failed("its file has no name".into(), rerouted),
        },
        // `--ignore-errors` (subtitles asked) lets yt-dlp end well with no file: the file
        // itself is the proof.
        (Ok(s), Some(f)) if s.success() && f.is_file() => f,
        // It said where, in a form that names no file (#79), or didn't say: our own name for it.
        (Ok(s), _) if s.success() && saved_by_name(ours).is_some() => {
            saved_by_name(ours).expect("just found")
        }
        (Ok(s), Some(_)) if s.success() => {
            return failed(
                "the video was saved, it was said, but its file isn't there".into(),
                rerouted,
            );
        }
        (Ok(s), None) if s.success() => {
            return failed(
                "where the video's file was saved wasn't said".into(),
                rerouted,
            );
        }
        _ => return failed(ran.failure, rerouted),
    };
    let problems = Settle {
        exe,
        file: &file,
        info: &info,
        progress,
        child,
        video: &video,
        retry: retry.as_ref(),
        originals: &originals,
        site: site.as_deref(),
        skipped: &skipped,
    }
    .run(&ran.warnings);
    if words {
        *extras = Extras::default();
        return without(
            ended_alone(ours, problems, !missing.is_empty()),
            missing,
            progress,
        );
    }
    without(Attempt::Done(video, problems, quality), missing, progress)
}

/// `done`, the video saved without the languages `missing` from it.
fn without(done: Attempt, missing: Vec<SubProblem>, progress: &Mutex<Progress>) -> Attempt {
    let Attempt::Done(video, mut problems, quality) = done else {
        return done;
    };
    for m in &missing {
        note(
            progress,
            format!("This video has no subtitles in {}", m.name),
        );
    }
    problems.extend(missing);
    Attempt::Done(video, problems, quality)
}

/// yt-dlp's choice (`-O "%()j"` after its format selection) on the page looked up into `file`,
/// with `args` (the choice's `-f`, `-o`, merge and conversion, the browser's context).
pub(super) fn choose(
    exe: &Path,
    args: &[String],
    file: &Path,
) -> Result<serde_json::Value, String> {
    let mut ours = args.to_vec();
    ours.extend(["-O".into(), CHOICE.into()]);
    let cmd = proc::ytdlp_info(exe, &[], &ours, file).map_err(|e| e.to_string())?;
    let out = proc::output(cmd, "yt-dlp", Duration::from_secs(90)).map_err(|e| e.to_string())?;
    String::from_utf8_lossy(&out)
        .lines()
        .find_map(|l| l.strip_prefix("MDMJ "))
        .and_then(|j| serde_json::from_str(j).ok())
        .ok_or_else(|| "the page gave no choice of formats".to_owned())
}

/// A line for the download's log (English, as yt-dlp's own).
pub(super) fn note(progress: &Mutex<Progress>, text: String) {
    progress
        .lock()
        .unwrap()
        .events
        .push((std::time::SystemTime::now(), text));
}

/// yt-dlp's speed when it downloads by itself (#708; DDM's engine downloads every other video,
/// #769): at most `rate` bytes/s.
pub fn limit_args(rate: Option<u64>) -> Vec<String> {
    rate.map(|r| vec!["--limit-rate".into(), r.to_string()])
        .unwrap_or_default()
}

/// A job's run on its own thread: yt-dlp supervised as `plan` says (`theirs`: what the browser's
/// request carried). A panic in it ends the download, never leaving it "running" (#79).
#[allow(clippy::too_many_arguments)]
pub(super) fn run_job(
    exe: &Path,
    url: &str,
    plan: &Plan,
    theirs: &[String],
    progress: &Mutex<Progress>,
    child: &Child,
    preloaded: Option<Preloaded>,
    by_engine: Option<ByEngine>,
) {
    let supervised = std::panic::AssertUnwindSafe(|| {
        supervise(
            exe,
            url,
            &plan.ours,
            theirs,
            progress,
            child,
            plan.expected,
            &plan.subs,
            preloaded,
            by_engine.as_ref(),
            plan.recording.as_ref(),
            &plan.after,
        )
    });
    if std::panic::catch_unwind(supervised).is_err() {
        // Given up: nothing may go on downloading unseen (#79).
        end(child);
        if let Some(b) = &by_engine {
            b.current.cancel();
        }
        let mut p = progress.lock().unwrap_or_else(|e| e.into_inner());
        if p.state == State::Running {
            p.speed = 0.0;
            p.failure = Some(Failure::Tool("internal error".into()));
            p.state = State::Failed("the video download stopped on an internal error".into());
        }
    }
}
