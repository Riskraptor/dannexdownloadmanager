//! Downloads taken off the list, with their files or without: the files deleted beside the window
//! (#743), the folders DDM made for them pruned, and Delete's questions.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::*;
use crate::trash::Fate;

/// What replacing a download takes from the disk ([`replacement`]), as the window knows it:
/// read and removed beside the window ([`Removal::files`], [`Removal::run`]; #743).
pub(super) struct Removal {
    /// Its finished file, state and part file.
    pub(super) files: Vec<PathBuf>,
    /// A video's, with Options' overwrite: its folder and stem, whose files yt-dlp left are
    /// found there (`mdm_tools::video::own_files`), but none named after another download's
    /// name or stem and a dot there (`named`, lowercase).
    pub(super) yt_dlp: Option<(PathBuf, String, Arc<Vec<String>>)>,
    /// The other downloads' files (lowercase): never removed.
    pub(super) others: Arc<HashSet<String>>,
}

/// The files of the downloads that stay, for those that go to leave alone: read once for all
/// that go together. (Read for each, a thousand of ten thousand downloads deleted with their
/// files took a gigabyte of names, and the window waited for it.)
pub(super) struct Others {
    /// Their files (lowercase).
    files: Arc<HashSet<String>>,
    /// By folder (lowercase), what the names of the files another download may own start with:
    /// its name or stem, and a dot. Read only when a video goes.
    named: HashMap<String, Arc<Vec<String>>>,
}

impl Others {
    pub(super) fn of<'a>(stay: impl Iterator<Item = &'a Item>, a_video_goes: bool) -> Others {
        let mut files = HashSet::new();
        let mut named: HashMap<String, Vec<String>> = HashMap::new();
        for i in stay {
            files.insert(lowercase(&i.dest));
            if a_video_goes && let Some(folder) = i.dest.parent() {
                let names = [i.dest.file_name(), i.dest.file_stem()];
                let names = names.into_iter().flatten();
                named
                    .entry(lowercase(folder))
                    .or_default()
                    .extend(names.map(|n| format!("{}.", n.to_string_lossy().to_lowercase())));
            }
        }
        Others {
            files: Arc::new(files),
            named: named.into_iter().map(|(f, n)| (f, Arc::new(n))).collect(),
        }
    }
}

fn lowercase(p: &std::path::Path) -> String {
    p.to_string_lossy().to_lowercase()
}

impl Removal {
    /// The files to remove: those known, and a video's yt-dlp left, found in its folder. Reads
    /// the disk: for a thread other than the window's.
    pub(super) fn files(self) -> Vec<PathBuf> {
        let mut files = self.files;
        if let Some((dir, stem, named)) = &self.yt_dlp {
            for f in mdm_tools::video::own_files(dir, stem, true) {
                let name = f
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if !named.iter().any(|n| name.starts_with(n)) && !files.contains(&f) {
                    files.push(f);
                }
            }
            // The engine's pieces folders for its streams (#769), removed whole.
            for f in mdm_tools::video::own_folders(dir, stem) {
                let name = f
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if !named.iter().any(|n| name.starts_with(n)) && !files.contains(&f) {
                    files.push(f);
                }
            }
        }
        files.retain(|f| !self.others.contains(&lowercase(f)));
        files
    }

    /// Remove them (one that isn't there, or can't go, is left as it is). On a thread other
    /// than the window's.
    pub(super) fn run(self) {
        for f in self.files() {
            let _ = remove_path(&f);
        }
    }

    /// What it removes, as the window knows it before ([`Removing`]): its known files, and a
    /// video's stem whose files yt-dlp left are found beside the window.
    pub(super) fn removing(&self) -> Removing {
        Removing::of(
            &self.files,
            self.yt_dlp.as_ref().map(|(_, stem, _)| stem.as_str()),
        )
    }
}

/// What a download about to start may write in its folder, for the removals under way there to
/// be waited for ([`Removing::hits`], #743).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Writes {
    /// A file of this name (lowercase), and its part and state files (`<name>.*`).
    Named(String),
    /// A video of this stem (lowercase): yt-dlp takes any `<stem>.*` as its own (#32).
    Stem(String),
    /// A name not known yet (the server names it, #28; a folder's names read for a new one's):
    /// anything there.
    Folder,
}

