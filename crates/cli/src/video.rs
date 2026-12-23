//! `video-info` and `video-get`: a page's video looked up and downloaded with yt-dlp, its streams by
//! DDM's engine (#769), its subtitles (#68).

use super::*;

// `VideoInfo`'s arguments; its help is the doc comment on its variant of `Cmd`.
#[derive(Args)]
pub(super) struct VideoInfo {
    /// The page's address (YouTube, Vimeo, ...).
    url: String,
}

impl VideoInfo {
    pub(super) async fn run(self, json: bool) -> anyhow::Result<()> {
        let VideoInfo { url } = self;
        let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
        let tool = mdm_tools::installed(&dir).ok_or_else(|| {
            anyhow::anyhow!("DDM can't download videos yet (install-video-helper)")
        })?;
        let v = match mdm_tools::resolve::look_up(&tool.exe, &url, &Default::default())? {
            mdm_tools::resolve::Looked::Video(v) => v,
            mdm_tools::resolve::Looked::List(l) => {
                let size = l.total.map_or(String::new(), |n| format!(", {n} videos"));
                if json {
                    emit(json!({ "list": l.title, "total": l.total }));
                } else {
                    println!("{}: a list of videos{size}; see playlist-info", l.title);
                }
                return Ok(());
            }
        };
        let merge = mdm_tools::ffmpeg::installed(&dir).is_some();
        let choices = mdm_tools::resolve::choices(&v, merge);
        // The subtitles a person would be offered (the automatic ones: the spoken
        // language's and English).
        let subs = mdm_tools::resolve::sub_choices(&v, &["en"]);
        if json {
            let choices: Vec<_> = choices
                .iter()
                .map(|c| json!({ "label": c.label, "format": c.selector, "size": c.size }))
                .collect();
            let subs: Vec<_> = subs
                .iter()
                .map(|s| json!({ "code": s.code, "name": s.name, "automatic": s.automatic }))
                .collect();
            emit(json!({ "title": v.title, "choices": choices, "subtitles": subs }));
            return Ok(());
        }
        println!("{}", v.title);
        for c in choices {
            let size = c.size.map_or(String::new(), |s| format!("  ~{}", mb(s)));
            println!("  {}{size}    -f \"{}\"", c.label, c.selector);
        }
        if !subs.is_empty() {
            println!("subtitles:");
            for s in subs {
                let auto = if s.automatic { "  --auto-subs" } else { "" };
                println!("  {}    --subs {}{auto}", s.name, s.code);
            }
        }
        Ok(())
    }
}

// `VideoGet`'s arguments; its help is the doc comment on its variant of `Cmd`.
#[derive(Args)]
pub(super) struct VideoGet {
    /// The page's address.
    url: String,
    /// Which quality: a choice's selector from `video-info` (e.g. "b[height=360]"); by default
    /// the best picture joined with the best sound ("bv*+ba/b"; without the joining and
    /// converting helper the best single file, "b"); "ba" the sound alone as the site has it
    /// (not converted);
    /// "mp3:320", "mp3:256", "mp3:192" or "mp3:128" the sound as an MP3 at that bitrate,
    /// "mp3:0" at its best variable one; "opus:" as Opus; "flac:" as FLAC (lossless, but it
    /// can't add quality a lossy source doesn't have). Conversions need the joining and converting
    /// helper.
    #[arg(short, long)]
    format: Option<String>,
    /// Folder to save into.
    #[arg(short, long, default_value = ".")]
    output: PathBuf,
    /// Subtitles to save beside the video: language codes from `video-info`, separated by
    /// commas ("en,fr"), "all" for every one the uploader gave, or "none".
    #[arg(long, default_value = "none")]
    subs: String,
    /// Take the subtitles from the site's automatic captions instead of the uploader's.
    #[arg(long)]
    auto_subs: bool,
    /// Put the subtitles into the video file instead of beside it (needs the joining
    /// and converting helper; MP4/MKV).
    #[arg(long)]
    embed_subs: bool,
    /// Connections per stream (1 to 128), as `get`'s: DDM's engine downloads the streams
    /// DDM finds (#769), one in pieces (HLS, DASH) this many pieces at once.
    #[arg(short, long, default_value_t = Options::default().max_connections,
          value_parser = clap::value_parser!(u32).range(1..=MAX_CONNECTIONS_UNLOCKED as i64))]
    connections: u32,
    /// The network adapter the downloads go through (#35), as `get --adapter`: the
    /// engine's connections, and the video helper's (and the joining helper it starts). Without
    /// it, the one chosen in the app's Options → Proxy / Socks, if any.
    #[arg(long)]
    adapter: Option<String>,
    /// Only a part of the video, `START-END` in h:mm:ss, m:ss or seconds ("1:00-2:30"; "1:00-"
    /// to its end, "-0:45" from its start). The file name gets the part. Needs the joining and
    /// converting helper.
    #[arg(long, value_name = "START-END")]
    section: Option<String>,
    /// With --section: cut exactly at the times (slower: the pictures around the cuts are made
    /// again), not at the nearest keyframes.
    #[arg(long, requires = "section")]
    exact_cut: bool,
    /// A live broadcast: record it from its start (as far back as the site keeps it), not from
    /// now. Ctrl+C stops the recording and keeps what came.
    #[arg(long, conflicts_with = "section")]
    live_from_start: bool,
}

