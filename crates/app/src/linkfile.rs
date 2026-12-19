//! Link files dropped on DDM or given to it: Windows' Internet shortcuts (.url), Linux'
//! desktop links (.desktop with `Type=Link`) and macOS' web locations (.webloc). Each holds one
//! address, which DDM takes as if it had been dropped itself.

use std::path::Path;

/// Larger than any link file: what is bigger isn't one.
const MOST: u64 = 64 * 1024;

/// The address in the link file at `path`; None when it isn't one, or holds none. Reads the
/// disk: for a thread other than the window's (#743).
pub fn address(path: &Path) -> Option<String> {
    let kind = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(kind.as_str(), "url" | "desktop" | "webloc") {
        return None;
    }
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MOST {
        return None;
    }
    address_in(&kind, &std::fs::read(path).ok()?)
}

/// The address a link file of `kind` (its extension) holds.
fn address_in(kind: &str, bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let found = match kind {
        "url" => entry(&text, "[InternetShortcut]", "URL")?.to_owned(),
        "desktop" => {
            // A program's shortcut has the same extension.
            let group = "[Desktop Entry]";
            if entry(&text, group, "Type")? != "Link" {
                return None;
            }
            entry(&text, group, "URL")?.to_owned()
        }
        _ if bytes.starts_with(b"bplist") => in_binary(bytes)?,
        _ => {
            let after = text.split_once("<key>URL</key>")?.1;
            let (value, _) = after.split_once("<string>")?.1.split_once("</string>")?;
            value
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&apos;", "'")
                .replace("&amp;", "&")
        }
    };
    let found = found.trim();
    (!found.is_empty()).then(|| found.to_owned())
}

/// `key`'s value in `group` of a file of `key=value` lines under `[group]` lines.
fn entry<'a>(text: &'a str, group: &str, key: &str) -> Option<&'a str> {
    let mut inside = false;
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line.eq_ignore_ascii_case(group);
        } else if inside
            && let Some((k, v)) = line.split_once('=')
            && k.trim().eq_ignore_ascii_case(key)
        {
            return Some(v.trim());
        }
    }
    None
}

/// The address in a binary property list: its one text with a scheme, an ASCII string (a byte
/// `5n`, n its length, or `5F 1x` and the length in the bytes after).
fn in_binary(bytes: &[u8]) -> Option<String> {
    let colon = bytes.windows(3).position(|w| w == b"://").or_else(|| {
        let magnet = bytes.windows(8).position(|w| w == b"magnet:?")?;
        Some(magnet + 6)
    })?;
    // Back over the scheme to the string's head, the byte that says its length.
    let start = bytes[..colon]
        .iter()
        .rposition(|b| !b.is_ascii_alphanumeric() && !matches!(b, b'+' | b'-' | b'.'))?
        + 1;
    // A length that reads as a letter (0x41 to 0x7A) was taken for the scheme's first.
    (start..colon).find_map(|at| {
        let before = &bytes[..at];
        let len = match before {
            [.., 0x5F, 0x10, n] => usize::from(*n),
            [.., 0x5F, 0x11, a, b] => usize::from(u16::from_be_bytes([*a, *b])),
            [.., n] if (0x51..=0x5E).contains(n) => usize::from(n & 0x0F),
            _ => return None,
        };
        let text = bytes.get(at..at + len)?;
        text.is_ascii()
            .then(|| String::from_utf8_lossy(text).into_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_systems_link_files_are_read() {
        let url = "[{000214A0-0000-0000-C000-000000000046}]\r\nProp3=19,11\r\n\
                   [InternetShortcut]\r\nIDList=\r\nURL=https://example.org/a.zip?x=1&y=2\r\n";
        assert_eq!(
            address_in("url", url.as_bytes()).as_deref(),
            Some("https://example.org/a.zip?x=1&y=2")
        );
        let desktop = "[Desktop Entry]\nEncoding=UTF-8\nName=A file\nType=Link\n\
                       URL=https://example.org/a.zip\nIcon=text-html\n";
        assert_eq!(
            address_in("desktop", desktop.as_bytes()).as_deref(),
            Some("https://example.org/a.zip")
        );
        let webloc = "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict>\n<key>URL</key>\n\
                      <string>https://example.org/a.zip?x=1&amp;y=2</string>\n</dict></plist>";
        assert_eq!(
            address_in("webloc", webloc.as_bytes()).as_deref(),
            Some("https://example.org/a.zip?x=1&y=2")
        );
    }

    #[test]
    fn a_programs_shortcut_holds_no_address() {
        let app = "[Desktop Entry]\nType=Application\nExec=thing\nURL=https://example.org/\n";
        assert_eq!(address_in("desktop", app.as_bytes()), None);
        assert_eq!(
            address_in("url", b"[Other]\r\nURL=https://x.org/\r\n"),
            None
        );
        assert_eq!(address_in("webloc", b"<plist></plist>"), None);
        assert_eq!(address_in("url", b""), None);
    }

    /// As macOS writes it: a dictionary of `URL` and the address, short or long.
    #[test]
    fn a_binary_web_location_is_read() {
        for address in [
            "ftp://a.org/",
            "https://example.org/a-long-name-for-a-file.zip",
            // 0x61 bytes: the length reads as the letter "a" before "https".
            &format!("https://example.org/{}", "x".repeat(0x61 - 20)),
            &format!("https://example.org/{}", "x".repeat(400)),
        ] {
            let mut file = b"bplist00\xd1\x01\x02SURL".to_vec();
            match address.len() {
                n @ 0..15 => file.push(0x50 | n as u8),
                n @ 15..256 => file.extend([0x5F, 0x10, n as u8]),
                n => file.extend([0x5F, 0x11, (n >> 8) as u8, n as u8]),
            }
            file.extend(address.as_bytes());
            file.extend(b"\x08\x0b\x0f\0\0\0\0\0\0\x01\x01");
            assert_eq!(address_in("webloc", &file).as_deref(), Some(address));
        }
        // Cut short, or no text at all.
        assert_eq!(address_in("webloc", b"bplist00\x5F\x10\x40https://a"), None);
        assert_eq!(address_in("webloc", b"bplist00"), None);
    }

    #[test]
    fn only_link_files_are_opened() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Site.URL");
        std::fs::write(&file, "[InternetShortcut]\r\nURL=https://example.org/\r\n").unwrap();
        assert_eq!(address(&file).as_deref(), Some("https://example.org/"));
        let other = dir.path().join("notes.txt");
        std::fs::write(&other, "[InternetShortcut]\r\nURL=https://example.org/\r\n").unwrap();
        assert_eq!(address(&other), None);
        assert_eq!(address(&dir.path().join("gone.url")), None);
    }
}
