//! Internet Archive items (archive.org, a public library): their torrents are served mostly by
//! the Archive's own web seed (BEP 19) and trackers, with few peers in the DHT. A magnet link with
//! only a hash and a name (DDM's torrent search gives those) brings the info dictionary alone,
//! which names neither, and such a torrent found no one to download from: it sat at 0 bytes.
//! DDM knows an Archive item by its files and gives it the Archive's web seed and trackers.
//!
//! How an item is known: the Archive makes every item's torrent itself (`ia_make_torrent`): a
//! folder named after the item's identifier (its address on archive.org: letters, digits, `_`,
//! `-` and `.`, at most 100) holding every file of the item, `<identifier>_meta.xml` (the item's
//! metadata) always among them at the top. A torrent named so with that file is an item; its own
//! .torrent, fetched from archive.org, then gives the item's current web seeds and trackers when
//! its info hash is this one's. Without it (no answer in [`FETCH_TIMEOUT`], or the item changed
//! since the link was made: another hash) the Archive's known ones are used, which serve every
//! item (`https://archive.org/download/` + the identifier + each file's path, BEP 19).
//!
//! The Archive's derivative files (`_meta.xml`, `_files.xml`, OCR text) can change after its
//! torrent was made; their pieces then fail the hash check from its web seed. The Archive pads
//! every file to a piece's end (BEP 47), so only that file's pieces fail, and `webseed` stops
//! offering them (the books chosen still finish).

use std::time::Duration;

/// The Archive's address: its web seed is `download/` under it, an item's own .torrent
/// `download/<id>/<id>_archive.torrent`.
pub const ARCHIVE: &str = "https://archive.org/";

/// The Archive's trackers, as its torrents name them.
pub const TRACKERS: &[&str] = &[
    "http://bt1.archive.org:6969/announce",
    "http://bt2.archive.org:6969/announce",
];

/// How long an item's own .torrent may take to come: past that, the known web seed and trackers
/// (the file list is shown meanwhile, a few seconds later at most).
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(6);

/// The most an item's .torrent may be (`crate::MAX_TORRENT_FILE`).
const MAX_FETCHED: usize = crate::MAX_TORRENT_FILE as usize;

