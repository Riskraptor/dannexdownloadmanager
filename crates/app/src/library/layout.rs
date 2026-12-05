//! Where everything of a Library page goes: its blocks one under another (a heading, a row of
//! tiles, a show's or album's top, a season's heading, an episode's or a track's row), each with
//! its height, so only those in view are drawn, however many thousands there are. The first
//! page: a row of Continue watching (while everything is shown and nothing searched), then the
//! All view's list whole ([`super::filter::list`]).

use std::path::PathBuf;

use super::filter::{Filter, Query};
use super::shelves::Snapshot;

/// The margin around a page's content.
pub const PAD: f32 = 16.0;
/// Between tiles.
pub const GAP: f32 = 14.0;
/// Under a tile's picture: its title and its line.
pub const TEXT_H: f32 = 42.0;
/// The narrowest a video's tile and an album's get (more columns fit a wider window).
const MIN_TILE: f32 = 184.0;
const MIN_SQUARE: f32 = 148.0;
/// The empty list's line (nothing matches the filter or the words).
pub const NO_MATCH_H: f32 = 96.0;

pub const HEADING_H: f32 = 40.0;
pub const HERO_H: f32 = 186.0;
pub const EPISODE_H: f32 = 82.0;
pub const TRACK_H: f32 = 34.0;

/// A page of the Library.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Page {
    /// The All view: Continue watching's row, then every file once (filtered, sorted, grouped).
    #[default]
    Home,
    /// Continue watching whole.
    Resume,
    /// A show (its key): its seasons and episodes.
    Show(String),
    /// An album (its folder): its tracks.
    Album(PathBuf),
}

/// What a tile shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tile {
    /// A file (index into the snapshot's media).
    Media(usize),
    /// A show (index into its series).
    Series(usize),
    Album(usize),
}

/// What a heading names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Heading {
    Resume,
    /// The All view's list, as its filter names it.
    List(Filter),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// A heading, how many it holds, and its whole page when it shows only part.
    Heading {
        title: Heading,
        count: usize,
        more: Option<Page>,
    },
    /// A row of tiles (a range of [`Layout::tiles`]); square: albums'.
    Tiles {
        from: usize,
        to: usize,
        square: bool,
    },
    /// A show's or album's top: its picture, name and play button.
    Hero,
    Season(u32),
    Episode(usize),
    Track {
        at: usize,
        number: usize,
    },
    /// Nothing to show yet.
    Empty,
    /// Nothing matches the filter or the words.
    NoMatch,
}

pub struct Layout {
    pub blocks: Vec<(Block, f32)>,
    pub tiles: Vec<Tile>,
    /// A video tile's width, an album tile's, and how many of each fit in a row.
    pub tile_w: f32,
    pub square_w: f32,
    pub cols: usize,
    pub square_cols: usize,
    /// The whole page's height, its margins in.
    pub total: f32,
    /// The page was gone (a show whose files went): the Library's first page instead.
    pub fell_back: bool,
}

/// How many tiles of at least `min` fit in `width`, and how wide each is then.
fn columns(width: f32, min: f32) -> (usize, f32) {
    let cols = (((width + GAP) / (min + GAP)).floor() as usize).max(1);
    let w = ((width - GAP * (cols as f32 - 1.0)) / cols as f32).floor();
    (cols, w.max(60.0))
}

/// A tile's height: its picture (16:9, or square) and its text.
pub fn tile_h(w: f32, square: bool) -> f32 {
    let pic = if square { w } else { (w * 9.0 / 16.0).round() };
    pic + TEXT_H
}

struct Builder {
    l: Layout,
}

impl Builder {
    fn push(&mut self, b: Block, h: f32) {
        self.l.total += h;
        self.l.blocks.push((b, h));
    }

