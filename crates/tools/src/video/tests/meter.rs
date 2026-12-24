//! The progress bar from yt-dlp's lines (`Meter`): never back, never past the end, the size not
//! inflated, each stream named by its format id.

use super::*;

fn run(expected: Option<u64>, lines: &[&str]) -> Vec<(u64, Option<u64>)> {
    let mut m = Meter::new(expected);
    let mut p = Progress {
        state: State::Running,
        downloaded: 0,
        total: None,
        exact: None,
        speed: 0.0,
        events: Vec::new(),
        side_files: Vec::new(),
        sub_problems: Vec::new(),
        missing: None,
        engine: None,
        helper: None,
        place: None,
        finishing: false,
        failure: None,
        saved: None,
        waits: None,
    };
    // `MDMQ …` as yt-dlp prints it before it downloads; every other line is an `MDMP` one's.
    lines
        .iter()
        .filter_map(|l| match l.strip_prefix("MDMQ ") {
            Some(q) => {
                m.quality(q);
                None
            }
            None => {
                m.line(l, &mut p);
                Some((p.downloaded, p.total))
            }
        })
        .collect()
}

/// The bar as the progress window draws it: held short of the end while yt-dlp works
/// (`Item::fraction` takes [`MAX_WHILE_RUNNING`]; the total itself is the real size).
fn fractions(v: &[(u64, Option<u64>)]) -> Vec<f64> {
    v.iter()
        .map(|(d, t)| (*d as f64 / t.unwrap() as f64).min(MAX_WHILE_RUNNING))
        .collect()
}

/// A fragmented 1080p stream whose estimate grows, then the separate audio from 0: the bar
/// only moves forward, and ends at the whole.
#[test]
fn video_then_audio_never_moves_back() {
    let lines = [
        "100 NA 1000 5",
        "300 NA 1300 5",
        "600 NA 1500 5",
        "1400 NA 1600 5",
        "1600 1600 NA 5",
        "50 200 NA 5",
        "150 200 NA 5",
        "200 200 NA 5",
    ];
    let f = fractions(&run(Some(1800), &lines));
    for w in f.windows(2) {
        assert!(w[1] >= w[0] - 1e-9, "went back: {f:?}");
    }
    let last = run(Some(1800), &lines).pop().unwrap();
    assert_eq!(last, (1800, Some(1800)));
    assert!(f[f.len() - 1] > 0.99, "{f:?}");
}

/// The file size stays the file's size at the end: holding the bar short of 100 % is the
/// window's (`Item::fraction`), not a total made 0.1 % too big (100.100 MB for 100 MB).
#[test]
fn the_size_is_not_inflated_at_the_end() {
    let m = 1 << 20;
    let line = format!("{} {} NA 900000", 100 * m, 100 * m);
    let v = run(Some(100 * m), &[line.as_str()]);
    assert_eq!(v, vec![(100 * m, Some(100 * m))]);
}

/// #344: with no size known from the start, the second stream brings the bar back from
/// where the first one's end had taken it, and it never says 100 % before the end.
#[test]
fn a_stream_ending_is_not_the_whole_download() {
    let lines = [
        "100 1000 NA 5",
        "1000 1000 NA 5",
        "50 500 NA 5",
        "400 500 NA 5",
    ];
    let f = fractions(&run(None, &lines));
    assert!(f[2] < 0.75, "the first stream's 100 % stayed: {f:?}");
    assert!(f[3] > f[2], "{f:?}");
}

/// #344: no total and no estimate for a stream, nothing said by the video window: no
/// percentage at all, and certainly not 100 %.
#[test]
fn nothing_known_is_no_percentage() {
    let v = run(None, &["100 NA NA 5", "9000 NA NA 5"]);
    assert_eq!(v, vec![(100, None), (9000, None)]);
}