/// Whether `name` can be an Archive identifier: 1 to 100 of letters, digits, `_`, `-`, `.`, not
/// starting with `.` or `-`.
fn is_identifier(name: &str) -> bool {
    (1..=100).contains(&name.len())
        && !name.starts_with(['.', '-'])
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// The Archive item a torrent is (its identifier), or None: a public multi-file torrent named
/// as an identifier, with the item's `<identifier>_meta.xml` at its top.
pub fn identifier(torrent: &[u8]) -> Option<String> {
    let meta = librqbit::torrent_from_bytes(torrent).ok()?;
    let info = meta.info.data.validate().ok()?;
    if info.info().private || info.info().files.is_none() {
        return None;
    }
    let name = info.name()?.into_owned();
    if !is_identifier(&name) {
        return None;
    }
    let want = format!("{name}_meta.xml");
    let has = info.iter_file_details().any(|f| {
        let parts: Vec<String> = f
            .filename
            .iter_components()
            .map(|p| p.into_owned())
            .collect();
        parts.len() == 1 && parts[0] == want && !f.attrs().padding
    });
    has.then_some(name)
}

/// The Archive's web seed under `base` ([`ARCHIVE`], or a test's server).
pub fn web_seed(base: &url::Url) -> Option<String> {
    base.join("download/").ok().map(String::from)
}

/// Where item `id`'s own .torrent is under `base`.
fn own_torrent(base: &url::Url, id: &str) -> Option<url::Url> {
    base.join(&format!("download/{id}/{id}_archive.torrent"))
        .ok()
}

/// `torrent` with `seeds` added to its web seeds and `trackers` to its trackers (each after the
/// ones it has, each once); the info dictionary byte for byte. None when nothing is new.
fn with(torrent: &[u8], seeds: &[String], trackers: &[String]) -> Option<Vec<u8>> {
    let mut list = crate::webseed::listed(torrent);
    let had = list.len();
    for s in seeds {
        if !list.contains(s) {
            list.push(s.clone());
        }
    }
    let mut out = torrent.to_vec();
    if list.len() != had {
        out = crate::webseed::with_web_seeds(&out, &list)?;
    }
    out = crate::trackers::add(&out, trackers)?;
    (out != torrent).then_some(out)
}

/// An Archive item's torrent with the Archive's known web seed and trackers (no request made:
/// for a torrent added or restored); None when it isn't an item or has them already.
pub fn with_known(torrent: &[u8], base: &url::Url) -> Option<Vec<u8>> {
    identifier(torrent)?;
    let seeds: Vec<String> = web_seed(base).into_iter().collect();
    let trackers: Vec<String> = TRACKERS.iter().map(|t| (*t).to_owned()).collect();
    with(torrent, &seeds, &trackers)
}

/// Item `id`'s own .torrent when it is torrent `info_hash`; None when it can't be had in
/// [`FETCH_TIMEOUT`] or is another one. Over HTTPS only (`local`: a test's server over HTTP), at
/// most `MAX_FETCHED`.
async fn fetch_own(
    client: &reqwest::Client,
    base: &url::Url,
    id: &str,
    info_hash: [u8; 20],
    local: bool,
) -> Option<Vec<u8>> {
    let url = own_torrent(base, id)?;
    let fetch = async {
        let mut resp = client.get(url).send().await.map_err(why)?;
        if !resp.status().is_success() {
            return Err(format!("it answered {}", resp.status()));
        }
        if !(resp.url().scheme() == "https" || local) {
            return Err("not over HTTPS".to_owned());
        }
        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(why)? {
            body.extend_from_slice(&chunk);
            if body.len() > MAX_FETCHED {
                return Err("too large".to_owned());
            }
        }
        Ok(body)
    };
    let read = match tokio::time::timeout(FETCH_TIMEOUT, fetch).await {
        Ok(Ok(body)) => match librqbit::torrent_from_bytes(&body).map(|t| t.info_hash.0) {
            Ok(hash) if hash == info_hash => return Some(body),
            Ok(_) => "another torrent (the item changed since)".to_owned(),
            Err(_) => "not a torrent".to_owned(),
        },
        Ok(Err(e)) => e,
        Err(_) => format!("no answer in {} s", FETCH_TIMEOUT.as_secs()),
    };
    tracing::info!("torrents: an Archive item's own torrent wasn't taken ({read})");
    None
}

/// A request's failure in words with its causes, without the address (DDM's log names no
/// download).
fn why(e: reqwest::Error) -> String {
    let mut text = e.without_url().to_string();
    let mut cause = std::error::Error::source(&e);
    while let Some(c) = cause {
        text.push_str(": ");
        text.push_str(&c.to_string());
        cause = c.source();
    }
    text
}

/// The web seeds and trackers of item `id`'s own .torrent, when it is torrent `info_hash`
/// ([`fetch_own`]).
async fn own(
    client: &reqwest::Client,
    base: &url::Url,
    id: &str,
    info_hash: [u8; 20],
    local: bool,
) -> Option<(Vec<String>, Vec<String>)> {
    let body = fetch_own(client, base, id, info_hash, local).await?;
    let seeds = crate::webseed::listed(&body)
        .into_iter()
        .filter(|s| url::Url::parse(s).is_ok_and(|u| matches!(u.scheme(), "http" | "https")))
        .collect();
    Some((seeds, crate::trackers::listed(&body)))
}

/// A bare magnet link's torrent from the Archive, for when no peer sent its file list: one with
/// no tracker and no web seed whose name (`dn`) can be an Archive identifier gets that item's
/// own .torrent, taken only when it is the torrent the link names (its info hash) and an item
/// (`identifier`). Only the name and the address of the Archive's own file are asked, over
/// HTTPS, at most [`FETCH_TIMEOUT`].
pub(crate) async fn by_name(
    magnet: &str,
    client: Option<&reqwest::Client>,
    base: &url::Url,
    local: bool,
) -> Option<Vec<u8>> {
    if !crate::trackers::in_magnet(magnet).is_empty()
        || !crate::magnet::web_seeds(magnet).is_empty()
    {
        return None;
    }
    let id = crate::magnet::name(magnet).filter(|n| is_identifier(n))?;
    let hash = crate::magnet::info_hash(magnet)?;
    let body = fetch_own(client?, base, &id, hash, local).await?;
    if identifier(&body).as_deref() != Some(id.as_str()) {
        return None;
    }
    tracing::info!("torrents: no peer sent a magnet link's file list: the Archive's own torrent");
    Some(body)
}

/// An Archive item's torrent with its web seeds and trackers: its own .torrent's (fetched, see
/// [`own`]) when it lists none yet, then the known ones. None when it isn't an item or has them
/// all already. Never waits more than [`FETCH_TIMEOUT`].
pub(crate) async fn with_own(
    torrent: &[u8],
    client: Option<&reqwest::Client>,
    base: &url::Url,
    local: bool,
) -> Option<Vec<u8>> {
    let id = identifier(torrent)?;
    let hash = librqbit::torrent_from_bytes(torrent).ok()?.info_hash.0;
    let mut seeds: Vec<String> = web_seed(base).into_iter().collect();
    let mut trackers: Vec<String> = TRACKERS.iter().map(|t| (*t).to_owned()).collect();
    // A .torrent of the Archive's already has its own; a magnet's metadata has none.
    let fetched = match client {
        Some(c) if crate::webseed::listed(torrent).is_empty() => {
            own(c, base, &id, hash, local).await
        }
        _ => None,
    };
    match &fetched {
        Some((s, t)) => {
            tracing::info!(
                "torrents: an Archive item: its own torrent's {} web seed(s) and {} tracker(s)",
                s.len(),
                t.len()
            );
            // Its own first (the known web seed stays first: it follows the item wherever the
            // Archive moves it; the servers its torrent names may have changed since).
            seeds.extend(s.iter().cloned());
            let mut all = t.clone();
            all.extend(trackers);
            trackers = all;
        }
        None => tracing::info!("torrents: an Archive item: the Archive's web seed and trackers"),
    }
    with(torrent, &seeds, &trackers)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A multi-file torrent named `name` holding `files` (5 bytes each, all in one piece).
    fn torrent(name: &str, files: &[&str], private: bool) -> Vec<u8> {
        let s = |v: &str| format!("{}:{v}", v.len());
        let mut info = String::from("d5:filesl");
        for f in files {
            info.push_str("d6:lengthi5e4:pathl");
            for part in f.split('/') {
                info.push_str(&s(part));
            }
            info.push_str("ee");
        }
        info.push_str(&format!("e4:name{}12:piece lengthi16384e", s(name)));
        info.push_str(&format!("6:pieces{}", s(&"a".repeat(20))));
        if private {
            info.push_str("7:privatei1e");
        }
        info.push('e');
        format!("d4:info{info}e").into_bytes()
    }

    #[test]
    fn an_archive_item_is_known_by_its_meta_xml() {
        let item = torrent(
            "actuarial_books",
            &[
                "Actuarial Mathematics.pdf",
                "__ia_thumb.jpg",
                "actuarial_books_meta.xml",
            ],
            false,
        );
        assert_eq!(identifier(&item).as_deref(), Some("actuarial_books"));
        // Another torrent's name, its meta.xml in a folder, a private torrent, a name that
        // can't be an identifier: none is an item.
        for (name, files, private) in [
            ("other", &["actuarial_books_meta.xml"][..], false),
            ("set", &["docs/set_meta.xml", "a.txt"][..], false),
            ("set", &["set_meta.xml", "a.txt"][..], true),
            ("my set", &["my set_meta.xml", "a.txt"][..], false),
            ("-x", &["-x_meta.xml", "a.txt"][..], false),
        ] {
            assert_eq!(identifier(&torrent(name, files, private)), None, "{name}");
        }
        assert!(is_identifier("A.b-c_9"));
        assert!(!is_identifier(&"a".repeat(101)));
        assert!(!is_identifier("é"));
    }

    #[test]
    fn known_web_seed_and_trackers_are_added_once() {
        let base = url::Url::parse(ARCHIVE).unwrap();
        let item = torrent("set", &["a b.txt", "set_meta.xml"], false);
        let with = with_known(&item, &base).unwrap();
        assert_eq!(
            crate::webseed::listed(&with),
            ["https://archive.org/download/"]
        );
        assert_eq!(crate::trackers::listed(&with), TRACKERS);
        // The same torrent (its info untouched), and nothing more the second time.
        let hash = |b: &[u8]| librqbit::torrent_from_bytes(b).unwrap().info_hash;
        assert_eq!(hash(&with), hash(&item));
        assert_eq!(with_known(&with, &base), None);
        // Not an item: untouched.
        assert_eq!(with_known(&torrent("set", &["a.txt"], false), &base), None);
    }

    /// A bare magnet link gets the Archive's own torrent only when it is the same torrent and
    /// an item; a link with trackers or web seeds, or a name that can't be an identifier,
    /// asks nothing.
    #[tokio::test]
    async fn a_bare_magnet_gets_the_archives_own_torrent_when_it_is_the_same() {
        let item = torrent("ddm_item", &["a.pdf", "ddm_item_meta.xml"], false);
        let hash = librqbit::torrent_from_bytes(&item)
            .unwrap()
            .info_hash
            .as_string();
        let files = tempfile::tempdir().unwrap();
        let dir = files.path().join("download").join("ddm_item");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ddm_item_archive.torrent"), &item).unwrap();
        let lab = mdm_labserver::LabServer::start(mdm_labserver::Config {
            files: Some(files.path().to_owned()),
            ..Default::default()
        })
        .await
        .unwrap();
        let base = url::Url::parse(&lab.url("/files/")).unwrap();
        let client = reqwest::Client::new();
        let ask = |m: String| {
            let (client, base) = (client.clone(), base.clone());
            async move { by_name(&m, Some(&client), &base, true).await }
        };
        let link = format!("magnet:?xt=urn:btih:{hash}&dn=ddm_item");
        assert_eq!(ask(link.clone()).await, Some(item.clone()));
        // Over HTTP it is refused unless local (a test's server).
        assert_eq!(by_name(&link, Some(&client), &base, false).await, None);
        let other = "0".repeat(40);
        let asked_before = lab.log().len();
        for m in [
            format!("magnet:?xt=urn:btih:{other}&dn=ddm_item"),
            format!("{link}&tr=http%3A%2F%2Ft.example%2Fa"),
            format!("{link}&ws=http%3A%2F%2Fw.example%2F"),
            format!("magnet:?xt=urn:btih:{hash}&dn=ddm%20item"),
            format!("magnet:?xt=urn:btih:{hash}"),
        ] {
            assert_eq!(ask(m.clone()).await, None, "{m}");
        }
        // Only the link with another hash asked (and got another torrent).
        assert_eq!(lab.log().len(), asked_before + 1);
    }

    #[test]
    fn its_own_torrent_is_asked_for_at_its_address() {
        let base = url::Url::parse(ARCHIVE).unwrap();
        assert_eq!(
            own_torrent(&base, "actuarial_books").unwrap().as_str(),
            "https://archive.org/download/actuarial_books/actuarial_books_archive.torrent"
        );
        assert_eq!(
            web_seed(&url::Url::parse("http://127.0.0.1:9/").unwrap()).as_deref(),
            Some("http://127.0.0.1:9/download/")
        );
    }
}
