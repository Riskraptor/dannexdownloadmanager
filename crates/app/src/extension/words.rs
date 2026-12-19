//! A browser's row in words: how the extension stands there, which copy it is, and its button.

use mdm_ipc::held::Use;

use super::status::{Copy, Next, Row, State};
use crate::i18n::{fmt, isolate, ltr, t};

/// How a row's state is marked: it works, it can work once the browser is opened, it needs the
/// person, or the extension simply isn't there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Good,
    Quiet,
    Needs,
    Absent,
}

/// What a row says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub name: String,
    pub mark: Mark,
    pub state: String,
    /// Below it, each a sentence or two.
    pub more: Vec<String>,
    /// Its button, in English (the button translates it).
    pub button: Option<&'static str>,
}

/// `r` in words; `when` writes a time (seconds since 1970).
pub fn said(r: &Row, when: impl Fn(u64) -> String) -> Said {
    let (mark, state) = state(r, when);
    Said {
        name: if r.name.is_empty() {
            // i18n: a row of the browser extension's window when no browser was found by name
            t("Your browser").to_owned()
        } else {
            isolate(&r.name)
        },
        mark,
        state,
        more: more(r),
        button: button(&r.next),
    }
}

fn state(r: &Row, when: impl Fn(u64) -> String) -> (Mark, String) {
    let (mark, text) = match r.state {
        // i18n: a browser's row in Test browser integration: its extension is connected to DDM at this moment
        State::Connected => (Mark::Good, t("Connected now")),
        State::Added { at: 0 } => (
            Mark::Quiet,
            // i18n: a browser's row in Test browser integration: the extension is there, and hasn't reached DDM yet
            t("Added, not connected yet"),
        ),
        State::Added { at } => {
            return (
                Mark::Good,
                fmt(
                    // i18n: a browser's row in Test browser integration: the extension is there; {when} = the date and time it last reached DDM (the browser may be closed)
                    t("Added, last connected {when}"),
                    &[("when", &when(at))],
                ),
            );
        }
        State::Off(Use::Waiting) => (
            Mark::Needs,
            // i18n: a browser's row in Test browser integration: the browser itself asks whether to turn the extension on, and the person hasn't answered
            t("Waiting for your answer in this browser"),
        ),
        State::Off(Use::DeveloperMode) => (
            Mark::Needs,
            // i18n: a browser's row in Test browser integration: the extension was loaded from a folder, which the browser runs only with its "developer mode" on
            t("Off, because this browser's developer mode is off"),
        ),
        State::Off(Use::FolderGone) => (
            Mark::Needs,
            // i18n: a browser's row in Test browser integration: the extension was loaded from a folder, and that folder was deleted or moved
            t("Not running: its folder is gone"),
        ),
        State::Off(Use::Blocked) => (
            Mark::Needs,
            // i18n: a browser's row in Test browser integration: the browser turned the extension off by itself (a rule of the company's, a damaged file)
            t("Turned off by the browser itself"),
        ),
        // i18n: a browser's row in Test browser integration: the person turned the extension off there
        State::Off(_) => (Mark::Needs, t("Turned off in this browser")),
        // i18n: a browser's row in Test browser integration: the extension isn't in this browser
        State::Missing { .. } => (Mark::Absent, t("Not added")),
    };
    (mark, text.to_owned())
}

