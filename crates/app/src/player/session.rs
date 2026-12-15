//! One player from start to end: DDM's server for its torrent, the pieces it needs asked for
//! ahead of it, the player started and heard (`talk`), what it measured, and its places kept.

use super::*;

/// What the player does to be fast on a slow network (all of it in the app; the speed test turns
/// parts off to measure them, `e2e::speed`).
#[derive(Clone, Copy, Debug)]
pub struct Tuning {
    /// The streaming cache: read far ahead, start at the first frame, wait a little after a
    /// stall ([`args::Opts::streaming`]).
    pub cache: bool,
    /// The next file's first and last pieces asked for once the one playing is safe (all there,
    /// a minute read ahead, or its last minute and a half): the next episode starts at once.
    pub prefetch: bool,
    /// After each stall, a longer wait before it plays on (fewer stalls on a network slower than
    /// the video).
    pub adaptive: bool,
    pub server: server::Tuning,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            cache: true,
            prefetch: true,
            adaptive: true,
            server: server::Tuning::default(),
        }
    }
}

/// What a player measured, for the log (and the speed test).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measured {
    /// From the player's start to its first frame.
    pub first_frame: Option<Duration>,
    /// Times it stopped to wait for data while playing, and for how long in all.
    pub stalls: u32,
    pub stalled: Duration,
}

/// The bytes of a file's start, and of its end, asked for first as it starts to play: what a
/// player reads before its first frame (its header; an MP4's index often at the end).
pub(super) const HEAD: u64 = 2 << 20;
pub(super) const TAIL: u64 = 1 << 20;

/// Read `len` bytes of torrent file `index` from `from` (at most `within`), then let go: while it
/// reads, librqbit asks for those pieces first. True when they all came.
/// `room`: the places among the players' streams (`server::STREAMS`) that must be free for it
/// (the players' own requests come first).
pub(super) async fn warm(
    t: Arc<mdm_torrent::Torrents>,
    hash: String,
    index: usize,
    from: u64,
    len: u64,
    within: Duration,
    room: usize,
) -> bool {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    if server::STREAMS.available_permits() < room {
        return false;
    }
    let read = async {
        let mut s = server::torrent_stream(&t, &hash, index).await.ok()?;
        s.seek(std::io::SeekFrom::Start(from)).await.ok()?;
        let mut buf = vec![0u8; 256 << 10];
        let mut left = len;
        while left > 0 {
            let n = s
                .read(&mut buf[..left.min(256 << 10) as usize])
                .await
                .ok()?;
            if n == 0 {
                break;
            }
            left -= n as u64;
        }
        Some(())
    };
    tokio::time::timeout(within, read)
        .await
        .ok()
        .flatten()
        .is_some()
}

/// Ask for torrent file `index`'s first and last pieces now ([`HEAD`], [`TAIL`]), beside the
/// player: the tasks reading them (aborted when the player closes).
pub(super) fn warm_file(t: &Streamed, index: usize) -> Vec<tokio::task::JoinHandle<bool>> {
    let size = t.sizes.get(index).copied().unwrap_or(0);
    if size == 0 || whole(t, index) {
        return Vec::new();
    }
    let head = size.min(HEAD);
    let tail = (size / 4).min(TAIL);
    let within = Duration::from_secs(300);
    let mut tasks = vec![tokio::spawn(warm(
        t.torrents.clone(),
        t.hash.clone(),
        index,
        0,
        head,
        within,
        3,
    ))];
    if tail > 0 && size - tail > head {
        tasks.push(tokio::spawn(warm(
            t.torrents.clone(),
            t.hash.clone(),
            index,
            size - tail,
            tail,
            within,
            3,
        )));
    }
    tasks
}

