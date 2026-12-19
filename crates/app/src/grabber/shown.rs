//! What Link grabber's list shows, made again only when something changed: the same file linked
//! twice shown once, a split archive's volumes together under one row, the links by site when
//! grouped, sorted by a column, filtered by kind of file and the search box; and the counts the
//! window shows with them.

use std::collections::HashMap;

use super::link::{Link, extension};
use super::{Col, Grabber, Kind, Row, Set};

/// What the window shows, made for one generation of the model (`Grabber::generation`).
#[derive(Default)]
pub(super) struct Shown {
    /// The generation it was made for; None: never made.
    pub(super) made: Option<u64>,
    pub(super) rows: Vec<Row>,
    /// Per kind ([`Kind::index`]): the links the search finds.
    pub(super) kinds: [usize; Kind::ALL.len()],
    /// The links "Hide web pages" keeps out.
    pub(super) hidden: usize,
    /// Per split archive and per site: its links shown, how many are ticked, their size
    /// together (None while one is unknown).
    pub(super) sets: Vec<Counts>,
    pub(super) sites: Vec<Counts>,
    /// What would be added: how many, of how many files, their size together, and how many of
    /// them have no size known.
    pub(super) ticked: usize,
    pub(super) total: usize,
    pub(super) bytes: u64,
    pub(super) unknown: usize,
}

/// A row of rows' links: how many are shown, how many ticked, and their size together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Counts {
    pub shown: usize,
    pub on: usize,
    pub size: Option<u64>,
}

impl Default for Counts {
    fn default() -> Self {
        Counts {
            shown: 0,
            on: 0,
            size: Some(0),
        }
    }
}

impl Counts {
    fn take(&mut self, l: &Link) {
        self.shown += 1;
        self.on += usize::from(l.on);
        self.size = match (self.size, l.size) {
            (Some(a), Some(b)) => Some(a + b),
            _ => None,
        };
    }

    /// All ticked (Some(true)), none (Some(false)), some (None).
    pub fn ticked(&self) -> Option<bool> {
        if self.shown > 0 && self.on == self.shown {
            Some(true)
        } else if self.on == 0 {
            Some(false)
        } else {
            None
        }
    }
}

/// One link, or a split archive's volumes: what the list sorts and groups. `first`: its first
/// link shown (in the page's order); a set's links are kept apart (`make_shown`'s `volumes`), so
/// that thousands of single links cost no list each.
#[derive(Clone, Copy)]
struct Unit {
    first: usize,
    set: Option<usize>,
}

impl Grabber {
    /// Shown (not taken out, not a second link to a file, not a hidden web page)?
    pub(super) fn shows(&self, l: &Link) -> bool {
        !l.removed && l.dup_of.is_none() && !(self.hide_pages && l.page())
    }

    /// Found by the search box (every link while it is empty).
    pub(super) fn found_by(l: &Link, needle: &str) -> bool {
        needle.is_empty() || l.hay.contains(needle)
    }

    /// The same file linked twice: two links ending at the same address once looked up, or of
    /// the same name (whatever its case) and the same size, both known. The first one stays.
    fn find_copies(&mut self) {
        let mut landed: HashMap<String, usize> = HashMap::new();
        let mut named: HashMap<String, usize> = HashMap::new();
        for i in 0..self.links.len() {
            let l = &self.links[i];
            let mut of = None;
            if !l.removed && !l.known {
                if let Some(at) = &l.landed {
                    match landed.get(at) {
                        Some(&j) => of = Some(j),
                        None => {
                            landed.insert(at.clone(), i);
                        }
                    }
                }
                if of.is_none() && l.file_named && l.size.is_some() {
                    // Two folders' files of one name are two files.
                    let key = format!("{}\n{}", l.folders(), l.name.to_lowercase());
                    match named.get(&key) {
                        Some(&j) if self.links[j].size == l.size => of = Some(j),
                        Some(_) => {}
                        None => {
                            named.insert(key, i);
                        }
                    }
                }
            }
            self.links[i].dup_of = of;
        }
    }

