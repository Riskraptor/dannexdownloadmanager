//! An answer that is a web page, not the file: a bot check, a page in place of a file the address
//! names, the names and extensions that expect one or the other.

use super::*;

/// Types of file a web page never is, by extension: documents, archives, programs, disk images,
/// audio, video and pictures. A name without one of these (a page's `.php`, no extension at all)
/// says nothing.
pub(super) const FILE_EXTENSIONS: &[&str] = &[
    "doc",
    "docx",
    "docm",
    "dot",
    "dotx",
    "xls",
    "xlsx",
    "xlsm",
    "xlsb",
    "ppt",
    "pptx",
    "pps",
    "ppsx",
    "odt",
    "ods",
    "odp",
    "rtf",
    "pdf",
    "epub",
    "mobi",
    "djvu",
    "zip",
    "rar",
    "7z",
    "gz",
    "tgz",
    "bz2",
    "xz",
    "zst",
    "tar",
    "cab",
    "arj",
    "lz",
    "lzh",
    "exe",
    "msi",
    "msix",
    "msixbundle",
    "appx",
    "apk",
    "deb",
    "rpm",
    "appimage",
    "dmg",
    "pkg",
    "jar",
    "iso",
    "img",
    "vhd",
    "vhdx",
    "mp3",
    "m4a",
    "aac",
    "flac",
    "wav",
    "wma",
    "ogg",
    "opus",
    "mp4",
    "m4v",
    "mkv",
    "avi",
    "mov",
    "wmv",
    "flv",
    "webm",
    "mpg",
    "mpeg",
    "jpg",
    "jpeg",
    "png",
    "gif",
    "bmp",
    "webp",
    "tif",
    "tiff",
    "psd",
    "torrent",
];

/// A site's bot check turning the request away: Cloudflare's, which marks it
/// (`cf-mitigated: challenge`, #376), or Akamai's, whose edge answers a connection it takes for a
/// program's with its own 403 page ("Access Denied", served by `AkamaiGHost`, #771), where a
/// browser gets the file. The site's own 403 behind Akamai comes from its servers, not the edge's
/// page, and stays a plain refusal.
pub(crate) fn is_bot_check(status: StatusCode, h: &HeaderMap) -> bool {
    status == StatusCode::FORBIDDEN
        && (h
            .get("cf-mitigated")
            .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"challenge"))
            || (header_str(h, header::SERVER)
                .is_some_and(|s| s.trim().eq_ignore_ascii_case("AkamaiGHost"))
                && is_web_page(h)))
}

pub(crate) fn is_web_page(h: &HeaderMap) -> bool {
    h.get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(is_web_page_type)
}

pub(super) fn is_web_page_type(content_type: &str) -> bool {
    let mime = content_type.split(';').next().unwrap_or("").trim();
    mime.eq_ignore_ascii_case("text/html") || mime.eq_ignore_ascii_case("application/xhtml+xml")
}

/// The server names what it sends (`Content-Disposition`): its own file, page or not.
pub(crate) fn named(h: &HeaderMap) -> bool {
    h.contains_key(header::CONTENT_DISPOSITION)
}

/// Where a download is saved under a name of its own (the browser's, the user's), that name.
pub(super) fn dest_name(dest: &Destination) -> Option<&str> {
    match dest {
        Destination::File(p) | Destination::Free(p) => p.file_name().and_then(|n| n.to_str()),
        Destination::Dir(_) => None,
    }
}

