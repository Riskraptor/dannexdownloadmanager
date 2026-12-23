//! Extracting archives when their download completes (#37): a Link grabber package's that says
//! so, or every archive with Options → Archives → "Extract archives when their download
//! completes"; and right-click → Extract on a finished one. A split archive waits for its last
//! volume. One archive at a time, on a thread of its own (mdm-extract does the work, into a
//! staging folder, so a failure leaves only the archive); each extracted file is marked as
//! downloaded from the archive's site, as the archive is. Afterwards the archive goes to the
//! Recycle Bin (the Trash) only when its package or Options says so. An archive that isn't
//! extracted is tested, and a damaged ZIP mended (`testing`).

mod testing;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_extract::{Checked, Error, Part, Report, volume_key};

pub use self::testing::{Said, Source};

use crate::dialogs::{Outcome, window};
use crate::model::{Item, Status};
use crate::settings::Settings;
use crate::winui::{self, ButtonKind, LIGHT_BG, LIGHT_TEXT, r};

/// One archive to extract, or only to test: its downloads (a split one's every volume) and where
/// it goes.
#[derive(Clone)]
struct Job {
    /// False: only tested.
    extract: bool,
    /// Its damaged parts were found: fetched again before anything else (once).
    mend: Option<testing::Mend>,
    /// The downloads of its volumes, the first volume's first (its log tells the outcome).
    ids: Vec<u64>,
    /// The first volume (what is extracted).
    archive: PathBuf,
    /// Every volume's file (what goes to the Recycle Bin afterwards).
    files: Vec<PathBuf>,
    password: Option<String>,
    /// The passwords that opened other archives, tried when it needs one.
    kept: Vec<String>,
    /// The password that opens it is kept for other archives.
    keep: bool,
    delete: bool,
    /// Right-click → Extract (said again, a missing 7-Zip, each time).
    by_hand: bool,
    subfolder: mdm_extract::Subfolder,
    /// Where the archive came from, for the mark on what it holds.
    url: url::Url,
    referer: Option<String>,
}

/// What came of an archive.
enum Ended {
    Extracted(Result<Report, Error>),
    Tested(Result<Checked, Error>),
}

/// An archive's outcome, from its thread.
struct Done {
    ended: Ended,
    /// Its damaged parts were fetched again.
    mended: bool,
    /// Where it is damaged, when its parts could be fetched again.
    parts: Vec<Part>,
    /// The password that opened it.
    password: Option<String>,
    /// With "delete the archive", whether it went to the Trash (moved there on that thread too:
    /// `gio trash`, `trash`, the Finder, which may ask first, are programs the window's thread
    /// doesn't wait for, #222).
    trashed: Option<bool>,
}

type Slot = Arc<Mutex<Option<Done>>>;

struct Running {
    job: Job,
    result: Slot,
    cancel: Arc<AtomicBool>,
    /// The same for what it waits for from the network.
    offline: tokio_util::sync::CancellationToken,
}

impl Running {
    fn halt(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.offline.cancel();
    }
}

#[derive(Default)]
pub struct Extracts {
    queue: VecDeque<Job>,
    running: Option<Running>,
    /// An archive whose damaged parts could be fetched again: how its server is asked for them is
    /// the app's to say ([`Extracts::mend`]).
    wanting: Option<(Job, Vec<Part>)>,
    /// What the app does about the archives tested.
    said: Vec<Said>,
    /// The password that opened the last archive, to be kept ([`Extracts::opened_with`]).
    opened: Option<String>,
    /// An archive that needs its password (or another one): asked in a small window.
    pub ask: Option<PasswordDialog>,
    /// A 7z or RAR archive and no 7-Zip: said in a small window (once a session when it was
    /// extracted by itself; each time Extract is chosen).
    pub needs_7zip: Option<ToolDialog>,
    told_7zip: bool,
}

/// Is this file name an archive's (or one volume of one)? By name only: the first bytes decide
/// once it is extracted.
pub fn archive_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    volume_key(&lower).is_some()
        || [
            ".zip", ".7z", ".rar", ".tar", ".tgz", ".tar.gz", ".txz", ".tar.xz", ".gz", ".xz",
        ]
        .iter()
        .any(|e| lower.ends_with(e) && lower.len() > e.len())
}

