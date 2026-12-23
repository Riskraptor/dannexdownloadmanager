//! Where a file went that was dragged out of DDM and moved. Nobody tells the program it was dragged
//! from, but the shell tells who listens what Explorer, and every program that uses its file
//! operations, renames, makes and deletes.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HANDLE, HWND as ShellHwnd};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    GPFIDL_DEFAULT, ILFree, SHCNE_CREATE, SHCNE_DELETE, SHCNE_ID, SHCNE_INTERRUPT, SHCNE_MKDIR,
    SHCNE_RENAMEFOLDER, SHCNE_RENAMEITEM, SHCNE_RMDIR, SHCNRF_NewDelivery, SHCNRF_ShellLevel,
    SHChangeNotification_Lock, SHChangeNotification_Unlock, SHChangeNotifyDeregister,
    SHChangeNotifyEntry, SHChangeNotifyRegister, SHGetPathFromIDListEx, SHGetSpecialFolderLocation,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, HWND_MESSAGE, MSG, MsgWaitForMultipleObjects,
    PM_REMOVE, PeekMessageW, QS_ALLINPUT, WM_APP,
};

use super::*;

/// How long files are followed: a move to another drive is a copy first, a large one a long one.
const FOLLOWED: Duration = Duration::from_secs(30 * 60);
/// How often the disk is asked whether they are still there.
const LOOK: Duration = Duration::from_secs(2);
/// How long after a file is gone the shell may still say where to.
const SAID_WITHIN: Duration = Duration::from_secs(4);

const SAID_MSG: u32 = WM_APP + 0x5d;
const HEARS_SUBCLASS: usize = 0x5d1;

/// What the shell said of a file or a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Said {
    Moved(PathBuf, PathBuf),
    Made(PathBuf),
    Deleted(PathBuf),
}

/// A file that may be moved, and what the shell said of it.
struct Trail {
    /// Where it was, as the shell writes it.
    file: PathBuf,
    /// Where it was moved to, the last place when it was moved on.
    to: Option<PathBuf>,
    /// The file of its name made elsewhere meanwhile: to another drive a move is a copy, and the
    /// file deleted after it.
    made: Option<PathBuf>,
    /// There was more than one, so none can be told to be it.
    several: bool,
    deleted: bool,
    /// Since when the disk doesn't have it.
    gone: Option<Instant>,
}

impl Trail {
    fn of(file: PathBuf) -> Trail {
        Trail {
            file,
            to: None,
            made: None,
            several: false,
            deleted: false,
            gone: None,
        }
    }

    fn hear(&mut self, said: &Said) {
        match said {
            Said::Moved(from, to) => {
                if same(from, self.to.as_deref().unwrap_or(&self.file)) {
                    self.to = Some(to.clone());
                } else if self.made.as_deref().is_some_and(|made| same(from, made)) {
                    self.made = Some(to.clone());
                }
            }
            Said::Made(at) if self.is_another(at) => match &self.made {
                Some(made) if !same(made, at) => self.several = true,
                _ => self.made = Some(at.clone()),
            },
            Said::Deleted(at) if same(at, &self.file) => self.deleted = true,
            _ => {}
        }
    }

    /// A file of this one's name, in another folder.
    fn is_another(&self, at: &Path) -> bool {
        let same_name = match (at.file_name(), self.file.file_name()) {
            (Some(a), Some(b)) => same(Path::new(a), Path::new(b)),
            _ => false,
        };
        same_name && !same(at, &self.file)
    }

    /// Where it is now, once that is known.
    fn to(&self) -> Option<&Path> {
        let copied = || {
            self.made
                .as_deref()
                .filter(|_| self.deleted && !self.several)
        };
        self.to.as_deref().or_else(copied)
    }
}

/// Windows' names don't tell case apart, nor `/` from `\`.
fn same(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    plain(a) == plain(b)
}

/// Thrown away, not put somewhere.
fn in_the_bin(path: &Path) -> bool {
    path.components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case("$Recycle.Bin"))
}

/// The path the shell has for `item`, if it is one on a disk.
///
/// # Safety
/// `item` is null or an item list of the shell's, alive for the call.
pub(super) unsafe fn path_of(item: *const ITEMIDLIST) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    if item.is_null() {
        return None;
    }
    let mut buf = vec![0u16; 32_768];
    // SAFETY: the caller's item list, and a buffer that carries its length.
    if !unsafe { SHGetPathFromIDListEx(item, &mut buf, GPFIDL_DEFAULT) }.as_bool() {
        return None;
    }
    let len = buf.iter().position(|c| *c == 0)?;
    (len > 0).then(|| std::ffi::OsString::from_wide(&buf[..len]).into())
}

/// Hears from the shell, until dropped, what becomes of files anywhere. Made, asked and dropped on
/// one thread.
pub(super) struct Watch {
    hwnd: HWND,
    id: u32,
    heard: Box<RefCell<Vec<Said>>>,
}

