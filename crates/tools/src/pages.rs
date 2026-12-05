//! Addresses of pages that hold a video, not of files: Add URL hands these to the video window
//! (yt-dlp) instead of downloading the page itself. Only addresses whose shape says "one video"
//! are listed — a channel, a search or a home page is left alone. Any other address that turns
//! out to be a web page is offered to the video window after the probe (Add URL).

use reqwest::Url;

/// Whether `url` is a video's page on a site yt-dlp reads (YouTube, Vimeo, Dailymotion, Twitch,
/// TikTok, X, Instagram, Facebook, Reddit, Bilibili, Rumble; for sound: YouTube Music, SoundCloud,
/// Bandcamp, Mixcloud, Audiomack, Boomplay). Spotify, Apple Music, Deezer and Tidal are not here:
/// their music is copy-protected (DRM), which no tool may save.
pub fn is_video_page(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    let host = host
        .strip_prefix("www.")
        .or_else(|| host.strip_prefix("m."))
        .unwrap_or(&host);
    let path = url.path();
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let query = |k: &str| url.query_pairs().any(|(key, v)| key == k && !v.is_empty());
    match host {
        "youtube.com" | "music.youtube.com" | "youtube-nocookie.com" => {
            (path == "/watch" && query("v"))
                // A playlist's own page: the video window lists its videos (#69, #338).
                || (path == "/playlist" && query("list"))
                || matches!(segs.as_slice(), ["shorts" | "live" | "embed" | "v", _, ..])
        }
        "youtu.be" => segs.len() == 1,
        "vimeo.com" => segs.iter().any(|s| s.chars().all(|c| c.is_ascii_digit())),
        "player.vimeo.com" => matches!(segs.as_slice(), ["video", _, ..]),
        "dailymotion.com" => matches!(segs.as_slice(), ["video", _, ..]),
        "geo.dailymotion.com" => segs.first() == Some(&"player") && query("video"),
        "dai.ly" => segs.len() == 1,
        "twitch.tv" => matches!(segs.as_slice(), ["videos", _] | [_, "clip", _]),
        "clips.twitch.tv" => segs.len() == 1,
        "tiktok.com" => matches!(segs.as_slice(), [_, "video", _]),
        "x.com" | "twitter.com" => matches!(segs.as_slice(), [_, "status", _, ..]),
        "instagram.com" => matches!(segs.as_slice(), ["reel" | "reels" | "p" | "tv", _, ..]),
        "facebook.com" => {
            (path == "/watch" || path == "/watch/") && query("v")
                || matches!(segs.as_slice(), [_, "videos", ..] | ["reel", _, ..])
        }
        "fb.watch" => segs.len() == 1,
        "reddit.com" | "old.reddit.com" => matches!(segs.as_slice(), ["r", _, "comments", _, ..]),
        "v.redd.it" => segs.len() == 1,
        // A track, or a set (an album or a playlist): /<artist>/<track>, /<artist>/sets/<set>.
        "soundcloud.com" => {
            segs.len() == 2 && !matches!(segs[0], "discover" | "search" | "you" | "stream")
                || matches!(segs.as_slice(), [_, "sets", _])
        }
        "mixcloud.com" => segs.len() == 2 && !matches!(segs[0], "discover" | "search"),
        "audiomack.com" => matches!(segs.as_slice(), [_, "song" | "album" | "playlist", _]),
        "boomplay.com" => matches!(
            segs.as_slice(),
            [
                "songs" | "albums" | "playlists" | "episode" | "podcasts" | "video",
                _,
                ..
            ]
        ),
        h if h.ends_with(".bandcamp.com") => matches!(segs.as_slice(), ["track" | "album", _]),
        "bilibili.com" => matches!(segs.as_slice(), ["video", _, ..]),
        "rumble.com" => segs
            .first()
            .is_some_and(|s| s.starts_with('v') && s.contains('-')),
        _ => false,
    }
}

/// The address to give yt-dlp for a video page: Dailymotion's embedded player
/// (`geo.dailymotion.com/player/<player>.html?video=<id>`, what a site embedding it shows) becomes
/// the video's own page, which is the one that always lists its formats (#359). Any other address
/// as it is.
pub fn video_address(page: &str) -> String {
    let id = Url::parse(page).ok().and_then(|url| {
        let player = url
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case("geo.dailymotion.com"))
            && url.path().starts_with("/player");
        player
            .then(|| {
                url.query_pairs()
                    .find(|(k, _)| k == "video")
                    .map(|(_, v)| v.into_owned())
            })
            .flatten()
    });
    match id {
        Some(id) if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()) => {
            format!("https://www.dailymotion.com/video/{id}")
        }
        _ => page.to_owned(),
    }
}

