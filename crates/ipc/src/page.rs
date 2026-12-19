//! What a page's own data says about its video, handed over with a click: the streams a social
//! site's API answers name (read in the page on the sites [`sites`] lists, [`PageStream`]), and
//! what a YouTube watch page knows as it plays ([`YouTubeFacts`]). Both stay in memory: never
//! written to the list, nor logged (their `Debug` hides what could sign someone in).

use serde::{Deserialize, Serialize};

/// A site whose own API answers the extension reads for the streams they name: the page's hosts
/// (each with its subdomains), the answers read (regular expressions over their addresses), and
/// the hosts a stream named there may be on (regular expressions over the stream's address).
/// Only JSON, only these answers, only on these sites, and only what the page itself asked for;
/// the extension sends what it found only with a click.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct PageDataSite {
    pub name: String,
    pub hosts: Vec<String>,
    pub answers: Vec<String>,
    pub media: Vec<String>,
}

/// The sites whose answers are read, DDM's own list (the native host hands it to the extension
/// with Options' rules, while the browser's downloads are taken).
pub fn sites() -> Vec<PageDataSite> {
    let site = |name: &str, hosts: &[&str], answers: &[&str], media: &[&str]| PageDataSite {
        name: name.to_owned(),
        hosts: hosts.iter().map(|s| s.to_string()).collect(),
        answers: answers.iter().map(|s| s.to_string()).collect(),
        media: media.iter().map(|s| s.to_string()).collect(),
    };
    vec![
        site(
            "facebook",
            &["facebook.com"],
            &[r"^https://(www|web|m)\.facebook\.com/api/graphql/?(\?|$)"],
            &[r"^https://[^/?#]+\.fbcdn\.net/"],
        ),
        site(
            "instagram",
            &["instagram.com"],
            &[
                r"^https://www\.instagram\.com/(api/graphql|graphql/query)/?(\?|$)",
                r"^https://(www|i)\.instagram\.com/api/v1/(media|feed|clips|discover)/",
            ],
            &[r"^https://[^/?#]+\.(cdninstagram\.com|fbcdn\.net)/"],
        ),
        site(
            "tiktok",
            &["tiktok.com"],
            &[r"^https://(www|m)\.tiktok\.com/api/"],
            &[
                r"^https://[^/?#]+\.(tiktokcdn(-[a-z]+)?\.com|tiktokv\.(com|us|eu)|tiktok\.com|ibytedtos\.com|byteoversea\.com)/",
            ],
        ),
        site(
            "x",
            &["x.com", "twitter.com"],
            &[
                r"^https://(x|twitter)\.com/i/api/graphql/",
                r"^https://api\.(x|twitter)\.com/graphql/",
            ],
            &[r"^https://video\.twimg\.com/"],
        ),
        site(
            "soundcloud",
            &["soundcloud.com"],
            &[r"^https://api-v2\.soundcloud\.com/"],
            &[r"^https://[^/?#]+\.sndcdn\.com/"],
        ),
        site(
            "vimeo",
            &["vimeo.com"],
            &[
                r"^https://player\.vimeo\.com/video/\d+/config(\?|$)",
                r"^https://vimeo\.com/api/",
            ],
            &[r"^https://[^/?#]+\.(vimeocdn\.com|akamaized\.net)/"],
        ),
    ]
}

/// The lab server's pages (`crates/labserver`, on this computer), read as a listed site's are:
/// the extension's tests only (the native host adds it when `MDM_PAGE_DATA_LAB` is set).
pub fn lab_site() -> PageDataSite {
    PageDataSite {
        name: "lab".into(),
        hosts: vec!["127.0.0.1".into()],
        answers: vec![r"^http://127\.0\.0\.1(:\d+)?/page-data/api/".into()],
        media: vec![r"^http://127\.0\.0\.1(:\d+)?/".into()],
    }
}

/// A stream the page's own data named for the video clicked
/// ([`Command::page_streams`](crate::Command::page_streams)): a file (`kind` `file`), an HLS
/// playlist (`hls`) or a DASH manifest (`dash`); a manifest the page's data held whole
/// (Facebook's) has an address of the page's that names it, its text under that address in
/// `Command::manifests`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct PageStream {
    pub url: String,
    pub kind: String,
    /// Which video of the page's data it is (the data's id for it): a video's qualities share
    /// one.
    pub video: Option<String>,
    /// A file of sound only.
    pub audio: bool,
    pub mime: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Bits per second.
    pub bitrate: Option<u64>,
    /// Bytes.
    pub size: Option<u64>,
    /// Seconds.
    pub duration: Option<f64>,
    pub title: Option<String>,
    pub thumbnail: Option<String>,
}

