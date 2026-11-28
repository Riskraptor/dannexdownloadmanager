//! What a subscription follows, read from an address without asking the network: Add URL offers
//! Subscribe for these, and the window takes any web address (one it can't tell is looked at by
//! the first check: a feed, else the video tools' list).

use serde::{Deserialize, Serialize};
use url::Url;

use super::model::Tabs;

/// What a subscription follows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// A YouTube channel: its page without a list (`https://www.youtube.com/@name`) and its id
    /// (`UC…`) once known, which its feeds are asked by.
    YoutubeChannel {
        page: String,
        #[serde(default)]
        channel_id: Option<String>,
    },
    /// A YouTube playlist (`list=`).
    YoutubePlaylist { list: String },
    /// A podcast, or any RSS or Atom feed of sound or video files.
    Feed { url: String },
    /// An Apple Podcasts page (`…/id123`), followed through the feed Apple names for it.
    ApplePodcast {
        page: String,
        id: String,
        #[serde(default)]
        feed: Option<String>,
    },
    /// A channel or playlist of another site, through the video tools.
    Site { url: String },
    /// A web address not told by its shape: its first check decides.
    Auto { url: String },
}

const YOUTUBE: [&str; 4] = [
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
];

/// Playlists that aren't anyone's to follow: Watch later, Liked, and YouTube's endless mixes.
fn followable_list(list: &str) -> bool {
    !list.is_empty()
        && !matches!(list, "WL" | "LL" | "LM")
        && !list.starts_with("RD")
        && list.len() <= 64
        && list
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A YouTube channel's id: `UC` and 22 characters.
pub fn is_channel_id(s: &str) -> bool {
    s.len() == 24
        && s.starts_with("UC")
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The address as a URL: `www.youtube.com/@x` is taken as `https://…`.
fn parse(input: &str) -> Option<Url> {
    let input = input.trim();
    let url = match Url::parse(input) {
        Ok(u) => u,
        Err(url::ParseError::RelativeUrlWithoutBase) if input.contains('.') => {
            Url::parse(&format!("https://{input}")).ok()?
        }
        Err(_) => return None,
    };
    matches!(url.scheme(), "http" | "https")
        .then_some(url)
        .filter(|u| u.host_str().is_some())
}

fn host_of(url: &Url) -> String {
    url.host_str().unwrap_or("").to_ascii_lowercase()
}

fn segments(url: &Url) -> Vec<String> {
    url.path_segments()
        .map(|s| s.filter(|s| !s.is_empty()).map(str::to_owned).collect())
        .unwrap_or_default()
}

fn query(url: &Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find(|(k, v)| k == key && !v.is_empty())
        .map(|(_, v)| v.into_owned())
}

/// What `input` follows, when its address says it: a YouTube channel or playlist, a feed, an
/// Apple Podcasts page, another site's channel or playlist. A single video, a file or a page
/// that says nothing of the kind: None. And the lists a YouTube channel's address names
/// (`…/shorts`), when it names one.
pub fn recognise(input: &str) -> Option<(Source, Option<Tabs>)> {
    let url = parse(input)?;
    let host = host_of(&url);
    let segs = segments(&url);
    let seg = |i: usize| segs.get(i).map(String::as_str);
    if YOUTUBE.contains(&host.as_str()) {
        if seg(0) == Some("feeds") {
            if let Some(id) = query(&url, "channel_id").filter(|c| is_channel_id(c)) {
                return Some((youtube_channel(&id, Some(id.clone())), None));
            }
            return query(&url, "playlist_id")
                .filter(|l| followable_list(l))
                .map(|list| (Source::YoutubePlaylist { list }, None));
        }
        // A playlist's page, or a video in one: the playlist.
        if let Some(list) = query(&url, "list").filter(|l| followable_list(l))
            && matches!(seg(0), Some("playlist" | "watch"))
        {
            return Some((Source::YoutubePlaylist { list }, None));
        }
        let (page, rest) = match (seg(0), seg(1)) {
            (Some(h), _) if h.starts_with('@') && h.len() > 1 => (vec![h.to_owned()], 1),
            (Some(k @ ("channel" | "c" | "user")), Some(n)) => {
                (vec![k.to_owned(), n.to_owned()], 2)
            }
            _ => return None,
        };
        let channel_id = (page[0] == "channel" && is_channel_id(&page[1])).then(|| page[1].clone());
        let tabs = match seg(rest) {
            None | Some("featured") => None,
            Some("videos") => Some(Tabs {
                videos: true,
                shorts: false,
                live: false,
            }),
            Some("shorts") => Some(Tabs {
                videos: false,
                shorts: true,
                live: false,
            }),
            Some("streams" | "live") => Some(Tabs {
                videos: false,
                shorts: false,
                live: true,
            }),
            // Its playlists, community page, a search: not a list of its videos.
            Some(_) => return None,
        };
        let page = format!("https://www.youtube.com/{}", page.join("/"));
        return Some((Source::YoutubeChannel { page, channel_id }, tabs));
    }
    if host == "podcasts.apple.com" || host == "itunes.apple.com" {
        let id = segs
            .iter()
            .rev()
            .find_map(|s| s.strip_prefix("id"))
            .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))?;
        if !segs.iter().any(|s| s == "podcast") {
            return None;
        }
        return Some((
            Source::ApplePodcast {
                page: url.to_string(),
                id: id.to_owned(),
                feed: None,
            },
            None,
        ));
    }
    if looks_like_feed(&url, &host, &segs) {
        return Some((
            Source::Feed {
                url: url.to_string(),
            },
            None,
        ));
    }
    let bare = host.strip_prefix("www.").unwrap_or(&host);
    let list = match bare {
        // A user's or channel's videos, a showcase; a number alone is one video.
        "vimeo.com" => match (seg(0), seg(1)) {
            (Some("channels" | "showcase" | "album" | "groups"), Some(_)) => true,
            (Some(u), _) => {
                !u.chars().all(|c| c.is_ascii_digit())
                    && !matches!(
                        u,
                        "watch" | "search" | "categories" | "features" | "upload" | "ondemand"
                    )
                    && segs.iter().skip(1).all(|s| s == "videos")
            }
            _ => false,
        },
        "soundcloud.com" | "m.soundcloud.com" => match segs.as_slice() {
            [u] => !matches!(u.as_str(), "discover" | "search" | "stream" | "upload"),
            [_, t] => matches!(t.as_str(), "tracks" | "albums" | "sets" | "reposts"),
            [_, s, _] => s == "sets",
            _ => false,
        },
        "dailymotion.com" => match segs.as_slice() {
            [u] => !matches!(u.as_str(), "video" | "search" | "library"),
            [p, _] => p == "playlist",
            _ => false,
        },
        "twitch.tv" => matches!(segs.as_slice(), [_, v] if v == "videos"),
        "rumble.com" => matches!(seg(0), Some("c" | "user")) && seg(1).is_some(),
        "odysee.com" => matches!(segs.as_slice(), [c] if c.starts_with('@')),
        "bitchute.com" => matches!(seg(0), Some("channel")) && seg(1).is_some(),
        h if h.ends_with(".bandcamp.com") => segs.is_empty() || matches!(seg(0), Some("music")),
        _ => false,
    };
    list.then(|| {
        (
            Source::Site {
                url: url.to_string(),
            },
            None,
        )
    })
}

