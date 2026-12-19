//! Dragging finished files out of DDM to another program (OLE drag and drop): copied where they are
//! let go, or moved with Shift held.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use windows::Win32::Foundation::{
    DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS,
};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_MOVE, DROPEFFECT_NONE, IDropSource, IDropSource_Impl,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_SHIFT, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_DataObject, ILCreateFromPathW, ILFree, SHCreateShellItemArrayFromIDLists, SHDoDragDrop,
};
use windows_core::{BOOL, HRESULT, PCWSTR};

use super::moved_files::{Watch, path_of};
use super::*;

/// A drag out of Download complete or the list is under way ([`drag_files_out`]): one at a
/// time, the mouse holds only one.
pub(super) static DRAGGING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// When the last drag out ended.
pub(super) static DRAG_ENDED: std::sync::Mutex<Option<std::time::Instant>> =
    std::sync::Mutex::new(None);

/// A drag out is under way, or ended a moment ago. Its keys are its own: Escape cancels the
/// drag in OLE's loop, on the drag's thread, while the window (whose thread the keys go to)
/// sees them too, often after the drag already ended, and must not take Escape as Close.
pub fn dragging_out() -> bool {
    use std::sync::atomic::Ordering;
    DRAGGING.load(Ordering::Acquire)
        || DRAG_ENDED
            .lock()
            .ok()
            .and_then(|t| *t)
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(500))
}

/// Start dragging `files` out of our window (to Explorer, a mail, a chat…): as copies, or with
/// `may_move` moved where they are let go with Shift held. `moved` is then told of each file that
/// went, as it was given: where to, or None when that can't be known (a program took it, the
/// Recycle Bin); from the drag's thread, and long after the drop when the files go to another
/// drive. DDM deletes none of them itself: a program that only copied one leaves it here. The
/// window is the one holding the mouse (the button is down on its grip: winit captured the mouse
/// for it), so it is the right one when several show the same title; else our window titled
/// `title`, given in the interface language, as it shows.
///
/// The drag runs on a thread of its own (#561): OLE's drag loop lasts as long as the button is
/// held, and each step calls the program under the pointer (its drop target, in its own process),
/// so on the window thread a busy or hung target, or a target that copies the file before it
/// answers the drop, froze every window until it answered. That thread shares the window
/// thread's input ([`with_shared_input`]): OLE reads the held button and takes the mouse from
/// there, as it did from the window thread.
pub fn drag_files_out(
    title: &str,
    files: Vec<PathBuf>,
    may_move: bool,
    moved: impl FnMut(PathBuf, Option<PathBuf>) + Send + 'static,
) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    let hwnd = own_capture()
        .or_else(|| find_own_window(title))
        .ok_or("window not found")? as isize;
    if DRAGGING.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    let started = with_shared_input("drag out", move |shared| {
        if !shared {
            tracing::warn!("drag out: the window's input isn't shared");
        }
        // Looked for here, beside the window (#743): a drive slow to answer doesn't hold it.
        let files = Files::of(files);
        // Moved only where they can be followed: listening from before the drop, as a move on one
        // drive is over before the drag is.
        let watch = may_move.then(Watch::start).flatten();
        if may_move && watch.is_none() {
            tracing::warn!("drag out: the shell won't say where files go: copies only");
        }
        let result = if files.0.is_empty() {
            Ok(false)
        } else {
            drag(&files, watch.is_some())
        };
        if let Ok(mut t) = DRAG_ENDED.lock() {
            *t = Some(std::time::Instant::now());
        }
        DRAGGING.store(false, Ordering::Release);
        // OLE's drag loop took the button's release, so the window never saw it: without it
        // the next press on the grip only ended the drag the window still thought was on, and
        // the grip worked every other time.
        release_button(hwnd as HWND);
        let moving = result.unwrap_or_else(|e| {
            tracing::warn!("drag out: {e}");
            false
        });
        // Once the window has its input back.
        move || {
            if let Some(watch) = watch.filter(|_| moving) {
                watch.follow(files.named(), moved);
            }
        }
    });
    if started.is_err() {
        DRAGGING.store(false, Ordering::Release);
    }
    started
}

