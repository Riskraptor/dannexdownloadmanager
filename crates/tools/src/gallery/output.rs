//! gallery-dl's output read line by line: a file listed for DDM's engine, one saved, one already
//! there.

use super::*;

/// The longest line of gallery-dl's read: a path is at most a few thousand bytes, a listed
/// file's line a few more (its address, its headers); a longer line is neither.
const LINE_MAX: u64 = 64 * 1024;

/// A file as gallery-dl lists it (#769, [`LISTED`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// Its address as gallery-dl gives it: a web address, or one of its own (`ytdl:…`,
    /// `text:…`).
    pub url: String,
    /// Where gallery-dl would save it.
    pub path: PathBuf,
    /// Its extension; empty when gallery-dl learns it from the server.
    pub extension: String,
    /// The headers gallery-dl's extractor sends for it (`_http_headers`).
    pub headers: Vec<(String, String)>,
}

/// What one line of gallery-dl's says: a file listed (#769), one saved (or, while it lists,
/// one it would save), or one already there.
#[derive(Debug, PartialEq)]
pub(super) enum Line {
    Listed(Listed),
    Saved(PathBuf),
    There(PathBuf),
}

pub(super) fn parse_line(line: &str) -> Option<Line> {
    let line = line.trim_end_matches(['\r', '\n']);
    if let Some(rest) = line.strip_prefix("MDMG\t") {
        return listed(rest).map(Line::Listed);
    }
    if let Some(p) = line.strip_prefix("# ") {
        return Some(Line::There(PathBuf::from(p)));
    }
    let p = Path::new(line);
    p.is_absolute().then(|| Line::Saved(p.to_owned()))
}

/// A text written as JSON; None for `null`, for gallery-dl's `None` (a field it doesn't have)
/// and for an empty one.
fn json_text(s: &str) -> Option<String> {
    match serde_json::from_str::<Value>(s.trim()) {
        Ok(Value::String(s)) if !s.is_empty() => Some(s),
        _ => None,
    }
}

/// A listed file's fields ([`LISTED`], after `MDMG` and its tab). None without an address or a
/// path (a release that doesn't know `url-metadata` or `path-metadata`): its path line follows
/// alone, and the file is gallery-dl's to download.
fn listed(rest: &str) -> Option<Listed> {
    let mut fields = rest.splitn(4, '\t');
    let url = json_text(fields.next()?)?;
    let path = PathBuf::from(json_text(fields.next()?)?);
    let extension = fields.next().and_then(json_text).unwrap_or_default();
    let headers = match fields
        .next()
        .map(|h| serde_json::from_str::<Value>(h.trim()))
    {
        Some(Ok(Value::Object(h))) => h
            .into_iter()
            .filter_map(|(k, v)| Some((k, v.as_str()?.to_owned())))
            .collect(),
        _ => Vec::new(),
    };
    Some(Listed {
        url,
        path,
        extension,
        headers,
    })
}

/// Read gallery-dl's lines as it prints them, each one that says something given to `each`.
/// Lines are read whole but kept short ([`LINE_MAX`]): a longer one is skipped to its end.
pub(super) fn lines(stdout: impl std::io::Read, mut each: impl FnMut(Line)) {
    let mut reader = BufReader::new(stdout);
    let mut buf = Vec::new();
    let mut skipping = false;
    loop {
        buf.clear();
        match std::io::Read::take(&mut reader, LINE_MAX).read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let whole = buf.ends_with(b"\n");
        if skipping || (!whole && buf.len() as u64 >= LINE_MAX) {
            skipping = !whole;
            continue;
        }
        if let Some(line) = parse_line(&String::from_utf8_lossy(&buf)) {
            each(line);
        }
    }
}
