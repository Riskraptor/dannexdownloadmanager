//! A video stream's playlist where a file was asked for (`Options::streams`): an HLS playlist or
//! a DASH manifest, known by its type, or, small, of no extension and of a type that doesn't
//! say, by its first bytes (`#EXTM3U`, `<MPD`). A site's CDN serves one at an address such as
//! `/aes/0/<hex>` as `application/octet-stream`: saved by the plain engine it was a few KB of
//! text named as the video. It is an error instead (`Error::GotStream`), which DDM's own stream
//! downloader takes.

use super::*;

/// The most of an answer looked into: a long video's playlist of pieces is tens of KB.
pub(super) const PLAYLIST_PEEK: u64 = 64 << 10;

/// What an answer's headers say of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Looks {
    /// Its type is a playlist's.
    Playlist,
    /// It may be one: its first bytes tell.
    Maybe,
    /// A file.
    File,
}

/// The types an HLS playlist or a DASH manifest is served as.
fn playlist_type(mime: &str) -> bool {
    matches!(
        mime,
        "application/vnd.apple.mpegurl"
            | "application/x-mpegurl"
            | "audio/mpegurl"
            | "audio/x-mpegurl"
            | "application/dash+xml"
    )
}

/// What the answer for `url` (where it ended), with `headers`, looks like: a playlist by its
/// type; maybe one when it is small (its length said, up to `PLAYLIST_PEEK`), unnamed, its
/// address's last part without an extension and its type a file's, text's or none; else a file.
pub(super) fn looks(url: &Url, headers: &HeaderMap) -> Looks {
    let mime = header_text(headers, header::CONTENT_TYPE)
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if playlist_type(&mime) {
        return Looks::Playlist;
    }
    let untyped = matches!(
        mime.as_str(),
        "" | "application/octet-stream" | "binary/octet-stream" | "text/plain"
    );
    let last = url
        .path_segments()
        .and_then(|mut s| s.next_back())
        .unwrap_or("");
    let small = header_text(headers, header::CONTENT_LENGTH)
        .and_then(|n| n.trim().parse::<u64>().ok())
        .is_some_and(|n| n > 0 && n <= PLAYLIST_PEEK);
    if untyped && small && !last.contains('.') && !pages::named(headers) {
        Looks::Maybe
    } else {
        Looks::File
    }
}

/// Is `body` (an answer's start) an HLS playlist or a DASH manifest?
pub(super) fn is_playlist(body: &[u8]) -> bool {
    let body = body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(body);
    let head = String::from_utf8_lossy(&body[..body.len().min(2048)]);
    let head = head.trim_start();
    head.starts_with("#EXTM3U") || (head.starts_with('<') && head.contains("<MPD"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut m = HeaderMap::new();
        for (k, v) in pairs {
            m.insert(*k, HeaderValue::from_static(v));
        }
        m
    }

    #[test]
    fn a_playlist_is_known_by_its_type_or_looked_into_when_nothing_says() {
        let at = |s: &str| Url::parse(s).unwrap();
        let hex = at("https://cdn.example/aes/0/9f86d081884c7d659a2feaa0");
        let typed = h(&[(
            "content-type",
            "application/vnd.apple.mpegurl; charset=utf-8",
        )]);
        assert_eq!(looks(&hex, &typed), Looks::Playlist);
        let dash = h(&[("content-type", "application/dash+xml")]);
        assert_eq!(
            looks(&at("https://cdn.example/v.mpd"), &dash),
            Looks::Playlist
        );
        let octet = h(&[
            ("content-type", "application/octet-stream"),
            ("content-length", "812"),
        ]);
        assert_eq!(looks(&hex, &octet), Looks::Maybe);
        let none = h(&[("content-length", "300")]);
        assert_eq!(looks(&hex, &none), Looks::Maybe);
        // A file: an extension, a name of the server's, a size past the peek or none said, a
        // media type.
        assert_eq!(
            looks(&at("https://cdn.example/a/setup.bin"), &octet),
            Looks::File
        );
        let named = h(&[
            ("content-type", "application/octet-stream"),
            ("content-length", "812"),
            ("content-disposition", "attachment; filename=x"),
        ]);
        assert_eq!(looks(&hex, &named), Looks::File);
        let big = h(&[
            ("content-type", "application/octet-stream"),
            ("content-length", "70000000"),
        ]);
        assert_eq!(looks(&hex, &big), Looks::File);
        let chunked = h(&[("content-type", "application/octet-stream")]);
        assert_eq!(looks(&hex, &chunked), Looks::File);
        let ts = h(&[("content-type", "video/mp2t"), ("content-length", "812")]);
        assert_eq!(looks(&hex, &ts), Looks::File);
    }

    #[test]
    fn its_first_bytes_tell_a_playlist_from_a_file() {
        assert!(is_playlist(b"#EXTM3U\n#EXT-X-VERSION:3\n"));
        assert!(is_playlist(b"\xEF\xBB\xBF\r\n#EXTM3U\n"));
        assert!(is_playlist(
            b"<?xml version=\"1.0\"?>\n<!-- packager -->\n<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\">"
        ));
        assert!(!is_playlist(b"PK\x03\x04"));
        assert!(!is_playlist(b"<!doctype html><html>"));
        assert!(!is_playlist(b"\x47\x40\x00\x10"));
    }
}
