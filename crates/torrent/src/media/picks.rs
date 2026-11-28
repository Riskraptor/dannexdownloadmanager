//! What each file is, said for a list of a torrent's files (`label`), and the quick choices of
//! them (`pick`): the videos, with their subtitles, one season, without the extras, inverted.

use super::*;

/// What a file is, said plainly for a list of a torrent's files (Add torrent, the Files tab).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    /// A video of a series, its episode named.
    Episode(Episode),
    Video,
    Sample,
    /// A trailer, a featurette, a creditless opening, screens...
    Extra,
    /// A subtitle, its language when the name gives it.
    Subtitle(Option<&'static str>),
    Audio,
    Image,
    Text,
    Archive,
    Other,
}

/// What `path` is, for a list of a torrent's files.
pub fn label(path: &Path) -> Label {
    if is_sample(path) && !matches!(kind(path), Kind::Subtitle | Kind::Text) {
        return Label::Sample;
    }
    match kind(path) {
        Kind::Subtitle => Label::Subtitle(subtitle_language(path)),
        _ if is_extra(path) && !matches!(kind(path), Kind::Text | Kind::Archive) => Label::Extra,
        Kind::Video => episode(path).map_or(Label::Video, Label::Episode),
        Kind::Audio => Label::Audio,
        Kind::Image => Label::Image,
        Kind::Text => Label::Text,
        Kind::Archive => Label::Archive,
        Kind::Other => Label::Other,
    }
}

/// A quick choice of a torrent's files (Add torrent's and the Files tab's "Select" menu).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    All,
    None,
    /// The videos (the sounds of a torrent without videos), not the samples nor the extras.
    Videos,
    /// The videos and the subtitles that go with them.
    VideosAndSubtitles,
    /// What is chosen, without the samples and extras.
    NoExtras,
    /// One season's episodes and their subtitles.
    Season(u32),
    /// Everything not chosen, and nothing that was.
    Invert,
}

/// What a torrent holds, for its quick choices: which make sense.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    /// Videos (not samples or extras).
    pub videos: usize,
    pub audio: usize,
    pub subtitles: usize,
    /// Samples and extras.
    pub extras: usize,
    /// The seasons its episodes are in, in order (the specials, 0, last).
    pub seasons: Vec<u32>,
}

/// The main videos (or sounds, without videos): what "Videos only" chooses.
fn main_media(files: &[FileEntry]) -> Vec<usize> {
    let of = |k: Kind| -> Vec<usize> {
        (0..files.len())
            .filter(|&i| {
                !files[i].padding && kind(&files[i].path) == k && !is_extra(&files[i].path)
            })
            .collect()
    };
    let videos = of(Kind::Video);
    if videos.is_empty() {
        of(Kind::Audio)
    } else {
        videos
    }
}

/// What `files` hold, for their quick choices.
pub fn contents(files: &[FileEntry]) -> Contents {
    let mut c = Contents::default();
    let mut seasons = std::collections::BTreeSet::new();
    for f in files.iter().filter(|f| !f.padding) {
        let extra = is_extra(&f.path);
        match kind(&f.path) {
            Kind::Video if !extra => {
                c.videos += 1;
                if let Some(s) = season(&f.path) {
                    seasons.insert(s);
                }
            }
            Kind::Audio if !extra => c.audio += 1,
            Kind::Subtitle => c.subtitles += 1,
            _ => {}
        }
        if extra && playable(&f.path) {
            c.extras += 1;
        }
    }
    c.seasons = seasons.into_iter().collect();
    c.seasons
        .sort_by_key(|s| if *s == 0 { u32::MAX } else { *s });
    c
}

/// `files` chosen as `pick` says, from `chosen` now (one per file; padding never chosen).
pub fn pick(files: &[FileEntry], chosen: &[bool], pick: Pick) -> Vec<bool> {
    let n = files.len();
    let real = |i: usize| !files[i].padding;
    let mut out = vec![false; n];
    let with_subtitles = |out: &mut Vec<bool>, videos: &[usize]| {
        for &v in videos {
            out[v] = true;
            if kind(&files[v].path) == Kind::Video {
                for s in subtitles_for(v, files) {
                    out[s] = true;
                }
            }
        }
    };
    match pick {
        Pick::All => (0..n).for_each(|i| out[i] = real(i)),
        Pick::None => {}
        Pick::Videos => main_media(files).into_iter().for_each(|i| out[i] = true),
        Pick::VideosAndSubtitles => with_subtitles(&mut out, &main_media(files)),
        Pick::NoExtras => {
            for i in (0..n).filter(|i| real(*i)) {
                out[i] = chosen.get(i).copied().unwrap_or(false) && !is_extra(&files[i].path);
            }
        }
        Pick::Season(s) => {
            let videos: Vec<usize> = main_media(files)
                .into_iter()
                .filter(|&i| season(&files[i].path) == Some(s))
                .collect();
            with_subtitles(&mut out, &videos);
        }
        Pick::Invert => {
            for i in (0..n).filter(|i| real(*i)) {
                out[i] = !chosen.get(i).copied().unwrap_or(false);
            }
        }
    }
    out
}
