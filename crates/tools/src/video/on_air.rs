//! A live broadcast's recording goes on by itself for as long as the broadcast is on the air.
//!
//! A run that ended, even "well", doesn't say the broadcast is over: the program that records it
//! ends so when the broadcast's list of pieces couldn't be had twice in a row, a few seconds'
//! trouble. So after every run the page is looked up again: still on the air (and its list of
//! pieces not closed), it is recorded on at once, and what came before is joined with it at the
//! end (recorded.rs). Only the page, the list, the person's Stop or [`Breaks`]' patience ends it.

use super::*;

/// What a recording gone on with is told when its broadcast is over after all
/// (`recorded::broadcast_over` knows these words).
pub(super) const OVER: &str = "the live broadcast has ended";

/// How long DDM waits before it goes on, each time nothing good came since the last: at once
/// first, a live broadcast doesn't wait.
const WAITS: [u64; 6] = [0, 2, 5, 10, 20, 30];
/// A run that recorded this long went well: what breaks off after it is a new trouble.
const GOOD: Duration = Duration::from_secs(60);
/// How often at least a passing trouble is tried again, however long ago it began (a computer
/// that slept meanwhile).
const LEAST: u32 = 3;
/// How often what another try seldom mends is tried again (the site refuses), and any trouble
/// while nothing is recorded yet.
const TRIES: u32 = 5;

/// Why a run was ended that nothing more came of ([`still`]).
pub(super) const NOTHING_CAME: &str = "nothing more came of the broadcast for";

/// For how long nothing more may come of a broadcast before its run is ended: well over the
/// length of a piece, and what the helper's own time-outs take (the tests' shorter patience is
/// this one's too).
pub(super) fn still() -> Duration {
    Duration::from_secs(90).min(crate::streams::patience())
}

/// What comes after a run of a recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Next {
    /// The broadcast is looked up again, and recorded on if it is still on the air.
    Again,
    /// Stopped meanwhile.
    Stopped,
    /// It broke off too often, or for too long.
    Enough,
    /// Nothing is recorded, and it isn't a passing trouble: a failure like any download's.
    Failed,
}

/// The troubles a recording had since it last went well.
#[derive(Debug, Default)]
pub(super) struct Breaks {
    count: u32,
    since: Option<Instant>,
}

impl Breaks {
    /// How long to wait before going on after a run that recorded for `ran`. `kept`: something is
    /// recorded, now or before; `passing`: a trouble that goes by itself; it goes on for
    /// `patience`. None: no more.
    fn wait(
        &mut self,
        ran: Duration,
        kept: bool,
        passing: bool,
        patience: Duration,
    ) -> Option<Duration> {
        if ran >= GOOD {
            *self = Breaks::default();
        }
        let since = *self.since.get_or_insert_with(Instant::now);
        let wait = WAITS[(self.count as usize).min(WAITS.len() - 1)];
        self.count += 1;
        let again = if kept && passing {
            self.count <= LEAST || since.elapsed() < patience
        } else {
            self.count <= TRIES
        };
        again.then(|| Duration::from_secs(wait))
    }

    /// After a run of `rec` that ended with `error` (None: as if the broadcast were over), and
    /// the wait before the next.
    pub(super) fn next(
        &mut self,
        rec: &Recording,
        error: Option<&str>,
        progress: &Mutex<Progress>,
    ) -> Next {
        let (ran, kept) = rec.last_run();
        let passing = error.is_none_or(passing);
        if !kept && !passing {
            return Next::Failed;
        }
        let Some(wait) = self.wait(ran, kept, passing, crate::streams::patience()) else {
            return Next::Enough;
        };
        // Said once for each trouble, not for each try.
        if let Some(e) = error.filter(|_| self.count == 1) {
            let what = if kept {
                "The recording broke off"
            } else {
                "The broadcast couldn't be reached"
            };
            note(progress, format!("{what}: {e}; DDM goes on with it"));
        }
        rec.broke_off();
        {
            let mut p = progress.lock().unwrap();
            p.speed = 0.0;
            p.finishing = false;
        }
        match pause(wait, progress) {
            true => Next::Again,
            false => Next::Stopped,
        }
    }
}

