//! The choices a page offers, best first, and the format selectors they ask yt-dlp for: merged or
//! not, a file before a stream of pieces, stereo first.

use super::*;

/// Whether choice `c` of video `v` (choices made with `merge`) takes its picture and its sound
/// as two streams, which ffmpeg joins: a resolution whose best picture, the one taken, has no
/// sound of its own. The browser's quality menu says so on its row.
pub fn joins(v: &Video, c: &Choice, merge: bool) -> bool {
    let Some(h) = c
        .selector
        .strip_prefix("bv*[height=")
        .and_then(|r| r.split(']').next())
        .and_then(|h| h.parse::<u32>().ok())
    else {
        return false;
    };
    merge
        && v.formats.iter().any(|f| f.audio && !f.video)
        && picked(&v.formats, |f| f.video && f.height == Some(h)).is_some_and(|f| !f.audio)
}

/// Would merging (ffmpeg) bring a better video than the ones already carrying their sound (#351)?
/// YouTube's only such format is 360p, and without a JavaScript runtime yt-dlp often has none:
/// the list then holds the sound alone, so the window must say why.
pub fn needs_merging(v: &Video) -> bool {
    let best = |merging: bool| {
        v.formats
            .iter()
            .filter(|f| f.video && (merging || f.audio))
            .filter_map(|f| f.height)
            .max()
    };
    best(true) > best(false)
}

/// What [`files_first`] adds to a pick: the formats that come as a file, not as HLS pieces.
const FILE: &str = "[protocol!*=m3u8]";

