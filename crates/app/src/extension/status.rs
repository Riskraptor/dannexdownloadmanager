//! What Test browser integration and the offer's window say about each browser, worked out from
//! what is known of it: the copies of the extension its own files name (`mdm_ipc::held`), when
//! each last reached DDM (`mdm_ipc::extension::Seen`), and the browsers on a line now
//! (`mdm_ipc::session`). Nothing here reads a file or a window: found.rs gathers, words.rs
//! says it.

use std::path::{Path, PathBuf};

use mdm_ipc::browsers::{Family, family_of, reported_name};
use mdm_ipc::capture::same_program;
use mdm_ipc::extension::Seen;
use mdm_ipc::held::{Copies, Use};
use mdm_ipc::session::Open;

use super::SAFARI;

/// A copy the browser's files can't confirm is believed for this long after it last connected.
const BELIEVED_DAYS: u64 = 30;

/// A browser and all that is known of its extension.
#[derive(Clone, Debug, Default)]
pub struct Browser {
    /// As DDM lists it ("" for the system's own, when none was found).
    pub name: String,
    /// The program that opens a page in it.
    pub program: Option<PathBuf>,
    /// The file that is, past its links (Linux: `/usr/bin/vivaldi-stable` is one).
    pub real: Option<PathBuf>,
    /// It isn't installed here: a portable copy that connected.
    pub portable: bool,
    pub copies: Copies,
    pub lines: Vec<Seen>,
    pub open: Vec<Open>,
}

impl Browser {
    pub fn family(&self) -> Family {
        family_of(&self.name, self.program.as_deref())
    }
}

/// How the extension stands in a browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// On the line to DDM now.
    Connected,
    /// There and on; it last reached DDM at `at` (seconds since 1970; 0: never).
    Added { at: u64 },
    /// There, and not running.
    Off(Use),
    /// Not there; `refused`: offered once, and turned down or removed (the browser doesn't
    /// offer it again by itself).
    Missing { refused: bool },
}

/// One copy of the extension in a browser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copy {
    /// `extension::copy_of`'s word for it ("" when unknown).
    pub kind: String,
    /// Its version ("" when unknown).
    pub version: String,
    /// The folder it is loaded from, when the browser's files say.
    pub folder: Option<PathBuf>,
    pub state: Use,
    /// In how many of the browser's profiles, when there are several.
    pub profiles: Option<(usize, usize)>,
    pub connected: bool,
    /// When it last reached DDM (seconds since 1970; 0: never, or not known).
    pub at: u64,
}

/// The one thing to do next in a browser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// Nothing: it works.
    Nothing,
    /// Open this page in it, which adds the extension.
    Add(String),
    /// The same page, for the store's copy in place of one that never updates itself.
    GetStores(String),
    /// Open this page in it, which turns the extension on.
    TurnOn(String),
    /// Open this file in it: the browser asks, and updates the extension.
    Update(String),
    /// Safari's steps.
    Safari,
    /// The tutorial, when there is no page to add it from.
    Guide,
    /// The help page's section.
    Help(&'static str),
}

/// A browser's row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub program: Option<PathBuf>,
    pub portable: bool,
    pub state: State,
    /// The copy that state is about.
    pub main: Option<Copy>,
    /// Another one beside it: one is enough.
    pub other: Option<Copy>,
    /// The extension is older than DDM.
    pub behind: bool,
    pub next: Next,
}

impl Row {
    /// The extension is there and may reach DDM.
    pub fn has_it(&self) -> bool {
        matches!(self.state, State::Connected | State::Added { .. })
    }

    /// It has reached DDM from there at least once.
    pub fn reached(&self) -> bool {
        match self.state {
            State::Connected => true,
            State::Added { at } => at > 0,
            _ => false,
        }
    }
}

/// The pages the extension comes from ([`Pages::own`]; a test's own).
#[derive(Clone, Debug, Default)]
pub struct Pages {
    pub store: Option<String>,
    pub firefox: Option<String>,
    /// Firefox's file itself, the newest.
    pub firefox_file: Option<String>,
}

impl Pages {
    pub fn own() -> Pages {
        Pages {
            store: mdm_ipc::extension::store_page(),
            firefox: mdm_ipc::extension::firefox_page().map(str::to_owned),
            firefox_file: mdm_ipc::extension::firefox_file(),
        }
    }
}

// ---- which browser a line is from ------------------------------------------------------------