/// The volumes of the archive `item` is part of, among `items`: the downloads in its folder (and
/// its package, if it has one) whose names are volumes of the same set, in volume order. One
/// item for an archive in one file.
fn volume_set<'a>(item: &'a Item, items: &'a [Item]) -> Vec<(u32, &'a Item)> {
    let Some(v) = volume_key(&item.file_name) else {
        return vec![(1, item)];
    };
    let dir = item.dest.parent();
    let pkg = item.package.as_ref().map(|p| p.id);
    let mut set: Vec<(u32, &Item)> = items
        .iter()
        .filter(|i| i.dest.parent() == dir && i.package.as_ref().map(|p| p.id) == pkg)
        .filter_map(|i| {
            let w = volume_key(&i.file_name)?;
            (w.kind == v.kind && w.base.to_lowercase() == v.base.to_lowercase())
                .then_some((w.index, i))
        })
        .collect();
    set.sort_by_key(|(n, _)| *n);
    set.dedup_by_key(|(n, _)| *n);
    set
}

impl Extracts {
    /// Download `id` just finished: queue its archive, when its last volume is there, to be
    /// extracted, else to be tested.
    pub fn finished(&mut self, id: u64, items: &[Item], settings: &Settings) {
        let Some(item) = items.iter().find(|i| i.id == id) else {
            return;
        };
        let wanted = match &item.package {
            Some(p) => p.extract,
            None => settings.extract_auto,
        };
        if wanted {
            self.offer(item, items, settings, false);
        } else if settings.archive_test && testing::tested_name(&item.file_name) {
            self.queue(item, items, settings, false, false);
        }
    }

    /// Right-click → Extract (or a download finishing): queue `item`'s archive, unless it waits
    /// for its turn or is being extracted. One extracted before is extracted again: another file
    /// of its name came.
    pub fn offer(&mut self, item: &Item, items: &[Item], settings: &Settings, by_hand: bool) {
        self.queue(item, items, settings, by_hand, true);
    }

    fn queue(
        &mut self,
        item: &Item,
        items: &[Item],
        settings: &Settings,
        by_hand: bool,
        extract: bool,
    ) {
        if item.status != Status::Complete
            || item.torrent.is_some()
            || item.video.is_some()
            || item.fills_folder()
            || !archive_name(&item.file_name)
        {
            return;
        }
        let set = volume_set(item, items);
        // Every volume downloaded, numbered from 1 with none missing in between (a later one
        // may still be to come: the extractor says so then).
        if set.iter().any(|(_, i)| i.status != Status::Complete)
            || set.iter().enumerate().any(|(k, (n, _))| *n != k as u32 + 1)
        {
            return;
        }
        // A test reads all of it: not one so large that the disk is busy for minutes.
        let size = |i: &Item| i.size.unwrap_or(i.downloaded);
        if !extract && set.iter().map(|(_, i)| size(i)).sum::<u64>() > testing::MOST {
            return;
        }
        self.told_7zip |= settings.seven_zip_quiet;
        let (_, first) = set[0];
        let archive = first.dest.clone();
        // One that is only tested may be asked to be extracted too.
        let mut jobs = (self.queue.iter()).chain(self.running.as_ref().map(|r| &r.job));
        if jobs.any(|j| j.archive == archive && (j.extract || !extract)) {
            return;
        }
        let pkg = item.package.as_ref();
        self.queue.push_back(Job {
            extract,
            mend: None,
            ids: set.iter().map(|(_, i)| i.id).collect(),
            files: set.iter().map(|(_, i)| i.dest.clone()).collect(),
            archive,
            password: pkg.and_then(|p| p.password.clone()),
            kept: settings.archive_passwords().map(str::to_owned).collect(),
            keep: settings.archive_passwords_keep,
            delete: pkg.map_or(settings.extract_delete, |p| p.delete_after),
            by_hand,
            subfolder: settings.extract_into(),
            url: first.url.clone(),
            referer: first.context.referer.clone(),
        });
    }

