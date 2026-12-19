//! The download list on disk: `%APPDATA%\dannexdownloadmanager\downloads.json`, written with craft-atomic.
//! Also holds the list's column layout (order, widths, visibility, sort).
//!
//! Generations: `downloads.json.bak` is the list before the last save; `.1.bak` and `.2.bak`
//! are older, rotated at most every `GENERATION_EVERY` and only when the list changed. Loading
//! takes the newest that parses. A damaged list is kept as `.corrupt-<unix time>.bak`, and a
//! list that exists but can't be read is never overwritten.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use mdm_engine::state::{ResumeState, state_path};
use serde::{Deserialize, Serialize};

use crate::list::Layout;
use crate::model::{Item, Status};
use crate::queue::Queue;
use crate::settings::Settings;

#[derive(Deserialize, Default)]
struct ListFile {
    next_id: u64,
    items: Vec<Item>,
    #[serde(default)]
    columns: Option<Layout>,
    #[serde(default)]
    settings: Settings,
    #[serde(default)]
    queues: Vec<Queue>,
    /// The list format: 2 since queues default to 4 files at once (D-012).
    #[serde(default)]
    version: u32,
    /// The files of the downloads started early behind a Download File Info not answered yet
    /// ([`unanswered`]): never rows of the list; removed at the next start if DDM ended first.
    #[serde(default)]
    unanswered: Vec<PathBuf>,
}

/// The list format written now.
const VERSION: u32 = 2;

pub struct Loaded {
    pub next_id: u64,
    pub items: Vec<Item>,
    pub columns: Option<Layout>,
    pub settings: Settings,
    pub queues: Vec<Queue>,
    /// Files of downloads whose Download File Info was still open when DDM ended: to remove.
    pub unanswered: Vec<PathBuf>,
    /// The list was read whole from its own file (not empty, nor an older generation in its
    /// place): what DDM's own files on disk can be told apart by (leftovers, `crate::leftovers`).
    pub whole: bool,
}

/// The files of the downloads started early behind Download File Info, its answer not given yet
/// (`Item::provisional`): their state and part files, and the file itself when it finished behind
/// the dialog. Written with the list in their rows' place, so that a list read after DDM ended
/// with the dialog open has no row of theirs, and their files can go.
fn unanswered(items: &[Item]) -> Vec<PathBuf> {
    items
        .iter()
        .filter(|i| !i.listed())
        .flat_map(|i| {
            let mut files = vec![state_path(&i.dest)];
            files.extend(mdm_engine::naming::part_paths(&i.dest));
            if i.status == Status::Complete {
                files.push(i.dest.clone());
            }
            files
        })
        .collect()
}

pub fn path() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("downloads.json"))
}

/// DDM's own temporary folder, the data folder's `temp`: where unfinished downloads keep their
/// part and state files by default, so the download folders show only finished files
/// (`mdm_engine::naming`'s notes: a folder on another drive keeps them in a hidden `.ddm`).
pub fn own_temp_dir() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("temp"))
}

/// Set as DDM starts (the window, `--headless`), before the list is read. The command line
/// keeps its downloads' files beside them, where its `resume` is pointed at.
pub fn use_own_temp_dir() {
    mdm_engine::naming::set_own_temp_dir(own_temp_dir());
}

/// Load the list; a missing file gives an empty list, a damaged one is kept aside.
pub fn load() -> Loaded {
    let empty = Loaded {
        next_id: 1,
        items: Vec::new(),
        columns: None,
        settings: Settings::default(),
        queues: Vec::new(),
        unanswered: Vec::new(),
        whole: false,
    };
    let Some(p) = path() else { return empty };
    load_from(&p, empty)
}

/// Only the settings, read without touching anything (the command line's debrid accounts,
/// #44): the list as `load` would take it (the file, else its newest generation), but a damaged
/// file is left where it is for the app to deal with. None: no list, or none that reads.
pub fn settings_only() -> Option<Settings> {
    #[derive(Deserialize)]
    struct Only {
        #[serde(default)]
        settings: Settings,
    }
    let p = path()?;
    let read = |p: &Path| {
        let bytes = std::fs::read(p).ok()?;
        let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        serde_json::from_slice::<Only>(json).ok().map(|mut o| {
            // As the app reads them (`load_from`), where it matters away from its window.
            o.settings.keep_the_system_proxy();
            o.settings.exceptions_into_sites();
            o.settings
        })
    };
    read(&p).or_else(|| {
        [
            backup_path(&p),
            generation_path(&p, 1),
            generation_path(&p, 2),
        ]
        .iter()
        .find_map(|g| read(g))
    })
}

