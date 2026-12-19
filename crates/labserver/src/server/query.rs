//! A generated file's query read (its own parameters and the fault overrides), and the headers it
//! shapes: Content-Disposition, the media type.

use super::*;

/// How a generated file is presented: `inline=` absent (attachment), `1` or `bare`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Disposition {
    Attachment,
    Inline,
    Bare,
}

/// A generated file's query: content, validity and headers, and the fault overrides.
pub(super) struct FileQuery {
    pub(super) seed: u64,
    /// A signed link's end, unix ms.
    pub(super) expires: Option<u64>,
    /// When it begins to be good, unix ms.
    pub(super) opens: Option<u64>,
    /// The most bytes one request may ask for: a whole file, or a longer range, is refused.
    pub(super) most: Option<u64>,
    /// The requests a signed link serves (`link` tells the links apart).
    pub(super) uses: Option<u64>,
    /// The bytes a signed link serves in all, over every request for it (`link` tells the links
    /// apart): then it expires, a response under way is cut and later ones get 403.
    pub(super) budget: Option<u64>,
    pub(super) cd: Option<String>,
    pub(super) cdstar: Option<String>,
    pub(super) disposition: Disposition,
    /// Other copies named in `Link: rel=duplicate` headers (`dup=`), the file's SHA-256 in
    /// `Digest` (`digest=sha256`), a Metalink in `Link: rel=describedby` (`describedby=`).
    pub(super) dups: Vec<String>,
    pub(super) digest: bool,
    pub(super) described: Option<String>,
    pub(super) faults: Faults,
}

/// RFC 8187 `attr-char`: what `filename*=` leaves unencoded.
const ATTR_CHAR: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'!')
    .remove(b'#')
    .remove(b'$')
    .remove(b'&')
    .remove(b'+')
    .remove(b'-')
    .remove(b'.')
    .remove(b'^')
    .remove(b'_')
    .remove(b'`')
    .remove(b'|')
    .remove(b'~');

/// The `Content-Disposition` of a generated file; `path_name` is the name in its path.
pub(super) fn content_disposition(q: &FileQuery, path_name: Option<&str>) -> Option<String> {
    let kind = match q.disposition {
        Disposition::Attachment => "attachment",
        Disposition::Inline => "inline",
        Disposition::Bare => return None,
    };
    let quote = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let params = if let Some(star) = &q.cdstar {
        format!(
            "; filename=\"fallback-name.zip\"; filename*=UTF-8''{}",
            utf8_percent_encode(star, ATTR_CHAR)
        )
    } else if let Some(name) =
        q.cd.as_deref()
            // A name with a control character in the path can't go in a header: none then.
            .or(path_name.filter(|n| !n.chars().any(char::is_control)))
    {
        format!("; filename=\"{}\"", quote(name))
    } else if q.disposition == Disposition::Inline {
        String::new()
    } else {
        return None;
    };
    Some(format!("{kind}{params}"))
}

/// The media type of a file name, by its extension.
pub(crate) fn mime_type(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    match ext.to_ascii_lowercase().as_str() {
        "pdf" => "application/pdf",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/wav",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ts" => "video/mp2t",
        "m3u8" => "application/vnd.apple.mpegurl",
        "mpd" => "application/dash+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "txt" => "text/plain; charset=utf-8",
        "html" | "htm" => "text/html; charset=utf-8",
        "json" => "application/json",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Splits a generated file's query into its own params and the fault overrides.
pub(super) fn split_query(q: &str) -> Result<FileQuery, String> {
    let pairs: Vec<(String, String)> = serde_urlencoded::from_str(q).map_err(|e| e.to_string())?;
    let mut out = FileQuery {
        seed: 0,
        expires: None,
        opens: None,
        most: None,
        uses: None,
        budget: None,
        cd: None,
        cdstar: None,
        disposition: Disposition::Attachment,
        dups: Vec::new(),
        digest: false,
        described: None,
        faults: Faults::default(),
    };
    let name = |k: &str, v: String| {
        if v.is_empty() || v.chars().any(char::is_control) {
            Err(format!("invalid {k} `{}`\n", v.escape_debug()))
        } else {
            Ok(Some(v))
        }
    };
    let mut rest = Vec::new();
    for (k, v) in pairs {
        match k.as_str() {
            "seed" => out.seed = v.parse().map_err(|_| format!("invalid seed `{v}`\n"))?,
            "most" => {
                out.most =
                    Some(content::parse_size(&v).ok_or_else(|| format!("invalid most `{v}`\n"))?)
            }
            "opens" => out.opens = Some(v.parse().map_err(|_| format!("invalid opens `{v}`\n"))?),
            "expires" => {
                out.expires = Some(v.parse().map_err(|_| format!("invalid expires `{v}`\n"))?)
            }
            "uses" => out.uses = Some(v.parse().map_err(|_| format!("invalid uses `{v}`\n"))?),
            "budget" => {
                out.budget =
                    Some(content::parse_size(&v).ok_or_else(|| format!("invalid budget `{v}`\n"))?)
            }
            "link" => {}
            "dup" => out.dups.push(v),
            "digest" => out.digest = matches!(v.as_str(), "sha256" | "1"),
            "describedby" => out.described = Some(v),
            "cd" => out.cd = name(&k, v)?,
            "cdstar" => out.cdstar = name(&k, v)?,
            "inline" => {
                out.disposition = match (v.as_str(), parse_flag(&v)) {
                    ("bare" | "none", _) => Disposition::Bare,
                    (_, Some(true)) => Disposition::Inline,
                    (_, Some(false)) => Disposition::Attachment,
                    _ => return Err(format!("invalid inline `{v}` (1, 0 or bare)\n")),
                }
            }
            _ => rest.push((k, v)),
        }
    }
    let rest = serde_urlencoded::to_string(rest).map_err(|e| e.to_string())?;
    out.faults = Faults::parse(&rest).map_err(|e| format!("{e}\n"))?;
    Ok(out)
}