/// The download expects a kind of file a web page isn't (#533): the browser's own download had
/// another type (`expected_type`), or its name (`name`, else the address's) is a file's. A web
/// page in its place, without a name of the server's, is an error (`Error::GotWebPage`). A page
/// the browser saved as one (`text/html`), a `.html` link, or a server's own type for the file
/// (`application/octet-stream`) are downloads like any other.
pub(super) fn expects_other_file(
    expected_type: Option<&str>,
    name: Option<&str>,
    url: &Url,
) -> bool {
    if let Some(t) = expected_type.map(str::trim).filter(|t| !t.is_empty()) {
        return !is_web_page_type(t);
    }
    let name = name.map_or_else(|| naming::file_name(None, url), str::to_owned);
    Path::new(&name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| FILE_EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// What a download expects to get: from the browser's type for it and its name.
#[derive(Clone, Debug, Default)]
pub(super) struct Expects {
    /// A kind of file a web page isn't (`expects_other_file`).
    pub(super) no_page: bool,
    /// The browser's type, the name it is saved under, and where it was asked for.
    mime: Option<String>,
    name: Option<String>,
    asked: Option<Url>,
}

impl Expects {
    pub(super) fn of(mime: Option<&str>, name: Option<&str>, url: &Url) -> Expects {
        Expects {
            no_page: expects_other_file(mime, name, url),
            mime: mime.map(str::to_owned),
            name: name.map(str::to_owned),
            asked: Some(url.clone()),
        }
    }

    /// The file is of a kind whose bytes are never text (a film, an archive, a program, a
    /// picture): by the browser's type, else by its name (its own, the one `head` gives, the
    /// address's).
    fn never_text(&self, head: &Head) -> bool {
        if let Some(t) = self.mime.as_deref() {
            let t = t.split(';').next().unwrap_or_default().trim();
            if NEVER_TEXT_TYPES.iter().any(|x| t.eq_ignore_ascii_case(x)) {
                return true;
            }
            // A page or a text the browser itself saved as one.
            if t.len() > 5 && t.is_char_boundary(5) && t[..5].eq_ignore_ascii_case("text/") {
                return false;
            }
        }
        let binary = |name: &str| {
            Path::new(name)
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| {
                    let is = |list: &[&str]| list.iter().any(|x| e.eq_ignore_ascii_case(x));
                    is(FILE_EXTENSIONS) && !is(MAYBE_TEXT)
                })
        };
        if let Some(name) = &self.name {
            return binary(name);
        }
        if let Some(cd) = header_text(&head.headers, header::CONTENT_DISPOSITION) {
            return binary(&naming::file_name(Some(&cd), &head.url));
        }
        [self.asked.as_ref(), Some(&head.url)]
            .into_iter()
            .flatten()
            .any(|url| binary(&naming::file_name(None, url)))
    }
}

/// Of `FILE_EXTENSIONS`, those whose files may be text all the same: sites send tables and
/// letters as web pages or plain text under Office's names, and a torrent starts as text.
const MAYBE_TEXT: &[&str] = &["doc", "dot", "xls", "ppt", "pps", "rtf", "torrent"];

/// The browser's types for kinds of file whose bytes are never text (playlists, which are, come
/// as audio and video too).
const NEVER_TEXT_TYPES: &[&str] = &[
    "video/mp4",
    "video/webm",
    "video/x-matroska",
    "video/quicktime",
    "video/x-msvideo",
    "video/mpeg",
    "video/x-flv",
    "video/mp2t",
    "video/3gpp",
    "video/ogg",
    "audio/mpeg",
    "audio/mp4",
    "audio/x-m4a",
    "audio/aac",
    "audio/flac",
    "audio/x-flac",
    "audio/ogg",
    "audio/opus",
    "audio/wav",
    "audio/x-wav",
    "audio/webm",
    "image/jpeg",
    "image/png",
    "image/gif",
    "image/webp",
    "image/avif",
    "image/bmp",
    "image/tiff",
    "application/pdf",
    "application/zip",
    "application/x-zip-compressed",
    "application/vnd.rar",
    "application/x-rar-compressed",
    "application/x-7z-compressed",
    "application/gzip",
    "application/x-gzip",
    "application/x-msdownload",
    "application/x-msi",
    "application/vnd.android.package-archive",
    "application/java-archive",
    "application/x-iso9660-image",
];

/// How much of an answer is looked at, and the longest one that is a message (`not_the_file`).
const LOOK: usize = 1000;
const MESSAGE_MAX: u64 = 64 << 10;

/// An answer's first bytes looked at, when they can tell something: whether it is compressed as
/// its server says (`coding`; when it isn't, `head` gets its length back), and whether it is the
/// file at all. A page or a few words under the file's own name and type ("this link has
/// expired", an error as JSON) were saved as the film or the archive, and called complete: an
/// error now, for a kind of file that is never text (`Expects::never_text`). With the body, as
/// it was, and how it is compressed.
pub(super) async fn look(
    head: &mut Head,
    body: Body,
    expects: &Expects,
    cancel: &CancellationToken,
) -> Result<(Body, Option<Coding>), Error> {
    let said = coding(&head.headers, &head.url);
    let never_text = expects.never_text(head);
    if said.is_none() && !never_text {
        return Ok((body, None));
    }
    let (body, start) = body.peek(cancel).await?;
    let Some(start) = start else {
        return Ok((body, said));
    };
    let coding = said.filter(|c| start.len() < c.mark() || c.begins(&start));
    if said.is_some() && coding.is_none() {
        head.len = body.len();
    }
    if never_text {
        let start = match coding {
            Some(c) => start_of(c, &start, LOOK),
            None => start[..start.len().min(LOOK)].to_vec(),
        };
        if let Some(e) = not_the_file(&start, body.len()) {
            return Err(e);
        }
    }
    Ok((body, coding))
}

/// What came in place of a file that is never text, by its first bytes: a web page, or a short
/// message. None: the file, as far as they tell.
fn not_the_file(start: &[u8], len: Option<u64>) -> Option<Error> {
    if sniffs_as_html(start) {
        return Some(Error::GotWebPage);
    }
    // A video's playlist under the film's name: the stream, not the film.
    if playlist::is_playlist(start) {
        return Some(Error::GotStream);
    }
    (len.is_none_or(|n| n <= MESSAGE_MAX) && is_text(start))
        .then(|| Error::GotMessage(message(start)))
}

/// Bytes that are text: UTF-8 (perhaps cut in its last character) without the control characters
/// every other kind of file has among its first bytes. Not a PDF or a Debian package, whose first
/// lines are text.
fn is_text(start: &[u8]) -> bool {
    !start.is_empty()
        && !start.starts_with(b"%PDF-")
        && !start.starts_with(b"!<arch>")
        && !start
            .iter()
            .any(|b| (*b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0c)) || *b == 0x7f)
        && std::str::from_utf8(start).map_or_else(|e| e.error_len().is_none(), |_| true)
}

