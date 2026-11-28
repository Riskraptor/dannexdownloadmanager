//! Gestdown (api.gestdown.info, SubVault's API: docs.subvault.tv): Addic7ed's and
//! SuperSubtitles' subtitles for series, by show, season, episode and language, without a key.
//! Its answers are cached at its edge for hours; DDM asks for each language at once and keeps
//! the shows it found.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::StatusCode;
use serde::Deserialize;

use super::name::title_likeness;
use super::{Candidate, Config, MAX_DOWNLOAD, Problem, Provider, Query, http, langs};

#[derive(Deserialize)]
struct Shows {
    #[serde(default)]
    shows: Vec<Show>,
}

#[derive(Deserialize)]
struct Show {
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Episodes {
    #[serde(default)]
    matching_subtitles: Vec<Sub>,
    episode: Option<Episode>,
}

#[derive(Deserialize)]
struct Episode {
    season: Option<u32>,
    number: Option<u32>,
    title: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sub {
    version: Option<String>,
    #[serde(default)]
    completed: bool,
    #[serde(default)]
    hearing_impaired: bool,
    download_uri: String,
    download_count: Option<u64>,
    source: Option<String>,
    release: Option<String>,
}

/// The shows found, by the name asked (lowercase).
static SHOWS: LazyLock<Mutex<HashMap<String, Option<String>>>> = LazyLock::new(Default::default);

/// A name compared: lowercase letters and digits only.
fn plain(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase()
}

/// The show named `title` (of `year`, a remake's), when Gestdown has it.
async fn show_id(
    cfg: &Config,
    base: &str,
    title: &str,
    year: Option<u32>,
) -> Result<Option<String>, Problem> {
    let asked = format!("{}|{year:?}|{base}", title.to_lowercase());
    if let Some(known) = SHOWS.lock().ok().and_then(|m| m.get(&asked).cloned()) {
        return Ok(known);
    }
    let url = format!(
        "{base}/shows/search/{}",
        utf8_percent_encode(title, NON_ALPHANUMERIC)
    );
    let a = http::send_polite(cfg, || http::get(cfg, &url), 1 << 20).await?;
    let found = if a.status == StatusCode::NOT_FOUND {
        None
    } else if let Some(p) = http::status_problem(a.status) {
        return Err(p);
    } else if !a.status.is_success() {
        return Err(Problem::Unavailable);
    } else {
        let shows: Shows = serde_json::from_slice(&a.body).map_err(|_| Problem::Unavailable)?;
        pick_show(&shows.shows, title, year)
    };
    if let Ok(mut m) = SHOWS.lock() {
        m.insert(asked, found.clone());
    }
    Ok(found)
}

/// Of `shows`, the one named `title`: "Title (2005)" for a year's, the same name, else one as
/// good as the same.
fn pick_show(shows: &[Show], title: &str, year: Option<u32>) -> Option<String> {
    let want = plain(title);
    if let Some(y) = year {
        let with_year = format!("{want}{y}");
        if let Some(s) = shows.iter().find(|s| plain(&s.name) == with_year) {
            return Some(s.id.clone());
        }
    }
    if let Some(s) = shows.iter().find(|s| plain(&s.name) == want) {
        return Some(s.id.clone());
    }
    shows
        .iter()
        .map(|s| (title_likeness(title, &s.name), s))
        .filter(|(l, _)| *l >= 0.8)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, s)| s.id.clone())
}

