//! The names a subscription's files get: a pattern of the item's details, `{date} {title}` by
//! default. `{title}`, `{date}` (2026-11-05), `{year}`, `{month}`, `{day}`, `{episode}`,
//! `{season}`, `{ep}` (`S02E12`, or `E12`, or nothing), `{channel}` (the subscription's name)
//! and `{id}`. What an item lacks is left out with the spaces and dashes around it, and the
//! name is made safe for every file system.

use super::model::Entry;

pub const DEFAULT_PATTERN: &str = "{date} {title}";

/// The longest stem a name gets, in characters (room left for a numbered copy's " (2)" and
/// the extension within the systems' limits).
const MAX_STEM: usize = 150;

/// The tokens a pattern may hold.
pub const TOKENS: [&str; 10] = [
    "{title}",
    "{date}",
    "{year}",
    "{month}",
    "{day}",
    "{episode}",
    "{season}",
    "{ep}",
    "{channel}",
    "{id}",
];

/// Whether every `{…}` in `pattern` is a token (the window says so as it is typed).
pub fn pattern_ok(pattern: &str) -> bool {
    let mut rest = pattern;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else {
            return false;
        };
        if !TOKENS.contains(&&rest[open..open + close + 1]) {
            return false;
        }
        rest = &rest[open + close + 1..];
    }
    !rest.contains('}') && pattern.contains("{title}")
}

/// The stem (no extension) of `e`'s file in subscription `channel`, by `pattern`; its date when
/// it has none of its own is when it was found.
pub fn stem(pattern: &str, e: &Entry, channel: &str) -> String {
    let pattern = if pattern.trim().is_empty() {
        DEFAULT_PATTERN
    } else {
        pattern
    };
    let when = e.date.unwrap_or(e.found);
    let day = chrono::DateTime::from_timestamp(when, 0).map(|d| d.date_naive());
    let ymd = |f: &str| day.map(|d| d.format(f).to_string()).unwrap_or_default();
    let num = |n: Option<u32>| n.map(|n| n.to_string()).unwrap_or_default();
    let ep = match (e.season, e.episode) {
        (Some(s), Some(n)) => format!("S{s:02}E{n:02}"),
        (None, Some(n)) => format!("E{n:02}"),
        _ => String::new(),
    };
    let id = e
        .key
        .rsplit([':', '/', '='])
        .next()
        .unwrap_or(&e.key)
        .to_owned();
    let mut out = pattern.to_owned();
    for (token, value) in [
        ("{title}", e.title.trim().to_owned()),
        ("{date}", ymd("%Y-%m-%d")),
        ("{year}", ymd("%Y")),
        ("{month}", ymd("%m")),
        ("{day}", ymd("%d")),
        ("{episode}", num(e.episode)),
        ("{season}", num(e.season)),
        ("{ep}", ep),
        ("{channel}", channel.trim().to_owned()),
        ("{id}", id),
    ] {
        // A token left empty takes a separator before it with it ("{ep} - {title}").
        out = out.replace(token, &value);
    }
    let tidy = tidy(&out);
    let base = if tidy.is_empty() {
        e.title.trim().to_owned()
    } else {
        tidy
    };
    let name = mdm_engine::naming::sanitize(&base);
    let name: String = name.chars().take(MAX_STEM).collect();
    let name = name.trim().trim_end_matches('.').to_owned();
    if name.is_empty() { "item".into() } else { name }
}

/// Spaces folded, and separators left dangling by empty tokens dropped: at the ends, and
/// doubled in the middle ("2026-11-05 -  - Title" → "2026-11-05 - Title").
fn tidy(s: &str) -> String {
    let words: Vec<&str> = s.split_whitespace().collect();
    let sep =
        |w: &str| !w.is_empty() && w.chars().all(|c| matches!(c, '-' | '_' | '.' | '|' | '·'));
    let mut out: Vec<&str> = Vec::new();
    for w in words {
        if sep(w) && out.last().is_none_or(|l| sep(l)) {
            continue;
        }
        out.push(w);
    }
    while out.last().is_some_and(|l| sep(l)) {
        out.pop();
    }
    out.join(" ")
        .trim_matches(|c: char| matches!(c, '-' | '_' | ' '))
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Entry {
        Entry {
            key: "youtube:AbCdEfGhIjK".into(),
            title: "Making of: a short / film?".into(),
            date: Some(
                chrono::NaiveDate::from_ymd_opt(2026, 11, 5)
                    .unwrap()
                    .and_hms_opt(10, 0, 0)
                    .unwrap()
                    .and_utc()
                    .timestamp(),
            ),
            ..Default::default()
        }
    }

    #[test]
    fn patterns_name_files() {
        let e = entry();
        assert_eq!(
            stem("", &e, "Studio"),
            "2026-11-05 Making of_ a short _ film_"
        );
        assert_eq!(
            stem("{channel} - {title} [{id}]", &e, "Studio"),
            "Studio - Making of_ a short _ film_ [AbCdEfGhIjK]"
        );
        assert_eq!(
            stem("{year}/{month}/{day} {title}", &e, "S"),
            "2026_11_05 Making of_ a short _ film_"
        );
        // Missing episode numbers leave no dangling dashes.
        assert_eq!(
            stem("{ep} - {title}", &e, "S"),
            "Making of_ a short _ film_"
        );
        assert_eq!(
            stem("{date} - {ep} - {title}", &e, "S"),
            "2026-11-05 - Making of_ a short _ film_"
        );
        let mut p = e.clone();
        p.season = Some(2);
        p.episode = Some(7);
        assert_eq!(
            stem("{ep} - {title}", &p, "S"),
            "S02E07 - Making of_ a short _ film_"
        );
        p.season = None;
        assert_eq!(
            stem("{episode}. {title}", &p, "S"),
            "7. Making of_ a short _ film_"
        );
        // No date of its own: when it was found. A pattern that leaves nothing: its title.
        let mut u = entry();
        u.date = None;
        u.found = 0;
        assert_eq!(stem("{date}", &u, "S"), "1970-01-01");
        assert_eq!(stem("{episode}", &u, "S"), "Making of_ a short _ film_");
        let long = Entry {
            title: "x".repeat(400),
            ..entry()
        };
        assert!(stem("{title}", &long, "S").chars().count() <= MAX_STEM);
    }

    #[test]
    fn patterns_are_checked_as_typed() {
        assert!(pattern_ok(DEFAULT_PATTERN));
        assert!(pattern_ok("{ep} - {title} ({channel})"));
        assert!(!pattern_ok("{date}"), "a title, or every name is the same");
        assert!(!pattern_ok("{titel}"));
        assert!(!pattern_ok("{title"));
        assert!(!pattern_ok("{title}}"));
    }
}