/// The size the window showed counts both streams from the start: the first stream alone
/// never looks like the whole download, whether or not yt-dlp has named the streams.
#[test]
fn expected_size_holds_the_bar_back() {
    let v = run(Some(1000), &["400 400 NA 0"]);
    assert_eq!(v[0], (400, Some(1000)));
    let v = run(Some(1000), &["MDMQ 137+140 1920x1080", "400 400 NA 0 137"]);
    assert_eq!(v[0], (400, Some(1000)));
}

/// A line with no figure at all: no percentage.
#[test]
fn a_line_of_nothing_is_no_percentage() {
    let v = run(None, &["NA NA NA NA"]);
    assert_eq!(v[0], (0, None));
}

/// Never back, but for the total's rounding to a whole byte (these sizes are tiny).
fn assert_forward(f: &[f64]) {
    for w in f.windows(2) {
        assert!(w[1] >= w[0] - 1e-3, "went back: {f:?}");
    }
}

/// The bar at its end (`v`, the meter's lines). Drawn, it is held short of the end
/// ([`fractions`]); the meter's own figures reach the whole at the last line only, and never
/// go past it: 100 % is never said before the end.
fn assert_ends(v: &[(u64, Option<u64>)]) {
    let f = fractions(v);
    assert!(f[f.len() - 1] >= MAX_WHILE_RUNNING - 1e-9, "{f:?}");
    let raw: Vec<f64> = v
        .iter()
        .map(|(d, t)| *d as f64 / t.unwrap() as f64)
        .collect();
    assert!(raw.iter().all(|x| *x <= 1.0), "past 100 %: {raw:?}");
    assert!(
        raw[..raw.len() - 1].iter().all(|x| *x < 1.0),
        "100 % before the end: {raw:?}"
    );
}

/// An HLS stream's lines, as yt-dlp prints them for format `id` (none: lines without one,
/// as before it was asked for): from nothing, then its estimate after each of `frags`
/// fragments of `frag` bytes, then its own total at its end.
fn hls_stream(id: &str, frags: u64, frag: u64) -> Vec<String> {
    let whole = frags * frag;
    let mut out = vec!["0 NA NA 0".to_owned()];
    out.extend((1..frags).map(|k| format!("{} NA {whole} 5", k * frag)));
    out.push(format!("{whole} {whole} NA 5"));
    out.into_iter()
        .map(|l| format!("{l} {id}").trim_end().to_owned())
        .collect()
}

fn lines<'a>(quality: Option<&'a str>, streams: &'a [Vec<String>]) -> Vec<&'a str> {
    quality
        .into_iter()
        .chain(streams.iter().flatten().map(String::as_str))
        .collect()
}

/// The figures as before yt-dlp named its streams: the same lines without `MDMQ` and without
/// their format ids.
fn as_before(expected: Option<u64>, streams: &[Vec<String>]) -> Vec<(u64, Option<u64>)> {
    let bare: Vec<Vec<String>> = streams
        .iter()
        .map(|s| {
            s.iter()
                .map(|l| l.splitn(5, ' ').take(4).collect::<Vec<_>>().join(" "))
                .collect()
        })
        .collect();
    run(expected, &lines(None, &bare))
}

/// The video window's size an estimate twice what comes (an HLS stream's BANDWIDTH is its
/// peak): with yt-dlp's word that the choice is one stream, the bar ends at the end, not
/// halfway; never back. Without that word, as before: the window's size holds it.
#[test]
fn an_estimate_above_the_size_still_ends_at_the_end() {
    let stream = [hls_stream("hls-6400", 10, 100)];
    let v = run(Some(2000), &lines(Some("MDMQ hls-6400 1280x720"), &stream));
    assert_forward(&fractions(&v));
    assert_ends(&v);
    let f = fractions(&as_before(Some(2000), &stream));
    assert!((f[f.len() - 1] - 0.5).abs() < 1e-9, "{f:?}");
}

