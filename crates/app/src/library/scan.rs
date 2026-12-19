//! What the Library is made of: each finished download that may hold videos or songs, as the
//! window hands it over (`Source`, cheap to take at every look), and the files found in it
//! (`scan`), off the window's thread: a plain download's file, a torrent's files from the
//! .torrent kept for it (its chosen files, extras left out when it has its main videos), a
//! folder's files. Each file's header is read there too (its tracks and length,
//! [`super::probe`]), once per scan: the worker keeps what it found until the download changes.

use std::path::{Path, PathBuf};

use mdm_torrent::FileEntry;
use mdm_torrent::media::{self, Kind};

use super::media::{Facts, Media};
use super::probe::Probe;
use crate::app::player::memory;

/// A torrent download's part of a [`Source`].
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct TorrentSource {
    pub hash: String,
    /// Where its files are.
    pub folder: PathBuf,
    /// The files chosen (None: all).
    pub chosen: Option<Vec<usize>>,
}

/// A finished download that may hold videos or songs.
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Source {
    pub item: u64,
    pub dest: PathBuf,
    /// When it finished (unix seconds; 0: unknown).
    pub added: i64,
    pub torrent: Option<TorrentSource>,
    /// The files it wrote, when it keeps them (a folder's).
    pub files: Option<Vec<PathBuf>>,
    /// A video page's download that kept only the sound ("audio only").
    pub sound: bool,
    /// A video page's download (yt-dlp, a stream DDM read): a web video, not a release.
    pub web: bool,
}

impl Source {
    /// Download `item`'s source, when it is finished and may hold something to play (a file
    /// that plays, a torrent, a folder); None otherwise. One only watched (Watch now) isn't the
    /// person's to keep yet: the Movies page has it, the Library once it is saved.
    pub fn of(item: &crate::model::Item) -> Option<Source> {
        if item.status != crate::model::Status::Complete
            || !item.listed()
            || item.missing
            || item.gallery.is_some()
            || item.only_watched()
        {
            return None;
        }
        let torrent = item
            .torrent
            .as_ref()
            .filter(|_| item.remote.is_none())
            .map(|t| TorrentSource {
                hash: t.hash.to_ascii_lowercase(),
                folder: t.folder.clone(),
                chosen: t.files.clone(),
            });
        let files = item.written_files.clone();
        // A file that doesn't play, outside a torrent or a folder: nothing for the Library.
        if torrent.is_none() && files.is_none() && item.remote.is_none() {
            media::playable(&item.dest).then_some(())?;
        }
        let sound = item.video.as_ref().is_some_and(|v| {
            let ext = item.dest.extension().and_then(|e| e.to_str()).unwrap_or("");
            mdm_tools::resolve::sound_only(&v.selector, ext)
        });
        Some(Source {
            item: item.id,
            dest: item.dest.clone(),
            added: item.log.last().map_or(0, |(at, _)| *at),
            torrent,
            files,
            sound,
            web: item.video.is_some(),
        })
    }

    /// A number that changes when anything of it does (a moved file, chosen files).
    pub fn stamp(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.hash(&mut h);
        h.finish()
    }
}

/// What a scan reads from the disk (the real one off the window's thread; a made-up one in the
/// tests).
pub trait Disk {
    /// Torrent `hash`'s files, from the .torrent kept for it.
    fn torrent_files(&self, hash: &str) -> Option<Vec<FileEntry>>;
    fn is_file(&self, path: &Path) -> bool;
    fn is_dir(&self, path: &Path) -> bool;
    /// A file's size; None when it isn't there.
    fn size(&self, path: &Path) -> Option<u64>;
    /// The files under `dir` (a few levels down, a few thousand at most).
    fn walk(&self, dir: &Path) -> Vec<PathBuf>;
    /// What a file's header says it holds.
    fn probe(&self, path: &Path) -> Probe;
}

/// The disk itself.
pub struct RealDisk;

impl Disk for RealDisk {
    fn torrent_files(&self, hash: &str) -> Option<Vec<FileEntry>> {
        let bytes = std::fs::read(crate::torrents::torrent_file(hash)?).ok()?;
        mdm_torrent::files_from_bytes(&bytes).ok()
    }

    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn size(&self, path: &Path) -> Option<u64> {
        std::fs::metadata(path)
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
    }

    fn walk(&self, dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut todo = vec![(dir.to_owned(), 0)];
        while let Some((d, depth)) = todo.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                match e.file_type() {
                    Ok(t) if t.is_dir() && depth < 4 => todo.push((p, depth + 1)),
                    Ok(t) if t.is_file() => out.push(p),
                    _ => {}
                }
                if out.len() >= 5000 {
                    return out;
                }
            }
        }
        out
    }

    fn probe(&self, path: &Path) -> Probe {
        super::probe::file(path)
    }
}

/// The videos and songs of `src`, whether their files are there or not (the worker looks).
pub fn scan(src: &Source, disk: &dyn Disk) -> Vec<Media> {
    if let Some(t) = &src.torrent {
        return torrent(src, t, disk);
    }
    let files = match &src.files {
        Some(f) => f.clone(),
        None if disk.is_dir(&src.dest) => disk.walk(&src.dest),
        None => vec![src.dest.clone()],
    };
    // Their sizes come with the worker's look at them.
    files
        .into_iter()
        .filter(|p| media::playable(p) && !media::is_sample(p))
        .map(|p| make(src, disk, memory::file_key(&p), p, 0, None, Vec::new()))
        .collect()
}

/// A torrent's videos (its main ones, extras left out when it has them) and songs, among the
/// files chosen.
fn torrent(src: &Source, t: &TorrentSource, disk: &dyn Disk) -> Vec<Media> {
    let Some(files) = disk.torrent_files(&t.hash) else {
        return Vec::new();
    };
    let chosen = |i: usize| t.chosen.as_ref().is_none_or(|c| c.contains(&i));
    let of = |k: Kind| -> Vec<usize> {
        (0..files.len())
            .filter(|&i| !files[i].padding && chosen(i) && media::kind(&files[i].path) == k)
            .collect()
    };
    let videos = of(Kind::Video);
    let main: Vec<usize> = videos
        .iter()
        .copied()
        .filter(|&i| !media::is_extra(&files[i].path))
        .collect();
    let mut picked = if main.is_empty() { videos } else { main };
    picked.extend(of(Kind::Audio));
    picked
        .into_iter()
        .map(|i| {
            let path = t.folder.join(&files[i].path);
            let subs = media::subtitles_for(i, &files)
                .into_iter()
                .filter(|&s| chosen(s))
                .map(|s| t.folder.join(&files[s].path))
                .filter(|p| disk.is_file(p))
                .collect();
            make(
                src,
                disk,
                memory::torrent_key(&t.hash, i),
                path,
                files[i].size,
                Some((t.hash.clone(), i)),
                subs,
            )
        })
        .collect()
}

/// A file of `src`: what it is from its name, its header and its download.
fn make(
    src: &Source,
    disk: &dyn Disk,
    key: String,
    path: PathBuf,
    size: u64,
    torrent: Option<(String, usize)>,
    subs: Vec<PathBuf>,
) -> Media {
    let probe = disk.probe(&path);
    let facts = Facts {
        video: probe.video,
        length: probe.length,
        sound: src.sound,
        web: src.web,
    };
    Media {
        size,
        added: src.added,
        torrent,
        subs,
        ..Media::new(src.item, key, path, &facts)
    }
}