/// The most streams taken from one click, and the longest title.
pub const PAGE_STREAMS_MAX: usize = 32;
const TITLE_MAX: usize = 300;

impl PageStream {
    /// Of the streams the extension sent, those that may be taken: a web address of a kind
    /// known, its title cut short, [`PAGE_STREAMS_MAX`] at most, each address once.
    pub fn checked(list: Vec<PageStream>) -> Vec<PageStream> {
        let mut out: Vec<PageStream> = Vec::new();
        for mut s in list {
            let rest = s
                .url
                .strip_prefix("https://")
                .or_else(|| s.url.strip_prefix("http://"))
                .unwrap_or("");
            let web = !rest.is_empty()
                && !rest.starts_with(['/', '?', '#'])
                && !s.url.bytes().any(|b| b <= b' ' || b == 0x7f);
            let kind = matches!(s.kind.as_str(), "file" | "hls" | "dash");
            if !web || !kind || s.url.len() > 8192 || out.iter().any(|o| o.url == s.url) {
                continue;
            }
            s.title = s
                .title
                .map(|t| t.trim().chars().take(TITLE_MAX).collect::<String>())
                .filter(|t| !t.is_empty() && !t.contains(['\r', '\n', '\0']));
            s.thumbnail = s
                .thumbnail
                .filter(|t| t.starts_with("https://") && t.len() <= 8192);
            s.mime = s
                .mime
                .filter(|m| m.len() <= 100 && !m.contains(['\r', '\n']));
            s.video = s
                .video
                .filter(|v| v.len() <= 100 && !v.contains(['\r', '\n']));
            s.duration = s.duration.filter(|d| d.is_finite() && *d > 0.0);
            if out.len() < PAGE_STREAMS_MAX {
                out.push(s);
            }
        }
        out
    }
}

/// What a YouTube watch page knew as it played video `video`
/// ([`Command::youtube`](crate::Command::youtube)), for DDM's look-up of it through the video
/// helper's YouTube arguments: the page's visitor data, whether it is signed in, the InnerTube
/// client it plays as (`WEB`, `MWEB`, ...), the proof-of-origin tokens its own requests carried,
/// its player script's version, and whether it is offered only through YouTube's own streaming
/// protocol (SABR).
#[derive(Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct YouTubeFacts {
    pub video: String,
    pub visitor_data: Option<String>,
    pub signed_in: Option<bool>,
    pub client: Option<String>,
    pub tokens: Vec<PoToken>,
    pub player: Option<PlayerScript>,
    pub sabr: bool,
    /// The address the page's player asked for its captions at, as it asked: a machine
    /// translation is asked for at the same one (`mdm_tools::resolve`).
    pub captions: Option<String>,
}

/// A proof-of-origin token a YouTube page's request carried, for what (`gvs`: its media
/// requests', `player`: its player request's, `subs`: its subtitles').
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct PoToken {
    pub context: String,
    pub token: String,
}

/// The YouTube player script a page runs: its signature timestamp and its version (the hash in
/// its address); the video helper's `player_js_version` (`STS@HASH`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct PlayerScript {
    pub sts: u32,
    pub hash: String,
}

impl std::fmt::Debug for YouTubeFacts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("YouTubeFacts")
            .field("video", &self.video)
            .field(
                "visitor_data",
                &self.visitor_data.as_ref().map(|_| "(hidden)"),
            )
            .field("signed_in", &self.signed_in)
            .field("client", &self.client)
            .field("tokens", &self.tokens)
            .field("player", &self.player)
            .field("sabr", &self.sabr)
            .field("captions", &self.captions.as_ref().map(|_| "(hidden)"))
            .finish()
    }
}

impl std::fmt::Debug for PoToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: (hidden)", self.context)
    }
}

/// The longest token and visitor data taken.
const TOKEN_MAX: usize = 4096;

/// Text made only of `allowed` bytes (and letters and digits), 1 to `max` long: what may go into
/// the video helper's arguments as it is.
fn plain(s: &str, max: usize, allowed: &[u8]) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || allowed.contains(&b))
}

