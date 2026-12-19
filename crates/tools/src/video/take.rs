//! What of a video a download takes (beyond IDM): the whole of it, a part from one time to another
//! (yt-dlp's `--download-sections`, cut at the keyframes nearest the times or, slower, exactly
//! there with `--force-keyframes-at-cuts`), or a live broadcast recorded from its start
//! (`--live-from-start`) or from now. DDM's engine (#769) downloads whole streams: a part, and a
//! live broadcast, are yt-dlp's to download, through ffmpeg.

use serde::{Deserialize, Serialize};

/// A part of a video, in whole seconds from its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    pub start: u64,
    /// None: to the video's end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<u64>,
}

impl Section {
    /// Checked against the video's length in seconds, when known, as [`section`] checks the
    /// times typed: None when it is the whole video.
    pub fn within(self, duration: Option<f64>) -> Result<Option<Section>, SectionError> {
        let end = self.end.map(|e| e.to_string()).unwrap_or_default();
        section(&self.start.to_string(), &end, duration)
    }
}

/// Where a live broadcast's recording begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveFrom {
    /// As far back as the site keeps it (YouTube: the broadcast's start, up to some days back).
    Start,
    /// From the moment the recording starts.
    Now,
}

/// What of a video a download takes; the default is all of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Take {
    /// Only this part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<Section>,
    /// The part cut exactly at its times (the pictures around the cuts made again: slower),
    /// rather than at the nearest keyframes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exact: bool,
    /// A live broadcast, recorded from here until it ends or Stop keeps what came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live: Option<LiveFrom>,
    /// The languages its sound is wanted in, as the site writes them (`de-DE`), of a video that
    /// has several; several go into one file. Empty: the usual one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sounds: Vec<String>,
    /// One file per chapter too, in a folder beside the whole one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub per_chapter: bool,
}

impl Take {
    /// Nothing but the whole video as the site gives it: nothing to save with the download.
    pub fn is_plain(&self) -> bool {
        *self == Take::default()
    }

    /// The whole video.
    pub fn is_whole(&self) -> bool {
        self.section.is_none() && self.live.is_none()
    }

    /// yt-dlp downloads it itself, not DDM's engine (which takes whole streams only).
    pub fn by_ytdlp(&self) -> bool {
        !self.is_whole()
    }

    /// What choosing the formats needs besides a selector: several sounds in one file.
    pub fn choosing(&self) -> Option<&'static str> {
        (self.sounds.len() > 1).then_some("--audio-multistreams")
    }

    /// yt-dlp's arguments for it.
    pub fn args(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(s) = self.section {
            let end = s.end.map_or_else(|| "inf".to_owned(), |e| e.to_string());
            out.extend(["--download-sections".into(), format!("*{}-{end}", s.start)]);
            if self.exact {
                out.push("--force-keyframes-at-cuts".into());
            }
        }
        if self.live == Some(LiveFrom::Start) {
            out.push("--live-from-start".into());
        }
        out.extend(self.choosing().map(String::from));
        out
    }

    /// What the file name gets for the part (` (1m00s-2m30s)`), none for the whole video.
    pub fn name_mark(&self) -> Option<String> {
        let s = self.section?;
        Some(match s.end {
            Some(end) => format!(" ({}-{})", short(s.start), short(end)),
            None => format!(" ({}-)", short(s.start)),
        })
    }
}

/// `secs` as a file name may hold it (no colon): `45s`, `2m30s`, `1h02m03s`.
pub fn short(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    match (h, m) {
        (0, 0) => format!("{s}s"),
        (0, m) => format!("{m}m{s:02}s"),
        (h, m) => format!("{h}h{m:02}m{s:02}s"),
    }
}

