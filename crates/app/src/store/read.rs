//! Reading the list at start. A list is read whole when it can be. One that holds something this
//! DDM doesn't know (a newer DDM saved it) is read part by part: what is understood is used, and
//! the rest is carried along unread ([`Unread`]) and written back, so going back to an older DDM
//! and forward again loses nothing. One that is damaged is kept aside and the newest copy opens
//! in its place; the start says so ([`Trouble`]).

use std::time::SystemTime;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::*;

/// What a newer DDM wrote into the list and this one can't read, as it was.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Unread {
    /// Whole downloads.
    pub(super) items: Vec<Value>,
    /// Settings, by name.
    pub(super) settings: Map<String, Value>,
    /// A queue's settings, by its name.
    pub(super) queues: Vec<(String, Map<String, Value>)>,
    pub(super) columns: Option<Value>,
}

impl Unread {
    pub(super) fn is_empty(&self) -> bool {
        self.items.is_empty()
            && self.settings.is_empty()
            && self.queues.is_empty()
            && self.columns.is_none()
    }
}

/// What a start has to say about the list it read (`dialogs/list_trouble.rs`).
pub enum Trouble {
    /// It was damaged: `kept` is the damaged file, where it is now. `copy`: the copy open in its
    /// place, by when it was saved; None: no copy read, the list starts empty.
    Damaged {
        kept: PathBuf,
        copy: Option<SystemTime>,
    },
    /// It is there but can't be read (permissions, another program's lock): nothing is saved
    /// over it. `copy`: as above.
    Unreadable {
        list: PathBuf,
        copy: Option<SystemTime>,
    },
    /// A newer DDM saved it: this many of its downloads can't be shown here. They stay in it.
    /// Said once, not at each start.
    Newer { downloads: usize },
    /// An older DDM couldn't read this DDM's list, put it aside as `file` at `when` and went on
    /// with another: these downloads of it aren't in the list open now.
    Aside {
        file: PathBuf,
        when: SystemTime,
        items: Vec<Item>,
    },
}

/// How long after an older DDM put a list aside its downloads are still offered back.
const ASIDE_RECENT: Duration = Duration::from_secs(90 * 24 * 3600);

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn saved_at(p: &Path) -> SystemTime {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .unwrap_or_else(|_| SystemTime::now())
}

pub(super) fn load_from(p: &Path, empty: Loaded) -> Loaded {
    let p = p.to_owned();
    let mut whole = false;
    let mut trouble = None;
    let parsed = match std::fs::read(&p) {
        Ok(bytes) => {
            let read = parse_bytes(&bytes);
            if let Some(f) = &read {
                // With rows it can't read, what the disk holds can't be told from leftovers.
                whole = f.unread.is_empty();
                known_good(&p, &bytes);
                if !f.unread.items.is_empty() && f.unread.items.len() != f.unread_said {
                    trouble = Some(Trouble::Newer {
                        downloads: f.unread.items.len(),
                    });
                }
            }
            read.or_else(|| {
                // Damaged: kept aside (never over an earlier one), and the newest copy used.
                let aside = p.with_extension(format!("json.damaged-{}.bak", unix_now()));
                let kept = match std::fs::rename(&p, &aside) {
                    Ok(()) => aside,
                    Err(e) => {
                        // Still in its place: not saved over.
                        tracing::warn!("the damaged list can't be put aside: {e}");
                        blocked().lock().unwrap().insert(p.clone());
                        p.clone()
                    }
                };
                let copy = newest_generation(&p);
                trouble = Some(Trouble::Damaged {
                    kept,
                    copy: copy.as_ref().map(|(_, when)| *when),
                });
                copy.map(|(f, _)| f)
            })
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => newest_generation(&p).map(|c| c.0),
        // There but unreadable: work from a copy, and don't save over the real list.
        Err(e) => {
            tracing::warn!("the list can't be read: {e}");
            blocked().lock().unwrap().insert(p.clone());
            let copy = newest_generation(&p);
            trouble = Some(Trouble::Unreadable {
                list: p.clone(),
                copy: copy.as_ref().map(|(_, when)| *when),
            });
            copy.map(|(f, _)| f)
        }
    };
    if trouble.is_none() {
        trouble = put_aside_by_an_older_one(&p, parsed.as_ref().map_or(&[], |f| &f.items));
    }
    let Some(mut f) = parsed else {
        return Loaded { trouble, ..empty };
    };
    let running = f
        .items
        .iter_mut()
        .filter(|i| i.status == Status::Downloading)
        .map(|i| {
            // Stopped until the app goes on with them (`interrupted`).
            i.status = Status::Stopped;
            i.id
        })
        .collect();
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
    let left = Left {
        unread_said: f.unread.items.len(),
        unread: f.unread,
        went_on: f.went_on.clone(),
    };
    lefts().lock().unwrap().insert(p, left);
    Loaded {
        next_id: f.next_id.max(1),
        items: f.items,
        columns: f.columns,
        settings,
        queues: f.queues,
        unanswered: f.unanswered,
        whole,
        interrupted: Interrupted {
            running,
            queues: f.queues_running,
            closed: f.closed,
            went_on: f.went_on,
            restarted: false,
        },
        trouble,
    }
}

/// What a list's saves write back beside what the app hands them.
#[derive(Clone, Debug, Default)]
pub(super) struct Left {
    /// What this DDM couldn't read of it.
    pub(super) unread: Unread,
    /// When DDM last went on by itself with the downloads an end it didn't choose had stopped
    /// ([`Interrupted`]).
    pub(super) went_on: Vec<i64>,
    /// How many unread downloads the person was told of ([`Trouble::Newer`]).
    pub(super) unread_said: usize,
}

/// [`Left`], of each list read here.
pub(super) fn lefts() -> &'static Mutex<HashMap<PathBuf, Left>> {
    static LEFT: std::sync::OnceLock<Mutex<HashMap<PathBuf, Left>>> = std::sync::OnceLock::new();
    LEFT.get_or_init(Default::default)
}

