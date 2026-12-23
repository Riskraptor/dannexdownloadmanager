//! A page's subtitles (#68): its languages as yt-dlp lists them, those the video window offers,
//! and the ones that answer a language a person wants on any video ([`sub_for`]).

use super::*;
use crate::subtitles_find::langs;

/// One language of subtitles a page has (#68).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// yt-dlp's language code, what `--sub-langs` takes (`en`, `pt-BR`, `en-orig`).
    pub code: String,
    /// The site's name for it, else the code.
    pub name: String,
    /// The site's machine translation of another language's subtitles ([`is_translation`]).
    pub translated: bool,
    /// For a translation, the language it is into (`hr` of `hr-fr`) and the one it is made from.
    pub into: Option<String>,
    pub from: Option<String>,
    /// Made from speech (`kind=asr`), or a translation of those: not a person's own words.
    pub heard: bool,
}

impl Track {
    /// The language it is in, as the site tells it.
    fn language(&self) -> &str {
        self.into.as_deref().unwrap_or(&self.code)
    }
}

/// What the address `url` gives for `key` (`tlang=`).
pub(crate) fn asked<'a>(url: &'a str, key: &str) -> Option<&'a str> {
    url.split(['?', '&']).find_map(|p| p.strip_prefix(key))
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

/// What `files`' addresses give for `key`, from the first that has it.
fn param(files: &[RawSub], key: &str) -> Option<String> {
    files
        .iter()
        .filter_map(|f| f.url.as_deref())
        .find_map(|u| asked(u, key))
        .map(str::to_owned)
}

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
            into: param(&files, "tlang="),
            from: param(&files, "tlang=").and_then(|_| param(&files, "lang=")),
            heard: param(&files, "kind=").is_some_and(|k| k == "asr"),
            code,
        })
        .collect();
    out.sort_by_key(|t| t.name.to_lowercase());
    out
}

/// The same, from a looked-up page kept whole (`list`: `subtitles` or `automatic_captions`).
pub(crate) fn tracks_of(info: &serde_json::Value, list: &str) -> Vec<Track> {
    tracks(info.get(list).and_then(|l| {
        let l = l.clone();
        serde_json::from_value(l).ok()
    }))
}

/// A subtitle language offered in the video window (#68).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubChoice {
    pub code: String,
    /// The site's name for it; for a translation, the language it is into ("Croatian").
    pub name: String,
    /// The site's automatic captions, not the uploader's.
    pub automatic: bool,
    /// The site's machine translation ([`Track::translated`]).
    pub translated: bool,
    /// For a translation, the language it is made from ("French").
    pub from: Option<String>,
}

impl SubChoice {
    fn of(t: &Track, automatic: bool) -> SubChoice {
        let named = |code: &str| {
            langs::of_site(code)
                .and_then(langs::english)
                .map_or_else(|| code.to_owned(), str::to_owned)
        };
        // The site's own name has the original's in it ("Croatian from French").
        let name = match t.into.as_deref() {
            Some(into) if t.name == t.code => named(into),
            Some(_) => t.name.split(" from ").next().unwrap_or(&t.name).to_owned(),
            None => t.name.clone(),
        };
        SubChoice {
            code: t.code.clone(),
            name,
            automatic,
            translated: t.translated,
            from: t.from.as_deref().map(named),
        }
    }
}

