//! Lists of videos by their address, without asking the network: the playlist a video is being
//! played from, a channel and the pages of its lists, and what makes two addresses the same
//! video (so one downloaded already isn't again).

use reqwest::Url;

/// `url`'s host without the prefixes sites put before it, lowercase, and its path's parts.
fn place(url: &Url) -> Option<(String, Vec<&str>)> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    let host = ["www.", "m.", "music."]
        .iter()
        .find_map(|p| host.strip_prefix(p))
        .unwrap_or(&host)
        .to_owned();
    let segs = url.path().split('/').filter(|s| !s.is_empty()).collect();
    Some((host, segs))
}

fn query(url: &Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find(|(k, v)| k == key && !v.is_empty())
        .map(|(_, v)| v.into_owned())
}

/// A YouTube list's id that has a page anyone can list: not one YouTube makes as it plays (a
/// mix, `RD…`; the queue, `TLPQ…`), nor a person's own Watch later (`WL`) and liked ones.
fn own_page(list: &str) -> bool {
    (10..=64).contains(&list.len())
        && list
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        && !["RD", "TLPQ", "TLGG", "UL"]
            .iter()
            .any(|p| list.starts_with(p))
}

/// The page of the whole playlist a video's address says it is played from
/// (`watch?v=…&list=…`, `youtu.be/…?list=…`). None: it names none, or one with no page.
pub fn playlist_of(url: &Url) -> Option<String> {
    let (host, segs) = place(url)?;
    let video = match host.as_str() {
        "youtube.com" => segs == ["watch"] && query(url, "v").is_some(),
        "youtu.be" => segs.len() == 1,
        _ => false,
    };
    let list = query(url, "list").filter(|l| video && own_page(l))?;
    Some(format!("https://www.youtube.com/playlist?list={list}"))
}

/// A channel with lists of its own: its page, and the one its address names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channel {
    /// `https://www.youtube.com/@name`, no list after it.
    pub page: String,
    pub tab: Tab,
}

/// Which of a channel's lists an address names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tab {
    /// Its videos (its home page too).
    #[default]
    Videos,
    Shorts,
    Streams,
    /// Its playlists (its podcasts are playlists too).
    Playlists,
}

impl Channel {
    /// The page that lists its videos, of the kind its address names.
    pub fn videos(&self) -> String {
        let tab = match self.tab {
            Tab::Shorts => "shorts",
            Tab::Streams => "streams",
            Tab::Videos | Tab::Playlists => "videos",
        };
        format!("{}/{tab}", self.page)
    }

    /// The page that lists its playlists.
    pub fn playlists(&self) -> String {
        format!("{}/playlists", self.page)
    }
}

/// The channel `url` is a page of: its home, videos, Shorts, live streams, playlists or
/// podcasts. None: not a channel's, or another of its pages (its posts, a search in it).
pub fn channel(url: &Url) -> Option<Channel> {
    let (host, segs) = place(url)?;
    if host != "youtube.com" {
        return None;
    }
    let (page, rest) = match segs.as_slice() {
        [h, rest @ ..] if h.starts_with('@') && h.len() > 1 => ((*h).to_owned(), rest),
        [k @ ("channel" | "c" | "user"), n, rest @ ..] => (format!("{k}/{n}"), rest),
        _ => return None,
    };
    let tab = match rest {
        [] | ["featured" | "videos"] => Tab::Videos,
        ["shorts"] => Tab::Shorts,
        ["streams" | "live"] => Tab::Streams,
        ["playlists" | "podcasts"] => Tab::Playlists,
        _ => return None,
    };
    Some(Channel {
        page: format!("https://www.youtube.com/{page}"),
        tab,
    })
}

/// Whether `url` is a page that lists videos, by its shape: a playlist, an album, a channel.
/// Download video lists it; it is never a file to download.
pub fn is_list_page(url: &Url) -> bool {
    if channel(url).is_some() {
        return true;
    }
    let Some((host, segs)) = place(url) else {
        return false;
    };
    let number = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    match host.as_str() {
        "youtube.com" => segs == ["playlist"] && query(url, "list").is_some(),
        "vimeo.com" => match segs.as_slice() {
            // A showcase or channel, not a video in it (`/channels/<name>/<number>`).
            ["showcase" | "album" | "channels" | "groups", _] => true,
            ["showcase" | "album" | "channels" | "groups", _, "videos"] => true,
            [user, "videos"] => !number(user),
            _ => false,
        },
        "dailymotion.com" => matches!(segs.as_slice(), ["playlist", _]),
        "soundcloud.com" => matches!(segs.as_slice(), [_, "sets", _] | [_, "tracks" | "albums"]),
        "twitch.tv" => matches!(segs.as_slice(), [who, "videos"] if *who != "videos"),
        h if h.ends_with(".bandcamp.com") => matches!(segs.as_slice(), ["album", _]),
        _ => false,
    }
}

