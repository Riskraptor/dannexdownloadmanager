//! `dannexdownloadmanager-cli`'s commands. The app's program carries them (#25: one download
//! engine shipped, not two): `dannexdownloadmanager-cli` (main.rs) is a small launcher that runs
//! `dannexdownloadmanager --cli <arguments>`, and the app's `main` hands those to [`main`].

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use anyhow::Context;
use clap::{Args, Parser, Subcommand};
use mdm_engine::download::{ConnStatus, MAX_CONNECTIONS_UNLOCKED, State};
use mdm_engine::{Destination, Download, Options, Proxy, Request};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::json;

mod download;
mod ed2k;
mod gallery;
mod install;
mod playlist;
mod post;
mod remote;
mod torrent;
mod video;
mod watch;
mod way;

#[cfg(test)]
mod tests;

// The commands' parts (each takes this module's imports with `use super::*`).
use self::download::*;
use self::ed2k::Ed2kArgs;
use self::gallery::*;
use self::playlist::*;
use self::post::*;
use self::remote::*;
use self::torrent::*;
use self::video::*;
use self::watch::*;
use self::way::{Through, hold, parse_proxy};

pub use self::way::Way;

#[derive(Parser)]
#[command(
    version,
    about = "Dannex Download Manager command line",
    long_about = "Dannex Download Manager command line: downloads, videos and torrents without the \
                  window, and the running app's automation API. Guide: \
                  https://github.com/Riskraptor/dannexdownloadmanager/blob/main/docs/command-line.md"
)]
struct Cli {
    /// Print JSON for programs: one object per line (`progress` events, then `done`, `paused`
    /// or `stopped`, for a download; one object for a question), `{"error": …}` on failure.
    #[arg(long, global = true)]
    json: bool,
    /// The proxy for this command: "none" (straight to the servers), "system" (the system's), or
    /// an address, "http://host:port" or "socks5://host:port". With a login,
    /// "http://name@host:port", and its password in the variable DDM_PROXY_PASSWORD. Without it,
    /// as in the app's Options → Proxy / Socks. Not for torrents and eD2k files.
    #[arg(long, global = true, value_name = "PROXY", value_parser = parse_proxy)]
    proxy: Option<Proxy>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Download a URL, or an eD2k file's link. Ctrl+C pauses; continue later with `resume` (an
    /// eD2k link: the same command again).
    Get(Get),
    /// The running app's downloads, as JSON (automation API; turn it on with `api on`).
    Status,
    /// Install (or update) DDM's video helper, which reads video pages: its checksum list is
    /// verified against its publisher's signing key, the program against that list.
    // The helpers are DDM's business, never named (mdm_tools::words); their old names still work.
    #[command(alias = "install-ytdlp")]
    InstallVideoHelper,
    /// Install (or update) the helper that joins a video's picture and sound and converts sound,
    /// checked against its release's SHA-256 list (Windows; elsewhere the system's).
    #[command(alias = "install-ffmpeg")]
    InstallJoinHelper,
    /// Install (or update) DDM's gallery helper, for image galleries: its checksum list is
    /// verified against its author's signing key, the program against that list (Windows and
    /// Linux x86-64).
    #[command(alias = "install-gallery-dl")]
    InstallGalleryHelper,
    /// Download an image gallery's files: DDM lists them and its engine downloads them (needs
    /// `install-gallery-helper`).
    GalleryGet(GalleryGet),
    /// What video a page holds, and the choices to download (needs `install-video-helper`).
    VideoInfo(VideoInfo),
    /// Download a video from its page (needs `install-video-helper`).
    VideoGet(VideoGet),
    /// The videos of a playlist or a channel, listed as they come (needs
    /// `install-video-helper`).
    PlaylistInfo(PlaylistInfo),
    /// Download a playlist's or channel's videos one after another (needs
    /// `install-video-helper`).
    PlaylistGet(PlaylistGet),
    /// A post's photos and videos (Facebook, Instagram, X, TikTok, Reddit, Pinterest, Threads,
    /// Tumblr), found by DDM's video and gallery helpers together (needs `install-video-helper`,
    /// and `install-gallery-helper` for the photos).
    PostInfo(PostInfo),
    /// Download every photo and video of a post, each its own file, a post of several into a
    /// folder named after it (needs `install-video-helper`, and `install-gallery-helper` for the
    /// photos).
    PostGet(PostGet),
    /// Make a .torrent of a file or folder (no trackers; peers find it through the DHT).
    TorrentCreate(TorrentCreate),
    /// What a torrent holds: its name, files (numbered) and size.
    TorrentInfo(TorrentInfo),
    /// Download a torrent.
    TorrentGet(TorrentGet),
    /// Pause downloads in the running app, by their ids from `status` (automation API).
    Pause {
        /// Download ids.
        #[arg(required = true)]
        ids: Vec<u64>,
    },
    /// Start (or resume) downloads in the running app, by id (automation API).
    Start {
        /// Download ids.
        #[arg(required = true)]
        ids: Vec<u64>,
    },
    /// Take downloads off the running app's list, keeping their files (automation API).
    Remove {
        /// Download ids.
        #[arg(required = true)]
        ids: Vec<u64>,
    },
    /// Take downloads off the running app's list and delete their files (automation API).
    Delete {
        /// Download ids.
        #[arg(required = true)]
        ids: Vec<u64>,
    },
    /// Refresh the address of downloads whose link expired, by id (automation API): the app looks
    /// for a new link on the page each came from, then waits for one (its browser's, a copied
    /// link, Add URL's) and goes on from where it was.
    Refresh {
        /// Download ids.
        #[arg(required = true)]
        ids: Vec<u64>,
    },
    /// Show a new code that pairs a phone or a browser with the running app's remote control
    /// (#141, #157): its address, the code and a QR code to scan.
    Pair,
    /// Turn the running app's automation API on or off (off by default).
    Api {
        /// on or off.
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Continue a paused or interrupted download from its `.ddm.json` state file.
    Resume(Resume),
}

/// What one of [`FromApp`]'s answers is: worked out in the command line's runtime.
pub type Pending<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;

/// What [`FromApp::unlocker`] gives: the unlocker, or why the services couldn't say.
pub type Unlocking<'a> =
    Pending<'a, Result<Option<std::sync::Arc<dyn mdm_engine::Unlocker>>, String>>;

/// What the command line's downloads take from the app: the debrid accounts of its Options →
/// Accounts (#44), and the way its own downloads go (Options' proxy, DNS, network adapter and
/// User-Agent). The app keeps them in its settings and the system's keychain, which this library
/// doesn't read: the app's program hands them over ([`main_with`]); without it (the plain
/// library), the engine's defaults.
pub trait FromApp: Send + Sync {
    /// The unlocker for `url`: the first account, in the user's order, whose service takes its
    /// host, the services asked through `net` (the download's own DNS, proxy and adapter).
    /// `Ok(None)`: no account takes it, or there is none. `Err`: none of the services that
    /// answered takes it, and one didn't say which hosts it takes (in English).
    fn unlocker<'a>(&'a self, url: &'a url::Url, net: &'a Options) -> Unlocking<'a>;

