//! What a file really is, from its first bytes (its "magic"), against what its name says: a
//! program named like a video or a document (the old trick of `movie.mp4` that is an `.exe`), or
//! a web page saved under an archive's or a program's name (a site's error page instead of the
//! file). Only those two are told: other differences (an `.mp4` that is Matroska, a `.jpg` that
//! is PNG) are common and harmless.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// How much of a file is read to tell what it is.
pub const HEAD: usize = 8 << 10;

/// What a file's bytes say it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Content {
    WindowsProgram,
    LinuxProgram,
    MacProgram,
    WebPage,
    Archive,
    Document,
    Image,
    Video,
    Audio,
}

/// What a name's extension says a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Program,
    Archive,
    Video,
    Audio,
    Image,
    /// PDF, office documents, e-books.
    Document,
    /// Plain text (a web page's source may well be one).
    Text,
    Page,
}

impl Content {
    pub fn family(self) -> Family {
        match self {
            Content::WindowsProgram | Content::LinuxProgram | Content::MacProgram => {
                Family::Program
            }
            Content::WebPage => Family::Page,
            Content::Archive => Family::Archive,
            Content::Document => Family::Document,
            Content::Image => Family::Image,
            Content::Video => Family::Video,
            Content::Audio => Family::Audio,
        }
    }

    pub fn is_program(self) -> bool {
        self.family() == Family::Program
    }
}

/// A name's extension, lowercase (`archive.tar.gz` → `gz`).
pub fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().trim().to_ascii_lowercase())
        .unwrap_or_default()
}

/// What `name`'s extension says the file is; None for one that says nothing (`.bin`, `.dat`,
/// none).
pub fn family_of(name: &str) -> Option<Family> {
    let ext = extension(name);
    Some(match ext.as_str() {
        "exe" | "msi" | "msix" | "msixbundle" | "msp" | "appx" | "appxbundle" | "dll" | "scr"
        | "com" | "pif" | "bat" | "cmd" | "ps1" | "psm1" | "vbs" | "vbe" | "js" | "jse" | "wsf"
        | "wsh" | "hta" | "lnk" | "cpl" | "reg" | "jar" | "apk" | "xapk" | "aab" | "dmg"
        | "pkg" | "mpkg" | "deb" | "rpm" | "appimage" | "run" | "sh" | "command" | "sys"
        | "ocx" | "efi" => Family::Program,
        "zip" | "7z" | "rar" | "tar" | "gz" | "tgz" | "bz2" | "tbz2" | "xz" | "txz" | "zst"
        | "lz" | "lzma" | "cab" | "iso" | "img" | "vhd" | "vhdx" | "wim" | "arj" | "lzh" => {
            Family::Archive
        }
        "mp4" | "m4v" | "mkv" | "webm" | "avi" | "mov" | "wmv" | "flv" | "mpg" | "mpeg" | "ts"
        | "m2ts" | "3gp" | "ogv" | "vob" | "f4v" => Family::Video,
        "mp3" | "m4a" | "aac" | "flac" | "wav" | "ogg" | "oga" | "opus" | "wma" | "aiff"
        | "ape" | "mka" => Family::Audio,
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "heic" | "heif"
        | "avif" | "ico" | "psd" => Family::Image,
        "pdf" | "doc" | "docx" | "docm" | "xls" | "xlsx" | "xlsm" | "ppt" | "pptx" | "pptm"
        | "odt" | "ods" | "odp" | "rtf" | "epub" => Family::Document,
        "txt" | "csv" | "md" | "json" | "xml" | "log" | "srt" | "vtt" => Family::Text,
        "html" | "htm" | "xhtml" | "mhtml" | "mht" => Family::Page,
        _ => return None,
    })
}

