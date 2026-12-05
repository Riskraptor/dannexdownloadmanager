//! A format selector (`-f`, as [`files_first`] and [`stereo_first`] make it) chosen by DDM itself
//! on the page as yt-dlp's look-up gave it (`-J`), the way yt-dlp chooses (its `YoutubeDL`
//! `build_format_selector`): no helper process between a pick and its first bytes. The page's
//! formats come sorted worst to best by yt-dlp's own preferences, which a later run of yt-dlp on
//! the same page keeps (`--load-info-json` sorts them again with the same fields), so "best" is
//! the last that matches, as there.
//!
//! What it doesn't decide the same way yt-dlp would (a grouping, a regular expression, a format
//! yt-dlp tests over the network first...) is [`Undecided`]: the helper chooses then, as before.

use serde_json::Value;

/// Why DDM leaves a choice to yt-dlp (for DDM's log, English).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Undecided(pub String);

fn undecided<T>(why: impl Into<String>) -> Result<T, Undecided> {
    Err(Undecided(why.into()))
}

/// What a selector takes on a page: nothing it offers (yt-dlp's "Requested format is not
/// available"), one format, or two or more merged (a picture and its sound, in that order).
#[derive(Clone, Debug, PartialEq)]
pub enum Selected<'a> {
    Unavailable,
    One(&'a Value),
    Merged(Vec<&'a Value>),
}

impl Selected<'_> {
    /// The chosen formats' ids as yt-dlp joins them (`399+251`), none when unavailable.
    pub fn ids(&self) -> Option<String> {
        let id = |f: &Value| text(f, "format_id").unwrap_or("").to_owned();
        match self {
            Selected::Unavailable => None,
            Selected::One(f) => Some(id(f)),
            Selected::Merged(fs) => Some(fs.iter().map(|f| id(f)).collect::<Vec<_>>().join("+")),
        }
    }
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

/// yt-dlp's `f.get(key) != 'none'`: a codec it doesn't name counts as there.
fn has(f: &Value, codec: &str) -> bool {
    text(f, codec) != Some("none")
}

fn video(f: &Value) -> bool {
    has(f, "vcodec")
}

fn audio(f: &Value) -> bool {
    has(f, "acodec")
}

/// The extensions yt-dlp reads as a pick by type rather than a format's id (`mp4`, `m4a`...):
/// left to it.
const EXT_PICKS: [&str; 17] = [
    "aiff", "alac", "flac", "m4a", "mka", "mp3", "ogg", "opus", "wav", "avi", "flv", "mkv", "mov",
    "mp4", "webm", "3gp", "mhtml",
];

/// One `[key op value]` of a pick.
#[derive(Clone, Debug, PartialEq)]
struct Filter {
    key: String,
    op: Op,
    /// `?`: a format without the key passes.
    or_missing: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Op {
    Number(NumOp, f64),
    Text {
        op: TextOp,
        negated: bool,
        value: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum NumOp {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TextOp {
    Eq,
    Starts,
    Ends,
    Contains,
}

/// A pick: what it takes (`b`, `bv*`, `ba`, a format's id) and its filters.
#[derive(Clone, Debug, PartialEq)]
struct Atom {
    kind: Kind,
    filters: Vec<Filter>,
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    /// `best`/`worst` (`b`/`w`), of a type (`v`, `a`), `*` for "may carry the other too", the
    /// n-th (`.2`).
    Best {
        best: bool,
        of: Option<char>,
        any: bool,
        nth: usize,
    },
    Id(String),
}

/// A selector: its alternatives (`/`), each one pick or several merged (`+`).
type Parsed = Vec<Vec<Atom>>;

fn parse(selector: &str) -> Result<Parsed, Undecided> {
    if selector.contains([',', '(', ')']) {
        return undecided("a grouped or several-file selector");
    }
    selector
        .split('/')
        .map(|alt| alt.split('+').map(atom).collect::<Result<Vec<_>, _>>())
        .collect()
}

fn atom(s: &str) -> Result<Atom, Undecided> {
    let s = s.trim();
    let (name, mut rest) = match s.find('[') {
        Some(i) => (s[..i].trim(), &s[i..]),
        None => (s, ""),
    };
    let mut filters = Vec::new();
    while !rest.is_empty() {
        let Some(inner) = rest.strip_prefix('[') else {
            return undecided(format!("a selector DDM doesn't read: {s}"));
        };
        let Some(end) = inner.find(']') else {
            return undecided(format!("a selector DDM doesn't read: {s}"));
        };
        filters.push(filter(&inner[..end])?);
        rest = inner[end + 1..].trim_start();
    }
    let name = if name.is_empty() { "best" } else { name };
    Ok(Atom {
        kind: kind(name)?,
        filters,
    })
}

fn kind(name: &str) -> Result<Kind, Undecided> {
    if matches!(name, "all" | "mergeall") || EXT_PICKS.contains(&name) {
        return undecided(format!("a pick DDM leaves to the helper: {name}"));
    }
    // (best|worst|b|w)(video|audio|v|a)?(\*)?(\.[1-9]\d*)?
    let (best, rest) = if let Some(r) = name.strip_prefix("best") {
        (true, r)
    } else if let Some(r) = name.strip_prefix("worst") {
        (false, r)
    } else if let Some(r) = name.strip_prefix('b') {
        (true, r)
    } else if let Some(r) = name.strip_prefix('w') {
        (false, r)
    } else {
        return Ok(Kind::Id(name.to_owned()));
    };
    let (of, rest) = if let Some(r) = rest.strip_prefix("video") {
        (Some('v'), r)
    } else if let Some(r) = rest.strip_prefix("audio") {
        (Some('a'), r)
    } else if let Some(r) = rest.strip_prefix('v') {
        (Some('v'), r)
    } else if let Some(r) = rest.strip_prefix('a') {
        (Some('a'), r)
    } else {
        (None, rest)
    };
    let (any, rest) = match rest.strip_prefix('*') {
        Some(r) => (true, r),
        None => (false, rest),
    };
    let nth = match rest.strip_prefix('.') {
        None if rest.is_empty() => 1,
        Some(n)
            if !n.starts_with('0') && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) =>
        {
            n.parse().unwrap_or(usize::MAX)
        }
        // Not best/worst after all (`bad`, `w2`): a format's id.
        _ => return Ok(Kind::Id(name.to_owned())),
    };
    Ok(Kind::Best { best, of, any, nth })
}

/// yt-dlp's `_build_format_filter`: a number compared first (`height<=?1080`), else text.
fn filter(spec: &str) -> Result<Filter, Undecided> {
    let spec = spec.trim();
    let key_end = spec
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')))
        .unwrap_or(spec.len());
    let (key, rest) = (spec[..key_end].to_owned(), spec[key_end..].trim_start());
    if key.is_empty() {
        return undecided(format!("a filter DDM doesn't read: [{spec}]"));
    }
    // Numbers: <=, >=, !=, <, >, = then `?`, then digits.
    const NUM: [(&str, NumOp); 6] = [
        ("<=", NumOp::Le),
        (">=", NumOp::Ge),
        ("!=", NumOp::Ne),
        ("<", NumOp::Lt),
        (">", NumOp::Gt),
        ("=", NumOp::Eq),
    ];
    for (sym, op) in NUM {
        let Some(after) = rest.strip_prefix(sym) else {
            continue;
        };
        let after = after.trim_start();
        let (or_missing, value) = match after.strip_prefix('?') {
            Some(v) => (true, v.trim()),
            None => (false, after.trim()),
        };
        if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            let Ok(n) = value.parse::<f64>() else {
                return undecided(format!("a filter DDM doesn't read: [{spec}]"));
            };
            return Ok(Filter {
                key,
                op: Op::Number(op, n),
                or_missing,
            });
        }
        // A size with a unit (`<50M`), or text after `=`: sizes are the helper's, text below.
        if value.bytes().next().is_some_and(|b| b.is_ascii_digit()) && sym != "=" {
            return undecided(format!("a filter DDM doesn't read: [{spec}]"));
        }
        break;
    }
    // Text: an optional `!`, then = ^= $= *= (~= is a regular expression: the helper's).
    let (negated, rest) = match rest.strip_prefix('!') {
        Some(r) => (true, r.trim_start()),
        None => (false, rest),
    };
    let (op, after) = if let Some(r) = rest.strip_prefix("^=") {
        (TextOp::Starts, r)
    } else if let Some(r) = rest.strip_prefix("$=") {
        (TextOp::Ends, r)
    } else if let Some(r) = rest.strip_prefix("*=") {
        (TextOp::Contains, r)
    } else if let Some(r) = rest.strip_prefix('=') {
        (TextOp::Eq, r)
    } else {
        return undecided(format!("a filter DDM doesn't read: [{spec}]"));
    };
    let after = after.trim_start();
    let (or_missing, value) = match after.strip_prefix('?') {
        Some(v) => (true, v.trim()),
        None => (false, after.trim()),
    };
    let value = match value.chars().next() {
        Some(q @ ('"' | '\'')) => {
            let inner = value
                .strip_prefix(q)
                .and_then(|v| v.strip_suffix(q))
                .filter(|v| !v.contains('\\') && !v.contains(q));
            match inner {
                Some(v) if !v.is_empty() => v.to_owned(),
                _ => return undecided(format!("a filter DDM doesn't read: [{spec}]")),
            }
        }
        _ if !value.is_empty()
            && value
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '-')) =>
        {
            value.to_owned()
        }
        _ => return undecided(format!("a filter DDM doesn't read: [{spec}]")),
    };
    Ok(Filter {
        key,
        op: Op::Text { op, negated, value },
        or_missing,
    })
}

/// Whether format `f` passes filter `x`, as yt-dlp's `_filter`: a missing (or null) key passes
/// only with `?`; a value of the wrong type is undecided where yt-dlp would fail on it.
fn passes(f: &Value, x: &Filter) -> Result<bool, Undecided> {
    let actual = match f.get(&x.key) {
        None | Some(Value::Null) => return Ok(x.or_missing),
        Some(v) => v,
    };
    match &x.op {
        Op::Number(op, n) => {
            let a = match actual {
                Value::Number(a) => a.as_f64().unwrap_or(f64::NAN),
                Value::Bool(b) => f64::from(u8::from(*b)),
                // Python: text equals no number, and differs from every one.
                _ if *op == NumOp::Eq => return Ok(false),
                _ if *op == NumOp::Ne => return Ok(true),
                _ => return undecided(format!("{} isn't a number", x.key)),
            };
            Ok(match op {
                NumOp::Lt => a < *n,
                NumOp::Le => a <= *n,
                NumOp::Gt => a > *n,
                NumOp::Ge => a >= *n,
                NumOp::Eq => a == *n,
                NumOp::Ne => a != *n,
            })
        }
        Op::Text { op, negated, value } => {
            let yes = match (actual.as_str(), op) {
                (Some(a), TextOp::Eq) => a == value,
                (Some(a), TextOp::Starts) => a.starts_with(value.as_str()),
                (Some(a), TextOp::Ends) => a.ends_with(value.as_str()),
                (Some(a), TextOp::Contains) => a.contains(value.as_str()),
                (None, TextOp::Eq) => false,
                (None, _) => return undecided(format!("{} isn't text", x.key)),
            };
            Ok(yes != *negated)
        }
    }
}

/// What yt-dlp's selection knows of the whole page (`_select_formats`).
struct Page<'a> {
    formats: Vec<&'a Value>,
    /// No format with a picture, or none with sound (a sound-only site): `b` falls back to them.
    incomplete: bool,
}

