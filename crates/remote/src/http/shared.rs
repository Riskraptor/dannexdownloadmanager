//! A link shared to DDM from another app on the phone (`/share`, which the page turns into
//! this request with the device's token): the address found in what was shared is added as
//! the page's Add would add it. A video's page is downloaded in the quality the phone chose
//! (or opens Download video on the computer); a social site's post, every photo and video in
//! it, its videos in that quality (or Download a post on the computer); without one the app
//! answers `{"video": true}` and the page asks.
//!
//! A post looked up with no window is answered `{"pending": true, "post": true, "look": id}`
//! at once; `GET /api/share/{look}` then says how its look-up stands (`PostLook`: what was
//! found, or why nothing), and `event: post` says it once it ended (crate::looks). A torrent
//! shared or added (`{"pending": true, "torrent": id}`) is followed the same way.

use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;

use super::{MAX_URL, Paired, S, ask_app, error, json};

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

pub(super) async fn share(
    s: S,
    Paired(device): Paired,
    axum::Json(b): axum::Json<ShareBody>,
) -> Response {
    let cut = |t: &str| t.chars().take(MAX_URL * 2).collect::<String>();
    let Some(url) = crate::share::pick_link(&cut(&b.title), &cut(&b.text), &cut(&b.url)) else {
        return error(StatusCode::BAD_REQUEST, "no-link");
    };
    let quality = b.quality.filter(|q| !q.is_empty());
    if quality.as_deref().is_some_and(|q| !QUALITIES.contains(&q)) {
        return error(StatusCode::BAD_REQUEST, "bad-quality");
    }
    ask_followed(
        &s,
        &device,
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

/// Hand `cmd`, what `device` adds, to the app with an id for what it may have to look up with no
/// window (a post, a torrent): kept only when its answer says it does, under that id.
pub(super) async fn ask_followed(
    s: &super::State,
    device: &str,
    mut cmd: mdm_ipc::Command,
) -> Response {
    let look = s.inner.looks.lock().unwrap().start(device);
    cmd.post_look = Some(look.clone());
    let answer = ask_app(&s.inner, cmd).await;
    if !answer.as_deref().is_some_and(|a| looked_up(a, &look)) {
        s.inner.looks.lock().unwrap().forget(&look);
    }
    match answer {
        Some(a) => json(a),
        None => error(StatusCode::SERVICE_UNAVAILABLE, "no-answer"),
    }
}

/// Whether the app's `answer` says it looks the post, or the torrent, up under `look`.
fn looked_up(answer: &str, look: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(answer).is_ok_and(|v| {
        ["look", "torrent"]
            .iter()
            .any(|key| v.get(key).and_then(|l| l.as_str()) == Some(look))
    })
}

/// `GET /api/share/{look}`: how the look-up of a post or torrent this device sent stands
/// (`PostLook`).
/// `404 no-such-look`: none of its own by that id (DDM closed meanwhile: nothing was added).
pub(super) async fn look(s: S, Paired(device): Paired, Path(id): Path<String>) -> Response {
    let found = s.inner.looks.lock().unwrap().get(&device, &id);
    match found {
        Some(l) => json(serde_json::to_string(&l).unwrap_or_default()),
        None => error(StatusCode::NOT_FOUND, "no-such-look"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_says_whether_it_is_looked_up() {
        assert!(looked_up(
            r#"{"pending":true,"post":true,"look":"ab12"}"#,
            "ab12"
        ));
        assert!(looked_up(r#"{"pending":true,"torrent":"ab12"}"#, "ab12"));
        assert!(!looked_up(r#"{"pending":true,"post":true}"#, "ab12"));
        assert!(!looked_up(r#"{"look":"other"}"#, "ab12"));
        assert!(!looked_up(r#"{"id":4}"#, "ab12"));
        assert!(!looked_up("not json", "ab12"));
    }
}
