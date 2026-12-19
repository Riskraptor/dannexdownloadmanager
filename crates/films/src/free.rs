//! Films anyone may share: in the public domain, or published by their makers for it. A table
//! made beforehand from Wikidata and the Internet Archive (`tools/films/build.py`), so the list
//! is there at once, without a key and without asking anyone.

use std::collections::HashMap;
use std::sync::LazyLock;

use url::Url;

use crate::key;

static TABLE: &str = include_str!("free.tsv");

/// What kind of film one is, as the page groups them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Genre {
    Comedy,
    Drama,
    Horror,
    ScienceFiction,
    Western,
    Crime,
    Mystery,
    Thriller,
    Adventure,
    Action,
    Fantasy,
    Romance,
    Animation,
    Documentary,
    Music,
    War,
    History,
    Family,
    Sport,
}

impl Genre {
    pub const ALL: [Genre; 19] = [
        Genre::Comedy,
        Genre::Drama,
        Genre::Horror,
        Genre::ScienceFiction,
        Genre::Western,
        Genre::Crime,
        Genre::Mystery,
        Genre::Thriller,
        Genre::Adventure,
        Genre::Action,
        Genre::Fantasy,
        Genre::Romance,
        Genre::Animation,
        Genre::Documentary,
        Genre::Music,
        Genre::War,
        Genre::History,
        Genre::Family,
        Genre::Sport,
    ];

    fn of(name: &str) -> Option<Genre> {
        Some(match name {
            "comedy" => Genre::Comedy,
            "drama" => Genre::Drama,
            "horror" => Genre::Horror,
            "science fiction" => Genre::ScienceFiction,
            "western" => Genre::Western,
            "crime" => Genre::Crime,
            "mystery" => Genre::Mystery,
            "thriller" => Genre::Thriller,
            "adventure" => Genre::Adventure,
            "action" => Genre::Action,
            "fantasy" => Genre::Fantasy,
            "romance" => Genre::Romance,
            "animation" => Genre::Animation,
            "documentary" => Genre::Documentary,
            "music" => Genre::Music,
            "war" => Genre::War,
            "history" => Genre::History,
            "family" => Genre::Family,
            "sport" => Genre::Sport,
            _ => return None,
        })
    }
}

/// A film anyone may share.
#[derive(Clone, Debug, PartialEq)]
pub struct Free {
    /// Its number at TMDB.
    pub id: u64,
    /// Its name at the Internet Archive, which has the file.
    pub archive: &'static str,
    pub year: u16,
    /// 0: not known.
    pub minutes: u16,
    pub title: &'static str,
    /// Who directed it, as a list reads.
    pub by: &'static str,
    pub genres: Vec<Genre>,
    /// "en", or nothing (a silent film's, often).
    pub language: &'static str,
    /// The licence its makers chose; nothing: it is in the public domain.
    pub licence: &'static str,
    /// How much it is watched at the Archive: each step twice the one below.
    pub liked: u8,
}

impl Free {
    fn read(line: &'static str) -> Option<Free> {
        let mut f = line.split('\t');
        let mut next = || f.next();
        Some(Free {
            id: next()?.parse().ok()?,
            archive: next().filter(|a| plain(a))?,
            year: next()?.parse().ok()?,
            minutes: next()?.parse().ok()?,
            title: next().filter(|t| !t.is_empty())?,
            by: next()?,
            genres: next()?.split(',').filter_map(Genre::of).collect(),
            language: next()?,
            licence: next()?,
            liked: next()?.parse().ok()?,
        })
    }

    fn at(&self, path: &str) -> Url {
        // `archive` is letters, digits, dots, dashes and underscores (`plain`).
        Url::parse(&format!("https://archive.org/{path}")).expect("a valid address")
    }

    /// Its torrent, made and shared by the Archive.
    pub fn torrent(&self) -> Url {
        let a = self.archive;
        self.at(&format!("download/{a}/{a}_archive.torrent"))
    }

    /// Its page there.
    pub fn page(&self) -> Url {
        self.at(&format!("details/{}", self.archive))
    }

    /// A small picture from it.
    pub fn picture(&self) -> Url {
        self.at(&format!("services/img/{}", self.archive))
    }
}

fn plain(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// Every one, the most watched first.
pub fn free() -> &'static [Free] {
    static ALL: LazyLock<Vec<Free>> = LazyLock::new(|| {
        let mut all: Vec<Free> = TABLE
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(Free::read)
            .collect();
        all.sort_by(|a, b| b.liked.cmp(&a.liked).then(a.title.cmp(b.title)));
        all
    });
    &ALL
}

/// The free film TMDB numbers `id`, if it is one.
pub fn free_film(id: u64) -> Option<&'static Free> {
    static BY_ID: LazyLock<HashMap<u64, &'static Free>> =
        LazyLock::new(|| free().iter().map(|f| (f.id, f)).collect());
    BY_ID.get(&id).copied()
}

