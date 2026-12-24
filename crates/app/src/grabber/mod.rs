//! Link grabber (#37): the links of a page (the browser's "Download all links", its pictures,
//! its videos and sounds), of a list file (Tasks → Import), dropped or pasted, in one plain list
//! to tick before they are added, as IDM's "Download all links" shows them: each link's real
//! name and size looked up as it arrives, its text on the page, its address; ticking all, none or
//! the other way round; "Hide web pages"; each file to its own category's folder (or one "Save
//! all to" folder for all), Download now or Add to queue.
//!
//! Beyond IDM: the links filtered by kind of file and by a search, sorted by any column; the same
//! file linked twice shown once; links already in the download list or on the disk marked and
//! left unticked; a split archive's volumes together under one row with "Extract when done";
//! videos' pages a kind of their own, for Download video (`videos`); grouped by site on demand.
//! A web page's own address given here is read, and its links listed (`pages`); a folder's (FTP,
//! "Index of", a shared folder, a release) lists its files, which keep their folders; a file
//! whose name says nothing is named by its link's words (`named`). The links of all the browser's
//! open tabs come together too, under a row for each tab (`tabs`).
//! Built for thousands of links: the rows are made again only when something changed (`shown`),
//! looked up in parallel (`lookup`), the disk asked beside the window (`disk`, #743).
//!
//! This folder is the model (what the window shows and does, tested without a window);
//! `grabview` draws it.

mod disk;
mod link;
mod lookup;
mod named;
mod pages;
mod sample;
mod search;
mod shown;
mod tabs;
#[cfg(test)]
mod tests;
mod videos;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use url::Url;

use crate::dialogs::Outcome;
use crate::model::Category;
use crate::transfer::Imported;

pub use link::{Kind, Link, LinkState, short_texts, state_of, state_text, state_tip};
pub use pages::{is_folder, read_page};
pub use shown::Counts;
pub use tabs::Tab;
pub use videos::PickedVideos;

/// The list's columns, as it can be sorted by them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Col {
    Name,
    Size,
    Text,
    Address,
}

/// What a row of the list is: a site's links (grouped by site), a split archive's volumes, a
/// link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Row {
    Site(usize),
    Set(usize),
    Link(usize),
}

/// A split archive (two volumes at least): its volumes go to one folder, extracted when all are
/// in if the user leaves "Extract when done" on.
pub struct Set {
    /// Its host, kind of volumes and base name, lowercase: the same set through changes.
    key: String,
    pub name: String,
    pub extract: bool,
    open: bool,
    /// Where every volume goes (one folder, or it can't be extracted).
    category: Category,
}

impl Set {
    fn new(key: String, name: String, extract: bool) -> Set {
        Set {
            key,
            name,
            extract,
            open: true,
            category: Category::General,
        }
    }
}

/// A site the links are on, or the open tab they were found in, as a row when grouped by site.
pub struct Site {
    pub name: String,
    open: bool,
    pub tab: Option<std::sync::Arc<Tab>>,
}

/// The ticked links, as Download now and Add to queue take them.
#[derive(Default)]
pub struct Picked {
    /// "Save all to"'s folder; None: each file to its category's folder.
    pub folder: Option<PathBuf>,
    pub links: Vec<PickedLink>,
    /// The magnet links among them.
    pub magnets: Vec<PickedLink>,
    /// The queue they go to, by its name; none: the main one.
    pub queue: Option<String>,
    /// The split archives the links name (`PickedLink::set`).
    pub sets: Vec<PickedSet>,
    /// The videos' pages among them, for Download video: a lot for each site.
    pub videos: Vec<PickedVideos>,
    /// The browser's tabs to close, by gathering (`tabs_to_close`).
    pub close: Vec<(String, Vec<i64>)>,
}

pub struct PickedLink {
    /// The link as it came (its referer, cookies, User-Agent and text kept).
    pub found: Imported,
    pub name: String,
    /// The server named it (looked up): no longer the address's guess.
    pub named: bool,
    pub size: Option<u64>,
    pub category: Category,
    /// Its split archive, in `Picked::sets`.
    pub set: Option<usize>,
}

pub struct PickedSet {
    pub name: String,
    pub extract: bool,
}