impl VideoGet {
    pub(super) async fn run(self, json: bool, app: Option<&dyn FromApp>) -> anyhow::Result<()> {
        let VideoGet {
            url,
            format,
            output,
            subs,
            auto_subs,
            embed_subs,
            connections,
            adapter,
            section,
            exact_cut,
            live_from_start,
        } = self;
        // Whole: the helpers run in a folder of DDM's.
        let output = mdm_tools::proc::absolute(&output);
        // The part's times, checked before anything is looked up.
        let section = match section.as_deref() {
            Some(range) => mdm_tools::video::parse_range(range)
                .map_err(|e| anyhow::anyhow!("--section {range}: {}", e.english()))?,
            None => None,
        };
        let way = hold(app, adapter.as_deref()).await?;
        let subs = subs_arg(&subs, auto_subs, embed_subs);
        let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
        let tool = mdm_tools::installed(&dir).ok_or_else(|| {
            anyhow::anyhow!("DDM can't download videos yet (install-video-helper)")
        })?;
        let ffmpeg = mdm_tools::ffmpeg::installed(&dir).map(|f| f.exe);
        let v = mdm_tools::resolve::resolve(&tool.exe, &url, &Default::default())?;
        if format.is_none() && ffmpeg.is_none() && only_apart(&v) {
            anyhow::bail!(
                "this site keeps the picture and the sound apart: joining them needs \
                 install-join-helper (or -f for one of them alone)"
            );
        }
        let format = format.unwrap_or_else(|| best(ffmpeg.is_some()).to_owned());
        // The part within the video's length; a live broadcast recorded, from its start or now.
        let section = match section {
            Some(s) => s
                .within(v.duration)
                .map_err(|e| anyhow::anyhow!("--section: {}", e.english()))?,
            None => None,
        };
        if v.live && section.is_some() {
            anyhow::bail!("--section: a live broadcast has no end yet to take a part of");
        }
        if live_from_start && !v.live {
            eprintln!("not a live broadcast: --live-from-start is left out");
        }
        let take = mdm_tools::video::Take {
            section,
            exact: exact_cut,
            live: v.live.then_some(if live_from_start {
                mdm_tools::video::LiveFrom::Start
            } else {
                mdm_tools::video::LiveFrom::Now
            }),
            ..Default::default()
        };
        // A stem no file in the folder has, whatever the extension: yt-dlp takes any
        // `<stem>.*` there as its own (#32). The extension only sizes the name.
        let ext = mdm_tools::resolve::audio_conversion(&format).map_or("mp4", |a| a.format);
        let name = format!(
            "{}{}.{ext}",
            mdm_engine::naming::sanitize(&v.title),
            take.name_mark().unwrap_or_default()
        );
        let free = mdm_engine::naming::stem_destination(&output, &name, |_| false);
        let stem = free
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "video".into());
        let job = mdm_tools::video::VideoJob::start_with(
            &tool.exe,
            &url,
            &format,
            &output,
            &stem,
            None,
            ffmpeg.as_deref(),
            // No size shown here: the progress steadies itself (video::Meter).
            None,
            &Default::default(),
            &subs,
            None,
            Some(video_engine(connections, &way)),
            &take,
        )?;
        // A recording: Ctrl+C stops it, and what came is kept.
        let interrupted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        if job.is_recording() {
            let flag = interrupted.clone();
            tokio::spawn(async move {
                if tokio::signal::ctrl_c().await.is_ok() {
                    flag.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            });
            eprintln!("recording the live broadcast; Ctrl+C stops it and keeps what came");
        }
        let mut stopping = false;
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            if !stopping && interrupted.load(std::sync::atomic::Ordering::SeqCst) {
                stopping = true;
                job.stop();
            }
            let p = job.progress();
            if json {
                emit(json!({
                    "event": "progress",
                    "downloaded": p.downloaded,
                    "size": p.total,
                    "speed": p.speed as u64,
                }));
            } else if let Some(for_) = job.recording_for() {
                let waits = if job.on_air().waiting {
                    " (waiting for the broadcast)"
                } else {
                    ""
                };
                eprint!(
                    "\rrecording {}  {} bytes{waits}      ",
                    mdm_tools::video::clock(for_.as_secs()),
                    p.downloaded
                );
            } else {
                eprint!(
                    "\r{} / {}  {:.0} KB/s      ",
                    p.downloaded,
                    p.total.map_or("?".into(), |t| t.to_string()),
                    p.speed / 1024.0
                );
            }
            match p.state {
                mdm_tools::video::State::Running => {}
                mdm_tools::video::State::Done(f) => {
                    // Subtitles the site refused: the video is saved all the same (#68).
                    let problems: Vec<(String, String, String, bool)> = p
                        .sub_problems
                        .iter()
                        .map(|s| {
                            let why = match (&s.reason, &s.instead) {
                                (mdm_tools::video::SubReason::TooManyRequests, _) => {
                                    "the site refused (too many requests)".to_owned()
                                }
                                (mdm_tools::video::SubReason::Translation, Some(o)) => {
                                    format!(
                                        "the site refused its automatic translation; the subtitles in {o} were saved instead"
                                    )
                                }
                                (mdm_tools::video::SubReason::Translation, None) => {
                                    "the site refused its automatic translation".to_owned()
                                }
                                (mdm_tools::video::SubReason::NotThere, _) => {
                                    "the video has none".to_owned()
                                }
                                (mdm_tools::video::SubReason::Other(w), _) => w.clone(),
                            };
                            (s.code.clone(), s.name.clone(), why, s.beside)
                        })
                        .collect();
                    if json {
                        let problems: Vec<_> = problems
                            .iter()
                            .map(|(code, name, why, beside)| {
                                json!({ "code": code, "name": name, "reason": why, "beside": beside })
                            })
                            .collect();
                        emit(json!({
                            "event": "done",
                            "path": f,
                            "subtitles": p.side_files,
                            "subtitle_problems": problems,
                        }));
                    } else {
                        eprintln!();
                        println!("saved {}", f.display());
                        for s in &p.side_files {
                            println!("saved {}", s.display());
                        }
                        for (code, name, why, beside) in problems {
                            if beside {
                                println!(
                                    "subtitles in {name} ({code}) came on a second try: beside the video, not in it"
                                );
                            } else {
                                println!(
                                    "subtitles in {name} ({code}) couldn't be downloaded: {why}"
                                );
                            }
                        }
                    }
                    return Ok(());
                }
                other => anyhow::bail!("{other:?}"),
            }
        }
    }
}

