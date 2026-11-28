//! OpenSubtitles.com's REST API (api.opensubtitles.com/api/v1), with the person's own API key
//! (every request needs one: a free account's "API consumers") and, optionally, their login
//! (20 downloads a day instead of 5 per address). Searches: by the file's hash, and by its name,
//! at once; the GET parameters in alphabetical order, lowercase, as the API asks. A download
//! asks the API for the file's link, then fetches it from there.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, USER_AGENT};
use serde_json::{Value, json};

use super::{
    Candidate, Config, MAX_DOWNLOAD, OpenSubtitles, Problem, Provider, Query, http, langs,
};

/// A login's token is good for a day: kept for a little less.
const TOKEN_FOR: Duration = Duration::from_secs(20 * 3600);

/// A login's token, the address its account is served from, and when it was got.
type Token = (String, String, Instant);

/// Logins' tokens, by address and user.
static TOKENS: LazyLock<Mutex<HashMap<String, Token>>> = LazyLock::new(Default::default);

/// A request to the API with the person's key.
fn request(
    cfg: &Config,
    os: &OpenSubtitles,
    method: reqwest::Method,
    url: &str,
) -> Result<reqwest::RequestBuilder, Problem> {
    Ok(http::client(cfg, url)?
        .request(method, url)
        .header(USER_AGENT, crate::USER_AGENT)
        .header(ACCEPT, "application/json")
        .header("Api-Key", os.key.trim()))
}

/// The search's address: its parameters sorted, lowercase, spaces as "+".
fn search_url(base: &str, q: &Query, by_hash: bool) -> String {
    let mut p: Vec<(&str, String)> = Vec::new();
    let mut langs: Vec<&str> = q.langs.iter().map(String::as_str).collect();
    langs.sort_unstable();
    p.push(("languages", langs.join(",")));
    if by_hash && let Some(h) = &q.hash {
        p.push(("moviehash", h.to_ascii_lowercase()));
    } else {
        if !q.name.title.trim().is_empty() {
            p.push(("query", q.name.title.trim().to_lowercase()));
        }
        match q.name.episode {
            Some((s, e)) => {
                p.push(("episode_number", e.to_string()));
                p.push(("season_number", s.to_string()));
            }
            None => {
                if let Some(y) = q.name.year {
                    p.push(("year", y.to_string()));
                }
            }
        }
        p.push((
            "type",
            if q.name.episode.is_some() {
                "episode"
            } else {
                "movie"
            }
            .into(),
        ));
    }
    p.sort_by(|a, b| a.0.cmp(b.0));
    let mut s = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in &p {
        s.append_pair(k, v);
    }
    format!("{base}/subtitles?{}", s.finish())
}

fn int(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_f64().map(|f| f as u64))
        .or_else(|| v.as_str()?.trim().parse().ok())
}

fn flag(v: &Value) -> bool {
    v.as_bool()
        .or_else(|| int(v).map(|n| n != 0))
        .unwrap_or(false)
}

fn text(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// One subtitle of a search's answer.
fn candidate(item: &Value) -> Option<Candidate> {
    let a = item.get("attributes")?;
    let file = a.get("files")?.as_array()?.first()?;
    let id = int(file.get("file_id")?)?;
    let f = a.get("feature_details").cloned().unwrap_or(Value::Null);
    let episode = (f["feature_type"].as_str() == Some("Episode"))
        .then(|| {
            Some((
                int(&f["season_number"])? as u32,
                int(&f["episode_number"])? as u32,
            ))
        })
        .flatten();
    let title = if episode.is_some() {
        text(&f["parent_title"]).or_else(|| text(&f["title"]))
    } else {
        text(&f["title"]).or_else(|| text(&f["movie_name"]))
    }
    .unwrap_or_default();
    Some(Candidate {
        provider: Provider::OpenSubtitles,
        id: id.to_string(),
        lang: langs::normalize(a["language"].as_str()?)?,
        release: text(&a["release"])
            .or_else(|| text(&file["file_name"]))
            .unwrap_or_default(),
        title,
        year: int(&f["year"]).map(|y| y as u32).filter(|y| *y > 1800),
        episode,
        downloads: int(&a["download_count"]),
        rating: a["ratings"].as_f64().map(|r| r as f32).filter(|r| *r > 0.0),
        hash_match: flag(&a["moviehash_match"]),
        hearing_impaired: flag(&a["hearing_impaired"]),
        forced: flag(&a["foreign_parts_only"]),
        machine: flag(&a["machine_translated"]) || flag(&a["ai_translated"]),
        via: String::new(),
        score: 0,
    })
}

/// One search request's subtitles.
async fn ask(cfg: &Config, os: &OpenSubtitles, url: &str) -> Result<Vec<Candidate>, Problem> {
    let a = http::send_polite(cfg, || request(cfg, os, reqwest::Method::GET, url), 4 << 20).await?;
    match a.status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(Problem::KeyRefused),
        s if http::status_problem(s).is_some() => {
            return Err(http::status_problem(s).unwrap_or(Problem::Unavailable));
        }
        s if !s.is_success() => return Err(Problem::Unavailable),
        _ => {}
    }
    let page: Value = serde_json::from_slice(&a.body).map_err(|_| Problem::Unavailable)?;
    Ok(page["data"]
        .as_array()
        .map(|d| d.iter().filter_map(candidate).collect())
        .unwrap_or_default())
}

