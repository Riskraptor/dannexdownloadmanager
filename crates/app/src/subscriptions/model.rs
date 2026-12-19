//! The words of subscriptions: what a subscription follows and how it downloads (`Opts`), the
//! entries it lists and what became of them, why a check failed, and the files "keep the last
//! N" may delete. What is kept of them all is `store.rs`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::source::Source;

/// How often subscriptions are checked by default, minutes.
pub const DEFAULT_MINUTES: u32 = 30;
/// The shortest time between two checks of one subscription, minutes.
pub const MIN_MINUTES: u32 = 5;
/// What a new subscription takes besides what comes from now on, when asked: its latest few.
pub const DEFAULT_BACKLOG: u32 = 3;

/// A video's quality: the best there is, or at most this height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    #[default]
    Best,
    P2160,
    P1440,
    P1080,
    P720,
    P480,
    P360,
}

impl Quality {
    pub const ALL: [Quality; 7] = [
        Quality::Best,
        Quality::P2160,
        Quality::P1440,
        Quality::P1080,
        Quality::P720,
        Quality::P480,
        Quality::P360,
    ];

    pub fn height(self) -> Option<u32> {
        match self {
            Quality::Best => None,
            Quality::P2160 => Some(2160),
            Quality::P1440 => Some(1440),
            Quality::P1080 => Some(1080),
            Quality::P720 => Some(720),
            Quality::P480 => Some(480),
            Quality::P360 => Some(360),
        }
    }
}

/// What is saved of each video: the video, or its sound only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    #[default]
    Video,
    Mp3,
    M4a,
}

impl Format {
    pub const ALL: [Format; 3] = [Format::Video, Format::Mp3, Format::M4a];

    pub fn sound_only(self) -> bool {
        self != Format::Video
    }
}

/// yt-dlp's format choice and the file type a video is named with, for `q` and `f`; `merge`:
/// ffmpeg is there (the best qualities come as a picture and a sound to put together, MP3 is a
/// conversion). Without it, the best single file at that height, and MP3 falls back to M4A.
pub fn selector(q: Quality, f: Format, merge: bool) -> (String, &'static str) {
    match f {
        Format::Mp3 if merge => (format!("{}0", mdm_tools::resolve::MP3), "mp3"),
        Format::Mp3 | Format::M4a => ("ba[ext=m4a]/ba".into(), "m4a"),
        Format::Video => {
            let s = match (q.height(), merge) {
                (None, true) => "bv*+ba/b".to_owned(),
                (None, false) => "b".to_owned(),
                (Some(h), true) => format!("bv*[height<={h}]+ba/b[height<={h}]"),
                (Some(h), false) => format!("b[height<={h}]"),
            };
            (s, "mp4")
        }
    }
}

/// A YouTube channel's lists followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tabs {
    pub videos: bool,
    pub shorts: bool,
    pub live: bool,
}

impl Default for Tabs {
    fn default() -> Self {
        Tabs {
            videos: true,
            shorts: false,
            live: false,
        }
    }
}

impl Tabs {
    pub fn all(self) -> bool {
        self.videos && self.shorts && self.live
    }

    pub fn any(self) -> bool {
        self.videos || self.shorts || self.live
    }
}

/// How a subscription's items are downloaded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Opts {
    /// Its folder; empty: the Video category's folder (Music's for sound only), then a folder
    /// named after the subscription.
    pub folder: String,
    /// The files' names (`naming.rs`).
    pub pattern: String,
    pub quality: Quality,
    pub format: Format,
    /// Subtitles with each video: `subs`, else the preferred languages (Options), else the ones
    /// last chosen in Download video.
    pub subtitles: bool,
    /// Those of the playlist or channel it was downloaded with ("Keep it up to date").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subs: Option<mdm_tools::video::Subs>,
    /// Only items published on or after this day (`YYYY-MM-DD`).
    pub after: Option<String>,
    /// Keep the last this many files, older ones deleted (0: all of them).
    pub keep: u32,
    /// A YouTube channel's lists followed.
    pub tabs: Tabs,
    /// Started at once in the main queue; else they wait in it for the queue to start (the
    /// Scheduler, or by hand).
    pub start_now: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            folder: String::new(),
            pattern: super::naming::DEFAULT_PATTERN.to_owned(),
            quality: Quality::Best,
            format: Format::Video,
            subtitles: false,
            subs: None,
            after: None,
            keep: 0,
            tabs: Tabs::default(),
            start_now: true,
        }
    }
}

