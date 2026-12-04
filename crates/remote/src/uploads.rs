//! Files a paired device sends this computer (phone → PC, `/api/upload`): started with their
//! name and size, sent in pieces (`Content-Range`, any order, again after a drop: what came is
//! kept), each written straight to the disk (memory stays flat whatever the size), into a part
//! file beside where the file goes (the app says where: its category's folder, numbered as a
//! download would be). Whole, it takes its name there and the app lists it as a finished download
//! from that device. Kept in `remote/uploads.json` across restarts; one left unfinished for a week
//! is dropped with its part. No path ever comes from the device: only a name, cleaned, and for a
//! folder sent as a folder its own relative folders, each cleaned as a name is ([`clean_folder`]).
//! How each is going moment by moment (speed, stalls, the path) is `crate::receiving`'s.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// The largest file taken (1 TiB), and the most unfinished uploads a device may have at once.
pub const SIZE_MOST: u64 = 1 << 40;
pub const OPEN_MOST: usize = 16;
/// An unfinished upload left this long is dropped.
const KEPT_SECS: u64 = 7 * 24 * 3600;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Upload {
    pub id: String,
    /// The device sending it (its id), and its name as paired.
    pub device: String,
    pub device_name: String,
    pub name: String,
    pub size: u64,
    #[serde(default)]
    pub mime: Option<String>,
    /// Where it goes, and the part file it is written to meanwhile.
    pub dest: PathBuf,
    pub part: PathBuf,
    /// What came, `[from, to)`, in order, merged.
    #[serde(default)]
    pub have: Vec<(u64, u64)>,
    #[serde(default)]
    pub complete: bool,
    /// When it was started or last sent to, seconds since 1970.
    pub at: u64,
    /// The folder it is in (a folder sent as a folder), cleaned: `Trip/Day 1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// The phone's id for the files sent with it, and how many they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_files: Option<u32>,
    /// The SHA-256 the phone said the file has (lowercase hex): checked once whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Once whole: its SHA-256 as read from the disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub got: Option<String>,
}

impl Upload {
    /// Whether every byte came.
    pub fn whole(&self) -> bool {
        self.size == 0 || self.have == [(0, self.size)]
    }

    pub fn status(&self) -> mdm_ipc::phone::UploadStatus {
        mdm_ipc::phone::UploadStatus {
            id: self.id.clone(),
            name: self.name.clone(),
            size: self.size,
            have: ranges_text(&self.have),
            complete: self.complete,
            saved_in: self
                .complete
                .then(|| self.dest.parent()?.file_name())
                .flatten()
                .map(|n| n.to_string_lossy().into_owned()),
            sha256: self.complete.then(|| self.got.clone()).flatten(),
            via: None,
        }
    }

