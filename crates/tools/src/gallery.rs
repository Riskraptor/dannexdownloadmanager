//! gallery-dl (#58): image galleries (Wikimedia Commons, Flickr, DeviantArt, Pixiv…) as yt-dlp
//! is for video pages. An optional helper, installed the same way: a release from its own page
//! (Codeberg), its `SHA256SUMS` checked against its author's OpenPGP key (pinned in
//! `keys/gallery-dl.asc`), the program against that list, kept in `tools/gallery-dl/<version>/`
//! with the previous version, never older; or the person's own copy (`chosen`). It runs in the
//! same job as yt-dlp does (`proc::spawn`), so Stop and DDM's end take it and all it started.
//!
//! A download is a folder, its files named by gallery-dl. Their bytes come down through DDM's
//! engine (#769), as a video's streams do ([`crate::streams`]): gallery-dl lists the files
//! without downloading them (`--no-download`, each one's address, the name it gives it in the
//! gallery's folder and the HTTP headers it wants, printed by `--print`, [`LISTED`]), and DDM's
//! engine downloads each into that very place, several at once, over the connections Options →
//! Connection gives a file, under the gallery's speed limit (one for all its files, a change
//! applying at once) and the one for all downloads, paused and resumed like a file. A file
//! already there is skipped, as gallery-dl skips it (it prints `# path` for it), so a gallery
//! started again fetches only its new files, whoever downloaded the others.
//!
//! What the engine can't download stays gallery-dl's (as a live stream stays yt-dlp's): a video
//! it hands to yt-dlp (`ytdl:`), a text it writes (`text:`), a file whose type it learns only
//! from the server, and a file the engine was refused (a site that wants gallery-dl's own
//! session). gallery-dl then runs as before DDM's engine did the bytes, over the whole gallery:
//! it skips every file already there and downloads those (one path a line, `# path` for one
//! already there). A gallery-dl that can't list the files so (one older than `--print`) downloads
//! them all itself, as before.

use std::collections::{HashSet, VecDeque};
use std::io::{BufRead, BufReader};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime};

use futures::future::BoxFuture;
use mdm_engine::download::{ConnView, State as DlState};
use mdm_engine::limiter::Limiter;
use mdm_engine::{Destination, Download, Request, ServiceFault, Unlocked, Unlocker};
use reqwest::header::HeaderMap;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::proc::{self, FromBrowser, ProcError, Spawned};
use crate::video::{Progress, State};
use crate::{Error, Installed, chosen};

mod ask;
mod fetch;
mod for_engine;
mod install;
mod job;
mod output;
mod run;
mod shared;
#[cfg(test)]
mod tests;

pub use self::ask::*;
pub use self::for_engine::*;
pub use self::install::*;
pub use self::job::*;
pub use self::output::*;

// What only the parts share (each takes it, and this module's imports, with `use super::*`).
use self::fetch::*;
use self::run::*;
use self::shared::*;

/// DDM as sites see it: gallery-dl's own name is refused by some (Wikimedia's servers answer
/// 429 to unnamed tools); this one says who asks and where to read about it.
pub const USER_AGENT: &str = concat!(
    "DannexDownloadManager/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/Riskraptor/dannexdownloadmanager) gallery-dl"
);