    /// A split archive's volumes (two at least, on one host, of one archive whatever their
    /// names' case): one set, the same set kept through changes (its "Extract when done").
    fn find_sets(&mut self) {
        // In the order their first volume comes.
        let mut members: Vec<(String, Vec<usize>)> = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        for (i, l) in self.links.iter().enumerate() {
            if l.removed || l.known || l.dup_of.is_some() {
                continue;
            }
            if let Some(v) = &l.volume {
                let key = format!(
                    "{}\n{}\n{:?}\n{}",
                    l.url.host_str().unwrap_or_default().to_ascii_lowercase(),
                    l.folders(),
                    v.kind,
                    v.base.to_lowercase()
                );
                match at.get(&key) {
                    Some(&k) => members[k].1.push(i),
                    None => {
                        at.insert(key.clone(), members.len());
                        members.push((key, vec![i]));
                    }
                }
            }
        }
        for l in &mut self.links {
            l.set = None;
        }
        for (key, mut links) in members {
            if links.len() < 2 {
                continue;
            }
            links.sort_by(|a, b| by_volume(&self.links[*a], &self.links[*b]));
            let first = &self.links[links[0]];
            let base = first
                .volume
                .as_ref()
                .map_or_else(|| first.name.clone(), |v| v.base.clone());
            let s = match self.sets.iter().position(|s| s.key == key) {
                Some(s) => s,
                None => {
                    self.sets
                        .push(Set::new(key, base.clone(), self.extract_default));
                    self.sets.len() - 1
                }
            };
            self.sets[s].name = base;
            self.sets[s].category = set_category(links.iter().map(|i| &self.links[*i].name));
            for i in links {
                self.links[i].set = Some(s);
            }
        }
    }

    /// The window's own ticks, on the links not ticked or unticked by hand.
    fn auto_ticks(&mut self) {
        for l in self.links.iter_mut().filter(|l| !l.touched) {
            l.on = l.wanted();
        }
    }

    /// What the list shows now: made again when something changed since.
    pub(super) fn shown(&mut self) -> &Shown {
        if self.shown.made != Some(self.generation) {
            self.find_copies();
            self.find_sets();
            self.auto_ticks();
            self.shown = self.make_shown();
        }
        &self.shown
    }

    fn make_shown(&self) -> Shown {
        let needle = self.search.trim().to_lowercase();
        let mut s = Shown {
            made: Some(self.generation),
            sets: vec![Counts::default(); self.sets.len()],
            sites: vec![Counts::default(); self.sites.len()],
            ..Default::default()
        };
        s.hidden = (self.links.iter())
            .filter(|l| !l.removed && l.dup_of.is_none() && !self.shows(l))
            .count();
        // What would be added, whatever the filter and the search show.
        for l in self.links.iter().filter(|l| self.shows(l)) {
            s.total += 1;
            if l.on {
                s.ticked += 1;
                match l.size {
                    Some(b) => s.bytes += b,
                    None => s.unknown += 1,
                }
            }
        }
        // The links the search finds, by kind; those the filter shows too, in units (a split
        // archive's volumes, each set's, in `volumes`).
        let mut units: Vec<Unit> = Vec::new();
        let mut volumes: Vec<Vec<usize>> = vec![Vec::new(); self.sets.len()];
        for (i, l) in self.links.iter().enumerate() {
            if !self.shows(l) || !Self::found_by(l, &needle) {
                continue;
            }
            s.kinds[l.kind.index()] += 1;
            if self.filter.is_some_and(|f| f != l.kind) {
                continue;
            }
            s.sites[l.site].take(l);
            if let Some(k) = l.set {
                s.sets[k].take(l);
                if volumes[k].is_empty() {
                    units.push(Unit {
                        first: i,
                        set: Some(k),
                    });
                }
                volumes[k].push(i);
            } else {
                units.push(Unit {
                    first: i,
                    set: None,
                });
            }
        }
        for v in volumes.iter_mut().filter(|v| v.len() > 1) {
            v.sort_by(|a, b| by_volume(&self.links[*a], &self.links[*b]));
        }
        self.sort_units(&mut units, &s);
        let mut rows = Vec::with_capacity(units.len() + self.sites.len());
        let push_unit = |u: &Unit, rows: &mut Vec<Row>| match u.set {
            Some(k) => {
                rows.push(Row::Set(k));
                if self.sets[k].open {
                    rows.extend(volumes[k].iter().map(|i| Row::Link(*i)));
                }
            }
            None => rows.push(Row::Link(u.first)),
        };
        if self.grouped {
            let mut by_site: Vec<Vec<usize>> = vec![Vec::new(); self.sites.len()];
            for (n, u) in units.iter().enumerate() {
                by_site[self.links[u.first].site].push(n);
            }
            // Sites in the order their first link shown came.
            let mut order: Vec<(usize, usize)> = by_site
                .iter()
                .enumerate()
                .filter_map(|(k, us)| us.first().map(|n| (*n, k)))
                .collect();
            order.sort_unstable();
            for (_, k) in order {
                rows.push(Row::Site(k));
                if self.sites[k].open {
                    for n in &by_site[k] {
                        push_unit(&units[*n], &mut rows);
                    }
                }
            }
        } else {
            for u in &units {
                push_unit(u, &mut rows);
            }
        }
        s.rows = rows;
        s
    }

