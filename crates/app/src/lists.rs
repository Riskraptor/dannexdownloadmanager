//! Whole playlists and channels (playlists.json): the lists still to be read and added (a
//! channel's playlists, each into its own folder), which go on after DDM was closed; the videos
//! of each list followed to its end, to say once how many came without their subtitles; and what
//! was downloaded of lists, so the same list downloaded again takes only what isn't there.
//!
//! Kept here without the window or the network; the app's part is `app/lists_cmds.rs`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use mdm_tools::video::Subs;
use serde::{Deserialize, Serialize};

use crate::model::Category;

mod window;

pub use window::{ListsWindow, Now};

#[cfg(test)]
mod tests;

/// Downloaded videos remembered at most, the oldest forgotten first.
const KEEP_DONE: usize = 20_000;
/// A list that can't be read is tried again after these, seconds; then given up, and said so.
const TRY_AGAIN: [i64; 4] = [30, 2 * 60, 10 * 60, 30 * 60];

/// How a list's videos are downloaded: all of them alike.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct How {
    /// The video tools' choice of formats.
    pub selector: String,
    /// The file type the names are made with (a site may give another).
    pub ext: String,
    /// The category each is listed under: Music for a sound-only quality (#611), else Video.
    pub category: Category,
    /// The subtitles wanted with each.
    #[serde(default)]
    pub subs: Subs,
    /// Started now in the main queue; else they wait there.
    #[serde(default)]
    pub start_now: bool,
}

impl How {
    /// Only the sound is saved.
    pub fn sound(&self) -> bool {
        mdm_tools::resolve::sound_only(&self.selector, &self.ext)
    }
}

/// A list to be read and its videos added: one of a channel's playlists, or all its videos.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: u64,
    /// The download it is part of ([`Batch`]).
    pub batch: u64,
    /// The page that lists its videos.
    pub page: String,
    pub title: String,
    pub folder: PathBuf,
    /// Its files are numbered by their place in it (a playlist; not all of a channel's videos,
    /// whose places change with each new one).
    #[serde(default)]
    pub numbers: bool,
    pub how: How,
    /// The place to read it from: a listing the site broke off goes on there.
    #[serde(default = "one")]
    pub next: u64,
    #[serde(default)]
    tries: usize,
    /// Not before this time (Unix seconds): the site refused.
    #[serde(default)]
    again_at: i64,
}

fn one() -> u64 {
    1
}

/// A playlist or a channel downloaded, until its last video has ended.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Batch {
    pub id: u64,
    pub title: String,
    /// Videos added.
    #[serde(default)]
    pub added: u64,
    /// Not added: downloaded already.
    #[serde(default)]
    pub there: u64,
    /// Those downloaded whose subtitles in a wanted language the site didn't have or give.
    #[serde(default)]
    pub missing: u64,
    /// The languages that were missing, by name.
    #[serde(default)]
    pub languages: Vec<String>,
    /// Lists of it that couldn't be read whole: the list's title and why.
    #[serde(default)]
    pub unread: Vec<(String, String)>,
}

/// Which list a video download came from, and the subtitles it came without.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub batch: u64,
    /// The languages missing, by name (set as it ends).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
}

/// A video of a list, downloaded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Done {
    key: String,
    #[serde(default)]
    sound: bool,
    file: PathBuf,
}

/// Everything kept of lists (`playlists.json`).
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    last_id: u64,
    #[serde(default)]
    pub jobs: Vec<Job>,
    #[serde(default)]
    batches: Vec<Batch>,
    #[serde(default)]
    done: Vec<Done>,
    /// Where each video is in `done`.
    #[serde(skip)]
    places: HashMap<String, Vec<usize>>,
}

/// `playlists.json` written as `json`, whole and atomically.
pub fn write(path: &Path, json: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    mdm_ipc::private_write(path, json)
}

impl Store {
    pub fn path() -> Option<PathBuf> {
        mdm_ipc::data_dir().map(|d| d.join("playlists.json"))
    }

