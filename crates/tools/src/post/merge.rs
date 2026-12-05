//! What both helpers found in a post, put together: gallery-dl's photos in the post's order,
//! yt-dlp's videos where gallery-dl had them (yt-dlp downloads a video best: its qualities, its
//! sound joined to its picture), each item once.

use super::*;

/// The post's items from gallery-dl's list (`files`, in the post's order) and yt-dlp's videos
/// (`videos`):
/// - yt-dlp found as many videos as gallery-dl: each of gallery-dl's takes yt-dlp's place, in
///   the post's order;
/// - yt-dlp found others: gallery-dl's photos (and sounds), then yt-dlp's videos (gallery-dl's own videos
///   left out: yt-dlp's are the same ones, downloaded better);
/// - yt-dlp found none: gallery-dl's list as it is (a video it reads as a file downloads as one,
///   a `ytdl:` one is looked up by yt-dlp when it downloads).
///
/// When yt-dlp found videos, gallery-dl's sounds are left out: they are those videos' own sound
/// (Facebook lists a video's picture and its sound as two files), which yt-dlp joins to the
/// picture. An address listed twice is taken once.
pub fn merge(files: Vec<Item>, videos: Vec<Item>) -> Vec<Item> {
    let files: Vec<Item> = if videos.is_empty() {
        files
    } else {
        files
            .into_iter()
            .filter(|f| f.kind != Kind::Audio)
            .collect()
    };
    let gallery_videos = files.iter().filter(|i| i.kind == Kind::Video).count();
    let mut out: Vec<Item> = if videos.is_empty() {
        files
    } else if gallery_videos == videos.len() {
        let mut theirs = videos.into_iter();
        files
            .into_iter()
            .map(|f| match f.kind {
                Kind::Video => {
                    let mut v = theirs.next().expect("as many as counted");
                    // A thumbnail gallery-dl had, when yt-dlp gave none.
                    if v.thumbnail.is_none() {
                        v.thumbnail = f.thumbnail;
                    }
                    v
                }
                Kind::Photo | Kind::Audio => f,
            })
            .collect()
    } else {
        files
            .into_iter()
            .filter(|f| f.kind != Kind::Video)
            .chain(videos)
            .collect()
    };
    let mut seen = std::collections::HashSet::new();
    out.retain(|i| seen.insert(i.url.clone()));
    out
}
