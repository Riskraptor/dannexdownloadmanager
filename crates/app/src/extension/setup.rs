//! Browser integration's registration on this computer: where it stands, setting it up, and the
//! offers the browsers make by themselves.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// Where browser integration's registration stands on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Registration {
    /// The browsers find the native host's manifest, and the helper program it names is there.
    Ready,
    /// A browser's folder (or the registry) has no manifest.
    Missing,
    /// No browser DDM knows was found to register with (Linux and macOS find them by their
    /// folders; Windows registers for every browser at once).
    #[cfg_attr(windows, allow(dead_code))]
    NoBrowser,
    /// A manifest names a helper program that isn't there or can't be run (#253).
    HelperMissing(std::path::PathBuf),
}

/// Where browser integration's registration stands: the native host's manifests where the
/// browsers look, and the helper they name.
fn registration() -> Registration {
    #[cfg(windows)]
    return crate::win32::host_registration();
    #[cfg(unix)]
    return crate::unix::host_registration();
}

/// What to do first when DDM runs from a folder that won't last: the browsers can't be pointed at
/// it (`mdm_ipc::place`).
pub(super) fn move_first(passing: mdm_ipc::place::Passing) -> &'static str {
    use mdm_ipc::place::Passing;
    match passing {
        Passing::Temporary => crate::i18n::t(
            // i18n: in the windows that connect DDM with the browsers: DDM was opened inside its zip file, so it runs from a temporary folder that will be deleted
            "DDM runs from a temporary folder. Unpack its zip to a folder of its own first, and start it there.",
        ),
        Passing::DiskImage => crate::i18n::t(
            // i18n: in the windows that connect DDM with the browsers, on a Mac: DDM was opened from its disk image or from Downloads; Applications is the Mac's folder of programs
            "DDM isn't in Applications yet. Drag it there first, and start it from there.",
        ),
    }
}

/// Where browser integration stands here, read with the browsers on their thread
/// (`found::Watch`): their folders may be on a slow disk or a network home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stands {
    pub registration: Registration,
    /// Why the last registration failed.
    pub error: Option<String>,
    /// Who the browsers' own offers are set up for.
    pub offers: Offers,
}

impl Stands {
    pub(super) fn now() -> Stands {
        Stands {
            registration: registration(),
            error: register_error(),
            offers: offers(),
        }
    }
}

/// Why the last registration failed, in the system's words (Linux and macOS, where DDM
/// registers itself at each start).
fn register_error() -> Option<String> {
    #[cfg(windows)]
    return None;
    #[cfg(unix)]
    return crate::unix::register_error();
}

/// Set it up's runs finished so far: the thread that looks at the browsers looks again at once
/// when this changes ([`set_up_finished`]).
static SET_UP_DONE: AtomicU64 = AtomicU64::new(0);
/// A Set it up is running (a second press waits for it).
static SETTING_UP: AtomicBool = AtomicBool::new(false);
/// How long the native host's `--register` has (it writes a few files, or registry keys).
const SET_UP_LIMIT: Duration = Duration::from_secs(20);

/// Register it now, for a copy installed without it (the setup's box unticked): the native
/// host's own `--register`, for this user, on a thread of its own (a program waited for on the
/// window's thread freezes it for as long as the program takes, #222). [`set_up_finished`] has
/// the result read once it's done.
pub fn set_up() {
    if SETTING_UP.swap(true, Ordering::AcqRel) {
        return;
    }
    let started = std::thread::Builder::new()
        .name("set-up".into())
        .spawn(move || {
            #[cfg(unix)]
            crate::unix::register_browsers_now(SET_UP_LIMIT);
            #[cfg(windows)]
            if let Ok(exe) = std::env::current_exe() {
                crate::launch::run_within(
                    std::process::Command::new(
                        exe.with_file_name("dannexdownloadmanager-nmhost.exe"),
                    )
                    .arg("--register"),
                    SET_UP_LIMIT,
                );
            }
            SETTING_UP.store(false, Ordering::Release);
            SET_UP_DONE.fetch_add(1, Ordering::AcqRel);
        });
    if started.is_err() {
        SETTING_UP.store(false, Ordering::Release);
    }
}

/// Whether a Set it up finished since `seen` was last given here (it is then brought up to
/// date).
pub(super) fn set_up_finished(seen: &mut u64) -> bool {
    let done = SET_UP_DONE.load(Ordering::Acquire);
    std::mem::replace(seen, done) != done
}

/// Whose choice it is that the browsers offer the extension by themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offers {
    /// This person's (the switch in Test browser integration).
    Mine,
    /// Set up for everyone on this computer: an administrator's.
    Everyone,
    /// Nobody's: a portable copy, or no browser here takes such offers.
    None,
}

fn offers() -> Offers {
    if mdm_ipc::portable_dir().is_some() {
        return Offers::None;
    }
    #[cfg(windows)]
    return if crate::win32::extension_offered_to_everyone() {
        Offers::Everyone
    } else {
        Offers::Mine
    };
    #[cfg(unix)]
    return crate::unix::extension_offers();
}

/// Writes the browsers' offers, or takes them away (the switch changed): the native host's own
/// `--offer` or `--no-offer`, on a thread of its own. Never from an off-screen test copy: the
/// offers are the person's.
pub fn offer(on: bool) {
    if crate::offscreen() {
        return;
    }
    crate::launch::spawn("extension-offer", move || {
        if offers() != Offers::Mine {
            return;
        }
        let arg = if on { "--offer" } else { "--no-offer" };
        #[cfg(windows)]
        let done = std::env::current_exe().is_ok_and(|exe| {
            crate::launch::run_within(
                std::process::Command::new(exe.with_file_name("dannexdownloadmanager-nmhost.exe"))
                    .arg(arg),
                SET_UP_LIMIT,
            )
        });
        #[cfg(unix)]
        let done = crate::unix::offer_extension(arg, SET_UP_LIMIT);
        tracing::info!("the browsers' offer of the extension: {arg}, done: {done}");
    });
}
