//! Files DDM sends to the paired devices (right-click → Send to phone): each is offered on the
//! page, which saves it from an address of its own (`/get/<id>/<key>/<name>`): a random key
//! only paired devices are given (in the list they ask for with their token), for that one
//! file, for a week. The browser's download asks for parts of it (HTTP ranges), so a phone that
//! loses the network goes on where it was. DDM's phone app gets them as its outbox
//! (`/api/outbox`): files and links, to every paired device or one, kept until it says it has
//! them; how each send is going is what the app shows ([`Sent::sends`]): waiting for the phone,
//! sending (how far), delivered (every byte went), saved on the phone (it said so), each
//! cancellable per phone. A folder is sent as a folder: each of its files with the folder it is in.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// How long a file stays offered (a phone that is away gets it when it comes back).
pub const KEPT: Duration = Duration::from_secs(7 * 24 * 3600);
/// A send whose bytes moved this lately is going on.
const SENDING_FOR: Duration = Duration::from_secs(10);
/// The most files offered at once (the oldest leave first; a folder's files count one by one).
const MAX_OFFERS: usize = 2000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Offer {
    pub id: String,
    /// The address's secret part.
    key: String,
    path: PathBuf,
    pub name: String,
    pub size: u64,
    /// Seconds since 1970.
    pub at: u64,
    /// The devices that saved or dismissed it: no longer shown to them.
    #[serde(default)]
    done: Vec<String>,
    /// The one device it is for (its id); none: every paired device.
    #[serde(default)]
    pub to: Option<String>,
    /// A link for the device to download itself (no file then).
    #[serde(default)]
    pub link: Option<String>,
    /// The devices every byte of it went to (they haven't said they saved it yet).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    delivered: Vec<String>,
    /// The devices it was taken back from (Cancel): no longer offered to them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dropped: Vec<String>,
    /// A file of a folder sent as a folder: the folder it is in (`Photos/2024`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

/// How a send to one device is going.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Going {
    /// Not taken yet (the phone is away, or its app closed).
    Waiting,
    /// Its bytes are moving: this far, of its size.
    Sending(u64, u64),
    /// Every byte went; the device hasn't said it saved it yet.
    Delivered,
    /// The device said it has it (saved on the phone).
    Received,
}

/// One send to one device, as the app shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendView {
    pub id: String,
    pub name: String,
    /// A link (not a file).
    pub link: bool,
    /// The device's id.
    pub device: String,
    pub going: Going,
    pub size: u64,
    pub folder: Option<String>,
    /// When it was sent (or sent again), Unix seconds.
    pub at: u64,
}

/// A file to offer, looked at: its name on the phone, its size, the folder it is in. Made
/// before the offers are locked: the window reads them at every frame, and a sleeping or a
/// network drive can take seconds to answer.
#[derive(Clone, Debug)]
pub struct Looked {
    path: PathBuf,
    name: String,
    size: u64,
    folder: Option<String>,
}

impl Looked {
    /// Look at the file at `path`, named `name` on the phone, in `folder` of a folder sent as a
    /// folder.
    pub fn at(path: &Path, name: &str, folder: Option<&str>) -> std::io::Result<Looked> {
        let meta = std::fs::metadata(path)?;
        if !meta.is_file() {
            return Err(std::io::Error::other("not a file"));
        }
        Ok(Looked {
            path: path.to_owned(),
            name: clean_name(name),
            size: meta.len(),
            folder: folder.map(str::to_owned),
        })
    }
}

/// What a paired device is shown of an offer.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Shown {
    pub id: String,
    pub name: String,
    pub size: u64,
    /// Where the page saves it from.
    pub url: String,
}

