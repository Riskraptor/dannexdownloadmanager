//! A link shared to DDM from another app on the phone (`/share`, which the page turns into
//! this request with the device's token): the address found in what was shared is added as
//! the page's Add would add it. A video's page is downloaded in the quality the phone chose
//! (or opens Download video on the computer); a social site's post, every photo and video in
//! it, its videos in that quality (or Download a post on the computer); without one the app
//! answers `{"video": true}` and the page asks.

use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;

use super::{MAX_URL, Paired, S, ask, error};

#[derive(Deserialize)]
pub(super) struct ShareBody {
    #[serde(default)]
    title: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    url: String,
    /// A video page's quality: `best`, `1080`, `720`, `480`, `audio`, `mp3`, or `ask` (the
    /// Download video window on the computer).
    #[serde(default)]
    quality: Option<String>,
    #[serde(default)]
    category: Option<String>,
    /// Start now (the default), else it waits in the main queue.
    #[serde(default = "yes")]
    start: bool,
}

fn yes() -> bool {
    true
}

/// The qualities a phone may choose.
const QUALITIES: [&str; 7] = ["best", "1080", "720", "480", "audio", "mp3", "ask"];

pub(super) async fn share(s: S, _: Paired, axum::Json(b): axum::Json<ShareBody>) -> Response {
    let cut = |t: &str| t.chars().take(MAX_URL * 2).collect::<String>();
    let Some(url) = crate::share::pick_link(&cut(&b.title), &cut(&b.text), &cut(&b.url)) else {
        return error(StatusCode::BAD_REQUEST, "no-link");
    };
    let quality = b.quality.filter(|q| !q.is_empty());
    if quality.as_deref().is_some_and(|q| !QUALITIES.contains(&q)) {
        return error(StatusCode::BAD_REQUEST, "bad-quality");
    }
    ask(
        &s,
        mdm_ipc::Command {
            url: Some(url),
            category: b.category.filter(|c| !c.is_empty()),
            later: !b.start,
            silent: true,
            video_quality: Some(quality.unwrap_or_default()),
            // What a video is named by (its app shares its title).
            video_title: Some(cut(&b.title).trim().to_owned()).filter(|t| !t.is_empty()),
            ..Default::default()
        },
    )
    .await
}