/// `video-get --subs` (#68): "none" (or nothing), "all", or language codes separated by commas.
fn subs_arg(langs: &str, automatic: bool, embed: bool) -> mdm_tools::video::Subs {
    let langs: Vec<String> = langs
        .split(',')
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("none"))
        .map(|l| {
            if l.eq_ignore_ascii_case(mdm_tools::video::ALL_UPLOADERS) {
                mdm_tools::video::ALL_UPLOADERS.to_owned()
            } else {
                l.to_owned()
            }
        })
        .collect();
    mdm_tools::video::Subs {
        langs,
        automatic,
        embed,
        ..Default::default()
    }
}

/// The selector of a video's best quality, as the app's windows take it: its best picture joined
/// with its best sound when DDM can join them (most sites keep them apart, some have nothing
/// else), else the best file with both.
pub(super) fn best(can_join: bool) -> &'static str {
    if can_join {
        mdm_tools::direct::BEST
    } else {
        "b"
    }
}

/// The site has no file of this video with both its picture and its sound.
fn only_apart(v: &mdm_tools::resolve::Video) -> bool {
    v.formats.iter().any(|f| f.video) && !v.formats.iter().any(|f| f.video && f.audio)
}

/// DDM's engine for a video's streams and a gallery's files (#769): this many connections
/// each (a gallery's files share them), going `way`.
pub(super) fn video_engine(connections: u32, way: &Way) -> mdm_tools::streams::Engine {
    mdm_tools::streams::Engine {
        handle: tokio::runtime::Handle::current(),
        opts: way.options(opts(connections)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The best quality joins the picture with the sound where DDM can: "b" alone isn't there on
    /// the sites that keep them apart.
    #[test]
    fn the_best_quality_joins_picture_and_sound() {
        assert_eq!((best(true), best(false)), ("bv*+ba/b", "b"));
        let video = |formats: &str| {
            let info = format!(r#"{{"title": "A talk", "formats": [{formats}]}}"#);
            mdm_tools::resolve::parse(info.as_bytes()).unwrap()
        };
        let picture = r#"{"format_id": "1", "ext": "mp4", "url": "https://v.example/1.mp4",
            "vcodec": "avc1", "acodec": "none", "height": 720}"#;
        let sound = r#"{"format_id": "2", "ext": "m4a", "url": "https://v.example/2.m4a",
            "vcodec": "none", "acodec": "mp4a"}"#;
        let both = r#"{"format_id": "3", "ext": "mp4", "url": "https://v.example/3.mp4",
            "vcodec": "avc1", "acodec": "mp4a", "height": 360}"#;
        assert!(only_apart(&video(&format!("{picture},{sound}"))));
        assert!(!only_apart(&video(&format!("{picture},{sound},{both}"))));
        assert!(!only_apart(&video(sound)), "nothing to join");
    }

    /// `video-get --section` takes a part's times, `--exact-cut` only with it, and
    /// `--live-from-start` never with it.
    #[test]
    fn a_part_and_a_live_broadcast_are_asked_for() {
        let parse = |a: &[&str]| {
            Cli::try_parse_from(std::iter::once(NAME).chain(a.iter().copied())).map(|c| c.cmd)
        };
        let Ok(Cmd::VideoGet(VideoGet {
            section, exact_cut, ..
        })) = parse(&[
            "video-get",
            "https://video.example/talk",
            "--section",
            "1:00-2:30",
            "--exact-cut",
        ])
        else {
            panic!("video-get --section 1:00-2:30 --exact-cut");
        };
        assert_eq!(section.as_deref(), Some("1:00-2:30"));
        assert!(exact_cut);
        assert!(parse(&["video-get", "https://video.example/talk", "--exact-cut"]).is_err());
        assert!(
            parse(&[
                "video-get",
                "https://video.example/talk",
                "--section",
                "1:00-2:30",
                "--live-from-start",
            ])
            .is_err()
        );
        let Ok(Cmd::VideoGet(VideoGet {
            live_from_start, ..
        })) = parse(&[
            "video-get",
            "https://video.example/live",
            "--live-from-start",
        ])
        else {
            panic!("video-get --live-from-start");
        };
        assert!(live_from_start);
    }
}