/// The subtitles for `q` in its languages: by the file's hash and by its name, at once.
pub(super) async fn search(
    cfg: &Config,
    os: &OpenSubtitles,
    q: &Query,
) -> Result<Vec<Candidate>, Problem> {
    if q.langs.is_empty() || (q.hash.is_none() && q.name.title.trim().is_empty()) {
        return Ok(Vec::new());
    }
    let base = os.base.trim_end_matches('/');
    let by_name = search_url(base, q, false);
    let by_hash = q.hash.as_ref().map(|_| search_url(base, q, true));
    let (named, hashed) = futures::future::join(ask(cfg, os, &by_name), async {
        match &by_hash {
            Some(u) => Some(ask(cfg, os, u).await),
            None => None,
        }
    })
    .await;
    let mut out = Vec::new();
    // A hash search answers with every subtitle of the film it found: those of this very file
    // say so (`moviehash_match`).
    let hashed_ok = match hashed {
        Some(Ok(v)) => {
            out.extend(v);
            true
        }
        Some(Err(e)) if named.is_err() => return Err(e),
        _ => false,
    };
    match named {
        Ok(v) => out.extend(v),
        Err(e) if !hashed_ok => return Err(e),
        Err(_) => {}
    }
    Ok(out)
}

/// The person's login token and the address their account is served from, logging in when
/// none is kept. None without a login (the key alone: fewer downloads a day).
async fn login(cfg: &Config, os: &OpenSubtitles) -> Result<Option<(String, String)>, Problem> {
    if os.user.trim().is_empty() || os.password.is_empty() {
        return Ok(None);
    }
    let base = os.base.trim_end_matches('/').to_owned();
    let who = format!("{base}|{}", os.user.trim().to_lowercase());
    if let Some((t, b, at)) = TOKENS.lock().ok().and_then(|m| m.get(&who).cloned())
        && at.elapsed() < TOKEN_FOR
    {
        return Ok(Some((t, b)));
    }
    let url = format!("{base}/login");
    let body = json!({ "username": os.user.trim(), "password": os.password }).to_string();
    let a = http::send(
        cfg,
        request(cfg, os, reqwest::Method::POST, &url)?
            .header(CONTENT_TYPE, "application/json")
            .body(body),
        1 << 20,
    )
    .await?;
    match a.status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::BAD_REQUEST => {
            return Err(Problem::KeyRefused);
        }
        s if !s.is_success() => return Err(http::status_problem(s).unwrap_or(Problem::Unavailable)),
        _ => {}
    }
    let v: Value = serde_json::from_slice(&a.body).map_err(|_| Problem::Unavailable)?;
    let token = text(&v["token"]).ok_or(Problem::KeyRefused)?;
    // A VIP account is served from its own host (only ever one of OpenSubtitles').
    let served = text(&v["base_url"])
        .filter(|h| base == super::OPENSUBTITLES && h.ends_with(".opensubtitles.com"))
        .map_or_else(|| base.clone(), |h| format!("https://{h}/api/v1"));
    if let Ok(mut m) = TOKENS.lock() {
        m.insert(who, (token.clone(), served.clone(), Instant::now()));
    }
    Ok(Some((token, served)))
}

/// Subtitle `c`'s file: its link asked of the API (counted against the day's downloads), then
/// fetched.
pub(super) async fn fetch(
    cfg: &Config,
    os: &OpenSubtitles,
    c: &Candidate,
) -> Result<Vec<u8>, Problem> {
    let file_id: u64 = c.id.parse().map_err(|_| Problem::NotSubtitle)?;
    let logged = login(cfg, os).await?;
    let base = logged.as_ref().map_or_else(
        || os.base.trim_end_matches('/').to_owned(),
        |(_, b)| b.clone(),
    );
    let url = format!("{base}/download");
    let body = json!({ "file_id": file_id }).to_string();
    let make = || {
        let mut r = request(cfg, os, reqwest::Method::POST, &url)?
            .header(CONTENT_TYPE, "application/json")
            .body(body.clone());
        if let Some((token, _)) = &logged {
            r = r.header(AUTHORIZATION, format!("Bearer {token}"));
        }
        Ok(r)
    };
    let a = http::send_polite(cfg, make, 1 << 20).await?;
    let v: Value = serde_json::from_slice(&a.body).unwrap_or(Value::Null);
    match a.status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(Problem::KeyRefused),
        StatusCode::NOT_ACCEPTABLE => {
            return Err(Problem::Quota(
                text(&v["reset_time_utc"]).or_else(|| text(&v["reset_time"])),
            ));
        }
        s if !s.is_success() => return Err(http::status_problem(s).unwrap_or(Problem::Unavailable)),
        _ => {}
    }
    let link = text(&v["link"]).ok_or(Problem::Unavailable)?;
    // Its file's own address: over HTTPS (or the scheme of a test's own server).
    let scheme_ok = link.starts_with("https://")
        || (link.starts_with("http://") && base.starts_with("http://"));
    if !scheme_ok {
        return Err(Problem::NotSubtitle);
    }
    let a = http::send(
        cfg,
        http::client(cfg, &link)?
            .get(&link)
            .header(USER_AGENT, crate::USER_AGENT),
        MAX_DOWNLOAD,
    )
    .await?;
    if !a.status.is_success() {
        return Err(http::status_problem(a.status).unwrap_or(Problem::Unavailable));
    }
    Ok(a.body)
}