/// How often an older generation is kept.
const GENERATION_EVERY: Duration = Duration::from_secs(10 * 60);

/// Lists that exist but couldn't be read (permissions, a lock): never saved over.
fn blocked() -> &'static Mutex<HashSet<PathBuf>> {
    static BLOCKED: std::sync::OnceLock<Mutex<HashSet<PathBuf>>> = std::sync::OnceLock::new();
    BLOCKED.get_or_init(Default::default)
}

fn load_from(p: &Path, empty: Loaded) -> Loaded {
    let p = p.to_owned();
    let mut whole = false;
    let parsed = match std::fs::read(&p) {
        Ok(bytes) => parse_bytes(&bytes).inspect(|_| whole = true).or_else(|| {
            // Damaged: keep it aside (never overwrite an earlier one) and use a generation.
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let _ = std::fs::rename(&p, p.with_extension(format!("json.corrupt-{stamp}.bak")));
            newest_generation(&p)
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => newest_generation(&p),
        // There but unreadable: work from a generation, and don't save over the real list.
        Err(_) => {
            blocked().lock().unwrap().insert(p.clone());
            newest_generation(&p)
        }
    };
    match parsed {
        Some(mut f) => {
            for i in &mut f.items {
                // Downloads that were running when the app closed are now stopped (resumable).
                if i.status == Status::Downloading {
                    i.status = Status::Stopped;
                }
                // Live progress isn't written to this file; the engine's resume state is the
                // record of what is on disk. A video's download is yt-dlp's, which keeps no such
                // state: not looked for (a playlist's thousands cost a second at start, #69).
                if i.status != Status::Complete && i.video.is_none() {
                    // Its files under a former name (`.mdm.part`, Dannex up to 0.6.5): they
                    // take today's, so it resumes.
                    mdm_engine::state::migrate_legacy(&i.dest);
                }
                // An eD2k file's state is mdm-ed2k's own (its parts and their hashes).
                if let Some(link) = i.ed2k.as_ref().and_then(|e| e.file_link()) {
                    if i.status != Status::Complete
                        && let Some(done) = mdm_ed2k::saved_progress(&i.dest, &link)
                    {
                        i.downloaded = done;
                        i.size = Some(link.size);
                    }
                    continue;
                }
                if i.status != Status::Complete
                    && i.video.is_none()
                    && let Some(state) = mdm_engine::state::find_state(&i.dest)
                    && let Ok(st) = ResumeState::load(&state)
                    // A state under this name for another address is another row's (#442).
                    && st.url == i.url
                {
                    i.downloaded = st.downloaded();
                    i.size = Some(st.size);
                }
            }
            if f.version < 2 {
                // Before version 2 nothing could set "files at the same time" (no Scheduler),
                // so every 1 there is the old default: IDM's (and our) default is 4.
                for q in f.queues.iter_mut().filter(|q| q.files_at_once == 1) {
                    q.files_at_once = 4;
                }
            }
            let mut settings = f.settings;
            settings.list_known_browsers();
            settings.keep_the_system_proxy();
            settings.exceptions_into_sites();
            // Minimize to the notification area went off by default (1.0): a list saved before
            // has it on as that version's default, not by choice. Off once; from then on it is
            // the user's.
            if !settings.minimize_default_off {
                settings.minimize_to_tray = false;
                settings.minimize_default_off = true;
            }
            // An earlier version's default File types, untouched, become today's (#208); a list
            // the user edited stays as it is.
            if let Some(types) = mdm_ipc::capture::upgraded_types(&settings.auto_types) {
                settings.auto_types = types.into();
            }
            Loaded {
                next_id: f.next_id.max(1),
                items: f.items,
                columns: f.columns,
                settings,
                queues: f.queues,
                unanswered: f.unanswered,
                whole,
            }
        }
        None => empty,
    }
}

/// The list file at `p`, if it reads and parses.
fn parse(p: &Path) -> Option<ListFile> {
    parse_bytes(&std::fs::read(p).ok()?)
}

/// A UTF-8 byte-order mark is tolerated (editors and PowerShell add one).
fn parse_bytes(bytes: &[u8]) -> Option<ListFile> {
    let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    serde_json::from_slice::<ListFile>(json).ok()
}

/// The list before the last save.
fn backup_path(p: &Path) -> PathBuf {
    p.with_extension("json.bak")
}

/// Older generations: `.1.bak` (at least `GENERATION_EVERY` old when replaced), `.2.bak`.
fn generation_path(p: &Path, n: u32) -> PathBuf {
    p.with_extension(format!("json.{n}.bak"))
}

fn newest_generation(p: &Path) -> Option<ListFile> {
    [backup_path(p), generation_path(p, 1), generation_path(p, 2)]
        .iter()
        .find_map(|g| parse(g))
}

/// Before a save: the current list becomes `.bak`, and every `GENERATION_EVERY` (when it
/// changed) also `.1.bak`, the old `.1.bak` moving to `.2.bak`. Only a list that parses is kept:
/// a damaged file never replaces a good generation.
fn keep_generations(p: &Path) {
    let Ok(current) = std::fs::read(p) else {
        return;
    };
    // Read as it is on the disk: its keychain references aren't opened (secrets.rs), which
    // would ask the keychain on every save, and on the window's thread at the last one.
    if crate::secrets::prepared(|| parse_bytes(&current)).is_none() {
        return;
    }
    let _ = std::fs::write(backup_path(p), &current);
    let (g1, g2) = (generation_path(p, 1), generation_path(p, 2));
    let g1_age = std::fs::metadata(&g1)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok());
    let due = match g1_age {
        None => true,
        Some(age) => age >= GENERATION_EVERY && std::fs::read(&g1).ok().as_ref() != Some(&current),
    };
    if due {
        if g1.exists() {
            let _ = std::fs::rename(&g1, &g2);
        }
        let _ = std::fs::write(&g1, &current);
    }
}

pub fn save(
    next_id: u64,
    items: &[Item],
    columns: &Layout,
    settings: &Settings,
    queues: &[Queue],
) -> std::io::Result<()> {
    let Some(p) = path() else { return Ok(()) };
    save_to(&p, next_id, items, columns, settings, queues)
}

fn save_to(
    p: &Path,
    next_id: u64,
    items: &[Item],
    columns: &Layout,
    settings: &Settings,
    queues: &[Queue],
) -> std::io::Result<()> {
    refused(p)?;
    let json = ListCopy::of(next_id, items, columns, settings, queues).encode()?;
    write(p, &json)
}

/// A list that couldn't be read at start is never overwritten.
fn refused(p: &Path) -> std::io::Result<()> {
    if blocked().lock().unwrap().contains(p) {
        return Err(std::io::Error::other(
            "the download list could not be read at start; not overwriting it",
        ));
    }
    Ok(())
}

/// The list as it is written, copied on the window's thread and encoded on the saver's
/// ([`Saver::save`]): the copy is quick, the encoding of a long list took the window's thread
/// tens of milliseconds at every save (2.3, item 21).
pub struct ListCopy {
    next_id: u64,
    items: Vec<Item>,
    columns: Layout,
    /// With the secrets as the disk keeps them: keychain references, or sealed (secrets.rs,
    /// #44).
    settings: Settings,
    queues: Vec<Queue>,
    unanswered: Vec<PathBuf>,
}

impl ListCopy {
    fn of(
        next_id: u64,
        items: &[Item],
        columns: &Layout,
        settings: &Settings,
        queues: &[Queue],
    ) -> ListCopy {
        ListCopy {
            next_id,
            // A private window's downloads live in memory only, as the browser keeps them; one
            // waiting for Download File Info's answer is no row of the list (its files are).
            items: items
                .iter()
                .filter(|i| !i.context.private && i.listed())
                .map(Item::saved_copy)
                .collect(),
            columns: columns.clone(),
            settings: settings.for_disk(),
            queues: queues.to_vec(),
            unanswered: unanswered(items),
        }
    }

    /// The bytes written. The settings come before the items: the browser's native host reads
    /// only them, and stops there (`mdm_ipc::capture::CaptureRules::load`).
    fn encode(&self) -> std::io::Result<Vec<u8>> {
        #[derive(Serialize)]
        struct ListRef<'a> {
            version: u32,
            next_id: u64,
            settings: &'a Settings,
            columns: &'a Layout,
            queues: &'a [Queue],
            #[serde(skip_serializing_if = "<[PathBuf]>::is_empty")]
            unanswered: &'a [PathBuf],
            items: &'a [Item],
        }
        crate::instant::slow("the download list encoded");
        crate::secrets::prepared(|| {
            serde_json::to_vec_pretty(&ListRef {
                version: VERSION,
                next_id: self.next_id,
                settings: &self.settings,
                columns: &self.columns,
                queues: &self.queues,
                unanswered: &self.unanswered,
                items: &self.items,
            })
        })
        .map_err(std::io::Error::other)
    }
}