impl Writes {
    /// What download `item` writes as it starts, in its folder.
    pub(super) fn of(item: &Item) -> Writes {
        let low = |s: &std::ffi::OsStr| s.to_string_lossy().to_lowercase();
        match (item.dest.file_name(), item.dest.file_stem()) {
            (_, Some(stem)) if item.video.is_some() => Writes::Stem(low(stem)),
            (Some(name), _) if !item.name_from_url => Writes::Named(low(name)),
            _ => Writes::Folder,
        }
    }
}

/// A download's files being removed beside the window (#743: Delete with its files, a cancelled
/// or restarted download's, Overwrite's): a start that would write among them waits until they
/// are gone (`App::start_look`, `StartLook::clearing`), and so does a look at their folder for a
/// new download's name (`App::number_beside_after`, `App::add_video`, `App::add_playlist`), as
/// when they went on the window's thread: nothing written meanwhile is removed, and no name is
/// numbered on for a file about to go.
pub(super) struct Removing {
    /// Their folder (lowercase).
    pub(super) folder: String,
    /// Their names (lowercase), and a video's stem whose `<stem>.*` files go too (Overwrite).
    pub(super) names: Vec<String>,
    pub(super) stem: Option<String>,
    /// The waits to tell once they are gone; None once they are.
    pub(super) waits: std::sync::Arc<std::sync::Mutex<Option<Vec<std::sync::mpsc::Sender<()>>>>>,
}

/// Told when a [`Removing`]'s files are gone: dropped by the thread that removed them (its end
/// tells them however it ends: a panic doesn't leave a start waiting for ever).
pub(super) struct RemovingDone(
    pub(super) std::sync::Arc<std::sync::Mutex<Option<Vec<std::sync::mpsc::Sender<()>>>>>,
);

impl Drop for RemovingDone {
    fn drop(&mut self) {
        let waits = self.0.lock().unwrap_or_else(|e| e.into_inner()).take();
        for w in waits.into_iter().flatten() {
            let _ = w.send(());
        }
    }
}

impl Removing {
    /// `files` (one download's, in one folder) and a video's `stem` (its yt-dlp files) being
    /// removed; the handle the remover drops once they are gone.
    pub(super) fn of(files: &[PathBuf], stem: Option<&str>) -> Removing {
        let low = |s: &std::ffi::OsStr| s.to_string_lossy().to_lowercase();
        Removing {
            folder: files
                .first()
                .and_then(|f| f.parent())
                .map(|d| low(d.as_os_str()))
                .unwrap_or_default(),
            names: files
                .iter()
                .filter_map(|f| f.file_name())
                .map(low)
                .collect(),
            stem: stem.map(str::to_lowercase),
            waits: std::sync::Arc::new(std::sync::Mutex::new(Some(Vec::new()))),
        }
    }

    /// The handle that tells the waits when dropped (on the remover's thread).
    pub(super) fn done(&self) -> RemovingDone {
        RemovingDone(self.waits.clone())
    }

    /// Still under way.
    pub(super) fn under_way(&self) -> bool {
        self.waits
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }

    /// Whether a download writing `writes` in `folder` would write among its files: a name of
    /// it, or one after it and a dot, or a video's stem and a dot, letter case aside.
    pub(super) fn hits(&self, folder: &std::path::Path, writes: &Writes) -> bool {
        if folder.to_string_lossy().to_lowercase() != self.folder {
            return false;
        }
        let after =
            |name: &str, first: &str| name == first || name.starts_with(&format!("{first}."));
        match writes {
            Writes::Folder => true,
            Writes::Named(n) => {
                self.names.iter().any(|f| after(f, n))
                    || self.stem.as_deref().is_some_and(|s| after(n, s))
            }
            Writes::Stem(s) => {
                self.names.iter().any(|f| f.starts_with(&format!("{s}.")))
                    || self
                        .stem
                        .as_deref()
                        .is_some_and(|t| after(s, t) || after(t, s))
            }
        }
    }