/// What one player does from start to end: DDM's server for a torrent, the player started and
/// heard, its places and volume remembered as it closes. Err: it couldn't start (why, in words).
/// `dir`: the player's data folder (`player/` in DDM's); `ipc_path`: its pipe or socket.
#[allow(clippy::too_many_arguments)]
pub(super) async fn session(
    rt: &tokio::runtime::Handle,
    plan: Plan,
    player: Found,
    window: args::Window,
    mut orders: tokio::sync::mpsc::UnboundedReceiver<Order>,
    dir: Option<PathBuf>,
    ipc_path: String,
    tuning: Tuning,
) -> Result<Measured, String> {
    let couldnt = |e: &dyn std::fmt::Display| {
        crate::i18n::fmt(
            // i18n: why the Dannex Player couldn't play, with the reason
            crate::i18n::t("The player couldn't start: {error}"),
            &[("error", &e.to_string())],
        )
    };
    let dir = dir.ok_or_else(|| couldnt(&crate::i18n::t("no data folder")))?;
    let config = memory::config_dir(&dir).map_err(|e| couldnt(&e))?;
    let mut mem = memory::Memory::load(&dir);
    let mem_before = mem.clone();
    let server = match (&plan.torrent, &plan.remote) {
        (Some(t), _) => Some(
            server::start(
                rt,
                Arc::new(server::TorrentFiles {
                    torrents: t.torrents.clone(),
                    hash: t.hash.clone(),
                }),
                t.names.clone(),
                None,
                tuning.server,
            )
            .map_err(|e| couldnt(&e))?,
        ),
        // A torrent through a debrid service (#44): its files from the service's links.
        (None, Some(r)) => Some(
            server::start(rt, r.files.clone(), r.names.clone(), None, tuning.server)
                .map_err(|e| couldnt(&e))?,
        ),
        (None, None) => None,
    };
    let streams = plan.torrent.is_some() || plan.remote.is_some();
    // Not the starting file's pieces: the player's own reads ask for them first already, and
    // reading them ahead of it as well made its first frame later (the speed test: 3.4 s → 6.6 s
    // on a slow web seed). The next file's are (`talk`), once the one playing is safe.
    let mut warming = Vec::new();
    // Every subtitle file, whole, one after the other: the starting file's first, then the next
    // ones' (the player is given them once there, `talk`).
    if let Some(t) = &plan.torrent {
        let n = plan.entries.len();
        let subs: Vec<(usize, u64)> = (0..n)
            .map(|k| (plan.start + k) % n)
            .flat_map(|e| plan.entries[e].subs.iter())
            .filter_map(|s| match s.from {
                From::Torrent(i) => Some((i, t.sizes.get(i).copied().unwrap_or(0))),
                From::Disk(_) | From::Remote(_) => None,
            })
            .collect();
        if !subs.is_empty() {
            let (torrents, hash) = (t.torrents.clone(), t.hash.clone());
            warming.push(tokio::spawn(async move {
                for (i, size) in subs {
                    let within = Duration::from_secs(120);
                    warm(torrents.clone(), hash.clone(), i, 0, size, within, 2).await;
                }
                true
            }));
        }
    }
    let (entries, subs) = playlist(&plan, server.as_ref(), &mem);
    let lang = crate::i18n::code();
    let opts = args::Opts {
        config_dir: &config,
        ipc: &ipc_path,
        volume: mem.volume,
        lang,
        version: player.version,
        streaming: streams && tuning.cache,
        window,
        start: plan.start,
    };
    let (argv, kept) = args::build(&entries, &opts);
    let targets: Vec<String> = entries.iter().map(|e| e.target.clone()).collect();
    if kept.len() < entries.len() {
        tracing::info!(
            "player: {} of {} files in its playlist (the rest is too long for a command line)",
            kept.len(),
            entries.len()
        );
    }
    let mut cmd = Command::new(&player.exe);
    // Developers: the player's own log, whole (MDM_PLAYER_LOG=<file>).
    if let Some(log) = std::env::var_os("MDM_PLAYER_LOG") {
        let mut a = std::ffi::OsString::from("--log-file=");
        a.push(log);
        cmd.arg(a);
    }
    cmd.args(&argv)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    // Its screenshots (S) go to the pictures folder, not DDM's program folder.
    if let Some(d) = dirs::picture_dir().or_else(dirs::home_dir) {
        cmd.current_dir(d);
    }
    tracing::info!(
        item = %plan.label,
        "player: mpv {}.{} plays {} file(s) from {}",
        player.version.0,
        player.version.1,
        kept.len(),
        if streams { "DDM's stream" } else { "the disk" }
    );
    let started = std::time::Instant::now();
    let mut launched = mdm_tools::mpv::launch(cmd, streams).map_err(|e| couldnt(&e))?;
    if let Some(err) = launched.child.stderr.take() {
        crate::launch::spawn("player-log", move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(err)
                .lines()
                .map_while(Result::ok)
                .take(200)
            {
                if !line.trim().is_empty() {
                    tracing::info!("player: mpv: {line}");
                }
            }
        });
    }
    #[cfg(windows)]
    let pid = launched.child.id();
    let child = Arc::new(Mutex::new(launched));
    let alive = {
        let child = child.clone();
        move || {
            child
                .lock()
                .map(|mut c| matches!(c.child.try_wait(), Ok(None)))
                .unwrap_or(false)
        }
    };
    let mut alive_check = alive.clone();
    let conn = ipc::connect(&ipc_path, &mut alive_check, Duration::from_secs(20)).await;
    let heard = match conn {
        Ok(conn) => {
            #[cfg(windows)]
            brand_window(pid);
            let mut talk = Talk {
                plan: &plan,
                kept: &kept,
                targets: &targets,
                added: Vec::new(),
                subs: &subs,
                mem: &mut mem,
                tuning,
                started,
                heard: Heard::default(),
                warming,
            };
            talk.converse(conn, &mut orders).await;
            for w in &talk.warming {
                w.abort();
            }
            talk.heard
        }
        Err(e) => {
            // It ended (a file it couldn't play at all, a crash), or never listened.
            for w in &warming {
                w.abort();
            }
            tracing::warn!("player: no word from it: {e}");
            Heard::default()
        }
    };
    // Gone, or going: waited for a moment, then ended (a player that hung).
    let waited = crate::launch::blocking_here(move || {
        let mut c = child
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let status = crate::launch::wait_within(&mut c.child, Duration::from_secs(5));
        if status.is_none() {
            c.kill();
        }
        status
    })
    .await
    .ok()
    .flatten();
    tracing::info!(
        item = %plan.label,
        "player: closed ({waited:?}); first frame after {:?}, {} stall(s), {:?} stalled",
        heard.measured.first_frame,
        heard.measured.stalls,
        heard.measured.stalled
    );
    // Where it was left.
    if let Some(key) = &heard.key
        && !heard.ended_whole
        && let Some(pos) = heard.pos
    {
        mem.left(key, pos, heard.len.unwrap_or(0.0), now());
    }
    if let Err(e) = mem.save_changes(&mem_before, &dir) {
        tracing::warn!("player: its places couldn't be kept: {e}");
    }
    drop(server);
    Ok(heard.measured)
}

/// Give the player's window DDM's icon once it has one (Windows), on a thread of its own.
#[cfg(windows)]
fn brand_window(pid: u32) {
    crate::launch::spawn("player-icon", move || {
        for _ in 0..50 {
            if crate::win32::brand_player_window(pid) {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    });
}
