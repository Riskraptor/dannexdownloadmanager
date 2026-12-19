//! The automation API's answers, shared by the app (which writes them) and the programs that
//! read them (the command line, the MCP server), so both sides keep one shape.
//! `docs/automation-api.schema.json` is made from these types and [`crate::Command`]
//! (`MDM_WRITE_SCHEMA=1 cargo test -p mdm-ipc schema`); a test fails while it is out of date.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `{"query": "list"}`: every download, and the total speed.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct ListAnswer {
    pub downloads: Vec<DownloadInfo>,
    /// The total download speed, bytes per second.
    pub speed: u64,
    /// The queues, in the Scheduler's order (the first is the main queue).
    #[serde(default)]
    pub queues: Vec<QueueInfo>,
    /// The categories a new download can go to (General first).
    #[serde(default)]
    pub categories: Vec<CategoryInfo>,
    /// Free space where downloads go (the General category's folder), bytes; null when unknown.
    #[serde(default)]
    pub free: Option<u64>,
}

/// One queue of the list.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct QueueInfo {
    /// Its name: what `queue` takes (a built-in queue's in English, as shipped).
    pub name: String,
    /// Is it running?
    pub running: bool,
    /// Its downloads' ids, in its order.
    pub ids: Vec<u64>,
}

/// One category of the list.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct CategoryInfo {
    /// What `category` takes and a download's `category` says (a built-in category's English
    /// name, as shipped).
    pub key: String,
    /// Its name as the user sees it: a built-in one's English name (translated where it is
    /// shown) unless the user renamed it.
    pub name: String,
}

/// An address added (`url`): the download's id, or `pending` while a torrent's files are looked
/// up (it joins the list once they are known).
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct AddAnswer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    #[serde(default)]
    pub pending: bool,
    /// `pending`, a torrent a paired device sent (2.5): what comes of it is said under this id
    /// ([`crate::phone::PostLook`], `GET /api/share/{id}`, `event: post`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub torrent: Option<String>,
}

/// One download of the list.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct DownloadInfo {
    /// What the actions take (`ids`); never reused.
    pub id: u64,
    /// The file's name.
    pub file: String,
    /// Its address (a video's page, a torrent's magnet link).
    pub url: String,
    /// Where it is saved: the file, or a torrent's folder.
    pub path: String,
    /// `Queued` (added, never started), `Downloading`, `Stopped`, `Complete` or `Error`.
    pub status: String,
    /// Its size in bytes; null while unknown.
    pub size: Option<u64>,
    /// Bytes downloaded so far.
    pub downloaded: u64,
    /// Bytes per second; 0 when it isn't running.
    pub speed: u64,
    /// When it was added, as the list shows it; null for downloads from before that column.
    pub added: Option<String>,
    /// Its category's `key` (see [`CategoryInfo`]).
    #[serde(default)]
    pub category: String,
    /// Why it failed, for a download in `Error`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The statuses [`DownloadInfo::status`] takes.
pub const STATUSES: [&str; 5] = ["Queued", "Downloading", "Stopped", "Complete", "Error"];

/// `{"query": "file", "ids": [id]}`: where download `id`'s file can be read now. The remote
/// control asks it for `GET /api/file/{id}` (a paired phone plays the file), and never gives a
/// path to the phone: only its bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FileAnswer {
    /// The file's name (its type is told by it).
    pub file: String,
    /// The finished file, when the download is complete and it is one file (not a torrent's
    /// folder) that is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The file a download under way writes to (its `.ddm.part`), while it runs: the bytes its
    /// main server sent can be read as they come.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// Its size in bytes; null while unknown.
    pub size: Option<u64>,
}

/// `{"action": …, "ids": […]}`: what was done, and what was skipped and why.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct ActAnswer {
    pub done: Vec<u64>,
    pub skipped: Vec<Skipped>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Skipped {
    pub id: u64,
    /// "no such download", "not running", "already running", "complete" or "running: pause it
    /// first".
    pub why: String,
}

/// `{"pair": true}` (#157): a new pairing code for the remote control, while it is on.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct PairAnswer {
    /// The 8-digit code; it works once, for `minutes`.
    pub code: String,
    pub minutes: u32,
    /// The page's addresses, the one a phone most likely reaches first.
    pub urls: Vec<String>,
    /// A QR code of the first address with the code, drawn with text blocks for a terminal.
    pub qr: String,
}

