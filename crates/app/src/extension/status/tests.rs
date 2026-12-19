use super::*;
use mdm_ipc::held::Held;

const TODAY: u64 = 20_806;
const APP: &str = "2.5.0";

fn pages() -> Pages {
    Pages {
        store: Some("https://store.test/ddm".into()),
        firefox: Some("https://addons.test/ddm".into()),
        firefox_file: Some("https://addons.test/latest.xpi".into()),
    }
}
fn store() -> String {
    pages().store.unwrap()
}

fn installed(name: &str, program: &str) -> Browser {
    Browser {
        name: name.into(),
        program: Some(program.into()),
        ..Browser::default()
    }
}

fn held(copy: &'static str, version: &str, state: Use) -> Held {
    Held {
        copy,
        version: version.into(),
        folder: (copy == "unpacked").then(|| PathBuf::from("/ddm/extension/chromium")),
        state,
        profiles: 1,
    }
}

/// `b` whose files were read, in full, and name these copies.
fn with(mut b: Browser, copies: &[Held]) -> Browser {
    b.copies = Copies {
        profiles: 1,
        held: copies.to_vec(),
        ..Copies::default()
    };
    b
}

fn line(browser: &str, copy: &str, version: &str, day: u64, program: &str) -> Seen {
    Seen {
        browser: browser.into(),
        version: version.into(),
        copy: copy.into(),
        day,
        at: day * 86_400 + 60,
        program: program.into(),
    }
}

fn on_line(browser: &str, copy: &str, version: &str, program: &str) -> Open {
    Open {
        v: 1,
        browser: browser.into(),
        copy: copy.into(),
        version: version.into(),
        program: program.into(),
    }
}

fn rows(installed: Vec<Browser>, lines: Vec<Seen>, open: Vec<Open>) -> Vec<Row> {
    browsers(installed, lines, open, TODAY, |p| {
        !p.to_string_lossy().contains("gone")
    })
    .iter()
    .map(|b| row(b, &pages(), APP))
    .collect()
}

fn one(b: Browser, lines: Vec<Seen>, open: Vec<Open>) -> Row {
    let mut r = rows(vec![b], lines, open);
    assert_eq!(r.len(), 1, "{r:?}");
    r.remove(0)
}

const CHROME: &str = "/opt/google/chrome/chrome";

/// "Connected now" is said of a browser on the line now, and of no other.
#[test]
fn connected_now_only_when_it_is() {
    let b = || {
        with(
            installed("Google Chrome", CHROME),
            &[held("store", "2.5.0", Use::On)],
        )
    };
    let seen = || vec![line("Google Chrome", "store", "2.5.0", TODAY, CHROME)];
    let r = one(
        b(),
        seen(),
        vec![on_line("Google Chrome", "store", "2.5.0", CHROME)],
    );
    assert_eq!((r.state, r.next), (State::Connected, Next::Nothing));
    // The same browser closed: when it last was.
    let r = one(b(), seen(), vec![]);
    let at = TODAY * 86_400 + 60;
    assert_eq!(r.state, State::Added { at });
    assert!(r.has_it() && r.next == Next::Nothing);
    // Added, and not started since.
    let r = one(b(), vec![], vec![]);
    assert_eq!(r.state, State::Added { at: 0 });
    // A host before 2.5 knows the day only.
    let old = Seen {
        at: 0,
        ..line("Google Chrome", "store", "2.5.0", 20_700, "")
    };
    let r = one(b(), vec![old], vec![]);
    assert_eq!(
        r.state,
        State::Added {
            at: 20_700 * 86_400
        }
    );
}

/// The owner's report: the Test window said ✔ for every copy ever seen. A copy the browser no
/// longer has is gone from it, whatever the record says.
#[test]
fn a_copy_the_browser_no_longer_has_drops_off() {
    let lines = vec![
        line("Google Chrome", "unpacked", "2.4.0", TODAY, CHROME),
        line("Google Chrome", "store", "2.4.5", TODAY, CHROME),
    ];
    let r = one(with(installed("Google Chrome", CHROME), &[]), lines, vec![]);
    assert_eq!(r.state, State::Missing { refused: false });
    assert_eq!((r.main, r.next), (None, Next::Add(store())));
}