/// The same for a merged choice (video, then audio): the bar ends at the end, and the
/// video's end is still not the whole download, nor does the bar go back (#344).
#[test]
fn a_merged_estimate_above_the_size_still_ends_at_the_end() {
    let streams = [
        hls_stream("hls-7040", 16, 100),
        hls_stream("hls-aud-English", 4, 100),
    ];
    let v = run(
        Some(4000),
        &lines(Some("MDMQ hls-7040+hls-aud-English 1280x720"), &streams),
    );
    let f = fractions(&v);
    assert_forward(&f);
    let video_end = streams[0].len() - 1;
    assert!(f[video_end] < 0.75, "the video's end looked whole: {f:?}");
    assert_ends(&v);
    assert_eq!(v[v.len() - 1].0, 2000);
}

/// One line for all the streams at once (`137+140`: yt-dlp's ffmpeg downloader fetches and
/// merges them together, and says so once, at the end): that is the whole download, and its
/// own total its end.
#[test]
fn a_line_for_every_stream_at_once_is_the_whole_download() {
    let q = "MDMQ 7040+aud-English 1280x720";
    let all = [hls_stream("7040+aud-English", 20, 100)];
    let v = run(Some(4000), &lines(Some(q), &all));
    assert_forward(&fractions(&v));
    assert_ends(&v);
    let v = run(Some(4000), &[q, "2000 2000 NA 2129866.9 7040+aud-English"]);
    assert_ends(&v);
}

/// Lines whose format id `MDMQ` didn't name, or `NA` on every line (a yt-dlp that names no
/// stream): read exactly as before, never left out (the bar never stands still at 0).
#[test]
fn lines_not_named_by_mdmq_are_read_as_before() {
    for (expected, ids) in [
        (Some(4000), ["999", "998"]),
        (Some(4000), ["NA", "NA"]),
        (Some(2000), ["NA", "NA"]),
        (None, ["NA", "NA"]),
        (None, ["999", "998"]),
    ] {
        let streams = [hls_stream(ids[0], 16, 100), hls_stream(ids[1], 4, 100)];
        let v = run(expected, &lines(Some("MDMQ 137+140 1920x1080"), &streams));
        assert_eq!(v, as_before(expected, &streams), "{expected:?} {ids:?}");
        assert_eq!(v[v.len() - 1].0, 2000);
        if expected != Some(4000) {
            assert_ends(&v[v.len() - 1..]);
        }
    }
}

/// Subtitles asked for (#68): yt-dlp downloads their file first, with lines of its own that
/// name no format, `NA` (as yt-dlp 2026.10.26 prints them for an HLS subtitle rendition), each
/// file counting from 0 again. They are no stream: the video is not taken for the last one,
/// its end is still not the whole download (#344), and their bytes leave the bar when the
/// video's first line comes.
#[test]
fn subtitles_before_the_video_are_no_stream() {
    let streams = [
        hls_stream("NA", 3, 10),
        hls_stream("NA", 3, 10),
        hls_stream("137", 16, 100),
        hls_stream("140", 4, 100),
    ];
    let v = run(Some(4000), &lines(Some("MDMQ 137+140 1920x1080"), &streams));
    let subs = streams[0].len() + streams[1].len();
    assert!(fractions(&v[..subs]).iter().all(|x| *x < 0.02), "{v:?}");
    assert_eq!(v[subs - 1].0, 60);
    assert_eq!(v[subs].0, 0);
    let f = fractions(&v[subs..]);
    assert_forward(&f);
    let video_end = streams[2].len() - 1;
    assert!(f[video_end] < 0.75, "the video's end looked whole: {f:?}");
    assert_ends(&v[subs..]);
    assert_eq!(v[v.len() - 1].0, 2000);
}

