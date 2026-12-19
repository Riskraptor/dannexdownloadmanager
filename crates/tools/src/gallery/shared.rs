//! What a gallery download's thread shares with its job: the progress, the files counted, those left
//! for gallery-dl.

use super::*;

/// Paths kept of the files saved (to mark them as downloaded from the web at the end); a
/// gallery past this many still downloads, its later files unmarked.
const KEEP_PATHS: usize = 100_000;

/// The files gallery-dl downloads itself named one by one in the log; the others are counted.
pub(super) const NOTED: usize = 20;

#[derive(Default)]
pub(super) struct Shared {
    pub(super) progress: Progress,
    pub(super) files: Files,
    /// gallery-dl downloads files itself now (all of them, or those the engine left it).
    pub(super) helper: bool,
    /// Files saved this run, files already there.
    pub(super) saved: u64,
    pub(super) there: u64,
    /// Of those saved, the ones gallery-dl saved itself.
    pub(super) by_helper: u64,
    /// Bytes of the files saved this run.
    pub(super) bytes: u64,
    /// Every file counted, saved or there, as the file system tells them apart (`key`).
    pub(super) counted: HashSet<String>,
    /// The files saved this run (at most `KEEP_PATHS`).
    pub(super) files_saved: Vec<PathBuf>,
    /// Every file of this gallery seen this run: saved or already there (at most `KEEP_PATHS`),
    /// and those a stop cut short (their part files are there).
    pub(super) known: Vec<PathBuf>,
    /// The listed files left for gallery-dl to download (#769).
    pub(super) left: Vec<PathBuf>,
}

impl Shared {
    /// File `p` saved this run (`size` bytes; by gallery-dl itself: `helper`), counted once.
    pub(super) fn saved(&mut self, p: PathBuf, size: u64, helper: bool) {
        if !self.counted.insert(key(&p)) {
            return;
        }
        self.saved += 1;
        self.by_helper += u64::from(helper);
        self.bytes += size;
        self.files.done += 1;
        if self.files_saved.len() < KEEP_PATHS {
            self.files_saved.push(p.clone());
        }
        if self.known.len() < KEEP_PATHS {
            self.known.push(p);
        }
    }

    /// File `p` found already there, counted once.
    pub(super) fn there(&mut self, p: PathBuf) {
        if !self.counted.insert(key(&p)) {
            return;
        }
        self.there += 1;
        self.files.done += 1;
        if self.known.len() < KEEP_PATHS {
            self.known.push(p);
        }
    }

    pub(super) fn note(&mut self, text: String) {
        self.progress.events.push((SystemTime::now(), text));
    }

    /// The listing's end in the log (#769): how many files, how many there already, and how
    /// many more gallery-dl downloads itself than were named. The files left for gallery-dl.
    pub(super) fn listed_note(&mut self) -> usize {
        let (n, there, left) = (self.files.listed.unwrap_or(0), self.there, self.left.len());
        self.note(format!(
            "The gallery lists {n} files ({there} already there)"
        ));
        if left > NOTED {
            self.note(format!(
                "{} more files the helper program downloads itself",
                left - NOTED
            ));
        }
        left
    }
}