    /// What is done now with download `id`'s archive (one of its volumes), as the list says it.
    pub fn status(&self, id: u64) -> Option<&'static str> {
        let job = &self.running.as_ref()?.job;
        job.ids.contains(&id).then(|| {
            if job.mend.is_some() {
                // i18n: a download's status: the damaged parts of its archive are downloaded again
                crate::i18n::t("Repairing...")
            } else if job.extract {
                // i18n: a download's status: its archive is being extracted (#37)
                crate::i18n::t("Extracting...")
            } else {
                // i18n: a download's status: its archive is read through, to see that nothing in it is damaged
                crate::i18n::t("Testing...")
            }
        })
    }

    /// Is download `id`'s archive being extracted, or waiting for its turn?
    pub fn under_way(&self, id: u64) -> bool {
        (self.queue.iter())
            .chain(self.running.as_ref().map(|r| &r.job))
            .any(|j| j.extract && j.ids.contains(&id))
    }

    /// Stop extracting the archive of any of `ids` (right-click → Stop extracting, or they are
    /// being deleted), and forget the ones queued.
    pub fn forget(&mut self, ids: &[u64]) {
        if let Some(r) = &self.running
            && r.job.ids.iter().any(|i| ids.contains(i))
        {
            r.halt();
        }
        self.queue
            .retain(|j| !j.ids.iter().any(|i| ids.contains(i)));
    }

    /// The password that opened an archive since this was last asked, when it is to be kept.
    pub fn opened_with(&mut self) -> Option<String> {
        self.opened.take()
    }

    /// Closing: the archive being extracted stops (its staging folder goes).
    pub fn stop(&mut self) {
        if let Some(r) = &self.running {
            r.halt();
        }
        self.queue.clear();
    }

    /// Is an archive being extracted, or waiting its turn? Not one whose password is asked: that
    /// waits for the person.
    pub fn busy(&self) -> bool {
        self.running.is_some() || !self.queue.is_empty()
    }

    /// An archive done: its outcome into the log; the next one started. True when an item
    /// changed (the list is saved).
    pub fn poll(&mut self, items: &mut [Item], ctx: &egui::Context) -> bool {
        let mut changed = false;
        let done = self
            .running
            .as_ref()
            .and_then(|r| r.result.lock().unwrap().take());
        if let Some(done) = done
            && let Some(run) = self.running.take()
        {
            self.finish(run.job, done, items);
            changed = true;
        }
        if self.running.is_none()
            && let Some(job) = self.queue.pop_front()
        {
            if job.extract
                && job.mend.is_none()
                && let Some(i) = items.iter_mut().find(|i| i.id == job.ids[0])
            {
                i.note(crate::i18n::t("Extracting the archive..."));
            }
            self.running = Some(start(job, ctx));
            changed = true;
        }
        changed
    }

    fn finish(&mut self, job: Job, done: Done, items: &mut [Item]) {
        let Done {
            ended,
            mended,
            parts,
            password,
            trashed,
        } = done;
        if self.mends(&job, parts, items) {
            return;
        }
        self.judge(job.ids[0], &ended, mended, items);
        let Ended::Extracted(result) = ended else {
            return;
        };
        if result.is_ok() && job.keep {
            self.opened = password;
        }
        let name = job
            .archive
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let note = |items: &mut [Item], text: String| {
            if let Some(i) = items.iter_mut().find(|i| i.id == job.ids[0]) {
                i.note(text);
            }
        };
        let report = match result {
            Ok(r) => r,
            Err(e @ (Error::NeedsPassword | Error::WrongPassword)) => {
                note(items, failed(&name, &e));
                // Asked once at a time; a second archive waiting for its password is told in its
                // log, to try again with Extract.
                if self.ask.is_none() {
                    self.ask = Some(PasswordDialog::new(job, matches!(e, Error::WrongPassword)));
                }
                return;
            }
            Err(e) => {
                note(items, failed(&name, &e));
                if matches!(e, Error::NoTool) && (job.by_hand || !self.told_7zip) {
                    self.told_7zip = true;
                    self.needs_7zip = Some(ToolDialog {
                        name,
                        dont_show: false,
                    });
                }
                return;
            }
        };
        let folder = crate::i18n::ltr(&report.folder.display().to_string());
        note(
            items,
            crate::i18n::fmt(
                // i18n: in a download's log: {n} is a number of files, {folder} where they went
                &crate::i18n::tn(
                    report.files,
                    "Extracted {n} file to {folder}",
                    "Extracted {n} files to {folder}",
                ),
                &[("folder", &folder)],
            ),
        );
        if !report.skipped.is_empty() {
            note(
                items,
                // i18n: in a download's log, after extracting: entries of the archive not written (links, names that would leave the folder)
                crate::i18n::tn(
                    report.skipped.len() as u64,
                    "{n} entry was left out (a link, or a name this folder can't have)",
                    "{n} entries were left out (links, or names this folder can't have)",
                ),
            );
            for (entry, why) in &report.skipped {
                tracing::info!("extract: left out {entry:?}: {why}");
            }
            if job.delete {
                note(
                    items,
                    // i18n: in a download's log: the archive was to be deleted after extracting, but stays because some of it was left out
                    crate::i18n::t("The archive was kept, as not all of it was extracted")
                        .to_owned(),
                );
            }
        }
        if report.renamed > 0 {
            note(
                items,
                // i18n: in a download's log, after extracting
                crate::i18n::tn(
                    report.renamed,
                    "{n} file had the name of a file there already and was numbered",
                    "{n} files had the name of a file there already and were numbered",
                ),
            );
        }
        if let Some(gone) = trashed {
            let text = match (gone, cfg!(windows)) {
                // i18n: in a download's log: the downloaded archive, after it was extracted
                (true, true) => crate::i18n::t("The archive was moved to the Recycle Bin"),
                // i18n: in a download's log (Linux and macOS): the downloaded archive, after it was extracted
                (true, false) => crate::i18n::t("The archive was moved to the Trash"),
                // i18n: in a download's log: the downloaded archive, after it was extracted
                (false, true) => {
                    crate::i18n::t("The archive could not be moved to the Recycle Bin: it was kept")
                }
                // i18n: in a download's log (Linux and macOS): the downloaded archive, after it was extracted
                (false, false) => {
                    crate::i18n::t("The archive could not be moved to the Trash: it was kept")
                }
            };
            note(items, text.to_owned());
        }
    }

    /// The password window's answer: extract again with it, or leave the archive.
    pub fn answer(&mut self, password: Option<String>) {
        let Some(ask) = self.ask.take() else { return };
        if let Some(pw) = password {
            let mut job = ask.job;
            job.password = Some(pw);
            // Tried before it was asked.
            job.kept.clear();
            if !self.queue.iter().any(|j| j.archive == job.archive) {
                self.queue.push_front(job);
            }
        }
    }
}