pub struct Grabber {
    pub links: Vec<Link>,
    pub sets: Vec<Set>,
    pub sites: Vec<Site>,
    source: String,
    pub hide_pages: bool,
    /// The default folders (Options → Save to), as category_folder reads them.
    downloads: PathBuf,
    dirs: Vec<(String, String)>,
    /// "Save all to": on, and its folder as typed.
    pub save_all: bool,
    pub save_to: String,
    /// "Extract when done" for a new split archive.
    extract_default: bool,
    /// The addresses here (without a #fragment): a link is added once.
    addresses: HashSet<String>,
    /// How many links here show each text (lowercase).
    texts: HashMap<String, usize>,
    /// The videos here, by what tells them apart, and each one's link.
    videos: HashMap<String, usize>,
    /// The page the links are on, when it is a playlist's or a channel's itself; asked for, the
    /// list waits here for the app.
    list: Option<videos::ListPage>,
    list_asked: Option<Imported>,
    /// The search box's text, the kind of file shown (None: all), the column sorted by and
    /// whether downward, and whether links are grouped by site.
    pub search: String,
    pub filter: Option<Kind>,
    pub sort: Option<(Col, bool)>,
    pub grouped: bool,
    /// The browser's open tabs the links are from, "Close these tabs afterwards", and what the
    /// window asks of the app: the browsers' open tabs, the window with the sites to read.
    tabs: tabs::Tabs,
    pub close_tabs: bool,
    pub ask_tabs: bool,
    pub ask_sites: bool,
    /// Moves on with every change to what the list shows.
    generation: u64,
    shown: shown::Shown,
    lookups: lookup::Lookups,
    pages: pages::Pages,
    /// Whether links are looked up at all (Options → Archives and Link grabber).
    pub look_up: bool,
    disk: Option<disk::Disk>,
    /// Some link's file may be elsewhere than the disk was last asked about.
    disk_due: bool,
    /// The window's own state: the list's scroll and selection (the row selected, followed
    /// through changes), a box with the keys, the search box to take the keys next frame.
    pub(crate) rows: crate::winui::RowList,
    pub(crate) selected_row: Option<Row>,
    /// The rows chosen (Ctrl, Shift), followed through changes too.
    pub(crate) picks: crate::winui::Picks,
    pub(crate) picked_rows: Vec<Row>,
    /// The queues the links can go to, by name, and the one they will.
    pub queues: Vec<String>,
    pub queue: usize,
    pub(crate) editing: bool,
    pub(crate) focus_search: bool,
    /// The list's row height (View → Density).
    pub row_h: f32,
}

impl Grabber {
    pub fn new(downloads: PathBuf, dirs: Vec<(String, String)>, hide_pages: bool) -> Self {
        let save_to = crate::model::category_folder(Category::General, &downloads, &dirs)
            .display()
            .to_string();
        Grabber {
            links: Vec::new(),
            sets: Vec::new(),
            sites: Vec::new(),
            source: String::new(),
            hide_pages,
            downloads,
            dirs,
            save_all: false,
            save_to,
            extract_default: true,
            addresses: HashSet::new(),
            texts: HashMap::new(),
            videos: HashMap::new(),
            list: None,
            list_asked: None,
            search: String::new(),
            filter: None,
            sort: None,
            grouped: false,
            tabs: tabs::Tabs::default(),
            close_tabs: false,
            ask_tabs: false,
            ask_sites: false,
            generation: 0,
            shown: shown::Shown::default(),
            lookups: lookup::Lookups::default(),
            pages: pages::Pages::default(),
            look_up: true,
            disk: None,
            disk_due: false,
            rows: Default::default(),
            selected_row: None,
            picks: Default::default(),
            picked_rows: Vec::new(),
            queues: Vec::new(),
            queue: 0,
            editing: false,
            focus_search: false,
            row_h: 22.0,
        }
    }

    /// Something the list shows changed: made again before it is next drawn.
    fn changed(&mut self) {
        self.generation += 1;
    }

    /// More links, from `source` ("Links from the browser", a file's name): each a row of the
    /// one list; one the download list has (`known`) comes unticked; a link here already is not
    /// added again.
    pub fn add(&mut self, found: Vec<Imported>, source: String, known: impl Fn(&Url) -> bool) {
        let first = self.links.len();
        for d in found {
            let Ok(url) = Url::parse(d.url.trim()) else {
                continue;
            };
            let key = link::address_key(&url);
            if self.addresses.contains(&key) {
                if d.own
                    && let Some(at) =
                        (self.links.iter()).position(|l| link::address_key(&l.url) == key)
                {
                    self.is_a_tabs_own(at, d);
                }
                continue;
            }
            self.addresses.insert(key);
            if self.list.is_none() && d.tab.is_none() {
                self.list = videos::ListPage::of(&d);
            }
            let site = match &d.tab {
                Some(tab) => self.tab_index(tab),
                // A folder's files are grouped by it, as others by their site.
                None => {
                    let folder = d.inside.as_ref().and_then(|f| f.folders.first());
                    let site = folder.cloned().unwrap_or_else(|| link::site_of(&url));
                    self.site_index(site)
                }
            };
            let known = known(&url);
            let link = Link::new(d, url, site, known);
            if let Some(at) = self.same_video(&link) {
                if link.found.own {
                    self.is_a_tabs_own(at, link.found);
                }
            } else {
                *self.texts.entry(link.text().to_lowercase()).or_default() += 1;
                self.links.push(link);
            }
        }
        for i in first..self.links.len() {
            self.name_by_words(i);
        }
        if !source.is_empty() && !self.source.split(", ").any(|s| s == source) {
            self.source = if self.source.is_empty() {
                source
            } else {
                format!("{}, {source}", self.source)
            };
        }
        self.disk_due = true;
        self.changed();
    }

