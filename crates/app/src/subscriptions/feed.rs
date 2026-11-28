//! Reading a podcast's or a channel's feed: RSS 2.0 (and RDF), Atom, the iTunes podcast tags
//! (episode, season, length, a feed that moved), Media RSS, and YouTube's own feeds. Each item
//! with a sound or video file (an enclosure) is an episode to download as a file; an item whose
//! link is a video's page is a video; anything else (a blog post) is no item.
//!
//! roxmltree refuses DTDs (no entity expansion) and its node count is capped: a hostile feed
//! can't blow up.

use url::Url;

use super::model::{Kind, Listed};

/// What a feed holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed {
    pub title: String,
    /// Its items with something to download, in the feed's order.
    pub entries: Vec<Listed>,
    /// The address the feed says it moved to (`itunes:new-feed-url`).
    pub moved_to: Option<String>,
    /// Its items, with something to download or not (a feed of posts has none of its own).
    pub items: usize,
}

/// File types that are sound or video, by their address's extension.
const MEDIA: [&str; 16] = [
    "mp3", "m4a", "aac", "ogg", "oga", "opus", "wav", "flac", "mp4", "m4v", "mov", "webm", "mkv",
    "avi", "mpg", "mpeg",
];

/// A file type for a MIME type, for a file whose address doesn't say.
fn ext_of_mime(mime: &str) -> Option<&'static str> {
    let m = mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    Some(match m.as_str() {
        "audio/mpeg" | "audio/mp3" | "audio/mpeg3" | "audio/x-mpeg" => "mp3",
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" | "audio/aac" | "audio/x-aac" => "m4a",
        "audio/ogg" | "audio/vorbis" => "ogg",
        "audio/opus" => "opus",
        "audio/wav" | "audio/x-wav" | "audio/wave" => "wav",
        "audio/flac" | "audio/x-flac" => "flac",
        "video/mp4" | "video/x-m4v" => "mp4",
        "video/webm" => "webm",
        "video/quicktime" => "mov",
        "video/x-matroska" => "mkv",
        m if m.starts_with("audio/") => "mp3",
        m if m.starts_with("video/") => "mp4",
        _ => return None,
    })
}

/// The extension of `url`'s last path segment, when it is a media type's.
fn ext_of_url(url: &str) -> Option<String> {
    let u = Url::parse(url).ok()?;
    let last = u.path_segments()?.next_back()?.to_ascii_lowercase();
    let (_, ext) = last.rsplit_once('.')?;
    MEDIA.contains(&ext).then(|| ext.to_owned())
}

/// A podcast's length: `1:02:03`, `62:03` or seconds.
pub fn duration(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let mut total = 0.0;
    for part in s.split(':') {
        let v: f64 = part.trim().parse().ok()?;
        if !(0.0..1e7).contains(&v) {
            return None;
        }
        total = total * 60.0 + v;
    }
    Some(total)
}

