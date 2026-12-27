//! Which film a file's name means: a wrong picture is worse than none, so only a film of the
//! same title (and, when the name says one, of that year) is taken. Titles are the same however
//! they are written: accents, "&" and "and", "Part II" and "2", "Spider-Man" and "Spiderman";
//! and a film is known by each of its titles ([`known_as`]), not only the one it is shown under.

use crate::{Film, Kind};

/// What a name says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Wanted {
    pub title: String,
    pub year: Option<u16>,
    /// A name with an episode is a series' one.
    pub kind: Option<Kind>,
    /// The country a series' name ends with ("The Office US"), as TMDB writes it: "US", "GB".
    pub country: Option<&'static str>,
}

/// A title's letters and digits: "Amélie: Le fabuleux..." and "Amelie le fabuleux" are the same.
pub fn key(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut gap = false;
    let mut put = |out: &mut String, s: &str| {
        if gap && !out.is_empty() {
            out.push(' ');
        }
        gap = false;
        out.push_str(s);
    };
    let mut spaced = Vec::new();
    let mut word = String::new();
    for c in title.chars().flat_map(char::to_lowercase) {
        match plain(c) {
            Some(s) => word.push_str(s),
            None if c.is_alphanumeric() => word.push(c),
            None if c == '&' => {
                spaced.push(std::mem::take(&mut word));
                spaced.push("and".to_owned());
            }
            // An apostrophe is inside its word: "Schindler's" and "Schindlers".
            None if matches!(c, '\'' | '\u{2019}' | '`') => {}
            None => spaced.push(std::mem::take(&mut word)),
        }
    }
    spaced.push(word);
    for w in spaced.iter().filter(|w| !w.is_empty()) {
        put(&mut out, w);
        out.push(' ');
    }
    out.trim_end().to_owned()
}

/// A Latin letter without its mark, as release names write it.
fn plain(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'ç' | 'ć' | 'č' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => "e",
        'ğ' => "g",
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'ı' => "i",
        'ł' => "l",
        'ñ' | 'ń' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => "o",
        'ř' => "r",
        'ś' | 'ş' | 'š' | 'ș' => "s",
        'ť' | 'ț' | 'ţ' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => "u",
        'ý' | 'ÿ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        'æ' => "ae",
        'œ' => "oe",
        'ß' => "ss",
        'þ' => "th",
        // What lowercasing "İ" leaves after its i.
        '\u{307}' => "",
        _ => return None,
    })
}

/// Without the article a name may leave out.
fn bare(key: &str) -> &str {
    key.strip_prefix("the ")
        .or_else(|| key.strip_prefix("a "))
        .unwrap_or(key)
}

/// What is left of a title's [`key`] once the ways of writing it are: no spaces, no articles or
/// "and", numbers as digits ("part ii", "part two" and "2" are the same).
fn loose(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    let mut after_part = false;
    // "A" is an article before a title alone: "M*A*S*H".
    for w in key.strip_prefix("a ").unwrap_or(key).split(' ') {
        let counts = matches!(w, "part" | "episode" | "chapter" | "vol" | "volume");
        out.push_str(match w {
            "the" | "an" | "and" | "part" => "",
            "volume" => "vol",
            "one" => "1",
            "two" | "ii" => "2",
            "three" | "iii" => "3",
            "four" | "iv" => "4",
            "five" => "5",
            "six" | "vi" => "6",
            "seven" | "vii" => "7",
            "eight" | "viii" => "8",
            "nine" | "ix" => "9",
            "ten" => "10",
            // A letter alone is a number only where one is counted: "Malcolm X", "Part X".
            "i" if after_part => "1",
            "v" if after_part => "5",
            "x" if after_part => "10",
            w => w,
        });
        after_part = counts;
    }
    out
}

/// Whether the years allow it. None: they don't; else whether they are the same one, when both
/// are known.
fn years(f: &Film, w: &Wanted) -> Option<Option<bool>> {
    match (w.year, f.year) {
        (Some(a), Some(b)) if a == b => Some(Some(true)),
        // A film's year is its first festival's or its cinemas'. A series' files may have the
        // year of any of its seasons.
        (Some(a), Some(b)) if a.abs_diff(b) == 1 => Some(Some(false)),
        (Some(a), Some(b)) if f.kind == Kind::Series && a > b => Some(Some(false)),
        (Some(_), Some(_)) => None,
        _ => Some(None),
    }
}

/// Whether it is what is wanted, its title aside: its kind, and the country a name says.
fn sort(f: &Film, w: &Wanted) -> bool {
    w.kind.is_none_or(|k| k == f.kind)
        && w.country
            .is_none_or(|c| f.countries.is_empty() || f.countries.iter().any(|x| x == c))
}

