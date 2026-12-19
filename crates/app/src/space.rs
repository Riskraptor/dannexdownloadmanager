//! Whether a download can go where it is to go, for the windows that add one (Download File Info,
//! Add torrent): the folder's drive asked off the window's thread (a network share can be slow to
//! answer) whenever the folder changes, and every few seconds while the window is open; the bytes
//! checked against it as they change (`mdm_engine::disk::check`: the free space, less what the
//! other downloads still bring to that drive, and FAT32's 4 GB a file); and the folder tried
//! once, with a file written and removed, so one DDM may not save in is told before the download.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::model::{Item, Status};

/// How often the drive is asked again while nothing changes (another program writes there).
const AGAIN_AFTER: Duration = Duration::from_secs(5);

/// How long a folder stands before it is tried: one being typed isn't at each letter.
const STANDS: Duration = Duration::from_millis(600);

/// The folder last asked about: its drive, and whether it takes files.
#[derive(Default)]
pub(crate) struct Space {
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

/// A drive's answer, for the folder asked about: the drive (None: not known), and what the other
/// downloads still bring to it.
type Answer = Arc<Mutex<Option<(PathBuf, Option<mdm_engine::disk::Volume>, u64)>>>;

/// What a download still brings to the drive of its folder.
#[derive(Clone)]
struct Due {
    id: u64,
    folder: PathBuf,
    size: u64,
    /// What came in of it.
    got: u64,
    /// Its part file, while it runs: what the drive has given it already isn't free any more
    /// (all of it where files can't be sparse).
    part: Option<PathBuf>,
}

/// The downloads running or waiting to, as last noted.
static COMING: Mutex<(Option<Instant>, Vec<Due>)> = Mutex::new((None, Vec::new()));

/// Note which downloads run or wait to, for the windows that add one: each frame one of them is
/// open (looked at every few seconds).
pub(crate) fn note(items: &[Item]) {
    let mut noted = COMING.lock().unwrap_or_else(|e| e.into_inner());
    if noted.0.is_none_or(|at| at.elapsed() >= AGAIN_AFTER) {
        *noted = (Some(Instant::now()), Due::of(items));
    }
}

impl Due {
    fn of(items: &[Item]) -> Vec<Due> {
        items
            .iter()
            .filter(|i| i.status == Status::Queued || i.live.is_some())
            .filter_map(|i| {
                Some(Due {
                    id: i.id,
                    folder: i.dest.parent()?.to_owned(),
                    size: i.size?,
                    got: i.downloaded,
                    part: i
                        .live
                        .is_some()
                        .then(|| mdm_engine::naming::part_path(&i.dest)),
                })
            })
            .collect()
    }

    fn left(&self) -> u64 {
        let part = self.part.as_deref();
        let given = part
            .and_then(mdm_engine::sparse::allocated)
            .unwrap_or_default();
        self.size.saturating_sub(self.got.max(given))
    }
}

/// What the `coming` ones, but download `except`, still bring to the drive `folder` is on. Asks
/// the drives: beside the window.
fn coming_to(folder: &Path, coming: &[Due], except: Option<u64>) -> u64 {
    let mut same: HashMap<&Path, bool> = HashMap::new();
    coming
        .iter()
        .filter(|d| Some(d.id) != except)
        .filter(|d| {
            *same
                .entry(&d.folder)
                .or_insert_with(|| mdm_engine::disk::same_volume(folder, &d.folder) == Some(true))
        })
        .map(Due::left)
        .fold(0, u64::saturating_add)
}

/// What the line under the list says of the drive.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Fit {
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
    /// Ask about `folder` and its drive when it changed or the last answer is old, for download
    /// `me` if it runs already; never waits.
    pub(crate) fn ask(
        &mut self,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        folder: PathBuf,
        me: Option<u64>,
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
            let coming = match &volume {
                Some(_) => {
                    let coming = COMING.lock().unwrap_or_else(|e| e.into_inner()).1.clone();
                    coming_to(&folder, &coming, me)
                }
                None => 0,
            };
            *slot.lock().unwrap() = Some((folder, volume, coming));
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
    pub(crate) fn fit(&self, folder: &Path, bytes: u64, largest: u64) -> Fit {
        if let Some(why) = self.locked_for(folder) {
            return Fit::Locked(why);
        }
        let answer = self.answer.lock().unwrap();
        let Some((asked, Some(v), coming)) = answer.as_ref() else {
            return Fit::Unknown;
        };
        if asked != folder {
            return Fit::Unknown;
        }
        fit_on(v, bytes, largest, *coming)
    }
}

/// Whether `bytes` in all, the largest file `largest`, fit on volume `v`, to which other
/// downloads still bring `coming`.
pub(crate) fn fit_on(v: &mdm_engine::disk::Volume, bytes: u64, largest: u64, coming: u64) -> Fit {
    use mdm_engine::{Error, disk};
    let refused = disk::check(v, largest)
        .and_then(|()| disk::check(v, bytes))
        .map_err(Error::from)
        .and_then(|()| {
            let left = disk::Volume {
                free: v.free.saturating_sub(coming),
                file_system: v.file_system.clone(),
            };
            // Nothing to bring (a size not known): only the free space is shown.
            let room = bytes == 0 || disk::check(&left, bytes).is_ok();
            room.then_some(()).ok_or(Error::NoSpaceLeft {
                needed: bytes,
                free: v.free,
                others: coming,
            })
        })
        .err();
    match refused {
        None => Fit::Fits(v.free),
        Some(e) => Fit::Refused(crate::errors::describe(&e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file that would fit alone doesn't beside the downloads on their way to the same drive,
    /// and the window says so before it starts.
    #[test]
    fn downloads_on_their_way_take_their_room() {
        let drive = mdm_engine::disk::Volume {
            free: 10 << 30,
            file_system: "NTFS".into(),
        };
        assert_eq!(fit_on(&drive, 4 << 30, 4 << 30, 0), Fit::Fits(10 << 30));
        assert_eq!(fit_on(&drive, 0, 0, 12 << 30), Fit::Fits(10 << 30));
        let beside = fit_on(&drive, 4 << 30, 4 << 30, 7 << 30);
        assert!(matches!(beside, Fit::Refused(_)), "{beside:?}");
        // One download waiting to start, in a folder of the same drive not made yet.
        let dir = tempfile::tempdir().unwrap();
        let url = "http://files.test/a.zip".parse().unwrap();
        let dest = dir.path().join("new").join("a.zip");
        let mut item = Item::new(1, url, dest, crate::model::Category::General);
        (item.status, item.size) = (Status::Queued, Some(5));
        let items = [item];
        let coming = Due::of(&items);
        assert_eq!(coming_to(dir.path(), &coming, None), 5);
        assert_eq!(coming_to(dir.path(), &coming, Some(1)), 0);
    }
}