/// `{"api": true}` / `{"api": false}`: the API's new state.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ApiAnswer {
    pub api: bool,
}

/// An unknown question or action, or a question while the API is off.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ErrorAnswer {
    /// For people; its wording may change.
    pub error: String,
    /// For programs: `"api-off"` while the API is off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// [`ErrorAnswer::code`] while the API is off.
pub const API_OFF: &str = "api-off";

/// The browser's quality menu (`video_lookup`, `video_poll`, `video_pick`, `video_cancel`): where
/// a look-up is, or what became of a choice. Answered whatever the automation API's switch (the browser's
/// host asks, not a program).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct VideoLookupAnswer {
    /// One of [`lookup`]'s states.
    pub state: String,
    /// `pending` and `ready`: the look-up's token, to ask about it and to pick from it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// `ready`: the video's title, the file's name: the page's when the look-up knows the video
    /// only by its address, as the Download video window names it ([`crate::Command::video_title`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// `ready`: the qualities to choose from, labelled in DDM's language; `video_pick` takes a
    /// place in this list.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<VideoChoice>,
    /// `failed`: [`lookup::NO_HELPER`], [`lookup::NO_CHOICES`] or [`lookup::ERROR`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// `failed` with [`lookup::ERROR`]: why, in DDM's words and language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// `pending` and `ready`: whether the qualities that need merging are offered (the joining
    /// helper is there), so the menu can show the list it reads from the page itself as DDM will offer it,
    /// before DDM's comes. Absent from an app older than the field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge: Option<bool>,
    /// `pending` and `ready`: a choice may be sent by what it is ([`crate::VideoPick::want`])
    /// before the look-up has listed its own, and DDM opens its download at once. Absent from
    /// an app older than the field, which takes a choice only by its place in `choices`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub early: Option<bool>,
}

/// One quality the browser's quality menu offers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct VideoChoice {
    /// What the menu shows ("720p mp4"), in DDM's language.
    pub label: String,
    /// The file's type (`mp4`, `mp3`).
    pub ext: String,
    /// Bytes, exact or estimated (`approx`); null when unknown.
    pub size: Option<u64>,
    /// `size` is an estimate (a bitrate × the length, a conversion's): the menu writes it as one
    /// ("~1.2 GB"). Absent (false) when it is the formats' own size, and from an older app.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub approx: bool,
    /// Only the sound (an audio file, a conversion to MP3, Opus or FLAC): the menu lists these
    /// apart from the videos. False from an app older than the field.
    pub audio: bool,
    /// What the quality is, whatever the label's language: `v<height>` (a resolution), `audio`
    /// (the sound as the site has it), `mp3-<kbps>` (`mp3-0`: its best variable bitrate),
    /// `opus`, `flac`; none for a format offered by its ID. The menu matches the qualities it
    /// read from the page with these, row for row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Its picture and its sound come as two streams, which DDM joins (the menu says so).
    /// Absent (false) for one stream, and from an older app.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub joins: bool,
}

/// [`VideoLookupAnswer::state`]'s values, and [`VideoLookupAnswer::reason`]'s.
pub mod lookup {
    /// Still looking (`token` to ask again).
    pub const PENDING: &str = "pending";
    /// Found: `title` and `choices`.
    pub const READY: &str = "ready";
    /// Not found: `reason`, with `message` for an error.
    pub const FAILED: &str = "failed";
    /// The page is a list of videos (a playlist, a channel): chosen in DDM's window.
    pub const LIST: &str = "list";
    /// Two look-ups are running already.
    pub const BUSY: &str = "busy";
    /// The video button is off on this site (Options' rules).
    pub const OFF: &str = "off";
    /// No such token (never given, or forgotten after 10 minutes).
    pub const GONE: &str = "gone";
    /// The Download video window does it instead (DDM not running, an older DDM, a Google Drive
    /// file, DDM without a window, a choice that doesn't fit its look-up, or DDM just started and
    /// still looking for its helpers, off its window's thread).
    pub const USE_WINDOW: &str = "use-window";
    /// The choice is downloading.
    pub const STARTED: &str = "started";
    /// The choice was added to the queue (Options: "only add to the queue").
    pub const QUEUED: &str = "queued";
    /// DDM took the choice, and it isn't a new download yet: it is in the list already in that
    /// quality (Options' "If a duplicate download link is added": that one was opened or
    /// resumed, DDM asks what to do in its own window, or that one is finished and DDM looks
    /// for its file first, off its window's thread, to decide). From the browser's host: DDM
    /// didn't say in time what became of it (`timeout`); the command is in its queue and will
    /// run. Either way the Download video window mustn't do it a second time; the extension
    /// takes it for `started`.
    pub const SENT: &str = "sent";
    /// `failed`: DDM's video helper isn't installed yet. (Its value, as the extension reads it,
    /// is older than the rule that never names a helper: kept for every extension out there.)
    pub const NO_HELPER: &str = "no-ytdlp";
    /// `failed`: the page has nothing this can download.
    pub const NO_CHOICES: &str = "no-choices";
    /// `failed`: the look-up failed (`message` says why).
    pub const ERROR: &str = "error";
}