/// Whether the program `running` (what started the native host) belongs to the browser installed
/// as `installed`: the same file, or one in its folder (`launcher.exe` starts Opera's own; on
/// Linux `/usr/bin/google-chrome` is a link to a script beside the program).
fn same_install(installed: &Path, running: &Path) -> bool {
    if same_program(installed, running) {
        return true;
    }
    let Some(dir) = installed.parent().filter(|d| !shared_folder(d)) else {
        return false;
    };
    let name = |p: &Path| {
        p.file_name()
            .map(|f| f.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    };
    // Windows: a folder of several portable browsers has each in a folder of its own.
    let one_of_its =
        !cfg!(windows) || name(installed) == name(running) || name(installed) == "launcher.exe";
    one_of_its
        && running
            .ancestors()
            .skip(1)
            .any(|above| same_program(dir, above))
}

/// A folder many programs share: being in it says nothing.
fn shared_folder(dir: &Path) -> bool {
    let name = dir
        .file_name()
        .map(|f| f.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(
        name.as_str(),
        "" | "bin" | "sbin" | "games" | "windowsapps" | "applications"
    )
}

/// Whether a program's path says nothing about which browser installed it is: started through a
/// script in a shared folder (Linux), or the Microsoft Store's (its alias elsewhere).
fn by_name_only(program: &Path) -> bool {
    cfg!(unix)
        || program
            .components()
            .any(|c| c.as_os_str().eq_ignore_ascii_case("WindowsApps"))
}

/// Which of `browsers` the extension that gave `reported` and `program` is in.
fn owner(browsers: &[Browser], reported: &str, program: &str) -> Option<usize> {
    let running = Path::new(program);
    if !program.is_empty() {
        let same = |b: &Browser| {
            [&b.program, &b.real]
                .into_iter()
                .flatten()
                .any(|p| same_install(p, running))
        };
        if let Some(i) = browsers.iter().position(same) {
            return Some(i);
        }
        if !by_name_only(running) {
            return None;
        }
    }
    browsers
        .iter()
        .position(|b| b.name == reported)
        .or_else(|| {
            browsers
                .iter()
                .position(|b| !b.portable && reported_name(&b.name) == reported)
        })
}

/// Every browser with what is known of it: those `installed`, each with the lines and the open
/// ones that are its, then the browsers that connected and aren't installed (a portable one
/// whose program is still `there`, or one that doesn't say its program and connected lately).
pub fn browsers(
    installed: Vec<Browser>,
    lines: Vec<Seen>,
    open: Vec<Open>,
    today: u64,
    there: impl Fn(&Path) -> bool,
) -> Vec<Browser> {
    let mut out = installed;
    let mut place = |reported: &str, program: &str, live: bool, day: u64| -> Option<usize> {
        if let Some(i) = owner(&out, reported, program) {
            return Some(i);
        }
        let path = (!program.is_empty()).then(|| PathBuf::from(program));
        let still = match &path {
            Some(p) => there(p),
            None => !reported.is_empty() && day + BELIEVED_DAYS >= today,
        };
        if !live && !still {
            return None;
        }
        let name = mdm_ipc::browsers::windows_named(program).unwrap_or(reported);
        out.push(Browser {
            name: name.to_owned(),
            program: path,
            portable: !program.is_empty(),
            ..Browser::default()
        });
        Some(out.len() - 1)
    };
    let live: Vec<_> = open
        .into_iter()
        .map(|o| (place(&o.browser, &o.program, true, today), o))
        .collect();
    let seen: Vec<_> = lines
        .into_iter()
        .map(|s| (place(&s.browser, &s.program, false, s.day), s))
        .collect();
    for (i, o) in live {
        if let Some(b) = i.and_then(|i| out.get_mut(i)) {
            b.open.push(o);
        }
    }
    for (i, s) in seen {
        if let Some(b) = i.and_then(|i| out.get_mut(i)) {
            b.lines.push(s);
        }
    }
    out
}

// ---- one browser's row -----------------------------------------------------------------------

/// The copies in a browser, the one that counts first.
fn copies(b: &Browser) -> Vec<Copy> {
    let total = b.copies.profiles;
    let mut out: Vec<Copy> = b
        .copies
        .held
        .iter()
        .map(|h| Copy {
            kind: h.copy.to_owned(),
            version: h.version.clone(),
            folder: h.folder.clone(),
            state: h.state,
            profiles: (total > 1).then_some((h.profiles, total)),
            connected: false,
            at: 0,
        })
        .collect();
    let connected = |kind: &str, version: &str| Copy {
        kind: kind.to_owned(),
        version: version.to_owned(),
        folder: None,
        state: Use::On,
        profiles: None,
        connected: false,
        at: 0,
    };
    // The browser's files don't answer for it all: what connected lately is believed.
    if !b.copies.complete() {
        let newest = b.lines.iter().map(|s| s.day).max().unwrap_or(0);
        for s in &b.lines {
            if s.day + BELIEVED_DAYS >= newest && !out.iter().any(|c| c.kind == s.copy) {
                out.push(connected(&s.copy, &s.version));
            }
        }
    }
    // On the line now: there and on, whatever the files say (they are written a little later,
    // and Firefox's leave out an add-on loaded for the session).
    for o in &b.open {
        let known = out
            .iter()
            .position(|c| c.kind == o.copy && c.state == Use::On)
            .or_else(|| out.iter().position(|c| c.kind == o.copy));
        let c = match known {
            Some(i) => &mut out[i],
            None => {
                out.push(connected(&o.copy, &o.version));
                out.last_mut().expect("just pushed")
            }
        };
        c.connected = true;
        c.state = Use::On;
        if !o.version.is_empty() {
            c.version.clone_from(&o.version);
        }
    }
    for c in out.iter_mut().filter(|c| c.state == Use::On) {
        let last = b
            .lines
            .iter()
            .filter(|s| s.copy == c.kind)
            .max_by_key(|s| (s.day, s.at));
        if let Some(s) = last {
            c.at = if s.at > 0 { s.at } else { s.day * 86_400 };
            // A folder's files are newer than what the browser runs until it is started again.
            if c.kind == "unpacked" && !c.connected && !s.version.is_empty() {
                c.version.clone_from(&s.version);
            }
        }
    }
    out.sort_by_key(|c| {
        (
            !c.connected,
            c.state != Use::On,
            c.kind == "unpacked",
            std::cmp::Reverse(c.at),
        )
    });
    out
}

/// Whether the extension's `version` is older than DDM's `app`: by their first two numbers, as
/// the extension itself says it (a store's review may lag by a few days, and every pair works).
fn behind(version: &str, app: &str) -> bool {
    let two = |v: &str| -> Option<(u64, u64)> {
        let mut n = v.split('.').map(|p| p.parse::<u64>().ok());
        Some((n.next()??, n.next()??))
    };
    matches!((two(version), two(app)), (Some(v), Some(a)) if v < a)
}

/// `b`'s row, beside DDM's own version `app`.
pub fn row(b: &Browser, pages: &Pages, app: &str) -> Row {
    let mut copies = copies(b).into_iter();
    let main = copies.next();
    // Another profile's, switched off, is the same copy: only another one is said.
    let other = copies.find(|c| {
        main.as_ref()
            .is_some_and(|m| c.kind != m.kind || c.folder != m.folder)
    });
    let state = match &main {
        None => State::Missing {
            refused: b.copies.refused,
        },
        Some(c) if c.connected => State::Connected,
        Some(c) if c.state == Use::On => State::Added { at: c.at },
        Some(c) => State::Off(c.state),
    };
    let behind = main
        .as_ref()
        .is_some_and(|c| c.state == Use::On && behind(&c.version, app));
    let next = next(b, state, main.as_ref(), other.as_ref(), behind, pages);
    Row {
        name: b.name.clone(),
        program: b.program.clone(),
        portable: b.portable,
        state,
        main,
        other,
        behind,
        next,
    }
}

/// The one thing to do next.
fn next(
    b: &Browser,
    state: State,
    main: Option<&Copy>,
    other: Option<&Copy>,
    behind: bool,
    pages: &Pages,
) -> Next {
    let gecko = b.family() == Family::Gecko;
    let page = if gecko { &pages.firefox } else { &pages.store }.clone();
    let unpacked = main.is_some_and(|c| c.kind == "unpacked");
    let get = |then: fn(String) -> Next| page.clone().map_or(Next::Guide, then);
    if b.name == SAFARI {
        return match state {
            State::Connected | State::Added { .. } => Next::Nothing,
            State::Off(_) | State::Missing { .. } => Next::Safari,
        };
    }
    match state {
        State::Missing { .. } => get(Next::Add),
        // Loaded from a folder: the store's copy needs no folder and no developer mode.
        State::Off(Use::Blocked) if !unpacked => Next::Help("blocked"),
        State::Off(_) if unpacked => get(Next::GetStores),
        State::Off(_) => get(Next::TurnOn),
        State::Connected | State::Added { .. } => {
            if other.is_some_and(|c| c.state == Use::On) {
                Next::Help("two-copies")
            } else if unpacked {
                // It never updates itself.
                page.map_or(Next::Nothing, Next::GetStores)
            } else if !behind {
                Next::Nothing
            } else if gecko {
                pages
                    .firefox_file
                    .clone()
                    .map_or(Next::Help("extension-behind"), Next::Update)
            } else {
                Next::Help("extension-behind")
            }
        }
    }
}

/// The browsers installed, by name (a portable one comes and goes with its drive).
pub fn names(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .filter(|r| !r.portable && !r.name.is_empty())
        .map(|r| r.name.clone())
        .collect()
}

/// Whether a browser was installed since `known` were noted, and hasn't the extension. Nothing
/// noted yet (the first start of a version that notes them): none is new.
pub fn new_browser(known: &[String], rows: &[Row]) -> bool {
    !known.is_empty()
        && rows.iter().any(|r| {
            !r.portable
                && !r.name.is_empty()
                && matches!(r.state, State::Missing { refused: false })
                && !known.contains(&r.name)
        })
}

#[cfg(test)]
mod tests;
