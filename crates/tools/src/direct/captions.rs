//! The subtitles a stream's own manifest lists (an HLS `SUBTITLES` rendition, a DASH set of
//! WebVTT files): what its player shows in its menu. Read with the stream, offered in the video
//! window as a page's are, and fetched as its player fetches them: one WebVTT file, or hundreds
//! of short ones told by a playlist, made one SubRip file every player reads.

use std::collections::HashSet;

use futures::StreamExt;

use super::*;

/// The most languages offered of one stream.
const MOST: usize = 200;
/// The most files one language may come in, how large one may be, and all of them.
const MAX_FILES: usize = 20_000;
const MAX_FILE: usize = 4 << 20;
const MAX_ALL: usize = 64 << 20;
/// How many of its files are asked for at once, beside the video's own pieces.
const AT_ONCE: usize = 4;
/// How often one is asked for while the network or the server fails it.
const TRIES: u32 = 4;

/// The subtitles of a stream in one language.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Caption {
    /// Its language as the stream writes it (`pt-BR`), safe in a file's name; alone in its stream
    /// (`en-2`: a second one in English).
    pub code: String,
    /// What the player's menu calls it.
    pub name: String,
    pub url: Url,
    /// `url` is an HLS playlist of its files, rather than its one file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub listed: bool,
}

/// The languages as they are found, each once.
#[derive(Default)]
pub(super) struct Found {
    list: Vec<Caption>,
    /// Language, name and kind: each quality's group lists the same ones again.
    had: HashSet<(String, String, bool)>,
}

impl Found {
    /// One more: in `language`, called `name`; `forced`: only what is said in another language.
    pub(super) fn add(
        &mut self,
        language: Option<&str>,
        name: Option<&str>,
        forced: bool,
        url: Url,
        listed: bool,
    ) {
        let language = language.map(str::trim).unwrap_or("");
        let name = name.map(str::trim).unwrap_or("");
        let key = (language.to_lowercase(), name.to_lowercase(), forced);
        if self.list.len() >= MOST || !self.had.insert(key) {
            return;
        }
        let tag: String = language
            .chars()
            .map(|c| if c == '_' { '-' } else { c })
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .take(35)
            .collect();
        let tag = match tag.trim_matches('-') {
            "" => id_of(&name.chars().take(35).collect::<String>()),
            t => t.to_owned(),
        };
        let tag = if forced { format!("{tag}-forced") } else { tag };
        let code = (1..)
            .map(|n| match n {
                1 => tag.clone(),
                n => format!("{tag}-{n}"),
            })
            .find(|c| !self.list.iter().any(|h| h.code.eq_ignore_ascii_case(c)))
            .unwrap_or(tag);
        self.list.push(Caption {
            name: if name.is_empty() {
                code.clone()
            } else {
                name.chars().take(80).collect()
            },
            code,
            url,
            listed,
        });
    }

    pub(super) fn done(self) -> Vec<Caption> {
        self.list
    }
}

/// Those an HLS master playlist's `lines`, from `at`, name.
pub(super) fn of_hls(lines: &[&str], at: &Url) -> Vec<Caption> {
    let mut found = Found::default();
    for l in lines.iter().filter_map(|l| l.strip_prefix("#EXT-X-MEDIA:")) {
        let a = crate::pieces::attributes(l);
        let of = |k: &str| a.get(k).map(String::as_str);
        if of("TYPE") != Some("SUBTITLES") {
            continue;
        }
        let url = of("URI")
            .and_then(|u| at.join(u).ok())
            .filter(|u| matches!(u.scheme(), "http" | "https"));
        if let Some(url) = url {
            let forced = of("FORCED").is_some_and(|f| f.eq_ignore_ascii_case("YES"));
            found.add(of("LANGUAGE"), of("NAME"), forced, url, true);
        }
    }
    found.done()
}

impl Caption {
    /// As `resolve` tells a page's languages.
    pub fn track(&self) -> crate::resolve::Track {
        crate::resolve::Track {
            code: self.code.clone(),
            name: self.name.clone(),
            translated: false,
            into: None,
            from: None,
            heard: false,
        }
    }

