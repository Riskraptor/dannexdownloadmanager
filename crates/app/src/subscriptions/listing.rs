//! A channel's or playlist's newest entries through the video tools: yt-dlp's flat listing
//! (`--flat-playlist -J`, a few entries, nothing looked up one by one), read into entries.

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use super::model::{Kind, Listed};

/// How long one listing may take (a slow site, a slow network): then it is stopped.
pub const LISTING_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Deserialize)]
struct Raw {
    #[serde(rename = "_type")]
    kind: Option<String>,
    id: Option<String>,
    title: Option<String>,
    channel: Option<String>,
    uploader: Option<String>,
    channel_id: Option<String>,
    #[serde(default)]
    entries: Vec<RawEntry>,
}

#[derive(Deserialize)]
struct RawEntry {
    #[serde(rename = "_type")]
    kind: Option<String>,
    ie_key: Option<String>,
    id: Option<String>,
    url: Option<String>,
    webpage_url: Option<String>,
    title: Option<String>,
    duration: Option<f64>,
    timestamp: Option<f64>,
    release_timestamp: Option<f64>,
    upload_date: Option<String>,
    live_status: Option<String>,
    availability: Option<String>,
}

/// What a listing found: the list's title, the channel's id when it is a YouTube channel's,
/// and its entries in its order.
#[derive(Debug, Default, PartialEq)]
pub struct Found {
    pub title: Option<String>,
    pub channel_id: Option<String>,
    pub entries: Vec<Listed>,
}

/// Titles YouTube gives the entries it won't show.
const GONE: [&str; 3] = ["[Private video]", "[Deleted video]", "[Unavailable video]"];

/// yt-dlp's `-J` of a flat listing, read. Entries that are lists themselves (a channel's tabs),
/// private or deleted ones, and those without a web address are left out.
pub fn parse(json: &[u8]) -> Result<Found, String> {
    let raw: Raw = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    let mut out = Found {
        title: raw
            .channel
            .or(raw.uploader)
            .or(raw.title)
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty()),
        channel_id: raw
            .channel_id
            .or_else(|| raw.id.clone().filter(|i| super::source::is_channel_id(i)))
            .filter(|i| super::source::is_channel_id(i)),
        entries: Vec::new(),
    };
    // A single video (an address that wasn't a list): no entries to follow.
    if raw.kind.as_deref().is_some_and(|k| k != "playlist") && raw.entries.is_empty() {
        return Err("not a list of videos".into());
    }
    for e in raw.entries {
        if e.kind.as_deref() == Some("playlist") {
            continue;
        }
        let ie = e.ie_key.as_deref().unwrap_or("").to_ascii_lowercase();
        let url = e
            .webpage_url
            .or(e.url)
            .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
            .or_else(|| {
                (ie == "youtube")
                    .then(|| {
                        e.id.as_ref()
                            .map(|i| format!("https://www.youtube.com/watch?v={i}"))
                    })
                    .flatten()
            });
        let Some(url) = url else { continue };
        // A list given as an entry (a channel's tab): not a video.
        if ie == "youtubetab" {
            continue;
        }
        let title = e
            .title
            .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| e.id.clone().unwrap_or_else(|| url.clone()));
        if GONE.contains(&title.as_str())
            || matches!(
                e.availability.as_deref(),
                Some("private" | "premium_only" | "subscriber_only" | "needs_auth")
            )
        {
            continue;
        }
        let key = match (&e.id, ie.is_empty()) {
            (Some(id), false) => format!("{ie}:{id}"),
            _ => url.clone(),
        };
        let date = e
            .timestamp
            .or(e.release_timestamp)
            .map(|t| t as i64)
            .or_else(|| {
                let d = e.upload_date.as_deref()?;
                chrono::NaiveDate::parse_from_str(d, "%Y%m%d")
                    .ok()?
                    .and_hms_opt(0, 0, 0)
                    .map(|t| t.and_utc().timestamp())
            });
        out.entries.push(Listed {
            key,
            title,
            url,
            kind: Kind::Video,
            date,
            duration: e.duration.filter(|d| d.is_finite() && *d >= 0.0),
            upcoming: matches!(e.live_status.as_deref(), Some("is_upcoming" | "is_live")),
            ..Default::default()
        });
    }
    Ok(out)
}

