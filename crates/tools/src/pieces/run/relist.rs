//! The list asked for again: for pieces whose addresses died, for a key that was refused.

use super::*;

/// One line for a list's refused pieces (their addresses expired together).
pub(super) fn dead(run: &Run, generation: u64, i: usize, e: &str) {
    if run.noted.swap(generation, Ordering::SeqCst) != generation {
        run.shared.note(format!("Piece {}: {e}", i + 1));
    }
}

/// The list asked for again after a refused piece of list `generation` (once for all
/// connections; at most 5 times, and not within 10 s of one that didn't help). True when there
/// is a newer list to try.
pub(super) async fn relist(run: &Run, generation: u64) -> bool {
    let mut asked = run.relisted.lock().await;
    if run.generation.load(Ordering::SeqCst) != generation {
        return true;
    }
    if asked.0 >= 5
        || asked
            .1
            .is_some_and(|t| t.elapsed() < Duration::from_secs(10))
    {
        return false;
    }
    asked.0 += 1;
    run.shared
        .note("Asking for the pieces' new addresses".into());
    let relist = run.relist.clone();
    let got = tokio::task::spawn_blocking(move || relist()).await;
    let n = run.pieces.lock().unwrap().len();
    match got {
        Ok(Ok(new)) if new.len() == n => {
            let keys = take_list(run, new).await;
            asked.1 = None;
            run.keep(&keys);
            true
        }
        Ok(Ok(new)) => {
            asked.1 = Some(Instant::now());
            run.shared.note(format!(
                "The new list has {} pieces instead of {n}",
                new.len()
            ));
            false
        }
        Ok(Err(e)) => {
            asked.1 = Some(Instant::now());
            run.shared.note(e.clone());
            *run.relist_failed.lock().unwrap() = Some(e);
            false
        }
        Err(_) => {
            asked.1 = Some(Instant::now());
            false
        }
    }
}

/// A refused key's list asked again, once for all the connections (the first one asks, the
/// others wait for its answer): first the playlist read again from its server (a key server may
/// answer only after its playlist was read, or once for each read), then, refused again, the
/// stream asked for again. True when there is a list to try, its refused keys asked anew.
pub(super) async fn key_relisted(run: &Run, generation: u64, e: &str) -> bool {
    let mut tries = run.key_relist.lock().await;
    // Another connection had it asked again since this piece's list: that list is the one to try.
    if run.generation.load(Ordering::SeqCst) != generation {
        return true;
    }
    if *tries >= 2 {
        return false;
    }
    let mut fresh = false;
    // The refusal said once; the steps after it say it came again.
    if *tries == 0 {
        run.shared.note(e.to_owned());
        *tries = 1;
        fresh = reread(run).await;
    }
    if !fresh {
        *tries = 2;
        fresh = relist(run, generation).await;
    }
    fresh
}

/// List `new` taken in place of the run's, its keys refused so far forgotten (asked again with
/// it), all at once for the connections: no piece of the new list meets an old refusal. The keys,
/// still held.
async fn take_list(run: &Run, new: Vec<Piece>) -> tokio::sync::MutexGuard<'_, Keys> {
    let mut keys = run.keys.lock().await;
    keys.retain(|_, k| k.is_ok());
    *run.pieces.lock().unwrap() = new;
    run.generation.fetch_add(1, Ordering::SeqCst);
    keys
}

/// The playlist read again from its server, as it is ([`Job::reread`]), its list taken even when
/// it is the same one: its keys are asked again after it. True when one came.
async fn reread(run: &Run) -> bool {
    let Some(reread) = run.reread.clone() else {
        return false;
    };
    run.shared
        .note("Reading the playlist again, then its key".into());
    let n = run.pieces.lock().unwrap().len();
    match tokio::task::spawn_blocking(move || reread()).await {
        Ok(Ok(new)) if new.len() == n => {
            drop(take_list(run, new).await);
            true
        }
        Ok(Ok(new)) => {
            run.shared.note(format!(
                "The playlist read again has {} pieces instead of {n}",
                new.len()
            ));
            false
        }
        Ok(Err(e)) => {
            run.shared.note(e);
            false
        }
        Err(_) => false,
    }
}