/// Tell `hwnd` the left button is up, at the pointer, as Windows would have done had OLE's
/// drag loop not taken the release. A move first: the pointer left the window during the drag,
/// and a release with no pointer position is dropped before it reaches the interface.
pub(super) fn release_button(hwnd: HWND) {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    // The left button's flag in a mouse message's wParam (MK_LBUTTON, winuser.h).
    const MK_LBUTTON: usize = 0x0001;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, PostMessageW, WM_LBUTTONUP, WM_MOUSEMOVE,
    };
    let mut pt = POINT { x: 0, y: 0 };
    // SAFETY: reads into a local; `hwnd` is our own window (a closed one fails harmlessly).
    unsafe {
        GetCursorPos(&mut pt);
        ScreenToClient(hwnd, &mut pt);
    }
    let lparam = (((pt.y as u16 as u32) << 16) | pt.x as u16 as u32) as isize;
    // SAFETY: messages posted to our own window.
    unsafe {
        PostMessageW(hwnd, WM_MOUSEMOVE, MK_LBUTTON, lparam);
        PostMessageW(hwnd, WM_LBUTTONUP, 0, lparam);
    }
}

/// The files of a drag as the shell knows them: each as it was given, and its item list, freed with
/// this. A file that isn't there has none and is left out.
struct Files(Vec<(PathBuf, *mut ITEMIDLIST)>);

impl Files {
    fn of(files: Vec<PathBuf>) -> Files {
        use std::os::windows::ffi::OsStrExt;
        let item = |file: &PathBuf| {
            let full = std::path::absolute(file).ok()?;
            let wide: Vec<u16> = full.as_os_str().encode_wide().chain(Some(0)).collect();
            // SAFETY: a path that ends in a NUL, alive for the call.
            let item = unsafe { ILCreateFromPathW(PCWSTR(wide.as_ptr())) };
            (!item.is_null()).then_some(item)
        };
        let known = files.into_iter().filter_map(|f| item(&f).map(|i| (f, i)));
        Files(known.collect())
    }

    /// What Explorer itself would drag for them: the shell's own data object, with every format a
    /// program may ask for.
    fn data(&self) -> windows_core::Result<IDataObject> {
        let items: Vec<*const ITEMIDLIST> = self.0.iter().map(|(_, i)| i.cast_const()).collect();
        // SAFETY: item lists of ours, alive as long as `self`; the shell copies them.
        unsafe { SHCreateShellItemArrayFromIDLists(&items)?.BindToHandler(None, &BHID_DataObject) }
    }

    /// Each as it was given, and as the shell writes it.
    fn named(&self) -> Vec<(PathBuf, PathBuf)> {
        // SAFETY: item lists of ours, alive as long as `self`.
        let name = |(file, item): &(PathBuf, *mut ITEMIDLIST)| {
            unsafe { path_of(*item) }.map(|named| (file.clone(), named))
        };
        self.0.iter().filter_map(name).collect()
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        for (_, item) in &self.0 {
            // SAFETY: made by `ILCreateFromPathW` above, freed once.
            unsafe { ILFree(Some(*item)) };
        }
    }
}

/// What a drag does next, as the keys and the button stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    On,
    Drop,
    GiveUp,
    /// Shift was pressed or let go: the same drag from here, with the other offer.
    Again,
}

/// `moves`: the drag offers the files to be moved, as Shift was held when it began. What is offered
/// can't change during a drag, and the program under the pointer picks from it; offered only while
/// Shift is held, a move never happens without it.
fn step(escape: bool, keys: MODIFIERKEYS_FLAGS, may_move: bool, moves: bool) -> Step {
    let shift = keys.contains(MK_SHIFT);
    if escape {
        Step::GiveUp
    } else if keys.contains(MK_LBUTTON) {
        if may_move && shift != moves {
            Step::Again
        } else {
            Step::On
        }
    } else if moves && !shift {
        // Both let go at once: not the move that is still offered.
        Step::GiveUp
    } else {
        Step::Drop
    }
}

/// What the program under the pointer may do with the files.
fn offered(moves: bool) -> DROPEFFECT {
    if moves {
        DROPEFFECT_COPY | DROPEFFECT_MOVE
    } else {
        DROPEFFECT_COPY
    }
}

/// OLE's questions during a drag, and how it ended.
#[windows_core::implement(IDropSource)]
struct Source {
    may_move: bool,
    moves: bool,
    ended: Arc<OnceLock<Step>>,
}

impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        let step = step(escape.as_bool(), keys, self.may_move, self.moves);
        if step != Step::On {
            let _ = self.ended.set(step);
        }
        match step {
            Step::On => HRESULT(0),
            Step::Drop => DRAGDROP_S_DROP,
            Step::GiveUp | Step::Again => DRAGDROP_S_CANCEL,
        }
    }

    /// Windows' own pointers: a plus for a copy, none for a move.
    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// The drag itself, on the thread [`drag_files_out`] started (OLE initialised there). True when the
/// files were let go to be moved, which may still go on.
fn drag(files: &Files, may_move: bool) -> windows_core::Result<bool> {
    let mut moves = false;
    loop {
        let ended = Arc::new(OnceLock::new());
        let source: IDropSource = Source {
            may_move,
            moves,
            ended: ended.clone(),
        }
        .into();
        // Made anew: the last one's was told what became of it.
        let data = files.data()?;
        // SAFETY: two objects of this thread's, alive for the call, which runs OLE's loop until the
        // button is let go. Without a window the shell draws the files as Explorer does.
        let done = unsafe { SHDoDragDrop(None, &data, &source, offered(moves))? };
        match ended.get() {
            Some(Step::Again) => moves = !moves,
            // Copied, though it was offered to be moved: the files stay.
            Some(Step::Drop) => return Ok(moves && done & DROPEFFECT_COPY == DROPEFFECT_NONE),
            _ => return Ok(false),
        }
    }
}