/// A code that may go into the helper's list of languages, where it is read as a pattern and
/// "all" and a leading "-" mean something else. Codes come from the page.
fn plain(code: &str) -> bool {
    code.len() <= 64
        && code != "all"
        && code.starts_with(|c: char| c.is_ascii_alphanumeric())
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// How well subtitles the site calls `tag` answer for DDM's language `wanted`: itself, a
/// variant of it (`en-GB`), then the same language of another country (`pt` for Brazil's).
/// The two written Chineses never stand for each other, unless the site doesn't say which.
fn rank(wanted: &str, tag: &str) -> Option<u8> {
    let tag = tag.strip_suffix("-orig").unwrap_or(tag);
    let is = langs::of_site(tag)?;
    if is == wanted {
        return Some(u8::from(!tag.eq_ignore_ascii_case(wanted)));
    }
    let bare = !tag.contains(['-', '_']);
    (langs::primary(is) == langs::primary(wanted) && (bare || langs::primary(wanted) != "zh"))
        .then_some(2)
}

/// The subtitles of a video that answer for `wanted` (a language's code, DDM's or a site's),
/// each video listing its own: the uploader's, else the site's captions of the language spoken,
/// else its machine translation, one made from the uploader's words before one made from
/// speech (a page's player may name translations among the uploader's). None: the video has
/// nothing in that language.
pub fn sub_for(
    wanted: &str,
    uploaders: &[Track],
    automatic: &[Track],
    spoken: Option<&str>,
) -> Option<SubChoice> {
    let lang = langs::of_site(wanted)?;
    let best = |tracks: &[Track], translated: bool| {
        tracks
            .iter()
            .filter(|t| t.translated == translated && plain(&t.code))
            .filter_map(|t| Some((rank(lang, t.language())?, source(t, spoken), t)))
            .min_by_key(|(r, s, _)| (*r, *s))
            .map(|(_, _, t)| t.clone())
    };
    best(uploaders, false)
        .map(|t| SubChoice::of(&t, false))
        .or_else(|| best(automatic, false).map(|t| SubChoice::of(&t, true)))
        .or_else(|| best(uploaders, true).map(|t| SubChoice::of(&t, false)))
        .or_else(|| best(automatic, true).map(|t| SubChoice::of(&t, true)))
}

/// Which translations are the better ones, by what they are made from: the uploader's subtitles
/// in the language spoken, their English ones, any other of theirs, then the speech recognised.
fn source(t: &Track, spoken: Option<&str>) -> u8 {
    let from = t.from.as_deref().and_then(langs::of_site);
    match from {
        _ if t.heard => 3,
        Some(f) if spoken.and_then(langs::of_site) == Some(f) => 0,
        Some("en") => 1,
        _ => 2,
    }
}

/// The subtitle languages to offer, the uploader's first (all of them), then the automatic
/// captions that are worth a place: the ones in the language spoken (YouTube marks them
/// `-orig`), in the languages `wanted` (the interface's, the person's preferred ones) and in
/// English; then the site's machine translations into those, for the ones the video has
/// nothing better in. The rest of the translations are [`translations`].
pub fn sub_choices(v: &Video, wanted: &[&str]) -> Vec<SubChoice> {
    let mut out: Vec<SubChoice> = v
        .subtitles
        .iter()
        .map(|t| SubChoice::of(t, false))
        .collect();
    // `pt-BR` and `pt` are the same language here.
    let base = |c: &str| c.split(['-', '_']).next().unwrap_or(c).to_ascii_lowercase();
    let spoken = v.language.as_deref().map(base);
    let worth = |t: &Track| {
        t.code.ends_with("-orig")
            || spoken.as_deref() == Some(base(&t.code).as_str())
            || wanted.iter().any(|w| base(&t.code) == base(w))
            || base(&t.code) == "en"
    };
    for t in v.automatic.iter().filter(|t| worth(t) && !t.translated) {
        // The uploader's own in that language is the better one.
        if v.subtitles.iter().any(|u| u.code == t.code) {
            continue;
        }
        out.push(SubChoice::of(t, true));
    }
    for w in wanted.iter().copied().chain(["en"]) {
        let found = sub_for(w, &v.subtitles, &v.automatic, v.language.as_deref());
        if let Some(c) = found.filter(|c| c.translated)
            && !out.iter().any(|o| o.code == c.code)
        {
            out.push(c);
        }
    }
    out
}

/// Every language the site translates this video's subtitles into by itself, the best
/// translation for each, by name: a hundred and more on YouTube, for a list with a search box.
pub fn translations(v: &Video) -> Vec<SubChoice> {
    let mut out: Vec<SubChoice> = langs::on_sites()
        .filter_map(|lang| sub_for(lang, &[], &v.automatic, v.language.as_deref()))
        .filter(|c| c.translated)
        .collect();
    out.sort_by_key(|c| c.name.to_lowercase());
    // Portuguese answers for Brazil's too when the site has only one.
    out.dedup_by(|a, b| a.code == b.code);
    out
}