/// `secs` as a clock: `0:45`, `2:30`, `1:02:03`.
pub fn clock(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// A time as people write it: `h:mm:ss`, `m:ss` or seconds (`90`); minutes and seconds under 60
/// after a larger unit. None: not a time.
pub fn parse_time(text: &str) -> Option<u64> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let parts: Vec<&str> = t.split(':').collect();
    if parts.len() > 3
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()) || p.len() > 9)
    {
        return None;
    }
    let n: Vec<u64> = parts
        .iter()
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    match n.as_slice() {
        [s] => Some(*s),
        [m, s] if *s < 60 => Some(m * 60 + s),
        [h, m, s] if *m < 60 && *s < 60 => Some(h * 3600 + m * 60 + s),
        _ => None,
    }
}

/// Why a part's times can't be taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionError {
    /// From isn't a time.
    Start,
    /// To isn't a time.
    End,
    /// To isn't after From.
    Order,
    /// A time past the video's end (its length in seconds).
    PastEnd(u64),
}

impl SectionError {
    /// In English (the command line's words; the window has its own, translated).
    pub fn english(&self) -> String {
        match self {
            SectionError::Start => "the start isn't a time (h:mm:ss, m:ss or seconds)".into(),
            SectionError::End => "the end isn't a time (h:mm:ss, m:ss or seconds)".into(),
            SectionError::Order => "the end must come after the start".into(),
            SectionError::PastEnd(d) => format!("the video is only {} long", clock(*d)),
        }
    }
}

/// The part from `start` to `end` as typed (empty: the video's start, its end), within the
/// video's `duration` in seconds when known. Both empty: no part, the whole video.
pub fn section(
    start: &str,
    end: &str,
    duration: Option<f64>,
) -> Result<Option<Section>, SectionError> {
    let (start, end) = (start.trim(), end.trim());
    if start.is_empty() && end.is_empty() {
        return Ok(None);
    }
    let from = match start {
        "" => 0,
        s => parse_time(s).ok_or(SectionError::Start)?,
    };
    let to = match end {
        "" => None,
        e => Some(parse_time(e).ok_or(SectionError::End)?),
    };
    if to.is_some_and(|to| to <= from) {
        return Err(SectionError::Order);
    }
    // A video's length to the second (yt-dlp's may be 1830.4): a time within it is taken.
    let length = duration
        .filter(|d| d.is_finite() && *d > 0.0)
        .map(|d| d.ceil() as u64);
    if let Some(length) = length
        && (from >= length || to.is_some_and(|to| to > length))
    {
        return Err(SectionError::PastEnd(length));
    }
    // To the video's very end is the same as to its end.
    let to = to.filter(|to| Some(*to) != length);
    if from == 0 && to.is_none() {
        return Ok(None);
    }
    Ok(Some(Section {
        start: from,
        end: to,
    }))
}

