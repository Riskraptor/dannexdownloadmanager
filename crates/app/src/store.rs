//! The download list on disk: `%APPDATA%\dannexdownloadmanager\downloads.json`, written with craft-atomic.
//! Also holds the list's column layout (order, widths, visibility, sort).
//!
//! Generations: `downloads.json.bak` is the list before the last save; `.1.bak` and `.2.bak`
//! are older, rotated at most every `GENERATION_EVERY`. Loading (`read.rs`) takes the newest
//! that reads. A damaged list is kept as `.damaged-<unix time>.bak`, and a list that exists but can't
//! be read is never overwritten. A copy a day is kept too, in
//! `list-copies\` (`copies.rs`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use mdm_engine::state::{ResumeState, state_path};
use serde::{Deserialize, Serialize};

use crate::list::Layout;
use crate::model::{Item, Status};
use crate::queue::Queue;
use crate::settings::Settings;

mod copies;
mod read;

pub use self::copies::{Earlier, downloads_of, earlier};
pub use self::read::{Found, Interrupted, Trouble, going_on, look_up, looked_at, looks};
use self::read::{Left, Unread, lefts, load_from, parse_bytes};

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
    /// The run that wrote it closed as it should: this was its last save ([`save_closing`]). Anything
    /// still running in it was left so by the person; without it, DDM ended some other way.
    #[serde(default)]
    closed: bool,
    /// The queues running then, by name.
    #[serde(default)]
    queues_running: Vec<String>,
    /// When DDM last went on by itself after such an end ([`Interrupted`]).
    #[serde(default)]
    went_on: Vec<i64>,
    /// How many downloads it couldn't read the DDM that wrote it said so of.
    #[serde(default)]
    unread_said: usize,
    /// What of it this DDM can't read (a newer one's).
    #[serde(skip)]
    unread: Unread,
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
    /// What was running when DDM last ended.
    pub interrupted: Interrupted,
    /// What the start has to say about the list it read.
    pub trouble: Option<Trouble>,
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
        interrupted: Interrupted::default(),
        trouble: None,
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

/// The list before the last save.
fn backup_path(p: &Path) -> PathBuf {
    p.with_extension("json.bak")
}

/// Older generations: `.1.bak` (at least `GENERATION_EVERY` old when replaced), `.2.bak`.
fn generation_path(p: &Path, n: u32) -> PathBuf {
    p.with_extension(format!("json.{n}.bak"))
}

/// A list's file as this process last read or wrote it, whole: told again by its size and time,
/// without reading it.
#[derive(Clone, Copy, PartialEq)]
struct Known {
    /// Of its bytes: a save that changes nothing isn't written.
    hash: u64,
    size: u64,
    time: Option<std::time::SystemTime>,
}

impl Known {
    fn of(p: &Path, bytes: &[u8]) -> Option<Known> {
        use std::hash::{Hash, Hasher};
        let mut hash = std::hash::DefaultHasher::new();
        bytes.hash(&mut hash);
        let m = std::fs::metadata(p).ok()?;
        Some(Known {
            hash: hash.finish(),
            size: m.len(),
            time: m.modified().ok(),
        })
    }
}

fn known_lists() -> &'static Mutex<HashMap<PathBuf, Known>> {
    static KNOWN: std::sync::OnceLock<Mutex<HashMap<PathBuf, Known>>> = std::sync::OnceLock::new();
    KNOWN.get_or_init(Default::default)
}

/// The list at `p` holds `bytes`, a whole list.
fn known_good(p: &Path, bytes: &[u8]) {
    let known = Known::of(p, bytes);
    let mut lists = known_lists().lock().unwrap();
    match known {
        Some(k) => lists.insert(p.to_owned(), k),
        None => lists.remove(p),
    };
}

/// The list at `p` is the file this process last read or wrote: nothing else changed it since.
fn still_known(p: &Path) -> bool {
    let known = known_lists().lock().unwrap().get(p).copied();
    known.is_some_and(|k| {
        std::fs::metadata(p).is_ok_and(|m| m.len() == k.size && m.modified().ok() == k.time)
    })
}