/// The downloads DDM's last run had going when it ended, and whether it ended by itself.
#[derive(Clone, Debug, Default)]
pub struct Interrupted {
    /// Downloads running then.
    pub running: Vec<u64>,
    /// Queues running then, by name.
    pub queues: Vec<String>,
    /// That run closed as it should (Exit, the computer shut down): its last save says so.
    closed: bool,
    went_on: Vec<i64>,
    /// DDM started itself again for this run (an update, a lost graphics card).
    pub restarted: bool,
}

/// Going on by itself this often within [`GONE_ON_WITHIN`] seconds, DDM stops doing it: one of
/// those downloads may be what ends it.
const GONE_ON_MOST: usize = 3;
const GONE_ON_WITHIN: i64 = 15 * 60;

impl Interrupted {
    /// Whether this start goes on with them, at `now` (seconds since 1970): after a crash, a
    /// kill, a power cut, or DDM's own restart. Downloads left running when the person closed
    /// DDM stay stopped, as they always have.
    pub fn go_on(&self, now: i64) -> bool {
        if self.running.is_empty() && self.queues.is_empty() {
            return false;
        }
        if self.closed && !self.restarted {
            return false;
        }
        let lately = self
            .went_on
            .iter()
            .filter(|t| (0..GONE_ON_WITHIN).contains(&(now - **t)))
            .count();
        if lately >= GONE_ON_MOST {
            tracing::warn!(
                "the downloads that ran stay stopped: DDM ended {lately} times in 15 minutes"
            );
            return false;
        }
        true
    }
}

/// DDM goes on with the interrupted downloads now: the list's next save says when.
pub fn going_on(now: i64) {
    let Some(p) = path() else { return };
    let mut lefts = lefts().lock().unwrap();
    let left = lefts.entry(p).or_default();
    left.went_on
        .retain(|t| (0..GONE_ON_WITHIN).contains(&(now - *t)));
    left.went_on.push(now);
}

/// The list file at `p`, if it reads and parses.
pub(super) fn parse(p: &Path) -> Option<ListFile> {
    parse_bytes(&std::fs::read(p).ok()?)
}

/// A UTF-8 byte-order mark is tolerated (editors and PowerShell add one).
pub(super) fn parse_bytes(bytes: &[u8]) -> Option<ListFile> {
    let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    match serde_json::from_slice::<ListFile>(json) {
        Ok(f) => Some(f),
        // Sound JSON with something in it this DDM doesn't know.
        Err(e) if e.is_data() => {
            tracing::warn!("the list holds something this DDM doesn't know ({e}): read in parts");
            by_parts(json)
        }
        Err(_) => None,
    }
}

