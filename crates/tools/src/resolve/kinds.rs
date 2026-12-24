//! What tells the pictures and the sounds a page offers at one size apart: the codec, HDR, the
//! frame rate, the language spoken. The short list of qualities ([`choices`]) takes the site's
//! best of each size and says none of it; here are the one for televisions and older phones, and
//! the rest for those who ask.

use super::*;

/// The label of [`compatible`]'s choice starts with this (the app translates it).
pub const COMPATIBLE: &str = "Most compatible";
/// The label of the picture without its sound starts with this (the app translates it).
pub const PICTURE_ONLY: &str = "Without sound";
/// The label of the choice of a video's subtitles alone (the app translates it).
pub const SUBTITLES_ONLY: &str = "Subtitles only";
/// That choice's selector.
const SUBTITLES: &str = "subs:";
/// Before a selector: the stream kept as its site sends it, in MPEG-TS, not put in an MP4.
const AS_SENT: &str = "ts:";
/// Before a selector: the file made an MKV, which holds any codec, sounds and subtitles as they
/// are.
const IN_MKV: &str = "mkv:";
/// The tallest picture the players [`compatible`] is for show.
const COMPATIBLE_HEIGHT: u32 = 1080;
/// Frames a second above which a video is said to be fast ("60fps").
const FAST: f64 = 31.0;

/// The file a choice makes besides the usual MP4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    /// The MPEG-TS its site sends.
    Sent,
    Mkv,
}

/// A choice's selector as the formats are asked for, and the file it is to make when that isn't
/// the usual one.
pub fn file_of(selector: &str) -> (&str, Option<File>) {
    if let Some(s) = selector.strip_prefix(AS_SENT) {
        (s, Some(File::Sent))
    } else if let Some(s) = selector.strip_prefix(IN_MKV) {
        (s, Some(File::Mkv))
    } else {
        (selector, None)
    }
}

/// Whether choice `selector` takes the subtitles alone, no picture and no sound.
pub fn subtitles_alone(selector: &str) -> bool {
    selector == SUBTITLES
}

/// What a picture is coded as, as people know it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Codec {
    Avc,
    Hevc,
    Vp9,
    Av1,
}

