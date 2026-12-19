//! The log's last lines as a report may show them. DDM's own log says what it was doing with
//! names and addresses, for the person whose computer it is on; a report is posted in public.
//! What tells what was downloaded or watched, from where, or which computer it is goes: text in
//! quotes (names are logged in them), addresses, paths, file and site names, network addresses,
//! hashes. The words, the numbers and the code's own places stay: they are what a fix needs.

/// What stands where something was left out.
const GONE: char = '…';

/// The fields of a log line (`item=…`, after its words) that hold a name or an address: they
/// aren't quoted, and the name may hold spaces, so the rest of the line goes.
const FIELDS: &[&str] = &[
    "item", "hash", "name", "title", "file", "path", "url", "page", "host",
];

/// `line` of the log without what a report must not say.
pub fn line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    // The time it begins with ("2026-12-19T08:00:00.123456Z") is kept as it is.
    let mut rest = match line.split_once(' ') {
        Some((time, rest)) if is_time(time) => {
            out.push_str(time);
            out.push(' ');
            rest
        }
        _ => line,
    };
    let mut at_word = true;
    while let Some(c) = rest.chars().next() {
        if c == '"' {
            out.push_str("\"…\"");
            rest = after_quote(&rest[1..]);
            at_word = false;
            continue;
        }
        if at_word && let Some(end) = path_end(rest) {
            out.push(GONE);
            rest = &rest[end..];
            at_word = false;
            continue;
        }
        if at_word && c.is_alphanumeric() {
            let word = word_at(rest);
            if let Some((key, _)) = word.split_once('=')
                && FIELDS.contains(&key)
            {
                out.push_str(key);
                out.push('=');
                out.push(GONE);
                return out;
            }
            if let Some(scheme) = scheme_of(word) {
                out.push_str(scheme);
                out.push(GONE);
                // An eD2k link holds the file's name, spaces and all.
                if scheme.eq_ignore_ascii_case("ed2k:") {
                    return out;
                }
                rest = &rest[word.len()..];
                at_word = false;
                continue;
            }
            let core = word.trim_end_matches(|c: char| !c.is_alphanumeric());
            if tells(core) {
                out.push(GONE);
            } else {
                out.push_str(core);
            }
            rest = &rest[core.len()..];
            at_word = false;
            continue;
        }
        out.push(c);
        at_word = !c.is_alphanumeric();
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// A log line's time (RFC 3339).
fn is_time(word: &str) -> bool {
    word.len() >= 20
        && word.as_bytes()[0].is_ascii_digit()
        && word.contains('T')
        && word
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | ':' | '.' | '+' | 'T' | 'Z'))
}

/// What follows the closing quote of a text in quotes (`s`: from after the opening one), as Rust
/// writes it (`\"` inside); nothing for a quote never closed.
fn after_quote(s: &str) -> &str {
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return &s[i + 1..],
            _ => {}
        }
    }
    ""
}

/// Where the path `s` begins with ends: before the ": " that follows it, else at the line's end
/// (a name may hold spaces, brackets, commas). None when no path begins here.
fn path_end(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let sep = |c: Option<&u8>| matches!(c, Some(b'\\' | b'/'));
    let starts = (b[0].is_ascii_alphabetic() && b.get(1) == Some(&b':') && sep(b.get(2)))
        || (b[0] == b'~' && sep(b.get(1)))
        || s.starts_with(r"\\")
        || (b[0] == b'/' && b.get(1).is_some_and(|c| c.is_ascii_alphanumeric()));
    starts.then(|| s.find(": ").unwrap_or(s.len()))
}

/// The word `s` begins with: up to a space or a quote.
fn word_at(s: &str) -> &str {
    &s[..s
        .find(|c: char| c.is_whitespace() || c == '"')
        .unwrap_or(s.len())]
}

/// The scheme of the address `word` is (`https:`, `magnet:`), None when it isn't one.
fn scheme_of(word: &str) -> Option<&str> {
    let (scheme, rest) = word.split_once(':')?;
    let named = !scheme.is_empty()
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    (named && (rest.starts_with("//") || scheme.eq_ignore_ascii_case("magnet")))
        .then(|| &word[..=scheme.len()])
}

