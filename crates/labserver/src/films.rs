//! A made-up film service, asked and answering as The Movie Database does (`/3/...` with a
//! bearer token, pictures at `/t/p/...`), for the app's film cards and its Movies page: open and
//! public-domain films and a made-up series, their stories in our own words, their posters drawn
//! here. Never the real service.
//!
//! A search for a name with the word "slow" takes three seconds, with "refused" is refused.

use std::time::Duration;

use axum::Json;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

struct Film {
    id: u64,
    title: &'static str,
    date: &'static str,
    minutes: u16,
    genres: &'static [&'static str],
    by: &'static str,
    mark: f32,
    marks: u32,
    story: &'static str,
    /// Its seasons' episode counts (a film: none).
    seasons: &'static [u16],
}

const FILMS: &[Film] = &[
    Film {
        id: 101,
        title: "Sintel",
        date: "2010-09-30",
        minutes: 15,
        genres: &["Animation", "Fantasy"],
        by: "Colin Levy",
        mark: 7.3,
        marks: 462,
        story: "A young woman travels alone through snow and desert, looking for the small dragon \
                she once nursed back to health. The search takes more from her than she knows.",
        seasons: &[],
    },
    Film {
        id: 102,
        title: "Big Buck Bunny",
        date: "2008-04-10",
        minutes: 10,
        genres: &["Animation", "Comedy"],
        by: "Sacha Goedegebure",
        mark: 6.6,
        marks: 389,
        story: "A large, gentle rabbit enjoys a spring morning until three small bullies spoil it. \
                He decides to teach them a lesson, with a good deal of planning.",
        seasons: &[],
    },
    Film {
        id: 103,
        title: "Tears of Steel",
        date: "2012-09-26",
        minutes: 12,
        genres: &["Science Fiction", "Action"],
        by: "Ian Hubert",
        mark: 5.6,
        marks: 214,
        story: "In a ruined Amsterdam, a group of fighters and scientists stages an old love story \
                again to stop the machines that came out of it.",
        seasons: &[],
    },
    Film {
        id: 104,
        title: "Elephants Dream",
        date: "2006-03-24",
        minutes: 11,
        genres: &["Animation", "Science Fiction"],
        by: "Bassam Kurdali",
        mark: 5.8,
        marks: 121,
        story: "Two men walk through a machine without end. The older one explains how it works; \
                the younger one doubts that it is there at all.",
        seasons: &[],
    },
    Film {
        id: 105,
        title: "Night of the Living Dead",
        date: "1968-10-04",
        minutes: 96,
        genres: &["Horror", "Thriller"],
        by: "George A. Romero",
        mark: 7.6,
        marks: 2_341,
        story: "Seven strangers lock themselves in a farmhouse while the dead walk outside. What is \
                in the house turns out to be no safer.",
        seasons: &[],
    },
    Film {
        id: 106,
        title: "Nosferatu",
        date: "1922-02-16",
        minutes: 95,
        genres: &["Horror", "Fantasy"],
        by: "F. W. Murnau",
        mark: 7.7,
        marks: 2_188,
        story: "A clerk visits a count in the mountains to sell him a house, and learns too late \
                who is moving into his town.",
        seasons: &[],
    },
    Film {
        id: 107,
        title: "The General",
        date: "1926-12-31",
        minutes: 79,
        genres: &["Action", "Comedy"],
        by: "Buster Keaton",
        mark: 7.9,
        marks: 1_402,
        story: "An engine driver turned away by the army chases the men who stole his locomotive, \
                nearly alone and mostly by accident.",
        seasons: &[],
    },
    Film {
        id: 108,
        title: "A Trip to the Moon",
        date: "1902-04-17",
        minutes: 14,
        genres: &["Adventure", "Science Fiction"],
        by: "Georges Méliès",
        mark: 7.9,
        marks: 1_890,
        story: "Astronomers are shot to the Moon from a large cannon and do not like everyone they \
                meet there.",
        seasons: &[],
    },
    Film {
        id: 201,
        title: "Open Show",
        date: "2019-01-06",
        minutes: 44,
        genres: &["Drama", "Mystery"],
        by: "Ada Example",
        mark: 8.1,
        marks: 903,
        story: "A small town's radio station starts to receive tomorrow's programme, one evening \
                ahead.",
        seasons: &[3, 2],
    },
];

impl Film {
    fn series(&self) -> bool {
        !self.seasons.is_empty()
    }

