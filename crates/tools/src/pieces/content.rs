//! What a piece holds: decrypted, then taken by its content, never by its name or its type. A
//! streaming site may serve its pieces as pictures (`s_12.jpg`, `image/jpeg`), as pages
//! (`.html`, `text/html`), or put a real picture's header before them (a player's own loader takes
//! it off); a server may answer a refused piece with a web page and 200 OK. The media is found
//! where it starts, and a page is never saved as a piece.

/// AES-128-CBC with `key` and `iv` over `data`, then its PKCS#7 padding taken off as yt-dlp's
/// `unpad_pkcs7` does (by the last byte). None: not whole blocks, or no such key.
pub fn decrypt(data: &[u8], key: &[u8; 16], iv: &[u8; 16]) -> Option<Vec<u8>> {
    use aws_lc_rs::cipher::{AES_128, DecryptingKey, DecryptionContext, UnboundCipherKey};
    if data.is_empty() || !data.len().is_multiple_of(16) {
        return None;
    }
    let k = DecryptingKey::cbc(UnboundCipherKey::new(&AES_128, key).ok()?).ok()?;
    let mut buf = data.to_vec();
    let n = k
        .decrypt(&mut buf, DecryptionContext::Iv128((*iv).into()))
        .ok()?
        .len();
    buf.truncate(n);
    let pad = *buf.last()? as usize;
    if (1..=16).contains(&pad) && pad <= buf.len() {
        buf.truncate(buf.len() - pad);
    }
    Some(buf)
}

/// What a piece's bytes are.
#[derive(Debug, PartialEq, Eq)]
pub enum Held {
    /// Media from its first byte (or a kind DDM doesn't tell: taken as it is).
    Media,
    /// Media after `n` bytes of a picture's header: those are taken off.
    After(usize),
    /// A web page or an error's text, not media: the piece wasn't served.
    Page,
}

/// The most of a piece looked through for where its media starts after a picture's header.
const LOOK: usize = 256 * 1024;

/// What `data` (a piece, decrypted) holds ([`Held`]).
pub fn held(data: &[u8]) -> Held {
    if page(data) {
        return Held::Page;
    }
    if media_at(data, 0) || !picture(data) {
        return Held::Media;
    }
    // A picture's header first: the media after it, where a transport stream's packets or an
    // MP4's boxes begin.
    (1..data.len().min(LOOK))
        .find(|&i| media_at(data, i))
        .map_or(Held::Media, Held::After)
}

/// `data` as the piece it is: a picture's header taken off; Err for a page.
pub(super) fn taken(mut data: Vec<u8>) -> Result<Vec<u8>, String> {
    match held(&data) {
        Held::Media => Ok(data),
        Held::After(n) => {
            data.drain(..n);
            Ok(data)
        }
        Held::Page => Err("the server sent a web page instead of the piece".into()),
    }
}

/// A web page, or a short text (JSON, plain words) a refusing server sends.
fn page(data: &[u8]) -> bool {
    let start = data
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(data)
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map_or(&data[..0], |i| &data[i..]);
    let head: Vec<u8> = start.iter().take(16).map(u8::to_ascii_lowercase).collect();
    let tag = |t: &[u8]| head.starts_with(t);
    if tag(b"<!doctype")
        || tag(b"<html")
        || tag(b"<head")
        || tag(b"<body")
        || tag(b"<title")
        || tag(b"<h1")
        || tag(b"<?xml")
    {
        return true;
    }
    // A JSON error ({"error": …}) of a few KB at most: a piece is never that.
    data.len() < 8192 && (tag(b"{\"") || tag(b"[{"))
}

/// A picture's own start: PNG, JPEG, GIF, BMP, WebP.
fn picture(data: &[u8]) -> bool {
    data.starts_with(b"\x89PNG\r\n\x1a\n")
        || data.starts_with(b"\xff\xd8\xff")
        || data.starts_with(b"GIF8")
        || (data.starts_with(b"BM") && data.len() > 54)
        || (data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP"))
}

/// Whether `data` ends where its media does: a transport stream after a whole packet, an MP4 after
/// a whole box. True for anything else: nothing tells.
pub(super) fn ends_whole(data: &[u8]) -> bool {
    if data.first() == Some(&0x47) && data.len() >= 188 * 2 && media_at(data, 0) {
        return data.len().is_multiple_of(188);
    }
    if data.len() < 8 || !media_at(data, 0) || data.starts_with(b"ID3") || data[0] == 0xff {
        return true;
    }
    let mut at = 0usize;
    while at < data.len() {
        let Some(head) = data.get(at..at + 8) else {
            return false;
        };
        let size = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
            // To the end of the file.
            0 => return true,
            // The size after the name, in 8 bytes.
            1 => match data.get(at + 8..at + 16) {
                Some(b) => u64::from_be_bytes(b.try_into().expect("8 bytes")),
                None => return false,
            },
            n => u64::from(n),
        };
        // Not a box's: something else stands here, which says nothing of where it ends.
        if size < 8 {
            return true;
        }
        at = at.saturating_add(usize::try_from(size).unwrap_or(usize::MAX));
    }
    at == data.len()
}

/// Whether media starts at `i`: a transport stream's packets (a sync byte every 188 bytes, as
/// many as there are, at least two), an MP4's box (`ftyp`, `styp`, `moof`, `sidx`, `emsg`,
/// `moov`, `mdat`, of a size that fits), ADTS sound, or an ID3 tag (HLS sound's pieces start
/// with one).
fn media_at(data: &[u8], i: usize) -> bool {
    let rest = &data[i.min(data.len())..];
    if rest.first() == Some(&0x47) {
        let packets = rest.len() / 188;
        let checked = packets.clamp(1, 4);
        return (rest.len() >= 188 * 2 || i == 0)
            && (0..checked).all(|k| rest.get(k * 188) == Some(&0x47));
    }
    if rest.len() >= 8 {
        let size = u32::from_be_bytes([rest[0], rest[1], rest[2], rest[3]]) as usize;
        let kind = &rest[4..8];
        if [
            b"ftyp", b"styp", b"moof", b"sidx", b"emsg", b"moov", b"mdat",
        ]
        .iter()
        .any(|k| kind == *k)
            && (size == 1 || (8..=rest.len().max(8) * 4096).contains(&size))
        {
            return true;
        }
    }
    if i > 0 && rest.len() >= 7 && rest[0] == 0xff && rest[1] & 0xf6 == 0xf0 {
        // ADTS after a picture: its frame length must fit and the next frame follow it.
        let len = (usize::from(rest[3] & 3) << 11)
            | (usize::from(rest[4]) << 3)
            | (usize::from(rest[5]) >> 5);
        return len >= 7 && rest.get(len) == Some(&0xff);
    }
    i == 0
        && (rest.starts_with(b"ID3")
            || (rest.len() >= 2 && rest[0] == 0xff && rest[1] & 0xf6 == 0xf0))
}
