//! Why a video's download failed, for the person: the app says it in their language
//! (`Progress::failure`), while the English words, with the details, go to the download's log.

/// Why a video's download failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The network stayed down longer than DDM waits for it ([`crate::pieces::PATIENCE`]); every
    /// piece is kept.
    Network,
    /// A server kept answering with an error (its status, when it gave one).
    Server(Option<u16>),
    /// The stream's addresses expired, and the page it came from is gone (it answered this
    /// status: a page that works once, a removed video); every piece is kept.
    PageGone(Option<u16>),
    /// The stream's addresses expired, and new ones couldn't be had (no page to ask); every piece
    /// is kept.
    Expired,
    /// The disk refused (full, removed, no permission).
    Disk,
    /// A live broadcast couldn't be recorded at all: it wasn't reached, or broke off each time.
    Broadcast,
    /// ffmpeg couldn't join the picture and the sound, or convert the sound.
    Merge,
    /// The stream's key was refused to DDM (its server wants what only the browser's page has),
    /// even after a fresh list.
    KeyRefused,
    /// Only the subtitles were wanted, and none came: the video has none in those languages, or
    /// its site refused them.
    NoSubtitles,
    /// yt-dlp's own error (its words).
    Tool(String),
}

/// The HTTP status yt-dlp's or DDM's words name (`HTTP Error 404`, `answered 404`).
fn status_in(lower: &str) -> Option<u16> {
    for mark in ["http error ", "answered ", "status "] {
        let mut from = 0;
        while let Some(at) = lower[from..].find(mark) {
            let rest = &lower[from + at + mark.len()..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if digits.len() == 3
                && let Ok(n) = digits.parse()
            {
                return Some(n);
            }
            from += at + mark.len();
        }
    }
    None
}

/// What failed, from a failure's English words (yt-dlp's, or the engine's and the pieces').
pub fn failure_of(text: &str) -> Failure {
    let lower = text.to_ascii_lowercase();
    let status = status_in(&lower);
    if lower.starts_with("no subtitles came") {
        return Failure::NoSubtitles;
    }
    // The page (or the stream asked for again from it) is gone: 404, 410.
    if (lower.contains("unable to download webpage")
        || lower.contains("the page answered")
        || lower.contains("[generic]")
        || lower.contains("page is gone"))
        && matches!(status, Some(404 | 410))
    {
        return Failure::PageGone(status);
    }
    if lower.contains("no network for")
        || lower.contains("network failed")
        || lower.contains("error sending request")
        || lower.contains("can't connect")
        || lower.contains("connection dropped")
        || crate::servers::cut_off(&lower)
    {
        return Failure::Network;
    }
    if lower.contains("key was refused") || lower.starts_with("the key:") {
        return Failure::KeyRefused;
    }
    if lower.contains("the stream's addresses expired") {
        return Failure::Expired;
    }
    if lower.contains("cannot join the pieces")
        || lower.contains("can't be saved")
        || lower.contains("pieces' folder")
        || lower.contains("no space")
        || lower.contains("disk is full")
    {
        return Failure::Disk;
    }
    // ffmpeg downloading a stream for yt-dlp, not joining one: what it said is why.
    if lower.contains("ffmpeg exited with code") {
        if status.is_some() {
            return Failure::Server(status);
        }
        if super::on_air::passing(&lower) {
            return Failure::Network;
        }
    }
    if lower.contains("ffmpeg")
        || lower.contains("postprocessing")
        || lower.contains("merg")
        || lower.contains("couldn't be joined")
        || lower.contains("sound couldn't be converted")
        || lower.contains("helper that joins")
        || lower.contains("helper that converts")
    {
        return Failure::Merge;
    }
    if (lower.contains("the server answered") || lower.contains("the piece:"))
        && !lower.starts_with("yt-dlp")
    {
        return Failure::Server(status);
    }
    Failure::Tool(text.to_owned())
}

/// What failed of a live broadcast's recording: nothing was there to be joined or converted yet,
/// and nothing is kept that Resume would go on from.
pub(super) fn failure_of_recording(text: &str) -> Failure {
    match failure_of(text) {
        Failure::Merge | Failure::Network | Failure::Server(None) => Failure::Broadcast,
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_are_told_apart_by_their_words() {
        assert_eq!(
            failure_of(
                "yt-dlp failed: [generic] Unable to download webpage: HTTP Error 404: Not Found (caused by <HTTPError 404: Not Found>)"
            ),
            Failure::PageGone(Some(404))
        );
        assert_eq!(
            failure_of("the stream's addresses expired: the page answered 410"),
            Failure::PageGone(Some(410))
        );
        assert_eq!(
            failure_of("piece 201: error sending request (no network for 30 minutes)"),
            Failure::Network
        );
        assert_eq!(
            failure_of(
                "yt-dlp failed: [download] Got error: 1048576 bytes read, 9437184 more expected. Giving up after 10 retries"
            ),
            Failure::Network
        );
        assert_eq!(
            failure_of("piece 3: the piece: the server answered 503"),
            Failure::Server(Some(503))
        );
        assert_eq!(
            failure_of(
                "yt-dlp failed: Postprocessing: Error opening output files: Invalid argument"
            ),
            Failure::Merge
        );
        assert_eq!(
            failure_of("the stream's addresses expired, and there is no page to ask"),
            Failure::Expired
        );
        // A stream ffmpeg downloaded: not "couldn't be joined".
        let refused =
            "yt-dlp failed: ffmpeg exited with code 8 (HTTP error 503 Service Unavailable)";
        assert_eq!(failure_of(refused), Failure::Server(Some(503)));
        assert_eq!(failure_of_recording(refused), Failure::Server(Some(503)));
        let silent = "yt-dlp failed: ffmpeg exited with code 4294967158 (Error opening input: Error number -138 occurred)";
        assert_eq!(failure_of(silent), Failure::Network);
        for e in [silent, "yt-dlp failed: ffmpeg exited with code 1"] {
            assert_eq!(failure_of_recording(e), Failure::Broadcast, "{e}");
        }
        assert!(matches!(
            failure_of("yt-dlp failed: Something new"),
            Failure::Tool(_)
        ));
    }
}
