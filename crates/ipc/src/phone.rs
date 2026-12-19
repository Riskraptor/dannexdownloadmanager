//! What a paired phone (DDM's phone app) and the remote control say to each other beyond the
//! automation API's answers: files sent both ways and the events it listens to. The remote
//! control (crates/remote) writes and reads these, and they are in
//! `docs/automation-api.schema.json`, the contract the phone app is built to; the app's side of
//! an upload (where it goes, the finished item) too.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `POST /api/upload`: a file the phone sends this computer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UploadStart {
    /// Its name (a name only: any folder in it is dropped).
    pub name: String,
    /// Its size in bytes.
    pub size: u64,
    /// Its media type, as the phone knows it.
    #[serde(default)]
    pub mime: Option<String>,
    /// The folder it is in when a folder is sent as a folder, relative to it and starting with
    /// its name (`Trip/Day 1`): kept on the computer as it is, under where files from the phone
    /// go. Each part is cleaned as a name is; `..` and drive letters are dropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// The phone's own id for files sent together (several chosen at once, a folder): the
    /// computer shows them as one ("3 of 12 files from Pixel").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<String>,
    /// How many files that batch has, for "3 of 12".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_files: Option<u32>,
    /// The file's SHA-256 (hex), when the phone knows it: once whole, the computer checks the
    /// file against it (`422 checksum-mismatch` when they differ: what came is dropped and the
    /// phone sends it again).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// An upload as the computer has it (`POST /api/upload`'s answer, `GET /api/upload/{id}`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UploadStatus {
    pub id: String,
    pub name: String,
    pub size: u64,
    /// The parts it holds, `start-end` (inclusive) separated by commas: what is left goes in
    /// `PUT /api/upload/{id}` pieces. Empty: nothing yet.
    pub have: String,
    /// It is whole and in place: in the list as a finished download.
    pub complete: bool,
    /// Once complete: the name of the folder it is in on the computer (its name only, never a
    /// path), for "Saved on <computer> in <folder>".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_in: Option<String>,
    /// Once complete: the file's SHA-256 (lowercase hex) as the computer read it from its disk,
    /// for the phone to compare with its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// How this request reached the computer: `local` (the same network), `direct` (from
    /// anywhere, straight between the two) or `relay` (from anywhere, through a relay).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
}

/// `507` when the computer has no room for an upload.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NoSpace {
    /// `no-space`.
    pub why: String,
    /// Bytes needed, and free where it would go.
    pub need: u64,
    pub free: u64,
}

/// One item the computer sent this phone (`GET /api/outbox`): a file to save, or a link to
/// download itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OutboxItem {
    pub id: String,
    pub name: String,
    /// `file` or `link`.
    pub kind: String,
    /// A file's size; none for a link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    /// A link's address (the phone downloads it); none for a file, which is
    /// `GET /api/outbox/{id}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// A file of a folder sent as a folder: the folder it is in, relative, starting with the
    /// folder's own name (`Photos/2024`), for the phone to keep it so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

// `GET /api/events` (Server-Sent Events, docs/remote-control.md): `outbox` (data: the phone's
// whole outbox, [OutboxItem]), `list` (the list as `GET /api/list` gives it, when it changed, at
// most once a second), `upload` (an [UploadStatus] that became complete), `upload-answer` (an
// [UploadAnswer]: the person at the computer answered whether to take a file), `post` (a
// [PostLook] that ended: what a post the device shared holds, or what came of a torrent it sent),
// `ping` (`{}`, every 15 s while nothing else is said).

