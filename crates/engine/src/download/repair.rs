//! The finished file checked (its size, its hash, its pieces), the bad pieces downloaded again from
//! other sources (`verify_and_repair`), and the file put in its place.

use super::*;

/// What fetching bad pieces again needs (`verify_and_repair`): the download's last round of
/// connections, its resume state as last written, and the download's own token.
pub(super) struct Repair<'a> {
    pub(super) ctx: &'a Arc<Ctx>,
    pub(super) saved: &'a ResumeState,
    pub(super) cancel: &'a CancellationToken,
}

/// Rounds of fetching pieces that failed their check again before the download fails.
pub(super) const PIECE_ROUNDS: usize = 3;

/// Check the finished part file against `hash` (at most two files at once: it reads them
/// whole). No hash, nothing to do.
pub(super) async fn verify_part(
    shared: &Shared,
    part: &Path,
    hash: Option<&crate::verify::Hash>,
) -> Result<(), Error> {
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let Some(hash) = hash.cloned() else {
        return Ok(());
    };
    shared.set_state(State::Verifying);
    let _slot = SLOTS.acquire().await.map_err(|_| Error::Cancelled)?;
    let part = part.to_owned();
    let algo = hash.algo;
    let ok = tokio::task::spawn_blocking(move || crate::verify::matches(&part, &hash))
        .await
        .expect("verifier panicked")?;
    if ok {
        shared.event(format!("Checksum verified ({})", algo.name()));
        Ok(())
    } else {
        Err(Error::ChecksumMismatch(algo.name()))
    }
}

/// The hash a finished file is checked against, and whose word it is.
#[derive(Clone, Debug)]
pub(super) struct Expected {
    pub(super) hash: crate::verify::Hash,
    /// The server's, sent beside the file (`Digest`), not the person's: one that isn't the
    /// file's is told (`Doubt::Checksum`), and the file kept.
    pub(super) servers: bool,
}

impl Expected {
    /// The person's hash, else the one the server sent.
    pub(super) fn of(
        given: Option<&crate::verify::Hash>,
        servers: impl FnOnce() -> Option<crate::verify::Hash>,
    ) -> Option<Expected> {
        let of = |servers| move |hash| Expected { hash, servers };
        given
            .cloned()
            .map(of(false))
            .or_else(|| servers().map(of(true)))
    }

    /// `outcome` of checking the file against this hash: the server's own hash not being the
    /// file's is no failure.
    pub(super) fn settle(&self, outcome: Result<(), Error>, shared: &Shared) -> Result<(), Error> {
        match outcome {
            Err(Error::ChecksumMismatch(algo)) if self.servers => {
                shared.doubts(
                    Doubt::Checksum,
                    format!(
                        "The {algo} checksum the server sent isn't the file's; the file is kept"
                    ),
                );
                Ok(())
            }
            other => other,
        }
    }
}

