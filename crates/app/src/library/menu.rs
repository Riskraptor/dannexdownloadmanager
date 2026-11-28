//! What the Library asks the app to do (`LibCmd`), and its right-click menus: a file's (Play,
//! Play from the start, Mark as watched or unwatched, Remove from Continue watching, Open
//! folder), a show's or album's, and the Library node's in the Categories tree (its Continue
//! watching, one click away from anywhere).

use crate::chrome::MenuEntry;

use super::shelves::Snapshot;
use super::words;

/// A command of the Library's (files by their media id).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibCmd {
    /// Play it from where it was left, with what follows it (its show's episodes, its album).
    Play(u64),
    /// Play it from its start (its place forgotten first).
    StartOver(u64),
    /// Mark it watched (true) or not.
    Watched(u64, bool),
    /// Remove it from Continue watching (its place forgotten).
    Forget(u64),
    /// Show it in its folder.
    Folder(u64),
    /// Show the Library (the tree node's menu).
    Open,
}

/// What a right-click was on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// A file (its media id).
    File(u64),
    /// A show's or album's tile: what it plays (its next episode, its first track).
    Group(u64),
}

/// The right-click menu of `target`.
pub fn entries(snap: &Snapshot, target: Target) -> Vec<MenuEntry<LibCmd>> {
    use MenuEntry::{Item as I, Sep};
    match target {
        Target::Group(id) => vec![
            I("&Play", LibCmd::Play(id), true, false),
            Sep,
            I("Open &folder", LibCmd::Folder(id), true, false),
        ],
        Target::File(id) => {
            let Some(m) = snap.get(id) else {
                return Vec::new();
            };
            let placed = snap.place(m).is_some();
            let mut e = vec![I("&Play", LibCmd::Play(id), true, false)];
            if placed {
                // i18n: Library right-click: plays the video from its beginning, not where it was left
                e.push(I(
                    "Play from the &start",
                    LibCmd::StartOver(id),
                    true,
                    false,
                ));
            }
            e.push(Sep);
            if snap.watched(m) {
                // i18n: Library right-click: the video no longer counts as played to its end
                e.push(I(
                    "Mark as &unwatched",
                    LibCmd::Watched(id, false),
                    true,
                    false,
                ));
            } else {
                // i18n: Library right-click: the video counts as played to its end (it leaves Continue watching)
                e.push(I(
                    "Mark as &watched",
                    LibCmd::Watched(id, true),
                    true,
                    false,
                ));
            }
            if placed {
                // i18n: Library right-click: takes the video off the Continue watching shelf (it plays from its start next time)
                e.push(I(
                    "&Remove from Continue watching",
                    LibCmd::Forget(id),
                    true,
                    false,
                ));
            }
            e.push(Sep);
            e.push(I("Open &folder", LibCmd::Folder(id), true, false));
            e
        }
    }
}

/// How many Continue watching entries the Library node's menu lists.
const NODE_RESUME: usize = 5;

/// The Library node's right-click menu: its Continue watching (each "Title · S01E02 · 23 min
/// left"), then Open Library; `wrap` makes each an app command.
pub fn node_entries<C: Clone>(snap: &Snapshot, wrap: impl Fn(LibCmd) -> C) -> Vec<MenuEntry<C>> {
    use MenuEntry::{Item as I, Sep};
    let mut e: Vec<MenuEntry<C>> = snap
        .shelves
        .resume
        .iter()
        .take(NODE_RESUME)
        .map(|&i| {
            let m = &snap.media[i];
            let line = format!("{} \u{00b7} {}", m.title(), words::subtitle(snap, m, None));
            I(
                crate::chrome::label(&line.replace('&', "&&")),
                wrap(LibCmd::Play(m.id)),
                true,
                false,
            )
        })
        .collect();
    if !e.is_empty() {
        e.push(Sep);
    }
    // i18n: the Library node's right-click menu in the Categories tree: shows the Library
    e.push(I("&Open Library", wrap(LibCmd::Open), true, false));
    e
}