/// What the computer found in a social site's post a device shared (`POST /api/share` answered
/// `{"pending": true, "post": true, "look": "<id>"}`): `GET /api/share/{look}`, and
/// `event: post` once it ended. A DDM before 2.3 answers no `look`; the device then knows only
/// that the post was sent. The same is said of a torrent a device sent (2.5), under the id its
/// answer gives as `torrent` (`AddAnswer`): `found` once it is in the list, with its name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PostLook {
    /// Its id, as the answer to what the device sent gave it.
    pub look: String,
    pub state: PostState,
    /// Once found: how many downloads were added (one per photo, video or sound), and how many
    /// of them are photos and videos.
    #[serde(default)]
    pub items: u32,
    #[serde(default)]
    pub photos: u32,
    #[serde(default)]
    pub videos: u32,
    /// Once found: whether they started (false: they wait in the main queue, as asked).
    #[serde(default)]
    pub started: bool,
    /// The post's name as its files and folder are named ("author - words"), once looked up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Why nothing was saved (`nothing`, `failed`). A device takes a reason it doesn't know as
    /// `error`. (Not `why`: that key marks the remote control's error answers.)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<PostReason>,
    /// `found` while DDM still looks for more of it (2.4): what one helper found first (the
    /// photos, or the videos) was added at once; another `PostLook` follows with the whole
    /// post. A device that doesn't know it takes the first `found` as the end (its items were
    /// added).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
}

/// How a post's look-up stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PostState {
    /// Being looked up.
    #[default]
    Looking,
    /// Its photos and videos are in the list (`items`).
    Found,
    /// It was read, but holds nothing to save (`reason`).
    Nothing,
    /// It couldn't be read (`reason`).
    Failed,
}

/// Why a post gave nothing to save.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PostReason {
    /// `nothing`: the site shows it only to people signed in (or it is private): the browser
    /// chosen in Options → Sites Logins → Cookies for video sites, signed in there, lets DDM in.
    SignIn,
    /// `nothing`: it was deleted, or the address leads to no post.
    Removed,
    /// `nothing`: it holds no photo or video (words only), or none DDM can read.
    Empty,
    /// `nothing`: a torrent whose files are in its folder already; DDM writes over none of them.
    Exists,
    /// `failed`: the site turned DDM away for now (too many requests, or blocked).
    Refused,
    /// `failed`: the site took too long to answer; a magnet link: nobody who shares the torrent
    /// answered.
    Timeout,
    /// `failed`: DDM is still getting the helpers that read posts (it does by itself).
    NoHelper,
    /// `failed`: anything else.
    Error,
}

impl PostReason {
    /// The state it goes with: read but empty, or not read.
    pub fn state(self) -> PostState {
        match self {
            PostReason::SignIn | PostReason::Removed | PostReason::Empty | PostReason::Exists => {
                PostState::Nothing
            }
            PostReason::Refused
            | PostReason::Timeout
            | PostReason::NoHelper
            | PostReason::Error => PostState::Failed,
        }
    }
}

/// `event: upload-answer`: the person at the computer was asked whether to take a file (a very
/// large one, or one that would nearly fill its drive) and answered. Taken: post it again now
/// (`POST /api/upload` answered `503 waiting-for-ok` meanwhile); refused: it answers
/// `403 refused`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UploadAnswer {
    pub name: String,
    pub size: u64,
    pub ok: bool,
}

/// The app's side of an upload: where a paired device's file goes (`Command::upload`), named and
/// numbered as a download of it would be, in its category's folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UploadAsk {
    pub name: String,
    pub size: u64,
    /// The device's name, as paired, and its id (a folder of its own may be set for it).
    pub device: String,
    #[serde(default)]
    pub device_id: String,
    /// The folder it is in (a folder sent as a folder), cleaned: kept under where it goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// The person already said to take it (asked about it before): never asked again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub approved: bool,
}

/// The app's answer: the file's path (not there yet) and the free space in its folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UploadPlace {
    pub path: String,
    pub free: Option<u64>,
    /// Ask the person first (Options → Remote → Files and reach): `large` (a very large file)
    /// or `nearly-full` (it would leave its drive nearly full).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm: Option<String>,
}

/// An upload came whole and is at `path` (`Command::upload_done`): a finished item in the list,
/// "From <device>", and a notice.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UploadDone {
    pub path: String,
    pub size: u64,
    pub device: String,
    #[serde(default)]
    pub device_id: String,
}