/// A message as it is shown: one line, at most 200 characters of it.
fn message(text: &[u8]) -> String {
    let text = String::from_utf8_lossy(text);
    let mut line = text
        .trim_start_matches('\u{feff}')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if let Some((cut, _)) = line.char_indices().nth(200) {
        line.truncate(cut);
        line.push('…');
    }
    line
}

/// Bytes that start as an HTML document (after a byte order mark and white space).
pub(super) fn sniffs_as_html(body: &[u8]) -> bool {
    let body = body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(body);
    let start = body
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(body.len());
    let head: Vec<u8> = body[start..]
        .iter()
        .take(16)
        .map(u8::to_ascii_lowercase)
        .collect();
    ["<!doctype html", "<html", "<head", "<body", "<title"]
        .iter()
        .any(|t| head.starts_with(t.as_bytes()))
}

/// Whether the download is itself a web page (it was served as one, or is named like one).
pub(super) fn expects_web_page(dest: &Path, content_type: Option<&str>) -> bool {
    content_type.is_some_and(is_web_page_type)
        || dest.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            ["htm", "html", "xhtml", "shtml"]
                .iter()
                .any(|x| e.eq_ignore_ascii_case(x))
        })
}

#[cfg(test)]
mod look_tests {
    use super::*;

    fn head(url: &str, cd: Option<&'static str>) -> Head {
        let mut headers = HeaderMap::new();
        if let Some(cd) = cd {
            headers.insert(header::CONTENT_DISPOSITION, HeaderValue::from_static(cd));
        }
        Head {
            status: StatusCode::OK,
            headers,
            url: url.parse().unwrap(),
            len: None,
        }
    }

