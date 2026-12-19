//! `torrent-create`, `torrent-info`, `torrent-get`: torrents in a throwaway session of their own.

use super::*;

// `TorrentCreate`'s arguments; its help is the doc comment on its variant of `Cmd`.
#[derive(Args)]
pub(super) struct TorrentCreate {
    /// The file or folder to share.
    path: PathBuf,
    /// The .torrent file to write.
    #[arg(short, long)]
    output: PathBuf,
}

impl TorrentCreate {
    pub(super) async fn run(self, json: bool) -> anyhow::Result<()> {
        let TorrentCreate { path, output } = self;
        let spawner = mdm_torrent::librqbit::spawn_utils::BlockingSpawner::new(1);
        let made = mdm_torrent::librqbit::create_torrent(
            &path,
            mdm_torrent::librqbit::CreateTorrentOptions {
                name: None,
                trackers: Vec::new(),
                piece_length: None,
            },
            &spawner,
        )
        .await?;
        std::fs::write(&output, made.as_bytes()?)?;
        if json {
            emit(json!({ "info_hash": made.info_hash().as_string(), "path": output }));
        } else {
            println!("{}  {}", made.info_hash().as_string(), output.display());
        }
        Ok(())
    }
}

// `TorrentInfo`'s arguments; its help is the doc comment on its variant of `Cmd`.
#[derive(Args)]
pub(super) struct TorrentInfo {
    /// A magnet link or a .torrent file.
    source: String,
}

impl TorrentInfo {
    pub(super) async fn run(
        self,
        json: bool,
        route: mdm_engine::Route,
        app: Option<&dyn FromApp>,
    ) -> anyhow::Result<()> {
        let TorrentInfo { source } = self;
        let (t, _dir) = torrents(&route, app).await?;
        let m = t
            .metadata(&torrent_source(&source)?, Duration::from_secs(180), None)
            .await?;
        let files = m.files.iter().enumerate().filter(|(_, f)| !f.padding);
        if json {
            let files: Vec<_> = files
                .map(|(i, f)| json!({ "index": i, "size": f.size, "path": f.path }))
                .collect();
            emit(json!({
                "name": m.name,
                "info_hash": m.info_hash,
                "size": m.total(),
                "files": files,
            }));
        } else {
            println!("{}  {}  {} bytes", m.name, m.info_hash, m.total());
            for (i, f) in files {
                println!("{i:>4}  {:>14}  {}", f.size, f.path.display());
            }
        }
        t.stop().await;
        Ok(())
    }
}

// `TorrentGet`'s arguments; its help is the doc comment on its variant of `Cmd`.
#[derive(Args)]
pub(super) struct TorrentGet {
    /// A magnet link or a .torrent file.
    source: String,
    /// Folder to save into.
    #[arg(short, long, default_value = ".")]
    output: PathBuf,
    /// Only these files, by their numbers in `torrent-info` (e.g. 0,2); all by default.
    #[arg(long, value_delimiter = ',')]
    files: Option<Vec<usize>>,
    /// Stop after this many seconds (a test run).
    #[arg(long)]
    seconds: Option<u64>,
    /// Use the torrent's files already in the folder: what matches the torrent is kept, the
    /// rest downloaded into them. Without it, such files stop the download.
    #[arg(long)]
    use_existing: bool,
}

impl TorrentGet {
    pub(super) async fn run(
        self,
        json: bool,
        route: mdm_engine::Route,
        app: Option<&dyn FromApp>,
    ) -> anyhow::Result<()> {
        let TorrentGet {
            source,
            output,
            files,
            seconds,
            use_existing,
        } = self;
        let (t, _dir) = torrents(&route, app).await?;
        let m = t
            .metadata(&torrent_source(&source)?, Duration::from_secs(180), None)
            .await?;
        // The app asks first; here, the flag says yes (#40).
        let there = m.existing_in(&output);
        if let (false, Some(first)) = (use_existing, there.first()) {
            t.stop().await;
            anyhow::bail!(
                "files of the torrent are already there ({}, first: {}); add --use-existing \
                     to use them, or choose another folder with -o",
                there.len(),
                first.display()
            );
        }
        let folder = m.folder_in(&output);
        // None asked for: the files a magnet link selects (`so=`, BEP 53), else all.
        let files = files.or_else(|| m.selected.clone());
        let hash = t
            .add(&m.torrent, &folder, files, m.peers.clone(), false)
            .await?;
        let started = std::time::Instant::now();
        loop {
            tokio::time::sleep(Duration::from_millis(1000)).await;
            let s = t.stats(&hash)?;
            if json {
                emit(json!({
                    "event": "progress",
                    "phase": format!("{:?}", s.phase),
                    "downloaded": s.done,
                    "size": s.total,
                    "speed": s.down_speed as u64,
                    "peers": s.peers_live,
                    "peers_seen": s.peers_seen,
                }));
            } else {
                eprint!(
                    "\r{:?} {} / {}  {:.0} KB/s  peers {}/{}      ",
                    s.phase,
                    s.done,
                    s.total,
                    s.down_speed / 1024.0,
                    s.peers_live,
                    s.peers_seen
                );
            }
            if s.phase == mdm_torrent::Phase::Finished {
                if json {
                    emit(json!({ "event": "done", "path": folder, "size": s.total }));
                } else {
                    eprintln!();
                    println!("saved in {}", folder.display());
                }
                break;
            }
            if let Some(e) = s.error {
                anyhow::bail!(e);
            }
            if seconds.is_some_and(|n| started.elapsed().as_secs() >= n) {
                t.pause(&hash).await?;
                let secs = started.elapsed().as_secs();
                if json {
                    emit(json!({ "event": "stopped", "downloaded": s.done, "seconds": secs }));
                } else {
                    eprintln!();
                    println!("stopped after {secs} s; {} bytes there", s.done);
                }
                break;
            }
        }
        t.stop().await;
        Ok(())
    }
}

/// A throwaway torrent session for the command line (its own state folder, nothing kept).
async fn torrents(
    route: &mdm_engine::Route,
    app: Option<&dyn FromApp>,
) -> anyhow::Result<(mdm_torrent::Torrents, tempfile::TempDir)> {
    let dir = tempfile::tempdir()?;
    let cfg = config(route, app, dir.path().to_owned())?;
    let t = mdm_torrent::Torrents::start(cfg).await?;
    Ok((t, dir))
}

/// What its session keeps to: the app's Torrent settings (the DHT off stays off here), held to
/// `route`'s network adapter. Its port is its own: the app may be listening on the one set.
pub(super) fn config(
    route: &mdm_engine::Route,
    app: Option<&dyn FromApp>,
    state: PathBuf,
) -> anyhow::Result<mdm_torrent::Config> {
    let cfg = match app.and_then(|a| a.torrents(state.clone())) {
        Some(Ok(cfg)) => cfg,
        Some(Err(why)) => anyhow::bail!(why),
        None => mdm_torrent::Config::new(state),
    };
    Ok(mdm_torrent::Config {
        bind: mdm_torrent::Bind::through(route)?,
        port: None,
        ..cfg
    })
}

fn torrent_source(s: &str) -> anyhow::Result<mdm_torrent::Source> {
    match mdm_torrent::Source::typed(s) {
        Some(m) => Ok(m),
        None => Ok(mdm_torrent::Source::File(mdm_torrent::read_file(
            std::path::Path::new(s),
        )?)),
    }
}