/// One pick on the page: the format it takes, if any.
fn pick<'a>(page: &Page<'a>, a: &Atom) -> Result<Option<&'a Value>, Undecided> {
    let mut formats: Vec<&Value> = Vec::with_capacity(page.formats.len());
    for f in &page.formats {
        let mut ok = true;
        for x in &a.filters {
            if !passes(f, x)? {
                ok = false;
                break;
            }
        }
        if ok {
            formats.push(f);
        }
    }
    let (best, nth, fallback, matches): (bool, usize, bool, Vec<&Value>) = match &a.kind {
        Kind::Id(id) => (
            true,
            1,
            false,
            formats
                .iter()
                .copied()
                .filter(|f| text(f, "format_id") == Some(id.as_str()))
                .collect(),
        ),
        Kind::Best { best, of, any, nth } => {
            let wanted = |f: &Value| -> bool {
                let kind = match (of, any) {
                    (Some('v'), true) => video(f),
                    (Some(_), true) => audio(f),
                    // `bv`: no sound; `ba`: no picture.
                    (Some('v'), false) => !audio(f),
                    (Some(_), false) => !video(f),
                    (None, false) => video(f) && audio(f),
                    (None, true) => true,
                };
                kind && (video(f) || audio(f))
            };
            (
                *best,
                *nth,
                of.is_none() && !any,
                formats.iter().copied().filter(|f| wanted(f)).collect(),
            )
        }
    };
    let matches = if matches.is_empty() && fallback && page.incomplete {
        formats
            .iter()
            .copied()
            .filter(|f| video(f) || audio(f))
            .collect()
    } else {
        matches
    };
    let found = if best {
        matches.iter().rev().nth(nth - 1)
    } else {
        matches.get(nth - 1)
    };
    Ok(found.copied())
}

