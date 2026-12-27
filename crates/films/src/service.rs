//! The questions put to TMDB: addresses only, each with its key beside it.

use url::Url;

use crate::Kind;

/// TMDB's API, and its pictures.
const API: &str = "https://api.themoviedb.org/3/";
const PICTURES: &str = "https://image.tmdb.org/t/p/";

/// A question: its address, and the key to send as `Authorization: Bearer` (never in the
/// address, so it is in no log).
#[derive(Clone, PartialEq, Eq)]
pub struct Ask {
    pub url: Url,
    pub bearer: String,
    /// What its answer is kept as ([`crate::Kept`]): no key in it.
    pub name: String,
}

/// Its key is never shown.
impl std::fmt::Debug for Ask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ask").field("name", &self.name).finish()
    }
}

/// A picture's width, of those TMDB has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// A face.
    Small,
    /// A poster in a row of them.
    Poster,
    /// A poster on its film's page, an episode's picture.
    Large,
    /// The wide picture over a page.
    Wide,
}

impl Size {
    fn path(self) -> &'static str {
        match self {
            Size::Small => "w92",
            Size::Poster => "w342",
            Size::Large => "w500",
            Size::Wide => "w1280",
        }
    }
}

/// A row of films to look through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shelf {
    /// What people look at this week.
    Trending,
    InCinemas,
    ComingSoon,
    BestFilms,
    BestSeries,
}

impl Shelf {
    fn path(self) -> &'static str {
        match self {
            Shelf::Trending => "trending/all/week",
            Shelf::InCinemas => "movie/now_playing",
            Shelf::ComingSoon => "movie/upcoming",
            Shelf::BestFilms => "movie/top_rated",
            Shelf::BestSeries => "tv/top_rated",
        }
    }

    /// What its answers are when they don't say (only `trending` does).
    pub fn kind(self) -> Kind {
        match self {
            Shelf::BestSeries => Kind::Series,
            _ => Kind::Film,
        }
    }
}

/// How TMDB is asked: the key, and the person's language and country.
#[derive(Clone, PartialEq, Eq)]
pub struct Service {
    api: Url,
    pictures: Url,
    /// Its "API Read Access Token".
    key: String,
    /// "de", "pt-BR".
    pub language: String,
    /// "DE".
    pub country: String,
}