    /// Its words as a SubRip file's, asked for as `asked` says (`own`: the stream's manifest,
    /// which the browser's cookie header was for).
    pub async fn srt(
        &self,
        own: &Url,
        asked: &Asked,
        opts: &mdm_engine::Options,
    ) -> Result<String, Refused> {
        let other = |why: &str| Refused::Other(why.to_owned());
        let files = match self.listed {
            false => vec![self.url.clone()],
            true => {
                let (at, list) = text(&self.url, own, asked, opts).await?;
                let pieces = crate::pieces::hls(&list, &at, None, None)
                    .map_err(|_| other("their list can't be read"))?;
                if pieces.iter().any(|p| p.key.is_some()) {
                    return Err(other("they are encrypted"));
                }
                // (Parts of one file are that file, whole.)
                let mut files: Vec<Url> = pieces.into_iter().map(|p| p.url).collect();
                files.dedup();
                files
            }
        };
        if files.is_empty() || files.len() > MAX_FILES {
            return Err(other("their list can't be read"));
        }
        let n = files.len();
        let mut coming = futures::stream::iter(files)
            .map(|url| async move { one(&url, own, asked, opts).await })
            .buffered(AT_ONCE);
        let (mut parts, mut size, mut gone) = (Vec::with_capacity(n), 0, 0);
        while let Some(part) = coming.next().await {
            match part? {
                Some(bytes) => {
                    size += bytes.len();
                    if size > MAX_ALL {
                        return Err(other("they are too big"));
                    }
                    parts.push(String::from_utf8_lossy(&bytes).into_owned());
                }
                None => gone += 1,
            }
        }
        // A few seconds without words are better than none at all.
        if gone * 10 > n {
            return Err(Refused::Dead(404));
        }
        srt_of(&parts).ok_or_else(|| other("what the server sent isn't subtitles DDM can read"))
    }
}

/// One of its files; None when the server has it no more.
async fn one(
    url: &Url,
    own: &Url,
    asked: &Asked,
    opts: &mdm_engine::Options,
) -> Result<Option<Vec<u8>>, Refused> {
    let mut wait = Duration::from_millis(500);
    for _ in 1..TRIES {
        match fetch::bytes(url, own, asked, opts, MAX_FILE).await {
            Ok(b) => return Ok(Some(b)),
            Err(Refused::Dead(404 | 410)) => return Ok(None),
            Err(e @ Refused::Dead(_)) => return Err(e),
            Err(_) => tokio::time::sleep(wait).await,
        }
        wait *= 3;
    }
    fetch::bytes(url, own, asked, opts, MAX_FILE)
        .await
        .map(Some)
}

/// One thing said, in milliseconds.
#[derive(Debug, PartialEq, Eq)]
struct Cue {
    from: i64,
    to: i64,
    words: String,
}

/// `h:mm:ss.mmm` or `mm:ss.mmm` in milliseconds.
fn ms(t: &str) -> Option<i64> {
    let (clock, fraction) = t.trim().split_once('.')?;
    if fraction.len() != 3 {
        return None;
    }
    let number = |s: &str| -> Option<i64> {
        (!s.is_empty() && s.len() <= 6 && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse().ok())?
    };
    let parts: Vec<&str> = clock.split(':').collect();
    let secs = match parts.as_slice() {
        [h, m, s] => number(h)? * 3600 + number(m)? * 60 + number(s)?,
        [m, s] => number(m)? * 60 + number(s)?,
        _ => return None,
    };
    Some(secs * 1000 + number(fraction)?)
}

/// A cue's times, on its first line (`00:01.000 --> 00:04.000 line:90%`).
fn times(line: &str) -> Option<(i64, i64)> {
    let (from, to) = line.split_once("-->")?;
    Some((ms(from)?, ms(to.split_whitespace().next()?)?))
}

/// `X-TIMESTAMP-MAP=LOCAL:00:00:00.000,MPEGTS:900000`: the stream's clock (90 kHz) at a moment
/// of the file's own.
fn clock_of(line: &str) -> Option<(i64, i64)> {
    let map = line.strip_prefix("X-TIMESTAMP-MAP=")?;
    let of = |key: &str| map.split(',').find_map(|p| p.trim().strip_prefix(key));
    let stream: i64 = of("MPEGTS:")?.trim().parse().ok()?;
    Some((stream, ms(of("LOCAL:")?)?))
}

