//! What runs a download (`Job`: the engine, yt-dlp, gallery-dl, a torrent, a debrid account) and
//! what a video's or a gallery's download chose.

use super::*;

/// What runs a download: the engine (a file), yt-dlp (a video from a page), gallery-dl (an
/// image gallery, #58), librqbit (a torrent), mdm-ed2k (an eD2k link's file), or zippick (some
/// of a ZIP's files).
pub enum Job {
    File(Download),
    Video {
        job: mdm_tools::video::VideoJob,
        url: Url,
    },
    Gallery {
        job: mdm_tools::gallery::GalleryJob,
        url: Url,
    },
    Torrent(crate::torrents::Run),
    /// A torrent through a debrid account, then its files over HTTP (#44).
    Remote(mdm_debrid::torrents::RemoteTorrent),
    Ed2k(crate::ed2k::Run),
    Zip(crate::zippick::Run),
}

/// A torrent sent to a debrid account (#44).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteSpec {
    /// The account it went to (Options → Accounts).
    pub account: u64,
    /// The service's id for it, once sent: a restart continues there, nothing is sent twice.
    #[serde(default)]
    pub transfer: Option<String>,
    /// The folder its files go into (a torrent of several files gets its own folder there).
    pub folder: PathBuf,
    /// The service had it already (Options → Accounts' "Take torrents the service already has
    /// from it"): ready at once there.
    #[serde(default)]
    pub cached: bool,
    /// The files ticked of a torrent of several, by their path in it and their size; None: all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wanted: Option<Vec<(String, u64)>>,
    /// The files it writes, so that another file of the same name is never taken for one of its
    /// own; None: added by a Dannex that didn't keep them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<Vec<mdm_debrid::torrents::Written>>,
}

/// A gallery download's choice (#58).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GallerySpec {
    /// At most this many files (the first the site lists, on most the newest); none: all.
    #[serde(default)]
    pub limit: Option<u64>,
}

/// A helper's progress (yt-dlp's, gallery-dl's) as the engine's view: one segment when its size
/// is known, no connections, its notes as events. A video whose streams DDM's engine downloads
/// (#769) shows the engine's own: the streams' segments one after another, the connections of
/// the one under way, its server; a gallery whose files it downloads (#769), the connections of
/// the files under way, one after another (no single server: they may come from several).
fn tool_snapshot(p: mdm_tools::video::Progress, url: &Url) -> mdm_engine::Snapshot {
    use mdm_tools::video::State as V;
    // Before it is done, the place its start decided on its own thread (#743, `Progress::place`;
    // a stem of its own when another row had its stem, #442): the row follows it, as a file
    // download's follows the file its start made.
    // A live broadcast is recorded as it goes on: a stop can't take it up where it was. A part of
    // a video is cut by ffmpeg as it comes: started again, it is cut again from its start.
    let resumable = Some(!matches!(
        p.helper,
        Some(mdm_tools::streams::Helper::Live | mdm_tools::streams::Helper::Section)
    ));
    let (state, file, error) = match p.state {
        // Its streams in: joined, merged or made an MP3 now.
        V::Running if p.finishing => (State::Completing, p.place, None),
        V::Running => (State::Downloading, p.place, None),
        V::Done(f) => (State::Done, Some(f), None),
        // A video's failure in plain words (its English is in its log); a gallery's as it came.
        V::Failed(e) => {
            let said = match &p.failure {
                Some(f) => crate::errors::video(f, url),
                None => e,
            };
            (State::Failed, p.place, Some(said))
        }
        V::Stopped => (State::Cancelled, p.place, None),
    };
    let size = p.total;
    let engine = p.engine.unwrap_or_default();
    let segments = if engine.segments.is_empty() {
        size.map(|t| {
            vec![mdm_engine::download::SegmentView {
                start: 0,
                cursor: p.downloaded.min(t),
                end: t,
            }]
        })
        .unwrap_or_default()
    } else {
        engine.segments
    };
    mdm_engine::Snapshot {
        state,
        url: url.clone(),
        file,
        size,
        downloaded: p.downloaded,
        resumable,
        segments,
        connections: engine.connections,
        error,
        failure: None,
        events: p
            .events
            .iter()
            .enumerate()
            .map(|(i, (at, text))| mdm_engine::download::Event {
                seq: i as u64 + 1,
                at: *at,
                text: text.clone(),
            })
            .collect(),
        // yt-dlp's and gallery-dl's connections are theirs: not seen here (#140); the engine's
        // are (#769).
        server: engine.server,
        at_service: None,
    }
}

