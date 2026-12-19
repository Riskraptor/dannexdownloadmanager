//! Finding files in a torrent by what is typed: words, all of them somewhere in the file's path
//! ("show 1080p"), patterns for its name ("*.srt", "s02e??*"), sizes (">700mb", "<5 mb") and any
//! of them turned round by a minus ("-sample", "-*.nfo").

use crate::FileEntry;

/// What was typed, read once and asked of every file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Finder {
    terms: Vec<(bool, Term)>,
}

#[derive(Clone, Debug, PartialEq)]
enum Term {
    /// Somewhere in the path, in lower case.
    Word(String),
    /// The whole name, or any folder's, in lower case (`*` any run, `?` one character).
    Pattern(Vec<char>),
    Over(u64),
    Under(u64),
}

impl Finder {
    /// Reads `typed`; quotes keep words together ("the end").
    pub fn new(typed: &str) -> Finder {
        let terms = words(typed)
            .into_iter()
            .filter_map(|(quoted, word)| {
                let (not, word) = match word.strip_prefix('-') {
                    Some(rest) if !quoted && !rest.is_empty() => (true, rest.to_owned()),
                    _ => (false, word),
                };
                let term = if quoted {
                    Term::Word(word)
                } else if let Some(size) = word.strip_prefix('>').and_then(size) {
                    Term::Over(size)
                } else if let Some(size) = word.strip_prefix('<').and_then(size) {
                    Term::Under(size)
                } else if word.contains(['*', '?']) {
                    Term::Pattern(word.chars().collect())
                } else {
                    Term::Word(word)
                };
                // ">" alone, its number still to be typed: nothing yet.
                (!matches!(&term, Term::Word(w) if !quoted && matches!(w.as_str(), ">" | "<" | "-")))
                    .then_some((not, term))
            })
            .collect();
        Finder { terms }
    }

    /// Nothing was asked: every file is found.
    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    pub fn finds(&self, file: &FileEntry) -> bool {
        if self.terms.is_empty() {
            return true;
        }
        let path = file.path.to_string_lossy().to_lowercase();
        self.terms.iter().all(|(not, t)| {
            let is = match t {
                Term::Word(w) => path.contains(w.as_str()),
                Term::Pattern(pat) => path
                    .split(['/', '\\'])
                    .any(|part| matches(pat, &part.chars().collect::<Vec<_>>())),
                Term::Over(n) => file.size > *n,
                Term::Under(n) => file.size < *n,
            };
            is != *not
        })
    }
}

/// The files a list of patterns leaves out ("*.exe; *sample*"), by their places; each between
/// semicolons or on a line of its own is asked by itself. None when it would leave nothing: a
/// torrent of only such files is one the person wants.
pub fn left_out(list: &str, files: &[FileEntry]) -> Option<Vec<usize>> {
    let finders: Vec<Finder> = list
        .split([';', '\n'])
        .map(Finder::new)
        .filter(|f| !f.is_empty())
        .collect();
    let out: Vec<usize> = files
        .iter()
        .enumerate()
        .filter(|(_, f)| !f.padding && finders.iter().any(|p| p.finds(f)))
        .map(|(i, _)| i)
        .collect();
    (out.len() < files.iter().filter(|f| !f.padding).count()).then_some(out)
}

/// The words of `typed` in lower case, those between quotes whole (and marked so); a size's unit
/// apart from its number ("> 700 mb") goes with it.
fn words(typed: &str) -> Vec<(bool, String)> {
    let typed = typed.to_lowercase();
    let mut out: Vec<(bool, String)> = Vec::new();
    for (k, piece) in typed.split('"').enumerate() {
        if k % 2 == 1 {
            if !piece.is_empty() {
                out.push((true, piece.to_owned()));
            }
            continue;
        }
        for w in piece.split_whitespace() {
            if let Some((false, last)) = out.last_mut() {
                let bare = last.trim_start_matches('-');
                let number = bare.trim_start_matches(['<', '>']);
                let compares = bare.starts_with(['<', '>']);
                let digits = |s: &str| {
                    !s.is_empty()
                        && s.chars()
                            .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
                };
                if compares && (number.is_empty() || (digits(number) && unit(w).is_some())) {
                    last.push_str(w);
                    continue;
                }
            }
            out.push((false, w.to_owned()));
        }
    }
    out
}