    #[test]
    fn a_film_or_an_archive_is_never_text() {
        let never = |mime, name, asked: &str, at: &str, cd| {
            Expects::of(mime, name, &asked.parse().unwrap()).never_text(&head(at, cd))
        };
        let (zip, plain) = ("http://h.test/a.zip", "http://h.test/get?id=1");
        assert!(never(None, None, zip, zip, None));
        assert!(!never(None, None, plain, plain, None));
        // Where it was asked for, or where it led.
        assert!(never(None, None, zip, plain, None));
        assert!(never(None, None, plain, zip, None));
        // The name it is saved under goes before the address's, and the server's does too.
        assert!(!never(None, Some("notes.txt"), zip, zip, None));
        assert!(never(None, Some("film.MKV"), plain, plain, None));
        let readme = Some("attachment; filename=readme.txt");
        assert!(!never(None, None, zip, zip, readme));
        // The browser's type.
        assert!(never(Some("video/mp4"), None, plain, plain, None));
        assert!(never(
            Some("application/zip; x=1"),
            None,
            plain,
            plain,
            None
        ));
        assert!(!never(Some("audio/x-mpegurl"), None, plain, plain, None));
        assert!(!never(Some("text/plain"), None, zip, zip, None));
        // Office's names are put on text too.
        assert!(!never(None, Some("table.xls"), plain, plain, None));
    }

    #[test]
    fn a_page_or_a_message_is_not_the_file() {
        let of = |start: &[u8], len| not_the_file(start, len);
        let page = b"\r\n<!doctype html><html>";
        assert!(matches!(of(page, Some(5_000_000)), Some(Error::GotWebPage)));
        let json = b"{\"error\":\n  \"link expired\"}";
        match of(json, Some(30)) {
            Some(Error::GotMessage(m)) => assert_eq!(m, "{\"error\": \"link expired\"}"),
            other => panic!("{other:?}"),
        }
        assert!(matches!(of(json, None), Some(Error::GotMessage(_))));
        // Cut in the middle of a letter, as the first bytes of a longer one are.
        let cut = &"Le fichier a été supprimé".as_bytes()[..15];
        assert!(matches!(of(cut, Some(400)), Some(Error::GotMessage(_))));
        // Too long for a message; and files.
        assert!(of(json, Some(10 << 20)).is_none());
        for file in [
            &b"PK\x03\x04"[..],
            b"%PDF-1.4\n1 0 obj",
            b"!<arch>\ndebian-binary",
            b"\x1aE\xdf\xa3",
            b"GIF89a\x01\x00",
            b"\xff\xd8\xff\xe0",
            b"",
        ] {
            assert!(of(file, Some(1000)).is_none(), "{file:?}");
        }
        assert_eq!(message(&[b'x'; 900]).chars().count(), 201);
    }
}

#[cfg(test)]
mod bot_check_tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, header::HeaderValue::from_static(v));
        }
        h
    }

    /// Cloudflare's challenge and Akamai's edge refusal (#771) are bot checks; a 403 from the site
    /// itself, or Akamai's edge sending something other than its page, is not.
    #[test]
    fn bot_checks_are_cloudflares_challenge_and_akamais_edge_page() {
        let forbidden = StatusCode::FORBIDDEN;
        assert!(is_bot_check(
            forbidden,
            &headers(&[("cf-mitigated", "challenge")])
        ));
        let akamai = headers(&[("server", "AkamaiGHost"), ("content-type", "text/html")]);
        assert!(is_bot_check(forbidden, &akamai));
        assert!(!is_bot_check(StatusCode::NOT_FOUND, &akamai));
        assert!(!is_bot_check(
            forbidden,
            &headers(&[
                ("server", "AkamaiGHost"),
                ("content-type", "application/pdf")
            ])
        ));
        assert!(!is_bot_check(
            forbidden,
            &headers(&[("server", "nginx"), ("content-type", "text/html")])
        ));
        assert!(!is_bot_check(forbidden, &HeaderMap::new()));
    }
}