#[derive(Default)]
pub struct Sent {
    file: Option<PathBuf>,
    offers: Vec<Offer>,
    /// How far each (offer, device) got, and when its bytes last moved (this run only).
    moved: std::collections::HashMap<(String, String), (u64, std::time::Instant)>,
    /// The devices that take their outbox (DDM's phone app), this run: their list doesn't show
    /// the files offered too ([`Sent::shown_to`]).
    apps: HashSet<String>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `n` random bytes as hex, from the system's generator.
pub(crate) fn random_hex(n: usize) -> String {
    let mut b = vec![0u8; n];
    aws_lc_rs::rand::fill(&mut b).expect("the system's random numbers");
    hex::encode(b)
}

/// Equal, in a time that doesn't tell where they differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

impl Sent {
    /// The offers kept in `file` (none when it can't be read), those still fresh. Whether their
    /// files are still there is asked later, beside whoever waits ([`Sent::gone`]).
    pub fn load(file: Option<PathBuf>) -> Sent {
        let offers = file
            .as_deref()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut s = Sent {
            file,
            offers,
            moved: Default::default(),
            apps: Default::default(),
        };
        s.expire();
        s
    }

    fn save(&self) {
        if let Some(f) = &self.file
            && let Ok(json) = serde_json::to_vec(&self.offers)
        {
            let _ = mdm_ipc::private_write(f, &json);
        }
    }

    /// The offers that ran out leave, and the oldest past the most kept. No look at the disk
    /// here: the window waits for the offers.
    fn expire(&mut self) {
        let oldest = now().saturating_sub(KEPT.as_secs());
        self.offers.retain(|o| o.at >= oldest);
        let over = self.offers.len().saturating_sub(MAX_OFFERS);
        self.offers.drain(..over);
    }

    /// The files on offer, to look at with the offers unlocked ([`Sent::gone`]).
    pub fn files(&self) -> HashSet<PathBuf> {
        self.offers
            .iter()
            .filter(|o| o.link.is_none())
            .map(|o| o.path.clone())
            .collect()
    }

    /// These files are no longer there (deleted, moved): no longer offered. Whether any was.
    pub fn gone(&mut self, files: &HashSet<PathBuf>) -> bool {
        let before = self.offers.len();
        self.offers
            .retain(|o| o.link.is_some() || !files.contains(&o.path));
        self.offers.len() != before
    }

    /// Offer `files` to device `to` (None: every paired device), written down once: their ids,
    /// in order.
    pub fn add_many(&mut self, files: Vec<Looked>, to: Option<&str>) -> Vec<String> {
        let ids = files
            .into_iter()
            .map(|f| {
                let id = random_hex(8);
                self.offers.push(Offer {
                    id: id.clone(),
                    key: random_hex(16),
                    path: f.path,
                    name: f.name,
                    size: f.size,
                    at: now(),
                    done: Vec::new(),
                    to: to.map(str::to_owned),
                    link: None,
                    delivered: Vec::new(),
                    dropped: Vec::new(),
                    folder: f.folder,
                });
                id
            })
            .collect();
        self.expire();
        self.save();
        ids
    }

    /// Offer one file to device `to` (None: every paired device): its id.
    pub fn add(&mut self, file: Looked, to: Option<&str>) -> String {
        self.add_many(vec![file], to).pop().unwrap_or_default()
    }

    /// Send link `url` (named `name`) to device `to` (None: every one), for it to download.
    pub fn add_link(&mut self, url: &str, name: &str, to: Option<&str>) -> String {
        let id = random_hex(8);
        self.offers.push(Offer {
            id: id.clone(),
            key: random_hex(16),
            path: PathBuf::new(),
            name: clean_name(name),
            size: 0,
            at: now(),
            done: Vec::new(),
            to: to.map(str::to_owned),
            link: Some(url.chars().take(8192).collect()),
            delivered: Vec::new(),
            dropped: Vec::new(),
            folder: None,
        });
        self.expire();
        self.save();
        id
    }

    fn for_device<'a>(
        &'a self,
        device: &'a str,
    ) -> impl DoubleEndedIterator<Item = &'a Offer> + 'a {
        self.offers.iter().filter(move |o| {
            o.to.as_deref().is_none_or(|t| t == device)
                && !o.done.iter().any(|d| d == device)
                && !o.dropped.iter().any(|d| d == device)
        })
    }

