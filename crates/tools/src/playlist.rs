//! A page's list of videos (#69): a playlist, a channel, an album. Listed by yt-dlp flat (each
//! entry its address, title and length, no video looked up) and lazily (`--lazy-playlist`: each
//! entry printed as yt-dlp reads it, one JSON line, never the whole list as one document), so a
//! list of six and one of six thousand cost the same to start, the window shows them as they
//! come, and the listing can be stopped at any point.
//!
//! Bounded on purpose: at most [`MAX_ENTRIES`] entries are kept, a line longer than
//! [`MAX_LINE`] is skipped, and nothing here recurses.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::Deserialize;

use crate::proc::{self, ProcError, Spawned};

/// Entries kept at most (about 200 bytes each: a few MB). YouTube's own playlists stop at
/// 5,000; a channel is listed a page at a time ([`PAGE`]).
pub const MAX_ENTRIES: usize = 20_000;
/// A flat entry is a few hundred bytes; a line far past that is not one.
const MAX_LINE: usize = 256 * 1024;
/// A list whose size isn't known (a channel: its newest first) is listed this many at a time.
pub const PAGE: u64 = 50;

/// One video of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Its place in the list, from 1.
    pub index: u64,
    /// The video's own page (what a download looks up).
    pub url: String,
    pub title: String,
    /// Seconds, when the site says.
    pub duration: Option<f64>,
    /// Private, deleted or otherwise not downloadable, by what the site lists.
    pub unavailable: bool,
    /// A list itself (a channel's playlist among its playlists), not a video.
    pub list: bool,
}

/// Where a listing is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    /// Entries listed so far.
    pub listed: usize,
    /// The list's size, when the site says.
    pub total: Option<u64>,
    /// The list's title, from its entries.
    pub title: Option<String>,
    /// yt-dlp has finished (or was stopped).
    pub done: bool,
    /// More were there than [`MAX_ENTRIES`]: the listing stopped there.
    pub capped: bool,
    /// Why it broke off. None once `done`: the site gave all it lists (fewer than `total` when
    /// it keeps some to itself, private or deleted ones).
    pub error: Option<String>,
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
    playlist_index: Option<u64>,
    playlist_count: Option<u64>,
    playlist_title: Option<String>,
    availability: Option<String>,
}

/// Titles YouTube gives the entries it won't show.
const GONE: [&str; 3] = ["[Private video]", "[Deleted video]", "[Unavailable video]"];

/// A length as a clock reads it: `9:18`, `1:02:05`.
pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// One line of `--flat-playlist -j`: the entry, and what it says of the list.
fn parse_line(line: &[u8], fallback_index: u64) -> Option<(Entry, Option<u64>, Option<String>)> {
    let raw: RawEntry = serde_json::from_slice(line).ok()?;
    let url = raw
        .webpage_url
        .or(raw.url)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))?;
    let title = raw
        .title
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .or(raw.id)
        .unwrap_or_else(|| url.clone());
    let unavailable = GONE.contains(&title.as_str())
        || matches!(
            raw.availability.as_deref(),
            Some("private" | "premium_only" | "subscriber_only" | "needs_auth")
        );
    let list = raw.kind.as_deref() == Some("playlist")
        || raw
            .ie_key
            .is_some_and(|k| k.eq_ignore_ascii_case("YoutubeTab"));
    Some((
        Entry {
            index: raw.playlist_index.unwrap_or(fallback_index),
            url,
            title,
            duration: raw.duration.filter(|d| d.is_finite() && *d >= 0.0),
            unavailable,
            list,
        },
        raw.playlist_count,
        raw.playlist_title,
    ))
}

#[derive(Default)]
struct Shared {
    entries: Vec<Entry>,
    progress: Progress,
}

/// A listing running in the background: entries come in as yt-dlp prints them.
pub struct Listing {
    shared: Arc<Mutex<Shared>>,
    child: Arc<Mutex<Option<Spawned>>>,
}