impl Service {
    /// None without a key (then nothing is ever asked).
    pub fn new(key: &str, language: &str, country: &str) -> Option<Self> {
        let key = key.trim();
        if key.is_empty() || key.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return None;
        }
        Some(Self {
            api: Url::parse(API).ok()?,
            pictures: Url::parse(PICTURES).ok()?,
            key: key.to_owned(),
            language: language.to_owned(),
            country: country.to_ascii_uppercase(),
        })
    }

    /// Asks `base` instead (the tests' own server: `<base>/3/`, `<base>/t/p/`).
    pub fn at(mut self, base: &Url) -> Option<Self> {
        self.api = base.join("/3/").ok()?;
        self.pictures = base.join("/t/p/").ok()?;
        Some(self)
    }

    fn ask(&self, path: &str, pairs: &[(&str, &str)]) -> Option<Ask> {
        let mut url = self.api.join(path).ok()?;
        url.query_pairs_mut()
            .append_pair("language", &self.language)
            .extend_pairs(pairs);
        let name = format!("{path}?{}", url.query().unwrap_or_default());
        Some(Ask {
            url,
            bearer: self.key.clone(),
            name,
        })
    }

    /// Films and series named `words`; only films or only series with `kind`, then of `year`.
    pub fn search(&self, words: &str, kind: Option<Kind>, year: Option<u16>) -> Option<Ask> {
        let words = words.trim();
        if words.is_empty() {
            return None;
        }
        let year = year.map(|y| y.to_string());
        let mut pairs = vec![("query", words), ("include_adult", "false")];
        let path = match kind {
            None => "search/multi",
            Some(Kind::Film) => "search/movie",
            Some(Kind::Series) => "search/tv",
        };
        if let Some(y) = &year {
            match kind {
                Some(Kind::Film) => pairs.push(("year", y)),
                Some(Kind::Series) => pairs.push(("first_air_date_year", y)),
                None => {}
            }
        }
        self.ask(path, &pairs)
    }

    pub fn shelf(&self, shelf: Shelf) -> Option<Ask> {
        self.ask(shelf.path(), &[("region", &self.country)])
    }

    /// All of a film's page in one answer (its story in English too, for a language that has
    /// none; the titles it has elsewhere).
    pub fn details(&self, kind: Kind, id: u64) -> Option<Ask> {
        self.ask(
            &format!("{}/{id}", kind.path()),
            &[(
                "append_to_response",
                "credits,videos,translations,alternative_titles",
            )],
        )
    }

    /// A season's episodes.
    pub fn season(&self, series: u64, number: u16) -> Option<Ask> {
        self.ask(&format!("tv/{series}/season/{number}"), &[])
    }

    /// A picture's address, from the path an answer gave. Only a path as TMDB writes them:
    /// another one is refused, not followed.
    pub fn picture(&self, path: &str, size: Size) -> Option<Url> {
        let name = path.strip_prefix('/')?;
        let (stem, kind) = name.rsplit_once('.')?;
        let plain = !stem.is_empty()
            && name.len() <= 80
            && stem
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
        if !plain || !matches!(kind, "jpg" | "jpeg" | "png" | "webp") {
            return None;
        }
        self.pictures.join(&format!("{}/{name}", size.path())).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service() -> Service {
        Service::new(" t0ken ", "de", "de").unwrap()
    }

    fn pairs(a: &Ask) -> Vec<(String, String)> {
        a.url.query_pairs().into_owned().collect()
    }

    #[test]
    fn the_key_is_in_no_address_and_no_print() {
        let a = service()
            .search("Big Buck Bunny", Some(Kind::Film), Some(2008))
            .unwrap();
        assert_eq!(a.bearer, "t0ken");
        assert!(!a.url.as_str().contains("t0ken"));
        assert!(!a.name.contains("t0ken"));
        assert!(!format!("{a:?}").contains("t0ken"));
        assert_eq!(a.url.host_str(), Some("api.themoviedb.org"));
        assert_eq!(a.url.path(), "/3/search/movie");
        let p = pairs(&a);
        for want in [
            ("query", "Big Buck Bunny"),
            ("year", "2008"),
            ("language", "de"),
            ("include_adult", "false"),
        ] {
            assert!(p.contains(&(want.0.into(), want.1.into())), "{p:?}");
        }
    }

    #[test]
    fn no_key_no_questions() {
        assert!(Service::new("", "en", "US").is_none());
        assert!(Service::new("a b", "en", "US").is_none());
        assert!(Service::new("a\r\nX: y", "en", "US").is_none());
        assert!(service().search("  ", None, None).is_none());
    }

    #[test]
    fn a_films_page_is_one_question() {
        let a = service().details(Kind::Series, 7).unwrap();
        assert_eq!(a.url.path(), "/3/tv/7");
        assert!(
            pairs(&a)
                .iter()
                .any(|(k, v)| k == "append_to_response" && v.contains("credits"))
        );
        assert_eq!(
            service().season(7, 2).unwrap().url.path(),
            "/3/tv/7/season/2"
        );
        assert_eq!(
            service().shelf(Shelf::Trending).unwrap().url.path(),
            "/3/trending/all/week"
        );
    }

    #[test]
    fn only_a_pictures_own_path_is_followed() {
        let s = service();
        assert_eq!(
            s.picture("/aB3-x_9.jpg", Size::Poster).unwrap().as_str(),
            "https://image.tmdb.org/t/p/w342/aB3-x_9.jpg"
        );
        for bad in [
            "aB3.jpg",
            "/../x.jpg",
            "//evil.example/x.jpg",
            "/a/b.jpg",
            "/x.svg",
            "/x",
            "/.jpg",
            "/a?b.jpg",
            "",
        ] {
            assert_eq!(s.picture(bad, Size::Poster), None, "{bad}");
        }
    }

    #[test]
    fn another_server_for_the_tests() {
        let s = service()
            .at(&Url::parse("http://127.0.0.1:8080/").unwrap())
            .unwrap();
        assert!(
            s.search("x", None, None)
                .unwrap()
                .url
                .as_str()
                .starts_with("http://127.0.0.1:8080/3/search/multi?")
        );
        assert_eq!(
            s.picture("/x.jpg", Size::Wide).unwrap().as_str(),
            "http://127.0.0.1:8080/t/p/w1280/x.jpg"
        );
    }
}