/// `selector` with each of its "best" picks (`ba`, `b[height=720]`, a merge's picture:
/// `bv*[height=1080]+ba`) tried first among the formats that come as a file ([`FILE`]), then
/// as it was: a site with HLS alone still gets its video. Every download's selector goes
/// through it on its way to yt-dlp (video/supervise.rs), the saved ones of older versions too:
/// - an HLS stream comes as thousands of small pieces, each a request of its own, where a file
///   comes as one, over several connections at once. On YouTube it is the larger too: its 1080p
///   "Premium" and H.264 HLS formats (616, 270) are two to three times the size of its 1080p
///   files (399, 248, 137), and yt-dlp's own order takes them first (onehack.st, 2026-12-03: a
///   1080p video three to four times slower than IDM, a larger file, and a failure at its end);
/// - without ffmpeg (#569), HLS pieces are joined as they come: YouTube's HLS sound is then raw
///   AAC under an `.mp4` name, which no player opens as one.
///
/// A merge's sound is left as it is (on YouTube `ba` is a file anyway, and a site whose sound
/// is HLS alone still merges), and so are a format named by its ID (the one asked for) and a
/// pick that chooses its protocol already.
pub fn files_first(selector: &str) -> String {
    const BEST: [&str; 10] = [
        "b",
        "ba",
        "bv",
        "b*",
        "ba*",
        "bv*",
        "best",
        "bestaudio",
        "bestvideo",
        "best*",
    ];
    selector
        .split('/')
        .flat_map(|alt| {
            let (pick, sound) = match alt.split_once('+') {
                Some((pick, sound)) => (pick, Some(sound)),
                None => (alt, None),
            };
            let base = pick.split('[').next().unwrap_or(pick).trim();
            if BEST.contains(&base) && !pick.contains("protocol") {
                let first = match sound {
                    Some(sound) => format!("{pick}{FILE}+{sound}"),
                    None => format!("{pick}{FILE}"),
                };
                vec![first, alt.to_owned()]
            } else {
                vec![alt.to_owned()]
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// A sound most people's speakers play, and the smaller one: two channels at most, or a count
/// the site doesn't give (yt-dlp's `audio_channels`, `?`: unknown passes). yt-dlp's own order
/// takes the most channels first, and YouTube's 5.1 tracks are two to three times the size of
/// its stereo ones (about 27 MB for ten minutes, at any resolution, even 144p), which the
/// page's own quality rows don't count on either.
const STEREO: &str = "[audio_channels<=?2]";

/// Whether `f` is a sound [`STEREO`] lets through.
fn stereo(f: &Format) -> bool {
    f.channels.is_none_or(|c| c <= 2)
}

/// `selector` with each of its best sounds (`ba`, `bestaudio` with their filters, alone or in a
/// merge: `bv*+ba`) tried in stereo first ([`STEREO`]), then as it was: a site whose sound is
/// 5.1 alone still gets it. Every download's selector goes through it on its way to yt-dlp
/// (video/supervise.rs), the saved ones of older versions too.
pub fn stereo_first(selector: &str) -> String {
    selector
        .split('/')
        .flat_map(|alt| {
            let (video, audio) = match alt.rsplit_once('+') {
                Some((video, audio)) => (Some(video), audio),
                None => (None, alt),
            };
            let base = audio.split('[').next().unwrap_or(audio).trim();
            if matches!(base, "ba" | "bestaudio") && !audio.contains("audio_channels") {
                let first = match video {
                    Some(video) => format!("{video}+{audio}{STEREO}"),
                    None => format!("{audio}{STEREO}"),
                };
                vec![first, alt.to_owned()]
            } else {
                vec![alt.to_owned()]
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// The format yt-dlp's "best" of those `wanted` takes (`b`, `bv*`, `ba` with their filters):
/// the last of them in its list, which it gives worst first, sorted by its own preferences (the
/// site's, the resolution, the frame rate, the codecs, the size…: on YouTube a 1080p AV1 or VP9
/// before the larger H.264, its "Premium" HLS format before them all), first among those that
/// come as a file, as the download's selector asks ([`files_first`]).
fn picked(formats: &[Format], wanted: impl Fn(&Format) -> bool) -> Option<&Format> {
    let last = |ok: &dyn Fn(&Format) -> bool| formats.iter().rev().find(|f| wanted(f) && ok(f));
    last(&|f| !f.hls).or_else(|| last(&|_| true))
}

/// The choices, best first: each resolution (merged with the best audio when ffmpeg is there,
/// else only formats that carry both), then audio only. Each choice's size is that of the
/// formats yt-dlp downloads for its selector ([`picked`]): the largest format of a height stood
/// for it before, and on YouTube that was often another codec's, so the size the menu showed
/// was not the one that came (#2).
pub fn choices(v: &Video, can_merge: bool) -> Vec<Choice> {
    let mut heights: Vec<u32> = v
        .formats
        .iter()
        .filter(|f| f.video && (can_merge || f.audio))
        .filter_map(|f| f.height)
        .collect();
    heights.sort_unstable_by(|a, b| b.cmp(a));
    heights.dedup();
    // `ba`, the best sound alone, in the order the download's selector tries it: a file first
    // ([`files_first`]), each in stereo first ([`stereo_first`]).
    let sound = |f: &Format| f.audio && !f.video;
    let last = |ok: &dyn Fn(&Format) -> bool| v.formats.iter().rev().find(|f| ok(f));
    let best_audio = last(&|f| sound(f) && !f.hls && stereo(f))
        .or_else(|| last(&|f| sound(f) && !f.hls))
        .or_else(|| last(&|f| sound(f) && stereo(f)))
        .or_else(|| last(&sound));
    // A merge's sound (`+ba`): in stereo first, whatever its protocol.
    let merged_audio = last(&|f| sound(f) && stereo(f)).or_else(|| last(&sound));
    let mut out: Vec<Choice> = heights
        .into_iter()
        .map(|h| {
            // `bv*[height=h]` (with ffmpeg) or `b[height=h]`: the format of that height yt-dlp
            // takes stands for its size and its frame rate.
            let best = picked(&v.formats, |f| {
                f.video && f.height == Some(h) && (can_merge || f.audio)
            });
            let fps = best
                .and_then(|f| f.fps)
                .filter(|fps| *fps > 31.0)
                .map(|fps| format!(" {}fps", fps.round()))
                .unwrap_or_default();
            let (selector, ext, size, approx) = if can_merge {
                // `+ba` only when the video has no sound of its own (yt-dlp drops a second one).
                let audio = best.filter(|f| !f.audio).and(merged_audio);
                let approx = best.is_some_and(|f| !f.exact)
                    || audio.is_some_and(|a| !a.exact || a.size.is_none());
                (
                    format!("bv*[height={h}]+ba/b[height={h}]"),
                    "mp4".to_owned(),
                    best.and_then(|f| f.size)
                        .map(|s| s + audio.and_then(|a| a.size).unwrap_or(0)),
                    approx,
                )
            } else {
                (
                    format!("b[height={h}]"),
                    best.map(|f| f.ext.clone()).unwrap_or_else(|| "mp4".into()),
                    best.and_then(|f| f.size),
                    best.is_some_and(|f| !f.exact),
                )
            };
            Choice {
                label: format!("{}p{fps} {}", h, ext.to_uppercase()),
                selector,
                ext,
                size,
                approx,
            }
        })
        .collect();
    // Files whose resolution isn't known (generic sites, a stream's variants with a bitrate
    // only): offered by type, and by bitrate when there are several, best first. Audio
    // containers, and streams with no video codec named, aren't videos.
    let mut plain: Vec<&Format> = v
        .formats
        .iter()
        .filter(|f| f.video && f.audio && f.height.is_none() && !audio_container(&f.ext))
        .collect();
    plain.sort_by(|a, b| b.tbr.unwrap_or(0.0).total_cmp(&a.tbr.unwrap_or(0.0)));
    let several = plain.len() > 1;
    let mut labels = std::collections::HashSet::new();
    for f in plain {
        let label = match f.tbr.filter(|_| several) {
            Some(kbps) => format!("{} {} kbps", f.ext.to_uppercase(), kbps.round()),
            None => f.ext.to_uppercase(),
        };
        // Twins (the same type and rate under two IDs) once.
        if !labels.insert(label.clone()) {
            continue;
        }
        out.push(Choice {
            label,
            selector: f.id.clone(),
            ext: f.ext.clone(),
            size: f.size,
            approx: !f.exact,
        });
    }
    if let Some(a) = best_audio {
        out.push(Choice {
            // The app shows it in its language (videodlg::choice_label): the site's own file,
            // not converted (#70).
            label: format!("{AUDIO_ORIGINAL} {}", a.ext.to_uppercase()),
            selector: "ba".into(),
            ext: a.ext.clone(),
            size: a.size,
            approx: !a.exact,
        });
    }
    // MP3, converted by ffmpeg from the best sound (#32): its best variable bitrate, then each
    // constant one. Sizes from the duration (a variable one's is about 245 kbit/s).
    let has_audio = v.formats.iter().any(|f| f.audio);
    if can_merge && has_audio {
        let size = |kbps: u32| v.duration.map(|s| (s * f64::from(kbps) * 125.0) as u64);
        out.push(Choice {
            label: format!("{AUDIO_ONLY} MP3 VBR"),
            selector: format!("{MP3}0"),
            ext: "mp3".into(),
            size: size(245),
            approx: true,
        });
        for kbps in MP3_RATES {
            out.push(Choice {
                label: format!("{AUDIO_ONLY} MP3 {kbps} kbps"),
                selector: format!("{MP3}{kbps}"),
                ext: "mp3".into(),
                size: size(kbps),
                approx: true,
            });
        }
        // Opus (#70): about the size of the best sound when that is Opus already (it is only
        // moved into an .opus file), else of a 160 kbit/s encoding.
        let opus_size = best_audio
            .filter(|a| a.ext.eq_ignore_ascii_case("webm") || a.ext.eq_ignore_ascii_case("opus"))
            .and_then(|a| a.size)
            .or_else(|| size(160));
        out.push(Choice {
            label: format!("{AUDIO_ONLY} OPUS"),
            selector: OPUS.into(),
            ext: "opus".into(),
            size: opus_size,
            approx: true,
        });
        // FLAC (#70): lossless from a lossy source, about 900 kbit/s for 48 kHz stereo.
        out.push(Choice {
            label: format!("{AUDIO_ONLY} FLAC"),
            selector: FLAC.into(),
            ext: "flac".into(),
            size: size(900),
            approx: true,
        });
    }
    out
}
