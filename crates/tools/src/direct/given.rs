//! A stream's manifest and playlists as the browser's page read them, handed over with the stream
//! (`mdm_ipc::Command::manifests`): DDM reads them instead of asking their server again, which
//! may answer a playlist only once (an address signed for one request) or only the page's own
//! request. They wait here, in memory only, for [`GIVEN_FOR`]; DDM asks the server itself for
//! any it wasn't given.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Instant;

use super::*;

/// How long a text the browser gave is kept for the stream it came with.
const GIVEN_FOR: Duration = Duration::from_secs(30 * 60);
/// The most texts kept at once.
const GIVEN_MAX: usize = 64;

/// The texts browsers gave, by the address asked: when, where it ended up, the text.
type Given = HashMap<Url, (Instant, Url, String)>;
static GIVEN: LazyLock<Mutex<Given>> = LazyLock::new(Default::default);

/// Keeps the texts a browser's page read for a stream it handed over (`(address, where it ended
/// up or "", text)`; anything that isn't a web address, too big, or no manifest at all is
/// dropped). How many were kept.
pub fn give_texts(texts: &[(String, String, String)]) -> usize {
    let now = Instant::now();
    let mut given = GIVEN.lock().unwrap_or_else(|e| e.into_inner());
    given.retain(|_, (at, _, _)| now.duration_since(*at) < GIVEN_FOR);
    let web = |s: &str| {
        Url::parse(s.trim())
            .ok()
            .filter(|u| matches!(u.scheme(), "http" | "https"))
    };
    let mut kept = 0;
    for (url, base, text) in texts {
        let Some(u) = web(url) else {
            continue;
        };
        let base = web(base).unwrap_or_else(|| u.clone());
        if text.len() > MAX_TEXT || kind_of(text).is_none() {
            continue;
        }
        given.insert(u, (now, base, text.clone()));
        kept += 1;
    }
    while given.len() > GIVEN_MAX {
        let Some(oldest) = given
            .iter()
            .min_by_key(|(_, (at, _, _))| *at)
            .map(|(u, _)| u.clone())
        else {
            break;
        };
        given.remove(&oldest);
    }
    kept
}

/// The text the browser gave for `url` while it is kept: where it ended up (its own addresses
/// are relative to that) and the text.
pub fn given_text(url: &Url) -> Option<(Url, String)> {
    let given = GIVEN.lock().unwrap_or_else(|e| e.into_inner());
    given
        .get(url)
        .filter(|(at, _, _)| at.elapsed() < GIVEN_FOR)
        .map(|(_, base, text)| (base.clone(), text.clone()))
}