/// Tests only: the 7-Zip program to use instead of the one installed; empty or `none`: as if
/// 7-Zip weren't installed (the "needs 7-Zip" message). Never set for users.
const TEST_7ZIP: &str = "MDM_TEST_7ZIP";

/// 7-Zip's program, which extracts 7z and RAR archives: the installed one (Options → Archives
/// says which), or a test's `MDM_TEST_7ZIP`.
pub fn seven_zip() -> Option<PathBuf> {
    match std::env::var_os(TEST_7ZIP) {
        Some(v) if v.is_empty() || v.eq_ignore_ascii_case("none") => None,
        Some(v) => Some(PathBuf::from(v)),
        None => mdm_extract::find_7zip(),
    }
}

/// Why `name` wasn't extracted, for its download's log.
fn failed(name: &str, e: &Error) -> String {
    let why = match e {
        // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: ")
        Error::NeedsPassword => crate::i18n::t("it needs a password").to_owned(),
        // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: ")
        Error::WrongPassword => crate::i18n::t("the password is wrong").to_owned(),
        // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: ")
        Error::MissingVolume(0) => crate::i18n::t("a volume of it is missing").to_owned(),
        Error::MissingVolume(n) => crate::i18n::fmt(
            // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: "); {n} is the volume's number
            crate::i18n::t("volume {n} of it is missing"),
            &[("n", &crate::i18n::integer(u64::from(*n)))],
        ),
        Error::Damaged(why) => {
            tracing::info!("extract: {name:?}: {why}");
            // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: ")
            crate::i18n::t("it is damaged, or not the archive its name says").to_owned()
        }
        Error::TooBig { would, limit } => crate::i18n::fmt(
            // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: "); sizes like "4.00 GB"
            crate::i18n::t(
                "it would write {size}, more than the {limit} there is room or reason for",
            ),
            &[
                ("size", &crate::model::size(*would)),
                ("limit", &crate::model::size(*limit)),
            ],
        ),
        // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: ")
        Error::TooMany => crate::i18n::t("it holds too many files or folders").to_owned(),
        // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: "); 7-Zip is a program's name
        Error::NoTool => {
            crate::i18n::t("7z and RAR archives need 7-Zip, which isn't installed").to_owned()
        }
        // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: ")
        Error::Unsupported => crate::i18n::t("it is not an archive DDM extracts").to_owned(),
        // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: ")
        Error::Cancelled => crate::i18n::t("it was stopped").to_owned(),
        Error::Io(e) => crate::errors::describe(&mdm_engine::Error::Io(Arc::new(
            std::io::Error::new(e.kind(), e.to_string()),
        ))),
    };
    crate::i18n::fmt(
        // i18n: in a download's log: {name} is the archive's file name, {why} the reason
        crate::i18n::t("Couldn't extract {name}: {why}"),
        &[("name", &crate::i18n::isolate(name)), ("why", &why)],
    )
}

