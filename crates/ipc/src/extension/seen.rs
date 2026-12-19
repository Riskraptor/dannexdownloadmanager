//! Which browsers' extension has reached DDM, and when: a small file in the data folder the
//! native host writes and the app reads.

use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Marks the data folder once a browser has started the host for the extension.
const SEEN: &str = "extension-seen";

/// The lines kept, the latest ones: a browser and a copy of the extension each.
const MAX_LINES: usize = 40;

/// A line whose time is this recent isn't written again for the time alone.
const FRESH: u64 = 60;

/// How long a host waits for another one writing the file (it takes a millisecond).
const LOCK_WAIT: Duration = Duration::from_millis(500);

/// One line of `extension-seen`: a browser (`capture::browser_named`) whose extension reached
/// the app, the extension's version (empty when unknown), which copy it is
/// ([`copy_of`](super::copy_of), empty from a host before copies were told apart), the day
/// (since 1970) it was last seen (0 when unknown), the second (`at`, since 1970; 0 from a host
/// before 2.5) and the browser's program (empty when unknown): browsers that say they are Chrome
/// are told apart by it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub browser: String,
    pub version: String,
    pub copy: String,
    pub day: u64,
    pub at: u64,
    pub program: String,
}

impl Seen {
    /// The same browser's: one that doesn't name its program may be any of its name.
    fn same_browser(&self, other: &Seen) -> bool {
        self.browser == other.browser
            && (self.program.is_empty()
                || other.program.is_empty()
                || same(&self.program, &other.program))
    }
}

/// Two programs' paths, as written by the same host.
fn same(a: &str, b: &str) -> bool {
    crate::capture::same_program(Path::new(a), Path::new(b))
}

/// Now, in seconds since 1970 (UTC).
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The extension's version as its message names it, if it is one (1 to 32 of `0-9 A-Z a-z . + -`,
/// as "0.6.5" or "0.7.0-rc.1"), else none: it goes into a file of tab-separated lines, where a tab
/// or a line break would add a field or a line of the sender's choosing.
pub fn clean_version(version: &str) -> &str {
    let ok = (1..=32).contains(&version.len())
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-'));
    if ok { version } else { "" }
}

/// A program's path as a field of the file, or none when it would break a line.
fn clean_program(program: Option<&Path>) -> String {
    program
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|p| p.len() <= 1024 && !p.chars().any(char::is_control))
        .unwrap_or_default()
}

/// The host, started by a browser (its `program`) for the extension: the extension is installed
/// there, and reached DDM now. The file holds one line per browser and copy, written only when
/// something in it changed or its time is a minute old. The browser's name and the copy are the
/// host's own words; the version is the message's, kept only if it is one ([`clean_version`]).
pub fn mark_seen(browser: &str, version: &str, copy: &str, program: Option<&Path>) {
    let Some(dir) = crate::data_dir() else {
        return;
    };
    let at = now();
    let entry = Seen {
        browser: browser.to_owned(),
        version: clean_version(version).to_owned(),
        copy: copy.to_owned(),
        day: at / 86_400,
        at,
        program: clean_program(program),
    };
    let _ = crate::private_dir(&dir);
    let _ = write_seen(&dir.join(SEEN), entry);
}