/// Those `words` name, the best match first: by title, by who made it, by year. Only when
/// nothing has the words, those whose title nearly does (a letter wrong, missing or swapped).
pub fn named(words: &str) -> Vec<&'static Free> {
    static KEYS: LazyLock<Vec<(String, String)>> =
        LazyLock::new(|| free().iter().map(|f| (key(f.title), key(f.by))).collect());
    let want = key(words);
    let want: Vec<&str> = want.split(' ').filter(|w| !w.is_empty()).collect();
    if want.is_empty() {
        return Vec::new();
    }
    let pick = |fits: &dyn Fn(&str, &str) -> bool| {
        let mut out: Vec<(usize, &'static Free)> = free()
            .iter()
            .zip(KEYS.iter())
            .filter_map(|(f, (title, by))| {
                let mut rank = 0;
                for w in &want {
                    if title.split(' ').any(|t| fits(t, w)) {
                        continue;
                    }
                    let year = w.parse() == Ok(f.year);
                    if !year && !by.split(' ').any(|t| fits(t, w)) {
                        return None;
                    }
                    rank += 2;
                }
                let starts = title.split(' ').next().is_some_and(|t| fits(t, want[0]));
                Some((rank + usize::from(!starts), f))
            })
            .collect();
        // The most watched first among those that fit as well (`free` has them so).
        out.sort_by_key(|(rank, _)| *rank);
        out.into_iter().map(|(_, f)| f).collect::<Vec<_>>()
    };
    let exact = pick(&|t, w| t.starts_with(w));
    if exact.is_empty() { pick(&near) } else { exact }
}

/// Whether `t` is `w` with a slip of the fingers: one letter in a word of four, two in one of
/// eight.
fn near(t: &str, w: &str) -> bool {
    let (t, w): (Vec<char>, Vec<char>) = (t.chars().collect(), w.chars().collect());
    let slips = match w.len() {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    };
    if t.len().abs_diff(w.len()) > slips {
        return false;
    }
    // Letters changed, missing, added, or two beside each other swapped.
    let mut rows: Vec<Vec<usize>> = (0..=t.len()).map(|i| (i..=i + w.len()).collect()).collect();
    for i in 1..=t.len() {
        for j in 1..=w.len() {
            let change = usize::from(t[i - 1] != w[j - 1]);
            let mut n = (rows[i - 1][j] + 1)
                .min(rows[i][j - 1] + 1)
                .min(rows[i - 1][j - 1] + change);
            if i > 1 && j > 1 && t[i - 1] == w[j - 2] && t[i - 2] == w[j - 1] {
                n = n.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = n;
        }
    }
    rows[t.len()][w.len()] <= slips
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_of_the_table_reads() {
        let lines = TABLE
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .count();
        assert!(lines > 0);
        assert_eq!(free().len(), lines);
        for f in free() {
            // In the public domain by its age, or published for anyone to share.
            assert!(
                f.year < 1978 || !f.licence.is_empty(),
                "{} ({}) has no licence",
                f.title,
                f.year
            );
            assert!(f.year >= 1870, "{} ({})", f.title, f.year);
            assert_eq!(free_film(f.id), Some(f), "{} twice", f.title);
        }
    }

    #[test]
    fn its_addresses() {
        let f = free_film(45745).expect("Sintel");
        assert_eq!(
            f.torrent().as_str(),
            "https://archive.org/download/Sintel/Sintel_archive.torrent"
        );
        assert_eq!(f.page().as_str(), "https://archive.org/details/Sintel");
        assert_eq!(
            f.picture().as_str(),
            "https://archive.org/services/img/Sintel"
        );
        assert!(f.genres.contains(&Genre::Animation));
    }

    #[test]
    fn a_broken_line_is_left_out() {
        for bad in [
            "",
            "x",
            "1\ta/b\t1920\t5\tT\t\t\t\t\t1",
            "1\ta\t1920\t5\t\t\t\t\t\t1",
            "1\ta\t1920\t5\tT",
        ] {
            assert!(Free::read(bad).is_none(), "{bad}");
        }
        assert!(Free::read("1\ta\t1920\t5\tT\t\t\t\t\t1").is_some());
    }

    #[test]
    fn found_by_title_maker_and_year_with_a_slip_forgiven() {
        let first = |w: &str| named(w).first().map(|f| f.title);
        for (words, title) in [
            ("big buck", "Big Buck Bunny"),
            ("BUNNY big", "Big Buck Bunny"),
            ("sintel 2010", "Sintel"),
            ("colin levy sintel", "Sintel"),
            ("sintle", "Sintel"),
            ("elefants dream", "Elephants Dream"),
        ] {
            assert_eq!(first(words), Some(title), "{words}");
        }
        for none in ["", "  ", "!?", "zzzzqqqq", "sintel 1902 zzz"] {
            assert!(named(none).is_empty(), "{none}");
        }
    }

    #[test]
    fn a_slip_is_small() {
        assert!(near("sintel", "sintle") && near("sintel", "sintl"));
        assert!(!near("cat", "car"), "a short word is another word");
        assert!(!near("sintel", "simple"));
        assert!(near("nosferatu", "nosfertau") && near("nosferatu", "nosfarato"));
    }
}
