//! Whether what is ticked can go where it is to go: the folder's drive asked off the window's
//! thread (a network share can be slow to answer) whenever the folder changes, and every few
//! seconds while the window is open; the files ticked checked against it as they change
//! (`mdm_engine::disk::check`: the free space, and FAT32's 4 GB a file); and the folder tried
//! once, with a file written and removed, so one DDM may not save in is told before the download.

use std::path::Path;

use super::*;

/// How often the drive is asked again while nothing changes (another program writes there).
const AGAIN_AFTER: Duration = Duration::from_secs(5);

/// How long a folder stands before it is tried: one being typed isn't at each letter.
const STANDS: Duration = Duration::from_millis(600);

/// The folder last asked about: its drive, and whether it takes files.
#[derive(Default)]
pub(super) struct Space {
    /// The folder asked about, and when.
    asked: Option<(PathBuf, Instant)>,
    /// Its drive as last answered: the folder it was for, and the drive (None: unknown).
    answer: Answer,
    /// The folder as it stands, and since when.
    stands: Option<(PathBuf, Instant)>,
    /// The folder last tried, and when.
    tried: Option<(PathBuf, Instant)>,
    /// What that came to: why it takes no files (None: it does).
    locked: Locked,
}

/// A try's answer, for the folder tried (None: none yet).
type Locked = Arc<Mutex<Option<(PathBuf, Option<String>)>>>;

/// A drive's answer, for the folder asked about (None: not known).
type Answer = Arc<Mutex<Option<(PathBuf, Option<mdm_engine::disk::Volume>)>>>;

/// What the line under the list says of the drive.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Fit {
    /// Not known yet (being asked, or a folder the system can't say of).
    Unknown,
    /// It fits: the bytes free.
    Fits(u64),
    /// It doesn't, and why (in the interface's words).
    Refused(String),
    /// DDM can't save in that folder, and why.
    Locked(String),
}

impl Space {
    /// Ask about `folder` and its drive when it changed or the last answer is old; never waits.
    pub(super) fn ask(
        &mut self,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        folder: PathBuf,
    ) {
        self.try_out(rt, ctx, &folder);
        let fresh = self
            .asked
            .as_ref()
            .is_some_and(|(f, at)| *f == folder && at.elapsed() < AGAIN_AFTER);
        if fresh {
            return;
        }
        self.asked = Some((folder.clone(), Instant::now()));
        let (slot, repaint) = (self.answer.clone(), ctx.clone());
        crate::launch::blocking(rt, move || {
            let volume = mdm_engine::disk::volume_of(&folder);
            *slot.lock().unwrap() = Some((folder, volume));
            repaint.request_repaint();
        });
        ctx.request_repaint_after(AGAIN_AFTER);
    }

    /// Try `folder` once it stands, and again while it refuses (its drive plugged in, its rights
    /// changed).
    fn try_out(&mut self, rt: &tokio::runtime::Handle, ctx: &egui::Context, folder: &Path) {
        if self.stands.as_ref().is_none_or(|(f, _)| f != folder) {
            self.stands = Some((folder.to_owned(), Instant::now()));
        }
        let known = self.tried.as_ref().filter(|(f, _)| f == folder);
        if known
            .is_some_and(|(_, at)| self.locked_for(folder).is_none() || at.elapsed() < AGAIN_AFTER)
        {
            return;
        }
        let stood = self.stands.as_ref().map_or(STANDS, |(_, at)| at.elapsed());
        if stood < STANDS {
            ctx.request_repaint_after(STANDS - stood);
            return;
        }
        self.tried = Some((folder.to_owned(), Instant::now()));
        let (slot, repaint, folder) = (self.locked.clone(), ctx.clone(), folder.to_owned());
        crate::launch::blocking(rt, move || {
            let why = mdm_engine::disk::takes_files(&folder).err();
            let why = why.map(|e| crate::errors::io(&e));
            *slot.lock().unwrap() = Some((folder, why));
            repaint.request_repaint();
        });
    }

    /// Why `folder` takes no files, as last tried.
    fn locked_for(&self, folder: &Path) -> Option<String> {
        let tried = self.locked.lock().unwrap();
        let (asked, why) = tried.as_ref()?;
        (asked == folder).then(|| why.clone()).flatten()
    }

    /// Whether `bytes` in all, the largest file `largest`, can go into `folder`, as last
    /// answered.
    pub(super) fn fit(&self, folder: &Path, bytes: u64, largest: u64) -> Fit {
        if let Some(why) = self.locked_for(folder) {
            return Fit::Locked(why);
        }
        let answer = self.answer.lock().unwrap();
        let Some((asked, Some(v))) = answer.as_ref() else {
            return Fit::Unknown;
        };
        if asked != folder {
            return Fit::Unknown;
        }
        fit_on(v, bytes, largest)
    }
}

/// Whether `bytes` in all, the largest file `largest`, fit on volume `v`.
pub(super) fn fit_on(v: &mdm_engine::disk::Volume, bytes: u64, largest: u64) -> Fit {
    let refused = mdm_engine::disk::check(v, largest)
        .and_then(|()| mdm_engine::disk::check(v, bytes))
        .err();
    match refused {
        None => Fit::Fits(v.free),
        Some(r) => Fit::Refused(crate::errors::describe(&mdm_engine::Error::from(r))),
    }
}