/// Run `work` on a new thread named `name`, with OLE (a single-threaded apartment) and the
/// calling thread's input state: the keys and mouse buttons held, the mouse capture and the
/// focus (AttachThreadInput), as a modal loop like OLE's drag needs when the button went down in
/// the caller's window. `work` is told whether the input is shared. Returns at once; the input
/// is detached when `work` ends, then what `work` gave back runs, and OLE is closed. The caller has
/// a message queue (a window thread).
pub(super) fn with_shared_input<After: FnOnce()>(
    name: &str,
    work: impl FnOnce(bool) -> After + Send + 'static,
) -> Result<(), String> {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, PM_NOREMOVE, PeekMessageW};
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn OleInitialize(reserved: *mut c_void) -> i32;
        fn OleUninitialize();
    }
    // SAFETY: a plain query.
    let caller = unsafe { GetCurrentThreadId() };
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            // SAFETY: OLE for this new thread, closed below on the same thread when it took.
            let ole = unsafe { OleInitialize(std::ptr::null_mut()) } >= 0;
            // A thread is given its message queue by its first window call, and only threads
            // with one can share input: a look at the (empty) queue makes it.
            // SAFETY: a read into a local MSG; nothing is removed.
            let mut msg: MSG = unsafe { zeroed() };
            unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE) };
            // SAFETY: plain calls with two live threads of this process; undone below.
            let me = unsafe { GetCurrentThreadId() };
            let attached = unsafe { AttachThreadInput(me, caller, 1) } != 0;
            let after = work(attached);
            if attached {
                // SAFETY: as above.
                unsafe { AttachThreadInput(me, caller, 0) };
            }
            after();
            if ole {
                // SAFETY: matches the OleInitialize above, on this thread.
                unsafe { OleUninitialize() };
            }
        })
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod drag_thread_tests {
    use super::*;

    /// The drag's thread (#561): another thread than the window's, which goes on at once, in a
    /// single-threaded apartment (OLE's drag needs one), sharing the window thread's input.
    #[test]
    fn the_drag_runs_beside_the_window_thread_with_its_input() {
        use windows_sys::Win32::System::Com::{APTTYPE, APTTYPEQUALIFIER, CoGetApartmentType};
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, PM_NOREMOVE, PeekMessageW};
        // This test's thread stands for the window thread: it has a message queue.
        // SAFETY: a read into a local MSG; nothing is removed.
        let mut msg: MSG = unsafe { zeroed() };
        unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE) };
        // SAFETY: a plain query.
        let window_thread = unsafe { GetCurrentThreadId() };
        let (tx, rx) = std::sync::mpsc::channel();
        let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
        with_shared_input("drag test", move |shared| {
            // Held until the caller has gone on: the work doesn't hold the caller up.
            go_rx.recv().unwrap();
            let mut kind: APTTYPE = 0;
            let mut qualifier: APTTYPEQUALIFIER = 0;
            // SAFETY: reads into two locals.
            let hr = unsafe { CoGetApartmentType(&mut kind, &mut qualifier) };
            // SAFETY: a plain query.
            let me = unsafe { GetCurrentThreadId() };
            tx.send((me, shared, hr, kind)).unwrap();
            || {}
        })
        .unwrap();
        go_tx.send(()).unwrap();
        let (me, shared, hr, kind) = rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        assert_ne!(me, window_thread);
        assert!(shared, "the input is shared with the window thread");
        assert_eq!(hr, 0);
        // APTTYPE_STA (0); the first apartment of the process would be APTTYPE_MAINSTA (3).
        assert!(
            kind == 0 || kind == 3,
            "a single-threaded apartment, not {kind}"
        );
    }

    /// Moved only while Shift is held, and only when the files may be moved at all.
    #[test]
    fn a_move_is_offered_while_shift_is_held() {
        let none = MODIFIERKEYS_FLAGS(0);
        let held = MK_LBUTTON;
        let shift = MK_LBUTTON | MK_SHIFT;
        // What is offered is what was asked for with the keys as they are.
        assert_eq!(step(false, held, true, false), Step::On);
        assert_eq!(step(false, shift, true, false), Step::Again);
        assert_eq!(step(false, shift, true, true), Step::On);
        assert_eq!(step(false, held, true, true), Step::Again);
        // Let go: a copy, or with Shift a move.
        assert_eq!(step(false, none, true, false), Step::Drop);
        assert_eq!(step(false, MK_SHIFT, true, true), Step::Drop);
        // Shift let go in the same moment: no move.
        assert_eq!(step(false, none, true, true), Step::GiveUp);
        // A download that isn't complete, or files nobody could follow: Shift changes nothing.
        assert_eq!(step(false, shift, false, false), Step::On);
        assert_eq!(step(false, MK_SHIFT, false, false), Step::Drop);
        // Escape gives it up, whatever is held.
        assert_eq!(step(true, shift, true, true), Step::GiveUp);

        assert_eq!(offered(false), DROPEFFECT_COPY);
        assert_eq!(offered(true), DROPEFFECT_COPY | DROPEFFECT_MOVE);
    }

    /// `file` let go on `folder`, as Explorer's window hands a drop on: with what the drag offers
    /// and the keys held. What became of it, as the folder answers.
    fn let_go(file: &std::path::Path, folder: &std::path::Path, moves: bool) -> DROPEFFECT {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::Foundation::POINTL;
        use windows::Win32::System::Ole::IDropTarget;
        use windows::Win32::UI::Shell::{BHID_SFUIObject, IShellItem, SHCreateItemFromParsingName};
        let files = Files::of(vec![file.to_owned()]);
        let wide: Vec<u16> = folder.as_os_str().encode_wide().chain(Some(0)).collect();
        let keys = if moves {
            MK_SHIFT
        } else {
            MODIFIERKEYS_FLAGS(0)
        };
        let at = POINTL { x: 0, y: 0 };
        let mut effect = offered(moves);
        // SAFETY: a path that ends in a NUL and objects of this thread's, alive for the calls.
        unsafe {
            let item: IShellItem =
                SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).unwrap();
            let target: IDropTarget = item.BindToHandler(None, &BHID_SFUIObject).unwrap();
            let data = files.data().unwrap();
            target
                .DragEnter(&data, keys | MK_LBUTTON, at, &mut effect)
                .unwrap();
            effect = offered(moves);
            target.Drop(&data, keys, at, &mut effect).unwrap();
        }
        effect
    }

    /// The whole way but for the pointer: the files as DDM drags them, taken by a folder. Without
    /// Shift it gets a copy; with it the file itself, and the shell says where that is.
    #[test]
    fn a_folder_takes_the_file_only_with_shift() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetShellWindow, MSG, PM_NOREMOVE, PeekMessageW,
        };
        // SAFETY: plain queries; the second makes this thread's message queue.
        unsafe {
            // Without a shell (a build server) nobody tells where a file went.
            if GetShellWindow().is_null() {
                return;
            }
            let mut msg: MSG = zeroed();
            PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        }
        let dir = std::env::temp_dir().join(format!("ddm-let-go-{}", std::process::id()));
        let (file, folder) = (dir.join("film.mp4"), dir.join("away"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(&file, b"film").unwrap();
        let there = folder.join("film.mp4");
        let wait = std::time::Duration::from_secs(20);

        let (tx, rx) = std::sync::mpsc::channel();
        let (from, onto, told) = (file.clone(), folder.clone(), tx.clone());
        with_shared_input("copy test", move |_| {
            let done = let_go(&from, &onto, false);
            move || told.send((done, None)).unwrap()
        })
        .unwrap();
        let (done, _) = rx.recv_timeout(wait).unwrap();
        assert_eq!(done, DROPEFFECT_COPY);
        let since = std::time::Instant::now();
        while !there.exists() && since.elapsed() < wait {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(there.exists() && file.exists(), "a copy");
        std::fs::remove_file(&there).unwrap();

        let (from, onto) = (file.clone(), folder.clone());
        with_shared_input("move test", move |_| {
            let watch = Watch::start().expect("the shell tells");
            let named = Files::of(vec![from.clone()]).named();
            let done = let_go(&from, &onto, true);
            move || {
                watch.follow(named, |_, to| tx.send((done, to)).unwrap());
            }
        })
        .unwrap();
        let (done, to) = rx.recv_timeout(wait).unwrap();
        assert_eq!(done & DROPEFFECT_COPY, DROPEFFECT_NONE);
        assert!(there.exists() && !file.exists(), "moved");
        // As the shell writes it: the temporary folder may be given by a short name.
        let same = |p: &std::path::Path| p.canonicalize().unwrap();
        assert_eq!(same(&to.expect("where it went")), same(&there));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same, asked as OLE asks it.
    #[test]
    fn the_drag_s_source_answers_and_remembers_how_it_ended() {
        let ended = Arc::new(OnceLock::new());
        let source: IDropSource = Source {
            may_move: true,
            moves: false,
            ended: ended.clone(),
        }
        .into();
        // SAFETY: plain calls of an object of this test's.
        unsafe {
            assert_eq!(source.QueryContinueDrag(false, MK_LBUTTON), HRESULT(0));
            assert_eq!(ended.get(), None);
            assert_eq!(
                source.QueryContinueDrag(false, MK_LBUTTON | MK_SHIFT),
                DRAGDROP_S_CANCEL
            );
            assert_eq!(ended.get(), Some(&Step::Again));
            assert_eq!(
                source.GiveFeedback(DROPEFFECT_MOVE),
                DRAGDROP_S_USEDEFAULTCURSORS
            );
        }
    }

    /// The files are handed over as Explorer's own drag does; one that isn't there is left out.
    #[test]
    fn the_shell_has_a_data_object_for_the_files() {
        use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
        use windows::Win32::System::Ole::{CF_HDROP, OleInitialize, OleUninitialize};
        let dir = std::env::temp_dir().join(format!("ddm-drag-{}", std::process::id()));
        let there = [dir.join("a.txt"), dir.join("in").join("b.txt")];
        std::fs::create_dir_all(dir.join("in")).unwrap();
        there.iter().for_each(|f| std::fs::write(f, b"x").unwrap());
        // SAFETY: OLE for this test's thread, closed at the end, after its objects are gone.
        unsafe { OleInitialize(None).unwrap() };
        {
            let files = Files::of(vec![
                there[0].clone(),
                dir.join("gone.txt"),
                there[1].clone(),
            ]);
            let named = files.named();
            assert_eq!(named.len(), 2);
            for (file, (given, shell)) in there.iter().zip(&named) {
                assert_eq!(given, file);
                assert_eq!(shell.file_name(), file.file_name());
            }
            let data = files.data().unwrap();
            let list = FORMATETC {
                cfFormat: CF_HDROP.0,
                ptd: std::ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_HGLOBAL.0 as u32,
            };
            // SAFETY: a plain question about a format.
            assert_eq!(unsafe { data.QueryGetData(&list) }, HRESULT(0));
        }
        // SAFETY: the other half of the call above.
        unsafe { OleUninitialize() };
        let _ = std::fs::remove_dir_all(&dir);
    }
}
