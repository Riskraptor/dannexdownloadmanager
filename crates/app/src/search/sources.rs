//! Sources beyond the DHT, the person's own and off until they turn them on (Search → Settings):
//! Torznab indexers they run themselves (Jackett, Prowlarr: the feed's address and its API key,
//! the key kept in the system's keychain as DDM's other secrets) and the Internet Archive's
//! public search (legal torrents: every item there has one). Asked beside the index when a
//! search is typed; their results join the index's, each marked with where it came from. DDM
//! hosts nothing: it asks what the person pointed it at, and shares nothing with them.

use std::sync::{Arc, Mutex};

use mdm_search::{Filters, Hit, Id, Kind};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::service::{Extra, Shared, Sources};

/// An indexer the person added: what the Search's settings list.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Indexer {
    /// The name shown beside its results ("Jackett").
    pub name: String,
    /// Its Torznab feed (Jackett's "Copy Torznab Feed", Prowlarr's indexer feed).
    pub url: String,
    /// In the system's keychain, or sealed on disk, as the proxy's password (`for_disk`).
    #[serde(with = "crate::settings::sealed")]
    pub key: String,
    pub on: bool,
}

/// The Internet Archive's name beside its results (a name: not translated).
pub const ARCHIVE: &str = "Internet Archive";

/// Results asked of a source at most.
const LIMIT: usize = 50;

/// How long a source may take before the search goes on without it.
pub const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(12);

/// What a source gave for one search.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Asking,
    Found(usize),
    Failed(String),
}

/// A hash for a result that names none (a .torrent's address only): its link's, so it stays
/// the same result from one search to the next.
fn hash_of_link(link: &str) -> Id {
    let d = Sha256::digest(link.as_bytes());
    Id::from_slice(&d[..20]).unwrap_or_default()
}

fn hit(source: &str, name: String, hash: Option<Id>, link: Option<String>, now: i64) -> Hit {
    let hash = hash.unwrap_or_else(|| hash_of_link(link.as_deref().unwrap_or(&name)));
    Hit {
        id: -1,
        hash,
        kind: Kind::of_path(&name),
        name,
        size: 0,
        files: 0,
        adult: false,
        verified: false,
        added: now,
        seen: now,
        times_seen: 0,
        seeds: None,
        leechers: None,
        checked: None,
        score: 1.0,
        source: Some(source.to_owned()),
        link,
    }
}

/// The address of a Torznab search: the feed's `api` (added when the address lacks it).
pub fn torznab_url(feed: &str, key: &str, q: &str) -> Option<url::Url> {
    let base = feed.trim().trim_end_matches('/');
    let base = if base.ends_with("/api") {
        base.to_owned()
    } else {
        format!("{base}/api")
    };
    let mut u = url::Url::parse(&base).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    u.query_pairs_mut()
        .append_pair("t", "search")
        .append_pair("q", q)
        .append_pair("limit", &LIMIT.to_string())
        .append_pair("apikey", key);
    Some(u)
}

/// A Torznab category's kind (newznab's numbers: 2000 films, 3000 sound, 4000 programs, 5000
/// television, 6000 adult, 7000 books, 8000 other).
fn kind_of_category(cat: u32) -> Option<Kind> {
    match cat / 1000 {
        2 | 5 => Some(Kind::Video),
        3 => Some(Kind::Audio),
        4 => Some(Kind::Software),
        7 => Some(Kind::Document),
        8 => Some(Kind::Other),
        _ => None,
    }
}