    /// `tiles` in rows, at most `rows` of them (None: all).
    fn rows(&mut self, tiles: impl IntoIterator<Item = Tile>, square: bool, rows: Option<usize>) {
        let (cols, w) = if square {
            (self.l.square_cols, self.l.square_w)
        } else {
            (self.l.cols, self.l.tile_w)
        };
        let all: Vec<Tile> = tiles.into_iter().collect();
        let shown = rows.map_or(all.len(), |r| all.len().min(r * cols));
        for chunk in all[..shown].chunks(cols) {
            let from = self.l.tiles.len();
            self.l.tiles.extend_from_slice(chunk);
            let to = self.l.tiles.len();
            self.push(Block::Tiles { from, to, square }, tile_h(w, square) + GAP);
        }
    }

    /// A heading and its tiles (at most `rows` rows, and its page's link then).
    fn shelf(&mut self, title: Heading, tiles: Vec<Tile>, square: bool, rows: Option<usize>) {
        if tiles.is_empty() {
            return;
        }
        let cols = if square {
            self.l.square_cols
        } else {
            self.l.cols
        };
        let more = rows
            .filter(|r| tiles.len() > r * cols)
            .map(|_| Page::Resume);
        self.push(
            Block::Heading {
                title,
                count: tiles.len(),
                more,
            },
            HEADING_H,
        );
        self.rows(tiles, square, rows);
    }
}

/// `page` of `snap` laid out in `width` (the content's, margins in); the first page's list is
/// `list`, as `q` asked for it.
pub fn layout(snap: &Snapshot, page: &Page, list: &[Tile], q: &Query, width: f32) -> Layout {
    let inner = (width - 2.0 * PAD).max(120.0);
    let (cols, tile_w) = columns(inner, MIN_TILE);
    let (square_cols, square_w) = columns(inner, MIN_SQUARE);
    let mut b = Builder {
        l: Layout {
            blocks: Vec::new(),
            tiles: Vec::new(),
            tile_w,
            square_w,
            cols,
            square_cols,
            total: PAD,
            fell_back: false,
        },
    };
    let s = &snap.shelves;
    let resume = || s.resume.iter().map(|&i| Tile::Media(i)).collect::<Vec<_>>();
    match page {
        Page::Home => {}
        Page::Resume => {
            if !s.resume.is_empty() {
                b.shelf(Heading::Resume, resume(), false, None);
                b.l.total += PAD;
                return b.l;
            }
        }
        Page::Show(key) => {
            if let Some(show) = s.series.iter().find(|x| &x.key == key) {
                b.push(Block::Hero, HERO_H);
                for season in &show.seasons {
                    b.push(Block::Season(season.number), HEADING_H);
                    for &e in &season.episodes {
                        b.push(Block::Episode(e), EPISODE_H);
                    }
                }
                b.l.total += PAD;
                return b.l;
            }
        }
        Page::Album(folder) => {
            if let Some(album) = s.albums.iter().find(|a| &a.folder == folder) {
                b.push(Block::Hero, HERO_H);
                for (n, &t) in album.tracks.iter().enumerate() {
                    b.push(
                        Block::Track {
                            at: t,
                            number: n + 1,
                        },
                        TRACK_H,
                    );
                }
                b.l.total += PAD;
                return b.l;
            }
        }
    }
    // The first page (or the one asked for is gone).
    b.l.fell_back = *page != Page::Home;
    if snap.media.is_empty() {
        b.push(Block::Empty, 0.0);
        b.l.total += PAD;
        return b.l;
    }
    if q.filter == Filter::All && !q.searching() {
        b.shelf(Heading::Resume, resume(), false, Some(1));
    }
    if list.is_empty() {
        b.push(
            Block::Heading {
                title: Heading::List(q.filter),
                count: 0,
                more: None,
            },
            HEADING_H,
        );
        b.push(Block::NoMatch, NO_MATCH_H);
    } else {
        // Albums alone: square, as their covers are.
        let square = list.iter().all(|t| matches!(t, Tile::Album(_)));
        b.shelf(Heading::List(q.filter), list.to_vec(), square, None);
    }
    b.l.total += PAD;
    b.l
}