/// The command line's `--section 1:00-2:30` (`START-END`, either side empty for the video's
/// start or end).
pub fn parse_range(range: &str) -> Result<Option<Section>, SectionError> {
    let (start, end) = range.split_once('-').ok_or(SectionError::End)?;
    section(start, end, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_as_people_write_them() {
        assert_eq!(parse_time("90"), Some(90));
        assert_eq!(parse_time("1:30"), Some(90));
        assert_eq!(parse_time(" 1:02:03 "), Some(3723));
        assert_eq!(parse_time("0:00"), Some(0));
        for bad in [
            "", "1:60", "1:2:60", "a", "1:", ":30", "-5", "1.5", "1:2:3:4",
        ] {
            assert_eq!(parse_time(bad), None, "{bad:?}");
        }
        assert_eq!(clock(45), "0:45");
        assert_eq!(clock(150), "2:30");
        assert_eq!(clock(3723), "1:02:03");
        assert_eq!(short(45), "45s");
        assert_eq!(short(150), "2m30s");
        assert_eq!(short(3723), "1h02m03s");
    }

    #[test]
    fn a_part_is_checked_against_the_video() {
        let part = |s: u64, e: Option<u64>| Ok(Some(Section { start: s, end: e }));
        assert_eq!(section("1:00", "2:30", Some(600.0)), part(60, Some(150)));
        assert_eq!(section("", "2:30", None), part(0, Some(150)));
        assert_eq!(section("1:00", "", Some(600.0)), part(60, None));
        // Nothing typed, or the whole of it: the whole video.
        assert_eq!(section(" ", "", Some(600.0)), Ok(None));
        assert_eq!(section("0:00", "10:00", Some(600.0)), Ok(None));
        // Its end as yt-dlp measures it (600.4 s): 10:01 is within it, 10:02 isn't.
        assert_eq!(section("9:00", "10:01", Some(600.4)), part(540, None));
        assert_eq!(
            section("9:00", "10:02", Some(600.4)),
            Err(SectionError::PastEnd(601))
        );
        assert_eq!(
            section("12:00", "", Some(600.0)),
            Err(SectionError::PastEnd(600))
        );
        assert_eq!(section("2:30", "1:00", None), Err(SectionError::Order));
        assert_eq!(section("1:00", "1:00", None), Err(SectionError::Order));
        assert_eq!(section("x", "1:00", None), Err(SectionError::Start));
        assert_eq!(section("1:00", "1:99", None), Err(SectionError::End));
        assert_eq!(
            SectionError::PastEnd(600).english(),
            "the video is only 10:00 long"
        );
    }

    #[test]
    fn the_command_lines_range() {
        let part = |s: u64, e: Option<u64>| Ok(Some(Section { start: s, end: e }));
        assert_eq!(parse_range("1:00-2:30"), part(60, Some(150)));
        assert_eq!(parse_range("90-"), part(90, None));
        assert_eq!(parse_range("-0:45"), part(0, Some(45)));
        assert_eq!(parse_range("1:00"), Err(SectionError::End));
        assert_eq!(parse_range("3:00-1:00"), Err(SectionError::Order));
        // Checked again once the video's length is known.
        let s = Section {
            start: 60,
            end: Some(150),
        };
        assert_eq!(s.within(Some(600.0)), Ok(Some(s)));
        assert_eq!(s.within(Some(120.0)), Err(SectionError::PastEnd(120)));
        assert_eq!(s.within(Some(150.0)), part(60, None));
    }

    #[test]
    fn yt_dlps_arguments_and_the_name() {
        assert!(Take::default().args().is_empty());
        assert!(Take::default().is_whole());
        let part = Take {
            section: Some(Section {
                start: 60,
                end: Some(150),
            }),
            ..Default::default()
        };
        assert_eq!(part.args(), ["--download-sections", "*60-150"]);
        assert!(part.by_ytdlp());
        assert_eq!(part.name_mark().as_deref(), Some(" (1m00s-2m30s)"));
        let exact = Take {
            section: Some(Section {
                start: 3600,
                end: None,
            }),
            exact: true,
            ..Default::default()
        };
        assert_eq!(
            exact.args(),
            [
                "--download-sections",
                "*3600-inf",
                "--force-keyframes-at-cuts"
            ]
        );
        assert_eq!(exact.name_mark().as_deref(), Some(" (1h00m00s-)"));
        // Exact without a part means nothing.
        let alone = Take {
            exact: true,
            ..Default::default()
        };
        assert!(alone.args().is_empty());
        let start = Take {
            live: Some(LiveFrom::Start),
            ..Default::default()
        };
        assert_eq!(start.args(), ["--live-from-start"]);
        assert_eq!(start.name_mark(), None);
        let now = Take {
            live: Some(LiveFrom::Now),
            ..Default::default()
        };
        assert!(now.args().is_empty());
        assert!(now.by_ytdlp());
        // Saved with the download as it is, and the whole video saves as nothing.
        assert_eq!(serde_json::to_string(&Take::default()).unwrap(), "{}");
        let json = serde_json::to_string(&exact).unwrap();
        assert_eq!(serde_json::from_str::<Take>(&json).unwrap(), exact);
        assert_eq!(
            serde_json::to_string(&start).unwrap(),
            r#"{"live":"start"}"#
        );
    }
}
