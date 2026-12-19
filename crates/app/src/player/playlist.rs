//! What to play: a torrent's files in their play order with each one's subtitles, a file on
//! the disk, where a playlist starts, and the playlist as the player is given it.

use super::*;

/// A file's last name.
pub(super) fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// A subtitle's name for the player: its language's code before the extension when the name
/// gives it otherwise ("2_English.srt" → "2_English.en.srt"; "Movie.en.srt" stays).
pub fn sub_name(path: &Path) -> String {
    let name = file_name(path);
    let Some(lang) = media::subtitle_language(path) else {
        return name;
    };
    let p = Path::new(&name);
    let (Some(stem), Some(ext)) = (p.file_stem(), p.extension()) else {
        return name;
    };
    let stem = stem.to_string_lossy();
    if stem
        .rsplit('.')
        .next()
        .is_some_and(|last| last.eq_ignore_ascii_case(lang))
    {
        return name;
    }
    format!("{stem}.{lang}.{}", ext.to_string_lossy())
}

/// A torrent's files to play (`media::play_order`), each with its subtitles, every one from
/// `from` (the stream, or the disk under the torrent's folder).
pub fn torrent_entries(
    hash: &str,
    files: &[FileEntry],
    from: &dyn Fn(usize) -> From,
) -> Vec<Entry> {
    media::play_order(files)
        .into_iter()
        .map(|i| Entry {
            from: from(i),
            name: file_name(&files[i].path),
            key: memory::torrent_key(hash, i),
            video: media::kind(&files[i].path) == Kind::Video,
            subs: media::subtitles_for(i, files)
                .into_iter()
                .map(|s| Sub {
                    from: from(s),
                    name: sub_name(&files[s].path),
                })
                .collect(),
        })
        .collect()
}

/// The most files of a folder looked at for its playlist (a folder of a whole library).
const FOLDER_MOST: usize = 5000;

/// What files opened from the system play, and the entry to start at: several, as given (those
/// that play); one, with the rest of its folder in play order after and before it (a series'
/// episodes, an album's tracks: `media::play_order`), each with the subtitles beside it, when it
/// is among them; else alone.
pub fn opened_entries(paths: &[PathBuf]) -> (Vec<Entry>, usize) {
    let paths: Vec<PathBuf> = paths
        .iter()
        .map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()))
        .filter(|p| p.is_file() && media::playable(p))
        .collect();
    match paths.as_slice() {
        [] => (Vec::new(), 0),
        [one] => folder_entries(one).unwrap_or_else(|| (vec![file_entry(one)], 0)),
        many => (many.iter().map(|p| file_entry(p)).collect(), 0),
    }
}

/// `path`'s folder as a playlist starting at it: None when it isn't among the folder's played
/// files (a sample among episodes, a sound among videos).
fn folder_entries(path: &Path) -> Option<(Vec<Entry>, usize)> {
    let dir = path.parent()?;
    let files: Vec<FileEntry> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .take(FOLDER_MOST)
        .map(|e| FileEntry {
            path: PathBuf::from(e.file_name()),
            size: e.metadata().map(|m| m.len()).unwrap_or(0),
            padding: false,
        })
        .collect();
    let order = media::play_order(&files);
    let here = files.iter().position(|f| dir.join(&f.path) == path)?;
    let start = order.iter().position(|&i| i == here)?;
    let entries = order
        .iter()
        .map(|&i| {
            let full = dir.join(&files[i].path);
            Entry {
                name: file_name(&full),
                key: memory::file_key(&full),
                video: media::kind(&full) == Kind::Video,
                subs: media::subtitles_for(i, &files)
                    .into_iter()
                    .map(|s| Sub {
                        from: From::Disk(dir.join(&files[s].path)),
                        name: sub_name(&files[s].path),
                    })
                    .collect(),
                from: From::Disk(full),
            }
        })
        .collect();
    Some((entries, start))
}

/// A file on the disk (any download's), to play alone: the player finds subtitles beside it.
pub fn file_entry(path: &Path) -> Entry {
    Entry {
        from: From::Disk(path.to_owned()),
        name: file_name(path),
        key: memory::file_key(path),
        video: media::kind(path) == Kind::Video,
        subs: Vec::new(),
    }
}

/// Whether `name` is something the player plays (a video or a sound).
pub fn playable(name: &Path) -> bool {
    media::playable(name)
}