/// How much later clock `a` is than `b`, in milliseconds (it starts again every 26.5 hours).
fn later(a: i64, b: i64) -> i64 {
    const AROUND: i64 = 1 << 33;
    let d = a.wrapping_sub(b).rem_euclid(AROUND);
    (if d > AROUND / 2 { d - AROUND } else { d }) / 90
}

/// A line's words without WebVTT's marks, but for slanted, bold and underlined ones, which
/// SubRip has too.
fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let Some(end) = rest[i..].find('>') else {
            rest = "";
            break;
        };
        let mark = &rest[i + 1..i + end];
        let (close, name) = match mark.strip_prefix('/') {
            Some(n) => ("/", n),
            None => ("", mark),
        };
        let name = name.split(['.', ' ', '\t']).next().unwrap_or("");
        if matches!(name, "i" | "b" | "u") {
            out.push_str(&format!("<{close}{name}>"));
        }
        rest = &rest[i + end + 1..];
    }
    out.push_str(rest);
    for (mark, is) in [
        ("&lrm;", "\u{200e}"),
        ("&rlm;", "\u{200f}"),
        ("&nbsp;", "\u{a0}"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ] {
        if out.contains('&') {
            out = out.replace(mark, is);
        }
    }
    out
}

/// What is said in `parts`, one WebVTT file after another, on the first one's clock: each file's
/// own times moved to where the stream's clock says it is. What two files share (a line said
/// across their border) is there once. None: not one of them is WebVTT.
fn cues(parts: &[String]) -> Option<Vec<Cue>> {
    let mut out: Vec<Cue> = Vec::new();
    let mut had: HashSet<(i64, i64, String)> = HashSet::new();
    let mut first: Option<(i64, i64)> = None;
    let mut any = false;
    for part in parts {
        let text = part
            .trim_start_matches('\u{feff}')
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        if !text.starts_with("WEBVTT") {
            continue;
        }
        any = true;
        let mut shift = 0;
        let mut lines = text.lines().peekable();
        while let Some(line) = lines.next() {
            if let Some(clock) = clock_of(line) {
                let from = *first.get_or_insert(clock);
                shift = later(clock.0, from.0) - (clock.1 - from.1);
                continue;
            }
            let Some((from, to)) = times(line) else {
                continue;
            };
            let mut words: Vec<String> = Vec::new();
            while let Some(l) = lines.next_if(|l| !l.trim().is_empty() && times(l).is_none()) {
                words.push(plain(l));
            }
            let cue = Cue {
                from: (from + shift).max(0),
                to: to + shift,
                words: words.join("\n").trim().to_owned(),
            };
            if cue.to > cue.from
                && !cue.words.is_empty()
                && had.insert((cue.from, cue.to, cue.words.clone()))
            {
                out.push(cue);
            }
        }
    }
    out.sort_by_key(|c| c.from);
    // One cut in two at a border, or told again in the next file from there on: one line.
    let mut whole: Vec<Cue> = Vec::with_capacity(out.len());
    for c in out {
        match whole.last_mut() {
            Some(l) if l.words == c.words && c.from <= l.to + 1 => l.to = l.to.max(c.to),
            _ => whole.push(c),
        }
    }
    any.then_some(whole)
}