    /// As a list has it; `said` when the list says what each is.
    fn brief(&self, said: bool) -> Value {
        let mut v = json!({
            "id": self.id,
            "adult": false,
            "overview": self.story,
            "poster_path": format!("/poster{}.png", self.id),
            "backdrop_path": format!("/wide{}.png", self.id),
            "vote_average": self.mark,
            "vote_count": self.marks,
            "popularity": f64::from(self.marks) / 10.0,
        });
        let (kind, title, original, date) = if self.series() {
            ("tv", "name", "original_name", "first_air_date")
        } else {
            ("movie", "title", "original_title", "release_date")
        };
        v[title] = self.title.into();
        v[original] = self.title.into();
        v[date] = self.date.into();
        if said {
            v["media_type"] = kind.into();
        }
        v
    }
}

fn refused(status: StatusCode, code: u32, why: &str) -> Response {
    let v = json!({"success": false, "status_code": code, "status_message": why});
    (status, Json(v)).into_response()
}

fn allowed(h: &HeaderMap) -> bool {
    h.get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|t| !t.is_empty())
}

#[derive(serde::Deserialize)]
pub struct Asked {
    #[serde(default)]
    query: String,
    #[serde(default)]
    year: Option<String>,
    #[serde(default)]
    primary_release_year: Option<String>,
    #[serde(default)]
    first_air_date_year: Option<String>,
}

fn list(films: Vec<Value>) -> Response {
    let total = films.len();
    Json(json!({"page": 1, "results": films, "total_pages": 1, "total_results": total}))
        .into_response()
}