    /// The bytes that came.
    pub fn have_bytes(&self) -> u64 {
        self.have.iter().map(|(a, b)| b - a).sum()
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[derive(Default)]
pub struct Uploads {
    file: Option<PathBuf>,
    list: Vec<Upload>,
}

impl Uploads {
    /// The uploads kept in `file`; the ones left a week dropped with their parts.
    pub fn load(file: Option<PathBuf>) -> Uploads {
        let list = file
            .as_deref()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut u = Uploads { file, list };
        u.prune();
        u
    }

    fn save(&self) {
        if let Some(f) = &self.file
            && let Ok(json) = serde_json::to_vec(&self.list)
        {
            let _ = mdm_ipc::private_write(f, &json);
        }
    }

    fn prune(&mut self) {
        let oldest = now().saturating_sub(KEPT_SECS);
        let (keep, old): (Vec<Upload>, Vec<Upload>) = std::mem::take(&mut self.list)
            .into_iter()
            .partition(|u| u.complete || u.at >= oldest);
        for u in old {
            let _ = std::fs::remove_file(&u.part);
        }
        // Finished ones are kept a day (the phone may ask how it went), then forgotten.
        let day = now().saturating_sub(24 * 3600);
        self.list = keep
            .into_iter()
            .filter(|u| !u.complete || u.at >= day)
            .collect();
    }

    /// The unfinished upload of `name` (in `folder`) and `size` from `device`, to go on with.
    pub fn resumable(
        &self,
        device: &str,
        name: &str,
        folder: Option<&str>,
        size: u64,
    ) -> Option<Upload> {
        self.list
            .iter()
            .find(|u| {
                !u.complete
                    && u.device == device
                    && u.name == name
                    && u.folder.as_deref() == folder
                    && u.size == size
            })
            .cloned()
    }

    /// Every upload kept (unfinished ones, and finished ones of the last day).
    pub fn all(&self) -> Vec<Upload> {
        self.list.clone()
    }

    /// How many unfinished uploads `device` has.
    pub fn open_of(&self, device: &str) -> usize {
        self.list
            .iter()
            .filter(|u| !u.complete && u.device == device)
            .count()
    }

    pub fn add(&mut self, u: Upload) {
        self.prune();
        self.list.push(u);
        self.save();
    }

    /// Upload `id` of `device`.
    pub fn get(&self, id: &str, device: &str) -> Option<Upload> {
        self.list
            .iter()
            .find(|u| u.id == id && u.device == device)
            .cloned()
    }

    /// `[from, to)` of upload `id` came: noted (saved). Its state now.
    pub fn received(&mut self, id: &str, from: u64, to: u64) -> Option<Upload> {
        let u = self.list.iter_mut().find(|u| u.id == id)?;
        if to > from {
            u.have.push((from, to.min(u.size)));
            u.have = merged(std::mem::take(&mut u.have));
        }
        u.at = now();
        let u = u.clone();
        self.save();
        Some(u)
    }

    /// Upload `id` is in place at `dest`, its SHA-256 `got`.
    pub fn finished(&mut self, id: &str, dest: &Path, got: Option<String>) {
        if let Some(u) = self.list.iter_mut().find(|u| u.id == id) {
            u.complete = true;
            u.dest = dest.to_owned();
            u.at = now();
            u.got = got;
        }
        self.save();
    }

    /// Upload `id` came whole but isn't the file the phone has (its checksum differs): what
    /// came is dropped, its part emptied, and the phone sends it all again.
    pub fn reset(&mut self, id: &str) -> Option<Upload> {
        let u = self.list.iter_mut().find(|u| u.id == id)?;
        u.have.clear();
        u.at = now();
        if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&u.part) {
            let _ = f.set_len(0);
        }
        let u = u.clone();
        self.save();
        Some(u)
    }

    /// Cancelled: forgotten, its part deleted.
    pub fn remove(&mut self, id: &str) -> Option<Upload> {
        let at = self.list.iter().position(|u| u.id == id)?;
        let u = self.list.remove(at);
        if !u.complete {
            let _ = std::fs::remove_file(&u.part);
        }
        self.save();
        Some(u)
    }
}

/// `[from, to)` ranges sorted and merged.
pub fn merged(mut r: Vec<(u64, u64)>) -> Vec<(u64, u64)> {
    r.retain(|(a, b)| b > a);
    r.sort_unstable();
    let mut out: Vec<(u64, u64)> = Vec::new();
    for (a, b) in r {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// Ranges as `start-end` (inclusive), separated by commas.
pub fn ranges_text(r: &[(u64, u64)]) -> String {
    r.iter()
        .map(|(a, b)| format!("{a}-{}", b - 1))
        .collect::<Vec<_>>()
        .join(",")
}

/// `Content-Range: bytes a-b/total`: the first and last byte, and the total.
pub fn content_range(header: &str) -> Option<(u64, u64, u64)> {
    let spec = header.trim().strip_prefix("bytes")?.trim();
    let (range, total) = spec.split_once('/')?;
    let (a, b) = range.trim().split_once('-')?;
    let (a, b, total): (u64, u64, u64) = (
        a.trim().parse().ok()?,
        b.trim().parse().ok()?,
        total.trim().parse().ok()?,
    );
    (a <= b && b < total).then_some((a, b, total))
}

/// A file name as the device gave it, made safe to save on any system: its last part only (no
/// folder), no control characters or characters Windows refuses, no dots or spaces at its end,
/// not a device name Windows keeps (CON, NUL…), at most 200 characters; "file" when nothing is
/// left.
pub fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let mut s: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .take(200)
        .collect();
    while s.ends_with(['.', ' ']) {
        s.pop();
    }
    let s = s.trim_start().to_owned();
    // Windows' device names, whatever follows them after a dot (`con.txt`) or spaces before it
    // (`CON .txt`); COM and LPT with a digit, superscript ones (¹²³) included.
    let stem = s.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|n| {
            let mut c = n.chars();
            matches!(
                (c.next(), c.next()),
                (Some('0'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}'), None)
            )
        })
    };
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || numbered("COM")
        || numbered("LPT");
    if s.is_empty() || s == ".." {
        "file".into()
    } else if reserved {
        format!("_{s}")
    } else {
        s
    }
}

/// A folder sent as a folder, as the phone gave it (`Trip/Day 1`), made safe: relative, each
/// part cleaned as a name is ([`clean_name`]), no `.` or `..`, no drive or server, at most 8
/// levels and 240 characters. None when nothing is left.
pub fn clean_folder(folder: &str) -> Option<String> {
    let parts: Vec<String> = folder
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|p| !p.is_empty() && *p != "." && *p != ".." && !p.ends_with(':'))
        .take(8)
        .map(clean_name)
        .collect();
    let mut out = String::new();
    for p in parts {
        if out.chars().count() + p.chars().count() + 1 > 240 {
            break;
        }
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(&p);
    }
    (!out.is_empty()).then_some(out)
}