impl Listing {
    /// List `url`'s entries `from` to `to` (from 1; `to` None: to the end), flat and lazily.
    pub fn start(
        exe: &Path,
        url: &str,
        browser: &proc::FromBrowser,
        from: u64,
        to: Option<u64>,
    ) -> Result<Listing, ProcError> {
        let from = from.max(1);
        let range = match to {
            Some(t) => format!("{from}:{}", t.max(from)),
            None => format!("{from}:"),
        };
        let mut args: Vec<String> = [
            "--flat-playlist",
            "--lazy-playlist",
            "-j",
            "--playlist-items",
            &range,
        ]
        .map(String::from)
        .to_vec();
        // Checked now (a wrong argument is said at once); the cookie file written, and yt-dlp
        // started, on the listing's own thread (#743: the temporary folder and the program may
        // be on a drive slow to answer; the window asks for the list).
        let prepared = browser.prepare(url)?;
        proc::safe(url)?;
        let (exe, url) = (exe.to_owned(), url.to_owned());
        let shared = Arc::new(Mutex::new(Shared::default()));
        let child = Arc::new(Mutex::new(None));
        {
            let (shared, child) = (shared.clone(), child.clone());
            std::thread::spawn(move || {
                let started = prepared.write().and_then(|(theirs, cookies)| {
                    args.extend(theirs);
                    let cmd = proc::ytdlp(&exe, &[], &proc::answering(&args), &url)?;
                    Ok((proc::spawn(cmd, "yt-dlp")?, cookies))
                });
                let (mut spawned, _cookies) = match started {
                    Ok(started) => started,
                    Err(e) => {
                        let mut sh = shared.lock().unwrap_or_else(|e| e.into_inner());
                        sh.progress.error = Some(e.to_string());
                        sh.progress.done = true;
                        return;
                    }
                };
                let stdout = spawned.child.stdout.take().expect("piped");
                {
                    // Cancelled while it started (`cancel` says so before it looks for one to
                    // end): ended at once.
                    let mut slot = child.lock().unwrap_or_else(|e| e.into_inner());
                    if shared
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .progress
                        .done
                    {
                        spawned.kill();
                        return;
                    }
                    *slot = Some(spawned);
                }
                read(
                    proc::reading(stdout, proc::has_ended(&child)),
                    &shared,
                    from,
                );
                // yt-dlp's end: its own failure (a wrong address, a site that stopped answering).
                let capped = shared
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .progress
                    .capped;
                // Capped, nobody reads it any more: ended, not waited for.
                if capped && let Some(s) = child.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
                {
                    s.kill();
                }
                // Polled with the lock free in between, so `cancel` never waits on it.
                let failure = loop {
                    let mut slot = child.lock().unwrap_or_else(|e| e.into_inner());
                    let Some(s) = slot.as_mut() else {
                        break None;
                    };
                    match s.child.try_wait() {
                        // Its last words read outside the lock (`failure` may wait for them).
                        Ok(Some(st)) => {
                            let ended = slot.take().expect("checked");
                            drop(slot);
                            break if st.success() {
                                gave_up(&ended.last_words())
                            } else {
                                Some(ended.failure().to_string())
                            };
                        }
                        Ok(None) => {}
                        Err(_) => break None,
                    }
                    drop(slot);
                    std::thread::sleep(std::time::Duration::from_millis(100));
                };
                child.lock().unwrap_or_else(|e| e.into_inner()).take();
                let mut sh = shared.lock().unwrap_or_else(|e| e.into_inner());
                // Told even part-way (a site that stopped answering): what was listed stays, and
                // the window says where it stopped. Stopped by us (capped, cancelled) or all of
                // it here: no error.
                let end = to.or(sh.progress.total);
                let last = sh.entries.last().map_or(0, |e| e.index);
                if !sh.progress.capped && end.is_none_or(|end| last < end) {
                    sh.progress.error = failure;
                }
                sh.progress.done = true;
            });
        }
        Ok(Listing { shared, child })
    }