impl Opts {
    /// The first day items are taken from (`after`, read), at 00:00 UTC.
    pub fn after_secs(&self) -> Option<i64> {
        let day = self.after.as_deref()?.trim();
        let d = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
        Some(d.and_hms_opt(0, 0, 0)?.and_utc().timestamp())
    }
}

/// Whether `after` (as typed) is a day `Opts::after` can be (empty is: no limit).
pub fn after_ok(after: &str) -> bool {
    after.trim().is_empty() || chrono::NaiveDate::parse_from_str(after.trim(), "%Y-%m-%d").is_ok()
}

/// How an entry is downloaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A video's page, through the video tools.
    #[default]
    Video,
    /// A file (a podcast's episode), as it is.
    File,
}

/// What became of an entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// New, being added to the list.
    #[default]
    New,
    /// Listed but not taken: older than the subscription, or outside its dates.
    Skipped,
    /// A live stream not over, or a premiere to come: taken once it can be.
    Upcoming,
    /// In the list (`Entry::download`): the list says how it goes.
    Queued,
    Done,
    /// Its download was taken off the list.
    Removed,
    /// Deleted to keep the last N.
    Deleted,
}

/// One item a subscription listed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// What makes it the same item from one check to the next (its archive id).
    pub key: String,
    pub title: String,
    /// Its video's page, or its file.
    pub url: String,
    #[serde(default)]
    pub kind: Kind,
    /// When it was published (Unix seconds), when the site says.
    #[serde(default)]
    pub date: Option<i64>,
    #[serde(default)]
    pub season: Option<u32>,
    #[serde(default)]
    pub episode: Option<u32>,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub size: Option<u64>,
    /// A file's type (`mp3`), from its address or the feed.
    #[serde(default)]
    pub ext: Option<String>,
    /// When DDM first listed it.
    #[serde(default)]
    pub found: i64,
    #[serde(default)]
    pub state: State,
    /// Its download in the list.
    #[serde(default)]
    pub download: Option<u64>,
    /// When it was added to the list, and whether the list has been seen holding it since the
    /// list was saved (a download missing after a crash is added again; one missing after that
    /// was taken off the list by hand).
    #[serde(default)]
    pub queued_at: Option<i64>,
    #[serde(default)]
    pub confirmed: bool,
    /// The file DDM saved for it ("keep the last N" deletes only these).
    #[serde(default)]
    pub file: Option<PathBuf>,
    #[serde(default)]
    pub done_at: Option<i64>,
}

/// An entry as a check lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listed {
    pub key: String,
    pub title: String,
    pub url: String,
    pub kind: Kind,
    pub date: Option<i64>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub duration: Option<f64>,
    pub size: Option<u64>,
    pub ext: Option<String>,
    /// A live stream not over, or a premiere to come.
    pub upcoming: bool,
}

impl Listed {
    pub(super) fn entry(&self, found: i64, state: State) -> Entry {
        Entry {
            key: self.key.clone(),
            title: self.title.clone(),
            url: self.url.clone(),
            kind: self.kind,
            date: self.date,
            season: self.season,
            episode: self.episode,
            duration: self.duration,
            size: self.size,
            ext: self.ext.clone(),
            found,
            state,
            ..Default::default()
        }
    }
}