/// How well title `t` (a [`key`]) is `want`, 100 at most; None: another title. `year`: the years
/// say it is that film too, so a second title may be left out ("Film" for "Film: Its Second
/// Title", and the other way round).
fn title_fit(t: &str, want: &str, year: bool) -> Option<u32> {
    if t.is_empty() {
        return None;
    }
    if t == want {
        return Some(100);
    }
    if bare(t) == bare(want) {
        return Some(95);
    }
    let (a, b) = (loose(t), loose(want));
    if a == b && (year && !a.is_empty() || a.chars().count() >= 4) {
        return Some(90);
    }
    let second = want.len() >= 4 && t.len() >= 4 && (begins(t, want) || begins(want, t));
    (year && second).then_some(60)
}

/// `long` is `short` and more words.
fn begins(long: &str, short: &str) -> bool {
    long.strip_prefix(short).is_some_and(|r| r.starts_with(' '))
}

/// How well `f` fits `w`; None: not it.
fn fit(f: &Film, w: &Wanted, want: &str) -> Option<u32> {
    if !sort(f, w) {
        return None;
    }
    let same_year = years(f, w)?;
    let title = [&f.title, &f.original]
        .into_iter()
        .filter_map(|t| title_fit(&key(t), want, same_year.is_some()))
        .max()?;
    Some(
        title
            + match same_year {
                Some(true) => 30,
                Some(false) => 10,
                None => 0,
            },
    )
}

/// The film of `found` that `w` means; the best known of several that fit as well. None: none
/// of them is surely it.
pub fn best<'a>(found: &'a [Film], w: &Wanted) -> Option<&'a Film> {
    let want = key(&w.title);
    if want.is_empty() {
        return None;
    }
    found
        .iter()
        .filter_map(|f| Some((fit(f, w, &want)?, f)))
        .max_by(|(a, x), (b, y)| {
            a.cmp(b)
                .then(x.marks.cmp(&y.marks))
                .then(x.popularity.total_cmp(&y.popularity))
        })
        .map(|(_, f)| f)
}

/// Of the films TMDB gave for `w`'s title *and year*, the only one of that very title whose own
/// year is a little off: it knows of a release in the year asked (a festival years before the
/// cinemas, a restored copy), and says the first one's.
pub fn released<'a>(found: &'a [Film], w: &Wanted) -> Option<&'a Film> {
    let (want, asked) = (key(&w.title), w.year?);
    let mut of = found.iter().filter(|f| {
        sort(f, w)
            && f.year.is_some_and(|y| y.abs_diff(asked) <= 3)
            && [&f.title, &f.original]
                .into_iter()
                .any(|t| title_fit(&key(t), &want, false).is_some())
    });
    of.next().filter(|_| of.next().is_none())
}

/// Whether `f` may be `w` under another title, so that its other ones are worth a look: TMDB
/// finds a film by any of them, but answers with one. Only where a year says so too.
pub fn may_be(f: &Film, w: &Wanted) -> bool {
    sort(f, w) && matches!(years(f, w), Some(Some(_)))
}

