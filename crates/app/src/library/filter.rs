//! The All view's list: every file of the Library once, narrowed by what it is (`Filter`: Movies,
//! Series, Music, Videos, Podcasts), by the words searched, sorted (`SortBy`: the newest, by
//! name, the longest, the biggest), and a show's episodes and an album's songs gathered on one
//! tile when grouped. Made once per snapshot and choice ([`list`]), not at every frame.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use mdm_torrent::media::natural_cmp;

use super::layout::Tile;
use super::media::{Media, What};
use super::naming;
use super::shelves::Snapshot;

/// What the list shows: everything, or one kind of file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Filter {
    #[default]
    All,
    Movies,
    Series,
    Music,
    Videos,
    Podcasts,
}

impl Filter {
    /// The choices, in the drop-down's order.
    pub const ALL: [Filter; 6] = [
        Filter::All,
        Filter::Movies,
        Filter::Series,
        Filter::Music,
        Filter::Videos,
        Filter::Podcasts,
    ];

    /// The one choice besides All that lists `m`.
    pub fn of(m: &Media) -> Filter {
        match &m.what {
            What::Episode { .. } => Filter::Series,
            What::Movie { .. } => Filter::Movies,
            What::Clip { .. } => Filter::Videos,
            What::Track { .. } if m.is_podcast() => Filter::Podcasts,
            What::Track { .. } => Filter::Music,
        }
    }

    /// It lists `m`.
    pub fn lists(self, m: &Media) -> bool {
        self == Filter::All || self == Filter::of(m)
    }

    /// Its place in [`Filter::ALL`].
    pub fn index(self) -> usize {
        Filter::ALL.iter().position(|f| *f == self).unwrap_or(0)
    }
}

/// The list's order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SortBy {
    /// The latest finished first.
    #[default]
    Recent,
    /// By name, as people count ("2" before "10").
    Name,
    /// The longest first (those of unknown length last).
    Length,
    /// The biggest first.
    Size,
}

impl SortBy {
    pub const ALL: [SortBy; 4] = [SortBy::Recent, SortBy::Name, SortBy::Length, SortBy::Size];

    pub fn index(self) -> usize {
        SortBy::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// What the person chose above the list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Query {
    pub filter: Filter,
    pub sort: SortBy,
    /// A show's episodes on one tile, an album's songs on one (while nothing is searched).
    pub group: bool,
    /// Words the files' names must hold (any case).
    pub search: String,
}

impl Default for Query {
    fn default() -> Self {
        Query {
            filter: Filter::All,
            sort: SortBy::Recent,
            group: true,
            search: String::new(),
        }
    }
}

impl Query {
    /// Words are searched.
    pub fn searching(&self) -> bool {
        !self.search.trim().is_empty()
    }
}

/// How many files each choice of [`Filter::ALL`] lists.
pub fn counts(snap: &Snapshot) -> [usize; 6] {
    let mut n = [0; 6];
    n[0] = snap.media.len();
    for m in &snap.media {
        n[Filter::of(m).index()] += 1;
    }
    n
}

/// `m`'s names hold each of `words` (lowercase): its title, its file's name, its show or album.
fn holds(m: &Media, words: &[String]) -> bool {
    let mut hay = format!("{} {}", m.title(), m.name());
    match &m.what {
        What::Episode { title: Some(t), .. } => {
            hay.push(' ');
            hay.push_str(t);
        }
        What::Track { album, .. } => {
            hay.push(' ');
            hay.push_str(album);
        }
        _ => {}
    }
    let hay = hay.to_lowercase();
    words.iter().all(|w| hay.contains(w.as_str()))
}

/// What a tile is sorted by: when it was added (its latest file's), its name, length and size
/// (its files' together).
struct Keys<'a> {
    added: i64,
    name: &'a str,
    length: Option<f64>,
    size: u64,
}

fn keys_of<'a>(snap: &'a Snapshot, t: Tile) -> Keys<'a> {
    let s = &snap.shelves;
    let (name, files): (&str, Vec<usize>) = match t {
        Tile::Media(i) => (snap.media[i].title(), vec![i]),
        Tile::Series(k) => (
            &s.series[k].name,
            s.series[k]
                .seasons
                .iter()
                .flat_map(|x| x.episodes.iter().copied())
                .collect(),
        ),
        Tile::Album(k) => (&s.albums[k].name, s.albums[k].tracks.clone()),
    };
    let lengths: Vec<f64> = files.iter().filter_map(|&i| snap.media[i].length).collect();
    Keys {
        added: files
            .iter()
            .map(|&i| snap.media[i].added)
            .max()
            .unwrap_or(0),
        name,
        length: (!lengths.is_empty()).then(|| lengths.iter().sum()),
        size: files.iter().map(|&i| snap.media[i].size).sum(),
    }
}

