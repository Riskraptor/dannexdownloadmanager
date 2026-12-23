//! Why a playlist or a channel wasn't listed to its end, in plain words.

/// The video helper's `error` as a person reads it: what happened and what to do, where DDM
/// knows; else its own words, in DDM's name.
pub(crate) fn stopped_for(error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    let text = if has(&["http error 429", "too many requests"]) {
        // i18n: why DDM stopped part-way through a playlist or a channel: the site answered "too many requests"
        "The site was asked too often. Try again in a few minutes."
    } else if has(&["incomplete data received"]) {
        // i18n: why DDM stopped part-way through a playlist or a channel: the site's answer had no videos in it, though more were to come
        "The site stopped sending the list. Try again in a few minutes."
    } else if has(&["http error 403"]) {
        // i18n: why DDM stopped part-way through a playlist or a channel: the site answered "forbidden"
        "The site refused the connection. Try again in a few minutes."
    } else if has(&["http error 5"]) {
        // i18n: why DDM stopped part-way through a playlist or a channel: the site answered with an error of its own (HTTP 500 to 599)
        "The site has a problem of its own. Try again later."
    } else if has(&[
        "failed to resolve",
        "getaddrinfo",
        "timed out",
        "connection",
        "network is unreachable",
        "remote end closed",
    ]) {
        // i18n: why DDM stopped part-way through a playlist or a channel
        "The connection to the site was lost."
    } else if has(&[
        "playlist does not exist",
        "playlist is private",
        "http error 404",
    ]) {
        // i18n: why DDM can't list a playlist
        "This playlist is private, or it was removed."
    } else {
        return match crate::videodlg::lookup_error(error, false, None) {
            said if said != error => said,
            _ => mdm_tools::words::own(error).into_owned(),
        };
    };
    crate::i18n::t(text).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the helper says as a list breaks off, as a person reads it: never its name, its tags
    /// or its counting of tries.
    #[test]
    fn a_list_that_breaks_off_says_why_plainly() {
        for (error, said) in [
            (
                "[youtube:tab] Incomplete data received. Giving up after 3 retries",
                "The site stopped sending the list. Try again in a few minutes.",
            ),
            (
                "yt-dlp failed: [youtube:tab] PLx page 3: Unable to download API page: HTTP Error 429: Too Many Requests (caused by <HTTPError 429: Too Many Requests>)",
                "The site was asked too often. Try again in a few minutes.",
            ),
            (
                "yt-dlp failed: [youtube:tab] PLx page 2: Unable to download API page: HTTP Error 503: Service Unavailable",
                "The site has a problem of its own. Try again later.",
            ),
            (
                "yt-dlp failed: [youtube:tab] PLx page 2: Unable to download API page: Failed to resolve 'www.youtube.com' ([Errno 11001] getaddrinfo failed)",
                "The connection to the site was lost.",
            ),
            (
                "yt-dlp failed: [youtube:tab] YouTube said: The playlist does not exist.",
                "This playlist is private, or it was removed.",
            ),
        ] {
            assert_eq!(stopped_for(error), said, "{error}");
        }
        let other = stopped_for("yt-dlp failed: [generic] something new went wrong");
        assert_eq!(other, "something new went wrong");
        assert!(stopped_for("yt-dlp failed: [x] Login required").contains("signed in"));
    }
}
