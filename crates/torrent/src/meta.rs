//! What a torrent holds, read from its .torrent or a magnet link's metadata, before anything is
//! downloaded: its files (their names checked for this system, `names`), size and folder.

use crate::*;

/// The most a .torrent file may be (#40): the largest real ones (a great many files) are a few
/// MB; anything bigger isn't one, and would be read whole into memory.
pub const MAX_TORRENT_FILE: u64 = 10 << 20;

/// A .torrent file from disk, at most `MAX_TORRENT_FILE` (a bigger one: `InvalidData`).
pub fn read_file(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_TORRENT_FILE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_TORRENT_FILE {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "larger than a .torrent file can be",
        ));
    }
    Ok(bytes)
}

/// A .torrent file's bytes: a torrent, whose names are safe for this system (`names`).
pub(crate) fn check_bytes(torrent: &[u8]) -> Result<(), TorrentError> {
    let meta = librqbit::torrent_from_bytes(torrent).map_err(|_| not_a_torrent(torrent))?;
    safe_names(
        meta.info
            .data
            .validate()
            .map_err(engine)?
            .iter_file_details(),
    )
}

/// Why librqbit can't read `torrent`: a v2-only torrent says so (`V2Only`); anything else isn't
/// a torrent.
pub(crate) fn not_a_torrent(torrent: &[u8]) -> TorrentError {
    if crate::magnet::torrent_v2_only(torrent) {
        TorrentError::V2Only
    } else {
        TorrentError::NotATorrent
    }
}

/// Whether a .torrent is private (BEP 27): its peers come from its trackers only (librqbit asks
/// neither the DHT nor the local network for it, nor trades peers with them).
pub fn is_private(torrent: &[u8]) -> bool {
    librqbit::torrent_from_bytes(torrent).is_ok_and(|m| m.info.data.private)
}

/// A magnet link for a .torrent: its hash, its name and its trackers (`trackers::listed`).
pub fn magnet_link(torrent: &[u8]) -> Option<String> {
    let meta = librqbit::torrent_from_bytes(torrent).ok()?;
    let enc = |s: &str| url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
    let mut link = format!("magnet:?xt=urn:btih:{}", meta.info_hash.as_string());
    if let Some(name) = meta.info.data.validate().ok()?.name() {
        link.push_str(&format!("&dn={}", enc(&name)));
    }
    for t in trackers::listed(torrent) {
        link.push_str(&format!("&tr={}", enc(&t)));
    }
    Some(link)
}

/// Read the safe file list from a saved torrent without starting a session.
pub fn files_from_bytes(torrent: &[u8]) -> Result<Vec<FileEntry>, TorrentError> {
    check_bytes(torrent)?;
    let meta = librqbit::torrent_from_bytes(torrent).map_err(|_| TorrentError::NotATorrent)?;
    let info = meta.info.data.validate().map_err(engine)?;
    Ok(info
        .iter_file_details()
        .map(|f| FileEntry {
            path: f.filename.to_pathbuf(),
            size: f.len,
            padding: f.attrs().padding,
        })
        .collect())
}

/// What a saved .torrent says it is, without starting a session.
#[derive(Clone, Debug)]
pub struct Contents {
    pub name: String,
    pub files: Vec<FileEntry>,
    /// Private (BEP 27).
    pub private: bool,
}

/// A saved .torrent's name, files and privacy.
pub fn contents_from_bytes(torrent: &[u8]) -> Result<Contents, TorrentError> {
    let files = files_from_bytes(torrent)?;
    let meta = librqbit::torrent_from_bytes(torrent).map_err(|_| TorrentError::NotATorrent)?;
    let private = meta.info.data.private;
    let info = meta.info.data.validate().map_err(engine)?;
    Ok(Contents {
        name: info.name().map(|n| n.into_owned()).unwrap_or_default(),
        files,
        private,
    })
}