    /// The options the app's own download of `url` starts with: Options → Proxy / Socks (a
    /// configuration script fetched first), Connection → DNS, the network adapter and Downloads
    /// → User-Agent, from the app's settings file. None: no settings to read.
    fn options<'a>(&'a self, url: &'a url::Url) -> Pending<'a, Option<Options>>;

    /// The way Options choose, as it is now, for the commands that aren't one address's download
    /// (the helpers, torrents, eD2k): Options → Proxy / Socks with its network adapter, and
    /// Connection → DNS.
    fn way(&self) -> Pending<'_, Way>;

    /// Torrent settings (the DHT, encryption, the proxy, the blocklist...) for a session that
    /// keeps its data in `state`. None: no settings to read. `Err`: they can't be met, so no
    /// torrent starts (in English).
    fn torrents(&self, state: PathBuf) -> Option<Result<mdm_torrent::Config, String>>;

    /// The internet connections `names` (their names, kinds or addresses; none: those ticked
    /// in Options → Connection → Internet connections), for one download over all of them.
    /// `Err`: why not, in plain words.
    fn networks(&self, names: &[String]) -> Result<Option<mdm_engine::networks::Choice>, String>;
}

/// One JSON line on stdout (`--json`).
fn emit(v: serde_json::Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

/// A failure already printed (the app's own `{"error"}` answer): exit 1, print nothing more.
#[derive(Debug)]
struct Reported;

impl std::fmt::Display for Reported {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("reported")
    }
}