impl Codec {
    fn of(vcodec: &str) -> Option<Codec> {
        Some(match family(vcodec).to_ascii_lowercase().as_str() {
            "avc1" | "avc3" | "avc" | "h264" => Codec::Avc,
            "hev1" | "hvc1" | "hevc" | "h265" => Codec::Hevc,
            "vp9" | "vp09" => Codec::Vp9,
            "av01" | "av1" => Codec::Av1,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Codec::Avc => "H.264",
            Codec::Hevc => "HEVC",
            Codec::Vp9 => "VP9",
            Codec::Av1 => "AV1",
        }
    }
}

/// A codec's name without its profile (`avc1.640028`: `avc1`), which is what a selector asks for.
fn family(codec: &str) -> &str {
    codec.split('.').next().unwrap_or(codec)
}

fn codec(f: &Format) -> Option<Codec> {
    f.vcodec.as_deref().and_then(Codec::of)
}

fn fast(f: &Format) -> bool {
    f.fps.is_some_and(|r| r > FAST)
}

/// AAC, the sound every player of MP4s plays.
fn aac(f: &Format) -> bool {
    let name = f.acodec.as_deref().map(family).unwrap_or("");
    f.audio && matches!(name.to_ascii_lowercase().as_str(), "mp4a" | "aac")
}

/// The choice of a picture `height` lines high with `filters`, its sound with `sound_filters`:
/// `best` the format the selector takes for the picture, `audio` the one for its sound when that
/// comes apart. With ffmpeg (`merge`) the two are joined, else it carries both.
pub(super) fn of_height(
    height: u32,
    filters: &str,
    sound_filters: &str,
    label: &str,
    best: Option<&Format>,
    audio: Option<&Format>,
    merge: bool,
) -> Choice {
    if !merge {
        let ext = best.map_or_else(|| "mp4".to_owned(), |f| f.ext.clone());
        return Choice {
            label: format!("{label} {}", ext.to_uppercase()),
            selector: format!("b[height={height}]{filters}{sound_filters}"),
            ext,
            size: best.and_then(|f| f.size),
            approx: best.is_some_and(|f| !f.exact),
        };
    }
    // `+ba` only when the picture has no sound of its own (yt-dlp drops a second one).
    let audio = best.filter(|f| !f.audio).and(audio);
    Choice {
        label: format!("{label} MP4"),
        selector: format!(
            "bv*[height={height}]{filters}+ba{sound_filters}/b[height={height}]{filters}{sound_filters}"
        ),
        ext: "mp4".to_owned(),
        size: best
            .and_then(|f| f.size)
            .map(|s| s + audio.and_then(|a| a.size).unwrap_or(0)),
        approx: best.is_some_and(|f| !f.exact)
            || audio.is_some_and(|a| !a.exact || a.size.is_none()),
    }
}

/// The frame rate as a label says it, when it is worth saying.
pub(super) fn rate(f: Option<&Format>) -> String {
    f.and_then(|f| f.fps)
        .filter(|r| *r > FAST)
        .map(|r| format!(" {}fps", r.round()))
        .unwrap_or_default()
}

/// The choice that plays where the others may not, on televisions and older phones: an H.264
/// picture of 1080 lines at most with AAC sound. None when the page has none, or when its best
/// quality is that already.
pub fn compatible(v: &Video, merge: bool) -> Option<Choice> {
    let sound = merge
        .then(|| picked(&v.formats, |f| !f.video && aac(f) && stereo(f)))
        .flatten()
        .or_else(|| picked(&v.formats, |f| merge && !f.video && aac(f)));
    let plays = |f: &Format| {
        codec(f) == Some(Codec::Avc) && !f.hdr && (aac(f) || !f.audio && sound.is_some())
    };
    let height = v
        .formats
        .iter()
        .filter(|f| plays(f) && f.lines().is_some_and(|l| l <= COMPATIBLE_HEIGHT))
        .filter_map(|f| f.height)
        .max()?;
    let best = picked(&v.formats, |f| plays(f) && f.height == Some(height))?;
    // The best quality's own picture and sound.
    let usable = v.formats.iter().filter(|f| f.video && (merge || f.audio));
    if usable.filter_map(|f| f.height).max() == Some(height) {
        let first = picked(&v.formats, |f| {
            f.video && f.height == Some(height) && (merge || f.audio)
        });
        let own = picked(&v.formats, |f| f.audio && !f.video);
        if first.is_some_and(|f| f.id == best.id && (f.audio || own.is_some_and(aac))) {
            return None;
        }
    }
    let picture = format!("[vcodec^={}]", family(best.vcodec.as_deref()?));
    let heard = sound.filter(|_| !best.audio).unwrap_or(best);
    let with = format!("[acodec^={}]", family(heard.acodec.as_deref()?));
    Some(of_height(
        height,
        &picture,
        &with,
        &format!("{COMPATIBLE} {}p", called(v, height)),
        Some(best),
        sound,
        merge,
    ))
}

/// Every kind of picture the page offers, the largest first and at each size the site's best
/// first: its codec, HDR and frame rate said ("1080p 60fps HDR AV1 MP4") and asked for. After them
/// the largest in an MKV and, where the sound comes apart, without it (nothing of these when
/// [`choices`] leaves none of them out); last, the subtitles alone.
pub fn more(v: &Video, merge: bool) -> Vec<Choice> {
    let usable = |f: &Format| f.video && (merge || f.audio) && f.height.is_some();
    let mut heights: Vec<u32> = v
        .formats
        .iter()
        .filter(|f| usable(f))
        .filter_map(|f| f.height)
        .collect();
    heights.sort_unstable_by(|a, b| b.cmp(a));
    heights.dedup();
    let sound = |f: &Format| f.audio && !f.video;
    let audio = v
        .formats
        .iter()
        .rev()
        .find(|f| sound(f) && stereo(f))
        .or_else(|| v.formats.iter().rev().find(|f| sound(f)));
    let mut out = Vec::new();
    // An MKV is for what goes into the file beside the picture.
    let mut left_out = merge && (sounds(v).len() > 1 || !v.subtitles.is_empty());
    for &h in &heights {
        let p = called(v, h);
        let here: Vec<&Format> = v
            .formats
            .iter()
            .filter(|f| usable(f) && f.height == Some(h))
            .collect();
        let mut seen = Vec::new();
        for f in here.iter().rev() {
            let Some(c) = codec(f) else { continue };
            let kind = (c, f.hdr, fast(f));
            if seen.contains(&kind) {
                continue;
            }
            seen.push(kind);
            let name = family(f.vcodec.as_deref().unwrap_or(""));
            let like = |x: &Format| x.vcodec.as_deref().map(family) == Some(name);
            let mut filters = format!("[vcodec^={name}]");
            // Only what tells it from another of its codec: a site may not say the rest.
            if here.iter().any(|x| like(x) && x.hdr != f.hdr) {
                filters.push_str(if f.hdr {
                    "[dynamic_range!=SDR]"
                } else {
                    "[dynamic_range=?SDR]"
                });
            }
            if here.iter().any(|x| like(x) && fast(x) != fast(f)) {
                filters.push_str(if fast(f) { "[fps>31]" } else { "[fps<=?31]" });
            }
            let best = picked(&v.formats, |x| {
                usable(x) && x.height == Some(h) && like(x) && x.hdr == f.hdr && fast(x) == fast(f)
            });
            let hdr = if f.hdr { " HDR" } else { "" };
            let label = format!("{p}p{}{hdr} {}", rate(best), c.name());
            out.push(of_height(h, &filters, "", &label, best, audio, merge));
        }
        left_out |= seen.len() > 1;
        // A stream in pieces whose sound is in it: the MPEG-TS it comes as, beside the MP4.
        let stream = |x: &Format| usable(x) && x.height == Some(h) && x.hls && x.audio;
        if merge && let Some(best) = picked(&v.formats, stream) {
            left_out = true;
            out.push(Choice {
                label: format!("{p}p{} TS", rate(Some(best))),
                selector: format!("{AS_SENT}b[height={h}][protocol^=m3u8]"),
                ext: "ts".into(),
                size: best.size,
                approx: !best.exact,
            });
        }
    }
    let words = (!v.subtitles.is_empty() || !v.automatic.is_empty()).then(|| Choice {
        label: SUBTITLES_ONLY.to_owned(),
        selector: SUBTITLES.to_owned(),
        ext: "srt".into(),
        size: None,
        approx: false,
    });
    if !left_out {
        return words.into_iter().collect();
    }
    let Some(&h) = heights.first() else {
        return out;
    };
    let p = called(v, h);
    let best = picked(&v.formats, |f| usable(f) && f.height == Some(h));
    if merge {
        let mut mkv = of_height(h, "", "", &format!("{p}p{}", rate(best)), best, audio, true);
        mkv.label = mkv.label.replacen("MP4", "MKV", 1);
        mkv.selector.insert_str(0, IN_MKV);
        mkv.ext = "mkv".into();
        out.push(mkv);
    }
    if let Some(alone) = picked(&v.formats, |f| f.video && !f.audio && f.height == Some(h)) {
        out.push(Choice {
            label: format!(
                "{PICTURE_ONLY} {p}p{} {}",
                rate(Some(alone)),
                alone.ext.to_uppercase()
            ),
            selector: format!("bv[height={h}]"),
            ext: alone.ext.clone(),
            size: alone.size,
            approx: !alone.exact,
        });
    }
    out.extend(words);
    out
}

/// What the window's list offers: [`choices`], with [`compatible`] after the sizes.
pub fn window_choices(v: &Video, merge: bool) -> Vec<Choice> {
    let mut out = choices(v, merge);
    if let Some(c) = compatible(v, merge) {
        let sizes = |c: &Choice| c.key().is_some_and(|k| k.starts_with('v'));
        let at = out.iter().rposition(sizes).map_or(0, |i| i + 1);
        out.insert(at, c);
    }
    out
}

/// A language the video can be heard in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sound {
    /// As the site writes it (`de-DE`).
    pub code: String,
    /// The one taken when none is chosen.
    pub usual: bool,
}