/// Whether torrent `hash` has a video or sound file to play: from its files as the session last
/// read them (never waits); a torrent out of the session, from the .torrent kept for it, read
/// beside the window once (true until known: Play then says when there is nothing to play).
pub fn torrent_playable(host: &crate::torrents::Host, hash: &str) -> bool {
    if let Some((files, _, _)) = host.get().and_then(|t| t.seen_files(hash)) {
        return files.iter().any(|f| !f.padding && media::playable(&f.path));
    }
    static KNOWN: LazyLock<Mutex<std::collections::HashMap<String, Option<bool>>>> =
        LazyLock::new(Default::default);
    let mut known = KNOWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match known.get(hash) {
        Some(Some(playable)) => *playable,
        Some(None) => true,
        None => {
            known.insert(hash.to_owned(), None);
            let hash = hash.to_owned();
            crate::launch::spawn("player-files", move || {
                let playable = crate::torrents::read_torrent(&hash)
                    .and_then(|b| mdm_torrent::files_from_bytes(&b).ok())
                    .is_none_or(|files| {
                        files.iter().any(|f| !f.padding && media::playable(&f.path))
                    });
                KNOWN
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .insert(hash, Some(playable));
            });
            true
        }
    }
}

/// Whether download `item` can play: a torrent with a video or sound file
/// ([`torrent_playable`], [`remote_playable`]), or a video or sound file, finished or still
/// downloading ([`web_playable`]).
pub fn item_playable(host: &crate::torrents::Host, item: &crate::model::Item) -> bool {
    if item.remote.is_some() && item.status != crate::model::Status::Complete {
        return remote_playable(item);
    }
    match &item.torrent {
        Some(spec) => item.remote.is_none() && torrent_playable(host, &spec.hash),
        None => {
            (item.status == crate::model::Status::Complete && media::playable(&item.dest))
                || web_playable(item)
        }
    }
}

/// Whether `item` is an ordinary download of a video or sound file, not finished, that can play
/// while it downloads ([`web`]): one whose size is known. A site's video made of several streams
/// (its helper's own job) plays once it is put together.
pub fn web_playable(item: &crate::model::Item) -> bool {
    item.status != crate::model::Status::Complete
        && item.torrent.is_none()
        && item.remote.is_none()
        && item.video.is_none()
        && item.gallery.is_none()
        && item.ed2k.is_none()
        && item.size.is_some_and(|s| s > 0)
        && !item.size_approx
        && media::playable(&item.dest)
}

/// Whether a torrent through a debrid service (#44), not finished, has a video or sound file:
/// from its files once the service has them; true until then (Play then waits for them, and says
/// when there is nothing to play).
pub fn remote_playable(item: &crate::model::Item) -> bool {
    let Some(crate::model::Job::Remote(job)) = item.live.as_ref().map(|l| &l.dl) else {
        return true;
    };
    job.play_files().is_none_or(|files| {
        files
            .iter()
            .any(|f| !f.path.is_empty() && media::playable(Path::new(&f.path)))
    })
}

/// Where a torrent's playlist starts: the file `picked` when it is in it; else the one left most
/// recently in the middle (a series goes on where it was); else, among those still chosen, a
/// series' first episode, or the biggest video of the rest (a film's main file).
pub fn pick_start(
    entries: &[Entry],
    files: &[FileEntry],
    chosen: Option<&[usize]>,
    picked: Option<usize>,
    memory: &memory::Memory,
) -> usize {
    let index = |e: &Entry| match e.from {
        From::Torrent(i) | From::Remote(i) => Some(i),
        From::Disk(_) => None,
    };
    let torrent_index = |e: &Entry| {
        index(e).or_else(|| {
            // A finished torrent's entries are on the disk: their index is in their key.
            e.key.rsplit(':').next().and_then(|i| i.parse().ok())
        })
    };
    if let Some(p) = picked
        && let Some(at) = entries.iter().position(|e| torrent_index(e) == Some(p))
    {
        return at;
    }
    if let Some(key) = memory.latest(entries.iter().map(|e| e.key.as_str())) {
        return entries.iter().position(|e| e.key == key).unwrap_or(0);
    }
    let candidates: Vec<usize> = (0..entries.len())
        .filter(|&at| {
            chosen.is_none_or(|c| torrent_index(&entries[at]).is_some_and(|i| c.contains(&i)))
        })
        .collect();
    let candidates = if candidates.is_empty() {
        (0..entries.len()).collect()
    } else {
        candidates
    };
    let episodes = candidates.iter().any(|&at| {
        torrent_index(&entries[at])
            .and_then(|i| files.get(i))
            .is_some_and(|f| media::episode(&f.path).is_some())
    });
    // A series from its first episode; an album from its first track.
    if episodes || candidates.iter().all(|&at| !entries[at].video) {
        return candidates[0];
    }
    candidates
        .iter()
        .copied()
        .max_by_key(|&at| {
            torrent_index(&entries[at])
                .and_then(|i| files.get(i))
                .map_or(0, |f| f.size)
        })
        .unwrap_or(0)
}

/// A subtitle file as the player is given it over its IPC once its video is loaded: where it is,
/// its title and its language (the player can't tell an address's language by itself).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SubTrack {
    pub(super) target: String,
    pub(super) title: String,
    pub(super) lang: String,
}

