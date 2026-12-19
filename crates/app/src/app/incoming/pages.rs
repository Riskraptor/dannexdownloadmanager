//! Addresses handed over that are pages of videos: one video's, a playlist's, a channel's.

use mdm_ipc as ipc;

/// Whether `url`, handed over by the browser, the command line or a second launch (`cmd`), opens
/// Download video: the page of a video, or of a list of them. Not the browser's own download (a
/// file), a form's, nor one that asks nothing (`/n`) or only queues (`/a`): those take the
/// address as it is, as any.
pub(super) fn videos_go(url: &url::Url, cmd: &ipc::Command) -> bool {
    !cmd.silent
        && !cmd.later
        && !cmd.browser_waits
        && cmd.post.is_none()
        && (mdm_tools::pages::is_video_page(url) || mdm_tools::lists::is_list_page(url))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A link to a playlist, a channel or a video (right-click → Download with DDM) is a page
    /// of videos, never a file named after it; the browser's own downloads and the ones that ask
    /// nothing stay as they were.
    #[test]
    fn a_link_to_a_playlist_or_a_channel_opens_its_videos() {
        let asked = ipc::Command {
            referer: Some("https://forum.example/topic".into()),
            ..Default::default()
        };
        for page in [
            "https://www.youtube.com/playlist?list=PL6n9fhu94yhUbctIoxoVTrklN3LMwTCmd",
            "https://www.youtube.com/@NASA",
            "https://www.youtube.com/@NASA/playlists",
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=PL6n9fhu94yhUbctIoxoVTrklN3LMwTCmd",
            "https://vimeo.com/showcase/123",
        ] {
            let url = url::Url::parse(page).unwrap();
            assert!(videos_go(&url, &asked), "{page}");
            let silent = ipc::Command {
                silent: true,
                ..asked.clone()
            };
            let own = ipc::Command {
                browser_waits: true,
                ..asked.clone()
            };
            assert!(!videos_go(&url, &silent) && !videos_go(&url, &own));
        }
        for file in [
            "https://files.example/film.mp4",
            "https://www.youtube.com/about",
        ] {
            assert!(
                !videos_go(&url::Url::parse(file).unwrap(), &asked),
                "{file}"
            );
        }
    }
}