/// A feed's date (RFC 822 / 2822 as RSS writes it, RFC 3339 as Atom does, and the common slips:
/// a day name or a zone missing, a lone date), as Unix seconds.
pub fn date(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(d) = chrono::DateTime::parse_from_rfc2822(s) {
        return Some(d.timestamp());
    }
    if let Ok(d) = chrono::DateTime::parse_from_rfc3339(s) {
        return Some(d.timestamp());
    }
    // Without its day name ("05 Nov 2026 10:00:00 GMT"), or with a day name it misspelled.
    let rest = s.split_once(',').map_or(s, |(_, r)| r.trim());
    for f in ["%d %b %Y %H:%M:%S %z", "%d %b %Y %H:%M %z"] {
        if let Ok(d) = chrono::DateTime::parse_from_str(rest, f) {
            return Some(d.timestamp());
        }
    }
    let no_zone = rest
        .trim_end_matches(|c: char| c.is_ascii_alphabetic())
        .trim();
    for f in [
        "%d %b %Y %H:%M:%S",
        "%d %b %Y %H:%M",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
    ] {
        if let Ok(d) = chrono::NaiveDateTime::parse_from_str(no_zone, f) {
            return Some(d.and_utc().timestamp());
        }
    }
    chrono::NaiveDate::parse_from_str(s.get(..10).unwrap_or(s), "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|d| d.and_utc().timestamp())
}

fn local(n: &roxmltree::Node) -> String {
    n.tag_name().name().to_ascii_lowercase()
}

fn text_of(n: &roxmltree::Node, name: &str) -> String {
    n.children()
        .find(|c| c.is_element() && local(c) == name)
        .map(|c| c.text().unwrap_or("").trim().to_owned())
        .unwrap_or_default()
}

/// A child's text in the iTunes namespace (or any prefix spelling `itunes`), by local name.
fn itunes(n: &roxmltree::Node, name: &str) -> String {
    n.children()
        .find(|c| {
            c.is_element()
                && local(c) == name
                && c.tag_name()
                    .namespace()
                    .is_some_and(|ns| ns.contains("itunes"))
        })
        .map(|c| c.text().unwrap_or("").trim().to_owned())
        .unwrap_or_default()
}

/// `href` made absolute against the feed's address.
fn absolute(base: &Url, href: &str) -> String {
    let href = href.trim();
    if href.is_empty() {
        return String::new();
    }
    base.join(href)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .map(|u| u.to_string())
        .unwrap_or_default()
}

/// A media file offered by an item: its address, type and length.
struct Media {
    url: String,
    ext: String,
    size: Option<u64>,
}

/// A media file at `url` of MIME type `mime`: sound or video by either, never a torrent or an
/// image.
fn media(url: String, mime: &str, size: Option<u64>) -> Option<Media> {
    if url.is_empty() {
        return None;
    }
    let ext = ext_of_url(&url).or_else(|| ext_of_mime(mime).map(str::to_owned))?;
    Some(Media { url, ext, size })
}

fn int(s: &str) -> Option<u32> {
    s.trim().parse().ok()
}

fn length(s: Option<&str>) -> Option<u64> {
    s.and_then(|l| l.trim().parse().ok()).filter(|l| *l > 0)
}

/// Read a feed fetched from `base`.
pub fn parse(xml: &str, base: &Url) -> Result<Parsed, String> {
    let opts = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: 4_000_000,
    };
    let doc = roxmltree::Document::parse_with_options(xml, opts).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    let mut out = Parsed::default();
    match local(&root).as_str() {
        "rss" | "rdf" => {
            let channel = root
                .children()
                .find(|c| c.is_element() && local(c) == "channel")
                .ok_or("an RSS feed without a channel")?;
            out.title = text_of(&channel, "title");
            let moved = itunes(&channel, "new-feed-url");
            out.moved_to =
                Some(absolute(base, &moved)).filter(|m| !m.is_empty() && *m != base.as_str());
            let items = channel
                .children()
                .chain(root.children())
                .filter(|c| c.is_element() && local(c) == "item");
            for item in items {
                out.items += 1;
                if let Some(l) = rss_item(&item, base) {
                    out.entries.push(l);
                }
            }
        }
        "feed" => {
            out.title = text_of(&root, "title");
            for entry in root
                .children()
                .filter(|c| c.is_element() && local(c) == "entry")
            {
                out.items += 1;
                if let Some(l) = atom_entry(&entry, base) {
                    out.entries.push(l);
                }
            }
        }
        other => return Err(format!("not an RSS or Atom feed (<{other}>)")),
    }
    Ok(out)
}

/// The Media RSS files of an item (`media:content`, also inside `media:group`).
fn media_contents(item: &roxmltree::Node, base: &Url) -> Option<Media> {
    item.descendants()
        .filter(|c| c.is_element() && local(c) == "content")
        .filter(|c| {
            c.tag_name()
                .namespace()
                .is_some_and(|ns| ns.contains("search.yahoo.com/mrss"))
        })
        .find_map(|c| {
            let medium = c.attribute("medium").unwrap_or("");
            let mime = c.attribute("type").unwrap_or(match medium {
                "audio" => "audio/mpeg",
                "video" => "video/mp4",
                _ => "",
            });
            media(
                absolute(base, c.attribute("url").unwrap_or("")),
                mime,
                length(c.attribute("fileSize")),
            )
        })
}

fn rss_item(item: &roxmltree::Node, base: &Url) -> Option<Listed> {
    let title = text_of(item, "title");
    let title = if title.is_empty() {
        itunes(item, "title")
    } else {
        title
    };
    let link = absolute(base, &text_of(item, "link"));
    let guid = text_of(item, "guid");
    let file = item
        .children()
        .filter(|c| c.is_element() && local(c) == "enclosure")
        .find_map(|c| {
            media(
                absolute(base, c.attribute("url").unwrap_or("")),
                c.attribute("type").unwrap_or(""),
                length(c.attribute("length")),
            )
        })
        .or_else(|| media_contents(item, base));
    let date_s = match text_of(item, "pubdate") {
        d if d.is_empty() => text_of(item, "date"),
        d => d,
    };
    let when = date(&date_s);
    // A trailer or a bonus is an episode too: the feed's own choice to list it.
    let mut l = Listed {
        title,
        date: when,
        season: int(&itunes(item, "season")),
        episode: int(&itunes(item, "episode")),
        duration: duration(&itunes(item, "duration")),
        ..Default::default()
    };
    finish(&mut l, guid, file, link)?;
    Some(l)
}

