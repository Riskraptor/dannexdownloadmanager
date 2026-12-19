//! A file, a folder or an address handed to the program Windows has for it: `ShellExecuteExW`,
//! what a double-click in Explorer does, and no other program between.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

use super::*;
use crate::launch::NotOpened;

/// Open `target` as a double-click in Explorer would: a file in its program, started in the
/// file's folder; a folder in the file manager; an address in its browser (or mail program). A
/// file no program opens gets Windows' own chooser of apps, as there. Returns once Windows has
/// handed it over, after any question of its own (its security warning, the administrator's), so
/// for a thread other than the window's.
pub fn shell_open(target: &OsStr) -> Result<(), NotOpened> {
    let (file, dir) = handed(target);
    match execute(&file, None, dir.as_deref(), false) {
        Err(NotOpened::NoProgram) if dir.is_some() => {
            open_with(Path::new(target)).map_err(NotOpened::Failed)
        }
        done => done,
    }
}

/// `target` as it is handed over, and the folder its program starts in: a file's own, as
/// Explorer's double-click starts it. A folder ends in a backslash: without one Windows runs
/// `tools.exe` when the folder `tools` beside it is asked for.
fn handed(target: &OsStr) -> (OsString, Option<PathBuf>) {
    let path = Path::new(target);
    match std::fs::metadata(path) {
        Ok(m) if m.is_dir() => {
            let mut folder = target.to_owned();
            if !target.to_string_lossy().ends_with(['\\', '/']) {
                folder.push("\\");
            }
            (folder, None)
        }
        Ok(_) => (target.to_owned(), path.parent().map(Path::to_owned)),
        Err(_) => (target.to_owned(), None),
    }
}

/// `ShellExecuteExW` on a thread of its own, in an apartment of COM's as the shell's extensions
/// want, waited for. What Windows asks belongs to the window the person is in. `quiet`: the
/// program starts hidden, with no console of its own (the tests').
fn execute(
    file: &OsStr,
    args: Option<&str>,
    dir: Option<&Path>,
    quiet: bool,
) -> Result<(), NotOpened> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{ERROR_INVALID_NAME, GetLastError};
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_FLAG_NO_UI, SEE_MASK_NO_CONSOLE, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
        ShellExecuteExW,
    };
    let wide = |s: &OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let file = wide(file);
    // Cut at a NUL inside it, Windows would open something else.
    if file.iter().filter(|c| **c == 0).count() != 1 {
        return Err(why(ERROR_INVALID_NAME));
    }
    let (args, dir) = (
        args.map(OsStr::new).map(wide),
        dir.map(Path::as_os_str).map(wide),
    );
    let owner = asking_window() as isize;
    let opened = std::thread::Builder::new()
        .name("shell-open".into())
        .spawn(move || {
            let or_null =
                |w: &Option<Vec<u16>>| w.as_ref().map_or(std::ptr::null(), |w| w.as_ptr());
            in_apartment(|| {
                // NOASYNC: the thread ends right after, so nothing may be left for later. NO_UI:
                // the errors come back here, and DDM says them in its own window.
                let mut info = SHELLEXECUTEINFOW {
                    cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                    fMask: SEE_MASK_NOASYNC
                        | SEE_MASK_FLAG_NO_UI
                        | if quiet { SEE_MASK_NO_CONSOLE } else { 0 },
                    hwnd: owner as HWND,
                    lpFile: file.as_ptr(),
                    lpParameters: or_null(&args),
                    lpDirectory: or_null(&dir),
                    nShow: if quiet { SW_HIDE } else { SW_SHOWNORMAL },
                    ..Default::default()
                };
                // SAFETY: the size says which struct it is; its strings end in NUL and outlive
                // the call; no verb asks for the default one.
                unsafe {
                    if ShellExecuteExW(&mut info) != 0 {
                        Ok(())
                    } else {
                        Err(why(GetLastError()))
                    }
                }
            })
        });
    match opened {
        // (A panic of the thread's was reported where it happened.)
        Ok(t) => t
            .join()
            .unwrap_or_else(|_| Err(NotOpened::Failed(String::new()))),
        Err(e) => Err(NotOpened::Failed(crate::errors::io(&e))),
    }
}

/// What Windows' error says of an open that failed.
fn why(code: u32) -> NotOpened {
    use windows_sys::Win32::Foundation::{ERROR_CANCELLED, ERROR_NO_ASSOCIATION};
    match code {
        ERROR_NO_ASSOCIATION => NotOpened::NoProgram,
        ERROR_CANCELLED => NotOpened::Cancelled,
        _ => NotOpened::Failed(crate::errors::io(&std::io::Error::from_raw_os_error(
            code as i32,
        ))),
    }
}