impl Job {
    /// The engine's view, or one made from yt-dlp's progress (one segment, no connections).
    /// Ended, its connections are closed.
    pub fn snapshot(&self) -> mdm_engine::Snapshot {
        let snap = match self {
            Job::File(d) => d.snapshot(),
            Job::Torrent(t) => t.snapshot(),
            Job::Ed2k(e) => e.snapshot(),
            Job::Zip(z) => z.snapshot(),
            Job::Remote(r) => r.snapshot(),
            Job::Video { job, url } => tool_snapshot(job.progress(), url),
            Job::Gallery { job, url } => tool_snapshot(job.progress(), url),
        };
        snap.settled()
    }

    pub fn cancel(&self) {
        match self {
            Job::File(d) => d.cancel(),
            Job::Video { job, .. } => job.stop(),
            Job::Gallery { job, .. } => job.stop(),
            Job::Torrent(t) => t.cancel(),
            Job::Ed2k(e) => e.cancel(),
            Job::Zip(z) => z.cancel(),
            Job::Remote(r) => r.cancel(),
        }
    }

    /// A helper program downloads it, and takes a speed limit only as it starts, so a new limit
    /// starts it again (#708, `App::reapply_helper_limits`): yt-dlp for a video DDM's engine
    /// doesn't download (#769: a live stream, RTMP…), and gallery-dl while it downloads a
    /// gallery's files itself (#769: those the engine left it, or all of them for a gallery-dl
    /// that can't list them).
    pub fn is_helper(&self) -> bool {
        match self {
            // Not a recording: started again, it would end (kept) and record anew.
            Job::Video { job, .. } => job.helper().is_some() && !job.is_recording(),
            Job::Gallery { job, .. } => job.helper_running(),
            _ => false,
        }
    }

    /// The speed limit can change while a file downloads, and while the engine downloads a
    /// video's streams or a gallery's files (#769: one limit for all of them); gallery-dl and
    /// yt-dlp downloading by themselves take it at the start (the app starts them again,
    /// `is_helper`); a torrent's applies to the whole torrent session.
    pub fn set_speed_limit(&self, rate: Option<u64>) {
        match self {
            Job::File(d) => d.set_speed_limit(rate),
            Job::Torrent(t) => t.set_speed_limit(rate),
            Job::Ed2k(e) => e.set_speed_limit(rate),
            Job::Zip(z) => z.set_speed_limit(rate),
            Job::Remote(r) => r.set_speed_limit(rate),
            Job::Video { job, .. } => job.set_speed_limit(rate),
            Job::Gallery { job, .. } => job.set_speed_limit(rate),
        }
    }

    /// End a file that comes without its length where it is, and keep it.
    pub fn keep_what_came(&self) {
        if let Job::File(d) = self {
            d.keep_what_came();
        }
    }

    /// How many connections a file may open changes while it downloads; the others have ways of
    /// their own.
    pub fn set_connections(&self, n: u32) {
        if let Job::File(d) = self {
            d.set_connections(n);
        }
    }

    /// The internet connections a file goes over at once, when it does (crate::networks).
    pub fn networks(&self) -> Option<mdm_engine::Networks> {
        match self {
            Job::File(d) => d.networks(),
            _ => None,
        }
    }

    /// Once it is done: what can't be vouched for in its file, if anything.
    pub fn doubt(&self) -> Option<mdm_engine::Doubt> {
        match self {
            Job::File(d) => d.doubt(),
            _ => None,
        }
    }

    pub fn speed_limit(&self) -> Option<u64> {
        match self {
            Job::File(d) => d.speed_limit(),
            Job::Torrent(t) => t.speed_limit(),
            Job::Ed2k(e) => e.speed_limit(),
            Job::Zip(z) => z.speed_limit(),
            Job::Video { job, .. } => job.speed_limit(),
            Job::Gallery { job, .. } => job.speed_limit(),
            Job::Remote(_) => None,
        }
    }
}

/// A video saved without some of it, `ms` milliseconds (0: not known), in the interface language.
pub fn gap_notice(ms: u64) -> String {
    if ms == 0 {
        // i18n: after a video download, when the site doesn't have a small part of the video any more (its log says where the gap is)
        return crate::i18n::t("A little of this video is missing: its site no longer has it.")
            .to_owned();
    }
    crate::i18n::tn(
        ms.div_ceil(1000),
        // i18n: after a video download, when the site doesn't have a small part of the video any more (its log says where the gap is)
        "{n} second of this video is missing: its site no longer has it.",
        "{n} seconds of this video are missing: its site no longer has them.",
    )
}