/// Before a save: the current list becomes `.bak`, and every `GENERATION_EVERY` also `.1.bak`,
/// the old `.1.bak` moving to `.2.bak`. Only a list that reads is kept: a damaged file never
/// replaces a good generation.
///
/// Nothing is read or written for it: the copy is another name of the file that is there (a hard
/// link), which the save then replaces with a new one. Reading the list back and writing it
/// over, at each save of a running download, is what programs against ransomware look for: they
/// stopped DDM in the middle of a download.
fn keep_generations(p: &Path) {
    if !still_known(p) {
        let Ok(current) = std::fs::read(p) else {
            return;
        };
        // Read as it is on the disk: its keychain references aren't opened (secrets.rs), which
        // would ask the keychain, and on the window's thread at the last save.
        if crate::secrets::prepared(|| parse_bytes(&current)).is_none() {
            return;
        }
    }
    copies::keep_today(p, chrono::Local::now().date_naive());
    // `.1.bak` has the time its list was saved.
    let g1 = generation_path(p, 1);
    if older_than(&g1, GENERATION_EVERY) {
        if g1.exists() {
            let _ = std::fs::rename(&g1, generation_path(p, 2));
        }
        keep_as(p, &g1);
    }
    keep_as(p, &backup_path(p));
}

/// Whether the list at `copy` was saved at least `age` ago (a clock set back counts), or isn't
/// there.
fn older_than(copy: &Path, age: Duration) -> bool {
    std::fs::metadata(copy)
        .and_then(|m| m.modified())
        .map_or(true, |t| t.elapsed().map_or(true, |e| e >= age))
}

/// How often a copy is written out on a drive without hard links (a memory stick's FAT).
const COPY_EVERY: Duration = Duration::from_secs(2 * 60);

/// Keep the file at `p` under the name `copy` too.
fn keep_as(p: &Path, copy: &Path) {
    let Some(name) = copy.file_name() else { return };
    let mut making = name.to_os_string();
    making.push(".new");
    let making = copy.with_file_name(making);
    let _ = std::fs::remove_file(&making);
    if std::fs::hard_link(p, &making).is_ok() {
        let _ = std::fs::rename(&making, copy);
        // Still there when `copy` was this very file already.
        let _ = std::fs::remove_file(&making);
    } else if older_than(copy, COPY_EVERY) {
        let _ = std::fs::copy(p, copy);
    }
}

/// The list as DDM closes, written here and now: it says that this run closed as it should
/// (unless it closes for a panic).
pub fn save_closing(
    next_id: u64,
    items: &[Item],
    columns: &Layout,
    settings: &Settings,
    queues: &[Queue],
) -> std::io::Result<()> {
    let Some(p) = path() else { return Ok(()) };
    refused(&p)?;
    let mut list = ListCopy::of(next_id, items, columns, settings, queues).beside(&p);
    list.closed = !std::thread::panicking();
    write(&p, &list.encode()?)
}