/// DDM's window the person is in, which Windows' questions about what is opened come in front of;
/// none when they are in another program (the main window would come up with the question).
fn asking_window() -> HWND {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let mut owner = 0;
    // SAFETY: plain queries, into a local; a window gone meanwhile has no process.
    unsafe {
        let front = GetForegroundWindow();
        GetWindowThreadProcessId(front, &mut owner);
        if owner == GetCurrentProcessId() {
            front
        } else {
            std::ptr::null_mut()
        }
    }
}

/// `f` in a single-threaded apartment of COM's, as the shell wants its callers; undone after it
/// when this set it up.
pub(super) fn in_apartment<R>(f: impl FnOnce() -> R) -> R {
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };
    // SAFETY: COM for this thread alone; a success is undone once, after its last use.
    let com = unsafe {
        CoInitializeEx(
            std::ptr::null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        )
    };
    let r = f();
    if com >= 0 {
        // SAFETY: as above.
        unsafe { CoUninitialize() };
    }
    r
}

/// Explorer, in Windows' own folder: by its name alone, another program of that name beside DDM's
/// would be started.
pub fn explorer() -> PathBuf {
    PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into()))
        .join("explorer.exe")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    const ASKED: &str = "ddm-open-asked";
    const DONE: &str = "ddm-open-done";

    /// No test of its own: the program the next test opens. It leaves a mark in the folder it was
    /// started in, when it was asked to there.
    #[test]
    #[ignore = "started by a_program_is_opened_hidden_in_the_folder_given"]
    fn the_program_opened() {
        let here = std::env::current_dir().unwrap();
        if here.join(ASKED).exists() {
            // Out of the folder first, so that it can be deleted.
            std::env::set_current_dir(std::env::temp_dir()).unwrap();
            std::fs::write(here.join(DONE), b"x").unwrap();
        }
    }

    /// These tests' own program, opened as a file is (ShellExecuteEx, in an apartment), hidden.
    #[test]
    fn a_program_is_opened_hidden_in_the_folder_given() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(ASKED), b"").unwrap();
        let me = std::env::current_exe().unwrap();
        let (_, module) = module_path!().split_once("::").unwrap();
        let args = format!("{module}::the_program_opened --exact --ignored");
        let opened = execute(me.as_os_str(), Some(&args), Some(dir.path()), true);
        assert_eq!(opened, Ok(()));
        let until = Instant::now() + Duration::from_secs(60);
        while !dir.path().join(DONE).exists() {
            assert!(Instant::now() < until, "the program never ran");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// What can't be opened is said, with no box of Windows' own.
    #[test]
    fn an_open_that_fails_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone.txt");
        let Err(NotOpened::Failed(said)) = execute(gone.as_os_str(), None, None, true) else {
            panic!("a file that isn't there was opened");
        };
        assert!(!said.is_empty() && !said.contains("os error"), "{said}");
        let cut = execute(OsStr::new("a\0b"), None, None, true);
        assert!(matches!(cut, Err(NotOpened::Failed(_))));
        assert_eq!(why(1155), NotOpened::NoProgram);
        assert_eq!(why(1223), NotOpened::Cancelled, "the person said no");
        assert!(matches!(why(5), NotOpened::Failed(_)), "refused");
    }

    /// Should Windows answer otherwise than its documentation says, its chooser would show: on
    /// request only (`cargo test -p mdm-app no_program_opens -- --ignored`).
    #[test]
    #[ignore = "could show Windows' chooser of apps; run with --ignored"]
    fn a_file_no_program_opens_is_said() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(format!("a.ddm{}", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        let opened = execute(file.as_os_str(), None, None, true);
        assert_eq!(opened, Err(NotOpened::NoProgram));
    }

    #[test]
    fn a_file_starts_in_its_folder_and_a_folder_is_no_program() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a song.mp3");
        std::fs::write(&file, b"x").unwrap();
        let (handed_over, starts_in) = handed(file.as_os_str());
        assert_eq!(handed_over, file.as_os_str());
        assert_eq!(starts_in.as_deref(), Some(dir.path()));
        // Not the program `tools.exe` beside the folder `tools`.
        let folder = dir.path().join("tools");
        std::fs::create_dir(&folder).unwrap();
        let ends = format!("{}\\", folder.display());
        assert_eq!(handed(folder.as_os_str()), (ends.clone().into(), None));
        assert_eq!(handed(OsStr::new(&ends)), (ends.into(), None));
        let page = OsStr::new("https://example.com/a?b=c");
        assert_eq!(handed(page), (page.to_owned(), None));
    }

    #[test]
    fn explorer_is_windows_own() {
        assert!(explorer().is_file(), "{}", explorer().display());
    }
}