/// A Torznab answer's results (RSS with `torznab:attr`s), or the error it gave.
pub fn parse_torznab(xml: &str, source: &str, now: i64) -> Result<Vec<Hit>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if root.tag_name().name() == "error" {
        let why = root
            .attribute("description")
            .or_else(|| root.attribute("code"))
            .unwrap_or("error");
        return Err(why.to_owned());
    }
    let mut out = Vec::new();
    for item in root.descendants().filter(|n| n.has_tag_name("item")) {
        let child = |name: &str| {
            item.children()
                .find(|c| c.tag_name().name() == name)
                .and_then(|c| c.text())
                .map(str::trim)
        };
        let attr = |name: &str| {
            item.children()
                .find(|c| c.tag_name().name() == "attr" && c.attribute("name") == Some(name))
                .and_then(|c| c.attribute("value"))
        };
        let Some(title) = child("title").filter(|t| !t.is_empty()) else {
            continue;
        };
        let hash = attr("infohash").and_then(Id::from_hex);
        let magnet = attr("magneturl")
            .filter(|m| m.starts_with("magnet:"))
            .map(str::to_owned);
        let enclosure = item
            .children()
            .find(|c| c.tag_name().name() == "enclosure")
            .and_then(|c| c.attribute("url"));
        let link = child("link").filter(|l| l.starts_with("magnet:") || l.starts_with("http"));
        let link = magnet
            .or_else(|| link.filter(|l| l.starts_with("magnet:")).map(str::to_owned))
            .or_else(|| enclosure.map(str::to_owned))
            .or_else(|| link.map(str::to_owned));
        if hash.is_none() && link.is_none() {
            continue;
        }
        let mut h = hit(source, title.to_owned(), hash, link, now);
        h.size = child("size")
            .and_then(|s| s.parse().ok())
            .or_else(|| attr("size").and_then(|s| s.parse().ok()))
            .unwrap_or(0);
        h.files = attr("files").and_then(|s| s.parse().ok()).unwrap_or(0);
        let seeds: Option<u32> = attr("seeders").and_then(|s| s.parse().ok());
        let peers: Option<u32> = attr("peers").and_then(|s| s.parse().ok());
        h.seeds = seeds;
        // Torznab's peers count the seeds too.
        h.leechers = peers.map(|p| p.saturating_sub(seeds.unwrap_or(0)));
        h.checked = seeds.map(|_| now);
        let cats: Vec<u32> = item
            .children()
            .filter(|c| c.tag_name().name() == "category")
            .filter_map(|c| c.text()?.trim().parse().ok())
            .chain(attr("category").and_then(|s| s.parse().ok()))
            .collect();
        h.adult = cats.iter().any(|c| c / 1000 == 6);
        if let Some(k) = cats.iter().find_map(|c| kind_of_category(*c))
            && h.kind == Kind::Other
        {
            h.kind = k;
        }
        if let Some(t) = child("pubDate").and_then(|d| chrono::DateTime::parse_from_rfc2822(d).ok())
        {
            h.added = t.timestamp();
            h.seen = h.added;
        }
        out.push(h);
    }
    Ok(out)
}

/// The Internet Archive's search for `q` (its items with a torrent: films, sound, books,
/// programs, pictures), the most downloaded first.
pub fn archive_url(q: &str) -> Option<url::Url> {
    // Its query language's own signs are left out: the words only.
    let words: String = q
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() {
        return None;
    }
    let mut u = url::Url::parse("https://archive.org/advancedsearch.php").ok()?;
    u.query_pairs_mut()
        .append_pair(
            "q",
            &format!(
                "({words}) AND mediatype:(movies OR audio OR etree OR texts OR software OR image)"
            ),
        )
        .append_pair("fl[]", "identifier")
        .append_pair("fl[]", "title")
        .append_pair("fl[]", "item_size")
        .append_pair("fl[]", "mediatype")
        .append_pair("fl[]", "downloads")
        .append_pair("fl[]", "publicdate")
        .append_pair("sort[]", "downloads desc")
        .append_pair("rows", &LIMIT.to_string())
        .append_pair("output", "json");
    Some(u)
}

#[derive(Deserialize)]
struct ArchiveAnswer {
    response: ArchiveResponse,
}

#[derive(Deserialize)]
struct ArchiveResponse {
    #[serde(default)]
    docs: Vec<serde_json::Value>,
}