/// The part file an upload to `dest` is written to meanwhile (as a download's: `.ddm.part`).
pub fn part_of(dest: &Path) -> PathBuf {
    mdm_engine::naming::part_path(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_a_phone_are_safe() {
        assert_eq!(clean_name("../../etc/passwd"), "passwd");
        assert_eq!(clean_name("C:\\Windows\\a.exe"), "a.exe");
        assert_eq!(clean_name("photo: \"best\"?.jpg"), "photo_ _best__.jpg");
        assert_eq!(clean_name("con.txt"), "_con.txt");
        assert_eq!(clean_name("COM1"), "_COM1");
        assert_eq!(clean_name("COMMENT.txt"), "COMMENT.txt");
        assert_eq!(clean_name("COM\u{b9}.txt"), "_COM\u{b9}.txt");
        assert_eq!(clean_name("lpt3"), "_lpt3");
        assert_eq!(clean_name("CON .txt"), "_CON .txt");
        assert_eq!(clean_name("COM10.txt"), "COM10.txt");
        assert_eq!(clean_name("x. . "), "x");
        assert_eq!(clean_name(".."), "file");
        assert_eq!(clean_name(""), "file");
        assert_eq!(
            clean_name("\u{645}\u{644}\u{641}.pdf"),
            "\u{645}\u{644}\u{641}.pdf"
        );
        assert!(clean_name(&"a".repeat(500)).chars().count() <= 200);
    }

    #[test]
    fn folders_from_a_phone_stay_inside() {
        assert_eq!(clean_folder("Trip/Day 1").as_deref(), Some("Trip/Day 1"));
        assert_eq!(
            clean_folder("../../Windows/System32").as_deref(),
            Some("Windows/System32")
        );
        assert_eq!(clean_folder("C:\\Users\\x").as_deref(), Some("Users/x"));
        assert_eq!(
            clean_folder("\\\\server\\share\\a").as_deref(),
            Some("server/share/a")
        );
        assert_eq!(clean_folder("/abs/olute/").as_deref(), Some("abs/olute"));
        assert_eq!(clean_folder("con/a?b").as_deref(), Some("_con/a_b"));
        assert_eq!(clean_folder("./.././"), None);
        assert_eq!(clean_folder(""), None);
        assert_eq!(
            clean_folder("1/2/3/4/5/6/7/8/9/10").as_deref(),
            Some("1/2/3/4/5/6/7/8"),
            "8 levels at most"
        );
        let long = vec!["b".repeat(100); 5].join("/");
        assert!(clean_folder(&long).unwrap().chars().count() <= 240);
    }

    #[test]
    fn pieces_add_up() {
        assert_eq!(
            merged(vec![(10, 20), (0, 10), (30, 40), (15, 25)]),
            vec![(0, 25), (30, 40)]
        );
        assert_eq!(ranges_text(&[(0, 25), (30, 40)]), "0-24,30-39");
        assert_eq!(ranges_text(&[]), "");
        assert_eq!(content_range("bytes 0-99/1000"), Some((0, 99, 1000)));
        assert_eq!(content_range("bytes 999-999/1000"), Some((999, 999, 1000)));
        assert_eq!(content_range("bytes 10-5/1000"), None);
        assert_eq!(content_range("bytes 0-1000/1000"), None, "past the end");
        assert_eq!(content_range("bytes */1000"), None);
    }

    #[test]
    fn kept_resumed_and_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("uploads.json");
        let part = dir.path().join("a.bin.ddm.part");
        std::fs::write(&part, b"x").unwrap();
        let mut u = Uploads::load(Some(store.clone()));
        u.add(Upload {
            id: "u1".into(),
            device: "phone".into(),
            device_name: "Pixel".into(),
            name: "a.bin".into(),
            size: 100,
            dest: dir.path().join("a.bin"),
            part: part.clone(),
            at: now(),
            folder: Some("Trip".into()),
            ..Default::default()
        });
        u.received("u1", 0, 40);
        u.received("u1", 60, 100);
        let back = Uploads::load(Some(store.clone()));
        assert!(
            back.resumable("phone", "a.bin", None, 100).is_none(),
            "another folder's file of that name"
        );
        let got = back.resumable("phone", "a.bin", Some("Trip"), 100).unwrap();
        assert_eq!(got.status().have, "0-39,60-99");
        assert_eq!(got.have_bytes(), 80);
        assert!(back.get("u1", "tablet").is_none(), "another device's");
        let mut back = back;
        let done = back.received("u1", 40, 60).unwrap();
        assert!(done.whole());
        // Its checksum differed: everything again, the part emptied.
        std::fs::write(&part, vec![7u8; 100]).unwrap();
        let again = back.reset("u1").unwrap();
        assert_eq!((again.have_bytes(), again.status().have.as_str()), (0, ""));
        assert_eq!(std::fs::metadata(&part).unwrap().len(), 0);
        assert!(back.remove("u1").is_some());
        assert!(!part.exists(), "cancelled: its part deleted");
    }

    #[test]
    fn a_finished_upload_tells_its_checksum() {
        let mut u = Upload {
            id: "u2".into(),
            name: "a.bin".into(),
            size: 3,
            dest: PathBuf::from("/x/Phone/a.bin"),
            got: Some("ab".into()),
            ..Default::default()
        };
        assert_eq!(u.status().sha256, None, "not before it is whole");
        u.complete = true;
        let s = u.status();
        assert_eq!(s.sha256.as_deref(), Some("ab"));
        assert_eq!(s.saved_in.as_deref(), Some("Phone"));
    }
}