fn atom_entry(entry: &roxmltree::Node, base: &Url) -> Option<Listed> {
    let yt = entry
        .children()
        .find(|c| c.is_element() && local(c) == "videoid")
        .and_then(|c| c.text())
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty());
    let mut file = None;
    let mut page = String::new();
    for l in entry
        .children()
        .filter(|c| c.is_element() && local(c) == "link")
    {
        let href = absolute(base, l.attribute("href").unwrap_or(""));
        let rel = l.attribute("rel").unwrap_or("alternate");
        if rel == "enclosure" && file.is_none() {
            file = media(
                href,
                l.attribute("type").unwrap_or(""),
                length(l.attribute("length")),
            );
        } else if rel == "alternate" && page.is_empty() {
            page = href;
        }
    }
    let date_s = match text_of(entry, "published") {
        d if d.is_empty() => text_of(entry, "updated"),
        d => d,
    };
    let mut l = Listed {
        title: text_of(entry, "title"),
        date: date(&date_s),
        season: int(&itunes(entry, "season")),
        episode: int(&itunes(entry, "episode")),
        duration: duration(&itunes(entry, "duration")),
        ..Default::default()
    };
    // YouTube's feed: a video by its id (the same id the video tools list it by), never its
    // Media RSS player as a file.
    if let Some(id) = yt {
        l.key = format!("youtube:{id}");
        l.url = if page.is_empty() {
            format!("https://www.youtube.com/watch?v={id}")
        } else {
            page
        };
        l.kind = Kind::Video;
        l.title = l.title.split_whitespace().collect::<Vec<_>>().join(" ");
        return Some(l);
    }
    let file = file.or_else(|| media_contents(entry, base));
    finish(&mut l, text_of(entry, "id"), file, page)?;
    Some(l)
}