/// A feed's address by its shape: a feed host (`feeds.…`), a path ending as a feed's
/// (`.xml`, `.rss`, `/feed`, `/rss`), or one of the podcast hosts' feed paths.
fn looks_like_feed(url: &Url, host: &str, segs: &[String]) -> bool {
    let path = url.path().to_ascii_lowercase();
    let last = segs
        .last()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    host.starts_with("feeds.")
        || host.starts_with("feed.")
        || host.starts_with("rss.")
        || [".xml", ".rss", ".atom", "/feed", "/rss", "/podcast.xml"]
            .iter()
            .any(|e| path.ends_with(e))
        || matches!(
            last.as_str(),
            "feed" | "rss" | "atom" | "podcast" | "itunes"
        )
        || segs
            .iter()
            .any(|s| matches!(s.to_ascii_lowercase().as_str(), "feed" | "feeds" | "rss"))
        || (host.ends_with("anchor.fm") && path.contains("/podcast/rss"))
        || query(url, "format").is_some_and(|f| f.eq_ignore_ascii_case("rss"))
}

fn youtube_channel(id: &str, channel_id: Option<String>) -> Source {
    Source::YoutubeChannel {
        page: format!("https://www.youtube.com/channel/{id}"),
        channel_id,
    }
}

/// YouTube's feed of a channel's lists `tabs` (by its id), each with its address: the whole
/// channel's uploads when every list is followed, else one feed per list (the channel's own
/// playlists of its videos, Shorts and live streams: `UULF`, `UUSH`, `UULV`).
pub fn youtube_feeds(channel_id: &str, tabs: Tabs) -> Vec<String> {
    let base = "https://www.youtube.com/feeds/videos.xml";
    if tabs.all() {
        return vec![format!("{base}?channel_id={channel_id}")];
    }
    let rest = channel_id.get(2..).unwrap_or(channel_id);
    [
        (tabs.videos, "UULF"),
        (tabs.shorts, "UUSH"),
        (tabs.live, "UULV"),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, prefix)| format!("{base}?playlist_id={prefix}{rest}"))
    .collect()
}

