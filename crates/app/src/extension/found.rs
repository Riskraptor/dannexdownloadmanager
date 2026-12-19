//! The browsers on this computer and their extension, looked at on a thread of its own: the
//! browsers' own files are read (a few MB each), and where the integration stands with them, which
//! never waits on the window's thread.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use mdm_ipc::browsers::Family;
use mdm_ipc::held::{self, Copies, Stamp};

use super::setup::{self, Offers, Registration, Stands};
use super::status::{self, Browser, Pages, Row};
use super::{SAFARI, safari};

/// Between two looks while a window shows the rows.
const EVERY: Duration = Duration::from_secs(1);

/// The browsers installed, by name, in the table's order (Chrome first), Safari after them; one
/// without a name, the system's own, when none was found.
fn installed() -> Vec<Browser> {
    #[cfg(windows)]
    let found = crate::win32::browsers();
    #[cfg(unix)]
    let found = crate::unix::browsers();
    let mut out: Vec<Browser> = found
        .into_iter()
        .map(|(name, program)| Browser {
            name,
            real: std::fs::canonicalize(&program).ok(),
            program: Some(program),
            ..Browser::default()
        })
        .collect();
    out.sort_by_key(|b| {
        mdm_ipc::browsers::BROWSERS
            .iter()
            .position(|x| x.name == b.name)
            .unwrap_or(usize::MAX)
    });
    // Safari comes with the app (macOS only): a row of its own, after the others.
    if safari::safari_here() {
        out.push(Browser {
            name: SAFARI.to_owned(),
            ..Browser::default()
        });
    }
    if out.is_empty() {
        out.push(Browser::default());
    }
    out
}

/// Where `b` keeps its data, the folders that are there.
fn data_dirs(b: &Browser) -> Vec<PathBuf> {
    let var = |v: &str| std::env::var_os(v).map(PathBuf::from).unwrap_or_default();
    #[cfg(windows)]
    let dirs = match &b.program {
        Some(p) => mdm_ipc::browsers::windows_data_dirs(p, &var("LOCALAPPDATA"), &var("APPDATA")),
        None => Vec::new(),
    };
    #[cfg(unix)]
    let dirs = {
        let home = var("HOME");
        let config = Some(var("XDG_CONFIG_HOME"))
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".config"));
        mdm_ipc::browsers::data_dirs(&b.name, &home, &config, cfg!(target_os = "macos"))
    };
    dirs.into_iter().filter(|d| d.is_dir()).collect()
}

/// What the browsers' files said, kept until one of them changes.
#[derive(Default)]
struct Kept(HashMap<(Family, Vec<PathBuf>), (Stamp, Copies)>);

impl Kept {
    fn copies(&mut self, b: &Browser) -> Copies {
        let key = (b.family(), data_dirs(b));
        let stamp = held::stamp(key.0, &key.1);
        match self.0.get(&key) {
            Some((at, copies)) if *at == stamp => copies.clone(),
            _ => {
                let copies = held::copies(key.0, &key.1);
                self.0.insert(key, (stamp, copies.clone()));
                copies
            }
        }
    }
}

/// Every browser's row, as things stand now.
fn look(kept: &mut Kept) -> Vec<Row> {
    let today = mdm_ipc::extension::now() / 86_400;
    let mut all = status::browsers(
        installed(),
        mdm_ipc::extension::seen_copies(),
        mdm_ipc::session::Hub::global().browsers(),
        today,
        |p: &Path| p.is_file(),
    );
    let pages = Pages::own();
    all.iter_mut()
        .map(|b| {
            b.copies = kept.copies(b);
            status::row(b, &pages, env!("CARGO_PKG_VERSION"))
        })
        .collect()
}

/// What a start's look at the browsers found ([`look_at_start`]).
pub struct StartLook {
    /// The browsers installed, by name.
    pub names: Vec<String>,
    /// One of them is new since the last start, and hasn't the extension.
    pub offer: bool,
}

static AT_START: Mutex<Option<StartLook>> = Mutex::new(None);

/// Looks at the browsers once, on a thread of its own: `known` are those of the last start. The
/// answer comes by [`looked_at_start`]. Not in a test's off-screen run, whose windows are its
/// script's.
pub fn look_at_start(ctx: &egui::Context, known: Vec<String>) {
    if crate::offscreen() {
        return;
    }
    let ctx = ctx.clone();
    crate::launch::spawn("new-browsers", move || {
        let rows = look(&mut Kept::default());
        let found = StartLook {
            offer: status::new_browser(&known, &rows),
            names: status::names(&rows),
        };
        *AT_START.lock().unwrap_or_else(PoisonError::into_inner) = Some(found);
        ctx.request_repaint();
    });
}

/// [`look_at_start`]'s answer, once.
pub fn looked_at_start() -> Option<StartLook> {
    AT_START
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
}

/// What the windows show of the browsers: a row for each, and where the integration stands.
#[derive(Clone, PartialEq)]
struct Look {
    rows: Vec<Row>,
    stands: Stands,
}

