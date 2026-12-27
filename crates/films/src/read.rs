//! TMDB's answers read. Whatever a field lacks is left out: a film with only a name is still one.

use serde_json::Value;

use crate::{Details, Episode, Film, Kind, Person, Season};

/// The most names of its cast kept.
const CAST: usize = 12;

fn text(v: &Value, field: &str) -> String {
    v[field].as_str().unwrap_or_default().trim().to_owned()
}

fn some(v: &Value, field: &str) -> Option<String> {
    Some(text(v, field)).filter(|s| !s.is_empty())
}

fn number<T: TryFrom<u64>>(v: &Value, field: &str) -> Option<T> {
    v[field].as_u64().and_then(|n| T::try_from(n).ok())
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

/// "2010-09-30" → 2010.
fn year(date: &str) -> Option<u16> {
    date.get(..4)?.parse().ok().filter(|y| *y > 1800)
}

/// One of a list's films (`kind`: what they are when they don't say). None: a person, an adult
/// film, or nothing with a name.
fn film(v: &Value, kind: Kind) -> Option<Film> {
    let kind = match v["media_type"].as_str() {
        Some("movie") => Kind::Film,
        Some("tv") => Kind::Series,
        Some(_) => return None,
        None => kind,
    };
    if v["adult"].as_bool() == Some(true) {
        return None;
    }
    let (title, original, date) = match kind {
        Kind::Film => ("title", "original_title", "release_date"),
        Kind::Series => ("name", "original_name", "first_air_date"),
    };
    let original = text(v, original);
    let title = some(v, title).or_else(|| Some(original.clone()).filter(|t| !t.is_empty()))?;
    Some(Film {
        id: number(v, "id")?,
        kind,
        title,
        original,
        year: year(&text(v, date)),
        countries: list(&v["origin_country"])
            .filter_map(|c| c.as_str().map(str::to_owned))
            .collect(),
        story: text(v, "overview"),
        poster: some(v, "poster_path"),
        wide: some(v, "backdrop_path"),
        mark: v["vote_average"].as_f64().unwrap_or(0.0).clamp(0.0, 10.0) as f32,
        marks: number(v, "vote_count").unwrap_or(0),
        popularity: v["popularity"].as_f64().unwrap_or(0.0) as f32,
    })
}

fn parse(json: &[u8]) -> Result<Value, String> {
    let v: Value = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    // An error is an answer of its own: {"success":false,"status_message":"..."}.
    if v["success"].as_bool() == Some(false) {
        return Err(some(&v, "status_message").unwrap_or_else(|| "refused".to_owned()));
    }
    Ok(v)
}

/// A search's films, or a shelf's, in TMDB's order.
pub fn found(json: &[u8], kind: Kind) -> Result<Vec<Film>, String> {
    let v = parse(json)?;
    Ok(list(&v["results"]).filter_map(|r| film(r, kind)).collect())
}

/// The trailer people mean: official before not, a trailer before a teaser, the first of them.
fn trailer(videos: &Value) -> Option<String> {
    list(&videos["results"])
        .filter(|v| v["site"].as_str() == Some("YouTube"))
        .filter_map(|v| {
            let rank = match v["type"].as_str()? {
                "Trailer" => 0,
                "Teaser" => 2,
                _ => return None,
            };
            let key = some(v, "key")?;
            let plain = key.len() <= 20
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
            let official = v["official"].as_bool() != Some(false);
            plain.then_some((rank + u8::from(!official), key))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, key)| key)
}

/// Its story in English, for a language that has none.
fn english_story(translations: &Value) -> Option<String> {
    list(&translations["translations"])
        .filter(|t| t["iso_639_1"].as_str() == Some("en"))
        .find_map(|t| some(&t["data"], "overview"))
}

/// Its titles elsewhere, each once: those listed as such (a film's under `titles`, a series'
/// under `results`) and its translations'.
fn other_titles(v: &Value) -> Vec<String> {
    let listed = &v["alternative_titles"];
    let mut out: Vec<String> = list(&listed["titles"])
        .chain(list(&listed["results"]))
        .filter_map(|t| some(t, "title"))
        .chain(
            list(&v["translations"]["translations"])
                .filter_map(|t| some(&t["data"], "title").or_else(|| some(&t["data"], "name"))),
        )
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// A film's page ([`crate::Service::details`]).
pub fn details(json: &[u8], kind: Kind) -> Result<Details, String> {
    let v = parse(json)?;
    let mut film = film(&v, kind).ok_or("a film without a name")?;
    if film.story.is_empty() {
        film.story = english_story(&v["translations"]).unwrap_or_default();
    }
    let by = match kind {
        Kind::Film => list(&v["credits"]["crew"])
            .filter(|p| p["job"].as_str() == Some("Director"))
            .filter_map(|p| some(p, "name"))
            .collect(),
        Kind::Series => list(&v["created_by"])
            .filter_map(|p| some(p, "name"))
            .collect(),
    };
    let minutes = match kind {
        Kind::Film => number(&v, "runtime"),
        Kind::Series => list(&v["episode_run_time"])
            .next()
            .and_then(Value::as_u64)
            .and_then(|n| u16::try_from(n).ok()),
    };
    Ok(Details {
        film,
        tagline: text(&v, "tagline"),
        minutes: minutes.filter(|m| *m > 0),
        genres: list(&v["genres"]).filter_map(|g| some(g, "name")).collect(),
        by,
        cast: list(&v["credits"]["cast"])
            .filter_map(|p| {
                Some(Person {
                    name: some(p, "name")?,
                    role: text(p, "character"),
                    picture: some(p, "profile_path"),
                })
            })
            .take(CAST)
            .collect(),
        trailer: trailer(&v["videos"]),
        imdb: some(&v, "imdb_id"),
        also: other_titles(&v),
        seasons: list(&v["seasons"])
            .filter_map(|s| {
                Some(Season {
                    number: number(s, "season_number")?,
                    name: text(s, "name"),
                    episodes: number(s, "episode_count").unwrap_or(0),
                    poster: some(s, "poster_path"),
                })
            })
            .collect(),
    })
}

/// A season's episodes ([`crate::Service::season`]).
pub fn season(json: &[u8]) -> Result<Vec<Episode>, String> {
    let v = parse(json)?;
    Ok(list(&v["episodes"])
        .filter_map(|e| {
            Some(Episode {
                number: number(e, "episode_number")?,
                name: text(e, "name"),
                story: text(e, "overview"),
                date: text(e, "air_date"),
                minutes: number(e, "runtime").filter(|m| *m > 0),
                picture: some(e, "still_path"),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn bytes(v: &Value) -> Vec<u8> {
        serde_json::to_vec(v).unwrap()
    }

    #[test]
    fn films_and_series_without_people_or_adult_films() {
        let v = json!({"page": 1, "results": [
            {"media_type": "movie", "id": 45745, "title": "Sintel", "original_title": "Sintel",
             "release_date": "2010-09-30", "overview": "A girl looks for her dragon.",
             "poster_path": "/p.jpg", "backdrop_path": null, "vote_average": 7.2,
             "vote_count": 400, "popularity": 9.5, "adult": false},
            {"media_type": "person", "id": 1, "name": "Someone"},
            {"media_type": "movie", "id": 2, "title": "X", "adult": true},
            {"media_type": "tv", "id": 3, "name": "", "original_name": "Serie",
             "first_air_date": ""},
            {"media_type": "movie", "id": 4},
            "nonsense"
        ]});
        let f = found(&bytes(&v), Kind::Film).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].id, f[0].year), (45745, Some(2010)));
        assert_eq!(f[0].poster.as_deref(), Some("/p.jpg"));
        assert_eq!(f[0].wide, None);
        assert_eq!((f[1].kind, f[1].title.as_str()), (Kind::Series, "Serie"));
        assert_eq!(f[1].year, None);
    }

    #[test]
    fn an_error_says_why_and_rubbish_never_panics() {
        let v = json!({"success": false, "status_code": 7, "status_message": "Invalid API key"});
        assert_eq!(found(&bytes(&v), Kind::Film), Err("Invalid API key".into()));
        for bad in [
            "",
            "[]",
            "null",
            "{\"results\":{}}",
            "<html>",
            "{\"results\":[null,3,[]]}",
        ] {
            let _ = found(bad.as_bytes(), Kind::Film);
            let _ = details(bad.as_bytes(), Kind::Series);
            let _ = season(bad.as_bytes());
        }
    }

    #[test]
    fn a_films_page() {
        let v = json!({
            "id": 45745, "title": "Sintel", "overview": "", "release_date": "2010-09-30",
            "runtime": 15, "imdb_id": "tt1727587", "tagline": " ",
            "genres": [{"id": 16, "name": "Animation"}, {"id": 14, "name": "Fantasy"}],
            "credits": {
                "cast": [{"name": "Halina Reijn", "character": "Sintel", "profile_path": "/h.jpg"}],
                "crew": [{"job": "Producer", "name": "T"}, {"job": "Director", "name": "Colin Levy"}]
            },
            "videos": {"results": [
                {"site": "YouTube", "type": "Teaser", "key": "teaser00000"},
                {"site": "YouTube", "type": "Trailer", "key": "fan00000000", "official": false},
                {"site": "Vimeo", "type": "Trailer", "key": "1"},
                {"site": "YouTube", "type": "Trailer", "key": "a\"b"},
                {"site": "YouTube", "type": "Trailer", "key": "official000", "official": true}
            ]},
            "translations": {"translations": [
                {"iso_639_1": "fr", "data": {"overview": "Une fille", "title": "La Fille"}},
                {"iso_639_1": "en", "data": {"overview": "A girl looks for her dragon."}}
            ]},
            "alternative_titles": {"titles": [
                {"iso_3166_1": "NL", "title": "Durian"}, {"title": "La Fille"}, {"title": ""}]}
        });
        let d = details(&bytes(&v), Kind::Film).unwrap();
        assert_eq!(d.also, ["Durian", "La Fille"]);
        assert_eq!(d.film.story, "A girl looks for her dragon.");
        assert_eq!((d.minutes, d.tagline.as_str()), (Some(15), ""));
        assert_eq!(d.genres, ["Animation", "Fantasy"]);
        assert_eq!(d.by, ["Colin Levy"]);
        assert_eq!(d.cast[0].role, "Sintel");
        assert_eq!(d.trailer.as_deref(), Some("official000"));
    }

    #[test]
    fn a_series_its_seasons_and_episodes() {
        let v = json!({"id": 9, "name": "Show", "first_air_date": "2019-01-02",
            "origin_country": ["GB"], "alternative_titles": {"results": [{"title": "The Show"}]},
            "created_by": [{"name": "A"}], "episode_run_time": [],
            "seasons": [{"season_number": 0, "name": "Specials", "episode_count": 2},
                        {"season_number": 1, "name": "Season 1", "episode_count": 10}]});
        let d = details(&bytes(&v), Kind::Series).unwrap();
        assert_eq!((d.film.year, d.minutes), (Some(2019), None));
        assert_eq!(
            (&d.film.countries[..], &d.also[..]),
            (&["GB".into()][..], &["The Show".into()][..])
        );
        assert_eq!(d.seasons[1].episodes, 10);
        let s = json!({"episodes": [
            {"episode_number": 1, "name": "One", "air_date": "2019-01-02", "runtime": 50,
             "still_path": "/e.jpg", "overview": "x"},
            {"name": "no number"}]});
        let e = season(&bytes(&s)).unwrap();
        assert_eq!(e.len(), 1);
        assert_eq!((e[0].number, e[0].minutes), (1, Some(50)));
    }
}
