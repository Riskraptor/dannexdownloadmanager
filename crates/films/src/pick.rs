//! Which film a file's name means: a wrong picture is worse than none, so only a film of the
//! same title (and, when the name says one, of that year) is taken.

use crate::{Film, Kind};

/// What a name says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Wanted {
    pub title: String,
    pub year: Option<u16>,
    /// A name with an episode is a series' one.
    pub kind: Option<Kind>,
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

/// How well `f` fits `w`; None: not it.
fn fit(f: &Film, w: &Wanted, want: &str) -> Option<u32> {
    if w.kind.is_some_and(|k| k != f.kind) {
        return None;
    }
    let same_year = match (w.year, f.year) {
        (Some(a), Some(b)) if a == b => Some(true),
        // A film's year is its first festival's or its cinemas'. A series' files may have the
        // year of any of its seasons.
        (Some(a), Some(b)) if a.abs_diff(b) == 1 => Some(false),
        (Some(a), Some(b)) if f.kind == Kind::Series && a > b => Some(false),
        (Some(_), Some(_)) => return None,
        _ => None,
    };
    let titles = [key(&f.title), key(&f.original)];
    let names = titles.iter().filter(|t| !t.is_empty());
    let title = names
        .filter_map(|t| {
            if t == want {
                Some(100)
            } else if bare(t) == bare(want) {
                Some(95)
            // "Film" for "Film: Its Second Title", and the other way round: only with the year.
            } else if same_year.is_some()
                && want.len() >= 4
                && t.len() >= 4
                && (t.starts_with(&format!("{want} ")) || want.starts_with(&format!("{t} ")))
            {
                Some(60)
            } else {
                None
            }
        })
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
            kind: None,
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
        };
        assert_eq!(best(&all, &w).map(|f| f.id), Some(1));
    }
}