#[derive(Default)]
struct Shared(Mutex<Option<Look>>);

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Look>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The browsers, looked at again each second while this is kept (an open window's).
pub struct Watch(Arc<Shared>);

impl Watch {
    pub fn start(ctx: &egui::Context) -> Watch {
        if let Some(rows) = sample() {
            let stands = Stands {
                registration: Registration::Ready,
                error: None,
                offers: Offers::Mine,
            };
            return Watch(Arc::new(Shared(Mutex::new(Some(Look { rows, stands })))));
        }
        let mut kept = Kept::default();
        Watch::with(ctx, move || Look {
            rows: look(&mut kept),
            stands: Stands::now(),
        })
    }

    /// `look` asked again and again on a thread of its own.
    fn with(ctx: &egui::Context, look: impl FnMut() -> Look + Send + 'static) -> Watch {
        let shared = Arc::new(Shared::default());
        let (mine, ctx) = (Arc::downgrade(&shared), ctx.clone());
        crate::launch::spawn("browsers", move || watch(&mine, &ctx, look));
        Watch(shared)
    }

    /// The rows; None until the first look is done.
    pub fn rows(&self) -> Option<Vec<Row>> {
        self.0.lock().as_ref().map(|l| l.rows.clone())
    }

    /// Where the integration stands; None until the first look is done.
    pub(super) fn stands(&self) -> Option<Stands> {
        self.0.lock().as_ref().map(|l| l.stands.clone())
    }
}

fn watch(shared: &Weak<Shared>, ctx: &egui::Context, mut look: impl FnMut() -> Look) {
    let mut set_ups = 0;
    setup::set_up_finished(&mut set_ups);
    while shared.strong_count() > 0 {
        let seen = look();
        let Some(s) = shared.upgrade() else { return };
        let mut now = s.lock();
        if now.as_ref() != Some(&seen) {
            *now = Some(seen);
            ctx.request_repaint();
        }
        drop(now);
        drop(s);
        // Again in a second, or as soon as Set it up is done.
        for _ in 0..10 {
            std::thread::sleep(EVERY / 10);
            if setup::set_up_finished(&mut set_ups) || shared.strong_count() == 0 {
                break;
            }
        }
    }
}

/// Made-up rows for pictures of the windows (`DDM_SAMPLE_BROWSERS=1`, off the screen only): this
/// computer's browsers are its owner's.
fn sample() -> Option<Vec<Row>> {
    if !crate::offscreen() || std::env::var_os("DDM_SAMPLE_BROWSERS").is_none() {
        return None;
    }
    use mdm_ipc::extension::Seen;
    use mdm_ipc::held::{Held, Use};
    let version = env!("CARGO_PKG_VERSION");
    let held = |copy: &'static str, version: &str, state, folder: Option<&str>| Held {
        copy,
        version: version.to_owned(),
        folder: folder.map(PathBuf::from),
        state,
        profiles: 1,
    };
    let browser = |name: &str, profiles, held: Vec<Held>, refused| Browser {
        name: name.to_owned(),
        program: Some(PathBuf::from(name)),
        copies: Copies {
            profiles,
            unread: 0,
            held,
            refused,
        },
        ..Browser::default()
    };
    let mut all = [
        browser(
            "Google Chrome",
            3,
            vec![held("store", version, Use::On, None)],
            false,
        ),
        browser("Microsoft Edge", 1, vec![], true),
        browser(
            "Brave",
            1,
            vec![held("store", version, Use::On, None)],
            false,
        ),
        browser(
            "Vivaldi",
            1,
            vec![held(
                "unpacked",
                version,
                Use::On,
                Some(r"D:\Tools\extension"),
            )],
            false,
        ),
        browser("Opera GX", 1, vec![], false),
        browser(
            "Mozilla Firefox",
            1,
            vec![held("firefox", version, Use::TurnedOff, None)],
            false,
        ),
    ];
    all[0].open.push(mdm_ipc::session::Open {
        copy: "store".into(),
        ..Default::default()
    });
    for (i, copy) in [(2, "store"), (3, "unpacked")] {
        all[i].lines.push(Seen {
            copy: copy.into(),
            at: 1_797_674_400,
            day: 20_806,
            ..Seen::default()
        });
    }
    let pages = Pages::own();
    Some(
        all.iter()
            .map(|b| status::row(b, &pages, version))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A browser's folder that takes its time (a network home, a disk that sleeps) holds no
    /// window: it opens at once, and what the look found comes when it is done.
    #[test]
    fn a_slow_folder_holds_no_window() {
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let watch = Watch::with(&egui::Context::default(), move || {
            let _ = wait.recv();
            Look {
                rows: Vec::new(),
                stands: Stands {
                    registration: Registration::Missing,
                    error: None,
                    offers: Offers::None,
                },
            }
        });
        assert!(watch.rows().is_none() && watch.stands().is_none());
        go.send(()).unwrap();
        let until = std::time::Instant::now() + Duration::from_secs(20);
        while watch.stands().is_none() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            watch.stands().map(|s| s.registration),
            Some(Registration::Missing)
        );
        assert_eq!(watch.rows().map(|r| r.len()), Some(0));
    }
}