/// A YouTube channel's pages of lists `tabs`, for the video tools.
pub fn youtube_tabs(page: &str, tabs: Tabs) -> Vec<String> {
    let page = page.trim_end_matches('/');
    [
        (tabs.videos, "videos"),
        (tabs.shorts, "shorts"),
        (tabs.live, "streams"),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, tab)| format!("{page}/{tab}"))
    .collect()
}

impl Source {
    /// What makes two subscriptions follow the same thing (an archive kept for it).
    pub fn key(&self) -> String {
        match self {
            Source::YoutubeChannel {
                channel_id: Some(id),
                ..
            } => format!("youtube-channel:{id}"),
            Source::YoutubeChannel { page, .. } => {
                format!("youtube-channel:{}", page.to_ascii_lowercase())
            }
            Source::YoutubePlaylist { list } => format!("youtube-playlist:{list}"),
            Source::Feed { url } | Source::Auto { url } => format!("feed:{}", url.trim()),
            Source::ApplePodcast { id, .. } => format!("apple-podcast:{id}"),
            Source::Site { url } => format!("site:{}", url.trim()),
        }
    }

    /// The site's name as the window lists it.
    pub fn site(&self) -> String {
        match self {
            Source::YoutubeChannel { .. } | Source::YoutubePlaylist { .. } => "YouTube".into(),
            Source::Feed { .. } | Source::ApplePodcast { .. } => {
                // i18n: Subscriptions window, Site column: a podcast or another feed of files
                crate::i18n::t("Podcast").into()
            }
            Source::Site { url } | Source::Auto { url } => {
                let host = Url::parse(url).map(|u| host_of(&u)).unwrap_or_default();
                let bare = host.strip_prefix("www.").unwrap_or(&host);
                match bare {
                    "vimeo.com" => "Vimeo".into(),
                    "soundcloud.com" | "m.soundcloud.com" => "SoundCloud".into(),
                    "dailymotion.com" => "Dailymotion".into(),
                    "twitch.tv" => "Twitch".into(),
                    "rumble.com" => "Rumble".into(),
                    "odysee.com" => "Odysee".into(),
                    "bitchute.com" => "BitChute".into(),
                    h if h.ends_with(".bandcamp.com") => "Bandcamp".into(),
                    h => h.to_owned(),
                }
            }
        }
    }

    /// The server its checks go to, for the limit of checks at once per site.
    pub fn host(&self) -> String {
        let url = match self {
            Source::YoutubeChannel { .. } | Source::YoutubePlaylist { .. } => {
                return "youtube.com".into();
            }
            Source::ApplePodcast { feed: Some(f), .. } => f.as_str(),
            Source::ApplePodcast { page, .. } => page.as_str(),
            Source::Feed { url } | Source::Site { url } | Source::Auto { url } => url.as_str(),
        };
        Url::parse(url).map(|u| host_of(&u)).unwrap_or_default()
    }

    /// Its items are videos through the video tools (quality, sound only and subtitles apply),
    /// not a feed's files.
    pub fn videos(&self) -> bool {
        matches!(
            self,
            Source::YoutubeChannel { .. } | Source::YoutubePlaylist { .. } | Source::Site { .. }
        )
    }