#[cfg(test)]
fn save_to(
    p: &Path,
    next_id: u64,
    items: &[Item],
    columns: &Layout,
    settings: &Settings,
    queues: &[Queue],
) -> std::io::Result<()> {
    refused(p)?;
    let json = ListCopy::of(next_id, items, columns, settings, queues)
        .beside(p)
        .encode()?;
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
    closed: bool,
    left: Left,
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
            settings: {
                let mut disk = settings.for_disk();
                disk.sites_as_exceptions();
                disk
            },
            queues: queues.to_vec(),
            unanswered: unanswered(items),
            closed: false,
            left: Left::default(),
        }
    }

    /// With what the list at `p` held beside what the app knows ([`Left`]).
    fn beside(mut self, p: &Path) -> ListCopy {
        self.left = lefts().lock().unwrap().get(p).cloned().unwrap_or_default();
        self
    }

    /// The bytes written. The settings come before the items: the browser's native host reads
    /// only them, and stops there (`mdm_ipc::capture::CaptureRules::load`).
    fn encode(&self) -> std::io::Result<Vec<u8>> {
        #[derive(Serialize)]
        struct ListRef<'a, S: Serialize, C: Serialize, Q: Serialize> {
            version: u32,
            next_id: u64,
            settings: S,
            columns: C,
            queues: Q,
            #[serde(skip_serializing_if = "<[PathBuf]>::is_empty")]
            unanswered: &'a [PathBuf],
            #[serde(skip_serializing_if = "std::ops::Not::not")]
            closed: bool,
            #[serde(skip_serializing_if = "<[&str]>::is_empty")]
            queues_running: &'a [&'a str],
            #[serde(skip_serializing_if = "<[i64]>::is_empty")]
            went_on: &'a [i64],
            #[serde(skip_serializing_if = "is_zero")]
            unread_said: usize,
            items: Rows<'a>,
        }
        fn is_zero(n: &usize) -> bool {
            *n == 0
        }
        crate::instant::slow("the download list encoded");
        let running: Vec<&str> = self
            .queues
            .iter()
            .filter(|q| q.running)
            .map(|q| q.name.as_str())
            .collect();
        let unread = &self.left.unread;
        let rows = Rows {
            items: &self.items,
            unread: &unread.items,
        };
        macro_rules! encoded {
            ($settings:expr, $columns:expr, $queues:expr) => {
                serde_json::to_vec_pretty(&ListRef {
                    version: VERSION,
                    next_id: self.next_id,
                    settings: $settings,
                    columns: $columns,
                    queues: $queues,
                    unanswered: &self.unanswered,
                    closed: self.closed,
                    queues_running: &running,
                    went_on: &self.left.went_on,
                    unread_said: self.left.unread_said,
                    items: rows,
                })
            };
        }
        crate::secrets::prepared(|| {
            if unread.is_empty() {
                return encoded!(&self.settings, &self.columns, &self.queues);
            }
            let queues = self
                .queues
                .iter()
                .map(|q| {
                    let left = unread.queues.iter().find(|(name, _)| *name == q.name);
                    let blank = Queue::new("", false);
                    with_unread(q, &blank, left.map(|(_, l)| l))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let settings =
                with_unread(&self.settings, &Settings::default(), Some(&unread.settings))?;
            let columns = match &unread.columns {
                Some(c) => c.clone(),
                None => serde_json::to_value(&self.columns)?,
            };
            encoded!(settings, columns, queues)
        })
        .map_err(std::io::Error::other)
    }
}

/// The list's downloads, then those this DDM can't read, as they were.
#[derive(Clone, Copy)]
struct Rows<'a> {
    items: &'a [Item],
    unread: &'a [serde_json::Value],
}

impl Serialize for Rows<'_> {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut seq = to.serialize_seq(Some(self.items.len() + self.unread.len()))?;
        for i in self.items {
            seq.serialize_element(i)?;
        }
        for v in self.unread {
            seq.serialize_element(v)?;
        }
        seq.end()
    }
}

/// `value` as it is saved, with the fields this DDM couldn't read (`left`) as they were, but for
/// one set here since: it differs from `blank`, where those stood at their defaults.
fn with_unread<T: Serialize>(
    value: &T,
    blank: &T,
    left: Option<&serde_json::Map<String, serde_json::Value>>,
) -> serde_json::Result<serde_json::Value> {
    let mut saved = serde_json::to_value(value)?;
    let blank = serde_json::to_value(blank)?;
    if let (Some(left), Some(fields)) = (left, saved.as_object_mut()) {
        for (key, was) in left {
            if fields.get(key) == blank.get(key) {
                fields.insert(key.clone(), was.clone());
            }
        }
    }
    Ok(saved)
}

/// Write the encoded list: the earlier ones kept as generations, the new one atomically (and
/// flushed to the disk: slow while a big download writes, hence [`Saver`]).
fn write(p: &Path, json: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = p.parent() {
        mdm_ipc::private_dir(dir)?;
    }
    // Nothing changed since the last save: nothing to write.
    let now = Known::of(p, json);
    if now.is_none() || known_lists().lock().unwrap().get(p).copied() != now {
        keep_generations(p);
        // The list holds the saved logins: its owner's only (the folder too).
        mdm_ipc::private_write(p, json)?;
        known_good(p, json);
    }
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
        let list = ListCopy::of(next_id, items, columns, settings, queues).beside(p);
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