/// An item's key, address and kind: its file when it has one, else its page when that is a
/// video's; None when it has neither (nothing to download).
fn finish(l: &mut Listed, id: String, file: Option<Media>, page: String) -> Option<()> {
    l.title = l.title.split_whitespace().collect::<Vec<_>>().join(" ");
    match file {
        Some(m) => {
            l.kind = Kind::File;
            l.url = m.url;
            l.size = m.size;
            l.ext = Some(m.ext);
        }
        None => {
            let u = Url::parse(&page).ok()?;
            if !mdm_tools::pages::is_video_page(&u) {
                return None;
            }
            l.kind = Kind::Video;
            l.url = page.clone();
        }
    }
    l.key = [id.trim(), l.url.as_str(), page.as_str(), l.title.as_str()]
        .into_iter()
        .find(|s| !s.is_empty())?
        .to_owned();
    if l.title.is_empty() {
        l.title = l.url.rsplit('/').next().unwrap_or_default().to_owned();
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("https://feeds.example.org/show/feed.xml").unwrap()
    }

    pub(crate) fn utc(y: i32, m: u32, d: u32, h: u32) -> i64 {
        chrono::NaiveDate::from_ymd_opt(y, m, d)
            .and_then(|d| d.and_hms_opt(h, 0, 0))
            .unwrap()
            .and_utc()
            .timestamp()
    }

    pub(crate) const PODCAST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd" xmlns:media="http://search.yahoo.com/mrss/">
 <channel>
  <title> Open Space Hour </title>
  <itunes:new-feed-url>https://feeds.example.org/moved.xml</itunes:new-feed-url>
  <item>
   <title>Episode 12:   The Moon</title>
   <guid isPermaLink="false">osh-12</guid>
   <pubDate>Thu, 05 Nov 2026 10:00:00 GMT</pubDate>
   <enclosure url="/media/osh-12.mp3?src=rss" type="audio/mpeg" length="12345"/>
   <itunes:episode>12</itunes:episode><itunes:season>2</itunes:season>
   <itunes:duration>1:02:03</itunes:duration>
  </item>
  <item>
   <title>Bonus</title>
   <pubDate>Wed, 4 Nov 2026 09:00:00 +0200</pubDate>
   <enclosure url="https://cdn.example.org/play/abc" type="audio/x-m4a" length="0"/>
   <itunes:duration>754</itunes:duration>
  </item>
  <item><title>Video episode</title><media:content url="https://cdn.example.org/v.mp4" medium="video" fileSize="99"/></item>
  <item><title>A torrent</title><enclosure url="https://example.org/x.torrent" type="application/x-bittorrent"/></item>
  <item><title>Just a post</title><link>https://example.org/blog/1</link></item>
  <item><title>A video page</title><link>https://vimeo.com/123456</link><guid>v1</guid></item>
 </channel>
</rss>"#;

    #[test]
    fn a_podcast_with_itunes_tags() {
        let p = parse(PODCAST, &base()).unwrap();
        assert_eq!(p.title, "Open Space Hour");
        assert_eq!(
            p.moved_to.as_deref(),
            Some("https://feeds.example.org/moved.xml")
        );
        assert_eq!((p.entries.len(), p.items), (4, 6), "{:#?}", p.entries);
        let e = &p.entries[0];
        assert_eq!(e.key, "osh-12");
        assert_eq!(e.title, "Episode 12: The Moon");
        assert_eq!(e.url, "https://feeds.example.org/media/osh-12.mp3?src=rss");
        assert_eq!(
            (e.kind, e.ext.as_deref(), e.size),
            (Kind::File, Some("mp3"), Some(12345))
        );
        assert_eq!(
            (e.season, e.episode, e.duration),
            (Some(2), Some(12), Some(3723.0))
        );
        assert_eq!(e.date, Some(utc(2026, 11, 5, 10)));
        let b = &p.entries[1];
        assert_eq!(
            b.key, "https://cdn.example.org/play/abc",
            "no guid: its file"
        );
        assert_eq!(
            (b.ext.as_deref(), b.size, b.duration),
            (Some("m4a"), None, Some(754.0))
        );
        assert_eq!(b.date, Some(utc(2026, 11, 4, 7)));
        assert_eq!(p.entries[2].ext.as_deref(), Some("mp4"));
        assert_eq!(p.entries[3].kind, Kind::Video);
        assert_eq!(p.entries[3].url, "https://vimeo.com/123456");
    }

    #[test]
    fn atom_and_youtube_feeds() {
        let yt = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns:yt="http://www.youtube.com/xml/schemas/2015" xmlns:media="http://search.yahoo.com/mrss/" xmlns="http://www.w3.org/2005/Atom">
 <title>Blender Studio</title>
 <entry>
  <id>yt:video:AbCdEfGhIjK</id><yt:videoId>AbCdEfGhIjK</yt:videoId>
  <title>Making of  a short</title>
  <link rel="alternate" href="https://www.youtube.com/shorts/AbCdEfGhIjK"/>
  <published>2026-11-20T15:00:00+00:00</published>
  <media:group><media:content url="https://www.youtube.com/v/AbCdEfGhIjK?version=3" type="application/x-shockwave-flash"/></media:group>
 </entry>
</feed>"#;
        let p = parse(yt, &base()).unwrap();
        assert_eq!(p.title, "Blender Studio");
        let e = &p.entries[0];
        assert_eq!(e.key, "youtube:AbCdEfGhIjK");
        assert_eq!(e.url, "https://www.youtube.com/shorts/AbCdEfGhIjK");
        assert_eq!(
            (e.kind, e.title.as_str()),
            (Kind::Video, "Making of a short")
        );
        assert_eq!(e.date, Some(utc(2026, 11, 20, 15)));
        let atom = r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>A</title>
 <entry><id>tag:a,1</id><title>One</title><updated>2026-11-05T10:00:00Z</updated>
  <link rel="alternate" href="https://example.org/1"/>
  <link rel="enclosure" type="audio/ogg" href="https://example.org/1.ogg" length="5"/></entry>
 <entry><id>tag:a,2</id><title>No file</title><link href="https://example.org/2"/></entry>
</feed>"#;
        let p = parse(atom, &base()).unwrap();
        assert_eq!(p.entries.len(), 1);
        assert_eq!(
            (p.entries[0].key.as_str(), p.entries[0].ext.as_deref()),
            ("tag:a,1", Some("ogg"))
        );
        assert!(parse("<html><body/></html>", &base()).is_err());
        assert!(parse("not xml", &base()).is_err());
        let bomb = r#"<?xml version="1.0"?><!DOCTYPE r [<!ENTITY a "aaaa"><!ENTITY b "&a;&a;">]><rss><channel><title>&b;</title></channel></rss>"#;
        assert!(parse(bomb, &base()).is_err(), "no entity expansion");
    }

    #[test]
    fn dates_and_lengths_as_feeds_write_them() {
        let t = utc(2026, 11, 5, 10);
        for s in [
            "Thu, 05 Nov 2026 10:00:00 GMT",
            "Thu, 5 Nov 2026 10:00:00 +0000",
            "05 Nov 2026 10:00:00 GMT",
            "Thursday, 05 Nov 2026 10:00:00 GMT",
            "Thu, 05 Nov 2026 10:00:00",
            "2026-11-05T10:00:00Z",
            "2026-11-05T12:00:00+02:00",
        ] {
            assert_eq!(date(s), Some(t), "{s}");
        }
        assert_eq!(date("2026-11-05"), Some(t - 10 * 3600));
        assert_eq!(date("soon"), None);
        assert_eq!(date(""), None);
        assert_eq!(duration("45:10"), Some(2710.0));
        assert_eq!(duration("90"), Some(90.0));
        assert_eq!(duration("1:x"), None);
    }
}