/// Why a check failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    /// No connection to the site.
    Offline,
    /// The site refused (too many requests, a sign-in, a bot check).
    Refused,
    /// The address is gone.
    Gone,
    /// The site answered something DDM can't read: it changed.
    Changed,
    /// The video tools aren't there yet (DDM gets them by itself).
    NoTools,
    Failed,
}

/// A feed's ETag and Last-Modified, as its last answer gave them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Validators {
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub modified: Option<String>,
}

/// One subscription.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sub {
    pub id: u64,
    /// Its name (the site's title until the person names it).
    pub name: String,
    /// The site's own title, from the last check.
    #[serde(default)]
    pub title: String,
    /// The address as it was given.
    pub address: String,
    pub source: Source,
    #[serde(default)]
    pub opts: Opts,
    #[serde(default)]
    pub paused: bool,
    /// How many of its latest items its first check takes (0: only what comes after).
    #[serde(default)]
    pub backlog: u32,
    #[serde(default)]
    pub added: i64,
    /// When it was last checked, and last checked without a failure.
    #[serde(default)]
    pub checked: Option<i64>,
    #[serde(default)]
    pub ok_at: Option<i64>,
    /// Failures in a row, and the last one's kind and words.
    #[serde(default)]
    pub failures: u32,
    #[serde(default)]
    pub problem: Option<Problem>,
    #[serde(default)]
    pub detail: Option<String>,
    /// Each feed address's validators (a YouTube channel can have one feed per list).
    #[serde(default)]
    pub validators: Vec<(String, Validators)>,
    /// Its entries, newest first.
    #[serde(default)]
    pub entries: Vec<Entry>,
    /// Every entry's id ever listed, newest first.
    #[serde(default)]
    pub archive: Vec<String>,
    /// Items downloaded since the person last looked at it.
    #[serde(default)]
    pub unseen: u32,
}

impl Sub {
    /// The name the window shows: its own, else the site's title, else its address.
    pub fn shown_name(&self) -> &str {
        [&self.name, &self.title, &self.address]
            .into_iter()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .unwrap_or("")
    }

    pub fn entry(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key == key)
    }

    pub fn entry_mut(&mut self, key: &str) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.key == key)
    }

    /// The entries whose files go to keep the last `opts.keep` ("only files DDM downloaded
    /// for it": a done entry with its file noted), oldest first among the newest kept.
    pub fn to_delete(&self) -> Vec<String> {
        let keep = self.opts.keep as usize;
        if keep == 0 {
            return Vec::new();
        }
        let mut done: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| e.state == State::Done && e.file.is_some())
            .collect();
        // Newest first: by date published, else when it was done, else when it was found.
        done.sort_by_key(|e| std::cmp::Reverse((e.date.or(e.done_at).unwrap_or(e.found), e.found)));
        done.into_iter().skip(keep).map(|e| e.key.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selectors_follow_quality_format_and_ffmpeg() {
        assert_eq!(selector(Quality::Best, Format::Video, true).0, "bv*+ba/b");
        assert_eq!(
            selector(Quality::P720, Format::Video, true).0,
            "bv*[height<=720]+ba/b[height<=720]"
        );
        assert_eq!(
            selector(Quality::P720, Format::Video, false).0,
            "b[height<=720]"
        );
        assert_eq!(
            selector(Quality::Best, Format::Mp3, true),
            ("mp3:0".into(), "mp3")
        );
        assert_eq!(selector(Quality::Best, Format::Mp3, false).1, "m4a");
        assert_eq!(selector(Quality::P360, Format::M4a, true).1, "m4a");
        assert!(mdm_tools::resolve::sound_only(
            &selector(Quality::Best, Format::M4a, true).0,
            "m4a"
        ));
        assert!(
            mdm_tools::resolve::mp3_quality(&selector(Quality::Best, Format::Mp3, true).0)
                .is_some()
        );
    }
}
