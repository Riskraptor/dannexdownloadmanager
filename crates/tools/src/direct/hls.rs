//! An HLS stream read: a master playlist's variants and sound renditions, or a media playlist
//! alone (one quality); the first variant's playlist read for the length, whether it is still
//! being recorded, and what its pieces are (fMP4 when it names an init section, else MPEG-TS).

use super::*;

/// The codecs a CODECS list names: (picture, sound), None when it names none DDM knows.
pub(crate) fn codecs(list: &str) -> Option<(bool, bool)> {
    let (mut video, mut audio) = (false, false);
    for c in list.split(',').map(|c| c.trim().to_ascii_lowercase()) {
        let base = c.split('.').next().unwrap_or("");
        if [
            "avc1", "avc2", "avc3", "avc4", "hvc1", "hev1", "dvh1", "dvhe", "vp08", "vp8", "vp09",
            "vp9", "av01", "mp4v", "theora",
        ]
        .contains(&base)
        {
            video = true;
        } else if [
            "mp4a", "ac-3", "ec-3", "eac3", "opus", "flac", "mp3", "vorbis", "alac", "aac",
        ]
        .contains(&base)
        {
            audio = true;
        }
    }
    (video || audio).then_some((video, audio))
}

/// A key's METHOD DDM can't decrypt (SAMPLE-AES, a DRM's): the stream is protected.
fn protected(lines: &[&str]) -> bool {
    lines.iter().any(|l| {
        (l.starts_with("#EXT-X-KEY:") || l.starts_with("#EXT-X-SESSION-KEY:"))
            && !matches!(
                crate::pieces::attributes(&l[l.find(':').map_or(0, |i| i + 1)..])
                    .get("METHOD")
                    .map(String::as_str),
                Some("NONE" | "AES-128") | None
            )
    })
}

/// A media playlist's facts: its length (the pieces' durations), whether it ended (`ENDLIST`: a
/// whole video, not a live one), and the type its pieces make.
struct Media {
    duration: f64,
    ended: bool,
    fmp4: bool,
}

fn media(text: &str) -> Media {
    let mut duration = 0.0;
    for l in text.lines().map(str::trim) {
        if let Some(rest) = l.strip_prefix("#EXTINF:")
            && let Ok(s) = rest.split(',').next().unwrap_or("").trim().parse::<f64>()
            && s.is_finite()
            && s > 0.0
        {
            duration += s;
        }
    }
    Media {
        duration,
        ended: text.contains("#EXT-X-ENDLIST"),
        fmp4: text.contains("#EXT-X-MAP:"),
    }
}