/// A subtitle language a video came without, in the interface language (#68).
pub fn sub_notice(p: &mdm_tools::video::SubProblem, site: &str) -> String {
    use mdm_tools::video::SubReason;
    let language = p.name.as_str();
    if p.beside {
        return crate::i18n::fmt(
            // i18n: after a video download: {language} = a language's name; its subtitles were to go inside the video, but came on a second try, so they're a separate file beside it
            crate::i18n::t(
                "Subtitles in {language} came on a second try: they're beside the video, not in it.",
            ),
            &[("language", language)],
        );
    }
    match &p.reason {
        SubReason::Translation => match p.instead.as_deref() {
            Some(original) => crate::i18n::fmt(
                // i18n: after a video download: {site} = a web site's name (youtube.com), {language} = a language's name; the site refused its machine translation of the subtitles into that language, so the subtitles it translates from, in {original} (a language's name, like "Indonesian (Original)"), were saved instead
                crate::i18n::t(
                    "{site} refused its automatic translation into {language}: the subtitles in {original} were saved instead.",
                ),
                &[
                    ("site", site),
                    ("language", language),
                    ("original", original),
                ],
            ),
            None => crate::i18n::fmt(
                // i18n: after a video download: {language} = a language's name, {site} = a web site's name (youtube.com); the site refuses its machine-translated subtitles to programs like DDM
                crate::i18n::t(
                    "Subtitles in {language} couldn't be downloaded: {site} refused its automatic translation.",
                ),
                &[("language", language), ("site", site)],
            ),
        },
        SubReason::TooManyRequests => crate::i18n::fmt(
            // i18n: after a video download: {language} = a language's name, {site} = a web site's name (youtube.com); the site refused because it was asked too often
            crate::i18n::t(
                "Subtitles in {language} couldn't be downloaded: {site} refused (too many requests).",
            ),
            &[("language", language), ("site", site)],
        ),
        SubReason::NotThere => crate::i18n::fmt(
            // i18n: after a video download: {language} = a language's name (one of the preferred languages, or of those chosen for a whole playlist); this video has none in it
            crate::i18n::t("This video has no subtitles in {language}."),
            &[("language", language)],
        ),
        SubReason::Other(why) => crate::i18n::fmt(
            // i18n: after a video download: {language} = a language's name, {reason} = the helper program's own (English) words
            crate::i18n::t("Subtitles in {language} couldn't be downloaded: {reason}"),
            &[("language", language), ("reason", why)],
        ),
    }
}

/// A video download's choice (from "Download video from a page"): the page and yt-dlp's
/// format selector.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoSpec {
    pub selector: String,
    /// The subtitles saved with it (#68; none in a list saved before them).
    #[serde(default)]
    pub subs: mdm_tools::video::Subs,
    /// A stream DDM reads and downloads itself, with no yt-dlp (`mdm_tools::direct`): its
    /// manifest's address as first read (the download's address is it, until Refresh download
    /// address gives another stream, or the page it plays on).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct: Option<String>,
    /// Its streams as its last run took them (`mdm_tools::direct::Saved`, without cookies): a
    /// later run goes on with them, from the pieces on the disk, asking nothing again until their
    /// addresses are dead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved: Option<mdm_tools::direct::Saved>,
    /// What of the video it takes: the whole of it (none saved), a part, or a live broadcast
    /// recorded from its start or from now (`mdm_tools::video::Take`).
    #[serde(default, skip_serializing_if = "mdm_tools::video::Take::is_plain")]
    pub take: mdm_tools::video::Take,
    /// The playlist or channel it was downloaded with (`crate::lists`), and the subtitles it
    /// came without: counted once the whole list has ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<crate::lists::Tag>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdm_tools::streams::Helper;
    use mdm_tools::video::{Progress, State as V};

    fn running() -> Progress {
        Progress {
            state: V::Running,
            downloaded: 9_000,
            total: Some(10_000),
            exact: Some(false),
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
        }
    }

    /// A video whose streams are all in is finishing (joined, merged, made an MP3): the list
    /// says so, never a share stuck at 99.9 % with no time left.
    #[test]
    fn a_video_finishing_is_said_to_be() {
        let url = Url::parse("https://video.example/talk").unwrap();
        assert_eq!(tool_snapshot(running(), &url).state, State::Downloading);
        let done = Progress {
            finishing: true,
            ..running()
        };
        assert_eq!(tool_snapshot(done, &url).state, State::Completing);
    }

    /// A live broadcast is recorded as it goes on: it can't go on where it stopped.
    #[test]
    fn a_live_broadcast_cant_resume() {
        let url = Url::parse("https://video.example/live").unwrap();
        assert_eq!(tool_snapshot(running(), &url).resumable, Some(true));
        let live = Progress {
            helper: Some(Helper::Live),
            ..running()
        };
        assert_eq!(tool_snapshot(live, &url).resumable, Some(false));
    }
}