/// `parts`, WebVTT files one after another, as one SubRip file. None: they say nothing.
fn srt_of(parts: &[String]) -> Option<String> {
    let cues = cues(parts).filter(|c| !c.is_empty())?;
    let clock = |t: i64| {
        let s = t / 1000;
        format!(
            "{:02}:{:02}:{:02},{:03}",
            s / 3600,
            s / 60 % 60,
            s % 60,
            t % 1000
        )
    };
    let mut out = String::new();
    for (i, c) in cues.iter().enumerate() {
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            i + 1,
            clock(c.from),
            clock(c.to),
            c.words
        ));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|t| (*t).to_owned()).collect()
    }

    #[test]
    fn the_languages_a_playlist_lists_are_offered_once_each() {
        let text = "#EXTM3U\n\
            #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"hi\",NAME=\"English\",LANGUAGE=\"en\",URI=\"en.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"lo\",NAME=\"English\",LANGUAGE=\"en\",URI=\"en.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"hi\",NAME=\"English (described)\",LANGUAGE=\"en\",URI=\"cc.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"hi\",NAME=\"English\",LANGUAGE=\"en\",FORCED=YES,URI=\"f.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"hi\",NAME=\"../Deutsch\",URI=\"/de.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"hi\",NAME=\"None\",LANGUAGE=\"fr\"\n\
            #EXT-X-MEDIA:TYPE=CLOSED-CAPTIONS,GROUP-ID=\"cc\",NAME=\"CC\",INSTREAM-ID=\"CC1\"\n";
        let lines: Vec<&str> = text.lines().collect();
        let at = Url::parse("https://v.example/a/master.m3u8").unwrap();
        let found = of_hls(&lines, &at);
        let codes: Vec<&str> = found.iter().map(|c| c.code.as_str()).collect();
        assert_eq!(codes, ["en", "en-2", "en-forced", "deutsch"]);
        assert_eq!(found[1].name, "English (described)");
        assert_eq!(found[3].url.as_str(), "https://v.example/de.m3u8");
    }

    #[test]
    fn many_short_files_make_one_with_every_line_once() {
        // Each file's times are its own; the stream's clock says where it is. The second line is
        // said across the border: whole in both files.
        let srt = srt_of(&parts(&[
            "WEBVTT\r\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\r\n\r\n\
             1\r\n00:01.000 --> 00:02.500 line:90%\r\n<v Ann>Good <i>morning</i>.\r\n\r\n\
             00:05.000 --> 00:07.000\r\nTea &amp; toast?\r\n",
            "WEBVTT\nX-TIMESTAMP-MAP=LOCAL:00:00:00.000,MPEGTS:1440000\n\n\
             NOTE nothing to read\n\n\
             00:00:00.000 --> 00:00:01.000\n- Yes.\n- <c.yellow>No.</c>\n",
        ]))
        .unwrap();
        assert_eq!(
            srt,
            "1\n00:00:01,000 --> 00:00:02,500\nGood <i>morning</i>.\n\n\
             2\n00:00:05,000 --> 00:00:07,000\nTea & toast?\n\n\
             3\n00:00:06,000 --> 00:00:07,000\n- Yes.\n- No.\n\n"
        );
    }

    #[test]
    fn a_line_cut_or_told_twice_at_a_border_is_one_line() {
        let twice = "WEBVTT\n\n01:05.000 --> 01:07.000\nAcross\n";
        let cut = "WEBVTT\n\n01:07.000 --> 01:08.000\nAcross\n\n01:09.000 --> 01:10.000\nAcross\n";
        let c = cues(&parts(&[twice, twice, cut])).unwrap();
        let at: Vec<(i64, i64)> = c.iter().map(|c| (c.from, c.to)).collect();
        assert_eq!(at, [(65_000, 68_000), (69_000, 70_000)]);
    }

    #[test]
    fn the_stream_s_clock_may_start_again() {
        let full = 1i64 << 33;
        assert_eq!(later(90_000, full - 90_000), 2_000);
        assert_eq!(later(full - 90_000, 90_000), -2_000);
        assert_eq!(later(900_000, 900_000), 0);
    }

    #[test]
    fn what_isn_t_subtitles_is_told_from_them() {
        assert_eq!(
            srt_of(&parts(&["<!doctype html><p>00:01.000 --> 00:02.000"])),
            None
        );
        // Words there are none.
        assert_eq!(srt_of(&parts(&["WEBVTT\n\n"])), None);
        // Times that aren't, marks left open: nothing breaks.
        let c = cues(&parts(&[
            "WEBVTT\n\n99999999:00:00.000 --> 00:02.000\nno\n\n00:03.000 --> 00:02.000\nno\n\n\
             00:01.000 --> 00:02.000\na <b>b</b> <i c\n",
        ]))
        .unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].words, "a <b>b</b>");
    }
}