/// A stream's count from 0 again (a retry from the start) is the same stream, not the next
/// one: the video is not taken for the last stream, its bytes count once, and the bar waits
/// where it was until the retry is back there.
#[test]
fn a_retry_from_the_start_is_not_the_next_stream() {
    let mut video = hls_stream("137", 16, 100);
    video.splice(
        9..9,
        ["300 NA 1600 5 137".to_owned(), "0 NA NA 0 137".to_owned()],
    );
    let streams = [video, hls_stream("140", 4, 100)];
    let v = run(Some(4000), &lines(Some("MDMQ 137+140 1920x1080"), &streams));
    assert_eq!([v[8].0, v[9].0, v[10].0, v[11].0], [800, 800, 800, 900]);
    let f = fractions(&v);
    assert_forward(&f);
    let video_end = streams[0].len() - 1;
    assert!(f[video_end] < 0.75, "the video's end looked whole: {f:?}");
    assert_ends(&v);
    assert_eq!(v[video_end].0, 1600);
    assert_eq!(v[v.len() - 1].0, 2000);
}

/// A variable bitrate's estimates: low at first, then up and down around the size as the
/// fragments come. The bar never goes back and ends at the end.
#[test]
fn noisy_estimates_never_pull_the_bar_back() {
    let mut l = vec![
        "MDMQ hls-1 1280x720".to_owned(),
        "0 NA NA 0 hls-1".to_owned(),
    ];
    for (got, estimate) in [
        (100, 400),
        (200, 900),
        (300, 1300),
        (400, 1100),
        (500, 1000),
        (600, 1200),
        (700, 1000),
        (800, 1050),
        (900, 1000),
    ] {
        l.push(format!("{got} NA {estimate} 5 hls-1"));
    }
    l.push("1000 1000 NA 5 hls-1".to_owned());
    let l: Vec<&str> = l.iter().map(String::as_str).collect();
    let v = run(Some(2000), &l);
    assert_forward(&fractions(&v));
    assert_ends(&v);
}

/// The video window's size below what comes: the same figures as before yt-dlp named its
/// streams (a stream's end never pulls the bar back).
#[test]
fn an_estimate_below_the_size_is_as_before() {
    for (expected, streams, quality) in [
        (1000, vec![hls_stream("22", 15, 100)], "MDMQ 22 1280x720"),
        (
            1200,
            vec![hls_stream("137", 16, 100), hls_stream("140", 4, 100)],
            "MDMQ 137+140 1920x1080",
        ),
        (
            1800,
            vec![hls_stream("137", 16, 100), hls_stream("140", 4, 100)],
            "MDMQ 137+140 1920x1080",
        ),
    ] {
        let with = run(Some(expected), &lines(Some(quality), &streams));
        assert_eq!(with, as_before(Some(expected), &streams));
        assert_forward(&fractions(&with));
    }
}

/// The streams `MDMQ` names, and which format ids are theirs: the resolution after the last
/// one (two words for a sound) is not part of its id; the merged id is all of them at once;
/// nothing is named before yt-dlp has said, nor `NA`.
#[test]
fn the_streams_are_named_by_their_format_ids() {
    let mut m = Meter::new(None);
    assert_eq!(m.named(Some("137")), None);
    let cases: [(&str, &[&str], &[&str]); 4] = [
        (
            "137+140 1920x1080",
            &["137", "140"],
            &["13", "14", "251", "NA"],
        ),
        ("18 640x360", &["18"], &["1", "640x360"]),
        (
            "hls-720p+hls-audio-English 1280x720",
            &["hls-720p", "hls-audio-English"],
            &["hls-audio", "hls-720p+hls-audio"],
        ),
        (
            "aud-English (US) audio only",
            &["aud-English (US)"],
            &["aud"],
        ),
    ];
    for (q, ids, others) in cases {
        m.quality(q);
        assert_eq!(m.streams(), Some(ids.len()), "{q}");
        for id in ids {
            assert_eq!(m.named(Some(*id)), Some((*id, false)), "{q}");
        }
        for id in others {
            assert_eq!(m.named(Some(*id)), None, "{q}: {id}");
        }
    }
    m.quality("137+140 1920x1080");
    assert_eq!(m.named(Some("137+140")), Some(("137+140", true)));
    assert_eq!(m.named(None), None);
    m.quality("");
    assert_eq!(m.streams(), None);
}
