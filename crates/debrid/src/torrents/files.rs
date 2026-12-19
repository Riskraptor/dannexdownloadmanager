//! Which of a torrent's files are taken from the service, and which of those on the disk this
//! torrent wrote.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::RemoteFile;

/// A file the person ticked, as the torrent names it (`/`-separated, within its folder).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub path: String,
    pub size: u64,
}

/// A file this torrent writes, kept with it from the moment it starts: another download's file
/// under the same name is never taken for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Written {
    /// Which of the service's files (`key`).
    pub of: String,
    pub file: PathBuf,
}

/// What a record names the `i`th of the service's files by: its path, or its place when the
/// service names it only once it is unlocked.
pub(super) fn key(i: usize, f: &RemoteFile) -> String {
    match f.path.trim() {
        "" => format!("#{i}"),
        path => path.to_owned(),
    }
}

fn parts(path: &str) -> Vec<&str> {
    path.split(['/', '\\'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect()
}

/// The places in `there` (path, size; 0: unknown) of the files `wanted` names. A service keeps a
/// file under the torrent's folder or not, and may write its name another way: the whole path is
/// looked for first, then the name, each with its size, then a size only one file has.
pub(crate) fn pick(wanted: &[Wanted], there: &[(&str, u64)]) -> Vec<usize> {
    let mut by_size: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, (_, size)) in there.iter().enumerate() {
        by_size.entry(*size).or_default().push(i);
    }
    let paths: Vec<Vec<&str>> = there.iter().map(|(p, _)| parts(p)).collect();
    let mut taken = vec![false; there.len()];
    let mut left: Vec<&Wanted> = wanted.iter().collect();
    let sized = |size: u64| {
        let same = by_size.get(&size).into_iter().flatten();
        let unknown = by_size.get(&0).filter(|_| size != 0).into_iter().flatten();
        same.chain(unknown).copied()
    };
    for look in [0, 1, 2] {
        left.retain(|w| {
            let want = parts(&w.path);
            let found = match look {
                0 => sized(w.size).find(|i| !taken[*i] && paths[*i].ends_with(&want)),
                1 => sized(w.size).find(|i| !taken[*i] && paths[*i].last() == want.last()),
                _ => match by_size.get(&w.size).map(Vec::as_slice) {
                    Some([only]) if w.size > 0 && !taken[*only] => Some(*only),
                    _ => None,
                },
            };
            if let Some(i) = found {
                taken[i] = true;
            }
            found.is_none()
        });
    }
    (0..there.len()).filter(|i| taken[*i]).collect()
}

/// `files` without those the person left out. All of them when the service's names can't be told
/// apart (it packed them into an archive, or calls them something else).
pub(super) fn keep(wanted: Option<&[Wanted]>, files: Vec<RemoteFile>) -> Vec<RemoteFile> {
    let Some(wanted) = wanted else { return files };
    if files.iter().any(|f| f.path.trim().is_empty()) {
        return files;
    }
    let there: Vec<(&str, u64)> = files.iter().map(|f| (f.path.as_str(), f.size)).collect();
    let picked = pick(wanted, &there);
    if picked.is_empty() {
        return files;
    }
    let mut picked = picked.into_iter().peekable();
    let mut kept = Vec::with_capacity(picked.len());
    for (i, f) in files.into_iter().enumerate() {
        if picked.next_if_eq(&i).is_some() {
            kept.push(f);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(list: &[(&str, u64)]) -> Vec<Wanted> {
        list.iter()
            .map(|(p, size)| Wanted {
                path: (*p).to_owned(),
                size: *size,
            })
            .collect()
    }

    #[test]
    fn ticked_files_are_found_however_the_service_keeps_them() {
        let w = wanted(&[("S01/e2.mkv", 20), ("notes.txt", 5)]);
        // With the torrent's folder before them, without, and without any folder.
        for there in [
            [
                ("/Show/S01/e1.mkv", 20),
                ("/Show/S01/e2.mkv", 20),
                ("/Show/notes.txt", 5),
            ],
            [("S01/e1.mkv", 20), ("S01/e2.mkv", 20), ("notes.txt", 5)],
            [("e1.mkv", 20), ("e2.mkv", 20), ("notes.txt", 5)],
        ] {
            assert_eq!(pick(&w, &there), vec![1, 2], "{there:?}");
        }
        // Two files of one name: the one in the ticked folder.
        let w = wanted(&[("b/cover.jpg", 7)]);
        assert_eq!(pick(&w, &[("a/cover.jpg", 7), ("b/cover.jpg", 7)]), vec![1]);
        // Another name, told by its size; not when two have it.
        let w = wanted(&[("What? A film.mkv", 900)]);
        assert_eq!(
            pick(&w, &[("What_ A film.mkv", 900), ("x.nfo", 1)]),
            vec![0]
        );
        assert!(pick(&w, &[("a.mkv", 900), ("b.mkv", 900)]).is_empty());
        // A size the service doesn't say.
        assert_eq!(pick(&wanted(&[("a.mkv", 900)]), &[("T/a.mkv", 0)]), vec![0]);
    }

    #[test]
    fn files_left_out_are_not_taken_and_unknown_ones_are() {
        let file = |path: &str, size| RemoteFile {
            path: path.to_owned(),
            size,
            link: "https://example.com/x".to_owned(),
        };
        let all = vec![file("T/a", 1), file("T/b", 2), file("T/c", 3)];
        let names = |v: Vec<RemoteFile>| v.into_iter().map(|f| f.path).collect::<Vec<_>>();
        let w = wanted(&[("a", 1), ("c", 3)]);
        assert_eq!(names(keep(Some(&w), all.clone())), ["T/a", "T/c"]);
        assert_eq!(keep(None, all.clone()).len(), 3);
        // One archive of them all; names that say nothing.
        assert_eq!(keep(Some(&w), vec![file("", 0)]).len(), 1);
        let other = wanted(&[("z", 99)]);
        assert_eq!(keep(Some(&other), all).len(), 3);
    }
}
