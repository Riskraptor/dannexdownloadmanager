//! The .torrent files DDM keeps (its data folder), their magnet links and list rows, and
//! .torrent files fetched from the web.

use super::*;

/// Our torrent data: librqbit's resume data and DHT nodes, and a copy of each .torrent.
pub fn state_dir() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("torrents"))
}

pub fn torrent_file(hash: &str) -> Option<PathBuf> {
    state_dir().map(|d| d.join("files").join(format!("{hash}.torrent")))
}

/// Torrents that left the list, what is kept of them still to be deleted ([`forget_copy`]).
static LEAVING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
/// Held while what is kept of a torrent is written or deleted.
static COPIES: Mutex<()> = Mutex::new(());

/// `hash` left the list: what is kept of it goes ([`forget_copy`]).
pub(super) fn leaving(hash: &str) {
    LEAVING.lock().unwrap().insert(hash.to_owned());
}

/// Delete the .torrent kept for a torrent [`leaving`] and the parts of its unticked files, and
/// before them, when `delete` is there, its files in its folder: `delete` is told which couldn't
/// be. One added again before that keeps them all ([`save_torrent`]). Blocks: beside the window.
pub(super) fn forget_copy(
    spec: &TorrentSpec,
    delete: Option<Box<dyn FnOnce(Vec<(PathBuf, std::io::Error)>) + Send>>,
) {
    let _one = COPIES.lock().unwrap();
    if !LEAVING.lock().unwrap().remove(&spec.hash) {
        return;
    }
    if let Some(told) = delete {
        let bytes = torrent_file(&spec.hash).and_then(|f| std::fs::read(f).ok());
        let left = match (state_dir(), bytes) {
            (Some(dir), Some(torrent)) => {
                mdm_torrent::delete_files(&dir, &torrent, &spec.folder, spec.files.as_deref())
                    .unwrap_or_default()
            }
            _ => {
                tracing::warn!("torrents: its files stay: the .torrent kept for it is gone");
                Vec::new()
            }
        };
        told(left);
    }
    delete_copy(&spec.hash);
}

fn delete_copy(hash: &str) {
    if let Some(f) = torrent_file(hash) {
        let _ = std::fs::remove_file(f);
    }
    if let Some(dir) = state_dir() {
        mdm_torrent::discard_parts(&dir, hash);
    }
}

