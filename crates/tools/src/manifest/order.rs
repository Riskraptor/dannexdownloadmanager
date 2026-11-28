//! yt-dlp's order of a stream's formats (its format sorter's), their IDs made unique, and whether
//! the choices made of them would be yt-dlp's.

use super::*;

/// yt-dlp's codec preferences (its format sorter's, best last here): where formats tie on
/// everything before, the better codec sorts later.
fn picture_rank(c: Option<&str>) -> u8 {
    let Some(c) = c else { return 1 };
    let any = |p: &[&str]| p.iter().any(|x| c.starts_with(x));
    match c {
        "none" => 0,
        _ if any(&["av01", "av1"]) => 10,
        _ if any(&["vp9.2", "vp09.02", "vp9.02", "vp09.2"]) => 9,
        _ if any(&["vp9", "vp09"]) => 8,
        _ if any(&["h265", "x265", "hv", "hev"]) => 7,
        _ if any(&["h264", "x264", "avc"]) => 6,
        _ if any(&["vp8", "vp08"]) => 5,
        _ if any(&["mp4v", "h263"]) => 4,
        _ if any(&["theora"]) => 3,
        _ => 2,
    }
}

fn sound_rank(c: Option<&str>) -> u8 {
    let Some(c) = c else { return 1 };
    let any = |p: &[&str]| p.iter().any(|x| c.starts_with(x));
    match c {
        "none" => 0,
        _ if any(&["flac", "alac"]) => 13,
        _ if any(&["wav", "aiff"]) => 12,
        _ if any(&["opus"]) => 11,
        _ if any(&["vorbis", "ogg"]) => 10,
        _ if any(&["aac"]) => 9,
        _ if any(&["m4", "mp4"]) => 8,
        _ if any(&["mp3"]) => 7,
        _ if any(&["ac4", "ac-4"]) => 6,
        _ if any(&["ec3", "eac3", "ec-3", "eac-3", "e-ac-3", "e-ac3"]) => 5,
        _ if any(&["ac3", "ac-3"]) => 4,
        _ if any(&["dts"]) => 3,
        _ => 2,
    }
}

/// yt-dlp's order of a stream's formats, worst first (its format sorter's fields that tell them
/// apart: picture or not, resolution, frame rate, codecs, bitrate, sound or not, ID). Ties left
/// between formats that would make different choices are refused ([`ties_are_harmless`]).
pub(super) fn worse_first(a: &Fmt, b: &Fmt) -> Ordering {
    let maybe = |x: Option<f64>, y: Option<f64>| match (x, y) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (x, y) => x.is_some().cmp(&y.is_some()),
    };
    // The smaller side, as the sorter's `res`.
    let res = |f: &Fmt| {
        [f.height, f.width]
            .into_iter()
            .flatten()
            .filter(|v| *v > 0)
            .min()
            .unwrap_or(0)
    };
    a.video()
        .cmp(&b.video())
        .then(res(a).cmp(&res(b)))
        .then(maybe(a.fps, b.fps))
        .then(picture_rank(a.vcodec.as_deref()).cmp(&picture_rank(b.vcodec.as_deref())))
        .then(sound_rank(a.acodec.as_deref()).cmp(&sound_rank(b.acodec.as_deref())))
        .then(maybe(a.tbr, b.tbr))
        .then(a.audio().cmp(&b.audio()))
        .then(a.id.cmp(&b.id))
}

/// The formats' IDs made unique as yt-dlp makes them (`-0`, `-1`… after each of a repeated
/// one; `f` before one that is a file type's name).
pub(super) fn unique_ids(formats: &[Fmt]) -> Vec<String> {
    const TYPES: [&str; 17] = [
        "avi", "flv", "mkv", "mov", "mp4", "webm", "3gp", "aiff", "alac", "flac", "m4a", "mka",
        "mp3", "ogg", "opus", "wav", "mhtml",
    ];
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let count = |id: &str| formats.iter().filter(|f| f.id == id).count();
    formats
        .iter()
        .map(|f| {
            let id = if count(&f.id) > 1 {
                let n = seen.entry(&f.id).or_default();
                *n += 1;
                format!("{}-{}", f.id, *n - 1)
            } else {
                f.id.clone()
            };
            if id != "mp4" && TYPES.contains(&id.as_str()) {
                format!("f{id}")
            } else {
                id
            }
        })
        .collect()
}

/// Whether the choices made of `formats` (`resolve::choices`, which keeps the last of the
/// formats equal in size) come out the same in any order: formats tied for a height's place, or
/// for the sound's, must make the same line (frame rate shown, sound or not, type). DDM's order
/// ([`worse_first`]) is yt-dlp's for every stream of the corpus, but isn't proven equal: where
/// it would decide something, the stream is left to yt-dlp.
pub(super) fn ties_are_harmless(formats: &[Format]) -> bool {
    let shown_fps = |f: &Format| f.fps.filter(|x| *x > 31.0).map(|x| x.round().to_bits());
    let same = |tied: &[&Format]| {
        tied.windows(2).all(|w| {
            shown_fps(w[0]) == shown_fps(w[1]) && w[0].audio == w[1].audio && w[0].ext == w[1].ext
        })
    };
    fn top(group: Vec<&Format>) -> Vec<&Format> {
        let best = group.iter().map(|f| f.size.unwrap_or(0)).max();
        group
            .into_iter()
            .filter(|f| Some(f.size.unwrap_or(0)) == best)
            .collect()
    }
    for merge in [false, true] {
        let mut heights: Vec<u32> = formats
            .iter()
            .filter(|f| f.video && (merge || f.audio))
            .filter_map(|f| f.height)
            .collect();
        heights.sort_unstable();
        heights.dedup();
        for h in heights {
            let group = formats
                .iter()
                .filter(|f| f.video && f.height == Some(h) && (merge || f.audio))
                .collect();
            if !same(&top(group)) {
                return false;
            }
        }
    }
    same(&top(formats
        .iter()
        .filter(|f| f.audio && !f.video)
        .collect()))
}