/// Episode `season`×`episode`'s subtitles of `show` in language `code` (`alpha3` to Gestdown).
async fn episode_subs(
    cfg: &Config,
    base: &str,
    show: &str,
    (season, episode): (u32, u32),
    alpha3: &str,
    code: &str,
    show_name: &str,
) -> Result<Vec<Candidate>, Problem> {
    let url = format!(
        "{base}/subtitles/get/{}/{season}/{episode}/{alpha3}",
        utf8_percent_encode(show, NON_ALPHANUMERIC)
    );
    let a = http::send_polite(cfg, || http::get(cfg, &url), 4 << 20).await?;
    if a.status == StatusCode::NOT_FOUND || a.status == StatusCode::NOT_MODIFIED {
        return Ok(Vec::new());
    }
    if let Some(p) = http::status_problem(a.status) {
        return Err(p);
    }
    if !a.status.is_success() {
        return Err(Problem::Unavailable);
    }
    if a.body.is_empty() {
        return Ok(Vec::new());
    }
    let got: Episodes = serde_json::from_slice(&a.body).map_err(|_| Problem::Unavailable)?;
    let ep = got.episode.as_ref();
    let at = (
        ep.and_then(|e| e.season).unwrap_or(season),
        ep.and_then(|e| e.number).unwrap_or(episode),
    );
    let title = ep
        .and_then(|e| e.title.clone())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| show_name.to_owned());
    Ok(got
        .matching_subtitles
        .into_iter()
        .filter(|s| s.completed && s.download_uri.starts_with('/'))
        .map(|s| {
            let release = [s.release.as_deref(), s.version.as_deref()]
                .into_iter()
                .flatten()
                .map(str::trim)
                .filter(|r| !r.is_empty())
                .collect::<Vec<_>>()
                .join(" / ");
            Candidate {
                provider: Provider::Gestdown,
                id: s.download_uri,
                // Asked in it: Gestdown's own name for it ("English") says the same.
                lang: code.to_owned(),
                release,
                title: title.clone(),
                year: None,
                episode: Some(at),
                downloads: s.download_count,
                rating: None,
                hash_match: false,
                hearing_impaired: s.hearing_impaired,
                forced: false,
                machine: false,
                via: s.source.unwrap_or_default(),
                score: 0,
            }
        })
        .collect())
}

/// A series' episode's subtitles in the languages wanted (a film: none here).
pub(super) async fn search(cfg: &Config, base: &str, q: &Query) -> Result<Vec<Candidate>, Problem> {
    let Some(ep) = q.name.episode else {
        return Ok(Vec::new());
    };
    if q.name.title.trim().is_empty() {
        return Ok(Vec::new());
    }
    let Some(show) = show_id(cfg, base, &q.name.title, q.name.year).await? else {
        return Ok(Vec::new());
    };
    let mut asked: Vec<(&str, &str)> = Vec::new();
    for code in &q.langs {
        if let Some(a) = langs::alpha3(code)
            && !asked.iter().any(|(_, x)| *x == a)
        {
            asked.push((code, a));
        }
    }
    let answers = futures::future::join_all(
        asked
            .iter()
            .map(|(code, a)| episode_subs(cfg, base, &show, ep, a, code, &q.name.title)),
    )
    .await;
    let mut out = Vec::new();
    let mut first_err = None;
    let mut any_ok = false;
    for a in answers {
        match a {
            Ok(v) => {
                any_ok = true;
                out.extend(v);
            }
            Err(e) => {
                first_err.get_or_insert(e);
            }
        }
    }
    match first_err {
        Some(e) if !any_ok => Err(e),
        _ => Ok(out),
    }
}

/// The subtitle `c`'s file.
pub(super) async fn fetch(cfg: &Config, base: &str, c: &Candidate) -> Result<Vec<u8>, Problem> {
    if !c.id.starts_with('/') || c.id.contains("://") {
        return Err(Problem::NotSubtitle);
    }
    let url = format!("{base}{}", c.id);
    let a = http::send_polite(
        cfg,
        || {
            Ok(http::client(cfg, &url)?
                .get(&url)
                .header(reqwest::header::USER_AGENT, crate::USER_AGENT))
        },
        MAX_DOWNLOAD,
    )
    .await?;
    if let Some(p) = http::status_problem(a.status) {
        return Err(p);
    }
    if !a.status.is_success() {
        return Err(Problem::Unavailable);
    }
    let html = a
        .headers
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|t| t.starts_with("text/html"));
    if html {
        return Err(Problem::NotSubtitle);
    }
    Ok(a.body)
}