/// Check the finished part file (`size` bytes): against the whole-file `checksum` first, and
/// when that fails or there is none, piece by piece against `pieces`. Bad pieces are fetched
/// again (`repair`: a round of connections over them alone, from other sources than those that
/// sent them, `Sources::blame`), up to `PIECE_ROUNDS` times. Without `repair` (one connection, no
/// ranges) bad pieces can only fail the download. A file whose pieces are all good but whose
/// whole-file hash isn't fails: no piece can be told then (the server's own hash is the wrong
/// one, `Expected::servers`).
pub(super) async fn verify_and_repair(
    shared: &Arc<Shared>,
    part: &Path,
    size: u64,
    checksum: Option<&Expected>,
    pieces: Option<&Arc<crate::verify::Pieces>>,
    repair: Option<Repair<'_>>,
) -> Result<(), Error> {
    let pieces = pieces.filter(|p| {
        let fits = p.fits(size);
        if !fits {
            shared.event("The piece hashes don't fit the file's size; not used".to_owned());
        }
        fits
    });
    let Some(pieces) = pieces else {
        let checked = verify_part(shared, part, checksum.map(|c| &c.hash)).await;
        return match checksum {
            Some(c) => c.settle(checked, shared),
            None => checked,
        };
    };
    let mut ctx = repair.as_ref().map(|r| r.ctx.clone());
    for round in 1..=PIECE_ROUNDS + 1 {
        if checksum.is_some() {
            match verify_part(shared, part, checksum.map(|c| &c.hash)).await {
                Ok(()) => return Ok(()),
                Err(Error::ChecksumMismatch(_)) => {}
                Err(e) => return Err(e),
            }
        }
        shared.set_state(State::Verifying);
        let bad = {
            let (part, p) = (part.to_owned(), pieces.clone());
            tokio::task::spawn_blocking(move || crate::verify::bad_pieces(&part, &p, size))
                .await
                .expect("verifier panicked")?
        };
        let algo = pieces.algo.name();
        if bad.is_empty() {
            if let Some(c) = checksum.filter(|c| !c.servers) {
                return Err(Error::ChecksumMismatch(c.hash.algo.name()));
            }
            shared.event(format!("All {} pieces verified ({algo})", pieces.count()));
            return Ok(());
        }
        shared.event(format!(
            "{} of {} pieces failed their {algo} check",
            bad.len(),
            pieces.count()
        ));
        let (Some(r), Some(last)) = (repair.as_ref(), ctx.as_ref()) else {
            return Err(Error::ChecksumMismatch(algo));
        };
        if round > PIECE_ROUNDS {
            return Err(Error::ChecksumMismatch(algo));
        }
        last.sources.blame(&bad, pieces, size, shared);
        // The bad pieces' bytes are no longer downloaded: the planner hands them out again.
        let ranges: Vec<(u64, u64)> = bad.iter().map(|&i| pieces.range(i, size)).collect();
        last.sources.forget(&ranges);
        let segments = reopened(&ranges, size);
        let mut planner = Planner::resume(size, last.opts.min_split, &segments)
            .map_err(|_| Error::BadState("bad pieces don't tile the file".into()))?;
        planner.set_preempt_after(PREEMPT_MIN);
        *shared.planner.lock().unwrap() = Some(planner);
        {
            let downloaded = shared.with_planner(|p| p.downloaded());
            let mut v = shared.view.lock().unwrap();
            v.state = State::Downloading;
            v.downloaded = downloaded;
        }
        shared.event(format!("Downloading {} pieces again", bad.len()));
        let next = Arc::new(last.again(r.cancel.child_token()));
        segmented(next.clone(), r.saved.clone(), None).await?;
        ctx = Some(next);
    }
    Err(Error::ChecksumMismatch(pieces.algo.name()))
}

/// A finished file's segments with `ranges` (`[from, to)`, in order, maybe touching) not
/// downloaded: the planner's state for fetching them again, tiling `[0, size)`.
pub(super) fn reopened(ranges: &[(u64, u64)], size: u64) -> Vec<crate::planner::SavedSegment> {
    use crate::planner::SavedSegment;
    let mut segments = Vec::new();
    let mut at = 0;
    for &(from, to) in ranges {
        let (from, to) = (from.min(size), to.min(size));
        if from > at {
            segments.push(SavedSegment {
                start: at,
                cursor: from,
                end: from,
            });
        }
        let start = from.max(at);
        if to > start {
            segments.push(SavedSegment {
                start,
                cursor: start,
                end: to,
            });
        }
        at = at.max(to);
    }
    if at < size {
        segments.push(SavedSegment {
            start: at,
            cursor: size,
            end: size,
        });
    }
    segments
}

