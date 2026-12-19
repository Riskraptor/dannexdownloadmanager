//! Mark of the Web: where a downloaded file came from, written as browsers write it, so the
//! system checks the file when it opens (Windows' SmartScreen and Office's Protected View read
//! the `Zone.Identifier` stream; macOS' Gatekeeper the quarantine attribute; Linux file managers
//! show `user.xdg.origin.url`). The writing itself is win32's and unix's `mark_downloaded`; what
//! is written is decided here, the same on every system.
//!
//! Direct downloads are marked on their part file before its first byte (the engine's
//! `on_file_created`, the final rename keeping the mark), videos and galleries once their files
//! are in place (`App::flush_pending_mark`), torrents' files as librqbit makes them, and files
//! extracted from an archive as they are written (extractq.rs). [`ensure`] looks again once a
//! download is complete and in place: a part file kept on a drive that holds no marks (a FAT
//! USB stick as the temporary folder) arrives unmarked, and gets its mark then.

use std::path::Path;

/// Options → Downloads → Virus checking → "Mark downloaded files as coming from the internet":
/// on unless turned off (`Settings::mark_of_web`).
static ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub(super) fn set_on(on: bool) {
    ON.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether downloaded files are marked (win32's and unix's `mark_downloaded` ask).
pub fn on() -> bool {
    ON.load(std::sync::atomic::Ordering::Relaxed)
}

/// The address a mark gives for `url`: a web or FTP address without its user name and password
/// (as browsers write it), nothing for other schemes (a magnet link, a local file).
pub fn origin(url: &url::Url) -> Option<String> {
    if !matches!(url.scheme(), "http" | "https" | "ftp" | "ftps") {
        return None;
    }
    let mut u = url.clone();
    let _ = u.set_username("");
    let _ = u.set_password(None);
    u.set_fragment(None);
    Some(u.to_string())
}

/// What a mark says of a file that came from elsewhere but has no web address (a paired phone's):
/// what browsers write then.
const NO_ADDRESS: &str = "about:internet";

/// Where the mark on a download's file says it came from: its address ([`origin`]); for a file
/// a paired phone sent (listed by where it is on this computer, `file:`), no address. None: it
/// isn't marked here (a torrent's files are, as they are made).
pub fn marked_from(url: &url::Url) -> Option<String> {
    origin(url).or_else(|| (url.scheme() == "file").then(|| NO_ADDRESS.to_owned()))
}

/// One line of a mark: what follows a line break never becomes a key of its own.
fn one_line(s: &str) -> &str {
    s.split(['\r', '\n']).next().unwrap_or("")
}

/// Windows' `Zone.Identifier` stream for a file from `host` (the file's address), found on the
/// page `referrer`: the Internet zone (3), as Edge and Chrome write it. A referrer that isn't a
/// web page is left out.
// Written by win32.rs; tested everywhere.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn zone_identifier(host: &str, referrer: Option<&str>) -> String {
    let mut text = String::from("[ZoneTransfer]\r\nZoneId=3\r\n");
    if let Some(r) = referrer.filter(|r| r.starts_with("http://") || r.starts_with("https://")) {
        text.push_str("ReferrerUrl=");
        text.push_str(one_line(r));
        text.push_str("\r\n");
    }
    text.push_str("HostUrl=");
    text.push_str(one_line(host));
    text.push_str("\r\n");
    text
}

/// macOS' "Where from" (`com.apple.metadata:kMDItemWhereFroms`, what Finder's Get Info shows and
/// Safari writes): the addresses as a binary property list, an array of strings.
// Written by unix.rs on macOS only; tested everywhere.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn where_froms(addresses: &[&str]) -> Vec<u8> {
    let mut objects: Vec<Vec<u8>> = Vec::with_capacity(addresses.len() + 1);
    // Object 0: the array, its members' references (one byte each: fewer than 255 objects).
    let n = addresses.len().min(254);
    let mut array = Vec::new();
    push_marker(&mut array, 0xA0, n);
    array.extend((1..=n).map(|i| i as u8));
    objects.push(array);
    for a in &addresses[..n] {
        let mut o = Vec::new();
        if a.is_ascii() {
            push_marker(&mut o, 0x50, a.len());
            o.extend_from_slice(a.as_bytes());
        } else {
            let units: Vec<u16> = a.encode_utf16().collect();
            push_marker(&mut o, 0x60, units.len());
            o.extend(units.iter().flat_map(|u| u.to_be_bytes()));
        }
        objects.push(o);
    }
    let mut out = b"bplist00".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for o in &objects {
        offsets.push(out.len() as u64);
        out.extend_from_slice(o);
    }
    let table = out.len() as u64;
    let size: u8 = match table {
        0..=0xFF => 1,
        0x100..=0xFFFF => 2,
        _ => 4,
    };
    for off in offsets {
        out.extend_from_slice(&off.to_be_bytes()[8 - size as usize..]);
    }
    out.extend_from_slice(&[0; 6]);
    out.push(size);
    out.push(1);
    out.extend_from_slice(&(objects.len() as u64).to_be_bytes());
    out.extend_from_slice(&0u64.to_be_bytes());
    out.extend_from_slice(&table.to_be_bytes());
    out
}

/// A binary property list's object marker `kind` with its count: in the marker's low half up to
/// 14, else 15 there and the count as an integer object after it.
fn push_marker(out: &mut Vec<u8>, kind: u8, count: usize) {
    if count < 15 {
        out.push(kind | count as u8);
        return;
    }
    out.push(kind | 0x0F);
    match count {
        0..=0xFF => out.extend_from_slice(&[0x10, count as u8]),
        0x100..=0xFFFF => {
            out.push(0x11);
            out.extend_from_slice(&(count as u16).to_be_bytes());
        }
        _ => {
            out.push(0x12);
            out.extend_from_slice(&(count as u32).to_be_bytes());
        }
    }
}

/// Whether Windows' mark is on `path` (its `Zone.Identifier` stream is there).
#[cfg(windows)]
pub fn has_zone(path: &Path) -> bool {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    std::fs::metadata(stream).is_ok()
}

/// A finished download's file, in place: marked from `url` (found on `referrer`) unless it is
/// already, its modification time kept (the server's date, when the file took it). On Linux and
/// macOS the attributes are set again (that leaves the file's date as it is).
pub fn ensure(path: &Path, url: &url::Url, referrer: Option<&str>) {
    if !on() || !path.is_file() {
        return;
    }
    let Some(host) = marked_from(url) else {
        return;
    };
    #[cfg(windows)]
    {
        if has_zone(path) {
            return;
        }
        let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        crate::win32::mark_downloaded(path, &host, referrer);
        if let Some(t) = modified
            && let Ok(f) = std::fs::OpenOptions::new().write(true).open(path)
        {
            let _ = f.set_modified(t);
        }
        tracing::info!(
            "safety: marked {} as downloaded from the internet",
            path.display()
        );
    }
    #[cfg(unix)]
    crate::unix::mark_downloaded(path, &host, referrer);
}
