//! A torrent through the service, played while it downloads (#44): each file read from the
//! service's own link with HTTP ranges, so the player seeks anywhere at once; a link that can't
//! seek (no ranges) is read from the disk instead, as DDM downloads it (in order: a link without
//! ranges comes over one connection, from its start).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use url::Url;

use super::{RemoteTorrent, ServiceKind};
use crate::stream::{Growing, OnDisk, Ranged, Reader};

/// One of the torrent's files, for the player's playlist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayFile {
    /// Its path in the torrent, `/`-separated (empty: the service names it when it is unlocked,
    /// and it can't be played before).
    pub path: String,
    /// 0: unknown.
    pub size: u64,
}

/// A file's link as the player reads it: the service's direct link, whether it takes ranges, and
/// the file's size by it. Asked once a file (a seek is a new request to DDM's server, not to the
/// service), for an hour.
#[derive(Clone, Debug)]
pub(super) struct Link {
    url: Url,
    seeks: bool,
    size: u64,
    at: Instant,
}

/// How long a link asked is used: the services' links last hours (TorBox's: three to start).
const LINK_FOR: Duration = Duration::from_secs(3600);

impl RemoteTorrent {
    /// Its files once the service has them, in the torrent's order; None while it is at work.
    pub fn play_files(&self) -> Option<Vec<PlayFile>> {
        let sh = self.shared.lock().unwrap();
        (!sh.files.is_empty()).then(|| {
            sh.files
                .iter()
                .map(|f| PlayFile {
                    path: f.path.clone(),
                    size: f.size,
                })
                .collect()
        })
    }

    /// File `index` for a player, from its start (it seeks): from the disk when it is whole there;
    /// else the service's link with ranges; else, when the link can't seek, from the disk as it
    /// comes.
    pub async fn open(&self, index: usize) -> std::io::Result<Box<dyn Reader>> {
        let not_yet = || std::io::Error::other("the service doesn't have this file yet");
        let (file, whole) = {
            let sh = self.shared.lock().unwrap();
            let file = sh.files.get(index).cloned().ok_or_else(not_yet)?;
            (file, sh.paths.get(index).cloned().flatten())
        };
        if let Some(path) = whole {
            return Ok(Box::new(tokio::fs::File::open(path).await?));
        }
        let link = self.link(index, &file.link).await?;
        if link.seeks {
            let s = self.session.as_ref().ok_or_else(not_yet)?;
            return Ok(Box::new(Ranged::new(
                s.http.client.clone(),
                link.url,
                link.size.max(file.size),
            )));
        }
        let me = self.clone();
        Ok(Box::new(Growing::new(
            file.size.max(link.size),
            Box::new(move |_| me.on_disk(index)),
        )))
    }

    /// Whether file `index`'s link can seek (asked if it wasn't): the app says so in the log.
    pub async fn seeks(&self, index: usize) -> Option<bool> {
        let link = self.shared.lock().unwrap().files.get(index)?.link.clone();
        self.link(index, &link).await.ok().map(|l| l.seeks)
    }

    /// File `index`'s link for the player: Premiumize's and TorBox's are direct; Real-Debrid's and
    /// AllDebrid's are their hoster links, unlocked through the account (as the download's own
    /// are). Then one byte asked with a range: `206` with `Content-Range` is a link that seeks.
    async fn link(&self, index: usize, service_link: &str) -> std::io::Result<Link> {
        if let Some(l) = self
            .links
            .lock()
            .unwrap()
            .get(&index)
            .filter(|l| l.at.elapsed() < LINK_FOR)
        {
            return Ok(l.clone());
        }
        let err = |what: &str| std::io::Error::other(what.to_owned());
        let s = self
            .session
            .as_ref()
            .ok_or_else(|| err("no account for it"))?;
        let link = Url::parse(service_link).map_err(|_| err("a link DDM can't read"))?;
        let url = match s.account.service {
            ServiceKind::Premiumize | ServiceKind::TorBox => link,
            ServiceKind::RealDebrid | ServiceKind::AllDebrid => {
                let quiet = |_: String, _: Option<f32>| {};
                s.unlock(&link, &quiet, &self.cancel)
                    .await
                    .map_err(|e| err(&e.service().to_string()))?
                    .ok_or_else(|| err("the service gave no file for this link"))?
                    .url
            }
        };
        let (seeks, size) = probe(&s.http.client, &url).await;
        let l = Link {
            url,
            seeks,
            size,
            at: Instant::now(),
        };
        self.links.lock().unwrap().insert(index, l.clone());
        Ok(l)
    }

    /// What of file `index` is on the disk: whole once done; while it downloads, its part file's
    /// bytes from the start that have come (a link without ranges comes in order).
    fn on_disk(&self, index: usize) -> OnDisk {
        let sh = self.shared.lock().unwrap();
        if let Some(Some(path)) = sh.paths.get(index) {
            return OnDisk::Whole(path.clone());
        }
        if sh.at != Some(index) {
            return OnDisk::Nothing;
        }
        let Some(snap) = sh.current.as_ref().map(mdm_engine::Download::snapshot) else {
            return OnDisk::Nothing;
        };
        let Some(dest) = snap.file else {
            return OnDisk::Nothing;
        };
        let part: Option<PathBuf> = mdm_engine::naming::part_paths(&dest)
            .into_iter()
            .find(|p| p.is_file());
        let from_start = snap
            .segments
            .iter()
            .find(|s| s.start == 0)
            .map_or(0, |s| s.cursor);
        match part {
            Some(path) if from_start > 0 => OnDisk::Coming(path, from_start),
            _ => OnDisk::Nothing,
        }
    }
}

/// Whether `url` takes ranges (`206` and `Content-Range` for `bytes=0-0`), and the file's size
/// it gives (0: unsaid). A link that fails to answer is read as one that can't seek.
async fn probe(client: &reqwest::Client, url: &Url) -> (bool, u64) {
    let r = client
        .get(url.clone())
        .header(reqwest::header::RANGE, "bytes=0-0")
        .timeout(Duration::from_secs(15))
        .send()
        .await;
    let Ok(r) = r else {
        return (false, 0);
    };
    // A server that says it takes no ranges is taken at its word.
    let none = r
        .headers()
        .get(reqwest::header::ACCEPT_RANGES)
        .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"none"));
    let total = r
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit('/').next())
        .and_then(|t| t.trim().parse::<u64>().ok());
    match (r.status().as_u16(), total) {
        (206, Some(t)) if !none => (true, t),
        _ => (false, r.content_length().unwrap_or(0)),
    }
}
