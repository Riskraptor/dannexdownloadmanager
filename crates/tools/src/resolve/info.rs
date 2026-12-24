//! `yt-dlp -J` output read: a video (its title, formats, sizes and subtitles), or a list's first
//! page.

use super::*;
use crate::lists::Tab;

/// A page as yt-dlp gives it. A site's reader may give any field an odd value (`direct: null`, a
/// number where a word belongs): that field is unknown then, the rest of the page stands.
#[derive(Deserialize, Default)]
#[serde(default)]
struct RawVideo {
    #[serde(deserialize_with = "lenient")]
    title: Option<String>,
    #[serde(deserialize_with = "lenient")]
    duration: Option<f64>,
    #[serde(deserialize_with = "each")]
    formats: Vec<RawFormat>,
    #[serde(deserialize_with = "lenient")]
    subtitles: Option<std::collections::BTreeMap<String, Vec<RawSub>>>,
    #[serde(deserialize_with = "lenient")]
    automatic_captions: Option<std::collections::BTreeMap<String, Vec<RawSub>>>,
    #[serde(deserialize_with = "lenient")]
    language: Option<String>,
    #[serde(deserialize_with = "lenient")]
    direct: Option<bool>,
    #[serde(deserialize_with = "lenient")]
    extractor_key: Option<String>,
    #[serde(deserialize_with = "lenient")]
    is_live: Option<bool>,
    #[serde(deserialize_with = "lenient")]
    live_status: Option<String>,
    #[serde(deserialize_with = "each")]
    chapters: Vec<RawChapter>,
}

/// A chapter of the page's: only that it is one.
#[derive(Deserialize)]
struct RawChapter {
    #[allow(dead_code)]
    start_time: f64,
}

/// A field's value when it is what it should be; nothing known otherwise.
fn lenient<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).ok())
}

/// A list's entries that are what they should be.
fn each<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let all: Option<Vec<serde_json::Value>> = lenient(d)?;
    let read = |v| serde_json::from_value(v).ok();
    Ok(all.into_iter().flatten().filter_map(read).collect())
}

/// The size of `duration` seconds at `tbr` kbit/s (kbit/s × 125 = bytes/s), as yt-dlp's
/// `filesize_from_tbr` reckons it: the same operations in the same order.
pub(crate) fn estimate(duration: f64, tbr: f64) -> u64 {
    (duration * tbr * 125.0) as u64
}

#[derive(Deserialize)]
struct RawFormat {
    format_id: String,
    #[serde(default, deserialize_with = "lenient")]
    ext: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    width: Option<u32>,
    #[serde(default, deserialize_with = "lenient")]
    height: Option<u32>,
    #[serde(default, deserialize_with = "lenient")]
    fps: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    vcodec: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    acodec: Option<String>,
    #[serde(default, deserialize_with = "size")]
    filesize: Option<u64>,
    #[serde(default, deserialize_with = "size")]
    filesize_approx: Option<u64>,
    #[serde(default, deserialize_with = "lenient")]
    tbr: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    protocol: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    audio_channels: Option<u32>,
    #[serde(default, deserialize_with = "lenient")]
    dynamic_range: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    language: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    url: Option<String>,
}

/// A size as yt-dlp gives it: a count of bytes, or nothing known. Wikimedia Commons' transcodes
/// come with a negative estimate (`filesize_approx: -79319`, its bitrate unknown), which made
/// the whole page unreadable ("it gave no video information"): no size then, as for any other
/// that isn't a positive number.
fn size<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(v.and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_f64().filter(|f| *f > 0.0).map(|f| f as u64))
    })
    // No file is that large: a site's odd number, which would break the sums made with it.
    .filter(|n| (1..=1 << 53).contains(n)))
}

/// Whether `title` is only the last part of `page`'s address, which is what yt-dlp calls a video
/// on a site it has no page reader for (#345: on some servers that part is a long hash).
pub fn named_after_address(title: &str, page: &str) -> bool {
    let Some(last) = url::Url::parse(page).ok().and_then(|u| {
        u.path_segments()
            .and_then(|mut p| p.next_back().map(str::to_owned))
    }) else {
        return false;
    };
    let last = percent_encoding::percent_decode_str(&last).decode_utf8_lossy();
    let stem = last.rsplit_once('.').map_or(last.as_ref(), |(s, _)| s);
    !stem.is_empty() && title.trim() == stem
}