fn start(job: Job, ctx: &egui::Context) -> Running {
    let result: Slot = Arc::default();
    let cancel = Arc::new(AtomicBool::new(false));
    let offline = tokio_util::sync::CancellationToken::new();
    let (slot, stop, ctx) = (result.clone(), cancel.clone(), ctx.clone());
    let (halted, j) = (offline.clone(), job.clone());
    let spawned = std::thread::Builder::new()
        .name("extract".into())
        .spawn(move || {
            let work = std::panic::AssertUnwindSafe(|| work(&j, &stop, halted));
            let done = std::panic::catch_unwind(work)
                .unwrap_or_else(|_| Done::failed(&j, Error::Damaged("the decoder failed".into())));
            *slot.lock().unwrap() = Some(done);
            ctx.request_repaint();
        });
    if let Err(e) = spawned {
        *result.lock().unwrap() = Some(Done::failed(&job, Error::Io(e)));
    }
    Running {
        job,
        result,
        cancel,
        offline,
    }
}

impl Done {
    fn of(ended: Ended) -> Done {
        Done {
            ended,
            mended: false,
            parts: Vec::new(),
            password: None,
            trashed: None,
        }
    }

    fn failed(job: &Job, e: Error) -> Done {
        Done::of(if job.extract {
            Ended::Extracted(Err(e))
        } else {
            Ended::Tested(Err(e))
        })
    }
}

