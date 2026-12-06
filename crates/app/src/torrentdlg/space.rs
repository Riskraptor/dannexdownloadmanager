//! Whether what is ticked fits where it goes: the folder's drive asked off the window's thread
//! (a network share can be slow to answer) whenever the folder changes, and every few seconds
//! while the window is open; the files ticked checked against it as they change
//! (`mdm_engine::disk::check`: the free space, and FAT32's 4 GB a file).

use std::path::Path;

use super::*;

/// How often the drive is asked again while nothing changes (another program writes there).
const AGAIN_AFTER: Duration = Duration::from_secs(5);

/// The drive of the folder last asked about.
#[derive(Default)]
pub(super) struct Space {
    /// The folder asked about, and when.
    asked: Option<(PathBuf, Instant)>,
    /// Its drive as last answered: the folder it was for, and the drive (None: unknown).
    answer: Answer,
}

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
}

impl Space {
    /// Ask about `folder`'s drive when it changed or the last answer is old; never waits.
    pub(super) fn ask(
        &mut self,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        folder: PathBuf,
    ) {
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

    /// Whether `bytes` in all, the largest file `largest`, fit on `folder`'s drive as last
    /// answered.
    pub(super) fn fit(&self, folder: &Path, bytes: u64, largest: u64) -> Fit {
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