/// A browser whose files can't be read: what connected lately is believed, not what is long past.
#[test]
fn without_its_files_the_record_is_all_there_is() {
    let mut b = installed("Google Chrome", CHROME);
    b.copies.unread = 1;
    let lines = vec![
        line("Google Chrome", "unpacked", "2.4.0", TODAY - 40, CHROME),
        line("Google Chrome", "store", "2.5.0", TODAY - 2, CHROME),
    ];
    let r = one(b, lines, vec![]);
    assert!(matches!(r.state, State::Added { .. }));
    assert_eq!(r.main.unwrap().kind, "store");
    assert_eq!(r.other, None);
}

#[test]
fn what_to_do_next_for_each_state() {
    let chrome = |copies: &[Held]| {
        one(
            with(installed("Google Chrome", CHROME), copies),
            vec![],
            vec![],
        )
    };
    let next = |copy, state| chrome(&[held(copy, "2.5.0", state)]).next;
    // Turned off, or still asking: the store's page has the switch.
    assert_eq!(next("store", Use::TurnedOff), Next::TurnOn(store()));
    assert_eq!(next("store", Use::Waiting), Next::TurnOn(store()));
    assert_eq!(next("store", Use::Blocked), Next::Help("blocked"));
    // Loaded from a folder: the store's, which updates itself and needs no developer mode.
    for state in [
        Use::On,
        Use::TurnedOff,
        Use::DeveloperMode,
        Use::FolderGone,
        Use::Blocked,
    ] {
        assert_eq!(
            next("unpacked", state),
            Next::GetStores(store()),
            "{state:?}"
        );
    }
    let r = chrome(&[held("unpacked", "2.5.0", Use::FolderGone)]);
    assert_eq!(r.state, State::Off(Use::FolderGone));
    assert!(!r.has_it());
    // The offer turned down: said, and the button is the way back.
    let mut b = with(installed("Google Chrome", CHROME), &[]);
    b.copies.refused = true;
    let r = one(b, vec![], vec![]);
    assert_eq!(r.state, State::Missing { refused: true });
    assert_eq!(r.next, Next::Add(store()));
    // No page to add it from (a build of its own): the tutorial.
    let b = with(installed("Google Chrome", CHROME), &[]);
    assert_eq!(row(&b, &Pages::default(), APP).next, Next::Guide);
}

/// Firefox has no offer of its own: its add-on's page opens in it, and its file when it is old.
#[test]
fn firefox_and_its_forks() {
    for (name, program) in [
        ("Mozilla Firefox", "/usr/lib/firefox/firefox"),
        ("Zen Browser", "/opt/zen/zen"),
        ("Firefox Nightly", "/opt/nightly/firefox"),
    ] {
        let b = || installed(name, program);
        let r = one(with(b(), &[]), vec![], vec![]);
        assert_eq!(
            r.next,
            Next::Add("https://addons.test/ddm".into()),
            "{name}"
        );
        let r = one(
            with(b(), &[held("firefox", "2.4.5", Use::On)]),
            vec![],
            vec![],
        );
        assert!(r.behind, "{name}");
        assert_eq!(
            r.next,
            Next::Update("https://addons.test/latest.xpi".into())
        );
        let r = one(
            with(b(), &[held("firefox", "2.4.5", Use::TurnedOff)]),
            vec![],
            vec![],
        );
        assert_eq!(r.next, Next::TurnOn("https://addons.test/ddm".into()));
        assert!(!r.behind, "what is off isn't behind");
    }
}

#[test]
fn an_older_extension() {
    for (v, app, old) in [
        ("2.4.5", "2.5.0", true),
        ("2.5.0", "2.5.3", false),
        ("2.6.0", "2.5.0", false),
        ("1.9", "2.0.0", true),
        ("", "2.5.0", false),
        ("2", "2.5.0", false),
    ] {
        assert_eq!(behind(v, app), old, "{v} beside {app}");
    }
    // The store updates it by itself; the help says how to ask for it now.
    let r = one(
        with(
            installed("Brave", "/opt/brave/brave"),
            &[held("store", "2.4.5", Use::On)],
        ),
        vec![],
        vec![],
    );
    assert!(r.behind);
    assert_eq!(r.next, Next::Help("extension-behind"));
}