    fn site_index(&mut self, name: String) -> usize {
        let here = |s: &Site| s.tab.is_none() && s.name == name;
        if let Some(k) = self.sites.iter().position(here) {
            return k;
        }
        self.sites.push(Site {
            name,
            open: true,
            tab: None,
        });
        self.sites.len() - 1
    }

    /// Where the links came from ("Links from the browser", a file's name, "Pasted").
    pub fn source(&self) -> String {
        let tabs = self.tabs_source();
        let all: Vec<&str> = [Some(self.source.as_str()), tabs.as_deref()]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect();
        crate::regional::list(&all)
    }

    /// The rows shown now.
    pub fn rows(&mut self) -> &[Row] {
        &self.shown().rows
    }

    /// A split archive's or a site's links shown, as last made ([`Grabber::rows`] makes them
    /// again first): for the rows' painter, which can't change the model.
    pub(crate) fn counts_now(&self, row: Row) -> Counts {
        let got = match row {
            Row::Set(k) => self.shown.sets.get(k),
            Row::Site(k) => self.shown.sites.get(k),
            Row::Link(_) => None,
        };
        got.copied().unwrap_or_default()
    }

    /// Per kind: the links the search finds.
    pub fn kind_counts(&mut self) -> [usize; Kind::ALL.len()] {
        self.shown().kinds
    }

    /// What would be added: how many files, of how many, their size together, and how many of
    /// them have no size known.
    pub fn summary(&mut self) -> (usize, usize, u64, usize) {
        let s = self.shown();
        (s.ticked, s.total, s.bytes, s.unknown)
    }

    /// The window's work between frames: answers taken, the disk asked.
    pub fn tick(&mut self, wake: Option<&egui::Context>) {
        self.take_answers();
        // The split archives' categories first: where their volumes go.
        self.shown();
        self.ask_disk(wake);
    }

    /// Tick (or untick) every link shown: those of the kind shown, the search finds.
    pub fn tick_shown(&mut self, on: bool) {
        for i in self.shown_links() {
            let l = &mut self.links[i];
            l.on = on;
            l.touched = true;
        }
        self.changed();
    }

    /// Every link shown the other way round.
    pub fn invert_shown(&mut self) {
        for i in self.shown_links() {
            let l = &mut self.links[i];
            l.on = !l.on;
            l.touched = true;
        }
        self.changed();
    }

    pub fn toggle_link(&mut self, i: usize) {
        if let Some(l) = self.links.get_mut(i) {
            l.on = !l.on;
            l.touched = true;
            self.changed();
        }
    }

    /// A row's box: a link ticked or not; a split archive's or a site's links shown, all
    /// ticked, or all unticked when they all were.
    pub fn tick_row(&mut self, row: Row) {
        if let Row::Link(i) = row {
            self.toggle_link(i);
            return;
        }
        self.shown();
        let c = self.counts_now(row);
        let to = c.on < c.shown;
        for i in self.shown_links() {
            let l = &mut self.links[i];
            let under = match row {
                Row::Set(k) => l.set == Some(k),
                Row::Site(k) => l.site == k,
                Row::Link(_) => false,
            };
            if under {
                l.on = to;
                l.touched = true;
            }
        }
        self.changed();
    }

    /// The boxes of several rows at once, as the one clicked goes: all ticked when it wasn't,
    /// else all unticked.
    pub fn tick_rows(&mut self, clicked: Row, rows: &[Row]) {
        self.shown();
        let to = match clicked {
            Row::Link(i) => self.links.get(i).is_some_and(|l| !l.on),
            row => {
                let c = self.counts_now(row);
                c.on < c.shown
            }
        };
        let rows: HashSet<Row> = rows.iter().copied().chain([clicked]).collect();
        for i in self.shown_links() {
            let l = &mut self.links[i];
            let under = rows.contains(&Row::Link(i))
                || l.set.is_some_and(|k| rows.contains(&Row::Set(k)))
                || (self.grouped && rows.contains(&Row::Site(l.site)));
            if under {
                l.on = to;
                l.touched = true;
            }
        }
        self.changed();
    }

    /// A split archive's or a site's row: open (its links under it), or closed.
    pub fn row_open(&self, row: Row) -> bool {
        match row {
            Row::Set(k) => self.sets.get(k).is_some_and(|s| s.open),
            Row::Site(k) => self.sites.get(k).is_some_and(|s| s.open),
            Row::Link(_) => false,
        }
    }

