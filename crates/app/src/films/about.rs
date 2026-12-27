//! What a torrent is, read from its name and its files' names alone: a film, a series, music or
//! something else; its title and year; its seasons; the languages of its subtitles; its main
//! file. Nothing is asked of anyone.

use std::path::Path;

use mdm_torrent::FileEntry;
use mdm_torrent::media::{self, Kind};

use super::names;
use crate::library::naming;
use crate::search::release::{self, Release};

/// What a torrent holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum What {
    Film,
    Series,
    /// A video that names neither a film nor an episode.
    Video,
    Music,
    #[default]
    Other,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub what: What,
    /// The title people say; the torrent's own name when there's none to read.
    pub title: String,
    pub year: Option<u16>,
    /// The seasons its episodes are in, and how many episodes.
    pub seasons: Vec<u32>,
    pub episodes: usize,
    /// The quality, the source, the sound, as its name says them.
    pub release: Release,
    /// Its subtitle files' languages, each once ("en", "fr").
    pub subtitles: Vec<&'static str>,
    /// The file to play first: the largest video (a series: its first episode), else the
    /// first song.
    pub main: Option<usize>,
}

/// The part of a torrent's videos its largest one is, for the rest to be what comes with it.
const MAIN: f64 = 0.6;

impl About {
    /// `name` is the torrent's, `files` all it holds.
    pub fn of(name: &str, files: &[FileEntry]) -> About {
        let real = |f: &&FileEntry| !f.padding && !media::is_extra(&f.path);
        let videos: Vec<usize> = (0..files.len())
            .filter(|i| real(&&files[*i]) && media::kind(&files[*i].path) == Kind::Video)
            .collect();
        let contents = media::contents(files);
        let episodes = videos
            .iter()
            .filter(|i| media::episode(&files[**i].path).is_some())
            .count();
        let mut release = release::of(name);
        // A torrent named plainly may have its tags on its file.
        let largest = videos.iter().copied().max_by_key(|i| files[*i].size);
        if let Some(i) = largest
            && let Some(stem) = files[i].path.file_stem()
        {
            let of_file = release::of(&stem.to_string_lossy());
            release.quality = release.quality.or(of_file.quality);
            release.source = release.source.or(of_file.source);
            release.codec = release.codec.or(of_file.codec);
            release.hdr |= of_file.hdr;
            if release.audio.is_empty() {
                release.audio = of_file.audio;
            }
        }
        let mut subtitles: Vec<&'static str> = Vec::new();
        for f in files.iter().filter(|f| !f.padding) {
            if media::kind(&f.path) == Kind::Subtitle
                && let Some(l) = media::subtitle_language(&f.path)
                && !subtitles.contains(&l)
            {
                subtitles.push(l);
            }
        }
        // The name as a file's path: a title's dots aren't an extension.
        let named = format!("{}.x", names::without_ending(name));
        let named = Path::new(&named);
        let (mut title, mut year) = naming::movie_title(named);
        let size = |i: usize| files[i].size as f64;
        let all: f64 = videos.iter().map(|i| size(*i)).sum();
        let one = videos.len() <= 3 || largest.is_some_and(|i| size(i) >= all * MAIN);
        let film_like = |n: &Path| {
            naming::film_like(n)
                || n.file_stem()
                    .is_some_and(|s| names::tagged(&s.to_string_lossy()))
        };
        let what = if videos.is_empty() {
            if contents.audio > 0 {
                What::Music
            } else {
                What::Other
            }
        } else if episodes * 2 >= videos.len() && episodes > 0 || naming::series_like(name) {
            What::Series
        } else if one && (film_like(named) || largest.is_some_and(|i| film_like(&files[i].path))) {
            What::Film
        } else {
            What::Video
        };
        match what {
            What::Series => {
                // A whole season's name reads as its folder's does.
                let season = || {
                    let folder = name.replace(['/', '\\'], " ");
                    naming::series_like(name)
                        .then(|| naming::show_name(&Path::new(&folder).join("x")))
                        .flatten()
                };
                let show = naming::show_name(named).or_else(season).or_else(|| {
                    videos
                        .first()
                        .and_then(|i| naming::show_name(&files[*i].path))
                });
                if let Some(show) = show {
                    title = show;
                }
                // "Show.2019.S01": the year is the show's, after its name.
                let (short, of_show) = naming::movie_title(Path::new(&format!("{title}.x")));
                if of_show.is_some() {
                    (title, year) = (short, of_show);
                } else {
                    year = None;
                }
            }
            What::Film if year.is_none() => {
                // The folder says less than the file in it.
                if let Some(i) = largest {
                    let (t, y) = naming::movie_title(&files[i].path);
                    if y.is_some() {
                        (title, year) = (t, y);
                    }
                }
            }
            What::Film => {
                if let Some(r) = names::readings(name).into_iter().next()
                    && r.year.is_some()
                {
                    (title, year) = (r.title, r.year.map(u32::from));
                }
            }
            What::Music | What::Other => {
                title = name.to_owned();
                year = None;
            }
            _ => {}
        }
        if title.is_empty() {
            title = name.to_owned();
        }
        let main = match what {
            What::Series => media::play_order(files)
                .into_iter()
                .find(|i| videos.contains(i))
                .or(largest),
            What::Music => media::play_order(files).into_iter().next(),
            _ => largest,
        };
        About {
            what,
            title,
            year: year.and_then(|y| u16::try_from(y).ok()),
            seasons: if what == What::Series {
                contents.seasons
            } else {
                Vec::new()
            },
            episodes: if what == What::Series { episodes } else { 0 },
            release,
            subtitles,
            main,
        }
    }