/// `j`'s work, on its thread: mended when it is to be, then extracted or tested. A ZIP found
/// damaged says where, once.
fn work(j: &Job, stop: &AtomicBool, halted: tokio_util::sync::CancellationToken) -> Done {
    let mended = match &j.mend {
        Some(m) if !m.run(&j.archive, stop, halted) => {
            // As damaged as it was: that needs no second look.
            return if stop.load(Ordering::Relaxed) {
                Done::failed(j, Error::Cancelled)
            } else if j.extract {
                Done::failed(j, Error::Damaged("its damaged parts stay".into()))
            } else {
                Done::of(Ended::Tested(Ok(Checked::Damaged(Vec::new()))))
            };
        }
        mend => mend.is_some(),
    };
    let test = || mdm_extract::check(&j.archive, seven_zip().as_deref(), Some(stop));
    if !j.extract {
        let checked = test();
        let parts = match &checked {
            Ok(Checked::Damaged(parts)) => parts.clone(),
            _ => Vec::new(),
        };
        return Done {
            mended,
            parts,
            ..Done::of(Ended::Tested(checked))
        };
    }
    let (r, password) = first_to_open(j, |password| run(j, password, stop));
    let parts = match &r {
        Err(Error::Damaged(_)) if !mended => match test() {
            Ok(Checked::Damaged(parts)) => parts,
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    // Extracted whole: the archive (and its volumes) to the Trash, when asked. One that had
    // entries left out is kept: it is the only place they are.
    let whole = r.as_ref().is_ok_and(|r| r.skipped.is_empty());
    let trashed = (whole && j.delete).then(|| {
        let present: Vec<PathBuf> = j.files.iter().filter(|f| f.exists()).cloned().collect();
        crate::trash::all_to_bin(&present)
    });
    Done {
        ended: Ended::Extracted(r),
        mended,
        parts,
        password,
        trashed,
    }
}

/// How long the passwords kept from other archives are tried on one: some formats tell a wrong
/// one only once everything was unpacked with it.
const TRY_KEPT: Duration = Duration::from_secs(120);

/// Extract `job`'s archive (`extract`, given a password) with its own password (or none), then, if
/// that doesn't open it, with the ones kept: the outcome, and the password that opened it.
fn first_to_open(
    job: &Job,
    extract: impl Fn(Option<&str>) -> Result<Report, Error>,
) -> (Result<Report, Error>, Option<String>) {
    let locked =
        |r: &Result<Report, Error>| matches!(r, Err(Error::NeedsPassword | Error::WrongPassword));
    let first = extract(job.password.as_deref());
    if !locked(&first) {
        return (first, job.password.clone());
    }
    let since = Instant::now();
    for pw in &job.kept {
        if since.elapsed() > TRY_KEPT {
            break;
        }
        let r = extract(Some(pw));
        // A wrong one may also read as damage.
        if r.is_ok() || matches!(r, Err(Error::Cancelled)) {
            return (r, Some(pw.clone()));
        }
    }
    (first, None)
}

fn run(job: &Job, password: Option<&str>, cancel: &AtomicBool) -> Result<Report, Error> {
    let dest = job
        .archive
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let size: u64 = job
        .files
        .iter()
        .filter_map(|f| f.metadata().ok())
        .map(|m| m.len())
        .sum();
    let mut limits = mdm_extract::Limits::for_archive(size);
    // No more than the disk has room for (keeping the engine's margin free).
    if let Some(v) = mdm_engine::disk::volume_of(&dest) {
        limits.total = limits
            .total
            .min(v.free.saturating_sub(mdm_engine::disk::MARGIN));
    }
    let hook = crate::app::mark_hook(&job.url, job.referer.as_deref());
    let mut on_file = |p: &Path| (hook.0)(p);
    let mut policy = mdm_extract::Policy {
        dest,
        subfolder: job.subfolder,
        password: password.map(str::to_owned),
        limits,
        tool: seven_zip(),
        on_file: &mut on_file,
        cancel: Some(cancel),
    };
    mdm_extract::extract(&job.archive, &mut policy)
}

/// "7-Zip needed": a 7z or RAR archive, and 7-Zip isn't installed. Get 7-Zip opens its site; on
/// Linux the package to install is named, as programs come from the distribution there.
pub struct ToolDialog {
    name: String,
    /// Not again for an archive that was to be extracted by itself.
    pub dont_show: bool,
}

impl ToolDialog {
    /// `Done(())` or Closed: the window goes.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        window(
            ctx,
            "needs-7zip",
            // i18n: window title: 7-Zip (a program's name) must be installed
            "7-Zip needed",
            [400.0, 140.0],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let line = crate::i18n::fmt(
                    // i18n: in the "7-Zip needed" window: {name} is the archive's file name; 7-Zip is a program's name
                    crate::i18n::t(
                        "{name} is a 7z or RAR archive. DDM extracts those with 7-Zip, which isn't installed.",
                    ),
                    &[("name", &crate::i18n::isolate(&self.name))],
                );
                winui::paragraph(
                    &p,
                    o.x + 11.0,
                    o.y + 21.0,
                    &line,
                    LIGHT_TEXT(),
                    o.x + 389.0,
                    14.0,
                );
                winui::paragraph(
                    &p,
                    o.x + 11.0,
                    o.y + 56.0,
                    if cfg!(target_os = "linux") {
                        // i18n: in the "7-Zip needed" window on Linux, under why; 7zip and p7zip-full are names of packages
                        crate::i18n::t(
                            "Install the package 7zip (p7zip-full on older systems), then right-click the download and choose Extract.",
                        )
                    } else {
                        // i18n: in the "7-Zip needed" window, under why
                        crate::i18n::t(
                            "Install 7-Zip (free), then right-click the download and choose Extract.",
                        )
                    },
                    winui::MUTED(),
                    o.x + 389.0,
                    14.0,
                );
                winui::checkbox_light(
                    ui,
                    o + egui::vec2(11.0, 84.0),
                    &mut self.dont_show,
                    "Don't show this again",
                    true,
                );
                let all = [
                    // i18n: button: opens 7-Zip's website (7-Zip is a program's name)
                    (crate::i18n::mark("Get 7-Zip"), ButtonKind::Normal),
                    (crate::i18n::mark("OK"), ButtonKind::Default),
                ];
                let site = !cfg!(target_os = "linux");
                let shown = if site { &all[..] } else { &all[1..] };
                let row = winui::buttons_light_right(ui, o, 389.0, 108.0, shown);
                if site && row[0].clicked() {
                    crate::launch::open("https://www.7-zip.org/");
                }
                let ok = row.last().is_some_and(|b| b.clicked());
                if ok || winui::escape_pressed(ui) || winui::enter_pressed(ui) {
                    Outcome::Done(())
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// "Password for an archive": asked when one is encrypted (again when the password was wrong).
pub struct PasswordDialog {
    job: Job,
    wrong: bool,
    password: String,
    focused: bool,
}

impl PasswordDialog {
    fn new(job: Job, wrong: bool) -> Self {
        let password = if wrong {
            job.password.clone().unwrap_or_default()
        } else {
            String::new()
        };
        PasswordDialog {
            job,
            wrong,
            password,
            focused: false,
        }
    }

    /// `Done(Some(password))`: extract with it; `Done(None)` or Closed: leave the archive.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Option<String>> {
        let name = self
            .job
            .archive
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        window(
            ctx,
            "archive-password",
            "Archive password",
            [380.0, 136.0],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let line = crate::i18n::fmt(
                    if self.wrong {
                        // i18n: in Archive password: {name} is the archive's file name
                        crate::i18n::t("Wrong password for {name}. Type it again:")
                    } else {
                        // i18n: in Archive password: {name} is the archive's file name
                        crate::i18n::t("{name} is protected by a password:")
                    },
                    &[("name", &crate::i18n::isolate(&name))],
                );
                winui::fit(
                    ui,
                    &p,
                    o.x + 11.0,
                    o.y + 21.0,
                    &line,
                    if self.wrong {
                        winui::ERROR()
                    } else {
                        LIGHT_TEXT()
                    },
                    o.x + 369.0,
                    "archive-password-line",
                );
                let edit = winui::password_light(
                    ui,
                    r(o, 11.0, 31.0, 358.0, 23.0),
                    &mut self.password,
                    true,
                );
                // i18n: what a screen reader calls the Archive password window's box
                let label = crate::i18n::t("Archive password");
                ui.ctx().accesskit_node_builder(edit.id, |n| {
                    n.set_label(label);
                    // UI Automation's id (a password box's name is not read out to tools).
                    n.set_author_id("archive-password");
                });
                if !self.focused {
                    edit.request_focus();
                    self.focused = true;
                }
                winui::checkbox_light(
                    ui,
                    o + egui::vec2(11.0, 64.0),
                    &mut self.job.keep,
                    // i18n: Archive password: check box; the password typed is kept, and tried first on the next locked archives
                    "Keep it, and try it on other archives",
                    true,
                );
                let has = !self.password.is_empty();
                // As wide as their labels in this language (#192).
                let [ok_at, skip_at] = winui::buttons_to_right(
                    &ui.painter().clone(),
                    369.0,
                    8.0,
                    &[("Extract", 73.0), ("Cancel", 73.0)],
                    160.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                let ok = winui::button_light(
                    ui,
                    r(o, ok_at.0, 104.0, ok_at.1, 21.0),
                    // i18n: button: extract the archive with the password typed
                    "Extract",
                    if has {
                        ButtonKind::Default
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                )
                .clicked();
                let skip = winui::button_light(
                    ui,
                    r(o, skip_at.0, 104.0, skip_at.1, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                if skip || winui::escape_pressed(ui) {
                    Outcome::Done(None)
                } else if (ok || winui::enter_pressed(ui)) && has {
                    Outcome::Done(Some(std::mem::take(&mut self.password)))
                } else {
                    Outcome::Open
                }
            },
        )
    }
}