/// The Internet Archive's answer: each item's torrent (`<id>_archive.torrent`, with its web
/// seeds, so it always downloads).
pub fn parse_archive(json: &str, now: i64) -> Result<Vec<Hit>, String> {
    let a: ArchiveAnswer = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let text = |v: &serde_json::Value| -> Option<String> {
        match v {
            serde_json::Value::String(s) => Some(s.clone()),
            serde_json::Value::Array(a) => a.first().and_then(|x| x.as_str()).map(str::to_owned),
            _ => None,
        }
    };
    let mut out = Vec::new();
    for d in &a.response.docs {
        let Some(id) = d.get("identifier").and_then(text) else {
            continue;
        };
        // An identifier is letters, digits, dots, dashes and underscores.
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            continue;
        }
        let title = d.get("title").and_then(text).unwrap_or_else(|| id.clone());
        let link = format!("https://archive.org/download/{id}/{id}_archive.torrent");
        let mut h = hit(ARCHIVE, title, None, Some(link), now);
        h.size = d.get("item_size").and_then(|v| v.as_u64()).unwrap_or(0);
        h.kind = match d.get("mediatype").and_then(text).as_deref() {
            Some("movies") => Kind::Video,
            Some("audio" | "etree") => Kind::Audio,
            Some("texts") => Kind::Document,
            Some("software") => Kind::Software,
            Some("image") => Kind::Image,
            _ => Kind::Other,
        };
        h.times_seen = d
            .get("downloads")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            .min(u32::MAX as u64) as u32;
        // Its web seeds: the Archive itself always has it.
        h.verified = true;
        if let Some(t) = d
            .get("publicdate")
            .and_then(text)
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok())
        {
            h.added = t.timestamp();
            h.seen = h.added;
        }
        out.push(h);
    }
    Ok(out)
}

/// Asks `url` and hands its text back, within [`TIMEOUT`], through the person's proxy and DNS.
async fn fetch(url: &url::Url) -> Result<String, String> {
    let client =
        mdm_engine::http_client(&crate::settings::own_net(), url).map_err(|e| e.to_string())?;
    let answer = tokio::time::timeout(TIMEOUT, client.get(url.as_str()).send())
        .await
        .map_err(|_| "no answer".to_owned())?
        .map_err(|e| e.without_url().to_string())?;
    let status = answer.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    tokio::time::timeout(TIMEOUT, answer.text())
        .await
        .map_err(|_| "no answer".to_owned())?
        .map_err(|e| e.without_url().to_string())
}

/// One indexer's results for `q`.
pub async fn ask_indexer(ix: &Indexer, q: &str, now: i64) -> Result<Vec<Hit>, String> {
    let url = torznab_url(&ix.url, &ix.key, q).ok_or_else(|| "not an address".to_owned())?;
    let xml = fetch(&url).await?;
    let name = if ix.name.trim().is_empty() {
        url.host_str().unwrap_or("Torznab").to_owned()
    } else {
        ix.name.trim().to_owned()
    };
    parse_torznab(&xml, &name, now)
}

/// The Internet Archive's results for `q`.
pub async fn ask_archive(q: &str, now: i64) -> Result<Vec<Hit>, String> {
    let Some(url) = archive_url(q) else {
        return Ok(Vec::new());
    };
    parse_archive(&fetch(&url).await?, now)
}

/// The sources' part of search `generation`: asked once per words (`ask`: the typing rested,
/// Enter), not again when the index's own results are refreshed as the crawl finds more; words
/// typed on before the typing rests leave the earlier words' answers out until their own are
/// asked.
#[allow(clippy::too_many_arguments)]
pub(super) fn step(
    asked: &mut Option<(String, Filters, Sources)>,
    wanted: Option<&Sources>,
    shared: &Arc<Mutex<Shared>>,
    ctx: &egui::Context,
    generation: u64,
    text: &str,
    filters: &Filters,
    ask: bool,
) {
    let wanted = wanted.cloned().unwrap_or_default();
    if !wanted.any() {
        *asked = None;
        shared.lock().unwrap().extra = None;
        return;
    }
    let key = (text.trim().to_owned(), filters.clone(), wanted.clone());
    if asked.as_ref() == Some(&key) {
        if let Some(e) = shared.lock().unwrap().extra.as_mut() {
            e.generation = generation;
        }
    } else if ask {
        *asked = Some(key);
        ask_all(shared, ctx, generation, text, filters, &wanted);
    } else {
        *asked = None;
        shared.lock().unwrap().extra = None;
    }
}