    /// The saved one; a missing file is an empty store, a broken one is kept aside as
    /// `playlists.json.bad` (never overwritten unread).
    pub fn load(path: &Path) -> Store {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Store::default();
        };
        match serde_json::from_str::<Store>(&text) {
            Ok(mut s) => {
                let top = (s.jobs.iter().map(|j| j.id.max(j.batch)))
                    .chain(s.batches.iter().map(|b| b.id))
                    .max()
                    .unwrap_or(0);
                s.last_id = s.last_id.max(top);
                s.index();
                s
            }
            Err(e) => {
                tracing::warn!("playlists: {} unreadable: {e}", path.display());
                let _ = std::fs::rename(path, path.with_extension("json.bad"));
                Store::default()
            }
        }
    }

    pub fn encode(&self) -> std::io::Result<Vec<u8>> {
        serde_json::to_vec(self).map_err(std::io::Error::other)
    }

    fn index(&mut self) {
        self.places.clear();
        for (i, d) in self.done.iter().enumerate() {
            self.places.entry(d.key.clone()).or_default().push(i);
        }
    }

    fn new_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    /// A playlist or a channel named `title` is being downloaded: what its videos are tagged
    /// with.
    pub fn begin(&mut self, title: &str) -> u64 {
        let id = self.new_id();
        self.batches.push(Batch {
            id,
            title: title.trim().to_owned(),
            ..Default::default()
        });
        id
    }

    pub fn batch(&self, id: u64) -> Option<&Batch> {
        self.batches.iter().find(|b| b.id == id)
    }

    fn batch_mut(&mut self, id: u64) -> Option<&mut Batch> {
        self.batches.iter_mut().find(|b| b.id == id)
    }

    /// `n` videos added of download `batch`, `there` left out: downloaded already.
    pub fn added(&mut self, batch: u64, n: u64, there: u64) {
        if let Some(b) = self.batch_mut(batch) {
            b.added += n;
            b.there += there;
        }
    }

    /// The list at `page` is to be read and added, as part of download `batch`.
    pub fn push(
        &mut self,
        batch: u64,
        page: String,
        title: String,
        folder: PathBuf,
        numbers: bool,
        how: How,
    ) {
        let id = self.new_id();
        self.jobs.push(Job {
            id,
            batch,
            page,
            title,
            folder,
            numbers,
            how,
            next: 1,
            tries: 0,
            again_at: 0,
        });
    }

    /// The next list to read at `now`: the first that isn't waiting to be tried again.
    pub fn due(&self, now: i64) -> Option<&Job> {
        self.jobs.iter().find(|j| j.again_at <= now)
    }

    /// When the next one is to be tried, while all of them wait.
    pub fn next_at(&self) -> Option<i64> {
        self.jobs.iter().map(|j| j.again_at).min()
    }

    /// Job `id` was read to its end.
    pub fn read(&mut self, id: u64) {
        self.jobs.retain(|j| j.id != id);
    }

    /// Job `id`'s list is longer than DDM lists: read as far as that, and said so (`why`).
    pub fn cut_short(&mut self, id: u64, why: String) {
        let Some(at) = self.jobs.iter().position(|j| j.id == id) else {
            return;
        };
        let job = self.jobs.remove(at);
        if let Some(b) = self.batch_mut(job.batch) {
            b.unread.push((job.title, why));
        }
    }

    /// Job `id`'s reading broke off before place `next`, for `why`: gone on with later, from
    /// there; given up after a few tries in a row that brought nothing (false).
    pub fn broke_off(&mut self, id: u64, next: u64, why: &str, now: i64) -> bool {
        let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) else {
            return false;
        };
        if next > j.next {
            j.next = next;
            j.tries = 0;
        }
        if let Some(wait) = TRY_AGAIN.get(j.tries) {
            j.tries += 1;
            j.again_at = now + wait;
            return true;
        }
        let (batch, title) = (j.batch, j.title.clone());
        self.jobs.retain(|j| j.id != id);
        if let Some(b) = self.batch_mut(batch) {
            b.unread.push((title, why.to_owned()));
        }
        false
    }

    /// Stop reading the lists not read yet (those added stay).
    pub fn stop(&mut self) {
        self.jobs.clear();
    }

    /// A video of list download `tag` was downloaded to `file`.
    pub fn downloaded(&mut self, tag: &Tag, key: String, sound: bool, file: PathBuf) {
        if let Some(b) = self.batch_mut(tag.batch)
            && !tag.missing.is_empty()
        {
            b.missing += 1;
            for l in &tag.missing {
                if !b.languages.contains(l) {
                    b.languages.push(l.clone());
                }
            }
        }
        if self.files(&key, sound).any(|f| f == file) {
            return;
        }
        if self.done.len() >= KEEP_DONE {
            self.done.drain(..KEEP_DONE / 20);
            self.index();
        }
        self.places
            .entry(key.clone())
            .or_default()
            .push(self.done.len());
        self.done.push(Done { key, sound, file });
    }

    /// Where video `key` was downloaded (its sound only: `sound`), as far as is known: the files
    /// may be gone since.
    pub fn files(&self, key: &str, sound: bool) -> impl Iterator<Item = &Path> {
        self.places
            .get(key)
            .into_iter()
            .flatten()
            .filter_map(|i| self.done.get(*i))
            .filter(move |d| d.sound == sound)
            .map(|d| d.file.as_path())
    }

    /// Where every video was downloaded, by its key: whether its sound only, and the file.
    pub fn all(&self) -> HashMap<String, Vec<(bool, PathBuf)>> {
        let mut files: HashMap<String, Vec<(bool, PathBuf)>> = HashMap::new();
        for d in &self.done {
            files
                .entry(d.key.clone())
                .or_default()
                .push((d.sound, d.file.clone()));
        }
        files
    }

    /// The downloads that have ended: no list of theirs left to read, and no video of theirs
    /// among those still to come (`open`). They are no longer followed.
    pub fn ended(&mut self, open: &HashSet<u64>) -> Vec<Batch> {
        let jobs: HashSet<u64> = self.jobs.iter().map(|j| j.batch).collect();
        let (over, on) = std::mem::take(&mut self.batches)
            .into_iter()
            .partition(|b| !jobs.contains(&b.id) && !open.contains(&b.id));
        self.batches = on;
        over
    }

    /// No playlist or channel is under way.
    pub fn idle(&self) -> bool {
        self.batches.is_empty()
    }
}