    pub fn progress(&self) -> Progress {
        self.shared.lock().unwrap().progress.clone()
    }

    /// The entries listed after the first `seen` (the window takes them as they come).
    pub fn entries_from(&self, seen: usize) -> Vec<Entry> {
        let sh = self.shared.lock().unwrap();
        sh.entries
            .get(seen..)
            .map(<[Entry]>::to_vec)
            .unwrap_or_default()
    }

    /// Stop listing (what was listed stays).
    pub fn cancel(&self) {
        // Said first: one starting meanwhile ends itself (`start`'s thread).
        self.shared.lock().unwrap().progress.done = true;
        if let Some(mut s) = self.child.lock().unwrap().take() {
            s.kill();
        }
    }
}

impl Drop for Listing {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// How many lists one window counts at most ([`Counts`]): each is a question to the site.
pub const MAX_COUNTED: usize = 200;

/// A list's place among those asked about, and how many videos it has (None: the site didn't
/// say).
pub type Count = (usize, Option<u64>);

/// How many videos each of several lists has: a channel's page of playlists names them without
/// a count. Asked one after another, beside the window, until it is dropped.
pub struct Counts {
    found: Arc<Mutex<Vec<Count>>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

impl Counts {
    /// Count `lists` (each a number of the caller's and its page), the first [`MAX_COUNTED`];
    /// `came` is called after each.
    pub fn start(
        exe: &Path,
        browser: &proc::FromBrowser,
        lists: Vec<(usize, String)>,
        came: impl Fn() + Send + 'static,
    ) -> Counts {
        let counts = Counts {
            found: Arc::default(),
            stop: Arc::default(),
        };
        let (found, stop) = (counts.found.clone(), counts.stop.clone());
        let (exe, browser) = (exe.to_owned(), browser.clone());
        std::thread::spawn(move || {
            for (n, page) in lists.into_iter().take(MAX_COUNTED) {
                let total =
                    match crate::resolve::look_up_kept_until(&exe, &page, &browser, Some(&stop)) {
                        Ok((crate::resolve::Looked::List(l), _)) => l.total,
                        Ok(_) | Err(_) => None,
                    };
                if stop.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                found
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push((n, total));
                came();
            }
        });
        counts
    }