impl Watch {
    /// None when the shell won't tell (there is none, or Windows refuses).
    pub(super) fn start() -> Option<Watch> {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: a window of the system's own class that only takes messages, on this thread.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        if hwnd.is_null() {
            return None;
        }
        // From here on dropping it undoes what was done.
        let mut watch = Watch {
            hwnd,
            id: 0,
            heard: Box::default(),
        };
        let heard: *const RefCell<Vec<Said>> = &*watch.heard;
        let events = SHCNE_RENAMEITEM.0
            | SHCNE_RENAMEFOLDER.0
            | SHCNE_CREATE.0
            | SHCNE_MKDIR.0
            | SHCNE_DELETE.0
            | SHCNE_RMDIR.0;
        // SAFETY: the window made above, and `heard`, which stays where it is until the window is
        // destroyed; the list of the top of the shell's folders (CSIDL_DESKTOP, 0) is freed once
        // the shell has its own copy.
        watch.id = unsafe {
            SetWindowSubclass(hwnd, Some(hears), HEARS_SUBCLASS, heard as usize);
            let top = SHGetSpecialFolderLocation(None, 0).ok()?;
            let all = SHChangeNotifyEntry {
                pidl: top,
                fRecursive: true.into(),
            };
            // What the shell's own operations did, not what each disk says, which would watch
            // every drive.
            let id = SHChangeNotifyRegister(
                ShellHwnd(hwnd),
                SHCNRF_ShellLevel | SHCNRF_NewDelivery,
                events as i32,
                SAID_MSG,
                1,
                &all,
            );
            ILFree(Some(top));
            id
        };
        (watch.id != 0).then_some(watch)
    }

    /// What was said, waited for up to `wait`.
    fn hear(&self, wait: Duration) -> Vec<Said> {
        // SAFETY: waits for no handle, then this thread's own messages, as any loop of them.
        unsafe {
            MsgWaitForMultipleObjects(0, std::ptr::null(), 0, wait.as_millis() as u32, QS_ALLINPUT);
            let mut msg: MSG = zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
        }
        self.heard.take()
    }

    /// Follow `files` (each as it was given, and as the shell writes it) until all have gone or
    /// half an hour is over. `told`, for each that went: where to, or None when nobody said or it
    /// was thrown away. Those that stay aren't told of.
    pub(super) fn follow(
        self,
        files: Vec<(PathBuf, PathBuf)>,
        mut told: impl FnMut(PathBuf, Option<PathBuf>),
    ) {
        use crate::model::{Status, finished_file_gone};
        let since = Instant::now();
        let mut looked = since;
        let mut open: Vec<(PathBuf, Trail)> = files
            .into_iter()
            .map(|(given, file)| (given, Trail::of(file)))
            .collect();
        while !open.is_empty() && since.elapsed() < FOLLOWED {
            for said in self.hear(Duration::from_secs(1)) {
                open.iter_mut().for_each(|(_, trail)| trail.hear(&said));
            }
            let look = looked.elapsed() >= LOOK;
            if look {
                looked = Instant::now();
            }
            open.retain_mut(|(given, trail)| {
                if let Some(to) = trail.to() {
                    let there = !in_the_bin(to) && to.exists();
                    told(std::mem::take(given), there.then(|| to.to_owned()));
                    return false;
                }
                if !look {
                    return true;
                }
                if !finished_file_gone(Status::Complete, &trail.file) {
                    trail.gone = None;
                    return true;
                }
                if trail.gone.get_or_insert_with(Instant::now).elapsed() < SAID_WITHIN {
                    return true;
                }
                told(std::mem::take(given), None);
                false
            });
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: what `start` made, on its thread; nothing reaches `heard` after the window.
        unsafe {
            if self.id != 0 {
                let _ = SHChangeNotifyDeregister(self.id);
            }
            DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn hears(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    heard: usize,
) -> LRESULT {
    if msg != SAID_MSG {
        // SAFETY: the subclass's own arguments, passed on.
        return unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: a notification as `SHCNRF_NewDelivery` gives it, its handle and the process it is
    // for; its two items are read before it is given back. `heard` is the watch's, on this thread,
    // alive as long as its window.
    unsafe {
        let mut items: *mut *mut ITEMIDLIST = std::ptr::null_mut();
        let mut event = 0i32;
        let lock = SHChangeNotification_Lock(
            HANDLE(wparam as *mut _),
            lparam as u32,
            Some(&mut items),
            Some(&mut event),
        );
        if lock.0.is_null() {
            return 0;
        }
        let said = if items.is_null() {
            None
        } else {
            let first = path_of(*items);
            // The highest bit only says that something interrupted it.
            match SHCNE_ID(event as u32 & !SHCNE_INTERRUPT.0) {
                SHCNE_RENAMEITEM | SHCNE_RENAMEFOLDER => first
                    .zip(path_of(*items.add(1)))
                    .map(|(from, to)| Said::Moved(from, to)),
                SHCNE_CREATE | SHCNE_MKDIR => first.map(Said::Made),
                SHCNE_DELETE | SHCNE_RMDIR => first.map(Said::Deleted),
                _ => None,
            }
        };
        let _ = SHChangeNotification_Unlock(lock);
        if let Some(said) = said {
            let heard = &*(heard as *const RefCell<Vec<Said>>);
            heard.borrow_mut().push(said);
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    /// Where `file` is after the shell said all that.
    fn after(file: &str, said: &[Said]) -> Option<PathBuf> {
        let mut trail = Trail::of(p(file));
        said.iter().for_each(|s| trail.hear(s));
        trail.to().map(Path::to_owned)
    }

    const FILE: &str = r"C:\Downloads\film.mp4";

    #[test]
    fn on_its_drive_a_moved_file_is_followed() {
        let moved = |from: &str, to: &str| Said::Moved(p(from), p(to));
        let away = moved(FILE, r"C:\Films\film.mp4");
        assert_eq!(
            after(FILE, std::slice::from_ref(&away)),
            Some(p(r"C:\Films\film.mp4"))
        );
        // Windows' names, however they are written.
        let written = moved(r"c:\downloads\FILM.mp4", r"C:\Films\film.mp4");
        assert!(after(FILE, &[written]).is_some());
        // Another of its name was there: Explorer gives it a number. And moved on.
        let on = moved(r"C:\Films\film.mp4", r"C:\Old\film (2).mp4");
        assert_eq!(after(FILE, &[away, on]), Some(p(r"C:\Old\film (2).mp4")));
        // Other files' moves are none of its business.
        let other = moved(r"C:\Downloads\a.zip", r"C:\Films\a.zip");
        assert_eq!(after(FILE, &[other]), None);
    }

    #[test]
    fn to_another_drive_it_is_the_copy_once_the_file_is_deleted() {
        let made = |at: &str| Said::Made(p(at));
        let deleted = Said::Deleted(p(FILE));
        let copy = made(r"E:\Films\film.mp4");
        // A copy alone leaves the file where it is.
        assert_eq!(after(FILE, std::slice::from_ref(&copy)), None);
        assert_eq!(
            after(FILE, &[copy.clone(), deleted.clone()]),
            Some(p(r"E:\Films\film.mp4"))
        );
        // Made under a name of its own first, then named.
        let named = Said::Moved(p(r"E:\Films\film.mp4"), p(r"E:\Films\film (2).mp4"));
        assert_eq!(
            after(FILE, &[copy.clone(), named, deleted.clone()]),
            Some(p(r"E:\Films\film (2).mp4"))
        );
        // Two of its name, or none: not known.
        let twice = [copy, made(r"F:\film.mp4"), deleted.clone()];
        assert_eq!(after(FILE, &twice), None);
        assert_eq!(after(FILE, std::slice::from_ref(&deleted)), None);
        assert_eq!(after(FILE, &[made(r"E:\song.mp3"), deleted]), None);
    }

    #[test]
    fn the_recycle_bin_is_no_place_to_open_a_file_from() {
        assert!(in_the_bin(&p(r"C:\$RECYCLE.BIN\S-1-5-21-1\$RAB12CD.mp4")));
        assert!(!in_the_bin(&p(FILE)));
    }

    /// The whole way: a watch, a file moved in the test's own folder, and the shell told of it as
    /// Explorer tells it.
    #[test]
    fn a_watch_hears_where_a_file_went() {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::UI::Shell::{SHCNF_FLUSH, SHCNF_PATHW, SHChangeNotify};
        use windows_sys::Win32::UI::WindowsAndMessaging::GetShellWindow;
        // SAFETY: a plain query. Without a shell (a build server) nobody tells anything.
        if unsafe { GetShellWindow() }.is_null() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("ddm-moved-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("away")).unwrap();
        // As the shell writes it: the temporary folder may be given by a short name.
        let dir = p(dir
            .canonicalize()
            .unwrap()
            .to_str()
            .unwrap()
            .trim_start_matches(r"\\?\"));
        let (from, to) = (dir.join("film.mp4"), dir.join("away").join("film.mp4"));
        std::fs::write(&from, b"film").unwrap();
        let watch = Watch::start().expect("the shell tells");
        std::fs::rename(&from, &to).unwrap();
        let wide = |p: &Path| -> Vec<u16> { p.as_os_str().encode_wide().chain(Some(0)).collect() };
        let (a, b) = (wide(&from), wide(&to));
        // SAFETY: two paths that end in a NUL, alive for the call.
        unsafe {
            SHChangeNotify(
                SHCNE_RENAMEITEM,
                SHCNF_PATHW | SHCNF_FLUSH,
                Some(a.as_ptr().cast()),
                Some(b.as_ptr().cast()),
            );
        }
        let mut went = Vec::new();
        watch.follow(vec![(p("as given"), from)], |given, to| {
            went.push((given, to));
        });
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(went, [(p("as given"), Some(to))]);
    }
}