/// The torrent's file names checked for this system (`names`); padding files are never written.
pub(crate) fn safe_names<'a, B: AsRef<[u8]> + 'a>(
    files: impl Iterator<Item = librqbit::FileDetails<'a, B>>,
) -> Result<(), TorrentError> {
    names::check(files.filter(|f| !f.attrs().padding).map(|f| {
        f.filename
            .iter_components()
            .map(|part| part.into_owned())
            .collect::<Vec<String>>()
    }))
    .map_err(TorrentError::UnsafeName)
}

/// Where a torrent comes from.
#[derive(Clone, Debug)]
pub enum Source {
    Magnet(String),
    /// The bytes of a .torrent file.
    File(Vec<u8>),
}

impl Source {
    /// A magnet link, or nothing.
    pub fn magnet(text: &str) -> Option<Source> {
        let t = text.trim();
        t.get(..8)
            .is_some_and(|s| s.eq_ignore_ascii_case("magnet:?"))
            .then(|| Source::Magnet(t.to_owned()))
    }

    /// What a person typed or pasted where a torrent is asked for: a magnet link, or an info
    /// hash alone (40 hex digits, or 32 base32 letters) as the magnet link it stands for. Not
    /// for texts DDM finds by itself (the clipboard): a git commit looks the same.
    pub fn typed(text: &str) -> Option<Source> {
        Source::magnet(text).or_else(|| {
            let t = text.trim();
            if !matches!(t.len(), 32 | 40) || !t.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return None;
            }
            let link = format!("magnet:?xt=urn:btih:{t}");
            magnet::info_hash(&link).map(|_| Source::Magnet(link))
        })
    }
}

/// One file inside a torrent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    /// Relative to the torrent's folder.
    pub path: PathBuf,
    pub size: u64,
    /// BEP 47 padding files: never shown, never chosen.
    pub padding: bool,
}

/// What a torrent holds, before anything is downloaded.
#[derive(Clone, Debug)]
pub struct Meta {
    pub name: String,
    pub info_hash: String,
    pub files: Vec<FileEntry>,
    pub piece_length: u32,
    /// A .torrent file for it (for a magnet: built from the metadata the peers sent), kept by the
    /// app so the torrent can be added again without asking the swarm.
    pub torrent: Vec<u8>,
    /// Peers already met while fetching the metadata, and those a magnet link names (`x.pe`).
    pub peers: Vec<SocketAddr>,
    /// Private (BEP 27): peers from its trackers only.
    pub private: bool,
    /// The files a magnet link selects (`so=`, BEP 53): Add torrent ticks these alone. None:
    /// all.
    pub selected: Option<Vec<usize>>,
}

impl Meta {
    pub fn total(&self) -> u64 {
        self.files
            .iter()
            .filter(|f| !f.padding)
            .map(|f| f.size)
            .sum()
    }

    /// Where its files go when saved in `dir`: a torrent of several files gets its own folder
    /// (named after it), a single file goes straight in.
    pub fn folder_in(&self, dir: &Path) -> PathBuf {
        if self.files.iter().filter(|f| !f.padding).count() > 1 {
            let name: String = self
                .name
                .chars()
                .map(|c| {
                    if r#"<>:"/\|?*"#.contains(c) || c.is_control() {
                        '_'
                    } else {
                        c
                    }
                })
                .collect();
            let name = name.trim().trim_end_matches(['.', ' ']);
            if name.is_empty() {
                dir.join(&self.info_hash)
            } else if mdm_engine::naming::is_windows_reserved(name) {
                // `CON`, `NUL.2024`: Windows makes no folder of a device's name.
                dir.join(format!("_{name}"))
            } else {
                dir.join(name)
            }
        } else {
            dir.to_owned()
        }
    }

    /// Its files (padding never counts) that already exist where it would write them in `dir`
    /// (`folder_in`). Unticked ones count too: one that is there with something in it is opened
    /// with the others (`parking`), and gets the parts of the pieces it shares with ticked ones;
    /// an unticked file that isn't there is never made.
    pub fn existing_in(&self, dir: &Path) -> Vec<PathBuf> {
        let base = self.folder_in(dir);
        self.files
            .iter()
            .filter(|f| !f.padding)
            .map(|f| base.join(&f.path))
            .filter(|p| p.exists())
            .collect()
    }
}