/// Whether `w`'s title is one of `titles`, those a film has elsewhere.
pub fn known_as(titles: &[String], w: &Wanted) -> bool {
    let want = key(&w.title);
    !want.is_empty()
        && titles
            .iter()
            .any(|t| title_fit(&key(t), &want, true).is_some_and(|n| n >= 90))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn film(id: u64, title: &str, year: u16, marks: u32) -> Film {
        Film {
            id,
            title: title.into(),
            original: title.into(),
            year: Some(year),
            marks,
            ..Default::default()
        }
    }

    fn want(title: &str, year: Option<u16>) -> Wanted {
        Wanted {
            title: title.into(),
            year,
            ..Default::default()
        }
    }

    #[test]
    fn titles_as_names_write_them() {
        assert_eq!(key("Amélie & Co.: L'Été"), "amelie and co lete");
        assert_eq!(key("  The   Film's--End "), "the films end");
        assert_eq!(key("Nosferatu, eine Symphonie"), "nosferatu eine symphonie");
        assert_eq!(key("七人の侍"), "七人の侍");
        assert_eq!(key("İstanbul"), "istanbul");
        assert_eq!(key("..."), "");
    }

    #[test]
    fn the_year_tells_two_films_of_one_title_apart() {
        let all = [
            film(1, "Nosferatu", 1922, 1800),
            film(2, "Nosferatu", 2024, 3000),
        ];
        assert_eq!(
            best(&all, &want("nosferatu", Some(1922))).map(|f| f.id),
            Some(1)
        );
        assert_eq!(
            best(&all, &want("Nosferatu", Some(2024))).map(|f| f.id),
            Some(2)
        );
        assert_eq!(
            best(&all, &want("Nosferatu", None)).map(|f| f.id),
            Some(2),
            "the best known"
        );
        assert_eq!(best(&all, &want("Nosferatu", Some(1979))), None);
        assert_eq!(
            best(&all, &want("Nosferatu", Some(1923))).map(|f| f.id),
            Some(1),
            "a year off"
        );
    }

    #[test]
    fn another_film_is_never_taken() {
        let all = [film(1, "Metropolis Refound", 2010, 5)];
        assert_eq!(best(&all, &want("Metropolis", None)), None);
        assert_eq!(best(&all, &want("Metropolis", Some(1927))), None);
        assert_eq!(best(&all, &want("", Some(2010))), None);
        assert_eq!(best(&[], &want("x", None)), None);
        // With its year, a second title may be left out.
        assert_eq!(
            best(&all, &want("Metropolis", Some(2010))).map(|f| f.id),
            Some(1)
        );
        // Another article, another word.
        let g = [film(2, "The General", 1926, 900)];
        assert_eq!(
            best(&g, &want("General", Some(1926))).map(|f| f.id),
            Some(2)
        );
        assert_eq!(best(&g, &want("Generals", Some(1926))), None);
    }

    #[test]
    fn a_series_by_any_of_its_years_and_its_original_name() {
        let mut s = film(1, "Das Boot (Serie)", 2018, 10);
        s.kind = Kind::Series;
        s.original = "Das Boot".into();
        let all = [film(2, "Das Boot", 1981, 4000), s];
        let w = Wanted {
            title: "Das Boot".into(),
            year: Some(2022),
            kind: Some(Kind::Series),
            country: None,
        };
        assert_eq!(best(&all, &w).map(|f| f.id), Some(1));
    }

    #[test]
    fn one_title_written_in_many_ways() {
        let same = |title: &str, name: &str, year| {
            best(&[film(1, title, 2004, 9)], &want(name, year)).is_some()
        };
        for (title, name) in [
            ("Spider-Man", "Spiderman"),
            ("Open Film: Part II", "Open Film 2"),
            ("Open Film Part Two", "open film part 2"),
            ("Open Film Vol. 2", "Open Film Volume 2"),
            ("Rock & Roll", "Rock and Roll"),
            ("Open Film III", "Open Film 3"),
            ("WALL\u{b7}E", "WALL-E"),
            ("M*A*S*H", "MASH"),
            ("Open Film: Part I", "Open Film Part 1"),
        ] {
            assert!(same(title, name, Some(2004)), "{title} / {name}");
            assert!(same(title, name, None), "{title} / {name}, no year");
        }
        // Another one of a row of films is another film.
        for (title, name) in [
            ("Open Film 2", "Open Film 3"),
            ("Open Film", "Open Film 2"),
            ("Open Films", "Open Film"),
        ] {
            assert!(!same(title, name, None), "{title} / {name}");
        }
        // Next to nothing left of a title says nothing without its year.
        assert!(!same("The 2", "Two", None));
    }

    #[test]
    fn a_film_found_by_its_other_titles() {
        let f = film(1, "Seven Samurai", 1954, 3000);
        let w = want("Shichinin no Samurai", Some(1954));
        assert_eq!(best(std::slice::from_ref(&f), &w), None);
        assert!(may_be(&f, &w));
        let titles = [
            "Los siete samur\u{e1}is".into(),
            "Shichinin no samurai".into(),
        ];
        assert!(known_as(&titles, &w));
        assert!(!known_as(&titles, &want("Samurai", Some(1954))));
        // Without a year, or with another, its titles aren't asked for.
        assert!(!may_be(&f, &want("Shichinin no Samurai", None)));
        assert!(!may_be(&f, &want("Shichinin no Samurai", Some(1990))));
    }

    #[test]
    fn a_release_years_after_the_first() {
        let w = want("Night Garden", Some(2010));
        let a = film(1, "Night Garden", 2008, 9);
        assert_eq!(best(std::slice::from_ref(&a), &w), None);
        assert_eq!(
            released(std::slice::from_ref(&a), &w).map(|f| f.id),
            Some(1)
        );
        // Two of them: which one isn't known. Another title, too far off: not it.
        assert_eq!(released(&[a, film(2, "Night Garden", 2012, 9)], &w), None);
        assert_eq!(released(&[film(3, "Night Garden", 1990, 9)], &w), None);
        assert_eq!(released(&[film(4, "Night Garden Two", 2008, 9)], &w), None);
    }

    #[test]
    fn a_country_in_a_series_name_tells_two_apart() {
        let show = |id, country: &str, marks| Film {
            kind: Kind::Series,
            countries: vec![country.into()],
            ..film(id, "The Office", 2003, marks)
        };
        let all = [show(1, "US", 9000), show(2, "GB", 900)];
        let w = |country| Wanted {
            country,
            kind: Some(Kind::Series),
            ..want("The Office", None)
        };
        assert_eq!(best(&all, &w(Some("GB"))).map(|f| f.id), Some(2));
        assert_eq!(best(&all, &w(Some("US"))).map(|f| f.id), Some(1));
        assert_eq!(best(&all, &w(None)).map(|f| f.id), Some(1));
    }
}