impl VideoLookupAnswer {
    /// An answer that is only a state.
    pub fn of(state: &str) -> VideoLookupAnswer {
        VideoLookupAnswer {
            state: state.into(),
            ..Default::default()
        }
    }

    /// Still looking up `token`.
    pub fn pending(token: &str) -> VideoLookupAnswer {
        VideoLookupAnswer {
            token: Some(token.into()),
            ..VideoLookupAnswer::of(lookup::PENDING)
        }
    }

    /// Not found, for `reason` (with `message` for an error).
    pub fn failed(reason: &str, message: Option<String>) -> VideoLookupAnswer {
        VideoLookupAnswer {
            reason: Some(reason.into()),
            message,
            ..VideoLookupAnswer::of(lookup::FAILED)
        }
    }
}

/// `search`: torrent search's index asked (the app's Search view, the same results): the
/// words, filters, order and page. The remote control's `GET /api/search`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct SearchQuery {
    /// The words, as typed in the Search view ("phrases" and -words too); a magnet link or an
    /// info hash asks for that torrent alone.
    pub q: String,
    /// Only this type: one of [`search::KINDS`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Sizes in bytes, at least and at most.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<u64>,
    /// One of [`search::SORTS`], each in its natural order (the best match, names A to Z, the
    /// biggest, the most seeds, the newest first); a leading `-` turns it around.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    /// The page, from 1, of [`search::PAGE`] results.
    pub page: u32,
}

/// One torrent of torrent search's results.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SearchResult {
    /// Its info hash, 40 hex digits: what `GET /api/search/{hash}` takes.
    pub hash: String,
    pub name: String,
    /// Bytes, every file together.
    pub size: u64,
    pub files: u64,
    /// One of [`search::KINDS`].
    pub kind: String,
    /// The swarm as the DHT last estimated it (BEP 33); null when never checked.
    pub seeds: Option<u32>,
    pub peers: Option<u32>,
    /// When DDM found it on the DHT, and when that swarm was checked (Unix seconds).
    pub added: i64,
    pub checked: Option<i64>,
    /// Its magnet link (its hash and name; the DHT finds its peers): what the add routes take.
    pub magnet: String,
}

/// `search`'s answer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SearchAnswer {
    pub results: Vec<SearchResult>,
    /// Every match (the pages are cut from the first 500).
    pub total: u64,
    pub page: u32,
    pub pages: u32,
    /// The torrents the index holds, and whether DDM is looking for more now.
    pub indexed: u64,
    pub crawling: bool,
    /// What the look for more torrents does now: one of [`search::STATES`] (empty from an
    /// older DDM).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub state: String,
    /// Torrents found an hour lately, while it looks (0: not known yet).
    #[serde(default)]
    pub per_hour: u32,
}

/// One file of a torrent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SearchFile {
    /// Its path inside the torrent, parts joined by "/".
    pub path: String,
    pub size: u64,
}

/// `search_details`: one torrent of the index, its files and trackers. `GET /api/search/{hash}`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SearchDetails {
    pub torrent: SearchResult,
    /// Its first files (the index keeps up to 1,000; `files` counts them all).
    pub files: Vec<SearchFile>,
    /// None for a torrent found on the DHT: its peers come from the DHT.
    pub trackers: Vec<String>,
    /// Its names were checked against its hash.
    pub verified: bool,
}

/// `search_now`: what DDM started. `POST /api/search/now`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SearchNowAnswer {
    /// [`search::LOOKUP`] (a magnet link or hash: asked of the DHT now; `GET
    /// /api/search/{hash}` answers once found) or [`search::LOOK_MORE`] (words: DDM looks at
    /// more of the DHT for `minutes`, and a search asked again shows what it found).
    pub started: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
}