/// Parse `yt-dlp -J` output.
pub fn parse(json: &[u8]) -> Option<Video> {
    let mut raw: RawVideo = serde_json::from_slice(json).ok()?;
    // The address of a video's own file: the page is its one format.
    if raw.formats.is_empty() {
        let own = serde_json::from_slice::<RawFormat>(json).ok();
        raw.formats.extend(own.filter(|f| f.url.is_some()));
    }
    let direct = raw.direct == Some(true);
    // yt-dlp: "none" means the stream isn't there; a missing codec is just unknown (plain
    // files on generic sites carry both).
    let has = |c: &Option<String>| c.as_deref() != Some("none");
    // An HLS stream's variants give their bitrate (BANDWIDTH) but no size, though yt-dlp knows
    // the duration: about bitrate × duration (kbit/s × 125 = bytes/s), as IDM shows it. A live
    // stream has no duration, and stays without one. Never for a plain file, whose server says
    // its exact size (`needs_size`, #320).
    let duration = raw
        .duration
        .filter(|d| d.is_finite() && *d > 0.0 && !direct);
    let estimate = |tbr: Option<f64>| {
        let tbr = tbr.filter(|t| t.is_finite() && *t > 0.0)?;
        Some(estimate(duration?, tbr))
    };
    let live = raw.is_live == Some(true) || raw.live_status.as_deref() == Some("is_live");
    Some(Video {
        live,
        chapters: Some(raw.chapters.len()).filter(|n| *n > 1).unwrap_or(0),
        title: raw.title.unwrap_or_else(|| "video".into()),
        duration: raw.duration,
        formats: raw
            .formats
            .into_iter()
            .map(|f| Format {
                video: has(&f.vcodec),
                audio: has(&f.acodec),
                ext: super::types::media_ext(
                    f.ext.unwrap_or_default(),
                    &f.format_id,
                    has(&f.vcodec),
                ),
                id: f.format_id,
                width: f.width,
                height: f.height,
                fps: f.fps,
                size: f.filesize.or(f.filesize_approx).or_else(|| estimate(f.tbr)),
                exact: f.filesize.is_some(),
                tbr: f.tbr,
                hls: f.protocol.as_deref().is_some_and(|p| p.contains("m3u8")),
                channels: f.audio_channels,
                hdr: f
                    .dynamic_range
                    .is_some_and(|d| !d.eq_ignore_ascii_case("sdr")),
                vcodec: f.vcodec.filter(|c| c != "none"),
                acodec: f.acodec.filter(|c| c != "none"),
                language: f.language,
            })
            .collect(),
        subtitles: tracks(raw.subtitles),
        automatic: tracks(raw.automatic_captions),
        language: raw.language,
        direct,
        generic: raw
            .extractor_key
            .as_deref()
            .is_some_and(|k| k.eq_ignore_ascii_case("generic")),
    })
}

/// A page that lists videos (#69): a playlist, a channel, an album; what one look-up says of
/// it. Its videos are listed afterwards, streamed (`crate::playlist`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListPage {
    pub title: String,
    /// How many videos, when the site says (a playlist does, a channel doesn't).
    pub total: Option<u64>,
    /// Whose list it is, when the site says (a channel's name).
    pub channel: Option<String>,
    /// A channel ([`crate::lists::channel`]): its id, and its lists of videos (videos, Shorts,
    /// live streams; those it has). Empty for any other list.
    pub channel_id: Option<String>,
    pub tabs: Vec<Tab>,
}

/// What a page is: one video, or a list of them.
#[derive(Clone, Debug, PartialEq)]
pub enum Looked {
    Video(Video),
    List(ListPage),
}

#[derive(Deserialize)]
struct RawKind {
    #[serde(rename = "_type")]
    kind: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    title: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    playlist_count: Option<u64>,
    #[serde(default, deserialize_with = "lenient")]
    channel: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    uploader: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    channel_id: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    webpage_url: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    entries: Option<Vec<Option<RawList>>>,
}

/// One of a list's entries, only to tell a channel's own lists: each a list within the list,
/// named by the page it is of, or an address still to be read.
#[derive(Deserialize)]
struct RawList {
    url: Option<String>,
    webpage_url: Option<String>,
}

/// The lists of videos a channel's look-up names: its entries when it has several, else the one
/// it was taken to. Empty: not a channel's.
fn channel_tabs(kind: &RawKind) -> Vec<Tab> {
    let tab = |u: &str| {
        reqwest::Url::parse(u)
            .ok()
            .and_then(|u| crate::lists::channel(&u))
            .map(|c| c.tab)
            .filter(|t| *t != Tab::Playlists)
    };
    let mut tabs = Vec::new();
    let entries = kind.entries.iter().flatten().flatten();
    for t in entries.filter_map(|e| tab(e.webpage_url.as_deref().or(e.url.as_deref())?)) {
        if !tabs.contains(&t) {
            tabs.push(t);
        }
    }
    if tabs.is_empty() {
        tabs.extend(kind.webpage_url.as_deref().and_then(tab));
    }
    tabs
}

/// Parse `yt-dlp -J` output: a video, or a list's first page (`_type: playlist`).
pub fn parse_looked(json: &[u8]) -> Option<Looked> {
    let kind: RawKind = serde_json::from_slice(json).ok()?;
    if kind.kind.as_deref() == Some("playlist") {
        let tabs = channel_tabs(&kind);
        return Some(Looked::List(ListPage {
            channel_id: kind.channel_id.clone().filter(|_| !tabs.is_empty()),
            // A channel of several lists says how many lists, not videos.
            total: kind.playlist_count.filter(|_| tabs.is_empty()),
            tabs,
            title: kind
                .title
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "playlist".into()),
            channel: kind
                .channel
                .or(kind.uploader)
                .map(|c| c.trim().to_owned())
                .filter(|c| !c.is_empty()),
        }));
    }
    parse(json).map(Looked::Video)
}