    /// What device `device` has to take, newest first (`GET /api/outbox`).
    pub fn outbox(&mut self, device: &str) -> Vec<mdm_ipc::phone::OutboxItem> {
        self.expire();
        self.for_device(device)
            .rev()
            .map(|o| mdm_ipc::phone::OutboxItem {
                id: o.id.clone(),
                name: o.name.clone(),
                kind: if o.link.is_some() { "link" } else { "file" }.into(),
                size: o.link.is_none().then_some(o.size),
                mime: o.link.is_none().then(|| media_type(&o.name).to_owned()),
                url: o.link.clone(),
                folder: o.folder.clone(),
            })
            .collect()
    }

    /// The file of offer `id` for device `device` (its path and name), while it has it to take.
    pub fn file_for(&mut self, id: &str, device: &str) -> Option<(PathBuf, String)> {
        self.expire();
        self.for_device(device)
            .find(|o| o.id == id && o.link.is_none())
            .map(|o| (o.path.clone(), o.name.clone()))
    }

    /// Offer `id`'s bytes to `device` reached `at`; at its end, it is delivered (kept).
    pub fn moved(&mut self, id: &str, device: &str, at: u64) {
        let k = (id.to_owned(), device.to_owned());
        let e = self
            .moved
            .entry(k)
            .or_insert((0, std::time::Instant::now()));
        *e = (e.0.max(at), std::time::Instant::now());
        if let Some(o) = self.offers.iter_mut().find(|o| o.id == id)
            && at >= o.size
            && !o.delivered.iter().any(|d| d == device)
        {
            o.delivered.push(device.to_owned());
            self.save();
        }
    }

    /// Take offer `id` back from `device` (Cancel): no longer offered to it; an offer for that
    /// device alone (or whose every device it was taken back from) goes.
    pub fn cancel(&mut self, id: &str, device: &str) {
        if let Some(o) = self.offers.iter_mut().find(|o| o.id == id)
            && !o.dropped.iter().any(|d| d == device)
        {
            o.dropped.push(device.to_owned());
        }
        self.offers.retain(|o| {
            !(o.id == id
                && o.to
                    .as_deref()
                    .is_some_and(|t| o.dropped.iter().any(|d| d == t)))
        });
        self.moved.retain(|(i, d), _| !(i == id && d == device));
        self.save();
    }

    /// Send `id` again (it failed on the phone, or ran out): offered anew, to its devices.
    pub fn again(&mut self, id: &str) {
        if let Some(o) = self.offers.iter_mut().find(|o| o.id == id) {
            o.done.clear();
            o.delivered.clear();
            o.dropped.clear();
            o.at = now();
        }
        self.moved.retain(|(i, _), _| i != id);
        self.save();
    }

    /// No longer sent.
    pub fn remove(&mut self, id: &str) {
        self.offers.retain(|o| o.id != id);
        self.moved.retain(|(i, _), _| i != id);
        self.save();
    }

    /// Each send to each of `devices` (ids) it is for, newest first, and how it is going.
    pub fn sends(&mut self, devices: &[String]) -> Vec<SendView> {
        self.expire();
        let mut out = Vec::new();
        for o in self.offers.iter().rev() {
            for d in devices.iter().filter(|d| {
                o.to.as_deref().is_none_or(|t| t == *d) && !o.dropped.iter().any(|x| x == *d)
            }) {
                let going = if o.done.iter().any(|x| x == d) {
                    Going::Received
                } else if o.delivered.iter().any(|x| x == d) {
                    Going::Delivered
                } else {
                    match self.moved.get(&(o.id.clone(), d.clone())) {
                        Some((at, t)) if t.elapsed() < SENDING_FOR => Going::Sending(*at, o.size),
                        _ => Going::Waiting,
                    }
                };
                out.push(SendView {
                    id: o.id.clone(),
                    name: o.name.clone(),
                    link: o.link.is_some(),
                    device: d.clone(),
                    going,
                    size: o.size,
                    folder: o.folder.clone(),
                    at: o.at,
                });
            }
        }
        out
    }