/// Torrent search's words in the API.
pub mod search {
    /// The types a torrent has.
    pub const KINDS: [&str; 7] = [
        "video", "audio", "software", "document", "image", "archive", "other",
    ];
    /// The orders.
    pub const SORTS: [&str; 5] = ["relevance", "name", "size", "seeds", "added"];
    /// Results per page.
    pub const PAGE: u32 = 50;
    /// [`super::ErrorAnswer::code`]s: torrent search is off in DDM (the remote control answers
    /// 409); a torrent not in the index (404), still looked up; a bad question (400).
    pub const OFF: &str = "search-off";
    pub const NOT_FOUND: &str = "not-found";
    pub const LOOKING: &str = "looking";
    pub const BAD: &str = "bad-search";
    /// The remote control's own (503): a newer search of the same device came before the app
    /// took this one, which it never sees (the phone shows the newer one's answer).
    pub const SUPERSEDED: &str = "superseded";
    /// [`super::SearchNowAnswer::started`]'s values: also, for `POST /api/search/ask-on`, the
    /// person was asked on the computer's screen, or it was on already.
    pub const LOOKUP: &str = "lookup";
    pub const LOOK_MORE: &str = "look-more";
    pub const ASKED: &str = "asked";
    pub const ALREADY_ON: &str = "already-on";
    /// [`super::SearchAnswer::state`]'s values: looking for more, joining the DHT, waiting (a
    /// metered connection, the data plan's cap, downloads running), no DHT node answers, off.
    pub const STATES: [&str; 7] = [
        "crawling",
        "starting",
        "waiting-metered",
        "waiting-plan",
        "waiting-downloads",
        "no-network",
        "off",
    ];
}

/// An answer as its line.
pub fn line<T: Serialize>(answer: &T) -> String {
    serde_json::to_string(answer).unwrap_or_default()
}

/// An answer read back: an [`ErrorAnswer`] or the answer asked for.
pub fn parse<T: serde::de::DeserializeOwned>(
    answer: &str,
) -> Result<Result<T, ErrorAnswer>, String> {
    if let Ok(e) = serde_json::from_str::<ErrorAnswer>(answer) {
        return Ok(Err(e));
    }
    serde_json::from_str(answer)
        .map(Ok)
        .map_err(|e| format!("unexpected answer ({e}): {answer}"))
}

