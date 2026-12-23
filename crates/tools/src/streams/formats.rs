//! yt-dlp's formats as the engine takes them: the file each goes to, its headers and cookies, its
//! protocol, and the plan of a choice's streams.

use super::*;

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn number(v: &Value, key: &str) -> Option<u64> {
    let n = v.get(key)?;
    n.as_u64()
        .or_else(|| n.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64))
        // No file is that large: a site's odd number, which would break the sums made with it.
        .filter(|n| (1..=1 << 53).contains(n))
}

/// Python's `os.path.splitext` on a file name: (`a.b`, `.mp4`) of `a.b.mp4`; a name made of a
/// leading dot alone (`.mp4`) has no extension.
fn splitext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if name[..i].chars().any(|c| c != '.') => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// Where yt-dlp saves format `id` (extension `ext`) of a merged choice whose file is `output`
/// (its extension `merged`): `prepend_extension(correct_ext(output, ext), f<id>, ext)`, as its
/// `process_info` names each of `requested_formats` (`<stem>.f137.mp4`, `<stem>.f251.webm`).
pub fn stream_path(output: &Path, merged: &str, id: &str, ext: &str) -> PathBuf {
    let name = output
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // correct_ext: the output's extension, when it is the merge's or the stream's, gives way.
    let (stem, real) = splitext(&name);
    let real = real.trim_start_matches('.');
    let base = if real == merged || real == ext {
        stem
    } else {
        &name
    };
    let corrected = format!("{base}.{ext}");
    // prepend_extension: `f<id>` before the extension it now has.
    let (stem, real) = splitext(&corrected);
    let named = if real.trim_start_matches('.') == ext {
        format!("{stem}.f{id}{real}")
    } else {
        format!("{corrected}.f{id}")
    };
    output.with_file_name(named)
}

/// The `Cookie` header of yt-dlp's `cookies` for a format (`a=1; Domain=.x.com; Path=/; b=2;
/// Secure`): the pairs, without their attributes, each value as the site set it ([`unquoted`]).
pub fn cookie_header(cookies: &str) -> Option<String> {
    const ATTRIBUTES: [&str; 9] = [
        "domain", "path", "expires", "max-age", "secure", "httponly", "version", "samesite",
        "comment",
    ];
    let pairs: Vec<String> = cookies
        .split(';')
        .map(str::trim)
        .filter_map(|p| {
            let (name, value) = p.split_once('=')?;
            let name = name.trim();
            (!name.is_empty() && !ATTRIBUTES.contains(&name.to_ascii_lowercase().as_str()))
                .then(|| format!("{name}={}", unquoted(value.trim())))
        })
        .collect();
    (!pairs.is_empty()).then(|| pairs.join("; "))
}

/// A cookie's value as yt-dlp's `cookies` writes it, back to the value the site set: yt-dlp
/// writes each value with Python's cookie quoting (`http.cookies.SimpleCookie.value_encode`), and
/// reads it back by undoing it (`_unquote`), as here. A value holding a character a cookie token
/// can't (`=`, `/`, `,`...: any base64 value, TikTok's `tt_chain_token`) is put in double quotes,
/// a `"` or `\` in it escaped with a backslash, a control character, a comma, a semicolon or a
/// byte past ASCII as three octal digits (`\054`). Sent with its quotes, the cookie is another
/// value to the site: TikTok's video servers answered 403 Forbidden to every download.
fn unquoted(value: &str) -> String {
    let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) else {
        return value.to_owned();
    };
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        // `\ooo` (the first digit 0 to 3: a byte), else the next character as it is.
        let octal: String = chars.clone().take(3).collect();
        let byte = (octal.len() == 3
            && octal.starts_with(['0', '1', '2', '3'])
            && octal.chars().all(|d| ('0'..='7').contains(&d)))
        .then(|| u8::from_str_radix(&octal, 8).ok())
        .flatten();
        match byte {
            Some(b) => {
                out.push(char::from(b));
                chars.nth(2);
            }
            None => {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            }
        }
    }
    out
}

/// yt-dlp's headers for format `f` (`http_headers`), with its cookies as a `Cookie` header.
pub(super) fn headers_of(f: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = f
        .get("http_headers")
        .and_then(Value::as_object)
        .map(|h| {
            h.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .filter(|(k, _)| !k.eq_ignore_ascii_case("cookie"))
                .collect()
        })
        .unwrap_or_default();
    if let Some(c) = text(f, "cookies").and_then(cookie_header) {
        out.push(("Cookie".into(), c));
    }
    out
}