    /// A wait for its files to go, for a download writing `writes` in `folder`; None when it
    /// writes none of them, or they are gone already.
    pub(super) fn wait(
        &self,
        folder: &std::path::Path,
        writes: &Writes,
    ) -> Option<std::sync::mpsc::Receiver<()>> {
        if !self.hits(folder, writes) {
            return None;
        }
        let mut waits = self.waits.lock().unwrap_or_else(|e| e.into_inner());
        let (tell, wait) = std::sync::mpsc::channel();
        waits.as_mut()?.push(tell);
        Some(wait)
    }
}

/// One download's Delete with its files, handed from the window's thread to beside it
/// (`App::take_off`, `App::delete_beside`, #743): its files ([`replacement`]: a video's
/// yt-dlp leftovers and pieces folders too), its finished files when it was finished (a failure
/// to remove one is said), its own folder when it saved several (removed once empty), its name
/// for that message, and the folder DDM made for it, removed once empty ([`Prune`]).
pub(super) struct Deleting {
    pub(super) removal: Removal,
    pub(super) finished: Vec<PathBuf>,
    pub(super) own: Option<Prune>,
    pub(super) name: String,
    pub(super) prune: Option<Prune>,
    /// What becomes of its finished file (and of what came with it: subtitles, a picture).
    pub(super) fate: Fate,
}

/// The folders DDM made for downloads as they started, beside the window (`StartLook`): which
/// download, and the topmost folder that wasn't there. Taken into the rows by the window
/// (`App::take_made`).
pub(super) static MADE_FOLDERS: std::sync::Mutex<Vec<(u64, PathBuf)>> =
    std::sync::Mutex::new(Vec::new());

/// A folder DDM made for a download (`made`) and the folder its files were in (`folder`, inside
/// it): once they are gone, the empty ones from `folder` up to `made` go too ([`prune_made`]).
/// Never one of `keep` (the downloads folder, the categories', the user's own).
pub(super) struct Prune {
    pub(super) folder: PathBuf,
    pub(super) made: PathBuf,
    pub(super) keep: Vec<PathBuf>,
}

impl Prune {
    pub(super) fn run(&self) {
        prune_made(&self.folder, &self.made, &self.keep);
    }
}

impl App {
    /// Take a download off the list; its files stay.
    pub(super) fn delete(&mut self, id: u64) {
        self.remove_downloads(&[id], false);
    }

    /// Take downloads off the list (not while they run; see [`Self::take_off`]). When
    /// the selection goes with them, the row that comes after them is selected, as in Explorer,
    /// so Delete can be pressed again.
    pub(super) fn remove_downloads(&mut self, ids: &[u64], files: bool) {
        self.remove_downloads_as(ids, |_| files.then_some(Fate::BinElseGood));
    }

    /// [`Self::remove_downloads`], each download's file as `fate` says: None leaves it where it
    /// is.
    pub(super) fn remove_downloads_as(&mut self, ids: &[u64], fate: impl Fn(u64) -> Option<Fate>) {
        let given = ids.len();
        let ids: Vec<u64> = ids
            .iter()
            .copied()
            .filter(|id| !self.waits_for_files(*id))
            .collect();
        if ids.len() < given {
            self.notice = Some(still_moving_notice());
        }
        let ids = ids.as_slice();
        let before = self.shown_ids();
        self.extracts.forget(ids);
        self.after_forget(ids);
        let deleting = self.take_off(ids, fate);
        self.delete_beside(deleting);
        let after = self.shown_ids();
        self.selection.after_removal(&before, &after);
    }

    /// Download `id` went through a debrid account and ended (done, or taken off the list): the
    /// service forgets its link (TorBox's list of web downloads, #391). A paused one keeps it,
    /// to go on with.
    pub(super) fn release_link(&self, id: u64) {
        let Some(i) = model::row(&self.items, id) else {
            return;
        };
        if !self.settings.debrid_on
            || i.direct
            || i.remote.is_some()
            || i.torrent.is_some()
            || i.video.is_some()
            || i.fills_folder()
        {
            return;
        }
        let (debrid, url) = (self.debrid.clone(), i.url.clone());
        self.rt.spawn(async move {
            if let Err(e) = debrid.release(&url).await {
                tracing::warn!("debrid: the link stays in the service's list: {e:?}");
            }
        });
    }

