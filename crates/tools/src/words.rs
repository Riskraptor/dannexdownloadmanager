//! Words a person reads, in DDM's own name. The helper programs (yt-dlp, gallery-dl, ffmpeg) are
//! DDM's business and never shown (the owner: "IT SHOULD BE DDM ALWAYS"): DDM's own texts don't
//! name them, and their messages go through [`own`] wherever they reach a window, a download's
//! log or the remote page. What decides anything (`video::failure_of`, the look-up's checks)
//! reads their raw words; DDM's log file keeps them too, for the developers.

use std::borrow::Cow;

/// The helpers' names, as their messages and DDM's own English write them (lowercase).
const NAMES: [&str; 7] = [
    "youtube-dl",
    "yt-dlp",
    "yt_dlp",
    "gallery-dl",
    "gallery_dl",
    "ffprobe",
    "ffmpeg",
];

/// The helpers' own pages, which their messages send people to (lowercase).
const PAGES: [&str; 6] = [
    "github.com/yt-dlp",
    "github.com/mikf",
    "codeberg.org/mikf",
    "ffmpeg.org",
    "gyan.dev",
    "github.com/btbn",
];

/// Whether `text` names a helper (a file of its release, "yt-dlp_win.zip", too).
pub fn names_helper(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    NAMES.iter().any(|n| lower.contains(n))
}

/// `text` as a person may read it: a helper's name becomes DDM's, the sentences that send people
/// to a helper's pages or to its command-line options are left out ("See https://github.com/
/// yt-dlp/... for how to pass cookies", "Use --cookies-from-browser"), and so are its "ERROR:"
/// tags, its readers' "[youtube]" ones and DDM's own "yt-dlp failed: " before them. Text that
/// names no helper and has no such tag comes back as it is.
pub fn own(text: &str) -> Cow<'_, str> {
    if !names_helper(text) && !text.contains("ERROR:") && !text.contains("WARNING:") {
        return Cow::Borrowed(text);
    }
    let mut s = text.to_owned();
    for n in NAMES {
        s = without(&s, &format!("{n} failed: "));
    }
    s = s.replace("ERROR: ", "").replace("WARNING: ", "");
    s = without_tags(&s);
    let kept: Vec<&str> = sentences(&s)
        .map(str::trim)
        .filter(|x| !x.is_empty() && !points_away(x))
        .collect();
    let out = tidy(&renamed(&kept.join(" ")));
    if out.is_empty() {
        // Nothing but pointers to the helper: its words without its pages or options.
        Cow::Owned(tidy(&renamed(&without_pointers(&s))))
    } else {
        Cow::Owned(out)
    }
}

/// `s` without every `what` in it, in any case (ASCII: lowercasing keeps the byte offsets).
fn without(s: &str, what: &str) -> String {
    let lower = s.to_ascii_lowercase();
    let mut out = String::with_capacity(s.len());
    let mut from = 0;
    while let Some(i) = lower[from..].find(what) {
        out.push_str(&s[from..from + i]);
        from += i + what.len();
    }
    out.push_str(&s[from..]);
    out
}

/// Without a helper's site tags: "[youtube] ", "[generic] ", "[youtube:tab] " (a lowercase name
/// in brackets, after a space or at the start, before a space).
fn without_tags(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut copied = 0;
    while i < b.len() {
        let after_space = i == 0 || b[i - 1].is_ascii_whitespace();
        if b[i] == b'['
            && after_space
            && let Some(end) = tag_end(&b[i + 1..])
        {
            let close = i + 1 + end;
            if b.get(close + 1) == Some(&b' ') {
                out.push_str(&s[copied..i]);
                i = close + 2;
                copied = i;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&s[copied..]);
    out
}

/// Where a site tag's `]` is in `rest` (what follows its `[`), if it is one.
fn tag_end(rest: &[u8]) -> Option<usize> {
    let end = rest.iter().take(32).position(|&c| c == b']')?;
    let name = &rest[..end];
    let first = *name.first()?;
    let ok = first.is_ascii_lowercase()
        && name
            .iter()
            .all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || b":_+-.".contains(&c));
    ok.then_some(end)
}

/// `s` in sentences, each with its full stop: a ".", "!" or "?" before a space ends one (a
/// version's or an address's dots don't).
fn sentences(s: &str) -> impl Iterator<Item = &str> {
    let b = s.as_bytes();
    let mut start = 0;
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < b.len() {
            let ends = matches!(b[i], b'.' | b'!' | b'?')
                && b.get(i + 1).is_some_and(|c| c.is_ascii_whitespace());
            i += 1;
            if ends {
                let one = &s[start..i];
                start = i;
                return Some(one);
            }
        }
        (start < b.len()).then(|| {
            let one = &s[start..];
            start = b.len();
            one
        })
    })
}

/// A sentence that only sends people to a helper: to its pages, its issue tracker or its
/// command-line options ("-U", "--cookies").
fn points_away(sentence: &str) -> bool {
    let lower = sentence.to_ascii_lowercase();
    PAGES.iter().any(|p| lower.contains(p))
        || lower.contains("report this issue")
        || lower.contains("issue template")
        || sentence.split_whitespace().any(is_option)
}