/// The tiles `q` asks for: each file that its filter and words take once, its show's or album's
/// tile in its place when grouped (each group once), in `q`'s order.
pub fn list(snap: &Snapshot, q: &Query) -> Vec<Tile> {
    let words: Vec<String> = q.search.split_whitespace().map(str::to_lowercase).collect();
    let group = q.group && words.is_empty();
    let series_at: HashMap<&str, usize> = snap
        .shelves
        .series
        .iter()
        .enumerate()
        .map(|(i, s)| (s.key.as_str(), i))
        .collect();
    // A folder of songs is an album on a tile of its own when it holds several and is named
    // (not a downloads folder of single songs).
    let album_at: HashMap<&Path, usize> = snap
        .shelves
        .albums
        .iter()
        .enumerate()
        .filter(|(_, a)| a.tracks.len() > 1 && !naming::generic(&a.folder))
        .map(|(i, a)| (a.folder.as_path(), i))
        .collect();
    let mut groups = HashSet::new();
    let mut out: Vec<Tile> = Vec::new();
    for (i, m) in snap.media.iter().enumerate() {
        if !q.filter.lists(m) || !holds(m, &words) {
            continue;
        }
        if group {
            let tile = match &m.what {
                What::Episode { show, .. } => series_at
                    .get(naming::key(show).as_str())
                    .map(|&s| Tile::Series(s)),
                What::Track { folder, .. } if !m.is_podcast() => {
                    album_at.get(folder.as_path()).map(|&a| Tile::Album(a))
                }
                _ => None,
            };
            if let Some(t) = tile {
                if groups.insert(t) {
                    out.push(t);
                }
                continue;
            }
        }
        out.push(Tile::Media(i));
    }
    let keys: HashMap<Tile, Keys> = out.iter().map(|&t| (t, keys_of(snap, t))).collect();
    out.sort_by(|a, b| {
        let (x, y) = (&keys[a], &keys[b]);
        let by_name = || natural_cmp(x.name, y.name);
        match q.sort {
            SortBy::Recent => y.added.cmp(&x.added).then_with(by_name),
            SortBy::Name => by_name(),
            SortBy::Length => match (x.length, y.length) {
                (Some(p), Some(r)) => r.total_cmp(&p).then_with(by_name),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => by_name(),
            },
            SortBy::Size => y.size.cmp(&x.size).then_with(by_name),
        }
        .then_with(|| a.cmp(b))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::player::memory::{Memory, file_key};

    fn sample() -> Snapshot {
        super::super::sample::snapshot(1_000_000)
    }

    /// The files a list's tiles stand for (a group's all), each as many times as it is listed.
    fn files_of(snap: &Snapshot, tiles: &[Tile]) -> Vec<usize> {
        let s = &snap.shelves;
        tiles
            .iter()
            .flat_map(|&t| match t {
                Tile::Media(i) => vec![i],
                Tile::Series(k) => s.series[k]
                    .seasons
                    .iter()
                    .flat_map(|x| x.episodes.clone())
                    .collect(),
                Tile::Album(k) => s.albums[k].tracks.clone(),
            })
            .collect()
    }

    fn titles(snap: &Snapshot, tiles: &[Tile]) -> Vec<String> {
        tiles
            .iter()
            .map(|&t| match t {
                Tile::Media(i) => snap.media[i].title().to_owned(),
                Tile::Series(k) => snap.shelves.series[k].name.clone(),
                Tile::Album(k) => snap.shelves.albums[k].name.clone(),
            })
            .collect()
    }

    fn query(filter: Filter, sort: SortBy, group: bool) -> Query {
        Query {
            filter,
            sort,
            group,
            search: String::new(),
        }
    }

    /// All lists every file once (grouped or not); each filter lists its own kind alone, and
    /// the counts add up.
    #[test]
    fn each_choice_lists_its_files_once() {
        let snap = sample();
        let n = snap.media.len();
        for group in [false, true] {
            let all = list(&snap, &query(Filter::All, SortBy::Recent, group));
            let mut files = files_of(&snap, &all);
            files.sort_unstable();
            assert_eq!(files, (0..n).collect::<Vec<_>>(), "grouped: {group}");
            let tiles: HashSet<Tile> = all.iter().copied().collect();
            assert_eq!(tiles.len(), all.len(), "no tile twice");
        }
        let counts = counts(&snap);
        assert_eq!(counts[0], n);
        assert_eq!(counts[1..].iter().sum::<usize>(), n);
        for f in &Filter::ALL[1..] {
            let tiles = list(&snap, &query(*f, SortBy::Recent, false));
            assert_eq!(tiles.len(), counts[f.index()], "{f:?}");
            for i in files_of(&snap, &tiles) {
                assert_eq!(Filter::of(&snap.media[i]), *f, "{}", snap.media[i].name());
            }
        }
        let at = |f: Filter| counts[f.index()];
        assert_eq!(
            (
                at(Filter::Movies),
                at(Filter::Series),
                at(Filter::Music),
                at(Filter::Videos),
                at(Filter::Podcasts)
            ),
            (6, 9, 6, 2, 2)
        );
        // Grouped: a tile per show, per album (several songs, a named folder); the song saved
        // as .webm in the Video folder alone.
        let series = list(&snap, &query(Filter::Series, SortBy::Name, true));
        assert_eq!(titles(&snap, &series), ["Harbor City", "Northern Lights"]);
        let music = list(&snap, &query(Filter::Music, SortBy::Name, true));
        assert_eq!(
            titles(&snap, &music),
            [
                "Morning Coffee",
                "Night Drive",
                "Night Drive (Official Audio)"
            ]
        );
        assert!(matches!(music[2], Tile::Media(_)));
        let podcasts = list(&snap, &query(Filter::Podcasts, SortBy::Name, true));
        assert!(podcasts.iter().all(|t| matches!(t, Tile::Media(_))));
    }

    /// Words narrow the list to the files whose names hold them all (any case), never grouped.
    #[test]
    fn words_find_files() {
        let snap = sample();
        let found = |words: &str| {
            let q = Query {
                search: words.into(),
                ..Query::default()
            };
            assert!(q.searching());
            titles(&snap, &list(&snap, &q))
        };
        assert_eq!(found("AURORA"), ["Timelapse - A Night of Aurora"]);
        // The album's songs (by its name) and the song of the same name: each a file.
        let mut night = found("night drive");
        night.sort();
        assert_eq!(
            night,
            [
                "City Lights",
                "Neon Rain",
                "Night Drive (Official Audio)",
                "Overpass"
            ]
        );
        // An episode by its own title.
        assert_eq!(found("polaris"), ["Northern Lights"]);
        assert!(found("no such words").is_empty());
    }

    /// Newest first, by name, the longest first (unknown lengths last), the biggest first.
    #[test]
    fn sorted_as_asked() {
        let snap = sample();
        let movies = |sort| titles(&snap, &list(&snap, &query(Filter::Movies, sort, true)));
        assert_eq!(
            movies(SortBy::Recent),
            [
                "Spring",
                "Cosmos Laundromat",
                "Tears of Steel",
                "Sintel",
                "Big Buck Bunny",
                "Elephants Dream"
            ]
        );
        assert_eq!(
            movies(SortBy::Name),
            [
                "Big Buck Bunny",
                "Cosmos Laundromat",
                "Elephants Dream",
                "Sintel",
                "Spring",
                "Tears of Steel"
            ]
        );
        assert_eq!(
            movies(SortBy::Length),
            [
                "Sintel",
                "Tears of Steel",
                "Cosmos Laundromat",
                "Elephants Dream",
                "Big Buck Bunny",
                "Spring"
            ]
        );
        assert_eq!(
            movies(SortBy::Size),
            [
                "Tears of Steel",
                "Cosmos Laundromat",
                "Sintel",
                "Elephants Dream",
                "Big Buck Bunny",
                "Spring"
            ]
        );
        // A group goes by its latest file, its files' lengths and sizes together.
        let all = list(&snap, &query(Filter::All, SortBy::Recent, true));
        assert_eq!(titles(&snap, &all[..1]), ["Field Notes - Episode 42"]);
        let longest = list(&snap, &query(Filter::All, SortBy::Length, true));
        assert_eq!(titles(&snap, &longest[..1]), ["Northern Lights"]);
        // Unknown lengths last.
        let media: Vec<Media> = ["M/A.mkv", "M/B.mkv"]
            .iter()
            .enumerate()
            .map(|(n, p)| {
                let path = std::path::PathBuf::from(p);
                let facts = super::super::media::Facts {
                    length: (n == 1).then_some(60.0 * 60.0),
                    ..Default::default()
                };
                Media::new(n as u64, file_key(&path), path, &facts)
            })
            .collect();
        let snap = super::super::shelves::build(media, Memory::default(), 0);
        let by_length = list(&snap, &query(Filter::All, SortBy::Length, false));
        assert_eq!(titles(&snap, &by_length), ["B", "A"]);
    }
}