    /// Device `device` takes its outbox (it asked for it, or for its events): DDM's phone app.
    pub fn takes_outbox(&mut self, device: &str) {
        if !self.apps.contains(device) {
            self.apps.insert(device.to_owned());
        }
    }

    /// The offers `device` hasn't saved or dismissed, newest first. None for a device that takes
    /// its outbox: each file is there under the same id, and a phone app that took both lists
    /// saved it twice.
    pub fn shown_to(&mut self, device: &str) -> Vec<Shown> {
        if self.apps.contains(device) {
            return Vec::new();
        }
        self.expire();
        // The page saves files; links are the phone app's.
        self.for_device(device)
            .rev()
            .filter(|o| o.link.is_none())
            .map(|o| Shown {
                id: o.id.clone(),
                name: o.name.clone(),
                size: o.size,
                url: format!("get/{}/{}/{}", o.id, o.key, encode_segment(&o.name)),
            })
            .collect()
    }

    /// `device` saved or dismissed offer `id`.
    pub fn done(&mut self, id: &str, device: &str) {
        if let Some(o) = self.offers.iter_mut().find(|o| o.id == id)
            && !o.done.iter().any(|d| d == device)
        {
            o.done.push(device.to_owned());
            self.save();
        }
    }

    /// The file offer `id` with key `key` holds (its path and name), while offered.
    pub fn get(&mut self, id: &str, key: &str) -> Option<(PathBuf, String)> {
        self.expire();
        self.offers
            .iter()
            .find(|o| o.id == id && o.link.is_none() && same(&o.key, key))
            .map(|o| (o.path.clone(), o.name.clone()))
    }

    /// Every offer (the app's list).
    pub fn all(&self) -> Vec<Offer> {
        self.offers.clone()
    }
}

/// A file name for the phone: no folders, no control characters.
fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let clean: String = base.chars().filter(|c| !c.is_control()).collect();
    if clean.trim().is_empty() {
        "file".into()
    } else {
        clean
    }
}

/// `name` as one path segment of an address.
fn encode_segment(name: &str) -> String {
    use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
    const KEEP: &AsciiSet = &NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'~');
    utf8_percent_encode(name, KEEP).to_string()
}

/// `Content-Disposition` for saving `name`: an ASCII stand-in and the name itself (RFC 6266).
pub fn disposition(name: &str) -> String {
    format!("attachment; {}", filename(name))
}

/// `Content-Disposition` for playing `name` where it is opened (DDM's phone app, a browser's
/// player), its name kept for saving.
pub fn inline(name: &str) -> String {
    format!("inline; {}", filename(name))
}

/// The `filename` parameters for `name`: an ASCII stand-in and the name itself (RFC 6266).
fn filename(name: &str) -> String {
    let ascii: String = name
        .chars()
        .map(|c| {
            if c.is_ascii() && !c.is_ascii_control() && c != '"' && c != '\\' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!(
        "filename=\"{ascii}\"; filename*=UTF-8''{}",
        encode_segment(name)
    )
}

/// The media type a phone saves `name` as (its player opens it).
pub fn media_type(name: &str) -> &'static str {
    let ext = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    // A player picks its reader by these (subtitles beside a video too); a page's own types
    // (HTML, scripts) are never given: such a file is only saved.
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "ts" | "m2ts" | "mts" => "video/mp2t",
        "3gp" => "video/3gpp",
        "flv" => "video/x-flv",
        "wmv" => "video/x-ms-wmv",
        "mpg" | "mpeg" => "video/mpeg",
        "mp3" => "audio/mpeg",
        "m4a" | "m4b" => "audio/mp4",
        "aac" => "audio/aac",
        "opus" | "ogg" | "oga" => "audio/ogg",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "wma" => "audio/x-ms-wma",
        "srt" => "application/x-subrip",
        "vtt" => "text/vtt",
        "ass" | "ssa" => "text/x-ssa",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "apk" => "application/vnd.android.package-archive",
        _ => "application/octet-stream",
    }
}

