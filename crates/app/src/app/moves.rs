//! Moving downloads: Move/Rename for one or several, a finished file or what came in of a paused
//! one moved on a thread of its own, and the free place a download takes in its new folder.

use super::*;

/// A file move's answer, from its thread.
pub(super) type MoveDone = std::sync::mpsc::Receiver<Result<(), String>>;

impl App {
    /// Move a download to `target` (its name too): a finished file moves on a thread of its
    /// own (a copy to another drive takes a while), what came in of a paused one goes along the
    /// same way, one not started just takes the new place. A failure says why.
    pub(super) fn start_move(&mut self, id: u64, target: PathBuf) {
        let Some(item) = self.item(id) else { return };
        if target == item.dest {
            return;
        }
        let finished = item.status == Status::Complete;
        if !finished && item.downloaded == 0 {
            take_place(item, target);
            self.dirty = true;
            return;
        }
        if !can_move(item) {
            return;
        }
        let ed2k = item.ed2k.as_ref().and_then(|e| e.file_link());
        // A part file made anew on another drive carries the mark its download gave it.
        let mark = mark_hook(&item.url, item.context.referer.as_deref());
        let (tx, rx) = std::sync::mpsc::channel();
        let from = item.dest.clone();
        let to = target.clone();
        item.note(crate::i18n::t("Moving the file..."));
        // A selection's files a few at a time: a copy to another drive is the drive's work, and
        // a thousand copies at once would only slow it.
        static MOVES: crate::launch::Line = crate::launch::Line::new("move-file", 2);
        MOVES.add(move || {
            let _ = tx.send(if finished {
                move_file(&from, &to)
            } else {
                move_data(&from, &to, ed2k.as_ref(), &mark)
            });
        });
        self.moving.push((id, target, rx));
    }

    /// Moves that finished: the download takes its new place, or the user is told why not.
    pub(super) fn poll_moves(&mut self) {
        let mut done = Vec::new();
        self.moving.retain(|(id, target, rx)| match rx.try_recv() {
            Ok(r) => {
                done.push((*id, target.clone(), r));
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for (id, target, r) in done {
            match r {
                Ok(()) => {
                    if let Some(item) = self.item(id) {
                        take_place(item, target.clone());
                    }
                    self.finished_moved(id, &target);
                    self.dirty = true;
                }
                Err(e) => {
                    if let Some(item) = self.item(id) {
                        item.note(crate::i18n::t("The file could not be moved"));
                    }
                    self.notice = Some((
                        crate::i18n::mark("Move/Rename"),
                        crate::i18n::fmt(
                            crate::i18n::t("The file could not be moved: {error}"),
                            &[("error", &e)],
                        ),
                    ));
                }
            }
            // Started while its data was on the way.
            if let Some(show) = self.start_moved.remove(&id) {
                self.start(id, show);
            }
        }
    }

    /// Whether download `id`'s files are on their way to another place, or being written to or
    /// read from a file for another computer.
    pub(super) fn waits_for_files(&self, id: u64) -> bool {
        self.moving.iter().any(|(m, ..)| *m == id) || self.carrying.has(id)
    }

    /// Whether download `id`, to be started, waits for its data to be in its new folder.
    pub(super) fn waits_for_move(&mut self, id: u64, show: bool) -> bool {
        let moving = self.waits_for_files(id);
        if moving {
            self.start_moved.insert(id, show);
        }
        moving
    }

    /// Move/Rename: a Save As box at the file's place; a finished file is moved there, one
    /// that hasn't started gets the new name and folder.
    pub(super) fn move_rename(&mut self, id: u64) {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        if !can_move(item) {
            // Said, not silently ignored (F2, Ctrl+M on a download that can't move).
            self.notice = Some(cant_move_notice());
            return;
        }
        let title = crate::i18n::t("Move/Rename").to_owned();
        let from = item
            .dest
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .to_path_buf();
        let name = item.file_name.clone();
        self.move_rename_for = Some(id);
        winui::start_pick(&self.ui_ctx, "app-move-rename", move || {
            rfd::FileDialog::new()
                .set_title(title)
                .set_directory(from)
                .set_file_name(name)
                .save_file()
        });
    }

    /// Move/Rename with several downloads selected (#333): their folder is asked for, not a name
    /// each.
    pub(super) fn move_many(&mut self, ids: Vec<u64>) {
        let can = ids
            .iter()
            .filter_map(|id| self.items.iter().find(|i| i.id == *id))
            .find(|i| can_move(i));
        let Some(first) = can else {
            self.notice = Some(cant_move_notice());
            return;
        };
        let title = crate::i18n::t("Move/Rename").to_owned();
        let from = first
            .dest
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .to_path_buf();
        self.move_many_for = ids;
        winui::start_pick(&self.ui_ctx, "app-move-many", move || {
            // Off-screen test runs have no folder dialog to answer.
            if let Some(dir) = std::env::var_os("MDM_TEST_MOVE_TO") {
                return Some(PathBuf::from(dir));
            }
            rfd::FileDialog::new()
                .set_title(title)
                .set_directory(from)
                .pick_folder()
        });
    }

    /// The several downloads' new folder: each that can go goes there, under its own name.
    pub(super) fn move_many_to(&mut self, ids: Vec<u64>, dir: PathBuf) {
        let mut stay = false;
        let mut moving = Vec::new();
        for id in ids {
            let Some(item) = self.items.iter().find(|i| i.id == id) else {
                continue;
            };
            if !can_move(item) {
                stay = true;
                continue;
            }
            if item.dest.parent() == Some(dir.as_path()) {
                continue;
            }
            moving.push((id, item.file_name.clone()));
        }
        self.dirty = true;
        if stay {
            self.notice = Some(cant_move_notice());
        }
        if !moving.is_empty() {
            // Their free names there are looked for beside the window (#743: `place_in` asks
            // the disk); they move once found.
            self.ask_beside(move || {
                let mut taken = std::collections::HashSet::new();
                Beside::Moves(
                    moving
                        .into_iter()
                        .map(|(id, name)| (id, place_in(&dir, &name, &mut taken)))
                        .collect(),
                )
            });
        }
    }
}

/// Move a file: a rename, else a copy and the original deleted (a copy whose original can't go,
/// in use, is taken back: the file stays in one place). The copy is written under a name of its
/// own (a part file's, which Clean Up Temporary Files knows) and takes `to`, a free name
/// (`place_in`), once it is whole: one cut short (the drive full or pulled out, DDM ended) is
/// never half a file under the download's name.
pub(super) fn move_file(from: &std::path::Path, to: &std::path::Path) -> Result<(), String> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_over(from, to)
}

/// [`move_file`] to another drive.
pub(super) fn copy_over(from: &std::path::Path, to: &std::path::Path) -> Result<(), String> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let part = to.with_file_name(format!(".move-{}-{n}.ddm.part", std::process::id()));
    let copied = std::fs::copy(from, &part).and_then(|_| {
        if to.exists() {
            return Err(std::io::ErrorKind::AlreadyExists.into());
        }
        std::fs::rename(&part, to)
    });
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&part);
        return Err(e.to_string());
    }
    std::fs::remove_file(from).map_err(|e| {
        let _ = std::fs::remove_file(to);
        e.to_string()
    })
}