/// `GET /3/search/{multi|movie|tv}`.
pub async fn search(Path(kind): Path<String>, Query(q): Query<Asked>, h: HeaderMap) -> Response {
    if !allowed(&h) {
        return refused(StatusCode::UNAUTHORIZED, 7, "Invalid API key");
    }
    let words = q.query.to_lowercase();
    if words.contains("refused") {
        return refused(StatusCode::SERVICE_UNAVAILABLE, 9, "Service offline");
    }
    if words.split_whitespace().any(|w| w == "slow") {
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    let words = words.replace("slow", " ");
    let words: Vec<&str> = words.split_whitespace().collect();
    let year = q
        .year
        .or(q.primary_release_year)
        .or(q.first_air_date_year)
        .unwrap_or_default();
    list(
        FILMS
            .iter()
            .filter(|f| match kind.as_str() {
                "movie" => !f.series(),
                "tv" => f.series(),
                _ => true,
            })
            .filter(|f| f.date.starts_with(&year))
            .filter(|f| {
                let t = f.title.to_lowercase();
                !words.is_empty() && words.iter().all(|w| t.contains(w))
            })
            .map(|f| f.brief(kind == "multi"))
            .collect(),
    )
}

/// `GET /3/trending/all/week`, `/3/movie/now_playing`, `/3/tv/top_rated`...: every film, in
/// another order for each.
fn shelf(kind: &str, name: &str) -> Response {
    let mut films: Vec<&Film> = FILMS
        .iter()
        .filter(|f| match kind {
            "movie" => !f.series(),
            "tv" => f.series(),
            _ => true,
        })
        .collect();
    match name {
        "top_rated" => films.sort_by(|a, b| b.mark.total_cmp(&a.mark)),
        "upcoming" => films.reverse(),
        "now_playing" => films.rotate_left(3),
        _ => {}
    }
    list(films.iter().map(|f| f.brief(kind == "all")).collect())
}

pub async fn trending(h: HeaderMap) -> Response {
    if !allowed(&h) {
        return refused(StatusCode::UNAUTHORIZED, 7, "Invalid API key");
    }
    shelf("all", "trending")
}

/// `GET /3/{movie|tv}/{id, or a shelf's name}`.
pub async fn details(Path((kind, id)): Path<(String, String)>, h: HeaderMap) -> Response {
    if !allowed(&h) {
        return refused(StatusCode::UNAUTHORIZED, 7, "Invalid API key");
    }
    let Ok(id) = id.parse::<u64>() else {
        return shelf(&kind, &id);
    };
    let Some(f) = FILMS
        .iter()
        .find(|f| f.id == id && f.series() == (kind == "tv"))
    else {
        return refused(
            StatusCode::NOT_FOUND,
            34,
            "The resource you requested could not be found.",
        );
    };
    let mut v = f.brief(false);
    let genres: Vec<Value> = f
        .genres
        .iter()
        .map(|g| json!({"id": 1, "name": g}))
        .collect();
    v["genres"] = genres.into();
    v["tagline"] = "".into();
    v["credits"] = json!({
        "cast": [
            {"name": "Ada Example", "character": "The first", "profile_path": null},
            {"name": "Ben Example", "character": "The second", "profile_path": null},
        ],
        "crew": [{"name": f.by, "job": "Director"}],
    });
    v["videos"] = json!({"results": [
        {"site": "YouTube", "type": "Trailer", "official": true, "key": "eRsGyueVLvQ"},
    ]});
    if f.series() {
        v["created_by"] = json!([{"name": f.by}]);
        v["episode_run_time"] = json!([f.minutes]);
        let seasons: Vec<Value> = (1..)
            .zip(f.seasons)
            .map(|(n, episodes)| {
                json!({"season_number": n, "name": format!("Season {n}"),
                       "episode_count": episodes, "poster_path": format!("/poster{id}.png")})
            })
            .collect();
        v["seasons"] = seasons.into();
    } else {
        v["runtime"] = f.minutes.into();
    }
    Json(v).into_response()
}

/// `GET /3/tv/{id}/season/{n}`.
pub async fn season(Path((id, n)): Path<(u64, usize)>, h: HeaderMap) -> Response {
    if !allowed(&h) {
        return refused(StatusCode::UNAUTHORIZED, 7, "Invalid API key");
    }
    const NAMES: [&str; 3] = ["Dead Air", "The Weather for Yesterday", "Sign-off"];
    let count = FILMS
        .iter()
        .find(|f| f.id == id)
        .and_then(|f| f.seasons.get(n.checked_sub(1)?));
    let Some(count) = count else {
        return refused(
            StatusCode::NOT_FOUND,
            34,
            "The resource you requested could not be found.",
        );
    };
    let episodes: Vec<Value> = (1..=usize::from(*count))
        .map(|e| {
            json!({"episode_number": e, "name": NAMES[(e + n) % NAMES.len()],
                   "overview": "The station hears itself.", "air_date": "2019-01-06",
                   "runtime": 44, "still_path": format!("/wide{id}.png")})
        })
        .collect();
    Json(json!({"season_number": n, "episodes": episodes})).into_response()
}

/// `GET /t/p/{size}/{name}`: "poster101.png", "wide101.png", drawn.
pub async fn picture(Path((_, name)): Path<(String, String)>) -> Response {
    let stem = name.strip_suffix(".png").unwrap_or_default();
    let (size, id) = match (stem.strip_prefix("poster"), stem.strip_prefix("wide")) {
        (Some(id), _) => ((342, 513), id),
        (_, Some(id)) => ((640, 360), id),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let Ok(id) = id.parse::<u64>() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match draw(id, size.0, size.1) {
        Some(png) => ([(header::CONTENT_TYPE, "image/png")], png).into_response(),
        None => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// A poster without words: an evening sky, a moon, three lines of hills; its colours the film's.
fn draw(id: u64, w: u32, h: u32) -> Option<Vec<u8>> {
    const SKIES: [([f32; 3], [f32; 3]); 6] = [
        ([24.0, 32.0, 72.0], [214.0, 120.0, 82.0]),
        ([38.0, 92.0, 112.0], [236.0, 206.0, 148.0]),
        ([52.0, 24.0, 62.0], [226.0, 104.0, 96.0]),
        ([16.0, 44.0, 52.0], [126.0, 178.0, 150.0]),
        ([30.0, 30.0, 36.0], [158.0, 150.0, 144.0]),
        ([60.0, 34.0, 24.0], [232.0, 170.0, 90.0]),
    ];
    let (top, low) = SKIES[(id % 6) as usize];
    let (fw, fh, seed) = (w as f32, h as f32, (id % 17) as f32);
    let moon = (fw * (0.3 + 0.4 * ((id * 7 % 10) as f32 / 10.0)), fh * 0.3);
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32, y as f32);
        let t = (fy / fh).powf(1.2);
        let mut c: [f32; 3] = std::array::from_fn(|k| top[k] + (low[k] - top[k]) * t);
        let far = ((fx - moon.0).powi(2) + (fy - moon.1).powi(2)).sqrt();
        let lit = (fw.min(fh) * 0.14 - far + 0.5).clamp(0.0, 1.0);
        c = c.map(|v| v + (248.0 - v) * lit);
        for (k, dark) in [(0.0f32, 0.62f32), (1.0, 0.4), (2.0, 0.2)] {
            let u = fx / fw * 6.0 + seed + k * 2.1;
            let hill = fh * (0.6 + 0.13 * k + 0.05 * u.sin() + 0.025 * (2.3 * u).sin());
            let under = (fy - hill + 0.5).clamp(0.0, 1.0);
            let hill_colour: [f32; 3] = std::array::from_fn(|i| top[i] * dark + 8.0);
            c = std::array::from_fn(|i| c[i] + (hill_colour[i] - c[i]) * under);
        }
        image::Rgb(c.map(|v| v.clamp(0.0, 255.0) as u8))
    });
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    Some(png)
}