    /// The counts that came since the last call.
    pub fn take(&self) -> Vec<Count> {
        std::mem::take(&mut *self.found.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl Drop for Counts {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Why a listing that ended well stopped part-way all the same, from the last lines yt-dlp said:
/// a page of the list that came without its videos, asked for a few times, is only a warning to
/// it ("Incomplete data received. Giving up after 3 retries"), and the list ends there.
fn gave_up(last_words: &str) -> Option<String> {
    last_words
        .lines()
        .rev()
        .filter_map(|l| l.strip_prefix("WARNING:"))
        .map(str::trim)
        .find(|w| {
            let w = w.to_ascii_lowercase();
            w.contains("giving up after")
                || (w.contains("incomplete data received") && !w.contains("retrying"))
        })
        .map(str::to_owned)
}

/// Read yt-dlp's lines into `shared` until it ends, the list is capped, or it's stopped.
fn read(stdout: impl Read, shared: &Mutex<Shared>, from: u64) {
    let mut reader = BufReader::new(stdout);
    let mut buf = Vec::new();
    let mut next_index = from;
    loop {
        buf.clear();
        // A line read up to MAX_LINE; the rest of a longer one is skipped.
        let n = match (&mut reader)
            .take(MAX_LINE as u64)
            .read_until(b'\n', &mut buf)
        {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        if n == MAX_LINE && buf.last() != Some(&b'\n') {
            let mut skip = Vec::new();
            let _ = reader.read_until(b'\n', &mut skip);
            continue;
        }
        let Some((entry, total, title)) = parse_line(&buf, next_index) else {
            continue;
        };
        next_index = entry.index.saturating_add(1);
        let mut sh = shared.lock().unwrap();
        if sh.progress.done {
            return;
        }
        if sh.entries.len() >= MAX_ENTRIES {
            sh.progress.capped = true;
            return;
        }
        if sh.progress.total.is_none() {
            sh.progress.total = total;
        }
        if sh.progress.title.is_none() {
            sh.progress.title = title.filter(|t| !t.trim().is_empty());
        }
        sh.entries.push(entry);
        sh.progress.listed = sh.entries.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = r#"{"_type": "url", "ie_key": "Youtube", "id": "Zezt6EsG9WE", "url": "https://www.youtube.com/watch?v=Zezt6EsG9WE", "title": "NASA Moon Base", "duration": 558, "playlist_index": 7, "playlist_count": 3912, "playlist_title": "NASA - Videos"}"#;

    #[test]
    fn lengths_read_as_clocks() {
        assert_eq!(clock(558.0), "9:18");
        assert_eq!(clock(3725.4), "1:02:05");
        assert_eq!(clock(7.0), "0:07");
    }

    #[test]
    fn an_entry_and_what_it_says_of_its_list() {
        let (e, total, title) = parse_line(LINE.as_bytes(), 1).unwrap();
        assert_eq!(e.index, 7);
        assert_eq!(e.url, "https://www.youtube.com/watch?v=Zezt6EsG9WE");
        assert_eq!(e.title, "NASA Moon Base");
        assert_eq!(e.duration, Some(558.0));
        assert!(!e.unavailable && !e.list);
        // A channel's playlist among its playlists: a list, named without its size.
        let playlist = r#"{"_type": "url", "ie_key": "YoutubeTab", "id": "PLa", "url": "https://www.youtube.com/playlist?list=PLa", "title": "Open movies"}"#;
        let (l, _, _) = parse_line(playlist.as_bytes(), 2).unwrap();
        assert!(l.list && l.index == 2 && l.title == "Open movies");
        assert_eq!(
            (total, title.as_deref()),
            (Some(3912), Some("NASA - Videos"))
        );
        // A private one is kept, marked; a line that is no entry (or no web address) isn't.
        let private = r#"{"url": "https://www.youtube.com/watch?v=x", "title": "[Private video]"}"#;
        let (p, _, _) = parse_line(private.as_bytes(), 9).unwrap();
        assert!(p.unavailable);
        assert_eq!(p.index, 9, "no index of its own: the one after the last");
        assert!(parse_line(b"not json", 1).is_none());
        assert!(parse_line(br#"{"url": "file:///etc/passwd", "title": "x"}"#, 1).is_none());
    }

    /// Thousands of lines, a giant one among them, and garbage: read in order, the giant one
    /// skipped, the list capped at MAX_ENTRIES, and quickly (no quadratic step).
    #[test]
    fn a_long_list_is_read_in_order_and_capped() {
        let mut text = String::new();
        for i in 1..=MAX_ENTRIES + 500 {
            text.push_str(&format!(
                r#"{{"url": "https://v.example/{i}", "title": "Video {i}", "playlist_index": {i}}}"#
            ));
            text.push('\n');
            if i == 3 {
                text.push_str(&format!(
                    "{{\"title\": \"{}\"}}\n",
                    "x".repeat(MAX_LINE * 2)
                ));
                text.push_str("garbage\n");
            }
        }
        let shared = Mutex::new(Shared::default());
        let t = std::time::Instant::now();
        read(text.as_bytes(), &shared, 1);
        let sh = shared.lock().unwrap();
        assert_eq!(sh.entries.len(), MAX_ENTRIES);
        assert!(sh.progress.capped);
        assert_eq!(
            sh.entries[3].title, "Video 4",
            "the giant line skipped, order kept"
        );
        assert!(
            t.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            t.elapsed()
        );
    }
}
