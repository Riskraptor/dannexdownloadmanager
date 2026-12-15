use super::fake::FakeCache;
use super::*;

/// A multi-file torrent named `name` holding `files` (5 bytes each, all in one piece).
fn torrent(name: &str, files: &[&str]) -> Vec<u8> {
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
    info.push_str(&format!("6:pieces{}e", s(&"a".repeat(20))));
    // A cache's file names its own trackers: never taken.
    format!(
        "d8:announce{}4:info{info}e",
        s("http://cache.example/announce")
    )
    .into_bytes()
}

/// Its info hash, 40 hex digits in lower case.
fn hash_of(t: &[u8]) -> String {
    librqbit::torrent_from_bytes(t)
        .unwrap()
        .info_hash
        .as_string()
}

/// DDM's own client for caches (`http::no_redirects`), its state folder never touched.
fn client() -> reqwest::Client {
    crate::http::no_redirects(&crate::Config::new(std::env::temp_dir())).unwrap()
}

const TRACKER: &str = "https://tracker.example/announce";

fn magnet_of(t: &[u8]) -> String {
    format!(
        "magnet:?xt=urn:btih:{}&dn=set&tr=https%3A%2F%2Ftracker.example%2Fannounce",
        hash_of(t)
    )
}

#[test]
fn caches_are_asked_over_https_only_by_the_hash_in_upper_case() {
    let mut hash = [0u8; 20];
    hash[0] = 0xab;
    let a = address("https://cache.example/t/{HASH}.torrent", &hash, false).unwrap();
    assert_eq!(
        a.as_str(),
        "https://cache.example/t/AB00000000000000000000000000000000000000.torrent"
    );
    assert_eq!(address("http://cache.example/{HASH}", &hash, false), None);
    assert!(address("http://127.0.0.1:9/{HASH}", &hash, true).is_some());
    assert_eq!(address("ftp://cache.example/{HASH}", &hash, true), None);
    for c in CACHES {
        assert!(address(c, &hash, false).is_some(), "{c}");
    }
    assert_eq!(hosts(), ["itorrents.net"]);
}

/// The cached file is taken when it is the torrent asked: its info dictionary byte for byte,
/// with the link's trackers, not the cache's.
#[tokio::test]
async fn a_cached_torrent_is_taken_with_the_links_own_trackers() {
    let t = torrent("set", &["a.txt", "b/c.txt"]);
    let cache = FakeCache::start(vec![t.clone()], Vec::new()).await;
    let got = from_caches(
        &magnet_of(&t),
        Some(&client()),
        &[cache.template("ok")],
        true,
        FETCH_TIMEOUT,
    )
    .await
    .expect("taken");
    assert_eq!(hash_of(&got), hash_of(&t));
    assert_eq!(crate::trackers::listed(&got), [TRACKER]);
    let files: Vec<String> = crate::files_from_bytes(&got)
        .unwrap()
        .iter()
        .map(|f| f.path.to_string_lossy().replace('\\', "/"))
        .collect();
    assert_eq!(files, ["a.txt", "b/c.txt"]);
    assert_eq!(
        cache.asked(),
        [format!("/ok/{}.torrent", hash_of(&t).to_ascii_uppercase())]
    );
    // Asked of two, one without it: the one that has it.
    let got = from_caches(
        &magnet_of(&t),
        Some(&client()),
        &[cache.template("html"), cache.template("ok")],
        true,
        FETCH_TIMEOUT,
    )
    .await;
    assert_eq!(got.map(|g| hash_of(&g)), Some(hash_of(&t)));
}

/// Another torrent, a web page, a challenge, a redirect, no file, a file too large, no answer
/// in time, unsafe names: none is taken, and the redirect is never followed.
#[tokio::test]
async fn anything_else_is_not_there() {
    let t = torrent("set", &["a.txt"]);
    let unsafe_names = torrent("set", &["../a.txt"]);
    let cache = FakeCache::start(
        vec![t.clone(), unsafe_names.clone()],
        torrent("other", &["x.txt"]),
    )
    .await;
    let ask = |how: &str, magnet: String, timeout: Duration| {
        let template = cache.template(how);
        async move { from_caches(&magnet, Some(&client()), &[template], true, timeout).await }
    };
    for how in ["wrong", "html", "challenge", "moved", "big", "nothing"] {
        assert_eq!(ask(how, magnet_of(&t), FETCH_TIMEOUT).await, None, "{how}");
    }
    let t0 = std::time::Instant::now();
    let slow = ask("slow", magnet_of(&t), Duration::from_millis(300)).await;
    assert_eq!(slow, None);
    assert!(t0.elapsed() < Duration::from_secs(5));
    // A hash it hasn't: 404.
    let unknown = format!("magnet:?xt=urn:btih:{}", "cd".repeat(20));
    assert_eq!(ask("ok", unknown, FETCH_TIMEOUT).await, None);
    assert_eq!(
        ask("ok", magnet_of(&unsafe_names), FETCH_TIMEOUT).await,
        None
    );
    // The redirect points at the file here: it was never asked for there.
    assert!(
        !cache
            .asked()
            .iter()
            .any(|p| p.starts_with("/ok/") && p.contains(&hash_of(&t).to_ascii_uppercase())),
        "{:?}",
        cache.asked()
    );
}

/// Over plain HTTP (not a test's server), a v2-only link, no client: nothing is sent.
#[tokio::test]
async fn nothing_is_sent_when_it_cant_be_asked() {
    let t = torrent("set", &["a.txt"]);
    let cache = FakeCache::start(vec![t.clone()], Vec::new()).await;
    let ok = [cache.template("ok")];
    assert_eq!(
        from_caches(&magnet_of(&t), Some(&client()), &ok, false, FETCH_TIMEOUT).await,
        None
    );
    let v2 = format!("magnet:?xt=urn:btmh:1220{}", "ab".repeat(32));
    assert_eq!(
        from_caches(&v2, Some(&client()), &ok, true, FETCH_TIMEOUT).await,
        None
    );
    assert_eq!(
        from_caches(&magnet_of(&t), None, &ok, true, FETCH_TIMEOUT).await,
        None
    );
    assert!(cache.asked().is_empty(), "{:?}", cache.asked());
}