/// The part a `Range` header asks for of a file of `size` bytes: `None` for the whole file (no
/// header, or one this server doesn't serve: several ranges, another unit), `Some(Err(()))`
/// for one past the end (416), else the first and last byte.
pub fn range(header: Option<&str>, size: u64) -> Option<Result<(u64, u64), ()>> {
    let spec = header?.trim().strip_prefix("bytes=")?.trim();
    if spec.contains(',') {
        return None;
    }
    let (a, b) = spec.split_once('-')?;
    let (a, b) = (a.trim(), b.trim());
    let r = if a.is_empty() {
        // The last `b` bytes.
        let n: u64 = b.parse().ok()?;
        if n == 0 || size == 0 {
            return Some(Err(()));
        }
        (size.saturating_sub(n), size - 1)
    } else {
        let start: u64 = a.parse().ok()?;
        let end = if b.is_empty() {
            size.saturating_sub(1)
        } else {
            b.parse::<u64>().ok()?.min(size.saturating_sub(1))
        };
        if start >= size || end < start {
            return Some(Err(()));
        }
        (start, end)
    };
    Some(Ok(r))
}

/// A strong validator of the file as it is (its size and time): a download resumed after it
/// changed starts again (`If-Range`).
pub fn etag(meta: &std::fs::Metadata) -> String {
    let secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    format!("\"{:x}-{:x}\"", meta.len(), secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(range(None, 100), None);
        assert_eq!(range(Some("bytes=0-9"), 100), Some(Ok((0, 9))));
        assert_eq!(range(Some("bytes=50-"), 100), Some(Ok((50, 99))));
        assert_eq!(range(Some("bytes=-10"), 100), Some(Ok((90, 99))));
        assert_eq!(range(Some("bytes=90-500"), 100), Some(Ok((90, 99))));
        assert_eq!(range(Some("bytes=100-"), 100), Some(Err(())));
        assert_eq!(range(Some("bytes=9-3"), 100), Some(Err(())));
        assert_eq!(range(Some("bytes=-0"), 100), Some(Err(())));
        assert_eq!(
            range(Some("bytes=0-1,5-6"), 100),
            None,
            "several: the whole"
        );
        assert_eq!(range(Some("items=0-1"), 100), None);
        assert_eq!(range(Some("bytes=x-1"), 100), None);
    }

    fn look(file: &Path, name: &str, folder: Option<&str>) -> Looked {
        Looked::at(file, name, folder).unwrap()
    }

    /// Past the most offered at once the oldest leave, a whole folder at a time too.
    #[test]
    fn the_oldest_offers_leave_first() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.jpg");
        std::fs::write(&file, b"x").unwrap();
        let mut s = Sent::load(None);
        let first = s.add(look(&file, "first.jpg", None), None);
        let many = vec![look(&file, "a.jpg", Some("Trip")); MAX_OFFERS];
        let ids = s.add_many(many, Some("p"));
        assert_eq!(ids.len(), MAX_OFFERS);
        assert_eq!(s.all().len(), MAX_OFFERS);
        assert!(s.all().iter().all(|o| o.id != first));
        assert_eq!(s.outbox("p")[0].id, ids[MAX_OFFERS - 1], "newest first");
    }

    #[test]
    fn offers_are_kept_per_device_and_keyed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("song.mp3");
        std::fs::write(&file, b"0123456789").unwrap();
        let store = dir.path().join("sent.json");
        let mut s = Sent::load(Some(store.clone()));
        let id = s.add(look(&file, "../../song\u{7}.mp3", None), None);
        let shown = s.shown_to("phone");
        assert_eq!(shown.len(), 1);
        assert_eq!(
            shown[0].name, "song.mp3",
            "no folders, no control characters"
        );
        assert_eq!(shown[0].size, 10);
        let key = shown[0].url.split('/').nth(2).unwrap().to_owned();
        assert_eq!(key.len(), 32, "128 bits");
        assert!(s.get(&id, &key).is_some());
        assert!(s.get(&id, &"0".repeat(32)).is_none(), "another key");
        assert!(s.get(&id, "").is_none());
        // Kept across a restart.
        let mut again = Sent::load(Some(store.clone()));
        assert_eq!(again.shown_to("phone").len(), 1);
        // Dismissed by one device: still offered to the others.
        again.done(&id, "phone");
        assert!(again.shown_to("phone").is_empty());
        assert_eq!(again.shown_to("tablet").len(), 1);
        // The file gone: no longer offered.
        std::fs::remove_file(&file).unwrap();
        assert!(Looked::at(&file, "song.mp3", None).is_err());
        assert_eq!(again.files(), [file.clone()].into());
        assert!(again.gone(&again.files()));
        assert!(!again.gone(&[file].into()), "once");
        assert!(again.shown_to("tablet").is_empty());
        assert!(again.get(&id, &key).is_none());
    }

    /// Waiting, sending, delivered (every byte went), saved on the phone; cancelled for one
    /// phone only; a folder's file says its folder.
    #[test]
    fn each_send_has_its_stage() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.jpg");
        std::fs::write(&file, b"0123456789").unwrap();
        let mut s = Sent::load(Some(dir.path().join("sent.json")));
        let id = s.add(look(&file, "a.jpg", Some("Photos/2024")), None);
        let both = ["p".to_owned(), "t".to_owned()];
        let going = |s: &mut Sent, d: &str| {
            s.sends(&both)
                .into_iter()
                .find(|v| v.device == d)
                .map(|v| v.going)
        };
        assert_eq!(going(&mut s, "p"), Some(Going::Waiting));
        assert_eq!(s.outbox("p")[0].folder.as_deref(), Some("Photos/2024"));
        s.moved(&id, "p", 4);
        assert_eq!(going(&mut s, "p"), Some(Going::Sending(4, 10)));
        s.moved(&id, "p", 10);
        assert_eq!(going(&mut s, "p"), Some(Going::Delivered));
        // Delivered is kept across a restart (the bytes went); saved once the phone says so.
        let mut s = Sent::load(Some(dir.path().join("sent.json")));
        assert_eq!(going(&mut s, "p"), Some(Going::Delivered));
        s.done(&id, "p");
        assert_eq!(going(&mut s, "p"), Some(Going::Received));
        // Cancelled for the tablet only: no longer in its outbox, still the phone's.
        s.cancel(&id, "t");
        assert_eq!(going(&mut s, "t"), None);
        assert!(s.outbox("t").is_empty());
        assert_eq!(going(&mut s, "p"), Some(Going::Received));
        // Sent again: to both, from the start.
        s.again(&id);
        assert_eq!(going(&mut s, "t"), Some(Going::Waiting));
        // One phone's own send, cancelled: gone.
        let one = s.add(look(&file, "a.jpg", None), Some("p"));
        s.cancel(&one, "p");
        assert!(s.all().iter().all(|o| o.id != one));
    }

    #[test]
    fn a_device_that_takes_its_outbox_is_not_offered_the_same_files_in_its_list() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("clip.mp4");
        std::fs::write(&file, b"0123456789").unwrap();
        let mut s = Sent::load(None);
        let id = s.add(look(&file, "clip.mp4", None), Some("phone"));
        // One send, in both lists under one id: the page's list and the app's outbox.
        assert_eq!(s.shown_to("phone")[0].id, id);
        assert_eq!(s.outbox("phone")[0].id, id);
        // The phone app asks for its outbox: from then on it has it there alone.
        s.takes_outbox("phone");
        assert!(s.shown_to("phone").is_empty());
        assert_eq!(s.outbox("phone").len(), 1);
        // Another device (a browser's page) still sees what is sent to every device in its list.
        s.add(look(&file, "clip.mp4", None), None);
        assert_eq!(s.shown_to("browser").len(), 1);
    }

    #[test]
    fn names_for_saving() {
        assert_eq!(
            disposition("Ünïcode \"song\".mp3"),
            "attachment; filename=\"_n_code _song_.mp3\"; filename*=UTF-8''%C3%9Cn%C3%AFcode%20%22song%22.mp3"
        );
        assert_eq!(media_type("a.MP4"), "video/mp4");
        assert_eq!(media_type("a.bin"), "application/octet-stream");
    }
}
