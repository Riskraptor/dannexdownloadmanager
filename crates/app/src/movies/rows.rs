//! Which films a page of Movies shows, and in which order.

use std::sync::Arc;

use mdm_films::{Film, Free, Genre, Kind, Shelf, free, free_film};

use mdm_torrent::FileEntry;

use super::later::{Entry, Later, What};
use crate::app::player::watch::{self, Watched};
use crate::films::{self, About, Answer, Ask, Card, shelf};

/// A page of Movies.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Page {
    /// A row of each.
    #[default]
    Home,
    /// One row whole.
    Row(Row),
    /// A film or a series.
    Film(One),
}

/// A row of films.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Row {
    /// What was watched without saving it, and not to its end.
    Going,
    Later,
    /// TMDB's lists.
    Shelf(Shelf),
    /// The films anyone may share, all or of one kind.
    Free(Option<Genre>),
}

/// A film as a row holds it.
#[derive(Clone, Debug)]
pub enum One {
    Free(&'static Free),
    Found(Arc<Vec<Film>>, usize),
    Saved(Entry),
    Going(Arc<Going>),
}

/// One to go on with.
#[derive(Debug)]
pub struct Going {
    pub of: Watched,
    title: String,
    year: Option<u16>,
}

/// What its names say it is called, and its year.
fn titled(w: &Watched) -> (String, Option<u16>) {
    let file = w.how.on.clone().filter(|n| !n.is_empty());
    let file = FileEntry {
        path: file.unwrap_or_else(|| format!("{}.mkv", w.title)).into(),
        size: 1,
        padding: false,
    };
    let about = About::of(&w.title, &[file]);
    (about.title, about.year)
}

/// Those to go on with, the last watched first.
fn going() -> Vec<One> {
    let mut all = watch::all();
    all.retain(|w| w.left > 0 && !w.kept && !w.how.seen);
    all.sort_by_key(|w| std::cmp::Reverse(w.left));
    all.into_iter()
        .map(|of| {
            let (title, year) = match of.film.and_then(free_film) {
                Some(f) => (f.title.to_owned(), Some(f.year)),
                None => titled(&of),
            };
            One::Going(Arc::new(Going { of, title, year }))
        })
        .collect()
}

impl PartialEq for One {
    fn eq(&self, other: &One) -> bool {
        match (self, other) {
            (One::Saved(a), One::Saved(b)) => a.what == b.what,
            (One::Going(a), One::Going(b)) => a.of.hash == b.of.hash,
            _ => self.film().is_some() && self.film() == other.film(),
        }
    }
}

impl One {
    /// Its number at TMDB; None: a torrent.
    pub fn film(&self) -> Option<(Kind, u64)> {
        match self {
            One::Free(f) => Some((Kind::Film, f.id)),
            One::Found(all, i) => all.get(*i).map(|f| (f.kind, f.id)),
            One::Saved(e) => match e.what {
                What::Film { id, kind } => Some((kind, id)),
                What::Torrent { .. } => None,
            },
            One::Going(g) => g.of.film.map(|id| (Kind::Film, id)),
        }
    }

    pub fn free(&self) -> Option<&'static Free> {
        match (self, self.film()) {
            (One::Free(f), _) => Some(f),
            (_, Some((Kind::Film, id))) => free_film(id),
            _ => None,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            One::Free(f) => f.title,
            One::Found(all, i) => all.get(*i).map_or("", |f| f.title.as_str()),
            One::Saved(e) => &e.title,
            One::Going(g) => &g.title,
        }
    }

    pub fn year(&self) -> Option<u16> {
        match self {
            One::Free(f) => Some(f.year),
            One::Found(all, i) => all.get(*i).and_then(|f| f.year),
            One::Saved(e) => e.year,
            One::Going(g) => g.year,
        }
    }

    /// As Watch later keeps it.
    pub fn saved(&self, now: i64) -> Option<Entry> {
        if let One::Saved(e) = self {
            return Some(e.clone());
        }
        let (kind, id) = self.film()?;
        Some(Entry {
            what: What::Film { id, kind },
            title: self.title().to_owned(),
            year: self.year(),
            added: now,
            private: None,
        })
    }

    /// What its names say, for one known only by them: a torrent to go on with, or one of Watch
    /// later. None for a film with a number, a private torrent, or while its names are read.
    fn card(&self, ctx: &egui::Context) -> Option<Arc<Card>> {
        match self {
            One::Going(g) if g.of.film.is_none() => films::of_torrent(ctx, &g.of.hash),
            One::Saved(e) => {
                let What::Torrent { link, .. } = &e.what else {
                    return None;
                };
                if e.private.unwrap_or(!films::open_link(link)) {
                    return None;
                }
                let name = match e.year {
                    Some(y) => format!("{} ({y})", e.title),
                    None => e.title.clone(),
                };
                Some(films::of_name(&name))
            }
            _ => None,
        }
    }

    /// The film a torrent is, looked up by its names; `Waiting` while it is.
    pub fn looked_up(&self, ctx: &egui::Context) -> Answer<Film> {
        match self.card(ctx) {
            None => Answer::Unasked,
            Some(c) if c.coming(Ask::Always) => Answer::Waiting,
            Some(c) => c
                .film(Ask::Always)
                .map_or(Answer::Unasked, |f| Answer::Ready(Arc::new(f))),
        }
    }
}