impl std::error::Error for Reported {}

/// The first argument the launcher starts the app's program with: run these commands, not the
/// window. On Windows the launcher adds its process id (`--cli=1234`), see [`Launch`].
pub const FLAG: &str = "--cli";

/// The launcher's name, which the commands' help and messages show.
pub const NAME: &str = "dannexdownloadmanager-cli";

/// The app's program, started for the command line.
pub struct Launch {
    /// Windows: the launcher's process id, `--cli=<id>`. The program ends if the launcher is
    /// killed, as one process would: a script that kills it (a time limit) doesn't leave a
    /// download going on unseen.
    pub launcher: Option<u32>,
    /// The command line's arguments, without the program's name.
    pub args: Vec<OsString>,
}

/// Was the app's program started for the command line? `args` are its own (`std::env::args_os`):
/// [`FLAG`] first, or on Linux and macOS a program named [`NAME`] (a link to the app's program
/// works as the launcher there; on Windows the app is a windowed program, which a console
/// doesn't wait for, so it needs the launcher). `--version` and `--help` are answered wherever
/// they are asked: they opened the window.
pub fn launched(args: Vec<OsString>) -> Option<Launch> {
    let mut args = args.into_iter();
    let program = args.next()?;
    let rest: Vec<OsString> = args.collect();
    if let Some(first) = rest.first().and_then(|a| a.to_str()) {
        let launcher = if first == FLAG {
            Some(None)
        } else {
            first
                .strip_prefix(FLAG)
                .and_then(|r| r.strip_prefix('='))
                .and_then(|id| id.parse().ok())
                .map(Some)
        };
        if let Some(launcher) = launcher {
            return Some(Launch {
                launcher,
                args: rest[1..].to_vec(),
            });
        }
        if rest.len() == 1 && ["--version", "--help"].contains(&first) {
            return Some(Launch {
                launcher: None,
                args: rest,
            });
        }
    }
    let by_name = std::path::Path::new(&program)
        .file_name()
        .is_some_and(|n| n == NAME);
    (cfg!(unix) && by_name).then_some(Launch {
        launcher: None,
        args: rest,
    })
}

/// Run the command line `args` (without the program's name): what `dannexdownloadmanager-cli`
/// does, its output, and its exit code (1 when a command fails).
pub fn main(args: Vec<OsString>) -> ExitCode {
    main_with(args, None)
}

/// Does the command line `args` (as [`main_with`] takes them) download a link with DDM's own
/// User-Agent (`get`, `resume`)? The app waits for the default browser's (#668) only for these.
pub fn downloads(args: &[OsString]) -> bool {
    Cli::try_parse_from(std::iter::once(OsString::from(NAME)).chain(args.iter().cloned()))
        .is_ok_and(|cli| matches!(cli.cmd, Cmd::Get(_) | Cmd::Resume(_)))
}