/// Two copies in one browser: the store's is the one that works, the other is named.
#[test]
fn two_copies_in_one_browser() {
    let both = [
        held("unpacked", "2.5.0", Use::On),
        held("store", "2.5.0", Use::On),
    ];
    let b = || with(installed("Google Chrome", CHROME), &both);
    let r = one(b(), vec![], vec![]);
    assert_eq!(r.main.unwrap().kind, "store");
    assert_eq!(r.other.unwrap().kind, "unpacked");
    assert_eq!(r.next, Next::Help("two-copies"));
    // The one on the line is the one that counts.
    let r = one(
        b(),
        vec![],
        vec![on_line("Google Chrome", "unpacked", "2.5.0", CHROME)],
    );
    assert_eq!(r.main.unwrap().kind, "unpacked");
    // The second one switched off: nothing to do.
    let b = with(
        installed("Google Chrome", CHROME),
        &[
            held("unpacked", "2.5.0", Use::TurnedOff),
            held("store", "2.5.0", Use::On),
        ],
    );
    assert_eq!(one(b, vec![], vec![]).next, Next::Nothing);
}

/// Several profiles: in how many, and on in one is on.
#[test]
fn several_profiles() {
    let mut b = installed("Google Chrome", CHROME);
    b.copies = Copies {
        profiles: 4,
        held: vec![
            held("store", "2.5.0", Use::TurnedOff),
            Held {
                profiles: 2,
                ..held("store", "2.5.0", Use::On)
            },
        ],
        ..Copies::default()
    };
    let r = one(b, vec![], vec![]);
    let main = r.main.unwrap();
    assert_eq!((main.state, main.profiles), (Use::On, Some((2, 4))));
    assert_eq!(r.other, None, "the same copy, off in another profile");
    assert_eq!(r.next, Next::Nothing);
}

/// The browser's files lag behind what it does: on the line is on.
#[test]
fn on_the_line_wins_over_the_files() {
    let open = || vec![on_line("Google Chrome", "store", "2.5.1", CHROME)];
    let b = with(installed("Google Chrome", CHROME), &[]);
    let r = one(b, vec![], open());
    assert_eq!(r.state, State::Connected);
    assert_eq!(r.main.unwrap().version, "2.5.1");
    let b = with(
        installed("Google Chrome", CHROME),
        &[held("store", "2.5.0", Use::TurnedOff)],
    );
    assert_eq!(one(b, vec![], open()).state, State::Connected);
}

/// Browsers that all say they are Chrome, each by its program.
#[test]
fn lines_go_to_the_browser_they_are_from() {
    let two = || {
        vec![
            with(
                installed("Google Chrome", CHROME),
                &[held("store", "2.5.0", Use::On)],
            ),
            with(
                installed("Vivaldi", "/opt/vivaldi/vivaldi"),
                &[held("store", "2.5.0", Use::On)],
            ),
        ]
    };
    let r = rows(
        two(),
        vec![],
        vec![on_line(
            "Google Chrome",
            "store",
            "2.5.0",
            "/opt/vivaldi/vivaldi",
        )],
    );
    assert!(matches!(r[0].state, State::Added { .. }));
    assert_eq!(r[1].state, State::Connected);
    // A host before 2.5 names no program: the browser of that name, else one that says it is.
    let r = rows(
        two(),
        vec![],
        vec![on_line("Google Chrome", "store", "", "")],
    );
    assert_eq!(r[0].state, State::Connected);
    let r = rows(
        vec![installed("Helium", "/opt/helium/helium")],
        vec![],
        vec![on_line("Google Chrome", "store", "", "")],
    );
    assert_eq!((r.len(), r[0].state), (1, State::Connected));
    assert!(owner(&two(), "Mozilla Firefox", "").is_none());
}

/// A portable browser has a row while it is connected, or its program is still there.
#[test]
fn portable_browsers_that_connected() {
    let usb = if cfg!(windows) {
        r"F:\Tools\MyChrome\chrome.exe"
    } else {
        "/media/usb/mychrome/chrome"
    };
    let b = with(
        installed("Brave", "/opt/brave/brave"),
        &[held("store", "2.5.0", Use::On)],
    );
    let r = rows(
        vec![b.clone()],
        vec![line("Google Chrome", "store", "2.5.0", TODAY, usb)],
        vec![],
    );
    assert_eq!(r.len(), 2, "{r:?}");
    assert_eq!((r[1].name.as_str(), r[1].portable), ("Google Chrome", true));
    assert_eq!(r[1].program.as_deref(), Some(Path::new(usb)));
    assert!(matches!(r[1].state, State::Added { .. }));
    // Its drive is gone, or the browser was uninstalled.
    let r = rows(
        vec![b.clone()],
        vec![line(
            "Google Chrome",
            "store",
            "2.5.0",
            TODAY,
            "/gone/chrome",
        )],
        vec![],
    );
    assert_eq!(r.len(), 1);
    // No program known (an older host), and no browser of that name here: believed a while.
    let of = |day| {
        rows(
            vec![b.clone()],
            vec![line("Opera", "store", "", day, "")],
            vec![],
        )
    };
    assert_eq!(of(TODAY - 3).len(), 2);
    assert_eq!(of(TODAY - 31).len(), 1);
}

