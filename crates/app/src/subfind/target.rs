//! Which video subtitles are found for: a finished file on the disk, or a torrent's file (the
//! one a player plays, else the one Play would start at), where it is or will be on the disk,
//! its size, its folder's name (a release's words when the file's name has none) and its
//! episode; and its OpenSubtitles hash, from the disk or from the torrent's first and last
//! pieces (reading them through DDM's stream asks for them first). And the subtitle files Find
//! subtitles saved beside a torrent's files, for its next play.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use mdm_torrent::FileEntry;
use mdm_torrent::media::{self, Kind};

use crate::app::player;

/// What the person asked subtitles for.
#[derive(Clone)]
pub enum Video {
    /// A file on the disk.
    File(PathBuf),
    /// A torrent's file `index` (None: the one Play would start at).
    Torrent {
        hash: String,
        /// Its files' folder (`TorrentSpec::folder`).
        folder: PathBuf,
        /// The files chosen to download (None: all).
        chosen: Option<Vec<usize>>,
        index: Option<usize>,
        /// The session, when it has the torrent.
        session: Option<Arc<mdm_torrent::Torrents>>,
    },
}

/// A request: download `item`'s video; `playing`: the player's entry for it (a player plays it:
/// what is found is loaded there at once).
#[derive(Clone)]
pub struct Ask {
    pub item: u64,
    pub video: Video,
    pub playing: Option<player::From>,
}

/// A torrent's file, for its hash.
#[derive(Clone)]
pub struct TorrentFile {
    pub session: Arc<mdm_torrent::Torrents>,
    pub hash: String,
    pub index: usize,
    /// Chosen to download (an unticked file's stream would make it on the disk: not read).
    pub chosen: bool,
}

/// The video found for an [`Ask`].
#[derive(Clone)]
pub struct Target {
    pub item: u64,
    /// Where it is, or will be, on the disk.
    pub video: PathBuf,
    /// The release's folder name (a torrent's own name, or the file's folder).
    pub folder: Option<String>,
    pub size: Option<u64>,
    pub episode: Option<(u32, u32)>,
    pub torrent: Option<TorrentFile>,
    pub playing: Option<player::From>,
}

