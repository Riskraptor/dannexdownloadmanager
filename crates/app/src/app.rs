//! The main window (notes/ui-spec/main-window.md): menu bar, toolbar, Categories tree and the
//! download list at IDM 6.42's measured positions, plus the download actions behind them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use base64::Engine as _;
use egui::{Pos2, Ui, pos2};
use mdm_engine::state::state_path;
use mdm_engine::{Destination, Download, Options};
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};

use crate::chrome::{
    self, IconKey, MenuBarEvent, MenuEntry, MenuKind, PopupResult, ShellIcons, ToolbarEvent,
    TreeEvent, TreeRow,
};
use crate::dialogs::{self, AddUrl, Complete, FileInfo, Outcome, Start};
use crate::icons::Icon;
use crate::leftovers;
use crate::list;
use crate::model::{self, Category, Item, Live, Status};
use crate::progress::{self, Progress};
use crate::queue::{self, Member, Queue};
use crate::settings::Settings;
use crate::store;
use crate::winui;
use mdm_ipc as ipc;

#[path = "player/mod.rs"]
pub(crate) mod player;
/// Site grabber's part of the main window (its projects in the tree, the wizard, the files added).
mod sitegrab;

// The window's state, what runs at every frame, and what it does as it closes.
mod at_start;
mod closing;
mod desk;
mod frame;
mod state;
// The main window drawn: the list, the Categories tree, the menus and their commands.
mod carry_cmds;
mod commands;
mod list_view;
mod menus;
mod paint;
mod panes;
mod tree;
mod view_menu;
// File downloads: added, checked for duplicates, started, limited, moved, renamed, removed.
mod disk;
mod downloads;
mod duplicates;
mod moves;
mod removal;
mod renames;
mod row_drag;
mod speed;
// Videos and galleries, torrents and their feeds.
/// eD2k links and downloads (crate::ed2k).
mod ed2k_cmds;
/// The Library's side of the main window (crate::library).
mod library_cmds;
// The Movies page (movies/).
/// Whole playlists and channels (crate::lists).
mod lists_cmds;
mod movies_cmds;
/// The Dannex Player's side of the main window.
mod player_cmds;
mod player_remote;
mod player_web;
mod post_cmds;
mod rss_feeds;
/// Torrent search's side of the main window (crate::search).
mod search_cmds;
/// Find subtitles: the list's right-click, D in the player.
mod subfind_cmds;
mod subs;
mod torrent_cache;
mod torrent_cmds;
mod torrent_help;
mod torrent_share;
mod video_cmds;
mod video_direct;
mod video_titles;
// After a download: Convert to, Send to (crate::after).
mod after_cmds;
// The windows and their answers, what comes in from outside, queues, the tray and the watches.
mod answers;
mod beside;
// The browsers' open lines: Options' rules pushed to them, and DDM's quitting told.
mod browser_link;
mod clipboard_links;
mod file_answer;
mod phone_files;
mod phone_transfers;
mod phones_view;
pub(crate) use self::phone_files::writable as phone_folder_writable;
pub(crate) use self::phone_files::{ASK as PHONE_ASK, PER_PHONE as PHONE_PER_PHONE};
mod drive_player;
mod grab_magnets;
mod import_export;
mod incoming;
mod lan_boost;
mod lengths;
mod list_pane;
mod network;
mod networks;
mod open_tabs;
mod options_apply;
// Dannex for Android's card (its QR code) in the main window's corner.
mod phone_card;
mod queues;
mod refresh_card;
mod refreshing;
// The safety checks of finished downloads and the warning before Open (crate::safety).
mod safety;
mod settings_file;
mod show_key;
mod small_window;
#[cfg(test)]
mod tests;
mod tray_icon;
mod watch;
mod watch_cmds;
mod when_done;
mod why_slow;
mod windows;
mod zip_cmds;

// The types and helpers the modules share: each module takes them, and this module's imports,
// with `use super::*`.
use self::beside::*;
use self::carry_cmds::can_be_packed;
use self::commands::*;
use self::desk::*;
use self::disk::*;
use self::downloads::*;
use self::drive_player::*;
use self::duplicates::*;
use self::import_export::*;
use self::incoming::*;
use self::list_view::*;
use self::lists_cmds::*;
use self::menus::*;
use self::moves::*;
use self::network::*;
use self::options_apply::*;
use self::post_cmds::*;
use self::removal::*;
use self::renames::*;
use self::rss_feeds::*;
use self::subs::*;
use self::torrent_cmds::*;
use self::tray_icon::*;
use self::tree::*;
use self::video_cmds::*;
use self::view_menu::*;
use self::windows::*;

// What the rest of the app uses.
pub(crate) use self::clipboard_links::ClipAsk;
pub(crate) use self::downloads::{RequestParts, mark_hook};
pub(crate) use self::grab_magnets::Magnets;
pub(crate) use self::lengths::{Lengths, played};
pub(crate) use self::row_drag::{DraggedOut, RowDrag};
pub(crate) use self::state::App;

/// A node of the Categories tree, what the list shows (saved: the last one comes back).
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) enum View {
    All,
    Cat(Category),
    Unfinished(Option<Category>),
    Finished(Option<Category>),
    /// A queue (index into `App::queues`).
    Queue(usize),
    /// A Site grabber project's downloads (its id, app/sitegrab.rs); never saved
    /// (`remember_layout`).
    Grabber(u64),
    /// The Library (crate::library) in the list's place; never saved (`remember_layout`: a DDM
    /// from before it couldn't read the settings).
    Library,
    /// The Movies page (crate::movies) in the list's place; never saved, as the Library.
    Movies,
    /// Torrent search (crate::search) in the list's place; never saved, as the Library.
    Search,
    /// Files between the paired phones and this computer (app/phones_view.rs) in the list's
    /// place; never saved, as the Library.
    Phones,
}