/// What came in of a paused download moved, or why it stays.
fn move_data(
    from: &std::path::Path,
    to: &std::path::Path,
    ed2k: Option<&mdm_ed2k::FileLink>,
    mark: &mdm_engine::FileHook,
) -> Result<(), String> {
    use mdm_engine::relocate::{Stayed, unfinished};
    let moved = match ed2k {
        Some(link) => mdm_ed2k::move_unfinished(from, to, link, Some(mark)),
        None => unfinished(from, to, Some(mark)),
    };
    moved.map(|_| ()).map_err(|e| match e {
        Stayed::NoSpace { needed, free } => {
            crate::errors::describe(&mdm_engine::Error::NoSpace { needed, free })
        }
        Stayed::Io(e) => crate::errors::describe(&mdm_engine::Error::Io(std::sync::Arc::new(e))),
        e => e.to_string(),
    })
}

/// Whether Move/Rename can take a download now: a finished file, nothing of it come in yet, or
/// what came in can go along.
pub(super) fn can_move(i: &Item) -> bool {
    i.live.is_none() && (i.status == Status::Complete || i.downloaded == 0 || i.data_can_move())
}

/// What is said when a download whose file is being moved is deleted: the copy would be left
/// without a row, or the row without its file.
pub(super) fn still_moving_notice() -> (&'static str, String) {
    (
        crate::i18n::mark("Delete"),
        crate::i18n::t("A file that is being moved can be deleted once it is in its new place.")
            .to_owned(),
    )
}

/// What is said when a download can't move, or stays while the others of a selection move.
pub(super) fn cant_move_notice() -> (&'static str, String) {
    (
        crate::i18n::mark("Move/Rename"),
        crate::i18n::t(
            // i18n: Move/Rename on a download that can't be moved now
            "A running download can be moved once it is stopped; a partly downloaded video, gallery or torrent once it is finished.",
        )
        .to_owned(),
    )
}

/// Where one download of a selection goes in `dir`: a name free there (on disk, what
/// `naming::destination` checks) and not one the selection has taken (two not started under one
/// name have no file yet to be seen).
pub(super) fn place_in(
    dir: &std::path::Path,
    name: &str,
    taken: &mut std::collections::HashSet<PathBuf>,
) -> PathBuf {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    let mut at = mdm_engine::naming::destination(dir, name);
    let mut n = 1u32;
    while !taken.insert(at.clone()) {
        at = mdm_engine::naming::destination(dir, &format!("{stem} ({n}){ext}"));
        n += 1;
    }
    at
}

/// A download's new place (its name from it). A name the user gave is no longer the address's
/// guess (`Item::name_from_url`); another folder alone keeps the server's say.
pub(super) fn take_place(item: &mut Item, target: PathBuf) {
    let old_dest = item.dest.clone();
    if let Some(name) = target.file_name() {
        let name = name.to_string_lossy().into_owned();
        if name != item.file_name {
            item.name_from_url = false;
        }
        item.file_name = name;
    }
    if let Some(spec) = item.torrent.as_mut()
        && spec.folder == old_dest
    {
        spec.folder = target.clone();
    }
    if let Some(files) = item.written_files.as_mut() {
        for p in files {
            if let Ok(rel) = p.strip_prefix(&old_dest) {
                *p = target.join(rel);
            }
        }
    }
    if let Some(zip) = item.zip.as_mut() {
        zip.moved(&old_dest, &target);
    }
    item.dest = target;
}