/// The name of the video at `place` in a list of `total`: "03 - Title", as many digits as the
/// list's last place needs (two at least).
pub fn numbered(place: u64, total: u64, title: &str) -> String {
    let width = total.max(place).to_string().len().max(2);
    format!("{place:0width$} - {title}")
}

/// What is said once a playlist or a channel has ended, `failed` of its videos not downloaded:
/// None when there is nothing to say beyond the list of downloads itself.
pub fn end_text(b: &Batch, failed: u64) -> Option<String> {
    let mut out = Vec::new();
    if b.missing > 0 {
        // The form follows {n}, the playlist's videos.
        // i18n: said once a whole playlist is downloaded: {missing} of its {n} videos have no subtitles in the languages chosen ({languages}: their names, "Croatian, French")
        let text = crate::i18n::tn(
            b.added,
            "Subtitles missing for {missing} of {n} video: {languages}.",
            "Subtitles missing for {missing} of {n} videos: {languages}.",
        );
        out.push(crate::i18n::fmt(
            &text,
            &[
                ("missing", &crate::i18n::integer(b.missing)),
                ("languages", &b.languages.join(", ")),
            ],
        ));
    }
    if failed > 0 {
        // The form follows {n}, the playlist's videos.
        // i18n: said once a whole playlist has ended: {failed} of its {n} videos failed; each one's row in the list of downloads says why
        let text = crate::i18n::tn(
            b.added,
            "Not downloaded: {failed} of {n} video (its row in the list says why).",
            "Not downloaded: {failed} of {n} videos (their rows in the list say why).",
        );
        out.push(crate::i18n::fmt(
            &text,
            &[("failed", &crate::i18n::integer(failed))],
        ));
    }
    for (title, why) in &b.unread {
        out.push(crate::i18n::fmt(
            // i18n: said once a channel has ended: one of its playlists couldn't be listed to its end; {title} = the playlist's, {error} = why
            crate::i18n::t("Not listed to its end: {title} ({error})"),
            &[("title", &crate::i18n::isolate(title)), ("error", why)],
        ));
    }
    if out.is_empty() {
        return None;
    }
    out.insert(0, b.title.clone());
    Some(out.join("\n"))
}