/// Write the encoded list: the earlier ones kept as generations, the new one atomically (and
/// flushed to the disk: slow while a big download writes, hence [`Saver`]).
fn write(p: &Path, json: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = p.parent() {
        mdm_ipc::private_dir(dir)?;
    }
    keep_generations(p);
    // The list holds the saved logins: its owner's only (the folder too).
    mdm_ipc::private_write(p, json)?;
    // On the disk now: keychain entries it no longer names can go.
    crate::secrets::vault().after_write();
    Ok(())
}

/// Saves the list on a thread of its own. The write ends with a flush to the disk, which waited
/// for every byte a big download had written meanwhile: on the window's thread it froze DDM for
/// seconds (a crash report caught it: "freeze in store::save"). The newest list waiting replaces
/// an older one not yet written. Any file the window keeps saving goes the same way
/// ([`Saver::writing`]): Windows holding every write on C: for a shadow copy held the window
/// with it (#513).
pub struct Saver {
    shared: std::sync::Arc<(std::sync::Mutex<SaverState>, std::sync::Condvar)>,
}

/// What a saver thread is handed: bytes as they are written, or the download list to encode
/// first.
enum Job {
    Bytes(Vec<u8>),
    List(Box<ListCopy>),
}

#[derive(Default)]
struct SaverState {
    waiting: Option<(std::path::PathBuf, Job)>,
    writing: bool,
    /// The last write's outcome, not yet taken.
    outcome: Option<Result<(), String>>,
}