impl Target {
    /// Its file name.
    pub fn name(&self) -> String {
        self.video.file_name().map_or_else(
            || self.video.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }
}

fn episode_of(path: &Path) -> Option<(u32, u32)> {
    media::episode(path).map(|e| (e.season, e.episode))
}

/// The folder a file is in, by name: a release's words when the file's own name has none.
fn folder_name(path: &Path) -> Option<String> {
    path.parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
}

/// The video an [`Ask`] means (may read the disk and the torrent's kept file: not on the
/// window's thread). None: there is no video.
pub fn resolve(ask: &Ask) -> Option<Target> {
    match &ask.video {
        Video::File(path) => {
            let path = match &ask.playing {
                Some(player::From::Disk(p)) => p.clone(),
                _ => path.clone(),
            };
            (media::kind(&path) == Kind::Video).then(|| Target {
                item: ask.item,
                size: std::fs::metadata(&path).ok().map(|m| m.len()),
                folder: folder_name(&path),
                episode: episode_of(&path),
                video: path,
                torrent: None,
                playing: ask.playing.clone(),
            })
        }
        Video::Torrent {
            hash,
            folder,
            chosen,
            index,
            session,
        } => {
            let files: Vec<FileEntry> = session
                .as_ref()
                .and_then(|t| t.seen_files(hash))
                .map(|(f, _, _)| f)
                .or_else(|| {
                    crate::torrents::torrent_file(hash)
                        .and_then(|f| std::fs::read(f).ok())
                        .and_then(|b| mdm_torrent::files_from_bytes(&b).ok())
                })?;
            // The file the player plays (its stream's index, or a finished torrent's path).
            let index = match &ask.playing {
                Some(player::From::Torrent(i) | player::From::Remote(i)) => Some(*i),
                Some(player::From::Disk(p)) => {
                    files.iter().position(|f| folder.join(&f.path) == *p)
                }
                None => *index,
            }
            .or_else(|| start_index(hash, &files, chosen.as_deref()))?;
            let file = files.get(index)?;
            if media::kind(&file.path) != Kind::Video {
                return None;
            }
            let video = folder.join(&file.path);
            // A torrent of several files: its own name is its first folder.
            let release = file
                .path
                .components()
                .next()
                .filter(|_| file.path.components().count() > 1)
                .map(|c| c.as_os_str().to_string_lossy().into_owned());
            Some(Target {
                item: ask.item,
                folder: release.or_else(|| folder_name(&video)),
                size: Some(file.size),
                episode: episode_of(&file.path),
                torrent: session.clone().map(|session| TorrentFile {
                    session,
                    hash: hash.clone(),
                    index,
                    chosen: chosen.as_ref().is_none_or(|c| c.contains(&index)),
                }),
                video,
                playing: ask.playing.clone(),
            })
        }
    }
}

/// The video Play would start at: where it was left, a series' first episode, a film's main file.
fn start_index(hash: &str, files: &[FileEntry], chosen: Option<&[usize]>) -> Option<usize> {
    let entries: Vec<player::Entry> = player::torrent_entries(hash, files, &player::From::Torrent)
        .into_iter()
        .filter(|e| e.video)
        .collect();
    if entries.is_empty() {
        return None;
    }
    let memory = player::memory::folder()
        .map(|d| player::memory::Memory::load(&d))
        .unwrap_or_default();
    let at = player::pick_start(&entries, files, chosen, None, &memory);
    match entries.get(at)?.from {
        player::From::Torrent(i) => Some(i),
        player::From::Disk(_) | player::From::Remote(_) => None,
    }
}

/// How long a torrent's first and last pieces are waited for: then it is found by name alone.
const PIECES_WAIT: Duration = Duration::from_secs(20);

/// The video's OpenSubtitles hash: from the disk when it is all there, else from the torrent's
/// first and last pieces (asked for first by reading them); None when they don't come in time.
pub async fn hash(t: &Target) -> Option<String> {
    let size = t.size?;
    if let Some(tf) = &t.torrent {
        let done = tf
            .session
            .seen(&tf.hash)
            .and_then(|s| s.file_done.get(tf.index).copied())
            .unwrap_or(0);
        if done < size {
            if !tf.chosen {
                return None;
            }
            let read = async {
                let mut s = player::server::torrent_stream(&tf.session, &tf.hash, tf.index)
                    .await
                    .ok()?;
                mdm_tools::subtitles_find::moviehash_reader(&mut s, size)
                    .await
                    .ok()
                    .flatten()
            };
            return tokio::time::timeout(PIECES_WAIT, read).await.ok().flatten();
        }
    }
    let path = t.video.clone();
    crate::launch::blocking_here(move || {
        mdm_tools::subtitles_find::moviehash_file(&path)
            .ok()
            .flatten()
    })
    .await
    .ok()
    .flatten()
}

/// Whether the list's right-click offers Find subtitles... for `item`: a finished video file, or
/// a torrent with a video in it.
pub fn offered(host: &crate::torrents::Host, item: &crate::model::Item) -> bool {
    if item.remote.is_some() {
        return false;
    }
    match &item.torrent {
        Some(spec) => host
            .get()
            .and_then(|t| t.seen_files(&spec.hash))
            .map_or_else(
                || player::torrent_playable(host, &spec.hash),
                |(files, _, _)| {
                    files
                        .iter()
                        .any(|f| !f.padding && media::kind(&f.path) == Kind::Video)
                },
            ),
        None => {
            item.status == crate::model::Status::Complete && media::kind(&item.dest) == Kind::Video
        }
    }
}

/// Of `listing` (the subtitle files of `video`'s folder), those that go with it (its name, then
/// a language), as Find subtitles saves them; those of `known` (the torrent's own) left out.
fn beside(video: &Path, listing: &[PathBuf], known: &[PathBuf]) -> Vec<PathBuf> {
    let Some(stem) = video.file_stem() else {
        return Vec::new();
    };
    let stem = stem.to_string_lossy().to_lowercase();
    listing
        .iter()
        .filter(|p| {
            !known.contains(p)
                && p.file_name().is_some_and(|n| {
                    n.to_string_lossy()
                        .to_lowercase()
                        .strip_prefix(&stem)
                        .is_some_and(|rest| rest.starts_with('.'))
                })
        })
        .cloned()
        .collect()
}

/// The subtitle files in `dir`, by name.
fn subtitle_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| media::kind(p) == Kind::Subtitle)
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// A torrent played from its stream: the subtitle files saved beside its videos on the disk
/// (`folder`, its files' folder) join each entry's own, so the player shows them too. Each
/// folder is read once.
pub fn add_saved(entries: &mut [player::Entry], folder: &Path, files: &[FileEntry]) {
    let known: Vec<PathBuf> = files.iter().map(|f| folder.join(&f.path)).collect();
    let mut listings: std::collections::HashMap<PathBuf, Vec<PathBuf>> = Default::default();
    for e in entries.iter_mut().filter(|e| e.video) {
        let (player::From::Torrent(i) | player::From::Remote(i)) = e.from else {
            continue;
        };
        let Some(f) = files.get(i) else { continue };
        let video = folder.join(&f.path);
        let Some(dir) = video.parent() else { continue };
        let listing = listings
            .entry(dir.to_owned())
            .or_insert_with(|| subtitle_files(dir));
        for path in beside(&video, listing, &known) {
            let name = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            e.subs.push(player::Sub {
                from: player::From::Disk(path),
                name,
            });
        }
    }
}