    /// A YouTube channel (its lists can be chosen).
    pub fn is_channel(&self) -> bool {
        matches!(self, Source::YoutubeChannel { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(s: &str) -> Option<Source> {
        recognise(s).map(|(s, _)| s)
    }

    #[test]
    fn youtube_channels_and_playlists() {
        assert_eq!(
            src("https://www.youtube.com/@BlenderStudio"),
            Some(Source::YoutubeChannel {
                page: "https://www.youtube.com/@BlenderStudio".into(),
                channel_id: None
            })
        );
        let (s, tabs) = recognise("youtube.com/@BlenderStudio/shorts").unwrap();
        assert_eq!(
            s.key(),
            "youtube-channel:https://www.youtube.com/@blenderstudio"
        );
        assert_eq!(
            tabs,
            Some(Tabs {
                videos: false,
                shorts: true,
                live: false
            })
        );
        let id = "UCz75RVbH8q2jdeV5ng9uKRw";
        assert_eq!(
            src(&format!("https://m.youtube.com/channel/{id}/videos")),
            Some(Source::YoutubeChannel {
                page: format!("https://www.youtube.com/channel/{id}"),
                channel_id: Some(id.into())
            })
        );
        assert_eq!(
            src(&format!(
                "https://www.youtube.com/feeds/videos.xml?channel_id={id}"
            ))
            .unwrap()
            .key(),
            format!("youtube-channel:{id}")
        );
        assert!(src("https://www.youtube.com/c/Blender").is_some());
        assert!(src("https://www.youtube.com/user/BlenderFoundation/streams").is_some());
        assert_eq!(
            src("https://www.youtube.com/playlist?list=PLa1F2ddGya_-UvuAqHAksYnB0qL9yWDO6"),
            Some(Source::YoutubePlaylist {
                list: "PLa1F2ddGya_-UvuAqHAksYnB0qL9yWDO6".into()
            })
        );
        assert!(matches!(
            src("https://www.youtube.com/watch?v=abc&list=PLx1"),
            Some(Source::YoutubePlaylist { .. })
        ));
        // A video, a mix, Watch later, a channel's playlists page: nothing to follow.
        for s in [
            "https://www.youtube.com/watch?v=abc",
            "https://www.youtube.com/watch?v=abc&list=RDabc",
            "https://www.youtube.com/playlist?list=WL",
            "https://www.youtube.com/@x/playlists",
            "https://youtu.be/abc",
            "https://www.youtube.com/",
        ] {
            assert_eq!(src(s), None, "{s}");
        }
    }

    #[test]
    fn podcasts_feeds_and_other_sites() {
        assert_eq!(
            src("https://podcasts.apple.com/us/podcast/houston-we-have-a-podcast/id1078631358"),
            Some(Source::ApplePodcast {
                page:
                    "https://podcasts.apple.com/us/podcast/houston-we-have-a-podcast/id1078631358"
                        .into(),
                id: "1078631358".into(),
                feed: None
            })
        );
        for f in [
            "https://feeds.megaphone.fm/abc",
            "https://www.nasa.gov/feeds/podcasts/curious-universe",
            "https://example.org/podcast.xml",
            "https://example.org/blog/feed",
            "https://anchor.fm/s/1234/podcast/rss",
            "https://example.org/show?format=rss",
        ] {
            assert!(matches!(src(f), Some(Source::Feed { .. })), "{f}");
        }
        for s in [
            "https://vimeo.com/blenderanimationstudio",
            "https://vimeo.com/channels/staffpicks",
            "https://soundcloud.com/nasa",
            "https://soundcloud.com/nasa/sets/x",
            "https://www.dailymotion.com/nasa",
            "https://www.twitch.tv/nasa/videos",
            "https://artist.bandcamp.com/",
        ] {
            assert!(matches!(src(s), Some(Source::Site { .. })), "{s}");
        }
        for s in [
            "https://vimeo.com/123456",
            "https://soundcloud.com/nasa/one-track",
            "https://www.dailymotion.com/video/x8",
            "https://example.org/file.zip",
            "https://example.org/",
            "ftp://example.org/feed.xml",
            "not an address",
        ] {
            assert_eq!(src(s), None, "{s}");
        }
        assert_eq!(src("https://vimeo.com/x").unwrap().site(), "Vimeo");
        assert_eq!(
            src("https://feeds.example.org/x").unwrap().host(),
            "feeds.example.org"
        );
    }

    #[test]
    fn a_channels_feeds_and_pages_by_list() {
        let id = "UCz75RVbH8q2jdeV5ng9uKRw";
        let all = Tabs {
            videos: true,
            shorts: true,
            live: true,
        };
        assert_eq!(
            youtube_feeds(id, all),
            [format!(
                "https://www.youtube.com/feeds/videos.xml?channel_id={id}"
            )]
        );
        let two = Tabs {
            videos: true,
            shorts: false,
            live: true,
        };
        assert_eq!(
            youtube_feeds(id, two),
            [
                "https://www.youtube.com/feeds/videos.xml?playlist_id=UULFz75RVbH8q2jdeV5ng9uKRw",
                "https://www.youtube.com/feeds/videos.xml?playlist_id=UULVz75RVbH8q2jdeV5ng9uKRw"
            ]
        );
        assert_eq!(
            youtube_tabs("https://www.youtube.com/@x/", two),
            [
                "https://www.youtube.com/@x/videos",
                "https://www.youtube.com/@x/streams"
            ]
        );
    }
}
