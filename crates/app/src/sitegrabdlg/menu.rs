//! What the rest of the app shows of the grabber: the Categories tree's node and a project's
//! right-click menu, the empty list's words, the question before a project is deleted.

use super::*;

/// The Categories tree's node of the projects.
pub fn tree_label() -> &'static str {
    // i18n: the Categories tree's node that lists the Site grabber's projects
    "Grabber projects"
}

/// A project's name in the Categories tree and the Tasks menu while it explores its site.
pub fn exploring_label(name: &str) -> String {
    crate::i18n::fmt(
        // i18n: a grabber project in the Categories tree and the Tasks menu while it explores its site; {name} is the project's name
        crate::i18n::t("{name} (exploring)"),
        &[("name", &crate::i18n::isolate(name))],
    )
}

/// What a download added by the grabber says it came from ("Added {source}").
pub fn added_by() -> &'static str {
    // i18n: a download's log: "Added by Site grabber"
    crate::i18n::mark("by Site grabber")
}

/// What a project's right-click menu offers.
pub struct MenuState {
    /// It is exploring its site.
    pub running: bool,
    /// Its last run stopped early and can go on.
    pub can_continue: bool,
    /// Its pages are made to work offline.
    pub offline: bool,
    /// Its offline copy's start page is downloaded.
    pub copy_ready: bool,
}

/// A project's right-click command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAct {
    Open,
    Continue,
    Run,
    Edit,
    OpenCopy,
    Delete,
}

/// A project's right-click menu in the Categories tree; `cmd` makes each command for it.
pub fn project_menu<C>(cmd: impl Fn(MenuAct) -> C, s: MenuState) -> Vec<MenuEntry<C>> {
    use MenuAct as A;
    use MenuEntry::{Item as I, Sep};
    let mut menu = vec![
        // i18n: right-click on a grabber project: its window (its exploring, or the files it found)
        I("Open", cmd(A::Open), true, false),
        // i18n: right-click on a grabber project: explore further, from where its last run stopped
        I(
            "Continue exploring",
            cmd(A::Continue),
            s.can_continue,
            false,
        ),
        // i18n: right-click on a grabber project: explore its site again with its settings
        I("Run again", cmd(A::Run), !s.running, false),
        // i18n: right-click on a grabber project: open its settings in Site grabber
        I("Edit...", cmd(A::Edit), !s.running, false),
    ];
    if s.offline {
        // i18n: right-click on a grabber project whose pages work offline: open its saved start page in the browser
        menu.push(I(
            "Open offline copy",
            cmd(A::OpenCopy),
            s.copy_ready,
            false,
        ));
    }
    menu.push(Sep);
    // i18n: right-click on a grabber project: delete the project (its downloads stay)
    menu.push(I("Delete", cmd(A::Delete), true, false));
    menu
}

/// A project's node when none of its files is downloaded yet (or none is left): the empty
/// list's title, its reason, and its link (which opens the project).
pub fn empty_project(running: bool) -> (&'static str, &'static str, &'static str) {
    (
        // i18n: title in the empty download list of a grabber project's node
        "Nothing downloaded from this project yet",
        if running {
            // i18n: in the empty download list of a grabber project's node, while it explores its site
            "It is exploring its site now. Open it to see how far it is."
        } else {
            // i18n: in the empty download list of a grabber project's node
            "Open the project to see the files it found and download them."
        },
        // i18n: link in the empty download list of a grabber project's node: opens the project's window
        "Open the project",
    )
}

/// An empty list (All Downloads, a category) while a grabber project keeps its downloads under
/// its own node: the title, the reason, and the link that shows them.
pub fn empty_apart() -> (&'static str, &'static str, &'static str) {
    (
        // i18n: title in the empty download list (All Downloads or a category) while Site grabber projects keep their downloads apart
        "No downloads here",
        // i18n: in the empty download list, under its title, while Site grabber projects keep their downloads apart
        "Site grabber's downloads show under Grabber projects, in the Categories pane.",
        // i18n: link in the empty download list: shows the latest grabber project's downloads
        "Show the grabber's downloads",
    )
}

/// The question before a project is deleted.
pub fn delete_question(name: &str) -> Confirm {
    let text = crate::i18n::fmt(
        // i18n: asked before a grabber project is deleted; {name} is its name
        crate::i18n::t(
            "Delete the grabber project \"{name}\"? The files it downloaded stay in the list and on the disk.",
        ),
        &[("name", &crate::i18n::isolate(name))],
    );
    // i18n: title of the question asked before a grabber project is deleted
    Confirm::new(crate::i18n::mark("Delete grabber project"), text)
}