    /// Take downloads off the list (not those that run); with a `fate`, a download's file goes
    /// from its folder too: a finished one to the bin or for good, as it says, the data so far
    /// always for good, and a torrent's files for good when its session runs. The
    /// rows leave at once, together; their files are handed back, for the caller to remove beside
    /// the window (`delete_beside`, #743: a sleeping hard disk, a USB drive or a network folder
    /// can take seconds to answer), a download that would write among them meanwhile (added
    /// again, started) waiting for them to go (`Removing`).
    #[must_use]
    pub(super) fn take_off(
        &mut self,
        ids: &[u64],
        fate: impl Fn(u64) -> Option<Fate>,
    ) -> Vec<Deleting> {
        let still = |id: &u64| model::row(&self.items, *id).is_some_and(|i| i.live.is_none());
        let going: HashSet<u64> = ids.iter().copied().filter(still).collect();
        if going.is_empty() {
            return Vec::new();
        }
        for id in &going {
            self.release_link(*id);
        }
        self.take_made();
        // In one pass: each taken out alone moved the rest of a long list up once more.
        let gone: Vec<Item> = self
            .items
            .extract_if(.., |i| going.contains(&i.id))
            .collect();
        for q in &mut self.queues {
            q.items.retain(|id| !going.contains(id));
        }
        self.progress.retain(|p| !going.contains(&p.id));
        self.clearing.retain(|id, _| !going.contains(id));
        self.selection.forget(&going);
        self.dirty = true;
        let others = (gone.iter().any(|i| fate(i.id).is_some()))
            .then(|| Others::of(self.items.iter(), gone.iter().any(|i| i.video.is_some())));
        let mut deleting = Vec::new();
        for i in &gone {
            let fate = fate(i.id);
            if let Some(spec) = &i.torrent {
                let delete = fate.is_some().then(|| {
                    let (name, prune) = (i.file_name.clone(), self.prune_for(i));
                    let ctx = self.ui_ctx.clone();
                    Box::new(move |left: Vec<(PathBuf, std::io::Error)>| {
                        if let Some((_, e)) = left.first() {
                            tell_left(&name, left.len(), e);
                        }
                        if let Some(prune) = &prune {
                            prune.run();
                        }
                        ctx.request_repaint();
                    }) as Box<dyn FnOnce(Vec<(PathBuf, std::io::Error)>) + Send>
                });
                self.torrent_host.forget(&self.rt, spec, delete);
            } else if let (Some(fate), Some(others)) = (fate, &others) {
                let mut removal = removal_of(i, others, true);
                let own = own_files(i);
                if let Some(own) = &own {
                    removal.files.retain(|f| *f != i.dest);
                    removal.files.extend(with_parts(i, own));
                }
                // The file itself: one that can't go (open in a player) is said, not skipped
                // silently (`delete_files`); the row still leaves the list. A video's leftovers
                // (yt-dlp's, the engine's pieces folders) go with it.
                deleting.push(Deleting {
                    removal,
                    // A folder there before it stays, though empty now.
                    own: (own.is_some() && !i.preexisting_folder).then(|| Prune {
                        folder: i.dest.clone(),
                        made: i.dest.clone(),
                        keep: self.kept_folders(),
                    }),
                    finished: match own {
                        Some(files) => files,
                        None if i.status == Status::Complete => vec![i.dest.clone()],
                        None => Vec::new(),
                    },
                    name: i.file_name.clone(),
                    prune: self.prune_for(i),
                    fate,
                });
            }
        }
        deleting
    }

