//! The torrents librqbit saved, checked before a session restores them: names, trackers, files that
//! have gone, and a list a crash left unreadable.

use super::*;

/// Replace `path` with `bytes` through `tmp`, which is flushed to the disk before it takes
/// `path`'s place: a crash or a power cut then leaves the old file or the new one, never
/// an empty one (a rename can reach the disk before the data it names). Only off the window's
/// thread: a sync can wait on everything else the disk has to write.
pub(crate) fn replace_file(path: &Path, tmp: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let written = std::fs::File::create(tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(tmp);
        return Err(e);
    }
    std::fs::rename(tmp, path)
}

/// librqbit's list of the torrents it saved, in the session folder (its JSON store).
pub(crate) const SESSION_FILE: &str = "session.json";

/// Whether librqbit can read its saved list: JSON with a `torrents` object. An empty
/// file (a write cut short by a crash or a power cut) or anything else stops the session from
/// starting, every time.
pub(crate) fn session_list_error(raw: &[u8]) -> Option<String> {
    match serde_json::from_slice::<serde_json::Value>(raw) {
        Err(e) => Some(e.to_string()),
        Ok(doc) if !doc.get("torrents").is_some_and(|t| t.is_object()) => {
            Some("no list of torrents in it".into())
        }
        Ok(_) => None,
    }
}

/// Move a saved list librqbit can't read aside, kept beside it as
/// `session.json.broken-<seconds since 1970>`, so the session starts with a new one. The list's
/// torrents aren't lost: the app adds each again from its own .torrent when it starts, and its
/// pieces already on disk are found again (their piece map, `<hash>.bitv`, stays where it is).
pub(crate) fn set_aside_broken(db: &Path, len: usize, why: &str) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut aside = db.with_file_name(format!("{SESSION_FILE}.broken-{secs}"));
    let mut n = 1;
    while aside.exists() {
        aside = db.with_file_name(format!("{SESSION_FILE}.broken-{secs}-{n}"));
        n += 1;
    }
    match std::fs::rename(db, &aside) {
        Ok(()) => tracing::warn!(
            "torrents: the saved torrent list {} could not be read ({len} bytes: {why}); kept as \
             {}, and the session starts with a new one. The download list's torrents are added \
             again from DDM's own .torrent copies when they start",
            db.display(),
            aside.display()
        ),
        Err(e) => tracing::warn!(
            "torrents: the saved torrent list {} could not be read ({len} bytes: {why}), nor moved \
             aside ({e})",
            db.display()
        ),
    }
}

/// Before librqbit restores its saved torrents (`session.json` and a `<hash>.torrent` for each,
/// in `dir`), take out the ones the name check refuses, and those saved without their .torrent
/// (whose names it can't check): the app adds those again itself, through `add` and its own
/// copy. So are those that were whole and whose files have gone (`share::lost`): restored, they
/// would fetch them all again with nobody asking. The rest keep only the trackers DDM may contact
/// (`trackers`, `proxied`), in the list and in their .torrent; an Internet Archive item added
/// before DDM knew them gets the Archive's web seed and trackers in its .torrent
/// (`archive::with_known`). Rewritten through a temporary file. A list librqbit couldn't read is
/// set aside ([`set_aside_broken`]); one that can't be opened is left to librqbit, whose error says
/// why. Each one kept tells `parking` its chosen files and folder (its files are opened as the
/// session restores it).
pub(crate) fn prepare_saved(
    dir: &Path,
    proxied: bool,
    parking: &parking::Registry,
    archive: &url::Url,
) {
    let db = dir.join(SESSION_FILE);
    let Ok(raw) = std::fs::read(&db) else {
        return;
    };
    if let Some(why) = session_list_error(&raw) {
        set_aside_broken(&db, raw.len(), &why);
        return;
    }
    let Ok(mut doc) = serde_json::from_slice::<serde_json::Value>(&raw) else {
        return;
    };
    let Some(saved) = doc.get_mut("torrents").and_then(|t| t.as_object_mut()) else {
        return;
    };
    let mut changed = false;
    saved.retain(|_, entry| {
        let Some(hash) = entry.get("info_hash").and_then(|h| h.as_str()) else {
            changed = true;
            return false;
        };
        let hash = hash.to_ascii_lowercase();
        let file = dir.join(format!("{hash}.torrent"));
        let bytes = std::fs::read(&file).ok().filter(|b| check_bytes(b).is_ok());
        let Some(bytes) = bytes else {
            for ext in ["torrent", "bitv"] {
                let _ = std::fs::remove_file(dir.join(format!("{hash}.{ext}")));
            }
            changed = true;
            return false;
        };
        let known = archive::with_known(&bytes, archive);
        let wanted = known.as_deref().unwrap_or(&bytes);
        if let Some(filtered) = trackers::filter_torrent(wanted, proxied).filter(|f| *f != bytes) {
            let _ = std::fs::write(&file, filtered);
        }
        if let Some(list) = entry.get_mut("trackers").and_then(|t| t.as_array_mut()) {
            let before = list.len();
            list.retain(|t| t.as_str().is_some_and(|t| trackers::allowed(t, proxied)));
            changed |= list.len() != before;
        }
        if let Some(folder) = entry.get("output_folder").and_then(|f| f.as_str()) {
            let files = entry.get("only_files").and_then(|f| f.as_array()).map(|f| {
                f.iter()
                    .filter_map(|i| i.as_u64().map(|i| i as usize))
                    .collect()
            });
            let folder = PathBuf::from(folder);
            let files: Option<Vec<usize>> = files;
            // Its piece map stays: should the files come back (a drive plugged in again), they
            // are checked on a sample, not in full.
            if std::fs::read(dir.join(format!("{hash}.bitv")))
                .is_ok_and(|map| share::lost(&bytes, &folder, files.as_deref(), &map))
            {
                tracing::info!("torrents: {hash} was whole and its files have gone: not restored");
                let _ = std::fs::remove_file(&file);
                changed = true;
                return false;
            }
            parking.want(&hash, files, folder);
        }
        true
    });
    if !changed {
        return;
    }
    let Ok(out) = serde_json::to_vec(&doc) else {
        return;
    };
    if let Err(e) = replace_file(&db, &dir.join("session.json.ddm-tmp"), &out) {
        tracing::warn!("torrents: the saved torrent list could not be rewritten: {e}");
    }
}
