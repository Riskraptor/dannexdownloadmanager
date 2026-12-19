//! The room on a drive with the downloads under way counted in: what they still have to write
//! there isn't free any more, though the system says so (their part files are sparse: they take
//! their space as it comes). Ten large files started together on a drive with room for five are
//! refused at their start then, not all of them half-way.

use std::sync::Weak;
use std::sync::atomic::AtomicU64;

use super::*;

/// What one running download still writes to one drive.
#[derive(Clone)]
struct Coming {
    id: u64,
    /// The drive ([`disk::volume_id`]).
    volume: u64,
    size: u64,
    /// The file it writes there as it comes; None: put there whole at the end, from another drive.
    part: Option<PathBuf>,
    who: Weak<Shared>,
}

static COMING: Mutex<Vec<Coming>> = Mutex::new(Vec::new());

fn all() -> std::sync::MutexGuard<'static, Vec<Coming>> {
    COMING.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a download asks room for.
#[derive(Clone, Copy)]
pub(super) enum Need {
    /// A new file of this size, with the margin a drive is left (`disk::check`).
    File(u64),
    /// The rest of one begun before: the margin was there when it began, and its last bytes
    /// aren't refused for it.
    Rest(u64),
}

/// A running download's share of a drive, given back when dropped (it ended, however it did).
pub(super) struct Held(u64);

impl Held {
    /// Its part file, named after the room was taken.
    pub(super) fn written_to(&self, part: &Path) {
        if let Some(c) = all().iter_mut().find(|c| c.id == self.0) {
            c.part = Some(part.to_owned());
        }
    }
}

impl Held {
    /// A resumed download, whose missing bytes fit: from here on what its part file of `size`
    /// bytes doesn't hold yet counts.
    pub(super) fn resumed(&self, size: u64, part: &Path) {
        self.written_to(part);
        if let Some(c) = all().iter_mut().find(|c| c.id == self.0) {
            c.size = size;
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        all().retain(|c| c.id != self.0);
    }
}

impl Coming {
    /// The bytes it still takes from the free space. By what its file takes on the drive, as the
    /// free space counts it (on a drive without sparse files all of it from the start), or what
    /// came in, whichever is more (a compressed folder).
    fn left(&self) -> u64 {
        let Some(part) = &self.part else {
            return self.size;
        };
        let got = self.who.upgrade().map_or(0, |s| {
            s.planner
                .lock()
                .unwrap()
                .as_ref()
                .map_or(0, Planner::downloaded)
        });
        self.size
            .saturating_sub(got.max(sparse::allocated(part).unwrap_or(0)))
    }
}

/// Room for a download in folder `dir`, the drive's free space less what the others write there;
/// counted as its own from now on. None: the drive can't be asked (the check is skipped, as
/// `disk::probe`'s).
pub(super) async fn take(
    dir: PathBuf,
    need: Need,
    shared: &Arc<Shared>,
) -> Result<Option<Held>, Error> {
    let who = Arc::downgrade(shared);
    let asked = move || {
        let volume = disk::volume_of(&dir)?;
        Some(match disk::volume_id(&dir) {
            Some(id) => take_on(&volume, id, need, who).map(Some),
            None => fits(&volume, need, 0).map(|()| None),
        })
    };
    disk::bounded(asked, disk::PROBE_TIMEOUT)
        .await
        .flatten()
        .unwrap_or(Ok(None))
}

fn take_on(volume: &disk::Volume, id: u64, need: Need, who: Weak<Shared>) -> Result<Held, Error> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    // Their files are looked at without the lock: a drive slow to answer holds up no other
    // download's end. One that came meanwhile counts whole.
    let there: Vec<Coming> = all().iter().filter(|c| c.volume == id).cloned().collect();
    let left: Vec<(u64, u64)> = there.iter().map(|c| (c.id, c.left())).collect();
    let mut coming = all();
    let others = coming
        .iter()
        .filter(|c| c.volume == id)
        .map(|c| match left.iter().find(|(i, _)| *i == c.id) {
            Some((_, left)) => *left,
            None => c.size,
        })
        .fold(0, u64::saturating_add);
    fits(volume, need, others)?;
    let (Need::File(size) | Need::Rest(size)) = need;
    let me = NEXT.fetch_add(1, Ordering::Relaxed);
    coming.push(Coming {
        id: me,
        volume: id,
        size,
        part: None,
        who,
    });
    Ok(Held(me))
}

/// Whether what is needed fits on `volume`, of whose free space `others` are spoken for.
fn fits(volume: &disk::Volume, need: Need, others: u64) -> Result<(), Error> {
    let on = |free: u64| match need {
        Need::File(size) => {
            let file_system = volume.file_system.clone();
            disk::check(&disk::Volume { free, file_system }, size)
        }
        Need::Rest(needed) if needed > free => Err(disk::Refusal::NoSpace { needed, free }),
        Need::Rest(_) => Ok(()),
    };
    on(volume.free)?;
    let (Need::File(needed) | Need::Rest(needed)) = need;
    on(volume.free.saturating_sub(others)).map_err(|_| Error::NoSpaceLeft {
        needed,
        free: volume.free,
        others,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive(free: u64) -> disk::Volume {
        disk::Volume {
            free,
            file_system: "NTFS".into(),
        }
    }

    /// Ten files started together don't start where five fit, and one that ended gives its room
    /// back.
    #[test]
    fn downloads_started_together_share_the_drive() {
        // A drive of this test alone.
        const ID: u64 = u64::MAX - 1;
        let volume = drive((5 << 30) + disk::MARGIN);
        let mut held = Vec::new();
        for n in 0..10 {
            match take_on(&volume, ID, Need::File(1 << 30), Weak::new()) {
                Ok(h) => held.push(h),
                Err(e) => {
                    assert!(n >= 5, "{n}: {e}");
                    assert!(
                        matches!(e, Error::NoSpaceLeft { others, .. } if others == 5 << 30),
                        "{e}"
                    );
                }
            }
        }
        assert_eq!(held.len(), 5);
        held.pop();
        assert!(take_on(&volume, ID, Need::File(1 << 30), Weak::new()).is_ok());
    }

    /// What is on the drive already isn't counted twice.
    #[test]
    fn what_is_written_is_no_longer_to_come() {
        const ID: u64 = u64::MAX - 2;
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("a.part");
        std::fs::write(&part, vec![1; 3 << 20]).unwrap();
        let held = take_on(&drive(1 << 40), ID, Need::File(4 << 20), Weak::new()).unwrap();
        held.written_to(&part);
        let left = all().iter().find(|c| c.volume == ID).unwrap().left();
        assert!((1..=1 << 20).contains(&left), "{left}");
    }

    /// A drive too small by itself says so without the others.
    #[test]
    fn a_file_too_big_for_the_drive_is_told_apart() {
        assert!(matches!(
            fits(&drive(10), Need::File(1 << 30), 5),
            Err(Error::NoSpace { .. })
        ));
        // The last bytes of one begun before go on a drive that is nearly full.
        assert!(fits(&drive(10), Need::Rest(10), 0).is_ok());
        assert!(fits(&drive(10), Need::Rest(10), 1).is_err());
    }
}