/// Whether `url` is an image gallery's page on a site gallery-dl reads (#58): a Wikimedia
/// Commons category, a Flickr album or photographer, a DeviantArt or ArtStation gallery, an
/// Imgur album, a Pixiv artist or work, a Pinterest board, a Danbooru or Gelbooru search, a
/// Tumblr blog, a Bluesky profile. A picture's own address (a file) is not one. gallery-dl reads
/// many more; this list is what Add URL sends to its window without asking it first.
pub fn is_gallery_page(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let segs: Vec<&str> = url.path().split('/').filter(|s| !s.is_empty()).collect();
    // A file's own address is downloaded as a file.
    if segs.last().is_some_and(|s| {
        let s = s.to_ascii_lowercase();
        [
            ".jpg", ".jpeg", ".png", ".gif", ".webp", ".avif", ".bmp", ".tif", ".tiff", ".svg",
        ]
        .iter()
        .any(|e| s.ends_with(e))
    }) {
        return false;
    }
    let query = |k: &str| url.query_pairs().any(|(key, v)| key == k && !v.is_empty());
    match host {
        "commons.wikimedia.org" => {
            matches!(segs.as_slice(), ["wiki", p] if p.starts_with("Category:"))
        }
        "flickr.com" => matches!(segs.as_slice(), ["photos", _, ..]),
        "deviantart.com" => matches!(segs.as_slice(), [_, "gallery", ..]),
        h if h.ends_with(".deviantart.com") => true,
        "artstation.com" => matches!(segs.as_slice(), [_] | ["artwork", _]),
        "imgur.com" => matches!(segs.as_slice(), ["a" | "gallery", _]),
        "pixiv.net" => matches!(
            segs.as_slice(),
            ["users", _, ..] | ["artworks", _] | [_, "users" | "artworks", _, ..]
        ),
        // A board (`/user/board/`) or a pin (`/pin/id/`).
        "pinterest.com" => segs.len() == 2,
        "danbooru.donmai.us" | "safebooru.donmai.us" => {
            matches!(segs.as_slice(), ["posts"]) && query("tags")
        }
        "gelbooru.com" => query("tags"),
        h if h.ends_with(".tumblr.com") => true,
        "bsky.app" => matches!(segs.as_slice(), ["profile", _, ..]),
        _ => false,
    }
}

/// Whether `url` is a post on a social site, which may hold several photos and videos at once:
/// a Facebook post, photo, album, video or reel (and the `facebook.com/share/…` links its app
/// hands out), an Instagram post, carousel or reel, a post on X, a TikTok video or photo
/// slideshow, a Reddit post or gallery, a Pinterest pin, a Threads post, a Tumblr post, a Bluesky
/// post, a YouTube community post. DDM looks such an address up for every photo and video in it
/// (`crate::post`) before it chooses the window: one video goes to Download video, one photo to
/// Download File Info, several to the post's own list. Checked before [`is_video_page`] and
/// [`is_gallery_page`], which some of these addresses also are.
pub fn is_post_page(url: &Url) -> bool {
    let Some((host, segs)) = social(url) else {
        return false;
    };
    let path = url.path();
    let query = |k: &str| url.query_pairs().any(|(key, v)| key == k && !v.is_empty());
    let numeric = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    match host.as_str() {
        "facebook.com" => {
            matches!(
                segs.as_slice(),
                ["share", _, ..]
                    | [_, "posts" | "videos" | "photos", _, ..]
                    | ["reel" | "videos", _, ..]
                    | ["groups", _, "posts" | "permalink", _, ..]
                    | ["media", "set", ..]
            ) || ((path == "/watch" || path == "/watch/") && query("v"))
                || (matches!(segs.as_slice(), ["photo" | "photo.php"])
                    && (query("fbid") || query("set")))
                || (matches!(segs.as_slice(), ["permalink.php" | "story.php"])
                    && query("story_fbid"))
        }
        "fb.watch" => segs.len() == 1,
        "instagram.com" => matches!(
            segs.as_slice(),
            ["p" | "reel" | "reels" | "tv", _, ..] | [_, "p" | "reel", _, ..]
        ),
        "x.com" | "twitter.com" => matches!(segs.as_slice(), [_, "status", id, ..] if numeric(id)),
        "tiktok.com" => matches!(segs.as_slice(), [_, "video" | "photo", _]),
        "vm.tiktok.com" | "vt.tiktok.com" => segs.len() == 1,
        "reddit.com" => matches!(
            segs.as_slice(),
            ["r" | "user" | "u", _, "comments", _, ..]
                | ["r", _, "s", _]
                | ["gallery" | "comments", _, ..]
        ),
        "redd.it" => segs.len() == 1,
        h if h == "pinterest.com"
            || h.starts_with("pinterest.")
            || h.ends_with(".pinterest.com") =>
        {
            matches!(segs.as_slice(), ["pin", _, ..])
        }
        "pin.it" => segs.len() == 1,
        "threads.net" | "threads.com" => {
            matches!(segs.as_slice(), [user, "post", _, ..] if user.starts_with('@'))
        }
        "tumblr.com" => matches!(segs.as_slice(), [_, id, ..] if numeric(id)),
        h if h.ends_with(".tumblr.com") => matches!(segs.as_slice(), ["post", _, ..]),
        "bsky.app" => matches!(segs.as_slice(), ["profile", _, "post", _]),
        "youtube.com" => matches!(segs.as_slice(), ["post", _]),
        _ => false,
    }
}

