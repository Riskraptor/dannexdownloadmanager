//! A download's end: the whole part file hashed and checked against the link's hash, said in the
//! log; then put in place under its name (a free one if that is taken). A file whose hash isn't
//! the link's has its wrong parts found by their hashes and downloaded again.

use super::run::fail;
use super::*;

pub(super) enum End {
    Done,
    /// Parts to download again (or stopped while checking): the run goes on.
    Again,
    Failed,
}

/// Whole-file checks that may each send parts to download again before the download fails.
const RECHECKS: u32 = 3;

pub(super) async fn finish(dl: &Arc<Dl>) -> End {
    let part = {
        let mut st = dl.st.lock().unwrap();
        st.phase = Phase::Verifying;
        push_event(
            &mut st.events,
            "Every part is here: checking the file's eD2k hash".into(),
        );
        st.part_path.clone()
    };
    // Written out and closed (no longer sparse: its holes allocated, as the engine leaves its
    // files): read whole, then renamed.
    let size = dl.size();
    let flushed = dl.file.lock().unwrap().take().map(|f| {
        if size >= mdm_engine::sparse::MIN_SIZE {
            mdm_engine::sparse::set(&f, false);
        }
        f.sync_all()
    });
    if let Some(Err(e)) = flushed {
        fail(
            dl,
            Failure::Disk(e.to_string()),
            format!("The part file: {e}"),
        );
        return End::Failed;
    }
    let stop = dl.stop.clone();
    let path = part.clone();
    let hashed =
        tokio::task::spawn_blocking(move || hash::hash_file(&path, &|| stop.is_cancelled()))
            .await
            .map_err(std::io::Error::other)
            .and_then(|r| r);
    let file_hash = match hashed {
        Ok(Some(h)) => h,
        // Stopped meanwhile: the run ends there, and checks again next time.
        Ok(None) => return reopen(dl, &part),
        Err(e) => {
            fail(
                dl,
                Failure::Disk(e.to_string()),
                format!("Reading the part file: {e}"),
            );
            return End::Failed;
        }
    };
    let want = dl.link.hash;
    if file_hash.matches(&want) {
        let hex = dl.link.hash_hex();
        tracing::info!(
            "ed2k: {:?}: the file's eD2k hash matches the link ({hex})",
            dl.link.name
        );
        dl.event(format!("The file's eD2k hash matches the link ({hex})"));
        return place(dl, &part).await;
    }

    // Which parts are wrong, by their hashes.
    let mut st = dl.st.lock().unwrap();
    let wrong: Vec<usize> = match &st.hashset {
        Some(set) if set.len() == file_hash.parts.len() => (0..set.len())
            .filter(|i| set[*i] != file_hash.parts[*i])
            .collect(),
        _ => Vec::new(),
    };
    st.rechecks += 1;
    if wrong.is_empty() || st.rechecks > RECHECKS {
        drop(st);
        fail(
            dl,
            Failure::HashMismatch,
            "The finished file's eD2k hash isn't the link's".into(),
        );
        return End::Failed;
    }
    for p in &wrong {
        st.parts.failed(*p);
    }
    st.dirty = true;
    st.phase = Phase::Searching;
    let list: Vec<String> = wrong.iter().map(|p| (p + 1).to_string()).collect();
    push_event(
        &mut st.events,
        format!(
            "The file's hash isn't the link's: part(s) {} download again",
            list.join(", ")
        ),
    );
    drop(st);
    reopen(dl, &part)
}

/// The part file opened again for the run to go on.
fn reopen(dl: &Arc<Dl>, part: &Path) -> End {
    match std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(part)
    {
        Ok(f) => {
            *dl.file.lock().unwrap() = Some(f);
            End::Again
        }
        Err(e) => {
            fail(
                dl,
                Failure::Disk(e.to_string()),
                format!("The part file: {e}"),
            );
            End::Failed
        }
    }
}

/// The checked file put in place under its name, or the next free one; its state removed.
async fn place(dl: &Arc<Dl>, part: &Path) -> End {
    let dest = free(&dl.dest);
    let (from, to) = (part.to_path_buf(), dest.clone());
    let stop = dl.stop.clone();
    let placed = tokio::task::spawn_blocking(move || {
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir)?;
        }
        mdm_engine::naming::place_file_at(&from, &to, &|| stop.is_cancelled(), &|_, _| {})
    })
    .await
    .map_err(std::io::Error::other)
    .and_then(|r| r);
    // Where it went (a file that took the name during a copy onto another drive: a numbered one).
    let dest = match placed {
        Ok(at) => at,
        Err(e) => {
            if dl.stopping() {
                return reopen(dl, part);
            }
            fail(
                dl,
                Failure::Disk(e.to_string()),
                format!("Putting the file in place: {e}"),
            );
            return End::Failed;
        }
    };
    let state = {
        let mut st = dl.st.lock().unwrap();
        st.placed = Some(dest.clone());
        st.phase = Phase::Done;
        st.dirty = false;
        push_event(&mut st.events, format!("Saved as {}", dest.display()));
        st.state_path.clone()
    };
    let _ = std::fs::remove_file(&state);
    mdm_engine::naming::tidy_folder_of(&state);
    mdm_engine::naming::tidy_folder_of(part);
    End::Done
}

/// `dest`, or a free name beside it when a file is there already.
fn free(dest: &Path) -> PathBuf {
    if !dest.exists() {
        return dest.to_path_buf();
    }
    let dir = dest.parent().unwrap_or(Path::new("."));
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    mdm_engine::naming::unique_path(dir, &name)
}
