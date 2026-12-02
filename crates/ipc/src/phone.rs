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
}

// `GET /api/events` (Server-Sent Events, docs/remote-control.md): `outbox` (data: the phone's
// whole outbox, [OutboxItem]), `list` (the list as `GET /api/list` gives it, when it changed, at
// most once a second), `upload` (an [UploadStatus] that became complete), `ping` (`{}`, every
// 15 s while nothing else is said).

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
}

/// The app's answer: the file's path (not there yet) and the free space in its folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UploadPlace {
    pub path: String,
    pub free: Option<u64>,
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