/// yt-dlp's `_merge` of picks: their streams, without a second picture or a second sound (a
/// pick that carries both leaves no room for another's sound), formats with neither dropped;
/// one left is that format alone. Its list is walked as Python's `enumerate` walks a list it
/// removes from: the one after a removed format is skipped.
fn merge<'a>(picked: Vec<&'a Value>) -> Result<Selected<'a>, Undecided> {
    // yt-dlp merges three or more two at a time, each time as below: the helper's.
    if picked.len() > 2 {
        return undecided("three or more formats merged");
    }
    let mut list = picked;
    let (mut no_more_audio, mut no_more_video) = (false, false);
    let mut i = 0;
    while i < list.len() {
        let f = list[i];
        if !video(f) && !audio(f) {
            list.remove(i);
            i += 1;
            continue;
        }
        if audio(f) {
            if no_more_audio {
                list.remove(i);
                i += 1;
                continue;
            }
            no_more_audio = true;
        }
        if video(f) {
            if no_more_video {
                list.remove(i);
                i += 1;
                continue;
            }
            no_more_video = true;
        }
        i += 1;
    }
    match list.len() {
        0 => undecided("formats with neither a picture nor a sound merged"),
        1 => Ok(Selected::One(list[0])),
        _ => Ok(Selected::Merged(list)),
    }
}

