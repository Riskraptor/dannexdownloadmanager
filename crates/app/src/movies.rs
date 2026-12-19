//! The Movies page (beyond IDM): films to look through, search and read about, in the list's
//! place. Those anyone may share (a table shipped with DDM, crates/films `free`) can be watched
//! or downloaded from it, from the Internet Archive's own copy; every other film is only
//! described, by The Movie Database when DDM has a key for it (crate::films), and played when
//! the person has it in the Library. DDM never looks for a copy of a film that isn't free to
//! share.
//!
//! Watch later is its list of what the person wants to see: films, and torrents saved from
//! Search or Add torrent without downloading anything.
//!
//! Parts: `rows` (which films a page shows), `view` (the page, scrolled), `tile` (a film in a
//! row), `film` (a film's own page), `later` (Watch later, kept on the disk), `words`.

mod film;
mod later;
mod rows;
mod tile;
mod view;
mod words;

use std::path::PathBuf;

use egui::{Rect, Ui};

pub use later::{Entry, Later, What};

use crate::films::Ask;
use crate::library::Snapshot;

/// What the Movies page asks of the app.
#[derive(Clone, Debug, PartialEq)]
pub enum MovieCmd {
    /// Watch the free film TMDB numbers so, from the Internet Archive's copy.
    Watch(u64),
    /// Not any more: it was still being got ready.
    Stop,
    /// Add torrent with it.
    Download(u64),
    /// Play the person's own copy (a file of the Library, by its id).
    Play(u64),
    /// Of Continue watching, by its torrent's hash: it goes on, it is saved, it goes.
    Resume(String),
    Keep(String),
    Drop(String),
    /// A torrent of Watch later: watched, or Add torrent with it.
    WatchLink(String),
    AddLink(String),
    /// A web page.
    Web(String),
    /// Movies settings.
    Settings,
}

/// What the Movies node's right-click menu asks of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeCmd {
    Open,
    Settings,
}

/// What the page is drawn with.
pub struct With<'a> {
    pub ask: Ask,
    pub library: &'a Snapshot,
    /// The torrent being got ready to watch (its address), if any.
    pub getting: Option<&'a str>,
    /// It can still be stopped here (else the player has it).
    pub stops: bool,
}

/// The film asked to be watched, until the player shows it.
pub struct Getting {
    /// Its number at TMDB.
    pub film: u64,
    /// Its torrent's address.
    pub link: String,
    /// Looking its files up, out of sight; None once they came.
    pub dialog: Option<crate::torrentdlg::TorrentDialog>,
    /// Its info hash, once they came.
    pub hash: String,
}

#[derive(Default)]
pub struct Movies {
    view: view::ViewState,
    pub later: Later,
    pub getting: Option<Getting>,
    /// What its page just asked for ([`Movies::take_asked`]).
    asked: Option<MovieCmd>,
    /// Movies settings, open.
    pub settings: Option<crate::films::FilmOptions>,
}

impl Movies {
    /// Watch later is read, beside the window.
    pub fn start(&mut self, rt: &tokio::runtime::Handle, ctx: &egui::Context) {
        self.later.start(rt, ctx, folder());
    }

    /// Draw it in `rect` (English) and take its clicks. True when it asks something of the app
    /// ([`Movies::take_asked`]).
    pub fn paint(&mut self, ui: &mut Ui, rect: Rect, ask: Ask, library: &Snapshot) -> bool {
        let with = With {
            ask,
            library,
            getting: self.getting.as_ref().map(|g| g.link.as_str()),
            stops: self.getting.as_ref().is_some_and(|g| g.dialog.is_some()),
        };
        let asked = view::show(ui, rect, &mut self.view, &mut self.later, &with);
        let any = asked.is_some();
        self.asked = asked.or(self.asked.take());
        any
    }

    /// What the page asked for, once.
    pub fn take_asked(&mut self) -> Option<MovieCmd> {
        self.asked.take()
    }

    /// `/show movies:TAB`: `later`, `free`, `film:ID`, `series:ID`, `find:WORDS`.
    pub fn show_page(&mut self, tab: &str) {
        self.view.show_page(tab);
    }
}

/// The node's right-click menu.
pub fn node_entries<C>(wrap: impl Fn(NodeCmd) -> C) -> Vec<crate::chrome::MenuEntry<C>> {
    use crate::chrome::MenuEntry::Item;
    vec![
        // i18n: the Movies node's right-click menu: shows the Movies page
        Item("&Open Movies", wrap(NodeCmd::Open), true, false),
        // i18n: the Movies node's right-click menu: opens Movies settings
        Item("Movies &settings...", wrap(NodeCmd::Settings), true, false),
    ]
}

fn folder() -> Option<PathBuf> {
    mdm_ipc::data_dir()
}