    /// Delete with its files, for the downloads taken off the list (`take_off`): their
    /// files removed beside the window, one after the other on one thread (#743), each under way
    /// meanwhile (`Removing`: a start among them waits for its own to go). A failure's message
    /// (`delete_files`) shows once it is done.
    pub(super) fn delete_beside(&mut self, deleting: Vec<Deleting>) {
        if deleting.is_empty() {
            return;
        }
        self.removing.retain(Removing::under_way);
        let mut done = Vec::with_capacity(deleting.len());
        for d in &deleting {
            let removing = d.removal.removing();
            done.push(removing.done());
            self.removing.push(removing);
        }
        let ctx = self.ui_ctx.clone();
        crate::launch::blocking(&self.rt, move || {
            for (d, done) in deleting.into_iter().zip(done) {
                let files = d.removal.files();
                delete_files(&files, &d.finished, &d.name, d.fate);
                // The folder it saved its files in, and those inside it.
                if let Some(own) = &d.own {
                    for dir in files.iter().filter_map(|f| f.parent()) {
                        prune_made(dir, &own.made, &own.keep);
                    }
                }
                if let Some(prune) = &d.prune {
                    prune.run();
                }
                drop(done);
            }
            ctx.request_repaint();
        });
    }

    /// Run `remove` beside the window (#743), its files (`removing`) under way meanwhile: a start
    /// that would write among them, or a look at their folder for a new download's name, waits
    /// for them to go ([`Removing`]). A message it leaves (`dialogs::tell`) shows once it is done.
    pub(super) fn remove_beside(
        &mut self,
        removing: Removing,
        remove: impl FnOnce() + Send + 'static,
    ) {
        self.removing.retain(Removing::under_way);
        let done = removing.done();
        self.removing.push(removing);
        let ctx = self.ui_ctx.clone();
        crate::launch::blocking(&self.rt, move || {
            remove();
            drop(done);
            ctx.request_repaint();
        });
    }

    /// The folders downloads made as they started (`note_made`), into their rows: each keeps the
    /// first it made (a later start finds it there).
    pub(super) fn take_made(&mut self) {
        let made = std::mem::take(&mut *MADE_FOLDERS.lock().unwrap_or_else(|e| e.into_inner()));
        for (id, dir) in made {
            if let Some(item) = self.item(id)
                && item.made_dir.is_none()
            {
                item.made_dir = Some(dir);
                self.dirty = true;
            }
        }
    }

    /// The folders never removed with a download, though DDM may have made them: the downloads
    /// folder, every category's, Options' temporary folder and the user's own (home, Desktop,
    /// Downloads, Documents).
    pub(super) fn kept_folders(&self) -> Vec<PathBuf> {
        let downloads = &self.downloads;
        let mut keep = vec![downloads.clone()];
        keep.push(
            self.settings
                .own_category_dir(model::Category::General, downloads),
        );
        for cat in model::Category::BUILT_IN {
            keep.push(self.settings.own_category_dir(cat, downloads));
        }
        for c in &self.settings.custom_categories {
            keep.push(
                self.settings
                    .own_category_dir(model::Category::Custom(c.id), downloads),
            );
        }
        keep.extend(
            self.settings
                .category_dirs
                .iter()
                .filter(|(_, d)| !d.is_empty())
                .map(|(_, d)| PathBuf::from(d)),
        );
        if !self.settings.temp_dir.is_empty() {
            keep.push(PathBuf::from(&self.settings.temp_dir));
        }
        keep.extend(
            [
                dirs::home_dir(),
                dirs::desktop_dir(),
                dirs::download_dir(),
                dirs::document_dir(),
            ]
            .into_iter()
            .flatten(),
        );
        keep
    }

    /// What of `item`'s folder goes with it once its files are gone: the folder DDM made for it,
    /// if it made one (`Item::made_dir`), only while empty.
    pub(super) fn prune_for(&self, item: &Item) -> Option<Prune> {
        let made = item.made_dir.clone()?;
        let folder = item.dest.parent()?.to_owned();
        Some(Prune {
            folder,
            made,
            keep: self.kept_folders(),
        })
    }

    /// The waits for the removals under way that a look at `folder` for a new download's name
    /// writing `writes` has (#743): the names are read once those files are gone.
    pub(super) fn removals_in(
        &mut self,
        folder: Option<&std::path::Path>,
        writes: &Writes,
    ) -> Vec<std::sync::mpsc::Receiver<()>> {
        self.removing.retain(Removing::under_way);
        waits_for(&self.removing, folder, writes)
    }