/// [`main`], downloading as the `app` does: through its debrid accounts (#44), its proxy, DNS,
/// network adapter and User-Agent.
pub fn main_with(args: Vec<OsString>, app: Option<&dyn FromApp>) -> ExitCode {
    let cli = Cli::parse_from(std::iter::once(OsString::from(NAME)).chain(args));
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let json = cli.json;
    let done = match cli.proxy {
        None => rt.block_on(run(cli.cmd, json, app)),
        Some(_) if !cli.cmd.takes_a_proxy() => Err(anyhow::anyhow!(
            "--proxy is for downloads, videos, galleries and DDM's helpers: torrents and eD2k \
             files go as the app's Options say, and the running app's downloads as it sends them"
        )),
        Some(proxy) => rt.block_on(run(cli.cmd, json, Some(&Through { app, proxy }))),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.is::<Reported>() => ExitCode::FAILURE,
        Err(e) => {
            if json {
                // A helper's words in DDM's name (mdm_tools::words), never its own.
                emit(json!({ "error": mdm_tools::words::own(&format!("{e:#}")) }));
            } else {
                eprintln!("Error: {}", mdm_tools::words::own(&format!("{e:?}")));
            }
            ExitCode::FAILURE
        }
    }
}

impl Cmd {
    /// Can `--proxy` say how this command goes?
    fn takes_a_proxy(&self) -> bool {
        match self {
            Cmd::Get(get) => !mdm_ed2k::link::is_ed2k(&get.url),
            Cmd::Resume(_)
            | Cmd::InstallVideoHelper
            | Cmd::InstallJoinHelper
            | Cmd::InstallGalleryHelper
            | Cmd::GalleryGet(_)
            | Cmd::VideoInfo(_)
            | Cmd::VideoGet(_)
            | Cmd::PlaylistInfo(_)
            | Cmd::PlaylistGet(_)
            | Cmd::PostInfo(_)
            | Cmd::PostGet(_) => true,
            _ => false,
        }
    }
}

async fn run(cmd: Cmd, json: bool, app: Option<&dyn FromApp>) -> anyhow::Result<()> {
    match cmd {
        Cmd::Get(c) => c.run(json, app).await,
        Cmd::InstallVideoHelper => install::ytdlp(json, &hold(app, None).await?).await,
        Cmd::InstallJoinHelper => install::ffmpeg(json, &hold(app, None).await?).await,
        Cmd::InstallGalleryHelper => install::gallery_dl(json, &hold(app, None).await?).await,
        Cmd::GalleryGet(c) => c.run(json, app).await,
        Cmd::VideoInfo(c) => {
            hold(app, None).await?;
            c.run(json).await
        }
        Cmd::PlaylistInfo(c) => {
            hold(app, None).await?;
            c.run(json).await
        }
        Cmd::PlaylistGet(c) => c.run(json, &hold(app, None).await?).await,
        Cmd::PostInfo(c) => {
            hold(app, None).await?;
            c.run(json).await
        }
        Cmd::PostGet(c) => c.run(json, &hold(app, None).await?).await,
        Cmd::TorrentCreate(c) => c.run(json).await,
        Cmd::TorrentInfo(c) => c.run(json, hold(app, None).await?.route, app).await,
        Cmd::TorrentGet(c) => c.run(json, hold(app, None).await?.route, app).await,
        Cmd::VideoGet(c) => c.run(json, app).await,
        Cmd::Status => ask(mdm_ipc::Command {
            query: Some("list".into()),
            ..Default::default()
        }),
        Cmd::Pause { ids } => act("pause", ids),
        Cmd::Start { ids } => act("start", ids),
        Cmd::Remove { ids } => act("remove", ids),
        Cmd::Delete { ids } => act("delete", ids),
        Cmd::Refresh { ids } => act("refresh", ids),
        Cmd::Pair => pair(),
        Cmd::Api { state } => ask(mdm_ipc::Command {
            api: Some(state == "on"),
            ..Default::default()
        }),
        Cmd::Resume(c) => c.run(json, app).await,
    }
}