/// What `head` (a file's first bytes, up to [`HEAD`]) says the file is; None when it says
/// nothing this knows.
pub fn sniff(head: &[u8]) -> Option<Content> {
    let at = |i: usize, sig: &[u8]| head.get(i..i + sig.len()) == Some(sig);
    if at(0, b"MZ") {
        // A DOS header pointing at a PE header: a Windows program (or library). The header's
        // place beyond what was read is taken on trust.
        let lfanew = head
            .get(0x3C..0x40)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
        match lfanew {
            Some(o) if (0x40..HEAD).contains(&o) && o + 4 <= head.len() => {
                if at(o, b"PE\0\0") {
                    return Some(Content::WindowsProgram);
                }
            }
            Some(o) if (0x40..0x10000).contains(&o) && head.len() >= HEAD => {
                return Some(Content::WindowsProgram);
            }
            _ => {}
        }
    }
    if at(0, b"\x7FELF") {
        return Some(Content::LinuxProgram);
    }
    if at(0, &[0xFE, 0xED, 0xFA, 0xCE])
        || at(0, &[0xFE, 0xED, 0xFA, 0xCF])
        || at(0, &[0xCE, 0xFA, 0xED, 0xFE])
        || at(0, &[0xCF, 0xFA, 0xED, 0xFE])
    {
        return Some(Content::MacProgram);
    }
    // A universal Mach-O starts as a Java class does: its number of architectures is small, a
    // class's version (≥ 45) isn't.
    if at(0, &[0xCA, 0xFE, 0xBA, 0xBE])
        && let Some(b) = head.get(4..8)
    {
        let n = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        if (1..30).contains(&n) {
            return Some(Content::MacProgram);
        }
    }
    if at(0, b"PK\x03\x04")
        || at(0, b"PK\x05\x06")
        || at(0, b"Rar!\x1A\x07")
        || at(0, &[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C])
        || at(0, &[0x1F, 0x8B])
        || at(0, &[0xFD, b'7', b'z', b'X', b'Z', 0x00])
        || at(0, b"BZh")
        || at(0, &[0x28, 0xB5, 0x2F, 0xFD])
        || at(0, b"MSCF")
    {
        return Some(Content::Archive);
    }
    if at(0, b"%PDF-") || at(0, &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return Some(Content::Document);
    }
    if at(0, b"\x89PNG\r\n\x1A\n")
        || at(0, &[0xFF, 0xD8, 0xFF])
        || at(0, b"GIF87a")
        || at(0, b"GIF89a")
        || (at(0, b"RIFF") && at(8, b"WEBP"))
        || at(0, b"II*\0")
        || at(0, b"MM\0*")
    {
        return Some(Content::Image);
    }
    if at(4, b"ftyp") {
        let brand = head.get(8..12).unwrap_or_default();
        return Some(match brand {
            b"heic" | b"heix" | b"mif1" | b"msf1" | b"avif" => Content::Image,
            b"M4A " | b"M4B " => Content::Audio,
            _ => Content::Video,
        });
    }
    if at(0, &[0x1A, 0x45, 0xDF, 0xA3])
        || (at(0, b"RIFF") && at(8, b"AVI "))
        || at(0, b"FLV\x01")
        || at(0, &[0x00, 0x00, 0x01, 0xBA])
        || at(0, &[0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11])
    {
        return Some(Content::Video);
    }
    if at(0, b"ID3")
        || at(0, b"fLaC")
        || at(0, b"OggS")
        || (at(0, b"RIFF") && at(8, b"WAVE"))
        || (head.len() >= 2 && head[0] == 0xFF && matches!(head[1], 0xFB | 0xF3 | 0xF2))
    {
        return Some(Content::Audio);
    }
    if web_page(head) {
        return Some(Content::WebPage);
    }
    None
}

/// An HTML page: after a byte order mark and blank space, a doctype or an `<html>`, `<head>` or
/// `<body>` tag (any case).
fn web_page(head: &[u8]) -> bool {
    let rest = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    let start = rest
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(rest.len());
    let rest = &rest[start..rest.len().min(start + 32)];
    let lower: Vec<u8> = rest.iter().map(u8::to_ascii_lowercase).collect();
    [
        &b"<!doctype html"[..],
        b"<html",
        b"<head>",
        b"<head ",
        b"<body",
    ]
    .iter()
    .any(|t| lower.starts_with(t))
}

/// A file whose content isn't what its name says (the cases [`check`] tells).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mismatch {
    pub real: Content,
    /// The name's extension, as it is written ("mp4").
    pub ext: String,
    /// In a folder download (a torrent's, a gallery's): the file, from the folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<PathBuf>,
}

impl Mismatch {
    /// A program in disguise (warned of before it opens); else a web page saved under another
    /// name (said in File Properties).
    pub fn is_danger(&self) -> bool {
        self.real.is_program()
    }
}

/// What `head` says `name` is, when that isn't what its name says and matters: a program under a
/// name that isn't a program's, or a web page under a program's, an archive's, a picture's, a
/// video's, a sound's or a document's name.
pub fn check(name: &str, head: &[u8]) -> Option<Mismatch> {
    let claimed = family_of(name)?;
    let real = sniff(head)?;
    let tells = match real.family() {
        Family::Program => claimed != Family::Program,
        Family::Page => !matches!(claimed, Family::Page | Family::Text),
        _ => false,
    };
    tells.then(|| Mismatch {
        real,
        ext: extension(name),
        file: None,
    })
}

/// A file's first bytes (up to [`HEAD`]).
pub fn head_of(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; HEAD];
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    buf.truncate(n);
    Ok(buf)
}