    /// Units in the order of the column sorted by (the page's order while none is): a set by its
    /// name, its size together, its first volume's text and address.
    fn sort_units(&self, units: &mut [Unit], s: &Shown) {
        let Some((col, down)) = self.sort else {
            return;
        };
        let l = &self.links;
        let name = |u: &Unit| match u.set {
            Some(k) => self.sets[k].name.as_str(),
            None => l[u.first].name.as_str(),
        };
        let size = |u: &Unit| match u.set {
            Some(k) => s.sets[k].size,
            None => l[u.first].size,
        };
        let cmp = |a: &Unit, b: &Unit| -> std::cmp::Ordering {
            let (x, y) = (&l[a.first], &l[b.first]);
            let by = match col {
                Col::Name => natural(name(a), name(b)),
                Col::Text => natural(x.text(), y.text()),
                Col::Address => x.url.as_str().cmp(y.url.as_str()),
                // Unknown sizes last whichever way, by what their look-up found.
                Col::Size => match (size(a), size(b)) {
                    (Some(p), Some(q)) => p.cmp(&q),
                    (Some(_), None) => return std::cmp::Ordering::Less,
                    (None, Some(_)) => return std::cmp::Ordering::Greater,
                    (None, None) => {
                        return x
                            .state
                            .rank()
                            .cmp(&y.state.rank())
                            .then(a.first.cmp(&b.first));
                    }
                },
            };
            let by = if down { by.reverse() } else { by };
            by.then(a.first.cmp(&b.first))
        };
        units.sort_by(cmp);
    }

    /// The links the list shows now, in its rows or under a closed row (ticking them all).
    pub(super) fn shown_links(&mut self) -> Vec<usize> {
        let needle = self.search.trim().to_lowercase();
        self.shown();
        self.links
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                self.shows(l)
                    && Self::found_by(l, &needle)
                    && self.filter.is_none_or(|f| f == l.kind)
            })
            .map(|(i, _)| i)
            .collect()
    }
}

/// The category a split archive's volumes all go in (one folder, or it can't be extracted):
/// its first volume's that isn't General (`x.part1.rar`'s), else the archive's own name's
/// (`x.7z` for `x.7z.001`, `x.rar` for `x.r00`).
fn set_category<'a>(names: impl Iterator<Item = &'a String>) -> crate::model::Category {
    use crate::model::Category;
    let names: Vec<&String> = names.collect();
    if let Some(c) = names
        .iter()
        .map(|n| Category::of(n))
        .find(|c| *c != Category::General)
    {
        return c;
    }
    let first = names.first().map(|n| n.as_str()).unwrap_or_default();
    let ext = extension(first);
    let archive = match first.rsplit_once('.') {
        Some((stem, _)) if ext.bytes().all(|b| b.is_ascii_digit()) => stem.to_owned(),
        Some((stem, _)) => format!("{stem}.rar"),
        None => first.to_owned(),
    };
    Category::of(&archive)
}

/// A split archive's volumes in their order (`x.rar` before `x.r00`), else by name.
fn by_volume(a: &Link, b: &Link) -> std::cmp::Ordering {
    let index = |l: &Link| l.volume.as_ref().map_or(0, |v| v.index);
    index(a)
        .cmp(&index(b))
        .then_with(|| natural(&a.name, &b.name))
}

/// Names compared as people read them: case aside, and numbers by their value (`part2` before
/// `part10`). Nothing allocated: thousands of names are sorted at once.
pub(super) fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    /// The run of ASCII digits at the start of `s`, and what follows it.
    fn digits(s: &str) -> (&str, &str) {
        let end = s
            .bytes()
            .position(|b| !b.is_ascii_digit())
            .unwrap_or(s.len());
        s.split_at(end)
    }
    let (mut x, mut y) = (a, b);
    loop {
        let (Some(c), Some(d)) = (x.chars().next(), y.chars().next()) else {
            return match (x.is_empty(), y.is_empty()) {
                (true, true) => a.cmp(b),
                (true, false) => Ordering::Less,
                _ => Ordering::Greater,
            };
        };
        if c.is_ascii_digit() && d.is_ascii_digit() {
            let ((n, rest_x), (m, rest_y)) = (digits(x), digits(y));
            let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
            let by = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
            if by != Ordering::Equal {
                return by;
            }
            (x, y) = (rest_x, rest_y);
        } else {
            let by = c.to_lowercase().cmp(d.to_lowercase());
            if by != Ordering::Equal {
                return by;
            }
            (x, y) = (&x[c.len_utf8()..], &y[d.len_utf8()..]);
        }
    }
}