/// The sources asked for `text` (search `generation`), each on its own: their results join
/// `Shared::extra` as they come, filtered as the index's and ranked the same way, a torrent
/// the index or another source already gave counted once (an earlier search's answer coming
/// late stays out).
fn ask_all(
    shared: &Arc<Mutex<Shared>>,
    ctx: &egui::Context,
    generation: u64,
    text: &str,
    filters: &Filters,
    wanted: &Sources,
) {
    let names = wanted.names();
    shared.lock().unwrap().extra = Some(Extra {
        generation,
        asked: generation,
        hits: Vec::new(),
        sources: names.iter().map(|n| (n.clone(), Outcome::Asking)).collect(),
    });
    let q = text.trim().to_owned();
    let mut asks: Vec<(String, Option<Indexer>)> = wanted
        .indexers
        .iter()
        .cloned()
        .zip(names.iter().cloned())
        .map(|(ix, name)| (name, Some(ix)))
        .collect();
    if wanted.archive {
        asks.push((ARCHIVE.to_owned(), None));
    }
    for (name, indexer) in asks {
        let (sh, cx, q, f) = (shared.clone(), ctx.clone(), q.clone(), filters.clone());
        tokio::spawn(async move {
            let now = mdm_search::crawler::now();
            let got = match &indexer {
                Some(ix) => ask_indexer(ix, &q, now).await,
                None => ask_archive(&q, now).await,
            };
            let mut s = sh.lock().unwrap();
            let Some(e) = s.extra.as_mut().filter(|e| e.asked == generation) else {
                return;
            };
            let outcome = match got {
                Ok(mut hits) => {
                    hits.retain(|h| f.pass(h));
                    for h in hits.iter_mut() {
                        h.source = Some(name.clone());
                    }
                    mdm_search::index::search::rank_text(&mut hits, &q);
                    let n = hits.len();
                    for h in hits {
                        if !e.hits.iter().any(|x| x.hash == h.hash) {
                            e.hits.push(h);
                        }
                    }
                    Outcome::Found(n)
                }
                Err(why) => {
                    tracing::info!("search: {name} gave nothing ({why})");
                    Outcome::Failed(why)
                }
            };
            if let Some(slot) = e.sources.iter_mut().find(|(n, _)| *n == name) {
                slot.1 = outcome;
            }
            drop(s);
            cx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_torznab_feed_gets_its_api_and_the_key() {
        let u = torznab_url(
            "http://127.0.0.1:9117/api/v2.0/indexers/all/results/torznab/",
            "k3y",
            "sintel 2010",
        )
        .unwrap();
        assert_eq!(u.path(), "/api/v2.0/indexers/all/results/torznab/api");
        let q: Vec<(String, String)> = u.query_pairs().into_owned().collect();
        assert!(q.contains(&("q".into(), "sintel 2010".into())));
        assert!(q.contains(&("apikey".into(), "k3y".into())));
        assert_eq!(
            torznab_url("http://localhost:9696/1/api", "k", "x")
                .unwrap()
                .path(),
            "/1/api"
        );
        assert!(torznab_url("file:///etc/passwd", "k", "x").is_none());
        assert!(torznab_url("not an address", "k", "x").is_none());
    }

    #[test]
    fn torznab_results_read_with_their_swarm_and_link() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:torznab="http://torznab.com/schemas/2015/feed">
<channel>
<item>
  <title>Sintel 2010 1080p</title>
  <link>http://127.0.0.1:9117/dl/x/?jackett_apikey=k&amp;path=abc</link>
  <pubDate>Mon, 27 Sep 2010 12:00:00 +0000</pubDate>
  <size>1288490188</size>
  <category>2040</category>
  <torznab:attr name="seeders" value="40"/>
  <torznab:attr name="peers" value="47"/>
  <torznab:attr name="files" value="3"/>
  <torznab:attr name="infohash" value="08ada5a7a6183aae1e09d831df6748d566095a10"/>
  <torznab:attr name="magneturl" value="magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&amp;tr=udp%3A%2F%2Ftracker"/>
</item>
<item>
  <title>Big Buck Bunny soundtrack</title>
  <enclosure url="http://127.0.0.1:9117/dl/y.torrent" length="1" type="application/x-bittorrent"/>
  <torznab:attr name="category" value="3040"/>
</item>
<item><title>No link at all</title></item>
</channel></rss>"#;
        let hits = parse_torznab(xml, "Jackett", 5).unwrap();
        assert_eq!(hits.len(), 2, "the one without a link is left out");
        let s = &hits[0];
        assert_eq!(s.name, "Sintel 2010 1080p");
        assert_eq!(s.hash.hex(), "08ada5a7a6183aae1e09d831df6748d566095a10");
        assert_eq!((s.seeds, s.leechers, s.files), (Some(40), Some(7), 3));
        assert_eq!(s.size, 1_288_490_188);
        assert_eq!(s.kind, Kind::Video);
        assert_eq!(s.added, 1_285_588_800);
        assert!(s.link.as_deref().unwrap().contains("tr=udp"));
        assert_eq!(s.source.as_deref(), Some("Jackett"));
        let b = &hits[1];
        assert_eq!(
            b.link.as_deref(),
            Some("http://127.0.0.1:9117/dl/y.torrent")
        );
        assert_eq!(b.kind, Kind::Audio);
        assert_eq!(b.seeds, None);
        // The same link, the same result next time.
        assert_eq!(parse_torznab(xml, "Jackett", 9).unwrap()[1].hash, b.hash);
        let err = r#"<?xml version="1.0"?><error code="100" description="Invalid API Key"/>"#;
        assert_eq!(parse_torznab(err, "J", 0), Err("Invalid API Key".into()));
        assert!(parse_torznab("not xml", "J", 0).is_err());
    }

    #[test]
    fn the_archive_is_asked_for_words_and_gives_torrents() {
        let u = archive_url("night of the \"living\" dead: 1968").unwrap();
        let q: Vec<(String, String)> = u.query_pairs().into_owned().collect();
        let asked = &q.iter().find(|(k, _)| k == "q").unwrap().1;
        assert!(asked.starts_with("(night of the living dead 1968) AND mediatype:"));
        assert!(archive_url(" :() ").is_none());
        let json = r#"{"responseHeader":{},"response":{"numFound":2,"start":0,"docs":[
            {"identifier":"night_of_the_living_dead","title":"Night of the Living Dead","item_size":2147483648,"mediatype":"movies","downloads":123456,"publicdate":"2004-06-30T00:00:00Z"},
            {"identifier":"bad id/../x","title":"x"},
            {"identifier":"librivox_book","title":["A Book"],"mediatype":"audio"}
        ]}}"#;
        let hits = parse_archive(json, 7).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(
            hits[0].link.as_deref(),
            Some(
                "https://archive.org/download/night_of_the_living_dead/night_of_the_living_dead_archive.torrent"
            )
        );
        assert_eq!((hits[0].kind, hits[0].size), (Kind::Video, 2_147_483_648));
        assert_eq!(hits[0].times_seen, 123_456);
        assert_eq!(hits[1].name, "A Book");
        assert_eq!(hits[1].kind, Kind::Audio);
        assert_eq!(hits[1].source.as_deref(), Some(ARCHIVE));
    }
}
