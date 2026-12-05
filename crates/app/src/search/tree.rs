//! A torrent's files as a tree for the details pane: folders first at each level, each with the
//! size of all it holds, closed and opened by a click; the files in the torrent's order.

use std::collections::HashSet;

use mdm_search::File;

/// One line of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub depth: usize,
    pub name: String,
    pub size: u64,
    /// A folder: its path in the torrent (what opens and closes it), and how many files it
    /// holds.
    pub folder: Option<(String, usize)>,
    /// A folder shown closed.
    pub closed: bool,
    /// A file: its whole path (its icon).
    pub path: String,
}

#[derive(Default)]
struct Node {
    name: String,
    size: u64,
    count: usize,
    folders: Vec<Node>,
    files: Vec<(String, String, u64)>,
}

impl Node {
    fn add(&mut self, parts: &[&str], path: &str, size: u64) {
        self.size += size;
        self.count += 1;
        match parts {
            [] => {}
            [file] => self.files.push(((*file).to_owned(), path.to_owned(), size)),
            [dir, rest @ ..] => {
                let i = match self.folders.iter().position(|f| f.name == *dir) {
                    Some(i) => i,
                    None => {
                        self.folders.push(Node {
                            name: (*dir).to_owned(),
                            ..Node::default()
                        });
                        self.folders.len() - 1
                    }
                };
                self.folders[i].add(rest, path, size);
            }
        }
    }

    fn lines(&self, prefix: &str, depth: usize, closed: &HashSet<String>, out: &mut Vec<Line>) {
        for f in &self.folders {
            let path = if prefix.is_empty() {
                f.name.clone()
            } else {
                format!("{prefix}/{}", f.name)
            };
            let shut = closed.contains(&path);
            out.push(Line {
                depth,
                name: f.name.clone(),
                size: f.size,
                folder: Some((path.clone(), f.count)),
                closed: shut,
                path: String::new(),
            });
            if !shut {
                f.lines(&path, depth + 1, closed, out);
            }
        }
        for (name, path, size) in &self.files {
            out.push(Line {
                depth,
                name: name.clone(),
                size: *size,
                folder: None,
                closed: false,
                path: path.clone(),
            });
        }
    }
}

/// The lines of `files`' tree, the folders in `closed` shown closed.
pub fn lines(files: &[File], closed: &HashSet<String>) -> Vec<Line> {
    let mut root = Node::default();
    for f in files {
        let parts: Vec<&str> = f.path.split('/').filter(|p| !p.is_empty()).collect();
        root.add(&parts, &f.path, f.size);
    }
    let mut out = Vec::new();
    root.lines("", 0, closed, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(path: &str, size: u64) -> File {
        File {
            path: path.into(),
            size,
        }
    }

    #[test]
    fn folders_first_with_what_they_hold() {
        let files = [
            f("Sintel.mp4", 100),
            f("Extras/making of.mkv", 30),
            f("Extras/Posters/a.jpg", 2),
            f("Extras/Posters/b.jpg", 3),
            f("Subs/en.srt", 1),
        ];
        let l = lines(&files, &HashSet::new());
        let names: Vec<(usize, &str, u64)> = l
            .iter()
            .map(|x| (x.depth, x.name.as_str(), x.size))
            .collect();
        assert_eq!(
            names,
            [
                (0, "Extras", 35),
                (1, "Posters", 5),
                (2, "a.jpg", 2),
                (2, "b.jpg", 3),
                (1, "making of.mkv", 30),
                (0, "Subs", 1),
                (1, "en.srt", 1),
                (0, "Sintel.mp4", 100),
            ]
        );
        assert_eq!(l[0].folder, Some(("Extras".into(), 3)));
        assert_eq!(l[2].path, "Extras/Posters/a.jpg");
        // A closed folder hides what it holds.
        let closed: HashSet<String> = ["Extras".to_owned()].into();
        let l = lines(&files, &closed);
        assert_eq!(l.len(), 4);
        assert!(l[0].closed);
    }
}