/// A list read part by part: each download, queue and setting by itself, those that don't read
/// kept as they are. None when it is no list at all.
fn by_parts(json: &[u8]) -> Option<ListFile> {
    let Value::Object(mut top) = serde_json::from_slice(json).ok()? else {
        return None;
    };
    let Some(Value::Array(rows)) = top.remove("items") else {
        return None;
    };
    let mut unread = Unread::default();
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        match Item::deserialize(&row) {
            Ok(i) => items.push(i),
            Err(_) => unread.items.push(row),
        }
    }
    let settings = match top.remove("settings") {
        Some(Value::Object(s)) => {
            let (read, left) = lenient(&Settings::default(), s);
            unread.settings = left;
            read
        }
        _ => Settings::default(),
    };
    let mut queues = Vec::new();
    if let Some(Value::Array(all)) = top.remove("queues") {
        for q in all {
            let Value::Object(q) = q else { continue };
            let (read, left) = lenient(&Queue::new("", false), q);
            if !left.is_empty() {
                unread.queues.push((read.name.clone(), left));
            }
            queues.push(read);
        }
    }
    let columns = top
        .remove("columns")
        .filter(|c| !c.is_null())
        .and_then(|c| match Layout::deserialize(&c) {
            Ok(l) => Some(l),
            Err(_) => {
                unread.columns = Some(c);
                None
            }
        });
    // The plain fields: a number, a few names and places.
    fn plain<T: DeserializeOwned + Default>(top: &mut Map<String, Value>, key: &str) -> T {
        top.remove(key)
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }
    let next_id = plain::<u64>(&mut top, "next_id");
    // Never an id a row that can't be read has already.
    let taken = unread
        .items
        .iter()
        .filter_map(|r| r.get("id")?.as_u64())
        .chain(items.iter().map(|i| i.id))
        .max()
        .map_or(0, |id| id + 1);
    Some(ListFile {
        next_id: next_id.max(taken),
        items,
        columns,
        settings,
        queues,
        version: plain(&mut top, "version"),
        unanswered: plain(&mut top, "unanswered"),
        closed: plain(&mut top, "closed"),
        went_on: plain(&mut top, "went_on"),
        unread_said: plain(&mut top, "unread_said"),
        queues_running: plain(&mut top, "queues_running"),
        unread,
    })
}

/// `saved` read over `base`, a value with every field at its default: what doesn't read keeps
/// the default, and is handed back. Each field is tried alone, as the disk has it (no secret is
/// opened), and the whole read once.
fn lenient<T: Serialize + DeserializeOwned + Clone>(
    base: &T,
    saved: Map<String, Value>,
) -> (T, Map<String, Value>) {
    let Ok(Value::Object(blank)) = crate::secrets::prepared(|| serde_json::to_value(base)) else {
        return (base.clone(), saved);
    };
    let (mut good, mut left) = (blank.clone(), Map::new());
    for (key, value) in saved {
        let mut alone = blank.clone();
        alone.insert(key.clone(), value.clone());
        if crate::secrets::prepared(|| serde_json::from_value::<T>(Value::Object(alone))).is_ok() {
            good.insert(key, value);
        } else {
            left.insert(key, value);
        }
    }
    match serde_json::from_value(Value::Object(good.clone())) {
        Ok(read) => (read, left),
        // Each reads alone and not together: all of it is carried along.
        Err(_) => {
            left.extend(good);
            (base.clone(), left)
        }
    }
}

/// The newest copy of the list at `p` that reads, and when that list was saved.
fn newest_generation(p: &Path) -> Option<(ListFile, SystemTime)> {
    [backup_path(p), generation_path(p, 1), generation_path(p, 2)]
        .iter()
        .find_map(|g| Some((parse(g)?, saved_at(g))))
}