/// Whether `url` is the page of one video on a site whose such pages are always a video's: what
/// a page's links are told apart by (a post on a social site may have none, a song has none).
/// Not a list's page, nor a page of the site's other kinds.
pub fn is_one_video(url: &Url) -> bool {
    let Some((host, segs)) = place(url) else {
        return false;
    };
    let sure = match host.as_str() {
        "instagram.com" => matches!(segs.as_slice(), ["reel" | "reels" | "tv", ..]),
        "boomplay.com" => matches!(segs.as_slice(), ["video", ..]),
        "youtube.com"
        | "youtube-nocookie.com"
        | "youtu.be"
        | "vimeo.com"
        | "player.vimeo.com"
        | "dailymotion.com"
        | "geo.dailymotion.com"
        | "dai.ly"
        | "twitch.tv"
        | "clips.twitch.tv"
        | "tiktok.com"
        | "facebook.com"
        | "fb.watch"
        | "v.redd.it"
        | "bilibili.com"
        | "rumble.com" => true,
        _ => false,
    };
    sure && crate::pages::is_video_page(url) && !is_list_page(url)
}

/// What makes two addresses the same video: YouTube's id, whichever way its address is written;
/// else the address, without its fragment.
pub fn video_key(page: &str) -> String {
    let Ok(mut url) = Url::parse(page.trim()) else {
        return page.trim().to_owned();
    };
    let id = place(&url).and_then(|(host, segs)| match (host.as_str(), segs.as_slice()) {
        ("youtube.com" | "youtube-nocookie.com", ["watch"]) => query(&url, "v"),
        ("youtube.com" | "youtube-nocookie.com", ["shorts" | "live" | "embed" | "v", id, ..])
        | ("youtu.be", [id]) => Some((*id).to_owned()),
        _ => None,
    });
    match id {
        Some(id) => format!("youtube:{id}"),
        None => {
            url.set_fragment(None);
            url.into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        s.parse().unwrap()
    }

    #[test]
    fn the_playlist_a_video_is_played_from() {
        let whole = |s: &str| playlist_of(&u(s));
        let list = "https://www.youtube.com/playlist?list=PL6n9fhu94yhUbctIoxoVTrklN3LMwTCmd";
        for s in [
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=PL6n9fhu94yhUbctIoxoVTrklN3LMwTCmd",
            "https://m.youtube.com/watch?list=PL6n9fhu94yhUbctIoxoVTrklN3LMwTCmd&v=aqz-KE-bpKQ&index=2",
            "https://youtu.be/aqz-KE-bpKQ?list=PL6n9fhu94yhUbctIoxoVTrklN3LMwTCmd&si=x",
        ] {
            assert_eq!(whole(s).as_deref(), Some(list), "{s}");
        }
        for s in [
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ",
            // A mix and the queue: YouTube makes them as it plays.
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=RDaqz-KE-bpKQ&start_radio=1",
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=TLPQMjAyNjEyMTk",
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=a%2Fb",
            "https://www.youtube.com/playlist?list=PL6n9fhu94yhUbctIoxoVTrklN3LMwTCmd",
            "https://video.example/watch?v=1&list=PL6n9fhu94yhUbctIoxoVTrklN3LMwTCmd",
        ] {
            assert_eq!(whole(s), None, "{s}");
        }
    }

    #[test]
    fn a_channel_and_its_lists() {
        for (s, page, tab) in [
            ("https://www.youtube.com/@NASA", "@NASA", Tab::Videos),
            ("https://youtube.com/@NASA/featured", "@NASA", Tab::Videos),
            ("https://m.youtube.com/@NASA/videos", "@NASA", Tab::Videos),
            ("https://www.youtube.com/@NASA/shorts", "@NASA", Tab::Shorts),
            (
                "https://www.youtube.com/@NASA/streams",
                "@NASA",
                Tab::Streams,
            ),
            (
                "https://www.youtube.com/@NASA/playlists?view=1",
                "@NASA",
                Tab::Playlists,
            ),
            (
                "https://www.youtube.com/@NASA/podcasts",
                "@NASA",
                Tab::Playlists,
            ),
            (
                "https://www.youtube.com/c/Blender/videos",
                "c/Blender",
                Tab::Videos,
            ),
            (
                "https://www.youtube.com/user/NASAtelevision",
                "user/NASAtelevision",
                Tab::Videos,
            ),
        ] {
            let c = channel(&u(s)).unwrap_or_else(|| panic!("{s}"));
            assert_eq!(c.page, format!("https://www.youtube.com/{page}"), "{s}");
            assert_eq!(c.tab, tab, "{s}");
            assert!(is_list_page(&u(s)), "{s}");
        }
        let c = channel(&u("https://www.youtube.com/@NASA/shorts")).unwrap();
        assert_eq!(c.videos(), "https://www.youtube.com/@NASA/shorts");
        assert_eq!(c.playlists(), "https://www.youtube.com/@NASA/playlists");
        for s in [
            "https://www.youtube.com/",
            "https://www.youtube.com/@NASA/community",
            "https://www.youtube.com/@NASA/search?query=moon",
            "https://www.youtube.com/feed/subscriptions",
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ",
            "https://video.example/@NASA",
        ] {
            assert_eq!(channel(&u(s)), None, "{s}");
            assert!(!is_list_page(&u(s)), "{s}");
        }
    }

    #[test]
    fn pages_of_one_video() {
        for s in [
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=PL6n9fhu94yhUbctIoxoVTrklN3LMwTCmd",
            "https://www.youtube.com/shorts/aqz-KE-bpKQ",
            "https://youtu.be/aqz-KE-bpKQ",
            "https://vimeo.com/1084537",
            "https://vimeo.com/channels/staffpicks/1084537",
            "https://www.dailymotion.com/video/x6abcd",
            "https://www.instagram.com/reel/abc/",
        ] {
            assert!(is_one_video(&u(s)), "{s}");
        }
        for s in [
            "https://www.youtube.com/playlist?list=PL6n9fhu94yhUbctIoxoVTrklN3LMwTCmd",
            "https://www.youtube.com/@NASA/videos",
            "https://www.youtube.com/feed/history",
            "https://vimeo.com/showcase/1234567",
            "https://vimeo.com/features",
            // A post may hold no video; a song has none.
            "https://x.com/nasa/status/1",
            "https://www.instagram.com/p/abc/",
            "https://soundcloud.com/artist/track",
            "https://files.example/film.mp4",
        ] {
            assert!(!is_one_video(&u(s)), "{s}");
        }
    }

    #[test]
    fn pages_that_list_videos() {
        for s in [
            "https://www.youtube.com/playlist?list=PL6n9fhu94yhUbctIoxoVTrklN3LMwTCmd",
            "https://music.youtube.com/playlist?list=OLAK5uy_abc",
            "https://vimeo.com/showcase/1234567",
            "https://vimeo.com/channels/staffpicks",
            "https://vimeo.com/blender/videos",
            "https://www.dailymotion.com/playlist/x6abcd",
            "https://soundcloud.com/artist/sets/album",
            "https://www.twitch.tv/someone/videos",
            "https://artist.bandcamp.com/album/record",
        ] {
            assert!(is_list_page(&u(s)), "{s}");
        }
        for s in [
            "https://vimeo.com/76979871",
            "https://vimeo.com/channels/staffpicks/76979871",
            "https://www.twitch.tv/videos/123456",
            "https://www.youtube.com/playlist",
            "https://soundcloud.com/artist/track",
            "https://example.com/playlist.zip",
        ] {
            assert!(!is_list_page(&u(s)), "{s}");
        }
    }

    #[test]
    fn one_video_whatever_its_address() {
        for s in [
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ",
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=PLx&index=3",
            "https://youtu.be/aqz-KE-bpKQ?t=3",
            "https://www.youtube.com/shorts/aqz-KE-bpKQ",
        ] {
            assert_eq!(video_key(s), "youtube:aqz-KE-bpKQ", "{s}");
        }
        assert_eq!(
            video_key("https://vimeo.com/76979871#t=3s"),
            "https://vimeo.com/76979871"
        );
        assert_eq!(video_key(" not an address "), "not an address");
    }
}