/// `entry` put into `file`, read and written under its lock: each browser has a host of its own,
/// and they all end at once when the computer shuts down.
fn write_seen(file: &Path, entry: Seen) -> std::io::Result<()> {
    let mut f = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(file)?;
    let start = Instant::now();
    while let Err(std::fs::TryLockError::WouldBlock) = f.try_lock() {
        if start.elapsed() > LOCK_WAIT {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut text = String::new();
    f.read_to_string(&mut text)?;
    // A browser that names itself in no way DDM knows leaves the mark itself, an empty file.
    if let Some(lines) = seen_with(parse_seen(&text), entry) {
        let text: String = lines.iter().map(line).collect();
        f.rewind()?;
        f.set_len(0)?;
        f.write_all(text.as_bytes())?;
    }
    f.unlock()
}

fn line(s: &Seen) -> String {
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\n",
        s.browser, s.version, s.copy, s.day, s.at, s.program
    )
}

/// `lines` with `entry` in them, or None when that changes nothing to keep. A line of the same
/// browser from a host that didn't tell copies or programs apart is the same install: replaced.
fn seen_with(mut lines: Vec<Seen>, mut entry: Seen) -> Option<Vec<Seen>> {
    if entry.browser.is_empty() {
        return None;
    }
    let ours = |s: &Seen, e: &Seen| s.copy == e.copy && s.same_browser(e);
    // The program not found this time: the one it was seen with last.
    if entry.program.is_empty()
        && let Some(known) = lines
            .iter()
            .filter(|s| ours(s, &entry))
            .max_by_key(|s| s.at)
    {
        entry.program.clone_from(&known.program);
    }
    let fresh = lines.iter().any(|s| {
        ours(s, &entry)
            && s.program == entry.program
            && s.version == entry.version
            && s.day == entry.day
            && s.at <= entry.at
            && entry.at - s.at < FRESH
    });
    if fresh {
        return None;
    }
    lines.retain(|s| !(ours(s, &entry) || (s.copy.is_empty() && s.same_browser(&entry))));
    lines.push(entry);
    // Written in the order they were seen: the first are the oldest.
    let extra = lines.len().saturating_sub(MAX_LINES);
    Some(lines.split_off(extra))
}

/// The lines of `extension-seen`. An older file holds a browser's name and version only, or
/// only its name.
fn parse_seen(text: &str) -> Vec<Seen> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut parts = l.split('\t');
            let mut next = || parts.next().unwrap_or_default();
            Seen {
                browser: next().to_owned(),
                version: next().to_owned(),
                copy: next().to_owned(),
                day: next().parse().unwrap_or(0),
                at: next().parse().unwrap_or(0),
                program: next().to_owned(),
            }
        })
        .collect()
}

/// Has any browser's extension reached the app?
pub fn seen() -> bool {
    crate::data_dir().is_some_and(|d| d.join(SEEN).exists())
}

/// The file's lines, read while no host writes it.
fn seen_lines() -> Vec<Seen> {
    let read = || -> std::io::Result<String> {
        let mut f = File::open(crate::data_dir().unwrap_or_default().join(SEEN))?;
        let start = Instant::now();
        while let Err(std::fs::TryLockError::WouldBlock) = f.try_lock_shared() {
            if start.elapsed() > LOCK_WAIT {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut text = String::new();
        f.read_to_string(&mut text)?;
        Ok(text)
    };
    read().map(|t| parse_seen(&t)).unwrap_or_default()
}

/// The browsers whose extension has reached the app, each once, with the version of its copy
/// seen last (empty when unknown).
pub fn seen_browsers() -> Vec<(String, String)> {
    let mut out: Vec<Seen> = Vec::new();
    for s in seen_lines() {
        match out.iter_mut().find(|b| b.browser == s.browser) {
            Some(known) if (s.day, s.at) >= (known.day, known.at) => *known = s,
            Some(_) => {}
            None => out.push(s),
        }
    }
    out.into_iter().map(|s| (s.browser, s.version)).collect()
}

/// A copy not seen for this many days while another copy of the same browser was: gone (the
/// user moved from one to the other), and no longer listed by [`seen_copies`].
const SUPERSEDED_DAYS: u64 = 30;

/// Each copy of the extension that has reached the app, per browser, without those another copy
/// of the same browser replaced long since: what is known of a browser whose own files can't be
/// read ([`crate::held`]).
pub fn seen_copies() -> Vec<Seen> {
    current_copies(seen_lines())
}

fn current_copies(lines: Vec<Seen>) -> Vec<Seen> {
    let newest = |of: &Seen| {
        lines
            .iter()
            .filter(|s| s.same_browser(of))
            .map(|s| s.day)
            .max()
            .unwrap_or(0)
    };
    lines
        .iter()
        .filter(|s| s.day + SUPERSEDED_DAYS >= newest(s))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests;