    /// Delete / Remove / Delete All Completed: asks first (unless "Don't show this dialog
    /// again" was ticked) whether only the list entries go or the files too; `files` ticks that
    /// box (Shift+Delete). Running downloads are left alone.
    pub(super) fn ask_delete(&mut self, ids: Vec<u64>, files: bool) {
        let gone: Vec<&Item> = ids
            .iter()
            .filter_map(|id| model::row(&self.items, *id).filter(|i| i.live.is_none()))
            .collect();
        let Some(first) = gone.first() else { return };
        // "Also the files" starts off every time; only Shift+Delete ticks it, this once (user,
        // 2026-11-25: a remembered tick erased files on later deletes).
        if self.settings.confirm_delete {
            let one = gone.len() == 1;
            let mut question = dialogs::ConfirmDelete::new(
                gone.iter().map(|i| i.id).collect(),
                first.file_name.clone(),
                one && first.status != Status::Complete,
                files,
            );
            // The finished files among them, for the question to say where they go: a stopped
            // gallery has some too.
            let finished: Vec<&Item> = gone
                .iter()
                .copied()
                .filter(|i| {
                    i.status == Status::Complete || own_files(i).is_some_and(|f| !f.is_empty())
                })
                .collect();
            question.finished = finished
                .iter()
                .map(|i| (i.id, i.file_name.clone()))
                .collect();
            let ids = question.ids.clone();
            // A torrent's files are its session's to delete, which does it for good.
            let files: Vec<(u64, Option<FileSize>)> = finished
                .iter()
                .map(|i| {
                    // A gallery's, by the first of them and the size of all.
                    let own = own_files(i).and_then(|f| f.into_iter().next());
                    let file = (i.torrent.is_none())
                        .then(|| (own.unwrap_or_else(|| i.dest.clone()), i.size));
                    (i.id, file)
                })
                .collect();
            self.confirm_delete = Some(question);
            if !files.is_empty() {
                self.ask_beside(move || Beside::NoBin {
                    ids,
                    files: without_a_bin(&files),
                });
            }
        } else {
            let ids: Vec<u64> = gone.into_iter().map(|i| i.id).collect();
            self.remove_downloads(&ids, files);
        }
    }

    pub(super) fn delete_completed(&mut self) {
        let done = self
            .items
            .iter()
            .filter(|i| i.status == Status::Complete && i.listed())
            .map(|i| i.id)
            .collect();
        self.ask_delete(done, false);
    }
}

/// A file, and its size when the list knows it.
type FileSize = (PathBuf, Option<u64>);

/// Which of `files` (a download and its file; None: not the bin's to take) have no bin to go to.
/// Asks the drives: beside the window.
fn without_a_bin(files: &[(u64, Option<FileSize>)]) -> std::collections::HashSet<u64> {
    let mut bins = crate::trash::Bins::default();
    files
        .iter()
        .filter(|(_, file)| match file {
            Some((path, size)) => {
                let size = size.or_else(|| std::fs::metadata(path).ok().map(|m| m.len()));
                !bins.take(path, size.unwrap_or_default())
            }
            None => true,
        })
        .map(|(id, _)| *id)
        .collect()
}

/// The waits a download writing `writes` in `folder` has for the removals under way (#743).
pub(super) fn waits_for(
    removing: &[Removing],
    folder: Option<&std::path::Path>,
    writes: &Writes,
) -> Vec<std::sync::mpsc::Receiver<()>> {
    let Some(folder) = folder else {
        return Vec::new();
    };
    removing
        .iter()
        .filter_map(|r| r.wait(folder, writes))
        .collect()
}

/// Download `id` is about to write in `folder`: the topmost of it and its parents that isn't
/// there yet is DDM's to make, and to remove again once empty (`Item::made_dir`). Reads the disk:
/// beside the window.
pub(super) fn note_made(id: u64, folder: Option<&std::path::Path>) {
    let Some(mut dir) = folder else {
        return;
    };
    let mut top = None;
    while !dir.as_os_str().is_empty() && !dir.exists() {
        top = Some(dir);
        match dir.parent() {
            Some(p) => dir = p,
            None => break,
        }
    }
    if let Some(top) = top.filter(|t| t.parent().is_some()) {
        MADE_FOLDERS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((id, top.to_owned()));
    }
}