/// The addresses and paths `plan`'s entries are played from, and where each starts: the player's
/// playlist ([`args::Entry`]); and each entry's subtitle files ([`SubTrack`]).
pub(super) fn playlist(
    plan: &Plan,
    server: Option<&server::Server>,
    memory: &memory::Memory,
) -> (Vec<args::Entry>, Vec<Vec<SubTrack>>) {
    let target = |from: &From, name: &str| match (from, server) {
        (From::Torrent(i) | From::Remote(i), Some(s)) => s.url(*i, name),
        (From::Torrent(_) | From::Remote(_), None) => String::new(),
        (From::Disk(p), _) => p.display().to_string(),
    };
    let entries = plan
        .entries
        .iter()
        .map(|e| args::Entry {
            target: target(&e.from, &e.name),
            title: e.video.then(|| e.name.clone()),
            subs: Vec::new(),
            start: memory.start(&e.key),
        })
        .collect();
    let subs = plan
        .entries
        .iter()
        .map(|e| {
            e.subs
                .iter()
                .map(|s| {
                    let lang = media::subtitle_language(Path::new(&s.name)).unwrap_or_default();
                    let stem = Path::new(&s.name)
                        .file_stem()
                        .map_or_else(|| s.name.clone(), |n| n.to_string_lossy().into_owned());
                    // "Show.S01E01.en" → "Show.S01E01": the language is said on its own.
                    let title = stem
                        .strip_suffix(&format!(".{lang}"))
                        .filter(|t| !lang.is_empty() && !t.is_empty())
                        .map_or(stem.clone(), str::to_owned);
                    SubTrack {
                        target: target(&s.from, &s.name),
                        title,
                        lang: lang.to_owned(),
                    }
                })
                .collect()
        })
        .collect();
    (entries, subs)
}