/// Whether `address` is YouTube's captions of `video`, written as a browser writes an address.
fn captions_of(address: &str, video: &str) -> bool {
    let Some(query) = [
        "https://www.youtube.com/api/timedtext?",
        "https://m.youtube.com/api/timedtext?",
        "https://music.youtube.com/api/timedtext?",
        "https://www.youtube-nocookie.com/api/timedtext?",
    ]
    .iter()
    .find_map(|s| address.strip_prefix(s)) else {
        return false;
    };
    plain(query, 2 * TOKEN_MAX, b"-_=%.&,+~*'()!$@:/?")
        && query
            .split('&')
            .any(|p| p.strip_prefix("v=").is_some_and(|v| v == video))
}

impl YouTubeFacts {
    /// What may be taken of what the extension sent: a video id of YouTube's form, and each
    /// value only when made of the characters its kind has (base64url, `%`-escaped), the rest
    /// dropped. None without a video id.
    pub fn checked(self) -> Option<YouTubeFacts> {
        if !plain(&self.video, 16, b"-_") || self.video.len() != 11 {
            return None;
        }
        let token = |s: &str| plain(s, TOKEN_MAX, b"-_=%.");
        let mut tokens: Vec<PoToken> = Vec::new();
        for t in self.tokens {
            let known = matches!(t.context.as_str(), "gvs" | "player" | "subs");
            if known && token(&t.token) && !tokens.iter().any(|o| o.context == t.context) {
                tokens.push(t);
            }
        }
        let captions = self.captions.filter(|c| captions_of(c, &self.video));
        Some(YouTubeFacts {
            captions,
            visitor_data: self.visitor_data.filter(|v| token(v)),
            client: self
                .client
                .filter(|c| plain(c, 40, b"_"))
                .map(|c| c.to_ascii_uppercase()),
            tokens,
            player: self
                .player
                .filter(|p| (10_000..100_000).contains(&p.sts) && plain(&p.hash, 16, b"")),
            ..self
        })
    }