    /// Open or close a split archive's or a site's row.
    pub fn flip_row(&mut self, row: Row) {
        match row {
            Row::Set(k) => {
                if let Some(s) = self.sets.get_mut(k) {
                    s.open = !s.open;
                }
            }
            Row::Site(k) => {
                if let Some(s) = self.sites.get_mut(k) {
                    s.open = !s.open;
                }
            }
            Row::Link(_) => return,
        }
        self.changed();
    }

    /// Take a link (or a split archive's, a site's links) out of the window.
    pub fn remove(&mut self, row: Row) {
        for (i, l) in self.links.iter_mut().enumerate() {
            let gone = match row {
                Row::Link(k) => i == k,
                Row::Set(k) => l.set == Some(k),
                Row::Site(k) => l.site == k,
            };
            if gone {
                l.removed = true;
                l.on = false;
            }
        }
        self.changed();
    }

    /// Sort by `col`: upward, then downward, then back in the page's order.
    pub fn sort_by(&mut self, col: Col) {
        self.sort = match self.sort {
            Some((c, false)) if c == col => Some((col, true)),
            Some((c, true)) if c == col => None,
            _ => Some((col, false)),
        };
        self.changed();
    }

    pub fn set_filter(&mut self, kind: Option<Kind>) {
        if self.filter != kind {
            self.filter = kind;
            self.changed();
        }
    }

    pub fn set_search(&mut self, text: String) {
        if self.search != text {
            self.search = text;
            self.changed();
        }
    }

    pub fn set_grouped(&mut self, on: bool) {
        if self.grouped != on {
            self.grouped = on;
            self.changed();
        }
    }

    pub fn set_hide_pages(&mut self, on: bool) {
        if self.hide_pages != on {
            self.hide_pages = on;
            self.changed();
        }
    }

    /// A split archive's "Extract when done".
    pub fn set_extract(&mut self, k: usize, on: bool) {
        if let Some(s) = self.sets.get_mut(k)
            && s.extract != on
        {
            s.extract = on;
            self.changed();
        }
    }

    /// "Save all to" turned on or off, or its folder typed or chosen: the disk is asked again
    /// where the files would go.
    pub fn save_all_changed(&mut self) {
        self.disk_due = true;
        self.changed();
    }

    /// The ticked links shown, as Download now and Add to queue take them.
    pub fn picked(&mut self) -> Picked {
        self.shown();
        let mut out = Picked {
            folder: self.save_all_folder(),
            queue: self.queues.get(self.queue).cloned(),
            close: self.tabs_to_close(),
            ..Default::default()
        };
        // Each site's videos with what the browser sent for that site, never another's.
        let mut video_sites: Vec<String> = Vec::new();
        let mut sets: Vec<Option<usize>> = vec![None; self.sets.len()];
        for (i, l) in self.links.iter().enumerate() {
            if !l.on || !self.shows(l) {
                continue;
            }
            if l.video() {
                let site = link::site_of(&l.url);
                let at = video_sites.iter().position(|s| *s == site);
                let at = at.unwrap_or_else(|| {
                    video_sites.push(site);
                    out.videos.push(PickedVideos {
                        found: l.found.clone(),
                        source: self.source(),
                        ..Default::default()
                    });
                    out.videos.len() - 1
                });
                let lot = &mut out.videos[at];
                if lot.found.cookies.is_none() && l.found.cookies.is_some() {
                    lot.found = l.found.clone();
                }
                lot.videos.push((l.url.clone(), l.name.clone()));
                continue;
            }
            let set = l.set.map(|k| {
                *sets[k].get_or_insert_with(|| {
                    out.sets.push(PickedSet {
                        name: self.sets[k].name.clone(),
                        extract: self.sets[k].extract,
                    });
                    out.sets.len() - 1
                })
            });
            let picked = PickedLink {
                found: l.found.clone(),
                name: l.name.clone(),
                named: l.named,
                size: l.size,
                category: self.category_of(i),
                set,
            };
            match l.state {
                LinkState::Torrent => out.magnets.push(picked),
                _ => out.links.push(picked),
            }
        }
        out
    }

    /// `Done((start, picked))`: Download now (`true`) or Add to queue (`false`) with the ticked
    /// links.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<(bool, Picked)> {
        self.tick(Some(ctx));
        if self.looking() || self.pages_to_read() > 0 || self.reading_tabs() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        match crate::grabview::show(self, ctx) {
            Outcome::Open => Outcome::Open,
            Outcome::Closed => Outcome::Closed,
            Outcome::Done(start) => Outcome::Done((start, self.picked())),
        }
    }
}

/// Link grabber's row height for View → Density: roomy, roomier.
pub fn row_height(density: crate::look::Density) -> f32 {
    match density {
        crate::look::Density::Compact => 22.0,
        crate::look::Density::Comfortable => 26.0,
    }
}