/// Remove `folder` and its parents up to `made` (a folder DDM made), each only while it is empty
/// and isn't one of `keep`; nothing when `folder` isn't `made` or inside it. Beside the window.
pub(super) fn prune_made(folder: &std::path::Path, made: &std::path::Path, keep: &[PathBuf]) {
    use crate::deferred_rename::{path_is_at_or_inside_dir, paths_refer_to_same_dir};
    let mut dir = folder.to_path_buf();
    loop {
        if !path_is_at_or_inside_dir(&dir, made)
            || keep.iter().any(|k| path_is_at_or_inside_dir(k, &dir))
        {
            return;
        }
        let last = paths_refer_to_same_dir(&dir, made);
        // Only an empty folder goes: anything in it (the user's own) keeps it.
        if std::fs::remove_dir(&dir).is_err() || last {
            return;
        }
        match dir.parent() {
            Some(p) => dir = p.to_owned(),
            None => return,
        }
    }
}

/// Remove a file, or one of the engine's pieces folders (`<file>.ddm.pieces`, #769) with what is
/// in it. Beside the window.
pub(super) fn remove_path(p: &std::path::Path) -> std::io::Result<()> {
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if (name.ends_with(".ddm.pieces") || name.ends_with(".mdm.pieces")) && p.is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    }
}

/// A download's files that Delete with its files removes (#743: beside the window,
/// [`delete_files`]): its finished file when it is finished (`complete`), its part and state
/// files.
pub(super) fn files_of(dest: &std::path::Path, complete: bool) -> Vec<PathBuf> {
    // Its state and part file wherever DDM keeps them (its temporary folder, a hidden `.ddm`
    // beside it, Options' temporary directory, beside it).
    let mut files = mdm_engine::naming::state_paths(dest);
    files.extend(mdm_engine::naming::part_paths(dest));
    if complete {
        files.insert(0, dest.to_owned());
    }
    // Under their former names too (`.mdm.part`, Dannex up to 0.6.5).
    files.extend(mdm_engine::state::legacy_files(dest));
    files
}

/// Whether `file` is something only DDM and its helpers use (a part file, its state, a stream not
/// joined yet), which is no use in the bin.
fn working_file(file: &std::path::Path) -> bool {
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    [".ddm.", ".mdm."].iter().any(|m| name.contains(m))
        || [".part", ".ytdl", ".temp", ".tmp"]
            .iter()
            .any(|e| name.ends_with(e) || name.contains(&format!("{e}-")))
}

/// Delete with its files, beside the window (#743): `files` removed ([`Removal::files`]); the
/// `finished` ones go as `fate` says, and so does what came with them. Those that can't go (open in
/// a player, not taken by the bin) are said, not skipped silently (`file_name`, the row's name);
/// one that isn't there, or a part file that can't go, is left as it is.
pub(super) fn delete_files(files: &[PathBuf], finished: &[PathBuf], file_name: &str, fate: Fate) {
    // A part file kept where an earlier temporary directory was (Options → Save to): its state
    // says where.
    for f in files
        .iter()
        .filter(|f| f.to_string_lossy().ends_with(".ddm.json"))
    {
        if let Some(part) = mdm_engine::state::ResumeState::load(f)
            .ok()
            .and_then(|s| s.part)
        {
            let _ = std::fs::remove_file(&part);
            mdm_engine::naming::tidy_folder_of(&part);
        }
    }
    let mut left: Option<(usize, std::io::Error)> = None;
    for f in files {
        // A finished file is the person's whatever its name ("Lesson.part-2.mp4").
        let theirs = finished.contains(f) || (!finished.is_empty() && !working_file(f));
        let gone = if theirs && !f.is_dir() {
            crate::trash::delete(f, fate)
        } else {
            remove_path(f)
        };
        match gone {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && finished.contains(f) => {
                left.get_or_insert((0, e)).0 += 1;
            }
            _ => {}
        }
        // DDM's hidden `.ddm` folder goes with its last file.
        mdm_engine::naming::tidy_folder_of(f);
    }
    if let Some((n, e)) = left {
        tell_left(file_name, n, &e);
    }
}