/// A post's address that is always one video, nothing else (a Facebook video or reel, an
/// Instagram reel, a TikTok video): Download video takes it at once, as any video's page, with no
/// look for photos first. A share link isn't one: where it leads is known only once followed.
pub fn is_one_video_post(url: &Url) -> bool {
    let Some((host, segs)) = social(url) else {
        return false;
    };
    let path = url.path();
    match host.as_str() {
        "facebook.com" => {
            matches!(
                segs.as_slice(),
                [_, "videos", _, ..] | ["reel" | "videos", _, ..]
            ) || ((path == "/watch" || path == "/watch/")
                && url.query_pairs().any(|(k, v)| k == "v" && !v.is_empty()))
        }
        "fb.watch" => segs.len() == 1,
        "instagram.com" => matches!(
            segs.as_slice(),
            ["reel" | "reels" | "tv", _, ..] | [_, "reel", _, ..]
        ),
        "tiktok.com" => matches!(segs.as_slice(), [_, "video", _]),
        _ => false,
    }
}

/// A web address's host without the prefixes social sites put before it (`www.`, `m.`,
/// `mobile.`, `web.`, `mbasic.`, `old.`, `new.`), lowercase, and its path's parts.
fn social(url: &Url) -> Option<(String, Vec<&str>)> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    let host = ["www.", "m.", "mobile.", "web.", "mbasic.", "old.", "new."]
        .iter()
        .find_map(|p| host.strip_prefix(p))
        .unwrap_or(&host)
        .to_owned();
    let segs = url.path().split('/').filter(|s| !s.is_empty()).collect();
    Some((host, segs))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(s: &str) -> bool {
        is_video_page(&s.parse().unwrap())
    }

    fn post(s: &str) -> bool {
        is_post_page(&s.parse().unwrap())
    }

    /// What phones' share sheets and browsers' address bars give for a post, on each site.
    #[test]
    fn posts_are_recognised() {
        for yes in [
            "https://www.facebook.com/share/p/1AbCdEfGhI/",
            "https://www.facebook.com/share/v/1AbCdEfGhI/",
            "https://www.facebook.com/share/r/1AbCdEfGhI/",
            "https://m.facebook.com/share/1AbCdEfGhI/",
            "https://www.facebook.com/NASA/posts/pfbid02abc",
            "https://www.facebook.com/NASA/videos/1234567890/",
            "https://www.facebook.com/NASA/photos/a.123/456/",
            "https://www.facebook.com/reel/1234567890",
            "https://www.facebook.com/watch/?v=1234567890",
            "https://www.facebook.com/photo/?fbid=123&set=a.456",
            "https://www.facebook.com/photo.php?fbid=123",
            "https://www.facebook.com/permalink.php?story_fbid=1&id=2",
            "https://www.facebook.com/groups/123/posts/456/",
            "https://www.facebook.com/media/set/?set=a.123",
            "https://fb.watch/abcDEF/",
            "https://www.instagram.com/p/DAbc123xyz/?igsh=abc",
            "https://www.instagram.com/reel/DAbc123xyz/",
            "https://www.instagram.com/nasa/p/DAbc123xyz/",
            "https://x.com/NASA/status/1800000000000000000?s=46",
            "https://twitter.com/NASA/status/1800000000000000000/photo/1",
            "https://mobile.twitter.com/NASA/status/1800000000000000000",
            "https://www.tiktok.com/@nasa/video/7300000000000000000",
            "https://www.tiktok.com/@nasa/photo/7300000000000000000",
            "https://vm.tiktok.com/ZMabc123/",
            "https://www.reddit.com/r/space/comments/abc123/a_title/",
            "https://old.reddit.com/r/space/comments/abc123/",
            "https://www.reddit.com/r/space/s/AbCdEf",
            "https://www.reddit.com/gallery/abc123",
            "https://redd.it/abc123",
            "https://www.pinterest.com/pin/123456789/",
            "https://uk.pinterest.com/pin/123456789/",
            "https://www.pinterest.co.uk/pin/123456789/",
            "https://pin.it/abc123",
            "https://www.threads.net/@nasa/post/C1abc",
            "https://www.threads.com/@nasa/post/C1abc",
            "https://www.tumblr.com/nasa/123456789/a-slug",
            "https://nasa.tumblr.com/post/123456789/a-slug",
            "https://bsky.app/profile/nasa.gov/post/3kabc",
            "https://www.youtube.com/post/UgkxAbC",
        ] {
            assert!(post(yes), "{yes}");
        }
        for no in [
            "https://www.facebook.com/",
            "https://www.facebook.com/NASA",
            "https://www.facebook.com/watch/",
            "https://www.instagram.com/nasa/",
            "https://x.com/NASA",
            "https://x.com/NASA/status/notanumber",
            "https://www.tiktok.com/@nasa",
            "https://www.reddit.com/r/space/",
            "https://www.pinterest.com/nasa/space-board/",
            "https://www.threads.net/@nasa",
            "https://www.tumblr.com/nasa",
            "https://bsky.app/profile/nasa.gov",
            "https://www.youtube.com/watch?v=abc",
            "https://www.youtube.com/shorts/abcDEF12345",
            "https://example.com/p/abc",
            "ftp://x.com/a/status/1",
        ] {
            assert!(!post(no), "{no}");
        }
    }

    /// A video, a reel: Download video at once; a post that may hold photos, a share link: looked
    /// up first.
    #[test]
    fn posts_that_are_one_video() {
        let one = |s: &str| is_one_video_post(&s.parse().unwrap());
        for yes in [
            "https://www.facebook.com/NASA/videos/1234567890/",
            "https://www.facebook.com/reel/1234567890",
            "https://m.facebook.com/watch/?v=1234567890",
            "https://fb.watch/abcDEF/",
            "https://www.instagram.com/reel/DAbc123xyz/",
            "https://www.instagram.com/nasa/reel/DAbc123xyz/",
            "https://www.tiktok.com/@nasa/video/7300000000000000000",
        ] {
            assert!(one(yes), "{yes}");
            assert!(post(yes), "{yes}");
        }
        for no in [
            "https://www.facebook.com/share/v/1AbCdEfGhI/",
            "https://www.facebook.com/NASA/posts/pfbid02abc",
            "https://www.instagram.com/p/DAbc123xyz/",
            "https://x.com/NASA/status/1800000000000000000",
            "https://www.tiktok.com/@nasa/photo/7300000000000000000",
            "https://vm.tiktok.com/ZMabc123/",
            "https://www.youtube.com/watch?v=abc",
        ] {
            assert!(!one(no), "{no}");
        }
    }

    fn gallery(s: &str) -> bool {
        is_gallery_page(&s.parse().unwrap())
    }

    #[test]
    fn gallery_pages_are_recognised() {
        assert!(gallery(
            "https://commons.wikimedia.org/wiki/Category:Featured_pictures_of_birds"
        ));
        assert!(gallery(
            "https://www.flickr.com/photos/nasawebbtelescope/albums/72177720313923911"
        ));
        assert!(gallery("https://www.flickr.com/photos/nasawebbtelescope/"));
        assert!(gallery("https://www.deviantart.com/someone/gallery"));
        assert!(gallery("https://imgur.com/a/abc123"));
        assert!(gallery("https://www.pixiv.net/en/users/123456"));
        assert!(gallery("https://danbooru.donmai.us/posts?tags=landscape"));
        assert!(gallery("https://bsky.app/profile/nasa.gov"));
        // A page that's no gallery, a picture's own address, a video page.
        assert!(!gallery("https://commons.wikimedia.org/wiki/Main_Page"));
        assert!(!gallery(
            "https://upload.wikimedia.org/wikipedia/commons/9/9d/Rhea.jpg"
        ));
        assert!(!gallery(
            "https://www.flickr.com/photos/x/123/in/album/a.JPG"
        ));
        assert!(!gallery("https://www.youtube.com/watch?v=Tg6byXUo8RU"));
        assert!(!gallery("ftp://commons.wikimedia.org/wiki/Category:Birds"));
    }

    #[test]
    fn video_pages_are_recognised() {
        // Reported 2026-10-29: a watch page from a mix (list=RD…, start_radio) — one video.
        assert!(page(
            "https://www.youtube.com/watch?v=Tg6byXUo8RU&list=RDTg6byXUo8RU&start_radio=1"
        ));
        assert!(page("https://youtube.com/watch?v=Tg6byXUo8RU"));
        assert!(page("https://m.youtube.com/watch?v=Tg6byXUo8RU&t=42s"));
        assert!(page("https://music.youtube.com/watch?v=Tg6byXUo8RU"));
        assert!(page("https://www.youtube.com/shorts/abcDEF12345"));
        assert!(page("https://youtu.be/Tg6byXUo8RU?si=x"));
        assert!(page("https://vimeo.com/76979871"));
        assert!(page("https://www.dailymotion.com/video/x8abcd"));
        assert!(page(
            "https://geo.dailymotion.com/player/x19jsm.html?video=k4lGbCpdJJFSQgMvE8W"
        ));
        assert!(page("https://www.youtube.com/playlist?list=PLS37ZBSRa46"));
        assert!(page("https://www.twitch.tv/videos/123456"));
        assert!(page(
            "https://www.tiktok.com/@someone/video/7300000000000000000"
        ));
        assert!(page("https://x.com/someone/status/1800000000000000000"));
        assert!(page("https://www.instagram.com/reel/Cabc123/"));
        assert!(page(
            "https://www.reddit.com/r/videos/comments/abc123/title/"
        ));
        assert!(page("https://soundcloud.com/artist/track"));
        assert!(page("https://soundcloud.com/artist/sets/album"));
        assert!(page("https://music.youtube.com/playlist?list=OLAK5uy_abc"));
        assert!(page("https://artist.bandcamp.com/track/song"));
        assert!(page("https://artist.bandcamp.com/album/record"));
        assert!(page("https://www.mixcloud.com/someone/a-show/"));
        assert!(page("https://audiomack.com/artist/song/title"));
        assert!(page("https://www.boomplay.com/songs/123456"));
        assert!(page("https://www.boomplay.com/albums/123456?from=home"));
    }

    #[test]
    fn dailymotions_player_becomes_the_videos_own_page() {
        assert_eq!(
            video_address(
                "https://geo.dailymotion.com/player/x19jsm.html?video=k4lGbCpdJJFSQgMvE8W"
            ),
            "https://www.dailymotion.com/video/k4lGbCpdJJFSQgMvE8W"
        );
        for same in [
            "https://geo.dailymotion.com/player/x19jsm.html",
            "https://geo.dailymotion.com/player/x19jsm.html?video=a/b",
            "https://www.dailymotion.com/video/x8abcd",
            "https://www.youtube.com/watch?v=x",
            "not an address",
        ] {
            assert_eq!(video_address(same), same);
        }
    }

    #[test]
    fn other_pages_and_files_are_not() {
        assert!(!page("https://www.youtube.com/"));
        assert!(!page("https://www.youtube.com/watch"));
        assert!(!page("https://www.youtube.com/@channel/videos"));
        assert!(!page("https://www.youtube.com/results?search_query=x"));
        assert!(!page("https://www.youtube.com/playlist"));
        assert!(!page("https://geo.dailymotion.com/player/x19jsm.html"));
        assert!(!page("https://vimeo.com/channels/staffpicks"));
        assert!(!page("https://example.com/video.mp4"));
        assert!(!page("https://x.com/someone"));
        assert!(!page("https://soundcloud.com/discover/sets"));
        assert!(!page("https://artist.bandcamp.com/"));
        assert!(!page("https://www.boomplay.com/"));
        assert!(!page(
            "https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC"
        ));
        assert!(!page("ftp://youtube.com/watch?v=x"));
    }
}