/// A command-line option: "-U", "--cookies", "--js-runtimes" (quotes and brackets around it
/// aside), not a hyphenated word or a minus sign.
fn is_option(word: &str) -> bool {
    let w = word.trim_matches(|c: char| "\"'`()[]{},;:".contains(c));
    let rest = w.strip_prefix("--").or_else(|| w.strip_prefix('-'));
    rest.is_some_and(|r| r.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
}

/// The words of `s` without the helpers' pages and options, for when nothing else is left.
fn without_pointers(s: &str) -> String {
    s.split_whitespace()
        .filter(|w| {
            let lower = w.to_ascii_lowercase();
            !is_option(w) && !PAGES.iter().any(|p| lower.contains(p))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every helper's name in `s` as a word of its own (not inside a longer one) made "DDM".
fn renamed(s: &str) -> String {
    let mut s = s.to_owned();
    for n in NAMES {
        let lower = s.to_ascii_lowercase();
        let b = lower.as_bytes();
        let mut out = String::with_capacity(s.len());
        let mut from = 0;
        let mut at = 0;
        while let Some(i) = lower[at..].find(n) {
            let (start, end) = (at + i, at + i + n.len());
            let alone = (start == 0 || !b[start - 1].is_ascii_alphanumeric())
                && b.get(end).is_none_or(|c| !c.is_ascii_alphanumeric());
            if alone {
                out.push_str(&s[from..start]);
                out.push_str("DDM");
                from = end;
            }
            at = end;
        }
        out.push_str(&s[from..]);
        s = out;
    }
    s
}

/// One space between words, no colon or comma left hanging at either end.
fn tidy(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c: char| c == ':' || c == ';' || c == ',' || c.is_whitespace())
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a helper says, as DDM shows it: none of its names, pages, options or tags.
    #[test]
    fn a_helpers_words_never_name_it() {
        for (raw, shown) in [
            (
                "yt-dlp failed: ERROR: [youtube] abc123: Sign in to confirm you're not a bot. Use \
                 --cookies-from-browser or --cookies for the authentication. See  \
                 https://github.com/yt-dlp/yt-dlp/wiki/FAQ#how-do-i-pass-cookies-to-yt-dlp  for \
                 how to manually pass cookies.",
                "abc123: Sign in to confirm you're not a bot.",
            ),
            (
                "the stream's addresses expired: the piece: the server answered 403; asked again: \
                 yt-dlp failed: [generic] Unable to download webpage: HTTP Error 404: Not Found",
                "the stream's addresses expired: the piece: the server answered 403; asked again: \
                 Unable to download webpage: HTTP Error 404: Not Found",
            ),
            (
                "ERROR: [generic] Unsupported URL: https://example.test/page. please report this \
                 issue on  https://github.com/yt-dlp/yt-dlp/issues?q= , filling out the \
                 appropriate issue template. Confirm you are on the latest version using  yt-dlp -U",
                "Unsupported URL: https://example.test/page.",
            ),
            (
                "could not copy Chrome cookie database. See  \
                 https://github.com/yt-dlp/yt-dlp/issues/7271  for more info",
                "could not copy Chrome cookie database.",
            ),
            (
                "gallery-dl's address for photo.jpg stopped working",
                "DDM's address for photo.jpg stopped working",
            ),
            (
                "yt-dlp took too long and was stopped",
                "DDM took too long and was stopped",
            ),
            (
                "ffmpeg couldn't join the picture and the sound",
                "DDM couldn't join the picture and the sound",
            ),
            (
                "WARNING: [youtube] No supported JavaScript runtime could be found. Only deno is \
              enabled by default; to use another runtime add --js-runtimes RUNTIME[:PATH] to your \
              command/config.",
                "No supported JavaScript runtime could be found.",
            ),
        ] {
            let said = own(raw);
            assert_eq!(said, shown, "{raw}");
            let lower = said.to_ascii_lowercase();
            for n in NAMES {
                assert!(!lower.contains(n), "{n} in {said}");
            }
        }
        // All of it pointers: what is left of it, never empty.
        assert_eq!(
            own("yt-dlp failed: See https://github.com/yt-dlp/yt-dlp/wiki/FAQ"),
            "See"
        );
    }

    /// DDM's own words and everything else come back untouched, a site's "[...]" and words that
    /// only contain a helper's name too.
    #[test]
    fn other_words_are_left_alone() {
        for same in [
            "Connected to 192.0.2.7 [IPv6]",
            "the server answered 503",
            "Saved 12 files [3 already there]",
            "",
        ] {
            assert!(matches!(own(same), Cow::Borrowed(_)), "{same}");
        }
        assert_eq!(own("myffmpegbuild failed: no"), "myffmpegbuild failed: no");
        assert_eq!(own("ffmpeg2: odd"), "ffmpeg2: odd");
    }
}
