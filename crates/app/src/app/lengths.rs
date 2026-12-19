//! How long each finished video or song plays, for the list's Length column: read from the file's
//! own header (library/probe.rs) beside the window, only once the column shows, and kept with the
//! download.

use super::*;

/// Files whose header says their length.
const PLAYED: [&str; 9] = [
    "mp4", "m4v", "mov", "m4a", "m4b", "mkv", "webm", "mka", "3gp",
];
/// Files read at a time: a few small reads each, so a long list fills in without one long wait
/// for a slow disk.
const AT_ONCE: usize = 24;

/// The looks made for the Length column.
#[derive(Default)]
pub struct Lengths {
    /// Files looked at that said no length (by download, as it was then), not asked again.
    silent: std::collections::HashMap<u64, PathBuf>,
    /// A look is under way.
    looking: bool,
}

/// Whether `i` has a length to look for.
fn wanted(i: &Item, silent: &std::collections::HashMap<u64, PathBuf>) -> bool {
    i.status == Status::Complete
        && i.length_s.is_none()
        && i.torrent.is_none()
        && i.gallery.is_none()
        && !i.missing
        && i.dest
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| PLAYED.contains(&e.to_ascii_lowercase().as_str()))
        && silent.get(&i.id) != Some(&i.dest)
}

/// Seconds as a player writes them: "4:05", "1:42:05".
pub(crate) fn played(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

impl App {
    /// At every tick: the next few files read, while the list shows their length.
    pub(super) fn lengths_tick(&mut self) {
        if !self.list.is_shown(list::LENGTH) || self.desk.lengths.looking {
            return;
        }
        let silent = &self.desk.lengths.silent;
        let look: Vec<(u64, PathBuf)> = self
            .items
            .iter()
            .filter(|i| wanted(i, silent))
            .take(AT_ONCE)
            .map(|i| (i.id, i.dest.clone()))
            .collect();
        if look.is_empty() {
            return;
        }
        self.desk.lengths.looking = true;
        self.ask_beside(move || {
            let read = look.into_iter().map(|(id, path)| {
                let length = crate::library::probe::file(&path).length;
                let seconds = length.filter(|s| s.is_finite() && *s >= 0.5);
                (id, path, seconds.map(|s| s.round().min(1e7) as u32))
            });
            Beside::Lengths(read.collect())
        });
    }

    /// Their answer: each kept while the download's file is still the one read.
    pub(super) fn lengths_read(&mut self, read: Vec<(u64, PathBuf, Option<u32>)>) {
        self.desk.lengths.looking = false;
        for (id, path, seconds) in read {
            if seconds.is_none() {
                self.desk.lengths.silent.insert(id, path.clone());
            }
            if let Some(item) = self.item(id)
                && item.dest == path
                && seconds.is_some()
            {
                item.length_s = seconds;
                self.dirty = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_read_as_a_player_writes_them() {
        assert_eq!(played(0), "0:00");
        assert_eq!(played(65), "1:05");
        assert_eq!(played(3600 + 42 * 60 + 5), "1:42:05");
    }
}