    /// A video known by its name alone: its files aren't known, or not yet.
    pub fn named(name: &str) -> (About, Vec<FileEntry>) {
        let files = vec![FileEntry {
            path: format!("{}.mkv", name.replace(['/', '\\'], " ")).into(),
            size: 1 << 30,
            padding: false,
        }];
        (About::of(name, &files), files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &[(&str, u64)]) -> Vec<FileEntry> {
        list.iter()
            .map(|(p, size)| FileEntry {
                path: p.into(),
                size: *size,
                padding: false,
            })
            .collect()
    }

    #[test]
    fn a_film_with_its_subtitles_and_a_sample() {
        let f = files(&[
            ("Sintel.2010.1080p.BluRay.x264.mkv", 2_000),
            ("Sample/sintel.sample.mkv", 9_000),
            ("Subs/English.srt", 1),
            ("Subs/French.srt", 1),
        ]);
        let a = About::of("Sintel.2010.1080p.BluRay.x264", &f);
        assert_eq!(a.what, What::Film);
        assert_eq!((a.title.as_str(), a.year), ("Sintel", Some(2010)));
        assert_eq!(a.main, Some(0));
        assert_eq!(a.release.quality, Some("1080p"));
        assert_eq!(a.subtitles, ["en", "fr"]);
    }

    #[test]
    fn a_plain_folder_takes_its_files_name() {
        let f = files(&[("Big.Buck.Bunny.2008.720p.mkv", 2_000)]);
        let a = About::of("bunny", &f);
        assert_eq!(a.what, What::Film);
        assert_eq!((a.title.as_str(), a.year), ("Big Buck Bunny", Some(2008)));
        assert_eq!(a.release.quality, Some("720p"));
    }

    #[test]
    fn a_series_with_its_seasons() {
        let f = files(&[
            ("Season 2/Show.Name.S02E01.mkv", 5),
            ("Season 1/Show.Name.S01E02.mkv", 9),
            ("Season 1/Show.Name.S01E01.mkv", 5),
        ]);
        let a = About::of("Show.Name.S01-S02.1080p.WEB", &f);
        assert_eq!(a.what, What::Series);
        assert_eq!((a.title.as_str(), a.year), ("Show Name", None));
        assert_eq!((a.seasons.as_slice(), a.episodes), (&[1, 2][..], 3));
        assert_eq!(a.main, Some(2));
    }

    #[test]
    fn a_film_with_all_that_came_on_its_disc() {
        let mut list = vec![("Night.Garden.2012.1080p.mkv".to_owned(), 9_000)];
        list.extend((1..9).map(|n| (format!("Disc/Interview {n}.mkv"), 300)));
        let list: Vec<(&str, u64)> = list.iter().map(|(p, s)| (p.as_str(), *s)).collect();
        let a = About::of("Night.Garden.2012.1080p", &files(&list));
        assert_eq!((a.what, a.main), (What::Film, Some(0)));
        // Several films of one size are none of them.
        let a = About::of(
            "Best films 1080p",
            &files(&[("a.mkv", 9), ("b.mkv", 9), ("c.mkv", 9), ("d.mkv", 9)]),
        );
        assert_eq!(a.what, What::Video);
    }

    #[test]
    fn a_name_alone_says_what_it_is() {
        let of = |n: &str| {
            let (a, _) = About::named(n);
            (a.what, a.title, a.year)
        };
        assert_eq!(
            of("Sintel.2010.1080p"),
            (What::Film, "Sintel".into(), Some(2010))
        );
        assert_eq!(
            of("Show.Name.S01.1080p.WEB"),
            (What::Series, "Show Name".into(), None)
        );
        assert_eq!(
            of("Show.Name.S01E02"),
            (What::Series, "Show Name".into(), None)
        );
        assert_eq!(of("Blade.Runner.2049.2017.1080p").1, "Blade Runner 2049");
        assert_eq!(of("Sintel"), (What::Video, "Sintel".into(), None));
    }

    #[test]
    fn music_and_programs_are_not_films() {
        let a = About::of(
            "Artist - Album (2019) [FLAC]",
            &files(&[("01 - Song.flac", 5)]),
        );
        assert_eq!(a.what, What::Music);
        assert_eq!(a.title, "Artist - Album (2019) [FLAC]");
        let a = About::of(
            "debian-13.0.0-amd64-netinst.iso",
            &files(&[("debian.iso", 5)]),
        );
        assert_eq!(a.what, What::Other);
        assert!(a.main.is_none());
    }
}