pub fn save_torrent(hash: &str, bytes: &[u8]) -> std::io::Result<()> {
    // One that just left the list is back: what is still to be deleted of it stays.
    LEAVING.lock().unwrap().remove(hash);
    let _one = COPIES.lock().unwrap();
    let path = torrent_file(hash)
        // i18n: an error: the app has no folder for its own data
        .ok_or_else(|| std::io::Error::other(crate::i18n::t("no data folder").to_owned()))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Through a temporary file: Add trackers rewrites it, and a half-written copy would lose
    // the torrent.
    let tmp = path.with_extension("torrent.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, &path)
}

/// A magnet link for a torrent in the list, with its trackers, from the .torrent kept for it.
pub fn magnet_of(hash: &str) -> Option<String> {
    let bytes = std::fs::read(torrent_file(hash)?).ok()?;
    mdm_torrent::magnet_link(&bytes)
}

/// The trackers `meta` names that the .torrent kept for it lacks (the list has it already); none
/// for a private one, whose website says which it may ask.
pub fn new_trackers(meta: &mdm_torrent::Meta) -> Vec<String> {
    let kept = torrent_file(&meta.info_hash).and_then(|f| std::fs::read(f).ok());
    let Some(kept) = kept.filter(|k| !meta.private && !mdm_torrent::is_private(k)) else {
        return Vec::new();
    };
    let had = mdm_torrent::trackers::listed(&kept);
    let mut all = mdm_torrent::trackers::listed(&meta.torrent);
    all.retain(|t| !had.contains(t) && mdm_torrent::trackers::allowed(t, false));
    all
}

/// Whether a web address is a .torrent file's (Add URL, the browser): its path ends in
/// `.torrent`, or the browser named the file so or gave its type.
pub fn is_torrent_url(url: &url::Url, name: Option<&str>, mime: Option<&str>) -> bool {
    let ends = |s: &str| s.to_ascii_lowercase().ends_with(".torrent");
    matches!(url.scheme(), "http" | "https")
        && (ends(url.path())
            || name.is_some_and(ends)
            || mime.is_some_and(|m| {
                m.split(';')
                    .next()
                    .is_some_and(|m| m.trim().eq_ignore_ascii_case("application/x-bittorrent"))
            }))
}

/// A .torrent on the web: its address and the request it goes with (`App::request_parts`: the
/// browser's cookies and Referer, a site login, Proxy / Socks).
#[derive(Clone)]
pub struct Remote {
    pub url: url::Url,
    pub parts: crate::app::RequestParts,
}

/// Fetch a .torrent from the web with DDM's own downloader, as `remote` says; at most
/// `mdm_torrent::MAX_TORRENT_FILE` (a bigger file isn't a torrent, and is stopped there).
pub async fn fetch_torrent(remote: Remote) -> Result<Vec<u8>, String> {
    let not = || crate::errors::torrent(&mdm_torrent::TorrentError::NotATorrent);
    fetch_small(remote, mdm_torrent::MAX_TORRENT_FILE)
        .await?
        .ok_or_else(not)
}

/// Fetch a small file from the web (a .torrent, an RSS feed) with DDM's own downloader, as
/// `remote` says, into memory: None when it is bigger than `max` bytes (stopped there). Its
/// temporary file, resume state and part file are removed. Through the network adapter as it is
/// now: the request may have been made a while ago (one that waited its turn, a Look up again).
pub async fn fetch_small(mut remote: Remote, max: u64) -> Result<Option<Vec<u8>>, String> {
    use mdm_engine::download::{Destination, Download, Request};
    remote.parts.opts.route = crate::settings::own_route();
    let dir = state_dir().ok_or(crate::i18n::t("no data folder"))?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!(
        "fetched-{}.part-of-ddm",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let dl = Download::start(
        Request {
            url: remote.url,
            headers: remote.parts.headers,
            dest: Destination::File(path.clone()),
        },
        remote.parts.opts,
    );
    let too_big = loop {
        let s = dl.snapshot();
        if s.size.is_some_and(|z| z > max) || s.downloaded > max {
            dl.cancel();
            break true;
        }
        if matches!(s.state, State::Done | State::Failed | State::Cancelled) {
            break false;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };
    let res = dl.wait().await;
    let bytes = if too_big {
        Ok(None)
    } else {
        match res {
            Ok(_) => std::fs::read(&path)
                .map(|b| (b.len() as u64 <= max).then_some(b))
                .map_err(|e| e.to_string()),
            Err(e) => Err(crate::errors::describe(&e)),
        }
    };
    // The file, its resume state, and the part file a stopped one leaves.
    let _ = std::fs::remove_file(&path);
    mdm_engine::naming::remove_files_of(&path);
    bytes
}

/// A magnet link for a torrent (what the list shows as its address).
pub fn magnet_url(hash: &str, name: &str) -> url::Url {
    let mut u = url::Url::parse(&format!("magnet:?xt=urn:btih:{hash}")).expect("valid magnet");
    u.query_pairs_mut().append_pair("dn", name);
    u
}

/// A torrent's chosen files (indexes; None: all) as a set, for asking of each of its files: a
/// list asked so, for a torrent of tens of thousands of files, took seconds.
pub fn chosen_set(files: Option<&[usize]>) -> Option<std::collections::HashSet<usize>> {
    files.map(|f| f.iter().copied().collect())
}

/// The file the list row stands for: the torrent's folder, or its one file.
pub fn dest_for(meta: &mdm_torrent::Meta, dir: &Path, files: Option<&[usize]>) -> PathBuf {
    let folder = meta.folder_in(dir);
    let picked = chosen_set(files);
    let chosen: Vec<&mdm_torrent::FileEntry> = meta
        .files
        .iter()
        .enumerate()
        .filter(|(i, f)| !f.padding && picked.as_ref().is_none_or(|c| c.contains(i)))
        .map(|(_, f)| f)
        .collect();
    match chosen.as_slice() {
        [one] if meta.files.iter().filter(|f| !f.padding).count() == 1 => folder.join(&one.path),
        _ => folder,
    }
}
