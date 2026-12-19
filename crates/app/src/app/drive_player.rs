//! Google Drive's own player in the browser (#34): which file of Drive's it plays, for the download
//! button over it to take the file as it was uploaded, not the player's smaller copies.

use super::*;

/// The Google Drive file whose player the browser's video button was clicked over (#34): the
/// page itself when it is a Drive file's (`video_page`), or, when the button sent the player's
/// own stream (on Google's hosts), the page it came from (`referer`). In a shared folder the page
/// is the folder's: the player's address, or its stream's, then says which file it plays. None
/// for any other video.
pub(super) fn drive_file_behind_player(cmd: &ipc::Command) -> Option<String> {
    use mdm_engine::sites::gdrive;
    let file = |u: &url::Url| gdrive::parse(u).is_some_and(|l| l.kind == gdrive::Kind::File);
    let page = url::Url::parse(cmd.video_page.as_deref()?).ok()?;
    if file(&page) {
        return cmd.video_page.clone();
    }
    if !googles(&page) {
        return None;
    }
    let from = cmd
        .referer
        .as_deref()
        .and_then(|r| url::Url::parse(r).ok())
        .filter(googles);
    if from.as_ref().is_some_and(file) {
        return cmd.referer.clone();
    }
    // The name a player's address and a stream's give the file they play.
    let played = |u: &url::Url| {
        let (_, id) = u
            .query_pairs()
            .find(|(k, v)| matches!(&**k, "docid" | "driveid") && !v.is_empty())?;
        let mut page = url::Url::parse("https://drive.google.com/file/d/").ok()?;
        page.path_segments_mut()
            .ok()?
            .pop_if_empty()
            .extend([&*id, "view"]);
        // The key a file shared before 2021 needs, when the player was given it.
        let key = u.query_pairs().find(|(k, _)| k == "resourcekey");
        if let Some((k, v)) = key {
            page.query_pairs_mut().append_pair(&k, &v);
        }
        file(&page).then(|| page.into())
    };
    played(&page).or_else(|| from.as_ref().and_then(played))
}

/// An address on Google's own hosts (Drive's, its player's and its streams').
fn googles(u: &url::Url) -> bool {
    u.host_str().is_some_and(|h| {
        let h = h.to_ascii_lowercase();
        [
            ".google.com",
            ".googleapis.com",
            ".googlevideo.com",
            ".googleusercontent.com",
        ]
        .iter()
        .any(|d| h.ends_with(d))
    })
}