/// What a size's letters stand for, as Windows counts them (1 MB = 1,048,576 bytes).
fn unit(s: &str) -> Option<f64> {
    Some(match s {
        "b" => 1.0,
        "k" | "kb" => 1024.0,
        "" | "m" | "mb" => 1024.0 * 1024.0,
        "g" | "gb" => 1024.0 * 1024.0 * 1024.0,
        "t" | "tb" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    })
}

/// "700mb", "1.5g", "700" (megabytes) in bytes.
fn size(s: &str) -> Option<u64> {
    let at = s
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',')
        .unwrap_or(s.len());
    let n: f64 = s[..at].replace(',', ".").parse().ok()?;
    let bytes = n * unit(&s[at..])?;
    (bytes.is_finite() && bytes >= 0.0).then_some(bytes as u64)
}

/// Whether the whole of `name` is what `pattern` says, in one pass over both with the last `*`
/// remembered (a name of thousands of characters and a pattern full of stars stay quick).
fn matches(pattern: &[char], name: &[char]) -> bool {
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(c) if *c == '?' || *c == name[n] => {
                p += 1;
                n += 1;
            }
            _ => match star {
                Some((sp, sn)) => {
                    star = Some((sp, sn + 1));
                    p = sp + 1;
                    n = sn + 1;
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, mb: u64) -> FileEntry {
        FileEntry {
            path: path.into(),
            size: mb << 20,
            padding: false,
        }
    }

    fn found(typed: &str) -> Vec<usize> {
        let files = [
            file("Season 1/Show.S01E01.1080p.mkv", 900),
            file("Season 1/Show.S01E02.1080p.mkv", 650),
            file("Season 1/Subs/Show.S01E01.en.srt", 0),
            file("Season 2/Show.S02E01.720p.mkv", 400),
            file("Sample/show-sample.mkv", 20),
            file("The End.nfo", 0),
        ];
        let f = Finder::new(typed);
        (0..files.len()).filter(|i| f.finds(&files[*i])).collect()
    }

    #[test]
    fn words_are_all_found_anywhere_in_the_path() {
        assert_eq!(found("").len(), 6);
        assert_eq!(found("  ").len(), 6);
        assert_eq!(found("SHOW s01"), [0, 1, 2]);
        assert_eq!(found("season mkv 1080"), [0, 1]);
        assert_eq!(found("\"the end\""), [5]);
        assert_eq!(found("nothing"), [] as [usize; 0]);
    }

    #[test]
    fn patterns_are_the_whole_name_or_a_folders() {
        assert_eq!(found("*.srt"), [2]);
        assert_eq!(found("show.s0?e01*.mkv"), [0, 3]);
        assert_eq!(found("season?1"), [0, 1, 2], "everything in that folder");
        assert_eq!(found("*.mk"), [] as [usize; 0]);
    }

    #[test]
    fn a_minus_leaves_files_out() {
        assert_eq!(found("*.mkv -sample"), [0, 1, 3]);
        assert_eq!(found("-*.mkv"), [2, 5]);
        assert_eq!(found("-").len(), 6, "a minus alone is nothing yet");
    }

    #[test]
    fn sizes() {
        assert_eq!(found(">700mb"), [0]);
        assert_eq!(found("> 600 mb"), [0, 1]);
        assert_eq!(found(">0.6gb"), [0, 1]);
        assert_eq!(found("<500 mkv"), [3, 4], "megabytes without a unit");
        assert_eq!(found(">").len(), 6);
    }

    #[test]
    fn a_list_of_patterns_leaves_files_out() {
        let files = [
            file("Film/film.mkv", 900),
            file("Film/film-sample.mkv", 20),
            file("Film/read me.url", 0),
        ];
        assert_eq!(left_out("*.url; *sample*;", &files), Some(vec![1, 2]));
        assert_eq!(left_out("", &files), Some(vec![]));
        assert_eq!(left_out(" ; \n", &files), Some(vec![]));
        assert_eq!(left_out("*.mkv\n*.url", &files), None, "not all of it");
    }

    #[test]
    fn many_stars_on_a_long_name_are_quick() {
        let f = Finder::new(&"*a".repeat(40));
        let long = file(&("a".repeat(5000) + "b"), 1);
        let t = std::time::Instant::now();
        assert!(!f.finds(&long));
        assert!(t.elapsed() < std::time::Duration::from_secs(2));
    }
}
