//! Which film a torrent is: every title its names may mean ([`clues`]) is asked of The Movie
//! Database, the likeliest first, until one is surely a film's ([`film`]). A wrong picture is
//! worse than none: nothing is guessed from a list's first answer.

use std::path::Path;

use mdm_films::{Details, Film, Kind, Wanted, best, known_as, may_be, released};
use mdm_torrent::FileEntry;

use super::names::{self, Reading};
use super::{About, Answer, What, service};
use crate::library::naming;

/// A video this large may be a film though its name has nothing of a release's.
const LARGE: u64 = 100 << 20;
/// ... if its title is one this many people know: "Home" is most often somebody's own.
const KNOWN: u32 = 50;
/// The most questions one torrent is worth.
const MOST: usize = 8;
/// How many films of an answer are looked at for their other titles.
const OTHERS: usize = 3;

/// One thing to ask.
#[derive(Clone, Debug, PartialEq)]
pub struct Clue {
    pub wanted: Wanted,
    /// The name is a title and nothing more: only a well-known film of just that title.
    plain: bool,
}

/// What came of it.
pub enum Found {
    /// There was nothing to ask, or nobody to ask it of.
    Nothing,
    Waiting,
    Failed,
    Unknown,
    Here(Box<Film>),
}

/// What to ask about torrent `name` of `files`, read as `about`: none for what is no film or
/// series, and for what its names say is adult.
pub fn clues(name: &str, files: &[FileEntry], about: &About) -> Vec<Clue> {
    let paths = files.iter().take(50).filter_map(|f| f.path.to_str());
    if mdm_search::kind::adult_names(std::iter::once(name).chain(paths)) {
        return Vec::new();
    }
    let main = about.main.and_then(|i| files.get(i));
    let mut out = Vec::new();
    match about.what {
        What::Film => {
            let mut all = of_names(name, main);
            // A year makes sure of it: the readings with one go first.
            all.sort_by_key(|r| r.year.is_none());
            // A film made for television is a series' one there.
            let tv = all.iter().find(|r| r.year.is_some()).cloned();
            all.into_iter()
                .for_each(|r| add(&mut out, r, Kind::Film, None, false));
            out.truncate(MOST - 1);
            if let Some(r) = tv {
                add(&mut out, r, Kind::Series, None, false);
            }
        }
        What::Series => {
            let mut shows = vec![about.title.clone()];
            shows.extend(naming::show_name(&as_folder(name)));
            shows.extend(main.and_then(|f| naming::show_name(&f.path)));
            for show in shows {
                if let Some((title, country)) = names::country(&show) {
                    let year = about.year;
                    add(
                        &mut out,
                        Reading { title, year },
                        Kind::Series,
                        Some(country),
                        false,
                    );
                }
                for mut r in names::readings(&show) {
                    r.year = r.year.or(about.year);
                    add(&mut out, r, Kind::Series, None, false);
                }
            }
        }
        What::Video => {
            if main.is_none_or(|f| f.size < LARGE) {
                return out;
            }
            let videos = files
                .iter()
                .filter(|f| {
                    !f.padding
                        && mdm_torrent::media::kind(&f.path) == mdm_torrent::media::Kind::Video
                })
                .count();
            if videos <= 3 && !names::recorded(name) {
                for r in names::readings(name) {
                    add(&mut out, r, Kind::Film, None, true);
                }
            }
        }
        What::Music | What::Other => {}
    }
    out.truncate(MOST);
    out
}

/// A torrent's name as a folder with a file in it: its show is read from it as a folder's.
fn as_folder(name: &str) -> std::path::PathBuf {
    Path::new(&name.replace(['/', '\\'], " ")).join("x")
}

/// Every reading of the torrent's name, of its main file's, and of the folder that one is in.
fn of_names(name: &str, main: Option<&FileEntry>) -> Vec<Reading> {
    let mut all = names::readings(name);
    if let Some(f) = main {
        let stem = f.path.file_stem().map(|s| s.to_string_lossy());
        let folder = f.path.parent().and_then(Path::file_name);
        let folder = folder.map(|s| s.to_string_lossy());
        // A file or a folder named for what it holds, not "movie.mkv" or "Disc 1".
        for n in [stem, folder].into_iter().flatten() {
            if naming::film_like(Path::new(&format!("{n}.x"))) || names::tagged(&n) {
                all.extend(names::readings(&n));
            }
        }
    }
    all
}

fn add(out: &mut Vec<Clue>, r: Reading, kind: Kind, country: Option<&'static str>, plain: bool) {
    let same = |c: &Clue| {
        let w = &c.wanted;
        w.year == r.year
            && w.kind == Some(kind)
            && w.country == country
            && mdm_films::key(&w.title) == mdm_films::key(&r.title)
    };
    if !out.iter().any(same) {
        let wanted = Wanted {
            title: r.title,
            year: r.year,
            kind: Some(kind),
            country,
        };
        out.push(Clue { wanted, plain });
    }
}