/// The JSON Schema of the channel: a request line and every answer.
pub fn schema() -> serde_json::Value {
    let mut generator = schemars::generate::SchemaSettings::draft2020_12().into_generator();
    let request = generator.subschema_for::<crate::Envelope>();
    let _ = generator.subschema_for::<ListAnswer>();
    let _ = generator.subschema_for::<ActAnswer>();
    let _ = generator.subschema_for::<ApiAnswer>();
    let _ = generator.subschema_for::<AddAnswer>();
    let _ = generator.subschema_for::<PairAnswer>();
    let _ = generator.subschema_for::<FileAnswer>();
    // What a paired phone and the remote control say beyond these (docs/remote-control.md).
    let _ = generator.subschema_for::<crate::phone::UploadStart>();
    let _ = generator.subschema_for::<crate::phone::UploadStatus>();
    let _ = generator.subschema_for::<crate::phone::NoSpace>();
    let _ = generator.subschema_for::<crate::phone::OutboxItem>();
    let _ = generator.subschema_for::<crate::phone::UploadAnswer>();
    let _ = generator.subschema_for::<crate::phone::PostLook>();
    let _ = generator.subschema_for::<ErrorAnswer>();
    let _ = generator.subschema_for::<VideoLookupAnswer>();
    let _ = generator.subschema_for::<SearchAnswer>();
    let _ = generator.subschema_for::<SearchDetails>();
    let _ = generator.subschema_for::<SearchNowAnswer>();
    let defs = generator.take_definitions(true);
    serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://dannex.kavangi.co.ke/automation-api.schema.json",
        "title": "Dannex Download Manager automation API",
        "description": "One JSON line to the port in ipc.json (on 127.0.0.1), one line back. \
            A request is `Request`. A command (an address to add, start_queue) is answered \
            `ok`; a question is answered with the JSON object for it (`ListAnswer`, \
            `FileAnswer`, `ActAnswer`, `ApiAnswer`) or an `ErrorAnswer`. A wrong token is answered `denied`, \
            an app that doesn't answer within 2 seconds `timeout`. A browser's own download \
            (`browser_waits`, sent by its native host) whose address the user just chose to \
            download with the browser is answered `handed-back`. The browser's quality menu \
            (`video_lookup`, `video_poll`, `video_pick`, `video_cancel`, sent by its native \
            host) is answered with a `VideoLookupAnswer`. Torrent search (`search`, \
            `search_details`, `search_now`) is answered with a `SearchAnswer`, a \
            `SearchDetails` or a `SearchNowAnswer`, or an `ErrorAnswer` whose code is \
            `search-off` while it is off in DDM. \
            Guide: https://github.com/Riskraptor/dannexdownloadmanager/blob/main/docs/command-line.md#the-automation-api",
        "$ref": request.get("$ref").cloned().unwrap_or(serde_json::Value::Null),
        "$defs": defs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_file_is_current() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/automation-api.schema.json");
        let made = serde_json::to_string_pretty(&schema()).unwrap() + "\n";
        if std::env::var_os("MDM_WRITE_SCHEMA").is_some() {
            std::fs::write(&path, &made).unwrap();
        }
        let file = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        assert!(
            file == made,
            "docs/automation-api.schema.json is out of date: MDM_WRITE_SCHEMA=1 cargo test -p mdm-ipc schema"
        );
    }

    #[test]
    fn errors_and_answers_read_back() {
        let off = r#"{"error":"the automation API is off","code":"api-off"}"#;
        let e = parse::<ListAnswer>(off).unwrap().unwrap_err();
        assert_eq!(e.code.as_deref(), Some(API_OFF));
        let list = parse::<ListAnswer>(r#"{"downloads":[],"speed":5}"#)
            .unwrap()
            .unwrap();
        assert_eq!(list.speed, 5);
        assert!(parse::<ListAnswer>("ok").is_err());
    }

    /// The quality menu's answers as the browser's host reads them: only what each state has,
    /// a size unknown said as null, and back the same.
    #[test]
    fn video_lookup_answers_round_trip() {
        assert_eq!(
            line(&VideoLookupAnswer::pending("abc")),
            r#"{"state":"pending","token":"abc"}"#
        );
        assert_eq!(
            line(&VideoLookupAnswer::of(lookup::USE_WINDOW)),
            r#"{"state":"use-window"}"#
        );
        assert_eq!(
            line(&VideoLookupAnswer::failed(lookup::NO_HELPER, None)),
            r#"{"state":"failed","reason":"no-ytdlp"}"#
        );
        let ready = VideoLookupAnswer {
            token: Some("abc".into()),
            title: Some("A talk".into()),
            choices: vec![
                VideoChoice {
                    label: "720p mp4".into(),
                    ext: "mp4".into(),
                    size: Some(187_500_000),
                    approx: false,
                    audio: false,
                    key: Some("v720".into()),
                    joins: true,
                },
                VideoChoice {
                    label: "Audio only mp3".into(),
                    ext: "mp3".into(),
                    size: None,
                    approx: false,
                    audio: true,
                    key: None,
                    joins: false,
                },
            ],
            merge: Some(true),
            ..VideoLookupAnswer::of(lookup::READY)
        };
        let json = line(&ready);
        assert_eq!(
            json,
            r#"{"state":"ready","token":"abc","title":"A talk","choices":[{"label":"720p mp4","ext":"mp4","size":187500000,"audio":false,"key":"v720","joins":true},{"label":"Audio only mp3","ext":"mp3","size":null,"audio":true}],"merge":true}"#
        );
        assert_eq!(
            serde_json::from_str::<VideoLookupAnswer>(&json).unwrap(),
            ready
        );
        // An older app's choices, without `audio`: none is sound alone.
        let old: VideoLookupAnswer = serde_json::from_str(
            r#"{"state":"ready","choices":[{"label":"Audio only mp3","ext":"mp3","size":null}]}"#,
        )
        .unwrap();
        assert!(!old.choices[0].audio);
        assert_eq!((old.choices[0].key.as_deref(), old.merge), (None, None));
        let failed = VideoLookupAnswer::failed(lookup::ERROR, Some("Video unavailable".into()));
        assert_eq!(
            serde_json::from_str::<VideoLookupAnswer>(&line(&failed)).unwrap(),
            failed
        );
        // Not one of these (an error answer, an older app's `ok`): no state to read.
        let other: VideoLookupAnswer =
            serde_json::from_str(r#"{"error":"the automation API is off"}"#).unwrap();
        assert!(other.state.is_empty());
        assert!(serde_json::from_str::<VideoLookupAnswer>("ok").is_err());
    }
}
