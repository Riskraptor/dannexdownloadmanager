//! Internet Archive items (archive.org, a public library): their torrents are served mostly by
//! the Archive's own web seed (BEP 19) and trackers, with few peers in the DHT. A magnet link with
//! only a hash and a name brings the info dictionary alone, which names neither, and such a
//! torrent found no one to download from: it sat at 0 bytes. DDM knows an Archive item by its
//! files and gives it the Archive's web seed and trackers.
//!
//! How an item is known: the Archive makes every item's torrent itself (`ia_make_torrent`): a
//! folder named after the item's identifier (its address on archive.org: letters, digits, `_`,
//! `-` and `.`, at most 100) holding every file of the item, `<identifier>_meta.xml` (the item's
//! metadata) always among them at the top. A torrent named so with that file is an item. It gets
//! the Archive's web seed, which serves every item (`https://archive.org/download/` + the
//! identifier + each file's path, BEP 19, redirected to the server that has the file now), and
//! its trackers. The servers an item's own .torrent names are where its files were when it was
//! made: some no longer take connections, and `webseed` tries them after the Archive's.
//!
//! A magnet link's file list: one that names the Archive's trackers or web seed, or a bare one
//! (no tracker, no web seed) whose name can be an identifier, also asks the Archive for the
//! item's own .torrent alongside the peers ([`from_archive`]; a bare one [`BARE_WAIT`] later),
//! taken only when it is the torrent the link names (its info hash). An item's few peers are
//! often slow to answer: its file list then comes in seconds, not after the peers' rounds.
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

/// How long one request for an item's own .torrent may take. archive.org redirects it to a data
/// server and is slow from far away at times (2 to 10 s measured, a connection not taken at
/// once now and then); it is asked alongside the peers, so it holds nothing up.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(20);

/// Tries for it: a failed request or one past [`FETCH_TIMEOUT`] is tried once again, after
/// [`RETRY_PAUSE`]; an answer that it isn't the torrent is final.
const FETCH_TRIES: u32 = 2;
const RETRY_PAUSE: Duration = Duration::from_secs(1);

/// How long a bare magnet link's peers have before its name is asked of the Archive: most
/// torrents' file lists come sooner, and their names then never leave DDM.
pub const BARE_WAIT: Duration = Duration::from_secs(5);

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

/// An Archive item's torrent with the Archive's web seed and trackers (no request made); None
/// when it isn't an item or has them already.
pub fn with_known(torrent: &[u8], base: &url::Url) -> Option<Vec<u8>> {
    identifier(torrent)?;
    let seeds: Vec<String> = web_seed(base).into_iter().collect();
    let trackers: Vec<String> = TRACKERS.iter().map(|t| (*t).to_owned()).collect();
    let with = with(torrent, &seeds, &trackers)?;
    tracing::info!("torrents: an Internet Archive item: the Archive's web seed and trackers");
    Some(with)
}

/// Whether address `url` is on the Archive: `base`'s host or one under it (its trackers are
/// `bt1.archive.org` and `bt2.archive.org`, its web seed `archive.org`).
fn on_archive(url: &str, base: &url::Url) -> bool {
    let (Ok(u), Some(home)) = (url::Url::parse(url), base.host_str()) else {
        return false;
    };
    u.host_str().is_some_and(|h| {
        let (h, home) = (h.as_bytes(), home.as_bytes());
        h.eq_ignore_ascii_case(home)
            || h.len() > home.len()
                && h[h.len() - home.len()..].eq_ignore_ascii_case(home)
                && h[h.len() - home.len() - 1] == b'.'
    })
}

/// The item an Archive web seed's address names (`…/download/<identifier>/…`), if any.
fn named_item(seed: &str) -> Option<String> {
    let u = url::Url::parse(seed).ok()?;
    let mut parts = u.path_segments()?;
    parts.by_ref().find(|p| *p == "download")?;
    parts.next().filter(|p| is_identifier(p)).map(str::to_owned)
}

/// Which item a magnet link asks the Archive for, its info hash, and how long its peers have
/// first. At once for a link that names the Archive's trackers or web seed (the item its web
/// seed names, else its name); [`BARE_WAIT`] later for a bare link (no tracker, no web seed)
/// whose name can be an identifier; never for any other link.
fn plan(magnet: &str, base: &url::Url) -> Option<(String, [u8; 20], Duration)> {
    let hash = crate::magnet::info_hash(magnet)?;
    let trackers = crate::trackers::in_magnet(magnet);
    let seeds = crate::magnet::web_seeds(magnet);
    let name = || crate::magnet::name(magnet).filter(|n| is_identifier(n));
    let theirs: Vec<&String> = seeds.iter().filter(|s| on_archive(s, base)).collect();
    if !theirs.is_empty() || trackers.iter().any(|t| on_archive(t, base)) {
        let id = theirs.iter().find_map(|s| named_item(s)).or_else(name)?;
        return Some((id, hash, Duration::ZERO));
    }
    if trackers.is_empty() && seeds.is_empty() {
        return Some((name()?, hash, BARE_WAIT));
    }
    None
}