/// The languages the video can be heard in, when there are several: the one taken by itself
/// first, then as the site lists them.
pub fn sounds(v: &Video) -> Vec<Sound> {
    let named = |f: &&Format| {
        let code = f.language.as_deref().unwrap_or("");
        f.audio && !f.video && asked_for(code)
    };
    let usual = v
        .formats
        .iter()
        .rev()
        .find(|f| f.audio && !f.video && stereo(f))
        .and_then(|f| f.language.clone());
    let mut out: Vec<Sound> = Vec::new();
    for f in v.formats.iter().filter(named) {
        let code = f.language.clone().unwrap_or_default();
        if out.iter().all(|s| s.code != code) {
            let usual = usual.as_ref() == Some(&code);
            out.push(Sound { code, usual });
        }
    }
    if out.len() < 2 {
        return Vec::new();
    }
    out.sort_by_key(|s| !s.usual);
    out
}

/// A language a selector can ask for: letters, digits and `-` or `_`.
fn asked_for(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 35
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// `selector` with its sound in each of `languages`, in that order: several go into one file,
/// where there is a picture for them to go with. A language the page no longer has is left out,
/// down to the selector as it was: a video is never refused for its sound.
pub fn heard_in(selector: &str, languages: &[String]) -> String {
    let langs: Vec<&str> = languages
        .iter()
        .map(String::as_str)
        .filter(|l| asked_for(l))
        .collect();
    if langs.is_empty() {
        return selector.to_owned();
    }
    let with = |sound: &str, l: &str| format!("{sound}[language={l}]");
    let mut out: Vec<String> = Vec::new();
    for alt in selector.split('/') {
        let (picture, sound) = match alt.rsplit_once('+') {
            Some((p, s)) => (Some(p), s),
            None => (None, alt),
        };
        let base = sound.split('[').next().unwrap_or(sound).trim();
        if matches!(base, "ba" | "bestaudio") && !sound.contains("[language") {
            if let Some(p) = picture.filter(|_| langs.len() > 1) {
                let all: Vec<String> = langs.iter().map(|l| with(sound, l)).collect();
                out.push(format!("{p}+{}", all.join("+")));
            }
            for l in &langs {
                let one = with(sound, l);
                out.push(picture.map_or_else(|| one.clone(), |p| format!("{p}+{one}")));
            }
        }
        out.push(alt.to_owned());
    }
    out.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page as YouTube's are: each size in several codecs, the sound apart.
    const PAGE: &str = r#"{"title": "A talk", "duration": 600, "formats": [
        {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "filesize": 10},
        {"format_id": "251", "ext": "webm", "vcodec": "none", "acodec": "opus", "filesize": 12},
        {"format_id": "18", "ext": "mp4", "height": 360, "fps": 30, "vcodec": "avc1.42001E", "acodec": "mp4a.40.2", "filesize": 40},
        {"format_id": "134", "ext": "mp4", "height": 360, "fps": 30, "vcodec": "avc1.4d401e", "acodec": "none", "filesize": 30},
        {"format_id": "137", "ext": "mp4", "height": 1080, "fps": 30, "vcodec": "avc1.640028", "acodec": "none", "filesize": 400},
        {"format_id": "248", "ext": "webm", "height": 1080, "fps": 30, "vcodec": "vp9", "acodec": "none", "filesize": 300},
        {"format_id": "399", "ext": "mp4", "height": 1080, "fps": 30, "vcodec": "av01.0.08M.08", "acodec": "none", "filesize": 200},
        {"format_id": "315", "ext": "webm", "height": 2160, "fps": 60, "vcodec": "vp9", "acodec": "none", "dynamic_range": "SDR", "filesize": 2000},
        {"format_id": "401", "ext": "mp4", "height": 2160, "fps": 60, "vcodec": "av01.0.13M.08", "acodec": "none", "dynamic_range": "SDR", "filesize": 1500},
        {"format_id": "701", "ext": "mp4", "height": 2160, "fps": 60, "vcodec": "av01.0.13M.10", "acodec": "none", "dynamic_range": "HDR10", "filesize": 1800}]}"#;

    fn page(json: &str) -> Video {
        parse(json.as_bytes()).expect("a page")
    }

    /// What DDM takes on `json` for `selector`, as a download would.
    fn taken(json: &str, selector: &str) -> Option<String> {
        let mut info: serde_json::Value = serde_json::from_str(json).unwrap();
        for f in info["formats"].as_array_mut().unwrap() {
            f["url"] = "https://video.example/f".into();
        }
        let asked = stereo_first(&files_first(selector));
        select(&info, &asked).expect("decided").ids()
    }

    #[test]
    fn one_for_televisions_and_older_phones() {
        let v = page(PAGE);
        let c = compatible(&v, true).expect("one");
        assert_eq!(c.label, "Most compatible 1080p MP4");
        assert_eq!((c.ext.as_str(), c.size), ("mp4", Some(410)));
        assert_eq!(taken(PAGE, &c.selector).as_deref(), Some("137+140"));
        assert_eq!(c.key(), None, "not one of the menu's own rows");
        // Nothing to join them with: the best there is then is it already.
        assert_eq!(compatible(&v, false), None);
        // After the sizes, before the sound.
        let all = window_choices(&v, true);
        let labels: Vec<&str> = all.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(
            labels[..5],
            [
                "2160p 60fps MP4",
                "1080p MP4",
                "360p MP4",
                "Most compatible 1080p MP4",
                "Audio only original WEBM"
            ]
        );
    }

    /// A site with H.264 and AAC alone: its best quality is it, and the list stays short.
    #[test]
    fn nothing_more_where_there_is_nothing_more() {
        let plain = r#"{"title": "A talk", "formats": [
            {"format_id": "1", "ext": "mp4", "height": 480, "vcodec": "avc1", "acodec": "mp4a"},
            {"format_id": "2", "ext": "mp4", "height": 720, "vcodec": "avc1", "acodec": "mp4a"}]}"#;
        let v = page(plain);
        assert_eq!(compatible(&v, true), None);
        assert!(more(&v, true).is_empty());
        assert_eq!(window_choices(&v, true), choices(&v, true));
        // Nothing said of the codecs: nothing promised.
        let silent = r#"{"title": "A talk", "formats": [
            {"format_id": "1", "ext": "mp4", "height": 720}, {"format_id": "2", "ext": "mp4", "height": 1080}]}"#;
        assert_eq!(compatible(&page(silent), true), None);
        assert!(more(&page(silent), true).is_empty());
    }

    /// The subtitles alone come last, and only of a page that has some.
    #[test]
    fn the_subtitles_can_be_taken_alone() {
        let plain = r#"{"title": "A talk", "formats": [
            {"format_id": "1", "ext": "mp4", "height": 480, "vcodec": "avc1", "acodec": "mp4a"}],
            "subtitles": {"de": [{"ext": "vtt", "name": "German"}]}}"#;
        let rows = more(&page(plain), true);
        assert_eq!(rows.last().unwrap().label, SUBTITLES_ONLY, "{rows:?}");
        // Nothing to join with: no MKV to put them in either.
        let rows = more(&page(plain), false);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].label, SUBTITLES_ONLY);
        assert!(subtitles_alone(&rows[0].selector));
        assert_eq!((rows[0].ext.as_str(), rows[0].key()), ("srt", None));
        assert!(!is_audio(&rows[0]) && !holds_subtitles(&rows[0]));
        let heard = plain.replace("subtitles", "automatic_captions");
        assert_eq!(more(&page(&heard), false).len(), 1);
        assert!(
            !choices(&page(PAGE), true)
                .iter()
                .any(|c| subtitles_alone(&c.selector))
        );
        assert!(
            !more(&page(PAGE), true)
                .iter()
                .any(|c| subtitles_alone(&c.selector))
        );
    }

    /// Each codec, HDR and frame rate said, and what is said is what comes.
    #[test]
    fn each_kind_of_picture_can_be_asked_for() {
        let v = page(PAGE);
        let rows: Vec<(String, Option<String>)> = more(&v, true)
            .into_iter()
            .map(|c| {
                assert_eq!(c.key(), None, "{}", c.label);
                let ids = taken(PAGE, file_of(&c.selector).0);
                (c.label, ids)
            })
            .collect();
        let row = |label: &str, ids: &str| (label.to_owned(), Some(ids.to_owned()));
        assert_eq!(
            rows,
            [
                row("2160p 60fps HDR AV1 MP4", "701+251"),
                row("2160p 60fps AV1 MP4", "401+251"),
                row("2160p 60fps VP9 MP4", "315+251"),
                row("1080p AV1 MP4", "399+251"),
                row("1080p VP9 MP4", "248+251"),
                row("1080p H.264 MP4", "137+251"),
                row("360p H.264 MP4", "134+251"),
                row("2160p 60fps MKV", "701+251"),
                row("Without sound 2160p 60fps MP4", "701"),
            ]
        );
        // Frame rates of one codec told apart.
        let rates = r#"{"title": "A game", "formats": [
            {"format_id": "a", "ext": "mp4", "height": 720, "fps": 30, "vcodec": "avc1", "acodec": "mp4a"},
            {"format_id": "b", "ext": "mp4", "height": 720, "fps": 60, "vcodec": "avc1", "acodec": "mp4a"}]}"#;
        let rows = more(&page(rates), false);
        let ids: Vec<_> = rows.iter().map(|c| taken(rates, &c.selector)).collect();
        assert_eq!(ids, [Some("b".to_owned()), Some("a".to_owned())]);
    }

    /// A site that sends a stream in pieces: the MP4 made of it, and the TS it is.
    #[test]
    fn a_stream_can_be_kept_as_it_is_sent() {
        let site = r#"{"title": "A talk", "formats": [
            {"format_id": "hls-480", "ext": "mp4", "height": 480, "protocol": "m3u8_native", "vcodec": "avc1", "acodec": "mp4a"},
            {"format_id": "hls-720", "ext": "mp4", "height": 720, "protocol": "m3u8_native", "vcodec": "avc1", "acodec": "mp4a"},
            {"format_id": "720", "ext": "mp4", "height": 720, "protocol": "https", "vcodec": "avc1", "acodec": "mp4a"}]}"#;
        let rows = more(&page(site), true);
        let labels: Vec<&str> = rows.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "720p H.264 MP4",
                "720p TS",
                "480p H.264 MP4",
                "480p TS",
                "720p MKV"
            ]
        );
        let ts = &rows[1];
        assert_eq!(ts.ext, "ts");
        assert_eq!(ts.key(), None);
        let (asked, file) = file_of(&ts.selector);
        assert_eq!(file, Some(File::Sent));
        assert_eq!(taken(site, asked).as_deref(), Some("hls-720"));
        assert_eq!(
            (rows[4].ext.as_str(), file_of(&rows[4].selector).1),
            ("mkv", Some(File::Mkv))
        );
        // Without the joining helper every stream is kept as it is anyway.
        assert!(more(&page(site), false).is_empty());
    }

    const DUBBED: &str = r#"{"title": "A talk", "formats": [
        {"format_id": "140-0", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "language": "de-DE"},
        {"format_id": "140-1", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "language": "fr"},
        {"format_id": "140-2", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "language": "en-US"},
        {"format_id": "137", "ext": "mp4", "height": 1080, "vcodec": "avc1", "acodec": "none"}]}"#;

    #[test]
    fn the_languages_a_video_is_heard_in() {
        let codes: Vec<(String, bool)> = sounds(&page(DUBBED))
            .into_iter()
            .map(|s| (s.code, s.usual))
            .collect();
        assert_eq!(
            codes,
            [
                ("en-US".to_owned(), true),
                ("de-DE".to_owned(), false),
                ("fr".to_owned(), false)
            ]
        );
        assert!(
            sounds(&page(PAGE)).is_empty(),
            "one sound: nothing to choose"
        );
    }

    #[test]
    fn a_sound_is_asked_for_by_its_language() {
        let film = "bv*[height=1080]+ba/b[height=1080]";
        let lang = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(heard_in(film, &[]), film);
        assert_eq!(heard_in(film, &lang(&["a]b", ""])), film);
        assert_eq!(
            heard_in(film, &lang(&["de-DE"])),
            "bv*[height=1080]+ba[language=de-DE]/bv*[height=1080]+ba/b[height=1080]"
        );
        assert_eq!(heard_in("ba/b", &lang(&["fr"])), "ba[language=fr]/ba/b");
        let of = |s: &str, l: &[&str]| taken(DUBBED, &heard_in(s, &lang(l)));
        assert_eq!(of(film, &["de-DE"]).as_deref(), Some("137+140-0"));
        assert_eq!(of("ba", &["fr"]).as_deref(), Some("140-1"));
        // Gone from the page since: the usual one, not a failure.
        assert_eq!(of(film, &["hr"]).as_deref(), Some("137+140-2"));
        // Several: all of them first (the helper joins those), then one.
        assert!(
            heard_in(film, &lang(&["de-DE", "fr"]))
                .starts_with("bv*[height=1080]+ba[language=de-DE]+ba[language=fr]/"),
        );
    }
}