/// The newest list an older DDM put aside beside `p` because it couldn't read it
/// (`.corrupt-<unix time>.bak`: this DDM names a damaged one otherwise), when it reads here and
/// has downloads `open` lacks. Looked at once each: one with nothing to give back, or too old to
/// offer, is renamed.
fn put_aside_by_an_older_one(p: &Path, open: &[Item]) -> Option<Trouble> {
    let prefix = format!("{}.corrupt-", p.file_name()?.to_string_lossy());
    let mut found: Vec<(u64, PathBuf)> = std::fs::read_dir(p.parent()?)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let stamp = name.strip_prefix(&prefix)?.strip_suffix(".bak")?;
            Some((stamp.parse().ok()?, e.path()))
        })
        .collect();
    found.sort_by_key(|(stamp, _)| std::cmp::Reverse(*stamp));
    let mut offered = None;
    for (stamp, file) in found {
        let recent = unix_now().saturating_sub(stamp) <= ASIDE_RECENT.as_secs();
        if offered.is_none()
            && recent
            // Its downloads only: its sign-ins aren't asked of the keychain.
            && let Some(f) = crate::secrets::prepared(|| parse(&file))
        {
            let mut items = f.items;
            items.retain(|i| !open.iter().any(|o| o.url == i.url && o.dest == i.dest));
            for i in &mut items {
                if i.status == Status::Downloading {
                    i.status = Status::Stopped;
                }
            }
            if !items.is_empty() {
                offered = Some(Trouble::Aside {
                    when: std::time::UNIX_EPOCH + Duration::from_secs(stamp),
                    file,
                    items,
                });
                continue;
            }
        }
        looked_at(&file);
    }
    offered
}

/// A list put aside by an older DDM was dealt with: it stays, under a name that isn't offered
/// again.
pub fn looked_at(file: &Path) {
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().replace(".corrupt-", ".kept-"))
        .unwrap_or_default();
    if let Err(e) = std::fs::rename(file, file.with_file_name(name)) {
        tracing::warn!("{} can't be renamed: {e}", file.display());
    }
}

// ---- What is on the disk of each unfinished download ------------------------------------------

/// One unfinished download to look up: its progress isn't in the list as it ran, the engine's
/// resume state is the record of what is on the disk.
pub struct Look {
    id: u64,
    dest: PathBuf,
    url: url::Url,
    ed2k: Option<mdm_ed2k::FileLink>,
}

/// What a look found: the download, the bytes it has and its size.
pub type Found = (u64, u64, Option<u64>);

/// The downloads of `items` to look up, those on one drive (or one server) together: a network
/// folder that doesn't answer holds up only its own. A video's download keeps no such state: not
/// looked for (a playlist's thousands cost a second, #69).
pub fn looks(items: &[Item]) -> Vec<Vec<Look>> {
    let mut by_drive: std::collections::BTreeMap<PathBuf, Vec<Look>> = Default::default();
    for i in items {
        if i.status == Status::Complete || i.video.is_some() || i.torrent.is_some() {
            continue;
        }
        let ed2k = i.ed2k.as_ref().and_then(|e| e.file_link());
        by_drive.entry(drive_of(&i.dest)).or_default().push(Look {
            id: i.id,
            dest: i.dest.clone(),
            url: i.url.clone(),
            ed2k,
        });
    }
    by_drive.into_values().collect()
}

/// The drive, share or mounted disk a path names, by the path alone.
fn drive_of(p: &Path) -> PathBuf {
    let parts = if cfg!(windows) { 1 } else { 4 };
    p.parent().unwrap_or(p).components().take(parts).collect()
}

/// Look up `looks`, on a thread other than the window's.
pub fn look_up(looks: &[Look]) -> Vec<Found> {
    looks
        .iter()
        .filter_map(|l| {
            // Its files under a former name (`.mdm.part`, Dannex up to 0.6.5): they take
            // today's, so it resumes.
            mdm_engine::state::migrate_legacy(&l.dest);
            // An eD2k file's state is mdm-ed2k's own (its parts and their hashes).
            if let Some(link) = &l.ed2k {
                let done = mdm_ed2k::saved_progress(&l.dest, link)?;
                return Some((l.id, done, Some(link.size)));
            }
            let state = ResumeState::load(&mdm_engine::state::find_state(&l.dest)?).ok()?;
            // A state under this name for another address is another row's (#442).
            (state.url == l.url).then(|| (l.id, state.downloaded(), Some(state.size)))
        })
        .collect()
}