/// Whether `word` (its punctuation off) names a file, a site, a computer or a torrent.
fn tells(word: &str) -> bool {
    // A computer's address, with its port or without.
    let bare = word.trim_matches(['[', ']']);
    if bare.parse::<std::net::IpAddr>().is_ok() || word.parse::<std::net::SocketAddr>().is_ok() {
        return true;
    }
    // "2001:db8::1]:443", what is left of an IPv6 address and its port after its bracket.
    if let Some((ip, _)) = word.split_once(']')
        && ip.parse::<std::net::Ipv6Addr>().is_ok()
    {
        return true;
    }
    // A place in DDM's code: "mdm_app::torrents", "src/app.rs:12".
    if word.contains("::") || word.split(':').next().is_some_and(|f| f.ends_with(".rs")) {
        return false;
    }
    // A torrent's or a file's hash, in hex or base32.
    let hex = word.len() >= 16 && word.bytes().all(|b| b.is_ascii_hexdigit());
    let base32 = word.len() == 32 && word.bytes().all(|b| b.is_ascii_alphanumeric());
    if hex || base32 {
        return true;
    }
    // "holiday.mp4", "files.example.com", "files.example.com:8080/a"; not "2.5.1" or "1.5s".
    let mut parts = word.split('.');
    let dotted = parts.clone().count() > 1 && parts.all(|p| !p.is_empty());
    dotted && !is_number(word)
}

/// "2.5.1", "v1.0", "1.5s", "12.3MB/s", "99.5%": numbers with dots, and a short unit.
fn is_number(word: &str) -> bool {
    let word = word.strip_prefix('v').unwrap_or(word);
    let unit = word.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    unit.len() < word.len()
        && unit.chars().count() <= 5
        && unit
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, '%' | '/'))
}

#[cfg(test)]
mod tests {
    use super::line;

    /// What names a download, a page or a computer is left out of a report.
    #[test]
    fn a_report_names_nothing_downloaded_or_watched() {
        let hash = "08ada5a7a6183aae1e09d831df6748d566095a10";
        for (logged, shown) in [
            (
                r#"2026-12-19T08:00:00.123456Z  INFO mdm_app::app::video_titles: video https://video.example/watch?v=abc: its title looked up: Some("A \"quoted\" talk: part 2")"#,
                r#"2026-12-19T08:00:00.123456Z  INFO mdm_app::app::video_titles: video https:… its title looked up: Some("…")"#,
            ),
            (
                r"INFO mdm_app: convert: ~\Videos\My holiday (2024), day 1.mp4: copied",
                "INFO mdm_app: convert: …: copied",
            ),
            (
                r"safety: marked C:\Users\x\A film.exe as downloaded",
                "safety: marked …",
            ),
            ("grabber: /home/x/a b.html not written", "grabber: …"),
            (
                "player: plays 1 file(s) from the disk item=A film with spaces",
                "player: plays 1 file(s) from the disk item=…",
            ),
            (
                "ed2k: adding ed2k://|file|A film.iso|10|",
                "ed2k: adding ed2k:…",
            ),
            ("magnet:?xt=urn:btih:abc&dn=A+film added", "magnet:… added"),
            (
                "refresh: holiday.part1.rar from files.example.com, (192.168.1.20:8080)",
                "refresh: … from …, (…)",
            ),
            (
                "listening on [2001:db8::1]:443 and 10.0.0.7",
                "listening on [… and …",
            ),
        ] {
            assert_eq!(line(logged), shown);
        }
        for gone in [hash, "mfrggzdfmztwq2lknnwg23tpoa7tsnbv"] {
            let said = line(&format!("torrents: {gone} checked"));
            assert_eq!(said, "torrents: … checked");
        }
        // A quote that never closes hides the rest.
        assert_eq!(line(r#"a "name cut sh"#), r#"a "…""#);
    }

    /// What a fix is found by stays: the words, the numbers, the code's own places.
    #[test]
    fn what_ddm_was_doing_stays() {
        for kept in [
            "2026-12-19T08:00:00.123456Z  WARN mdm_app::torrents::host: torrents: started in 1.5s (3 of 12)",
            "DDM 2.5.0 with v1.22, 12.3MB/s, 99.5% of 1,024 bytes; error 0x80070005",
            "panicked at crates/app/src/app/paint.rs:416:9: index out of bounds",
            "window opened: add-url",
            "the window stopped responding (8 s into a frame, in its list)",
            "",
        ] {
            assert_eq!(line(kept), kept);
        }
    }
}