#[cfg(windows)]
#[test]
fn programs_of_one_install() {
    let same = |a: &str, b: &str| same_install(Path::new(a), Path::new(b));
    // Opera's launcher starts the program of the version installed.
    assert!(same(
        r"C:\Users\a\AppData\Local\Programs\Opera GX\launcher.exe",
        r"c:\users\a\appdata\local\programs\opera gx\120.0.1\opera.exe"
    ));
    assert!(!same(
        r"C:\Users\a\AppData\Local\Programs\Opera\launcher.exe",
        r"C:\Users\a\AppData\Local\Programs\Opera GX\opera.exe"
    ));
    assert!(same(
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe"
    ));
    // Two in one folder are two.
    assert!(!same(
        r"E:\Tools\chrome.exe",
        r"E:\Tools\Vivaldi\vivaldi.exe"
    ));
    // The Microsoft Store's Firefox is found by its alias and runs from elsewhere.
    let alias = r"C:\Users\a\AppData\Local\Microsoft\WindowsApps\firefox.exe";
    let real = r"C:\Program Files\WindowsApps\Mozilla.Firefox_1\VFS\firefox.exe";
    assert!(!same(alias, real));
    let b = [installed("Mozilla Firefox", alias)];
    assert_eq!(owner(&b, "Mozilla Firefox", real), Some(0));
    assert_eq!(owner(&b, "Mozilla Firefox", r"F:\FF\firefox.exe"), None);
}

#[cfg(not(windows))]
#[test]
fn programs_of_one_install() {
    let same = |a: &str, b: &str| same_install(Path::new(a), Path::new(b));
    assert!(same("/opt/google/chrome/google-chrome", CHROME));
    // A folder of everyone's programs says nothing: the name decides.
    assert!(!same("/usr/bin/vivaldi", "/usr/bin/firefox"));
    let b = [installed("Mozilla Firefox", "/usr/bin/firefox")];
    assert_eq!(
        owner(&b, "Mozilla Firefox", "/usr/lib/firefox/firefox"),
        Some(0)
    );
}

/// Safari's extension is in the app: its steps, until it has connected.
#[test]
fn safari() {
    let b = Browser {
        name: SAFARI.into(),
        ..Browser::default()
    };
    assert_eq!(one(b.clone(), vec![], vec![]).next, Next::Safari);
    let r = one(b, vec![line(SAFARI, "safari", "2.5.0", TODAY, "")], vec![]);
    assert_eq!(r.next, Next::Nothing);
    assert!(r.has_it());
}

/// No browser found by name: one row for the system's own, which opens the page.
#[test]
fn the_systems_own_browser() {
    let r = one(Browser::default(), vec![], vec![]);
    assert_eq!((r.name.as_str(), r.next), ("", Next::Add(store())));
}

/// A browser installed after DDM is offered the extension, once: the next start knows it.
#[test]
fn a_browser_installed_later() {
    let chrome = with(
        installed("Google Chrome", CHROME),
        &[held("store", "2.5.0", Use::On)],
    );
    let vivaldi = with(installed("Vivaldi", "/opt/vivaldi/vivaldi"), &[]);
    let r = rows(vec![chrome.clone(), vivaldi], vec![], vec![]);
    let names = |n: &[&str]| n.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert!(new_browser(&names(&["Google Chrome"]), &r));
    assert!(!new_browser(&super::names(&r), &r));
    assert!(!new_browser(&[], &r), "nothing noted yet");
    // New, with the extension already (a profile synchronised from another computer).
    let r = rows(vec![chrome], vec![], vec![]);
    assert!(!new_browser(&names(&["Vivaldi"]), &r));
}
