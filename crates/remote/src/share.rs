//! What a phone's share sheet sends (Android's Web Share Target, an iPhone's shortcut): a
//! title, a text and an address, filled as each app likes. YouTube puts its link in the text,
//! a browser in the address or the text, WhatsApp in the text after a message: the first
//! address DDM downloads is taken, wherever it is.

/// The longest address taken (as `/api/add`).
const MAX_URL: usize = 8192;

/// The address to download from a share's fields: `url` when it is one DDM downloads, else the
/// first such address in `text`, then in `title`. None when none holds one.
pub fn pick_link(title: &str, text: &str, url: &str) -> Option<String> {
    let url = url.trim();
    if downloadable(url) {
        return Some(url.to_owned());
    }
    [text, title, url].into_iter().find_map(first_in)
}

/// An address DDM downloads: http, https, ftp, ftps, or a magnet link.
fn downloadable(s: &str) -> bool {
    if s.is_empty() || s.len() > MAX_URL || s.chars().any(char::is_whitespace) {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("magnet:?") {
        return true;
    }
    ["http://", "https://", "ftp://", "ftps://"]
        .iter()
        .any(|p| {
            lower.starts_with(p) && lower.len() > p.len() && !lower[p.len()..].starts_with('/')
        })
}

/// The first downloadable address in `text`, cut where it ends: at a space, a quote or an
/// angle bracket, without the sentence's last full stop or comma, and without a closing
/// parenthesis it doesn't open (`(see https://x.test/a)`).
fn first_in(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let starts = [
        "https://", "http://", "magnet:?", "ftp://", "ftps://", "www.",
    ];
    let mut at: Vec<usize> = starts
        .iter()
        .flat_map(|p| lower.match_indices(p).map(|(i, _)| i))
        .collect();
    at.sort_unstable();
    for i in at {
        // Inside a longer word (`xhttps://`): not an address of its own.
        if text[..i]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric())
        {
            continue;
        }
        let rest = &text[i..];
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '<' | '>' | '\u{201d}' | '`'))
            .unwrap_or(rest.len());
        let mut found = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', '\'']);
        while found.ends_with(')') && found.matches('(').count() < found.matches(')').count() {
            found = found[..found.len() - 1].trim_end_matches(['.', ',', ';', ':', '!', '?']);
        }
        let candidate = if found.to_ascii_lowercase().starts_with("www.") {
            format!("https://{found}")
        } else {
            found.to_owned()
        };
        if downloadable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_field_first() {
        assert_eq!(
            pick_link("A video", "watch this", "https://youtu.be/abc").as_deref(),
            Some("https://youtu.be/abc")
        );
        // Not an address DDM downloads: looked for in the text instead.
        assert_eq!(
            pick_link("", "https://x.test/a.zip", "content://media/1").as_deref(),
            Some("https://x.test/a.zip")
        );
    }

    #[test]
    fn links_inside_messages() {
        // YouTube's app: the link in the text, with its tracking part kept as it is.
        assert_eq!(
            pick_link("", "https://youtu.be/dQw4w9WgXcQ?si=Ab_c", "").as_deref(),
            Some("https://youtu.be/dQw4w9WgXcQ?si=Ab_c")
        );
        // WhatsApp: a message around it, a full stop after it.
        assert_eq!(
            pick_link("", "Look at this: https://x.test/file.pdf. Nice?", "").as_deref(),
            Some("https://x.test/file.pdf")
        );
        // In parentheses; a link whose own parentheses are kept.
        assert_eq!(
            pick_link("", "(see https://x.test/a)", "").as_deref(),
            Some("https://x.test/a")
        );
        assert_eq!(
            pick_link("", "https://en.wikipedia.org/wiki/Rust_(language)", "").as_deref(),
            Some("https://en.wikipedia.org/wiki/Rust_(language)")
        );
        // A title holding the link, the text not.
        assert_eq!(
            pick_link("Song – https://soundcloud.com/a/b", "hello", "").as_deref(),
            Some("https://soundcloud.com/a/b")
        );
        // Magnet links and bare www. names.
        assert_eq!(
            pick_link("", "magnet:?xt=urn:btih:abc&dn=x", "").as_deref(),
            Some("magnet:?xt=urn:btih:abc&dn=x")
        );
        assert_eq!(
            pick_link("", "go to www.x.test/page now", "").as_deref(),
            Some("https://www.x.test/page")
        );
        // Quotes and angle brackets end it.
        assert_eq!(
            pick_link("", "\u{201c}https://x.test/q\u{201d}", "").as_deref(),
            Some("https://x.test/q")
        );
        assert_eq!(
            pick_link("", "<https://x.test/a?b=1&c=2>", "").as_deref(),
            Some("https://x.test/a?b=1&c=2")
        );
    }

    #[test]
    fn nothing_to_download() {
        assert_eq!(pick_link("", "", ""), None);
        assert_eq!(pick_link("Hello", "just words", ""), None);
        assert_eq!(
            pick_link("", "file:///etc/passwd javascript:alert(1)", ""),
            None
        );
        assert_eq!(pick_link("", "https:// nothing", ""), None);
        assert_eq!(pick_link("", "xhttps://x.test/a", ""), None);
        let long = format!("https://x.test/{}", "a".repeat(9000));
        assert_eq!(pick_link("", &long, ""), None);
    }
}