/// List `url`'s entries `items` (yt-dlp's `--playlist-items`: `1:15`, `1:15,-15:`) with
/// `exe`, flat; `extra` added (a site's own arguments). Waits for yt-dlp: for a thread of its
/// own. Ended at `stop` or after [`LISTING_TIMEOUT`].
pub fn run(
    exe: &Path,
    url: &str,
    items: &str,
    extra: &[String],
    stop: Option<&std::sync::atomic::AtomicBool>,
) -> Result<Vec<u8>, mdm_tools::proc::ProcError> {
    let mut args: Vec<String> = [
        "-J",
        "--flat-playlist",
        "--playlist-items",
        items,
        "--no-warnings",
    ]
    .map(String::from)
    .to_vec();
    args.extend_from_slice(extra);
    let cmd = mdm_tools::proc::ytdlp(exe, &[], &args, url)?;
    mdm_tools::proc::output_until(cmd, "yt-dlp", LISTING_TIMEOUT, stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_channels_flat_listing() {
        let json = br#"{"_type": "playlist", "id": "UCz75RVbH8q2jdeV5ng9uKRw", "title": "Blender Studio - Videos",
          "channel": "Blender Studio", "channel_id": "UCz75RVbH8q2jdeV5ng9uKRw",
          "entries": [
            {"_type": "url", "ie_key": "Youtube", "id": "aaa", "url": "https://www.youtube.com/watch?v=aaa",
             "title": "Newest  film", "duration": 600, "timestamp": 1795186800, "live_status": "not_live"},
            {"_type": "url", "ie_key": "Youtube", "id": "bbb", "url": "https://www.youtube.com/watch?v=bbb",
             "title": "Live now", "live_status": "is_live"},
            {"_type": "url", "ie_key": "Youtube", "id": "ccc", "url": "https://www.youtube.com/watch?v=ccc",
             "title": "[Private video]"},
            {"_type": "url", "ie_key": "Youtube", "id": "ddd", "title": "No address", "upload_date": "20261101"},
            {"_type": "url", "ie_key": "YoutubeTab", "url": "https://www.youtube.com/@x/shorts", "title": "Shorts"},
            {"_type": "playlist", "title": "A list"}
          ]}"#;
        let f = parse(json).unwrap();
        assert_eq!(f.title.as_deref(), Some("Blender Studio"));
        assert_eq!(f.channel_id.as_deref(), Some("UCz75RVbH8q2jdeV5ng9uKRw"));
        let keys: Vec<&str> = f.entries.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["youtube:aaa", "youtube:bbb", "youtube:ddd"]);
        let a = &f.entries[0];
        assert_eq!(
            (a.title.as_str(), a.date, a.duration),
            ("Newest film", Some(1_795_186_800), Some(600.0))
        );
        assert!(!a.upcoming && f.entries[1].upcoming);
        assert_eq!(f.entries[2].url, "https://www.youtube.com/watch?v=ddd");
        assert!(f.entries[2].date.is_some());
        // Another site, its ids by its extractor.
        let vimeo = br#"{"_type": "playlist", "title": "Studio", "entries": [
            {"_type": "url", "ie_key": "Vimeo", "id": "123", "url": "https://vimeo.com/123", "title": "One"}]}"#;
        let f = parse(vimeo).unwrap();
        assert_eq!(
            (f.entries[0].key.as_str(), f.channel_id),
            ("vimeo:123", None)
        );
        assert!(parse(br#"{"_type": "video", "id": "x", "title": "One video"}"#).is_err());
        assert!(parse(b"not json").is_err());
    }
}