/// Why an item's own .torrent wasn't taken.
enum NotTaken {
    /// Another torrent, none, or no such item: asking again won't change it.
    Final(String),
    /// The request failed or took too long: worth another try.
    Failed(String),
}

/// Item `id`'s own .torrent when it is torrent `info_hash`. Over HTTPS only (`local`: a test's
/// server over HTTP), at most [`MAX_FETCHED`], within [`FETCH_TIMEOUT`].
async fn fetch_own(
    client: &reqwest::Client,
    base: &url::Url,
    id: &str,
    info_hash: [u8; 20],
    local: bool,
) -> Result<Vec<u8>, NotTaken> {
    let url = own_torrent(base, id).ok_or_else(|| NotTaken::Final("no address".to_owned()))?;
    let fetch = async {
        let failed = |e| NotTaken::Failed(crate::http::failure(e));
        let mut resp = client.get(url).send().await.map_err(failed)?;
        let status = resp.status();
        if !status.is_success() {
            let why = format!("it answered {status}");
            // Busy or failing (5xx, 429): another try may do; no such item (404) won't.
            return Err(
                if status.is_server_error() || status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                    NotTaken::Failed(why)
                } else {
                    NotTaken::Final(why)
                },
            );
        }
        if !(resp.url().scheme() == "https" || local) {
            return Err(NotTaken::Final("not over HTTPS".to_owned()));
        }
        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(failed)? {
            body.extend_from_slice(&chunk);
            if body.len() > MAX_FETCHED {
                return Err(NotTaken::Final("too large".to_owned()));
            }
        }
        Ok(body)
    };
    match tokio::time::timeout(FETCH_TIMEOUT, fetch).await {
        Ok(Ok(body)) => match librqbit::torrent_from_bytes(&body).map(|t| t.info_hash.0) {
            Ok(hash) if hash == info_hash => Ok(body),
            Ok(_) => Err(NotTaken::Final(
                "another torrent (the item changed since)".to_owned(),
            )),
            Err(_) => Err(NotTaken::Final("not a torrent".to_owned())),
        },
        Ok(Err(e)) => Err(e),
        Err(_) => Err(NotTaken::Failed(format!(
            "no answer in {} s",
            FETCH_TIMEOUT.as_secs()
        ))),
    }
}

/// Item `id`'s own .torrent when it is torrent `info_hash` and that item ([`fetch_own`], a
/// failure tried again, [`FETCH_TRIES`] in all); None otherwise, said in DDM's log.
async fn taken(
    client: &reqwest::Client,
    base: &url::Url,
    id: &str,
    info_hash: [u8; 20],
    local: bool,
) -> Option<Vec<u8>> {
    let mut tries = 0;
    let why = loop {
        tries += 1;
        match fetch_own(client, base, id, info_hash, local).await {
            Ok(body) if identifier(&body).as_deref() == Some(id) => return Some(body),
            Ok(_) => break "not that item's torrent".to_owned(),
            Err(NotTaken::Final(why)) => break why,
            Err(NotTaken::Failed(why)) if tries >= FETCH_TRIES => break why,
            Err(NotTaken::Failed(_)) => tokio::time::sleep(RETRY_PAUSE).await,
        }
    };
    tracing::info!("torrents: an Internet Archive item's own torrent wasn't taken ({why})");
    None
}