/// yt-dlp's protocol for format `f`: its `protocol`, else the address's (`determine_protocol`).
fn protocol_of(f: &Value) -> String {
    if let Some(p) = text(f, "protocol") {
        return p.to_owned();
    }
    let url = text(f, "url").unwrap_or("");
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("rtmp") {
        "rtmp".into()
    } else if lower.contains(".m3u8") {
        "m3u8".into()
    } else if lower.contains(".f4m") {
        "f4m".into()
    } else {
        url.split_once(':')
            .map_or_else(String::new, |(s, _)| s.to_ascii_lowercase())
    }
}

/// Format `f` as the engine downloads it into `path`, or why yt-dlp downloads it.
fn stream(f: &Value, path: PathBuf) -> Result<Stream, Helper> {
    if f.get("has_drm").and_then(Value::as_bool) == Some(true) {
        return Err(Helper::Protected);
    }
    let protocol = protocol_of(f);
    let fragments = f
        .get("fragments")
        .is_some_and(|v| !v.is_null() && v.as_array().is_none_or(|a| !a.is_empty()));
    let kind = match protocol.as_str() {
        "http" | "https" if !fragments => Kind::File {
            chunk: f
                .get("downloader_options")
                .and_then(|o| number(o, "http_chunk_size")),
        },
        // A key of the site's own (`hls_aes`) stays yt-dlp's.
        "m3u8" | "m3u8_native" if f.get("hls_aes").is_none_or(Value::is_null) => Kind::Hls {
            extra: text(f, "extra_param_to_segment_url").map(str::to_owned),
            extra_key: text(f, "extra_param_to_key_url").map(str::to_owned),
        },
        "http_dash_segments" => {
            Kind::Dash(crate::pieces::dash(f).ok_or_else(|| Helper::Pieces(protocol.clone()))?)
        }
        "m3u8"
        | "m3u8_native"
        | "http_dash_segments_generator"
        | "f4m"
        | "ism"
        | "https"
        | "http" => return Err(Helper::Pieces(protocol)),
        _ => return Err(Helper::Protocol(protocol)),
    };
    // DASH's address is its manifest's (or none): its first piece's stands for it.
    let url = text(f, "url")
        .and_then(|u| Url::parse(u).ok())
        .or_else(|| match &kind {
            Kind::Dash(p) => p.first().map(|p| p.url.clone()),
            _ => None,
        })
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .ok_or(Helper::NoAddress)?;
    let exact = number(f, "filesize");
    Ok(Stream {
        format_id: text(f, "format_id").unwrap_or("0").to_owned(),
        path,
        size: exact.or_else(|| number(f, "filesize_approx")),
        exact: exact.is_some(),
        url,
        headers: headers_of(f),
        browser: None,
        available_at: number(f, "available_at"),
        kind,
    })
}

/// Whether yt-dlp's page is a live stream still being recorded.
pub fn is_live(info: &Value) -> bool {
    info.get("is_live").and_then(Value::as_bool) == Some(true)
        || text(info, "live_status").is_some_and(|s| s == "is_live" || s == "is_upcoming")
}

/// The engine's plan for yt-dlp's choice (`-O "%()j"` after its format selection: the formats in
/// `requested_formats`, or the one format's own fields, and `filename`), or why yt-dlp downloads
/// it. One stream that can't be the engine's leaves the whole choice to yt-dlp.
pub fn plan(selected: &Value) -> Result<Plan, Helper> {
    if is_live(selected) {
        return Err(Helper::Live);
    }
    let output = text(selected, "filename")
        .map(PathBuf::from)
        .ok_or(Helper::NoAddress)?;
    let merged = text(selected, "ext").unwrap_or("");
    let streams = match selected.get("requested_formats").and_then(Value::as_array) {
        Some(formats) if !formats.is_empty() => formats
            .iter()
            .map(|f| {
                let id = text(f, "format_id").unwrap_or("0");
                let ext = text(f, "ext").unwrap_or(merged);
                stream(f, stream_path(&output, merged, id, ext))
            })
            .collect::<Result<Vec<_>, _>>()?,
        _ => vec![stream(selected, output.clone())?],
    };
    Ok(Plan { output, streams })
}

/// The chosen format `id` in yt-dlp's choice `selected` (a look-up chosen again with `-f <id>`).
pub fn format_of<'a>(selected: &'a Value, id: &str) -> Option<&'a Value> {
    let formats = selected
        .get("requested_formats")
        .and_then(Value::as_array)
        .map(|a| a.iter().collect::<Vec<_>>())
        .unwrap_or_else(|| vec![selected]);
    formats
        .into_iter()
        .find(|f| text(f, "format_id") == Some(id))
}

/// A format as yt-dlp gives it (a look-up's, again): its stream (no file of its own).
pub fn stream_of(format: &Value) -> Option<Stream> {
    stream(format, PathBuf::new()).ok()
}