/// The formats `selector` takes on `page` (yt-dlp's look-up), as yt-dlp would take them.
pub fn select<'a>(page: &'a Value, selector: &str) -> Result<Selected<'a>, Undecided> {
    if text(page, "_type").is_some_and(|t| t != "video") {
        return undecided("not one video");
    }
    let all: Vec<&Value> = match page.get("formats") {
        Some(Value::Array(fs)) => fs.iter().collect(),
        // A page that is its file (no list of formats): itself.
        None | Some(Value::Null) if page.get("url").is_some() => vec![page],
        _ => return undecided("the page lists no formats"),
    };
    let mut formats = Vec::with_capacity(all.len());
    for f in all {
        match f.get("has_drm") {
            // yt-dlp tests such a format over the network before it takes it.
            Some(Value::String(s)) if s == "maybe" => {
                return undecided("a format that may be protected");
            }
            Some(Value::Bool(true)) => continue,
            _ => {}
        }
        // yt-dlp leaves out a format without an address (`is_wellformed`).
        if text(f, "url").is_none_or(str::is_empty) {
            continue;
        }
        formats.push(f);
    }
    if formats.is_empty() {
        return undecided("no format with an address");
    }
    let incomplete = formats.iter().all(|f| !video(f)) || formats.iter().all(|f| !audio(f));
    let page = Page {
        formats,
        incomplete,
    };
    for alt in parse(selector)? {
        let mut picked = Vec::with_capacity(alt.len());
        for a in &alt {
            match pick(&page, a)? {
                Some(f) => picked.push(f),
                None => {
                    picked.clear();
                    break;
                }
            }
        }
        match picked.len() {
            0 => continue,
            1 => return Ok(Selected::One(picked[0])),
            _ => return merge(picked),
        }
    }
    Ok(Selected::Unavailable)
}

#[cfg(test)]
mod tests;
