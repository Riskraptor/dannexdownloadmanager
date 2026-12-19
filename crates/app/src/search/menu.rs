//! What the Search asks the app to do (`SearchCmd`), a result's right-click menu and the
//! Search node's in the Categories tree.

use mdm_search::Id;

use crate::chrome::MenuEntry;

use super::SearchSettings;

/// A command of the Search's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchCmd {
    /// Add torrent with this torrent's magnet link (the existing window).
    Add(String),
    /// Watch it now in the Dannex Player (Add torrent opens with it and plays it once it has
    /// its files, as its Watch now does).
    Watch(String),
    /// In or out of Watch later (its hash, its name, its magnet link).
    Later(String, String, String),
    /// Copy its magnet link.
    Copy(String),
    /// Open its film's page in the browser.
    Page(String),
    /// Its settings changed in the view (the crawl turned on or off, its limits).
    Set(SearchSettings),
}

/// A torrent's magnet link: its hash and name (BEP 9), no tracker (the DHT finds its peers).
pub fn magnet(hash: &Id, name: &str) -> String {
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    format!(
        "magnet:?xt=urn:btih:{}&dn={}",
        hash.hex(),
        utf8_percent_encode(name, NON_ALPHANUMERIC)
    )
}

/// What Add torrent, Watch now and Copy take for a result: its source's own link (an
/// indexer's magnet with its trackers, a .torrent's address), else its hash's magnet link.
pub fn link_of(h: &mdm_search::Hit) -> String {
    h.link.clone().unwrap_or_else(|| magnet(&h.hash, &h.name))
}

/// What a result's right-click menu asks beyond the app's commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    App(SearchCmd),
    /// Ask the DHT how many share it now.
    Check(Id),
}

/// A result's right-click menu.
/// `later`: it is in Watch later already.
pub fn entries(
    hash: &Id,
    name: &str,
    link: &str,
    playable: bool,
    later: bool,
) -> Vec<MenuEntry<Pick>> {
    use MenuEntry::{Item as I, Sep};
    let link = link.to_owned();
    vec![
        // i18n: Search: a result's right-click menu: opens Add torrent with this torrent
        I(
            "&Add torrent...",
            Pick::App(SearchCmd::Add(link.clone())),
            true,
            false,
        ),
        // i18n: Search: a result's right-click menu: plays the torrent at once in the Dannex Player without saving it (as Add torrent's Watch now)
        I(
            "&Watch now",
            Pick::App(SearchCmd::Watch(link.clone())),
            playable,
            false,
        ),
        // i18n: the list of films and torrents the person saved to watch another time (menu, ticked while it is in it)
        I(
            "Watch &later",
            Pick::App(SearchCmd::Later(hash.hex(), name.to_owned(), link.clone())),
            playable || later,
            later,
        ),
        Sep,
        I(
            "Copy magnet link",
            Pick::App(SearchCmd::Copy(link)),
            true,
            false,
        ),
        // i18n: Search: a result's right-click menu: asks the DHT now how many computers share the torrent
        I("&Check seeds now", Pick::Check(*hash), true, false),
    ]
}

/// The Search node's commands (its right-click menu): small enough to be one of the main
/// window's commands as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeCmd {
    Open,
    /// The crawl turned on or off.
    Toggle,
    Setup,
}

/// The Search node's right-click menu in the Categories tree: Open Search, and the crawl
/// turned on or off.
pub fn node_entries<C: Clone>(
    s: &SearchSettings,
    wrap: impl Fn(NodeCmd) -> C,
) -> Vec<MenuEntry<C>> {
    use MenuEntry::{Item as I, Sep};
    vec![
        // i18n: the Search node's right-click menu in the Categories tree: shows the Search
        I("&Open Search", wrap(NodeCmd::Open), true, false),
        Sep,
        // i18n: the Search node's right-click menu: DDM looks at the DHT for torrents in the background (ticked while it does)
        I(
            "&Look for torrents in the background",
            wrap(NodeCmd::Toggle),
            true,
            s.on,
        ),
        // i18n: the Search node's right-click menu: opens the Search's settings (its share of the connection, its room on the disk)
        I("Search &settings...", wrap(NodeCmd::Setup), true, false),
    ]
}
