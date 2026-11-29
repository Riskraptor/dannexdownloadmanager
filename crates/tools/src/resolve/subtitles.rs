//! A page's subtitles (#68): its languages as yt-dlp lists them, and those the video window
//! offers.

use super::*;

/// One language of subtitles a page has (#68).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// yt-dlp's language code, what `--sub-langs` takes (`en`, `pt-BR`, `en-orig`).
    pub code: String,
    /// The site's name for it, else the code.
    pub name: String,
    /// The site's machine translation of another language's subtitles ([`is_translation`]).
    pub translated: bool,
}

/// Whether a subtitle file's address asks the site for its machine translation (YouTube's
/// `tlang=`): YouTube refuses those to programs (HTTP 429 at once, and again later), where the
/// language spoken and the uploader's subtitles come.
pub fn is_translation(url: &str) -> bool {
    url.split(['?', '&']).any(|p| p.starts_with("tlang="))
}

/// One file of a subtitle language (its formats: srt, vtt, json3…): its name, and its address
/// (only to tell a machine translation, [`is_translation`]).
#[derive(Deserialize)]
pub(super) struct RawSub {
    name: Option<String>,
    url: Option<String>,
}

/// Not subtitles, though yt-dlp lists them with them: a live stream's chat replay, comments
/// laid over the picture.
const NOT_SUBTITLES: [&str; 2] = ["live_chat", "danmaku"];

/// A page's subtitle languages, by name (the code when the site gives none).
pub(super) fn tracks(raw: Option<std::collections::BTreeMap<String, Vec<RawSub>>>) -> Vec<Track> {
    let mut out: Vec<Track> = raw
        .unwrap_or_default()
        .into_iter()
        .filter(|(code, files)| !files.is_empty() && !NOT_SUBTITLES.contains(&code.as_str()))
        .map(|(code, files)| Track {
            name: files
                .iter()
                .find_map(|f| f.name.clone())
                .map(|n| n.trim().to_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| code.clone()),
            translated: files
                .iter()
                .any(|f| f.url.as_deref().is_some_and(is_translation)),
            code,
        })
        .collect();
    out.sort_by_key(|t| t.name.to_lowercase());
    out
}

/// Subtitle languages that come without names, as yt-dlp lists an HLS stream's (`de`, `und`):
/// what [`tracks`] makes of them (`crate::manifest`).
pub(crate) fn unnamed_tracks(codes: impl IntoIterator<Item = String>) -> Vec<Track> {
    tracks(Some(
        codes
            .into_iter()
            .map(|code| {
                (
                    code,
                    vec![RawSub {
                        name: None,
                        url: None,
                    }],
                )
            })
            .collect(),
    ))
}

/// A subtitle language offered in the video window (#68).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubChoice {
    pub code: String,
    pub name: String,
    /// The site's automatic captions, not the uploader's.
    pub automatic: bool,
    /// The site's machine translation of the language spoken ([`Track::translated`]).
    pub translated: bool,
}

/// The subtitle languages to offer, the uploader's first (all of them), then the automatic
/// captions that are worth a place: the ones in the language spoken (YouTube marks them
/// `-orig`), in `wanted` (the interface language) and in English. Never the site's machine
/// translations ([`Track::translated`]): YouTube refuses them to programs more often than not,
/// and asking cost every download a refused request, a second run for the captions they
/// translate, and a notice after it.
pub fn sub_choices(v: &Video, wanted: &str) -> Vec<SubChoice> {
    let mut out: Vec<SubChoice> = v
        .subtitles
        .iter()
        .map(|t| SubChoice {
            code: t.code.clone(),
            name: t.name.clone(),
            automatic: false,
            translated: false,
        })
        .collect();
    // `pt-BR` and `pt` are the same language here.
    let base = |c: &str| c.split(['-', '_']).next().unwrap_or(c).to_ascii_lowercase();
    let spoken = v.language.as_deref().map(base);
    let worth = |t: &Track| {
        t.code.ends_with("-orig")
            || spoken.as_deref() == Some(base(&t.code).as_str())
            || base(&t.code) == base(wanted)
            || base(&t.code) == "en"
    };
    for t in v.automatic.iter().filter(|t| worth(t) && !t.translated) {
        // The uploader's own in that language is the better one.
        if v.subtitles.iter().any(|u| u.code == t.code) {
            continue;
        }
        out.push(SubChoice {
            code: t.code.clone(),
            name: t.name.clone(),
            automatic: true,
            translated: t.translated,
        });
    }
    out
}
