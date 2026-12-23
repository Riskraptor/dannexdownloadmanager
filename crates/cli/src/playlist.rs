//! `playlist-info` and `playlist-get`: a playlist's or channel's videos (#69), listed as they come,
//! downloaded one after another.

use super::*;

// `PlaylistInfo`'s arguments; its help is the doc comment on its variant of `Cmd`.
#[derive(Args)]
pub(super) struct PlaylistInfo {
    /// The playlist's or channel's address.
    url: String,
    /// The first entry (from 1).
    #[arg(long, default_value_t = 1, value_parser = from_one)]
    from: u64,
    /// How many entries at most (without it: to the end of the list).
    #[arg(long, value_parser = from_one)]
    count: Option<u64>,
}

/// `--from` and `--count`: a list's entries are counted from 1, and taking none of them is
/// nothing to do.
fn from_one(typed: &str) -> Result<u64, String> {
    match typed.trim().parse() {
        Ok(0) => Err("a list's videos are counted from 1".into()),
        Ok(n) => Ok(n),
        Err(_) => Err("not a number".into()),
    }
}

/// The last entry of `count` from `from` on (None: the list's own last).
fn last(from: u64, count: Option<u64>) -> Option<u64> {
    count.map(|n| from.saturating_add(n - 1))
}

impl PlaylistInfo {
    pub(super) async fn run(self, json: bool) -> anyhow::Result<()> {
        let PlaylistInfo { url, from, count } = self;
        let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
        let tool = mdm_tools::installed(&dir).ok_or_else(|| {
            anyhow::anyhow!("DDM can't download videos yet (install-video-helper)")
        })?;
        let to = last(from, count);
        let listing =
            mdm_tools::playlist::Listing::start(&tool.exe, &url, &Default::default(), from, to)?;
        let mut seen = 0;
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            let p = listing.progress();
            for e in listing.entries_from(seen) {
                seen += 1;
                if json {
                    emit(json!({
                        "index": e.index, "title": e.title, "url": e.url,
                        "duration": e.duration, "unavailable": e.unavailable,
                    }));
                } else {
                    let len = e
                        .duration
                        .map_or("--:--".into(), mdm_tools::playlist::clock);
                    let gone = if e.unavailable { "  (unavailable)" } else { "" };
                    println!("{:>6}  {len:>8}  {}  {}{gone}", e.index, e.title, e.url);
                }
            }
            if p.done {
                if let Some(e) = p.error {
                    anyhow::bail!(e);
                }
                let total = p.total.map_or(String::new(), |t| format!(" of {t}"));
                let capped = if p.capped { " (the most kept)" } else { "" };
                if json {
                    emit(
                        json!({ "title": p.title, "listed": p.listed, "total": p.total, "capped": p.capped }),
                    );
                } else {
                    eprintln!(
                        "{}: {} listed{total}{capped}",
                        p.title.as_deref().unwrap_or("the list"),
                        p.listed
                    );
                }
                return Ok(());
            }
        }
    }
}

// `PlaylistGet`'s arguments; its help is the doc comment on its variant of `Cmd`.
#[derive(Args)]
pub(super) struct PlaylistGet {
    /// The playlist's or channel's address.
    url: String,
    /// One quality for all: a selector such as "bv*[height<=720]+ba/b[height<=720]", "ba",
    /// "mp3:0" (as for `video-get`); by default each video's best.
    #[arg(short, long)]
    format: Option<String>,
    /// Folder to save into: a folder named after the list is made there.
    #[arg(short, long, default_value = ".")]
    output: PathBuf,
    /// Connections per stream (1 to 128), as for `video-get`.
    #[arg(short, long, default_value_t = Options::default().max_connections,
          value_parser = clap::value_parser!(u32).range(1..=MAX_CONNECTIONS_UNLOCKED as i64))]
    connections: u32,
    /// The first entry (from 1).
    #[arg(long, default_value_t = 1, value_parser = from_one)]
    from: u64,
    /// How many entries at most (without it: to the end of the list).
    #[arg(long, value_parser = from_one)]
    count: Option<u64>,
}

impl PlaylistGet {
    pub(super) async fn run(self, json: bool, way: &Way) -> anyhow::Result<()> {
        let PlaylistGet {
            url,
            format,
            output,
            connections,
            from,
            count,
        } = self;
        let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
        let tool = mdm_tools::installed(&dir).ok_or_else(|| {
            anyhow::anyhow!("DDM can't download videos yet (install-video-helper)")
        })?;
        let ffmpeg = mdm_tools::ffmpeg::installed(&dir).map(|f| f.exe);
        let format = format.unwrap_or_else(|| best(ffmpeg.is_some()).to_owned());
        let to = last(from, count);
        let listing =
            mdm_tools::playlist::Listing::start(&tool.exe, &url, &Default::default(), from, to)?;
        while !listing.progress().done {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        let p = listing.progress();
        if let Some(e) = p.error {
            anyhow::bail!(e);
        }
        let entries: Vec<_> = listing
            .entries_from(0)
            .into_iter()
            .filter(|e| !e.unavailable)
            .collect();
        // A folder named after the list, as the window makes it.
        // (Whole: the helpers run in a folder of DDM's.)
        let folder = mdm_tools::proc::absolute(&output).join(mdm_engine::naming::sanitize(
            p.title.as_deref().unwrap_or("playlist"),
        ));
        std::fs::create_dir_all(&folder)?;
        let ext = mdm_tools::resolve::mp3_quality(&format).map_or("mp4", |_| "mp3");
        let n = entries.len();
        let mut failed = 0;
        for (i, e) in entries.iter().enumerate() {
            let name = format!("{}.{ext}", mdm_engine::naming::sanitize(&e.title));
            let free = mdm_engine::naming::stem_destination(&folder, &name, |_| false);
            let stem = free
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "video".into());
            let job = mdm_tools::video::VideoJob::start(
                &tool.exe,
                &e.url,
                &format,
                &folder,
                &stem,
                None,
                ffmpeg.as_deref(),
                None,
                &Default::default(),
                &Default::default(),
                Some(video_engine(connections, way)),
            )?;
            let state = loop {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                let s = job.progress().state;
                if s != mdm_tools::video::State::Running {
                    break s;
                }
            };
            match state {
                mdm_tools::video::State::Done(f) => {
                    if json {
                        emit(json!({ "event": "done", "index": e.index, "path": f }));
                    } else {
                        println!("[{}/{n}] saved {}", i + 1, f.display());
                    }
                }
                other => {
                    failed += 1;
                    if json {
                        emit(
                            json!({ "event": "failed", "index": e.index, "error": mdm_tools::words::own(&format!("{other:?}")) }),
                        );
                    } else {
                        println!(
                            "[{}/{n}] failed: {} ({})",
                            i + 1,
                            e.title,
                            mdm_tools::words::own(&format!("{other:?}"))
                        );
                    }
                }
            }
        }
        if failed > 0 {
            anyhow::bail!("{failed} of {n} videos failed");
        }
        Ok(())
    }
}
