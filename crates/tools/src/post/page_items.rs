//! The videos a post's page named in its own data (the site's API answers the extension read:
//! `Command::page_streams`), as a post's items: what the post shows when neither helper found a
//! video in it.

use mdm_ipc::page::PageStream;

use super::*;

/// The post's videos from the streams its page named: each video's best file with sound and
/// picture (the largest picture, then the highest rate), downloaded as a file with the page as
/// its Referer. Streams (HLS, DASH) and files of sound only are left out: yt-dlp reads those
/// from the page, and a file is what downloads at once.
pub fn page_items(streams: &[PageStream], page: &str) -> Vec<Item> {
    let mut best: Vec<&PageStream> = Vec::new();
    for s in streams.iter().filter(|s| s.kind == "file" && !s.audio) {
        let same = |o: &&PageStream| o.video.is_some() && o.video == s.video;
        match best.iter_mut().find(|o| same(o)) {
            Some(o) if rank(s) > rank(o) => *o = s,
            Some(_) => {}
            None => best.push(s),
        }
    }
    best.into_iter()
        .map(|s| Item {
            kind: Kind::Video,
            how: How::File,
            url: s.url.clone(),
            headers: vec![("Referer".to_owned(), page.to_owned())],
            ext: ext_of(s),
            title: s.title.clone().unwrap_or_default(),
            size: s.size,
            approx: false,
            duration: s.duration,
            thumbnail: s.thumbnail.clone(),
        })
        .collect()
}

/// Which of a video's files is better: the larger picture, then the higher rate.
fn rank(s: &PageStream) -> (u64, u64) {
    let pixels = u64::from(s.width.unwrap_or(0)) * u64::from(s.height.unwrap_or(0));
    let pixels = if pixels == 0 {
        u64::from(s.height.unwrap_or(0))
    } else {
        pixels
    };
    (pixels, s.bitrate.unwrap_or(0))
}

/// A file's type: its MIME type's (`video/mp4`), else its address's ending, else `mp4`.
fn ext_of(s: &PageStream) -> String {
    let from_mime = s
        .mime
        .as_deref()
        .and_then(|m| m.split(';').next())
        .and_then(|m| m.trim().strip_prefix("video/"))
        .map(|t| if t == "quicktime" { "mov" } else { t });
    let from_path = url::Url::parse(&s.url).ok().and_then(|u| {
        let last = u.path_segments()?.next_back()?.to_owned();
        let (_, ext) = last.rsplit_once('.')?;
        (ext.len() <= 4 && ext.chars().all(|c| c.is_ascii_alphanumeric()))
            .then(|| ext.to_ascii_lowercase())
    });
    from_mime
        .map(str::to_owned)
        .or(from_path)
        .filter(|e| matches!(e.as_str(), "mp4" | "webm" | "mov" | "m4v" | "mkv"))
        .unwrap_or_else(|| "mp4".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(url: &str, video: &str, height: u32) -> PageStream {
        PageStream {
            url: url.into(),
            kind: "file".into(),
            video: Some(video.into()),
            height: Some(height),
            ..Default::default()
        }
    }

    #[test]
    fn each_video_s_best_file_as_an_item() {
        let page = "https://social.example/post/1";
        let mut sound = file("https://cdn.example/a.m4a", "1", 0);
        sound.audio = true;
        let mut webm = file("https://cdn.example/c.webm?x=1", "2", 720);
        webm.title = Some("Second".into());
        webm.duration = Some(12.5);
        let streams = [
            file("https://cdn.example/a360.mp4", "1", 360),
            file("https://cdn.example/a720.mp4", "1", 720),
            sound,
            PageStream {
                url: "https://cdn.example/a.mpd".into(),
                kind: "dash".into(),
                video: Some("1".into()),
                ..Default::default()
            },
            webm,
        ];
        let items = page_items(&streams, page);
        let urls: Vec<&str> = items.iter().map(|i| i.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://cdn.example/a720.mp4",
                "https://cdn.example/c.webm?x=1"
            ]
        );
        assert!(
            items
                .iter()
                .all(|i| i.kind == Kind::Video && i.how == How::File)
        );
        assert_eq!(items[0].header("referer"), Some(page));
        assert_eq!(
            (items[0].ext.as_str(), items[1].ext.as_str()),
            ("mp4", "webm")
        );
        assert_eq!(
            (items[1].title.as_str(), items[1].duration),
            ("Second", Some(12.5))
        );
    }

    #[test]
    fn files_of_no_video_stay_apart_and_odd_types_download_as_mp4() {
        let mut one = file("https://cdn.example/x", "", 0);
        one.video = None;
        one.mime = Some("video/quicktime".into());
        let mut two = file("https://cdn.example/y.php", "", 0);
        two.video = None;
        let items = page_items(&[one, two], "https://social.example/");
        assert_eq!(items.len(), 2);
        assert_eq!(
            (items[0].ext.as_str(), items[1].ext.as_str()),
            ("mov", "mp4")
        );
    }
}