    /// The video helper's name for the client the page plays as (`WEB` is `web`), when it has one that
    /// takes the page's tokens.
    pub fn ytdlp_client(&self) -> Option<&'static str> {
        match self.client.as_deref()? {
            "WEB" => Some("web"),
            "MWEB" => Some("mweb"),
            "WEB_REMIX" => Some("web_music"),
            "WEB_EMBEDDED_PLAYER" => Some("web_embedded"),
            "WEB_CREATOR" => Some("web_creator"),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(url: &str, kind: &str) -> PageStream {
        PageStream {
            url: url.into(),
            kind: kind.into(),
            ..Default::default()
        }
    }

    #[test]
    fn the_sites_list_is_well_formed() {
        let sites = sites();
        let names: Vec<&str> = sites.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "facebook",
                "instagram",
                "tiktok",
                "x",
                "soundcloud",
                "vimeo"
            ]
        );
        for s in &sites {
            assert!(!s.hosts.is_empty() && !s.answers.is_empty() && !s.media.is_empty());
            for h in &s.hosts {
                assert_eq!(h, &h.to_ascii_lowercase());
                assert!(!h.contains('/') && h.contains('.'), "{h}");
            }
            // Anchored to an https address's start: never a pattern that matches anywhere.
            for p in s.answers.iter().chain(&s.media) {
                assert!(p.starts_with(r"^https://"), "{p}");
            }
        }
    }

    #[test]
    fn only_web_addresses_of_known_kinds_each_once() {
        let mut long = stream("https://cdn.example/v.mp4", "file");
        long.title = Some(format!("  {}  ", "t".repeat(400)));
        long.thumbnail = Some("http://insecure.example/t.jpg".into());
        long.duration = Some(f64::NAN);
        long.mime = Some("video/mp4\r\nX: y".into());
        let list = vec![
            long,
            stream("https://cdn.example/v.mp4", "file"),
            stream("https://cdn.example/m.mpd", "dash"),
            stream("https://cdn.example/p.m3u8", "hls"),
            stream("https://cdn.example/x", "torrent"),
            stream("javascript:alert(1)", "file"),
            stream("https:///nohost", "file"),
            stream("https://cdn.example/a b", "file"),
            stream("ftp://cdn.example/v.mp4", "file"),
        ];
        let got = PageStream::checked(list);
        let urls: Vec<&str> = got.iter().map(|s| s.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://cdn.example/v.mp4",
                "https://cdn.example/m.mpd",
                "https://cdn.example/p.m3u8"
            ]
        );
        let first = &got[0];
        assert_eq!(first.title.as_ref().map(|t| t.chars().count()), Some(300));
        assert_eq!(first.thumbnail, None);
        assert_eq!(first.duration, None);
        assert_eq!(first.mime, None);
    }

    #[test]
    fn at_most_so_many_streams() {
        let list = (0..100)
            .map(|i| stream(&format!("https://cdn.example/{i}.mp4"), "file"))
            .collect();
        assert_eq!(PageStream::checked(list).len(), PAGE_STREAMS_MAX);
    }

    fn token(context: &str, token: &str) -> PoToken {
        PoToken {
            context: context.into(),
            token: token.into(),
        }
    }

    fn facts() -> YouTubeFacts {
        YouTubeFacts {
            video: "aqz-KE-bpKQ".into(),
            visitor_data: Some("CgtWaXNpdG9y%3D%3D".into()),
            signed_in: Some(false),
            client: Some("web".into()),
            tokens: vec![
                token("gvs", "Mn-_="),
                token("gvs", "second"),
                token("other", "x"),
                token("subs", "bad token"),
            ],
            player: Some(PlayerScript {
                sts: 20412,
                hash: "0004de42".into(),
            }),
            sabr: true,
            captions: Some(CAPTIONS.into()),
        }
    }

    const CAPTIONS: &str = "https://www.youtube.com/api/timedtext?v=aqz-KE-bpKQ&sparams=ip%2Cv&signature=A1.B2&lang=en&pot=MnSubs%3D";

    #[test]
    fn youtube_facts_keep_only_what_fits() {
        let f = facts().checked().unwrap();
        assert_eq!(f.client.as_deref(), Some("WEB"));
        assert_eq!(f.ytdlp_client(), Some("web"));
        assert_eq!(f.tokens, [token("gvs", "Mn-_=")]);
        assert!(f.player.is_some() && f.sabr && f.visitor_data.is_some());
        assert_eq!(f.captions.as_deref(), Some(CAPTIONS));

        let mut bad = facts();
        bad.visitor_data = Some("a;b".into());
        bad.client = Some("WEB REMIX".into());
        bad.player = Some(PlayerScript {
            sts: 5,
            hash: "0004de42".into(),
        });
        let f = bad.checked().unwrap();
        assert_eq!((f.visitor_data, f.client, f.player), (None, None, None));

        // Captions of that video only, on YouTube, with nothing an address doesn't have.
        for address in [
            CAPTIONS.replace("v=aqz-KE-bpKQ", "v=another0000"),
            CAPTIONS.replace("www.youtube.com", "youtube.evil.example"),
            CAPTIONS.replace("https:", "http:"),
            format!("{CAPTIONS}\r\nX: y"),
            format!("{CAPTIONS}&x={}", "y".repeat(9000)),
        ] {
            let mut f = facts();
            f.captions = Some(address.clone());
            assert_eq!(f.checked().unwrap().captions, None, "{address}");
        }

        for video in ["", "short", "aqz-KE-bpKQ0", "aqz KE-bpKQ"] {
            let mut f = facts();
            f.video = video.into();
            assert!(f.checked().is_none(), "{video}");
        }
    }

    #[test]
    fn debug_never_shows_a_token_or_the_visitor_data() {
        let shown = format!("{:?}", facts());
        assert!(!shown.contains("Mn-_=") && !shown.contains("CgtWaXNpdG9y"));
        assert!(!shown.contains("MnSubs") && shown.contains("captions: Some(\"(hidden)\")"));
        assert!(shown.contains("aqz-KE-bpKQ") && shown.contains("gvs: (hidden)"));
    }

    #[test]
    fn the_extension_s_spelling_reads() {
        let f: YouTubeFacts = serde_json::from_str(
            r#"{"video":"aqz-KE-bpKQ","visitorData":"v","signedIn":false,"client":"WEB",
                "tokens":[{"context":"gvs","token":"t"}],"player":{"sts":20412,"hash":"ab12cd34"},
                "sabr":true,"unknown":1}"#,
        )
        .unwrap();
        assert_eq!(f.visitor_data.as_deref(), Some("v"));
        assert_eq!(f.signed_in, Some(false));
        assert!(f.sabr);
    }
}