/// A magnet link's torrent from the Archive, for its file list alongside the peers'
/// (`Torrents::metadata`): which links ask, and when, is [`plan`]'s. None for another link or
/// when it can't be had.
pub(crate) async fn from_archive(
    magnet: &str,
    client: Option<&reqwest::Client>,
    base: &url::Url,
    local: bool,
) -> Option<Vec<u8>> {
    let client = client?;
    let (id, hash, wait) = plan(magnet, base)?;
    tokio::time::sleep(wait).await;
    let t0 = std::time::Instant::now();
    let body = taken(client, base, &id, hash, local).await?;
    tracing::info!(
        "torrents: a magnet link's file list from the Internet Archive's own torrent ({:.1} s)",
        t0.elapsed().as_secs_f64()
    );
    Some(body)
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

    /// A link that names the Archive asks it at once, a bare one with an identifier's name a
    /// few seconds later, any other link never.
    #[test]
    fn which_magnet_links_ask_the_archive_and_when() {
        let base = url::Url::parse(ARCHIVE).unwrap();
        let hash = "2fd2895c3a0f3dfe0b26b22d1be21d5818f0c800";
        let raw = |h: &str| -> [u8; 20] {
            let mut out = [0u8; 20];
            for (i, b) in out.iter_mut().enumerate() {
                *b = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap();
            }
            out
        };
        let link = |rest: &str| format!("magnet:?xt=urn:btih:{hash}{rest}");
        let at_once = |id: &str| Some((id.to_owned(), raw(hash), Duration::ZERO));
        let tr = "&tr=http%3A%2F%2Fbt1.archive.org%3A6969%2Fannounce";
        // The Archive's tracker, its web seed (the item from its path, or from the name).
        assert_eq!(
            plan(&link(&format!("&dn=books{tr}")), &base),
            at_once("books")
        );
        assert_eq!(
            plan(
                &link("&ws=https%3A%2F%2Farchive.org%2Fdownload%2Fbooks_2%2F&dn=Some%20Books"),
                &base
            ),
            at_once("books_2")
        );
        assert_eq!(
            plan(
                &link("&ws=https%3A%2F%2Farchive.org%2Fdownload%2F&dn=books"),
                &base
            ),
            at_once("books")
        );
        // Another tracker beside the Archive's: still the Archive's item.
        assert_eq!(
            plan(
                &link(&format!("&dn=books&tr=udp%3A%2F%2Ft.example%3A1{tr}")),
                &base
            ),
            at_once("books")
        );
        // Bare: after its peers' head start.
        assert_eq!(
            plan(&link("&dn=books"), &base),
            Some(("books".to_owned(), raw(hash), BARE_WAIT))
        );
        // Never: another tracker or web seed only, a name that can't be an identifier, no
        // name, a host that only ends like the Archive's.
        for m in [
            link("&dn=books&tr=http%3A%2F%2Ft.example%2Fa"),
            link("&dn=books&ws=http%3A%2F%2Fw.example%2Fdownload%2Fbooks%2F"),
            link("&dn=Some%20Books"),
            link(""),
            link("&dn=books&tr=http%3A%2F%2Fnotarchive.org%2Fa"),
            "magnet:?dn=books".to_owned(),
        ] {
            assert_eq!(plan(&m, &base), None, "{m}");
        }
    }

    /// The item's own torrent is taken only when it is the same torrent and that item, over
    /// HTTPS unless local; an answer that it isn't is asked once, never again.
    #[tokio::test]
    async fn its_own_torrent_is_taken_only_when_it_is_the_same() {
        let item = torrent("ddm_item", &["a.pdf", "ddm_item_meta.xml"], false);
        let hash = librqbit::torrent_from_bytes(&item).unwrap().info_hash.0;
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
        // A link naming the (test's) Archive tracker asks at once.
        let link = format!(
            "magnet:?xt=urn:btih:{}&dn=ddm_item&tr=http%3A%2F%2F127.0.0.1%3A1%2Fannounce",
            librqbit::torrent_from_bytes(&item)
                .unwrap()
                .info_hash
                .as_string()
        );
        let t0 = std::time::Instant::now();
        assert_eq!(
            from_archive(&link, Some(&client), &base, true).await,
            Some(item.clone())
        );
        assert!(t0.elapsed() < BARE_WAIT, "at once");
        assert_eq!(from_archive(&link, None, &base, true).await, None);
        assert_eq!(
            taken(&client, &base, "ddm_item", hash, true).await,
            Some(item.clone())
        );
        // Over HTTP it is refused unless local (a test's server).
        assert_eq!(taken(&client, &base, "ddm_item", hash, false).await, None);
        // Another hash, an item that isn't there: one request each, no second try.
        let asked = lab.log().len();
        assert_eq!(taken(&client, &base, "ddm_item", [0; 20], true).await, None);
        assert_eq!(taken(&client, &base, "no_item", hash, true).await, None);
        assert_eq!(lab.log().len(), asked + 2);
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
        assert!(on_archive("http://bt1.archive.org:6969/announce", &base));
        assert!(on_archive("https://ARCHIVE.org/download/", &base));
        assert!(!on_archive("https://evilarchive.org/", &base));
        assert!(!on_archive("not an address", &base));
        assert_eq!(
            named_item("https://archive.org/download/x_1/a.pdf").as_deref(),
            Some("x_1")
        );
        assert_eq!(named_item("https://archive.org/download/"), None);
    }
}
