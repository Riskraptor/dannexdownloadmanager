//! Add torrent for a film of the Movies page (an Internet Archive item: the film in several
//! encodings, with pictures and lists beside them). Only the copy that plays best is chosen, with
//! its subtitles. Watch now is looked up out of sight, and its window opens only when something
//! needs the person.

use super::*;
use mdm_torrent::FileEntry;
use mdm_torrent::media::{self, Kind};

/// The largest copy to watch while it downloads: above it, a smaller one starts sooner and looks
/// the same on most screens.
const HUGE: u64 = 4 << 30;

/// What a look-up out of sight came to.
pub enum Quiet {
    Looking,
    /// The list has this torrent already.
    Here(String),
    Watch(Box<TorrentAdd>),
    /// It failed, or there is nothing to play: its window says so.
    Ask,
}

/// The one copy of the film among `files` to take, and its subtitles; nothing when none plays.
fn copy(files: &[FileEntry]) -> Vec<usize> {
    let ext = |i: usize| {
        files[i]
            .path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    };
    let videos = || {
        (0..files.len()).filter(|i| {
            let f = &files[*i];
            !f.padding && media::kind(&f.path) == Kind::Video && !media::is_extra(&f.path)
        })
    };
    // Made to be played as it comes: the others (a disc's own files) may not seek before their
    // end is there.
    let good = |i: &usize| matches!(ext(*i).as_str(), "mp4" | "m4v" | "mkv" | "webm");
    let best = videos()
        .filter(good)
        .filter(|i| files[*i].size <= HUGE)
        .max_by_key(|i| files[*i].size)
        .or_else(|| videos().filter(good).min_by_key(|i| files[*i].size))
        .or_else(|| videos().max_by_key(|i| files[*i].size));
    let Some(best) = best else {
        return Vec::new();
    };
    let mut out = media::subtitles_for(best, files);
    out.push(best);
    out.sort_unstable();
    out.dedup();
    out
}

impl TorrentDialog {
    /// Only the copy that plays best is ticked when the files come (the Movies page's Download).
    pub fn one_copy(&mut self) {
        self.one_copy = true;
    }

    /// Ticks that copy; false: there is nothing to play.
    pub(super) fn tick_copy(&mut self) -> bool {
        let Some(meta) = &self.meta else {
            return false;
        };
        let take = copy(&meta.files);
        if take.is_empty() {
            return false;
        }
        self.chosen = (0..meta.files.len()).map(|i| take.contains(&i)).collect();
        true
    }

    /// How the look-up goes, its window never drawn: asked every frame until it isn't Looking.
    pub fn quietly(&mut self) -> Quiet {
        let Some(slot) = &self.lookup else {
            return Quiet::Ask;
        };
        let Some(res) = slot.lock().unwrap().take() else {
            return Quiet::Looking;
        };
        if let Ok(meta) = &res
            && self.known.contains(&meta.info_hash)
        {
            return Quiet::Here(meta.info_hash.clone());
        }
        self.answered(res);
        if !self.tick_copy() {
            return Quiet::Ask;
        }
        match self.add() {
            Some(add) => Quiet::Watch(Box::new(add)),
            None => Quiet::Ask,
        }
    }

    /// The look-up isn't wanted any more.
    pub fn give_up(&mut self) {
        if let Some(t) = self.lookup_task.take() {
            t.abort();
        }
        self.lookup = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &[(&str, u64)]) -> Vec<FileEntry> {
        list.iter()
            .map(|(p, mb)| FileEntry {
                path: p.into(),
                size: mb << 20,
                padding: p.starts_with(".pad"),
            })
            .collect()
    }

    #[test]
    fn one_copy_of_a_film_in_many_encodings() {
        let f = files(&[
            ("film/film.mpeg", 3800),
            ("film/film.ogv", 400),
            ("film/film_512kb.mp4", 320),
            ("film/film.mp4", 900),
            ("film/film.en.srt", 0),
            ("film/film.gif", 1),
            (".pad/12", 2000),
        ]);
        assert_eq!(copy(&f), [3, 4]);
    }

    #[test]
    fn a_huge_one_only_when_there_is_no_other() {
        let f = files(&[("a-4k.mkv", 9000), ("a.mkv", 1200)]);
        assert_eq!(copy(&f), [1]);
        let f = files(&[("a-4k.mkv", 9000), ("a-8k.mkv", 30000)]);
        assert_eq!(copy(&f), [0]);
        let f = files(&[("a.avi", 700), ("b.mpeg", 2000)]);
        assert_eq!(copy(&f), [1]);
        assert!(copy(&files(&[("a.iso", 700)])).is_empty());
    }
}