impl Saver {
    /// The download list's.
    pub fn new() -> Saver {
        Saver::writing("list saver", write)
    }

    /// A saver thread of its own, `name`, writing what it is handed with `write` (the RSS feeds',
    /// rss.rs).
    pub fn writing(name: &str, write: fn(&Path, &[u8]) -> std::io::Result<()>) -> Saver {
        let shared = std::sync::Arc::new((
            std::sync::Mutex::new(SaverState::default()),
            std::sync::Condvar::new(),
        ));
        let worker = shared.clone();
        let _ = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let (lock, cv) = &*worker;
                loop {
                    let (p, job) = {
                        let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
                        while s.waiting.is_none() {
                            s = cv.wait(s).unwrap_or_else(|e| e.into_inner());
                        }
                        s.writing = true;
                        s.waiting.take().expect("checked")
                    };
                    let json = match job {
                        Job::Bytes(json) => Ok(json),
                        Job::List(list) => list.encode(),
                    };
                    let r = json
                        .and_then(|json| write(&p, &json))
                        .map_err(|e| e.to_string());
                    let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
                    s.writing = false;
                    s.outcome = Some(r);
                    cv.notify_all();
                }
            });
        Saver { shared }
    }

    /// Hand a copy of the list to the saver thread, which encodes and writes it; an error here
    /// is the list refused (it couldn't be read at start), one encoding it is the write's
    /// outcome.
    pub fn save(
        &self,
        next_id: u64,
        items: &[Item],
        columns: &Layout,
        settings: &Settings,
        queues: &[Queue],
    ) -> std::io::Result<()> {
        let Some(p) = path() else { return Ok(()) };
        self.save_to_path(&p, next_id, items, columns, settings, queues)
    }

    /// [`Saver::save`] as the list file `p`.
    fn save_to_path(
        &self,
        p: &Path,
        next_id: u64,
        items: &[Item],
        columns: &Layout,
        settings: &Settings,
        queues: &[Queue],
    ) -> std::io::Result<()> {
        refused(p)?;
        let list = ListCopy::of(next_id, items, columns, settings, queues);
        self.hand(p.to_owned(), Job::List(Box::new(list)));
        Ok(())
    }

    /// Hand `json` to the saver thread, to be written as `p`.
    pub fn queue(&self, p: std::path::PathBuf, json: Vec<u8>) {
        self.hand(p, Job::Bytes(json));
    }

    fn hand(&self, p: std::path::PathBuf, job: Job) {
        let (lock, cv) = &*self.shared;
        lock.lock().unwrap_or_else(|e| e.into_inner()).waiting = Some((p, job));
        cv.notify_all();
    }

    /// The outcome of the last write, once.
    pub fn outcome(&self) -> Option<Result<(), String>> {
        self.shared
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .outcome
            .take()
    }

    /// Wait until nothing is waiting or being written (DDM closing).
    pub fn flush(&self) {
        let (lock, cv) = &*self.shared;
        let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
        while s.waiting.is_some() || s.writing {
            s = cv.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    }
}

#[cfg(test)]
mod tests;