/// Which of `subs` the player shows: the first in the language it prefers most (the one the
/// person `chose` for this show before, the interface's, then English:
/// [`args::subtitles_first`]); none when none is in one of them (the player's own choice among
/// its embedded subtitles stands), or they were turned off.
pub(super) fn preferred_sub(
    subs: &[SubTrack],
    chose: &memory::Tracks,
    lang: &str,
) -> Option<usize> {
    if chose.subs == memory::NO_SUBS {
        return None;
    }
    let prefs = args::subtitles_first(chose, lang);
    prefs
        .split(',')
        .find_map(|p| subs.iter().position(|s| args::same_language(&s.lang, p)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn files(names: &[(&str, u64)]) -> Vec<FileEntry> {
        names
            .iter()
            .map(|(n, s)| FileEntry {
                path: PathBuf::from(n),
                size: *s,
                padding: false,
            })
            .collect()
    }

    /// A series: its episodes in order, each with its own subtitles (their language in the name
    /// the player sees), extras and text left out.
    #[test]
    fn a_series_plays_in_order_with_each_episodes_subtitles() {
        let f = files(&[
            ("Show/Show.S01E02.mkv", 900),
            ("Show/Show.S01E01.mkv", 900),
            ("Show/Subs/Show.S01E01/2_English.srt", 1),
            ("Show/Show.S01E02.fr.srt", 1),
            ("Show/Sample/sample.mkv", 10),
            ("Show/Show.nfo", 1),
        ]);
        let e = torrent_entries("ABC", &f, &|i| From::Torrent(i));
        assert_eq!(
            e.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["Show.S01E01.mkv", "Show.S01E02.mkv"]
        );
        assert_eq!(e[0].from, From::Torrent(1));
        assert_eq!(e[0].key, "t:abc:1");
        assert!(e[0].video);
        assert_eq!(
            e[0].subs,
            [Sub {
                from: From::Torrent(2),
                name: "2_English.en.srt".into()
            }]
        );
        assert_eq!(e[1].subs[0].name, "Show.S01E02.fr.srt");
        // From the disk, once finished.
        let dir = Path::new("D:/T/Show");
        let d = torrent_entries("abc", &f, &|i| From::Disk(dir.join(&f[i].path)));
        assert_eq!(d[1].from, From::Disk(dir.join("Show/Show.S01E02.mkv")));
        assert_eq!(d[1].key, "t:abc:0");
        assert_eq!(sub_name(Path::new("Movie.en.srt")), "Movie.en.srt");
        assert_eq!(sub_name(Path::new("Movie.srt")), "Movie.srt");
        assert_eq!(sub_name(Path::new("3_French.srt")), "3_French.fr.srt");
    }

    /// Where it starts: the file picked; else where it was left; else a series' first episode
    /// among those chosen, or a film's biggest file.
    #[test]
    fn where_a_torrent_starts() {
        let f = files(&[
            ("S/Show.S01E01.mkv", 900),
            ("S/Show.S01E02.mkv", 950),
            ("S/Show.S01E03.mkv", 900),
        ]);
        let e = torrent_entries("h", &f, &|i| From::Torrent(i));
        let mut m = memory::Memory::default();
        assert_eq!(pick_start(&e, &f, None, None, &m), 0);
        assert_eq!(pick_start(&e, &f, None, Some(2), &m), 2);
        // Episode 1 unticked: the first chosen.
        assert_eq!(pick_start(&e, &f, Some(&[1, 2]), None, &m), 1);
        m.left("t:h:2", 300.0, 900.0, 5);
        m.left("t:h:0", 300.0, 900.0, 3);
        assert_eq!(pick_start(&e, &f, None, None, &m), 2, "where it was left");
        assert_eq!(pick_start(&e, &f, None, Some(1), &m), 1, "picked wins");
        // No episodes: the biggest (the film, not its two-minute extra the order put first).
        let g = files(&[("A Clip.mp4", 50), ("The Film.mkv", 4000)]);
        let e = torrent_entries("g", &g, &|i| From::Torrent(i));
        assert_eq!(
            e[pick_start(&e, &g, None, None, &memory::Memory::default())].name,
            "The Film.mkv"
        );
        // An album: from its first track, the biggest or not.
        let a = files(&[("02 B.flac", 30), ("01 A.flac", 20)]);
        let e = torrent_entries("a", &a, &|i| From::Torrent(i));
        assert_eq!(e[0].name, "01 A.flac");
        assert!(!e[0].video);
        assert_eq!(
            pick_start(&e, &a, None, None, &memory::Memory::default()),
            0
        );
        // A disk entry's index comes from its key.
        let d = torrent_entries("h", &f, &|i| From::Disk(PathBuf::from(format!("/x/{i}"))));
        assert_eq!(
            pick_start(&d, &f, None, Some(1), &memory::Memory::default()),
            1
        );
    }

    #[test]
    fn the_subtitle_shown_is_in_the_interfaces_language_else_english() {
        let s = |lang: &str| SubTrack {
            target: String::new(),
            title: String::new(),
            lang: lang.into(),
        };
        let subs = [s("fr"), s(""), s("en"), s("de")];
        let none = memory::Tracks::default();
        assert_eq!(preferred_sub(&subs, &none, "de"), Some(3));
        assert_eq!(
            preferred_sub(&subs, &none, "pt-br"),
            Some(2),
            "English then"
        );
        assert_eq!(preferred_sub(&subs, &none, "en"), Some(2));
        assert_eq!(preferred_sub(&[s("fr")], &none, "ja"), None);
        assert_eq!(preferred_sub(&[], &none, "en"), None);
        // Chosen for this show before: first, whichever code its file used.
        let chose = |subs: &str| memory::Tracks {
            subs: subs.to_owned(),
            ..memory::Tracks::default()
        };
        assert_eq!(preferred_sub(&subs, &chose("eng"), "de"), Some(2));
        assert_eq!(preferred_sub(&subs, &chose(memory::NO_SUBS), "de"), None);
    }

    /// The playlist given to the player: addresses on the server for a torrent, paths for files,
    /// titles for videos, each entry's subtitles and remembered place.
    #[test]
    fn the_playlist_names_each_file_where_it_is() {
        let e = vec![
            file_entry(Path::new("/v/Movie.mkv")),
            file_entry(Path::new("/m/Song.flac")),
        ];
        let mut m = memory::Memory::default();
        m.left(&e[0].key, 120.0, 3600.0, 1);
        let plan = Plan {
            item: 1,
            label: String::from("x"),
            entries: e,
            start: 0,
            torrent: None,
            remote: None,
            watch: None,
        };
        let (p, subs) = playlist(&plan, None, &m);
        assert_eq!(subs, [Vec::new(), Vec::new()]);
        assert_eq!(p[0].target, Path::new("/v/Movie.mkv").display().to_string());
        assert_eq!(p[0].title.as_deref(), Some("Movie.mkv"));
        assert_eq!(p[0].start, Some(120.0));
        assert_eq!(p[1].title, None, "a song's own tags name it");
        // A finished torrent's subtitles: each file's own, its language from its name.
        let f = files(&[("M/Movie.mkv", 9), ("M/Subs/2_English.srt", 1)]);
        let dir = Path::new("/t");
        let plan = Plan {
            entries: torrent_entries("h", &f, &|i| From::Disk(dir.join(&f[i].path))),
            ..plan
        };
        let (_, subs) = playlist(&plan, None, &m);
        assert_eq!(
            subs,
            [vec![SubTrack {
                target: dir.join("M/Subs/2_English.srt").display().to_string(),
                title: "2_English".into(),
                lang: "en".into(),
            }]]
        );
    }
}