/// What The Movie Database is asked through, so that the choice can be tried without it.
pub trait Asked {
    fn found(&self, w: &Wanted, year: Option<u16>) -> Answer<Vec<Film>>;
    fn details(&self, f: &Film) -> Answer<Details>;
}

/// The real one: what isn't known yet is asked now, and comes later.
pub struct Tmdb;

impl Asked for Tmdb {
    fn found(&self, w: &Wanted, year: Option<u16>) -> Answer<Vec<Film>> {
        service::found(&w.title, w.kind, year, true)
    }

    fn details(&self, f: &Film) -> Answer<Details> {
        service::details(f.kind, f.id, true)
    }
}

/// The film `clues` lead to, from what `tmdb` has said so far.
pub fn film(clues: &[Clue], tmdb: &impl Asked) -> Found {
    if clues.is_empty() {
        return Found::Nothing;
    }
    let mut lists = Vec::new();
    for c in clues {
        let w = &c.wanted;
        let sure = |f: &&Film| {
            let want = mdm_films::key(&w.title);
            let just = [&f.title, &f.original].map(|t| mdm_films::key(t) == want);
            !c.plain || f.marks >= KNOWN && just.contains(&true)
        };
        // Some give a film another year than its release does: asked again without it.
        let years = [w.year, None];
        for year in &years[usize::from(w.year.is_none())..] {
            let list = match tmdb.found(w, *year) {
                Answer::Unasked => return Found::Nothing,
                Answer::Waiting => return Found::Waiting,
                Answer::Failed => return Found::Failed,
                Answer::Ready(list) => list,
            };
            let mut film = best(&list, w);
            if year.is_some() {
                film = film.or_else(|| released(&list, w));
            }
            if let Some(f) = film.filter(sure) {
                return Found::Here(Box::new(f.clone()));
            }
            if !c.plain {
                lists.push((w, list));
            }
        }
    }
    // None has the title: one found by it may still have it elsewhere.
    for (w, list) in lists {
        for f in list.iter().filter(|f| may_be(f, w)).take(OTHERS) {
            match tmdb.details(f) {
                Answer::Waiting => return Found::Waiting,
                Answer::Ready(d) if known_as(&d.also, w) => {
                    return Found::Here(Box::new(f.clone()));
                }
                _ => {}
            }
        }
    }
    Found::Unknown
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::Arc;

    use super::*;

    /// A few films, found as TMDB finds them: by all words of any title, in the year asked.
    #[derive(Default)]
    struct Lab {
        films: Vec<(Film, Vec<String>)>,
        asked: RefCell<Vec<String>>,
    }

    impl Lab {
        fn with(mut self, kind: Kind, id: u64, title: &str, year: u16, also: &[&str]) -> Lab {
            let film = Film {
                id,
                kind,
                title: title.into(),
                original: title.into(),
                year: Some(year),
                marks: 500,
                ..Film::default()
            };
            let also = also.iter().map(|t| (*t).to_owned()).collect();
            self.films.push((film, also));
            self
        }
    }

    impl Asked for Lab {
        fn found(&self, w: &Wanted, year: Option<u16>) -> Answer<Vec<Film>> {
            self.asked.borrow_mut().push(w.title.clone());
            let want = mdm_films::key(&w.title);
            let has = |t: &str| {
                let t = mdm_films::key(t);
                want.split(' ').all(|x| t.split(' ').any(|y| y == x))
            };
            let hits = self.films.iter().filter(|(f, also)| {
                w.kind == Some(f.kind)
                    && year.is_none_or(|y| f.year == Some(y))
                    && (has(&f.title) || also.iter().any(|t| has(t)))
            });
            Answer::Ready(Arc::new(hits.map(|(f, _)| f.clone()).collect()))
        }

        fn details(&self, f: &Film) -> Answer<Details> {
            let also = self.films.iter().find(|(x, _)| x.id == f.id);
            Answer::Ready(Arc::new(Details {
                also: also.map(|(_, a)| a.clone()).unwrap_or_default(),
                ..Details::default()
            }))
        }
    }

    fn lab() -> Lab {
        let film = Kind::Film;
        Lab::default()
            .with(film, 1, "Sintel", 2010, &[])
            .with(film, 2, "Big Buck Bunny", 2008, &["Peach"])
            .with(
                film,
                3,
                "Nosferatu",
                1922,
                &["Nosferatu, eine Symphonie des Grauens"],
            )
            .with(
                film,
                4,
                "Seven Samurai",
                1954,
                &["Shichinin no samurai", "七人の侍"],
            )
            .with(film, 5, "Blade Runner 2049", 2017, &[])
            .with(film, 6, "Blade Runner", 1982, &[])
            .with(film, 7, "Home", 2015, &[])
            .with(Kind::Series, 8, "Night Garden", 2015, &["Jardin de nuit"])
            .with(Kind::Series, 9, "Pilot Light", 2012, &[])
    }

    fn files(list: &[(&str, u64)]) -> Vec<FileEntry> {
        list.iter()
            .map(|(p, mb)| FileEntry {
                path: p.into(),
                size: mb << 20,
                padding: false,
            })
            .collect()
    }

    fn id(name: &str, list: &[(&str, u64)]) -> Option<u64> {
        let files = files(list);
        let clues = clues(name, &files, &About::of(name, &files));
        assert!(clues.len() <= MOST);
        match film(&clues, &lab()) {
            Found::Here(f) => Some(f.id),
            _ => None,
        }
    }

    #[test]
    fn films_however_their_torrents_are_named() {
        for (name, file, want) in [
            ("Sintel.2010.1080p.BluRay.x264", "sintel.mkv", 1),
            ("Sintel", "Sintel.mp4", 1),
            ("Nosferatu.mp4", "Nosferatu.mp4", 3),
            ("Big Buck Bunny", "Big Buck Bunny.mp4", 2),
            ("bbb", "Big.Buck.Bunny.2008.720p.mkv", 2),
            ("www.site.org - Big Buck Bunny (2008) [1080p]", "a.mkv", 2),
            ("Big.Buck.Bunny.Extended.Cut.2008.HDCAM", "a.mkv", 2),
            ("BigBuckBunny HDCAM", "BigBuckBunny.mkv", 0),
            ("Peach 2008 1080p", "a.mkv", 2),
            ("Nosferatu.1922.DVDRip", "a.avi", 3),
            (
                "Nosferatu.eine.Symphonie.des.Grauens.1922.1080p",
                "a.mkv",
                3,
            ),
            // The year is one off, or two and only one film has the title.
            ("Nosferatu.1923.1080p", "a.mkv", 3),
            ("Shichinin.no.Samurai.1954.1080p", "a.mkv", 4),
            ("七人の侍 (1954) 1080p", "a.mkv", 4),
            ("七人の侍 Seven Samurai 1954 1080p", "a.mkv", 4),
            ("Blade.Runner.2049.2017.2160p", "a.mkv", 5),
            ("Blade.Runner.2049.1080p", "a.mkv", 5),
            ("Blade.Runner.1982.Final.Cut.1080p", "a.mkv", 6),
        ] {
            let got = id(name, &[(file, 700)]);
            assert_eq!(got.unwrap_or(0), want, "{name}");
        }
    }

    #[test]
    fn series_by_an_episode_a_season_or_another_title() {
        for (name, file) in [
            ("Night.Garden.S01E02.720p", "Night.Garden.S01E02.720p.mkv"),
            ("Night.Garden.S01.COMPLETE.720p", "Night.Garden.S01E01.mkv"),
            ("Night Garden (2015) Season 1", "Season 1/01 - One.mkv"),
            ("www.site.org - Night.Garden.S01E02", "a.mkv"),
            ("Jardin de nuit 2015 S01E02", "a.mkv"),
        ] {
            assert_eq!(id(name, &[(file, 300)]), Some(8), "{name}");
        }
        // A film of that name isn't the series, nor the other way round.
        assert_eq!(
            id("Sintel.S01E01.720p", &[("Sintel.S01E01.mkv", 300)]),
            None
        );
        // One made for television, named as a film is.
        assert_eq!(id("Pilot.Light.2012.720p", &[("a.mkv", 900)]), Some(9));
    }

    #[test]
    fn what_is_no_film_is_never_asked_about() {
        let none = |name: &str, list: &[(&str, u64)]| {
            let files = files(list);
            clues(name, &files, &About::of(name, &files)).is_empty()
        };
        assert!(none(
            "Artist - Album (2019) [FLAC]",
            &[("01 - Song.flac", 30)]
        ));
        assert!(none("debian-13-amd64", &[("debian-13.iso", 700)]));
        assert!(none("IMG_2041", &[("IMG_2041.mov", 900)]));
        assert!(none("holiday", &[("holiday.mp4", 40)]), "a short clip");
        assert!(none("Some XXX Film 2019 1080p", &[("a.mkv", 900)]));
        // A plain name is a film's only when many know it.
        let files = files(&[("Home.mp4", 900)]);
        let clues = clues("Home", &files, &About::of("Home", &files));
        let mut lab = lab();
        assert!(matches!(film(&clues, &lab), Found::Here(_)));
        lab.films.iter_mut().for_each(|(f, _)| f.marks = 3);
        assert!(matches!(film(&clues, &lab), Found::Unknown));
    }

    #[test]
    fn a_good_name_is_one_question() {
        let files = files(&[("Sintel.2010.1080p.mkv", 900)]);
        let clues = clues(
            "Sintel.2010.1080p",
            &files,
            &About::of("Sintel.2010.1080p", &files),
        );
        let lab = lab();
        assert!(matches!(film(&clues, &lab), Found::Here(_)));
        assert_eq!(*lab.asked.borrow(), ["Sintel"]);
    }
}