fn more(r: &Row) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(c) = &r.main
        && let Some(line) = copy(c)
    {
        out.push(line);
    }
    if r.portable
        && let Some(p) = &r.program
    {
        out.push(ltr(&p.display().to_string()));
    }
    if let Some(c) = r.other.as_ref().and_then(copy) {
        out.push(fmt(
            // i18n: a browser's row in Test browser integration: a second copy of the extension in the same browser; {copy} = "Version 2.5.0, loaded from C:\…"
            t("Another copy too: {copy}. One is enough."),
            &[("copy", &c)],
        ));
    }
    let hint = match (r.state, &r.next) {
        (State::Missing { refused: true }, _) => {
            // i18n: a browser's row in Test browser integration: this browser offered the extension at its start and the person turned it down, or removed it
            t("It was turned down or removed there, so the browser won't offer it again by itself.")
        }
        (State::Added { at: 0 }, Next::Nothing) => {
            // i18n: a browser's row in Test browser integration, beside "Added, not connected yet"
            t("Open this browser once: the extension connects by itself.")
        }
        (State::Connected | State::Added { .. }, Next::GetStores(_)) => {
            // i18n: a browser's row in Test browser integration: the extension was loaded from a folder; "the store" is the browser's extension store
            t("This copy doesn't update by itself. The store's does.")
        }
        (_, Next::Help("extension-behind")) => {
            // i18n: a browser's row in Test browser integration: the extension is older than DDM
            t("DDM is newer. The browser updates the extension by itself within a few hours.")
        }
        (_, Next::Update(_)) => {
            // i18n: a browser's row in Test browser integration: the extension is older than DDM (Firefox)
            t("DDM is newer. Updating the extension takes a click.")
        }
        _ => "",
    };
    if !hint.is_empty() {
        out.push(hint.to_owned());
    }
    out
}

/// Which copy, in a line.
fn copy(c: &Copy) -> Option<String> {
    let store = match c.kind.as_str() {
        "store" => "Chrome Web Store",
        "edge-store" => "Microsoft Edge Add-ons",
        "opera-store" => "Opera add-ons",
        _ => "",
    };
    let folder = c
        .folder
        .as_deref()
        .map(|f| ltr(&f.display().to_string()))
        .unwrap_or_default();
    let version = ltr(&c.version);
    let text = match (c.version.is_empty(), c.kind.as_str()) {
        (true, "unpacked") if !folder.is_empty() => {
            // i18n: which copy of the extension a browser has; {folder} = the folder it was loaded from
            t("Loaded from {folder}")
        }
        (true, _) => return None,
        (false, "unpacked") if !folder.is_empty() => {
            // i18n: which copy of the extension a browser has; {version} = its version number, {folder} = the folder it was loaded from (Load unpacked)
            t("Version {version}, loaded from {folder}")
        }
        (false, "unpacked") => {
            // i18n: which copy of the extension a browser has; {version} = its version number; it was loaded from a folder (Load unpacked), which one isn't known
            t("Version {version}, loaded from a folder")
        }
        (false, _) if !store.is_empty() => {
            // i18n: which copy of the extension a browser has; {version} = its version number, {store} = a store's name ("Chrome Web Store")
            t("Version {version}, from {store}")
        }
        // i18n: which copy of the extension a browser has; {version} = its version number
        (false, _) => t("Version {version}"),
    };
    let line = fmt(
        text,
        &[
            ("version", &version),
            ("folder", &folder),
            ("store", &isolate(store)),
        ],
    );
    Some(match c.profiles {
        Some((n, total)) if n < total => fmt(
            // i18n: {copy} = which copy of the extension a browser has ("Version 2.5.0, from Chrome Web Store"); it is in {n} of the browser's {total} user profiles
            t("{copy} (in {n} of {total} profiles)"),
            &[
                ("copy", &line),
                ("n", &n.to_string()),
                ("total", &total.to_string()),
            ],
        ),
        _ => line,
    })
}