/// Flush the part file (`files.0`) and put it in its place as `dest.0` (`naming::place_file`:
/// renamed, or copied safely from a temporary folder on another drive), then remove the resume
/// state (`files.1`) and the hidden `.ddm` folder they were in once empty. Off the async threads.
/// A file already at `dest.0` is replaced only when `dest.1` says it may be (`Options::may_replace`:
/// Redownload's own earlier copy); any other takes the next free numbered name.
/// The folder made again if it went meanwhile; one that can't be (a drive removed, an offline
/// share) fails the download with its data kept, to finish once it is back. A copy stopped
/// (`cancel`) leaves the part whole.
pub(super) async fn finish(
    shared: &Arc<Shared>,
    file: Arc<File>,
    files: (&Path, &Path),
    (dest, replace): (&Path, bool),
    size: u64,
    stamp: Option<std::time::SystemTime>,
    cancel: &CancellationToken,
) -> Result<Outcome, Error> {
    shared.set_state(State::Completing);
    // Not its own alone: LAN Boost or a paired phone may still be reading a range of it (the
    // download's file handed out while it ran). Sized, flushed and moved all the same (a file
    // open for reading is renamed with it on every system; their reads go on from it).
    let (part, state_file) = (files.0.to_owned(), files.1.to_owned());
    let (shared, dest, cancel) = (shared.clone(), dest.to_owned(), cancel.clone());
    tokio::task::spawn_blocking(move || {
        put_in_place(
            &shared,
            file,
            (&part, &state_file),
            (&dest, replace),
            size,
            stamp,
            &cancel,
        )
    })
    .await
    .map_err(|e| Error::Io(Arc::new(io::Error::other(e.to_string()))))?
}

/// [`finish`]'s work, on a blocking thread.
fn put_in_place(
    shared: &Shared,
    file: Arc<File>,
    (part, state_file): (&Path, &Path),
    (dest, replace): (&Path, bool),
    size: u64,
    stamp: Option<std::time::SystemTime>,
    cancel: &CancellationToken,
) -> Result<Outcome, Error> {
    file.set_len(size)?;
    // Every byte is written: a normal file again (nothing left to allocate).
    if size >= sparse::MIN_SIZE {
        sparse::set(&file, false);
    }
    file.sync_all()?;
    // The server's date (Options::server_time), set before the rename moves the file.
    if let Some(t) = stamp {
        let times = std::fs::FileTimes::new().set_modified(t).set_accessed(t);
        #[cfg(windows)]
        let times = {
            use std::os::windows::fs::FileTimesExt;
            times.set_created(t)
        };
        let _ = file.set_times(times);
    }
    drop(file);
    // Its folder, deleted meanwhile, is made again; a drive or share gone can't be.
    let folder = dest.parent().unwrap_or(Path::new("")).to_owned();
    if !folder.as_os_str().is_empty() && !folder.is_dir() {
        std::fs::create_dir_all(&folder).map_err(|_| Error::DestinationUnavailable(folder))?;
    }
    // Never replace a file that appeared at the destination meanwhile (rename replaces on
    // Windows): take the next free numbered name instead. Only Redownload's own earlier copy
    // is replaced (`replace`), now that the new one is whole: the rename swaps it in one step,
    // and a rename refused (the old file open in a player) fails with the new data kept.
    let dest = if dest.exists() && !replace {
        let dir = dest.parent().unwrap_or(Path::new("."));
        let name = dest
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("download");
        naming::unique_path(dir, name)
    } else {
        dest.to_owned()
    };
    let crossing = std::cell::Cell::new(false);
    // Where it went: `dest`, or a numbered name when a file took `dest` during a long copy.
    let dest = naming::place_file_at(part, &dest, &|| cancel.is_cancelled(), &|_, total| {
        if !crossing.replace(true) {
            shared.event(format!(
                "Copying the file to its folder on another drive ({})",
                disk::human(total)
            ));
        }
    })
    .map_err(|e| match e.kind() {
        io::ErrorKind::Interrupted if cancel.is_cancelled() => Error::Cancelled,
        _ => Error::from(e),
    })?;
    // Only now is the resume state obsolete.
    let _ = std::fs::remove_file(state_file);
    naming::tidy_folder_of(state_file);
    naming::tidy_folder_of(part);
    Ok(Outcome { path: dest, size })
}