/// Whether `error` is one that goes by itself: the network's, or a server's that has too much to
/// do (the words of yt-dlp, of the system and of ffmpeg).
pub(super) fn passing(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    servers::cut_off(&lower)
        || !servers::unreachable_in(error).is_empty()
        || [
            "timed out",
            "time-out",
            "timeout",
            // ffmpeg's ETIMEDOUT on Windows, which it has no words for.
            "error number -138",
            // Windows' connection errors (10050 to 10065), and its names not found.
            "winerror 1005",
            "winerror 1006",
            "errno 1100",
            "connection refused",
            "can't connect",
            "unable to connect",
            "failed to resolve",
            "getaddrinfo",
            "name resolution",
            "is unreachable",
            "no route to host",
            "end of file",
            "input/output error",
            "no network",
            NOTHING_CAME,
            "http error 429",
            "http error 5",
            "answered 5",
            "5xx server error",
        ]
        .iter()
        .any(|w| lower.contains(w))
}

/// The lists of pieces of the formats `took` names (`137+251`) on the page `info`.
fn lists<'a>(
    info: &'a Value,
    took: &'a str,
) -> impl Iterator<Item = (&'a str, crate::direct::Asked)> + 'a {
    let ids = took.split_whitespace().next().unwrap_or_default();
    info.get("formats")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(move |f| {
            let text = |k: &str| f.get(k).and_then(Value::as_str);
            text("protocol").is_some_and(|p| p.starts_with("m3u8"))
                && text("format_id").is_some_and(|id| ids.split('+').any(|i| i == id))
        })
        .filter_map(|f| {
            let header = |name: &str| {
                let all = f.get("http_headers")?.as_object()?;
                let (_, v) = all.iter().find(|(k, _)| k.eq_ignore_ascii_case(name))?;
                v.as_str().map(str::to_owned)
            };
            let asked = crate::direct::Asked {
                referer: header("referer"),
                user_agent: header("user-agent"),
                ..Default::default()
            };
            Some((f.get("url")?.as_str()?, asked))
        })
}

/// Whether the list of pieces of what was recorded (`took`) is closed: the broadcast is over,
/// though its page may say "live" a while longer, and the whole list would be recorded again. A
/// list that can't be had says nothing.
pub(super) fn closed(info: &Value, took: &str, engine: &crate::streams::Engine) -> bool {
    lists(info, took).any(|(url, asked)| {
        let Ok(url) = url::Url::parse(url) else {
            return false;
        };
        let text = engine.handle.block_on(async {
            let asks = crate::direct::text(&url, &url, &asked, &engine.opts);
            tokio::time::timeout(Duration::from_secs(10), asks).await
        });
        matches!(text, Ok(Ok((_, t))) if t.contains("#EXTINF") && t.contains("#EXT-X-ENDLIST"))
    })
}

/// What the program that records (ffmpeg, started by yt-dlp) is told for the broadcast on the
/// page `info`: a request without an answer is given up and asked again, where it waited for
/// ever; a piece that fails is asked for again before it is left out; and it says why it fails.
pub(super) fn steady(info: &Value) -> Vec<String> {
    let protocols = || {
        info.get("formats")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|f| f.get("protocol")?.as_str())
    };
    let mut out = vec!["--downloader-args".into(), "ffmpeg:-loglevel error".into()];
    // Each option only where that program knows it: it starts nothing with one it doesn't.
    if protocols().any(|p| p.starts_with("rtsp") || p.starts_with("mms")) {
        return out;
    }
    let mut input = format!("{}-rw_timeout 10000000", proc::FFMPEG_INPUT);
    if protocols().next().is_some() && protocols().all(|p| p.starts_with("m3u8")) {
        input.push_str(" -seg_max_retry 3");
    }
    out.extend(["--downloader-args".into(), input]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn it_goes_on_at_once_then_waits_longer() {
        let long = Duration::from_secs(3600);
        let mut b = Breaks::default();
        let waits: Vec<u64> = (0..8)
            .map(|_| b.wait(Duration::ZERO, true, true, long).unwrap().as_secs())
            .collect();
        assert_eq!(waits, [0, 2, 5, 10, 20, 30, 30, 30]);
        // It recorded well for a while: the next trouble is a new one.
        assert_eq!(b.wait(GOOD, true, true, long), Some(Duration::ZERO));
        // Short runs in between are the same trouble still.
        let few = Duration::from_secs(12);
        assert_eq!(b.wait(few, true, true, long), Some(Duration::from_secs(2)));
    }

    #[test]
    fn it_gives_up_in_the_end() {
        let tries = |kept: bool, passing: bool| {
            let mut b = Breaks::default();
            (0..100)
                .take_while(|_| {
                    b.wait(Duration::ZERO, kept, passing, Duration::ZERO)
                        .is_some()
                })
                .count() as u32
        };
        assert_eq!(tries(true, true), LEAST, "its patience over");
        assert_eq!(tries(true, false), TRIES, "the site refuses");
        assert_eq!(tries(false, true), TRIES, "never reached");
    }

    #[test]
    fn passing_troubles_are_known_by_their_words() {
        for e in [
            "yt-dlp failed: unable to download video data: HTTP Error 503: Service Unavailable",
            "yt-dlp failed: ffmpeg exited with code 4294967158 (Error opening input: Error number -138 occurred)",
            "Failed to resolve 'live.example' ([Errno 11001] getaddrinfo failed)",
            "<urlopen error [WinError 10060] ...>",
            "Connection reset by peer",
            "The read operation timed out",
        ] {
            assert!(passing(e), "{e}");
        }
        for e in [
            "yt-dlp failed: HTTP Error 403: Forbidden",
            "This video is private",
            "Unsupported URL",
        ] {
            assert!(!passing(e), "{e}");
        }
    }

    fn page(protocols: &[&str]) -> Value {
        let formats: Vec<Value> = protocols
            .iter()
            .enumerate()
            .map(|(i, p)| {
                json!({"format_id": i.to_string(), "protocol": p,
                       "url": format!("https://live.example/{i}.m3u8"),
                       "http_headers": {"Referer": "https://live.example/"}})
            })
            .collect();
        json!({ "is_live": true, "formats": formats })
    }

    #[test]
    fn the_list_of_what_was_recorded_is_the_one_read() {
        let page = page(&["m3u8_native", "m3u8", "https"]);
        let of =
            |took: &str| -> Vec<String> { lists(&page, took).map(|(u, _)| u.to_owned()).collect() };
        assert_eq!(of("1 640x360"), ["https://live.example/1.m3u8"]);
        assert_eq!(of("0+1 640x360").len(), 2);
        assert!(of("2").is_empty() && of("").is_empty());
        let (_, asked) = lists(&page, "0").next().unwrap();
        assert_eq!(asked.referer.as_deref(), Some("https://live.example/"));
    }

    /// An option the recording program doesn't know for an address would stop it: each only where
    /// it has a meaning.
    #[test]
    fn only_options_it_knows_are_given() {
        let input = |protocols: &[&str]| {
            steady(&page(protocols))
                .into_iter()
                .find_map(|a| a.strip_prefix(proc::FFMPEG_INPUT).map(str::to_owned))
        };
        assert_eq!(
            input(&["m3u8_native", "m3u8"]).as_deref(),
            Some("-rw_timeout 10000000 -seg_max_retry 3")
        );
        assert_eq!(
            input(&["m3u8", "rtmp"]).as_deref(),
            Some("-rw_timeout 10000000")
        );
        assert_eq!(input(&[]).as_deref(), Some("-rw_timeout 10000000"));
        assert_eq!(input(&["m3u8", "rtsp"]), None);
    }
}