/// What a row has now.
pub enum Has {
    Films(Vec<One>),
    /// On its way.
    Coming,
    /// It didn't come (it is asked again by itself).
    Failed,
}

/// The kinds of free films that have a row on the first page, the fullest first; a kind with
/// only a few is in the drop-down alone.
const KINDS: [Genre; 9] = [
    Genre::Comedy,
    Genre::Horror,
    Genre::ScienceFiction,
    Genre::Western,
    Genre::Crime,
    Genre::Animation,
    Genre::Adventure,
    Genre::Romance,
    Genre::Documentary,
];

/// A row needs this many to be one.
const ENOUGH: usize = 4;

/// The first page's rows; `asks`: TMDB may be asked.
pub fn home(later: &Later, asks: bool) -> Vec<Row> {
    let mut out = Vec::new();
    if watch::all()
        .iter()
        .any(|w| w.left > 0 && !w.kept && !w.how.seen)
    {
        out.push(Row::Going);
    }
    if later.len() > 0 {
        out.push(Row::Later);
    }
    out.push(Row::Free(None));
    if asks {
        out.extend([Shelf::Trending, Shelf::BestFilms, Shelf::BestSeries].map(Row::Shelf));
    }
    out.extend(
        KINDS
            .into_iter()
            .filter(|g| of(Some(*g)).take(ENOUGH).count() == ENOUGH)
            .map(|g| Row::Free(Some(g))),
    );
    out
}

/// The free films of a kind.
fn of(g: Option<Genre>) -> impl Iterator<Item = &'static Free> {
    free()
        .iter()
        .filter(move |f| g.is_none_or(|g| f.genres.contains(&g)))
}

/// The kinds some free film is of.
pub fn kinds() -> Vec<Genre> {
    Genre::ALL
        .into_iter()
        .filter(|g| of(Some(*g)).next().is_some())
        .collect()
}

impl Row {
    /// Its films, `most` at most.
    pub fn films(self, later: &Later, most: usize) -> Has {
        Has::Films(match self {
            Row::Going => going().into_iter().take(most).collect(),
            Row::Later => later
                .list()
                .into_iter()
                .take(most)
                .map(One::Saved)
                .collect(),
            Row::Free(g) => of(g).take(most).map(One::Free).collect(),
            Row::Shelf(s) => return found(shelf(s), most),
        })
    }
}

/// An answer of TMDB's as a row.
pub fn found(a: Answer<Vec<Film>>, most: usize) -> Has {
    match a {
        Answer::Ready(all) => {
            let n = all.len().min(most);
            Has::Films((0..n).map(|i| One::Found(all.clone(), i)).collect())
        }
        Answer::Waiting => Has::Coming,
        Answer::Failed => Has::Failed,
        Answer::Unasked => Has::Films(Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_is_the_same_one_wherever_it_is_listed() {
        let sintel = free_film(45745).unwrap();
        let here = One::Free(sintel);
        let there = One::Found(
            Arc::new(vec![Film {
                id: 45745,
                title: "Sintel".into(),
                ..Film::default()
            }]),
            0,
        );
        let saved = One::Saved(there.saved(7).unwrap());
        assert!(here == there && there == saved);
        assert_eq!(saved.free().map(|f| f.archive), Some("Sintel"));
        // A series of the same number is another thing.
        let series = One::Found(
            Arc::new(vec![Film {
                id: 45745,
                kind: Kind::Series,
                ..Film::default()
            }]),
            0,
        );
        assert!(series != here && series.free().is_none());
    }

    #[test]
    fn one_to_go_on_with_is_called_as_people_call_it() {
        let w = |title: &str, on: Option<&str>| Watched {
            hash: "ab".into(),
            folder: "x".into(),
            usual: "y".into(),
            kept: false,
            title: title.into(),
            film: None,
            left: 1,
            size: 0,
            how: watch::Left {
                seen: false,
                on: on.map(str::to_owned),
                percent: 10,
            },
        };
        assert_eq!(
            titled(&w("Sintel.2010.1080p.BluRay.x264", Some("sintel.mkv"))),
            ("Sintel".to_owned(), Some(2010))
        );
        assert_eq!(
            titled(&w("Night.Garden.S01.720p", Some("Night.Garden.S01E02.mkv"))).0,
            "Night Garden"
        );
        // Which file it was isn't known (DDM was closed meanwhile).
        assert_eq!(titled(&w("Sintel.2010.1080p", Some(""))).0, "Sintel");
    }

    #[test]
    fn the_first_page_never_has_an_empty_row() {
        let mut later = Later::default();
        assert_eq!(home(&later, false).first(), Some(&Row::Free(None)));
        later.add(One::Free(&free()[0]).saved(1).unwrap());
        assert_eq!(home(&later, true)[0], Row::Later);
        for r in home(&later, false) {
            match r.films(&later, 10) {
                Has::Films(f) => assert!(!f.is_empty(), "{r:?}"),
                _ => panic!("{r:?} waits for someone"),
            }
        }
    }
}