/// Says that `n` files of the download `name` couldn't be deleted, and why (the first's reason).
fn tell_left(name: &str, n: usize, e: &std::io::Error) {
    let text = if n > 1 {
        crate::i18n::tn(
            n as u64,
            // i18n: Delete with its files, for a torrent or a gallery: some of its files stay on the disk (open in a player, perhaps); {file} the download's name, {error} the reason
            "{n} file of {file} could not be deleted from the disk: {error}",
            "{n} files of {file} could not be deleted from the disk: {error}",
        )
    } else {
        crate::i18n::t("{file} could not be deleted from the disk: {error}").to_owned()
    };
    dialogs::tell(
        crate::i18n::mark("Delete"),
        crate::i18n::fmt(
            &text,
            &[
                ("n", &crate::i18n::integer(n as u64)),
                ("file", &crate::i18n::isolate(name)),
                ("error", &e.to_string()),
            ],
        ),
    );
}

/// The files a gallery, some of a ZIP's, or a torrent of several through a debrid account, saved in its folder
/// (`Item::dest`, which other downloads may share): those go with it, never the folder whole.
pub(super) fn own_files(item: &Item) -> Option<Vec<PathBuf>> {
    if !item.fills_folder() && item.remote.is_none() {
        return None;
    }
    let files = item.written_files.clone().unwrap_or_default();
    // One file through the account is the row's own.
    (item.fills_folder() || files.iter().any(|f| *f != item.dest)).then_some(files)
}

/// What goes with `item`'s own files ([`own_files`]): they, and while it isn't finished the parts
/// of those it was at, wherever DDM keeps them.
pub(super) fn with_parts(item: &Item, own: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = own.to_vec();
    if item.status != Status::Complete {
        files.extend(own.iter().flat_map(|f| files_of(f, false)));
    }
    files
}

/// What replacing download `id` takes from the disk, found without it (#743: [`Removal`]); None
/// when it isn't in `items` or runs (it is left alone, the new copy then gets a numbered name).
/// Its finished file, state and part file, as for any download; with `yt_dlp` (Options'
/// overwrite, chosen: never #342's automatic one), for a video also what yt-dlp left for it
/// (`mdm_tools::video::own_files`). Never a file another download may own: its file, or one
/// named after its name or stem and a dot (its part files, running or paused) in that folder,
/// letter case aside.
pub(super) fn replacement(items: &[Item], id: u64, yt_dlp: bool) -> Option<Removal> {
    let item = model::row(items, id)?;
    if item.live.is_some() {
        return None;
    }
    let others = items.iter().filter(|i| i.id != id);
    let others = Others::of(others, yt_dlp && item.video.is_some());
    Some(removal_of(item, &others, yt_dlp))
}

/// [`replacement`] of `item`, the downloads that stay known already.
pub(super) fn removal_of(item: &Item, others: &Others, yt_dlp: bool) -> Removal {
    let dest = &item.dest;
    let mut files = Vec::new();
    if item.status == Status::Complete {
        files.push(dest.clone());
    }
    files.extend(mdm_engine::naming::state_paths(dest));
    files.extend(mdm_engine::naming::part_paths(dest));
    // Under their former names too (`.mdm.part`, Dannex up to 0.6.5).
    files.extend(mdm_engine::state::legacy_files(dest));
    let yt_dlp = match (dest.parent(), dest.file_stem()) {
        (Some(dir), Some(stem)) if yt_dlp && item.video.is_some() => {
            let named = others.named.get(&lowercase(dir)).cloned();
            let stem = stem.to_string_lossy().into_owned();
            Some((dir.to_owned(), stem, named.unwrap_or_default()))
        }
        _ => None,
    };
    Removal {
        files,
        yt_dlp,
        others: others.files.clone(),
    }
}

/// Remove `files` (one that isn't there, or can't go, is left as it is). For a thread other than
/// the window's (`App::remove_beside`).
pub(super) fn remove_files(files: &[PathBuf]) {
    for f in files {
        let _ = remove_path(f);
    }
}

/// A stopped download's files: its state and part files, and its finished file when it was
/// complete (a Stop-then-remove of a download that finished meanwhile). For a thread other than
/// the window's.
#[cfg(test)]
pub(super) fn remove_files_of(dest: &std::path::Path, complete: bool) {
    remove_files(&files_of(dest, complete));
}