/// The HLS stream whose playlist `text` came from `at` (asked for at `own`).
pub(super) async fn read(
    at: &Url,
    text: &str,
    own: &Url,
    asked: &Asked,
    opts: &mdm_engine::Options,
) -> Result<Read, Unread> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    if protected(&lines) {
        return Err(Unread::Protected);
    }
    let title = title_of(at);
    // A media playlist alone: one quality.
    if !text.contains("#EXT-X-STREAM-INF") {
        let m = media(text);
        if !text.contains("#EXTINF") {
            return Err(Unread::NotOne);
        }
        if !m.ended {
            return Err(Unread::Live);
        }
        let ext = if m.fmp4 { "mp4" } else { "ts" };
        return Ok(Read {
            manifest: at.clone(),
            kind: Kind::Hls,
            title,
            duration: Some(m.duration).filter(|d| *d > 0.0),
            formats: vec![DFormat {
                id: "hls".into(),
                width: None,
                height: None,
                fps: None,
                tbr: None,
                video: true,
                audio: true,
                ext: ext.into(),
                size: None,
                group: None,
                language: None,
                default: true,
                source: Source::Playlist(at.clone()),
                listed: crate::pieces::hls(text, at, None, None).ok(),
            }],
            captions: Vec::new(),
        });
    }
    let join = |u: &str| {
        at.join(u)
            .ok()
            .filter(|u| matches!(u.scheme(), "http" | "https"))
    };
    let captions = captions::of_hls(&lines, at);
    let mut sounds: Vec<DFormat> = Vec::new();
    // Each group's renditions: whether its first one has a playlist of its own.
    let mut own_playlist: std::collections::HashMap<String, bool> = Default::default();
    for l in lines.iter().filter(|l| l.starts_with("#EXT-X-MEDIA:")) {
        let a = crate::pieces::attributes(&l["#EXT-X-MEDIA:".len()..]);
        if a.get("TYPE").map(String::as_str) != Some("AUDIO") {
            continue;
        }
        let group = a.get("GROUP-ID").cloned().unwrap_or_default();
        let uri = a.get("URI").and_then(|u| join(u));
        own_playlist.entry(group.clone()).or_insert(uri.is_some());
        let Some(uri) = uri else { continue };
        let name = a.get("NAME").cloned().unwrap_or_default();
        sounds.push(DFormat {
            id: id_of(&format!("audio-{group}-{name}")),
            width: None,
            height: None,
            fps: None,
            tbr: None,
            video: false,
            audio: true,
            ext: String::new(),
            size: None,
            group: Some(group),
            language: a.get("LANGUAGE").cloned(),
            default: a
                .get("DEFAULT")
                .is_some_and(|d| d.eq_ignore_ascii_case("YES")),
            source: Source::Playlist(uri),
            listed: None,
        });
    }
    let mut pictures: Vec<DFormat> = Vec::new();
    let mut inf: Option<std::collections::HashMap<String, String>> = None;
    for l in &lines {
        if let Some(rest) = l.strip_prefix("#EXT-X-STREAM-INF:") {
            inf = Some(crate::pieces::attributes(rest));
            continue;
        }
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let Some(a) = inf.take() else { continue };
        let Some(uri) = join(l) else { continue };
        let rate = a
            .get("AVERAGE-BANDWIDTH")
            .or_else(|| a.get("BANDWIDTH"))
            .and_then(|b| b.parse::<f64>().ok())
            .filter(|b| *b > 0.0)
            .map(|b| b / 1000.0);
        let (width, height) = a
            .get("RESOLUTION")
            .and_then(|r| r.split_once(['x', 'X']))
            .and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?)))
            .unzip();
        let fps = a
            .get("FRAME-RATE")
            .and_then(|f| f.parse::<f64>().ok())
            .filter(|f| *f > 0.0);
        let kinds = a.get("CODECS").and_then(|c| codecs(c));
        let group = a.get("AUDIO").cloned();
        let (video, mut audio) = kinds.unwrap_or((true, true));
        // Its sound in another playlist: the variant has none of its own.
        if video
            && group
                .as_ref()
                .is_some_and(|g| own_playlist.get(g) == Some(&true))
        {
            audio = false;
        }
        if !video && !audio {
            continue;
        }
        let id = match (height, rate) {
            (Some(h), _) => format!("hls-{h}p"),
            (None, Some(t)) => format!("hls-{}k", t.round()),
            (None, None) => "hls".into(),
        };
        pictures.push(DFormat {
            id,
            width,
            height,
            fps,
            tbr: rate,
            video,
            audio,
            ext: String::new(),
            size: None,
            group,
            language: None,
            default: false,
            source: Source::Playlist(uri),
            listed: None,
        });
    }
    if pictures.is_empty() && sounds.is_empty() {
        return Err(Unread::NotOne);
    }
    // The first picture's playlist (else the first sound's): the length, live or not, the type.
    let first = pictures
        .first()
        .or(sounds.first())
        .map(|f| f.source.clone());
    let Some(Source::Playlist(first)) = first else {
        return Err(Unread::NotOne);
    };
    let (first_at, text) = fetch::text(&first, own, asked, opts)
        .await
        .map_err(Unread::Refused)?;
    let first_listed = crate::pieces::hls(&text, &first_at, None, None).ok();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    if protected(&lines) {
        return Err(Unread::Protected);
    }
    let m = media(&text);
    if !m.ended {
        return Err(Unread::Live);
    }
    let duration = Some(m.duration).filter(|d| *d > 0.0);
    for f in &mut pictures {
        f.ext = if m.fmp4 { "mp4" } else { "ts" }.into();
        f.size = estimate(duration, f.tbr);
    }
    for f in &mut sounds {
        f.ext = if m.fmp4 { "m4a" } else { "aac" }.into();
    }
    // The playlist read: its pieces kept for the format's first run.
    for f in pictures.iter_mut().chain(sounds.iter_mut()) {
        if f.source == Source::Playlist(first.clone()) {
            f.listed = first_listed.clone();
        }
    }
    // Worst first, as yt-dlp lists them (the choices take the last of a height as its best).
    pictures.sort_by(|a, b| {
        (a.height, a.tbr.unwrap_or(0.0))
            .partial_cmp(&(b.height, b.tbr.unwrap_or(0.0)))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    // The default sound last: the best, as the choices take it.
    sounds.sort_by_key(|s| s.default);
    let mut formats = sounds;
    formats.extend(pictures);
    unique(&mut formats);
    Ok(Read {
        manifest: at.clone(),
        kind: Kind::Hls,
        title,
        duration,
        formats,
        captions,
    })
}