fn button(next: &Next) -> Option<&'static str> {
    Some(match next {
        Next::Nothing => return None,
        // i18n: button in the browser extension's window: open the extension's page in that browser
        Next::Add(_) => crate::i18n::mark("Add the extension"),
        // i18n: button beside a browser whose extension was loaded from a folder: open the browser's extension store, to add the copy that updates itself
        Next::GetStores(_) => crate::i18n::mark("Get it from the store"),
        // i18n: button beside a browser where the extension is off: open the extension's page in that browser, which turns it on
        Next::TurnOn(_) => crate::i18n::mark("Turn it on"),
        // i18n: button beside a browser whose extension is older than DDM (Firefox): open the newest version in it
        Next::Update(_) => crate::i18n::mark("Update the extension"),
        // i18n: button in the browser extension's window, on Safari's row: open the steps that turn the extension on
        Next::Safari => crate::i18n::mark("How to Add"),
        // i18n: button in the browser extension's window: open the tutorial that adds the extension
        Next::Guide => crate::i18n::mark("Show me how"),
        // i18n: button beside a browser whose extension needs something done: open the help page's section for it
        Next::Help(_) => crate::i18n::mark("What to do"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn row(state: State, main: Option<Copy>, next: Next) -> Row {
        Row {
            name: "Google Chrome".into(),
            program: None,
            portable: false,
            state,
            main,
            other: None,
            behind: false,
            next,
        }
    }

    fn copy_of(kind: &str, folder: Option<&str>) -> Copy {
        Copy {
            kind: kind.into(),
            version: "2.5.0".into(),
            folder: folder.map(PathBuf::from),
            state: Use::On,
            profiles: None,
            connected: false,
            at: 0,
        }
    }

    /// Without the marks that keep a path or a version's direction.
    fn plain(s: &str) -> String {
        s.chars()
            .filter(|c| !matches!(c, '\u{2066}'..='\u{2069}'))
            .collect()
    }

    fn words(r: &Row) -> (Mark, String, Vec<String>) {
        let s = said(r, |at| format!("<{at}>"));
        (
            s.mark,
            plain(&s.state),
            s.more.iter().map(|m| plain(m)).collect(),
        )
    }

    /// The tick is for what works; what has a copy that doesn't run never gets one.
    #[test]
    fn the_mark_says_whether_it_works() {
        let mark = |state| words(&row(state, None, Next::Nothing)).0;
        assert_eq!(mark(State::Connected), Mark::Good);
        assert_eq!(mark(State::Added { at: 5 }), Mark::Good);
        assert_eq!(mark(State::Added { at: 0 }), Mark::Quiet);
        assert_eq!(mark(State::Missing { refused: false }), Mark::Absent);
        for off in [
            Use::TurnedOff,
            Use::Waiting,
            Use::DeveloperMode,
            Use::FolderGone,
            Use::Blocked,
        ] {
            assert_eq!(mark(State::Off(off)), Mark::Needs);
        }
    }

    #[test]
    fn rows_in_words() {
        let store = Some(copy_of("store", None));
        let (_, state, more) = words(&row(State::Added { at: 7 }, store, Next::Nothing));
        assert_eq!(state, "Added, last connected <7>");
        assert_eq!(more, ["Version 2.5.0, from Chrome Web Store"]);
        // Which folder, and in how many profiles.
        let mut c = copy_of("unpacked", Some("/ddm/chromium"));
        c.profiles = Some((1, 3));
        let r = row(
            State::Connected,
            Some(c),
            Next::GetStores("https://x.test".into()),
        );
        let (_, _, more) = words(&r);
        assert_eq!(
            more,
            [
                "Version 2.5.0, loaded from /ddm/chromium (in 1 of 3 profiles)",
                "This copy doesn't update by itself. The store's does."
            ]
        );
        assert_eq!(
            said(&r, |_| String::new()).button,
            Some("Get it from the store")
        );
        // Two copies.
        let mut r = row(
            State::Connected,
            Some(copy_of("store", None)),
            Next::Help("two-copies"),
        );
        r.other = Some(copy_of("unpacked", None));
        let (_, _, more) = words(&r);
        assert_eq!(
            more[1],
            "Another copy too: Version 2.5.0, loaded from a folder. One is enough."
        );
        // A portable browser says where it is.
        r.portable = true;
        r.program = Some("/media/usb/chrome".into());
        assert!(words(&r).2.contains(&"/media/usb/chrome".to_owned()));
        // Turned down: why it isn't offered again.
        let r = row(
            State::Missing { refused: true },
            None,
            Next::Add("https://x.test".into()),
        );
        let (_, state, more) = words(&r);
        assert_eq!((state.as_str(), more.len()), ("Not added", 1));
        assert!(row(State::Connected, None, Next::Nothing).has_it());
        // Added, and the browser not opened since: nothing comes from it yet.
        let waits = row(State::Added { at: 0 }, None, Next::Nothing);
        assert!(waits.has_it() && !waits.reached());
        assert!(row(State::Added { at: 7 }, None, Next::Nothing).reached());
    }
}
