//! The addresses in a master: the title yt-dlp gives a stream by its address, the playlists'
//! addresses, and where the browser's context goes.

use super::*;

/// The title yt-dlp's generic extractor gives a stream it knows only by its address: the last
/// part of the address's path without its extension (Python's `os.path.splitext`), then decoded.
/// None for a part that isn't UTF-8 once decoded (yt-dlp would put replacement characters).
pub(super) fn title_of(url: &Url) -> Option<String> {
    let last = url.path().trim_matches('/').rsplit('/').next()?;
    let stem = match last.rfind('.') {
        Some(dot) if last[..dot].chars().any(|c| c != '.') => &last[..dot],
        _ => last,
    };
    let title = percent_encoding::percent_decode_str(stem)
        .decode_utf8()
        .ok()?
        .into_owned();
    (!title.trim().is_empty()).then_some(title)
}

/// Characters an address may hold as it is (RFC 3986), so that yt-dlp's and DDM's readings of
/// it can't differ.
pub(super) fn plain_address(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._~:/?#[]@!$&'()*+,;=%".contains(&c))
}

/// A playlist's address `uri` as written in the master at `base`.
pub(super) fn address_in(base: &Url, uri: &str) -> Option<Url> {
    if !plain_address(uri) {
        return None;
    }
    let u = base.join(uri).ok()?;
    matches!(u.scheme(), "http" | "https").then_some(u)
}

/// Scheme, host and port: the browser's cookie and referrer go only where all three are the
/// stream's.
pub(super) fn origin(u: &Url) -> (String, Option<String>, Option<u16>) {
    (
        u.scheme().to_owned(),
        u.host_str().map(str::to_ascii_lowercase),
        u.port_or_known_default(),
    )
}
