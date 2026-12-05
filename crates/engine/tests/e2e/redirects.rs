//! Redirects and links: every kind of redirect, cookies kept to their hosts, signed links
//! refreshed or expired, dead links, a web page instead of the file.

use super::*;

#[tokio::test]
async fn cookies_do_not_follow_a_cross_host_redirect() {
    let s = server("").await;
    let port = s.addr().port();
    // 127.0.0.1 redirects to localhost: another host, as when a site hands off to a CDN.
    let target = format!("http://localhost:{port}/gen/2M/r.bin?seed=3");
    let path = format!(
        "/redirect?to={}",
        target
            .replace(':', "%3A")
            .replace('/', "%2F")
            .replace('?', "%3F")
            .replace('=', "%3D")
    );
    let dir = tempfile::tempdir().unwrap();
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(reqwest::header::COOKIE, "sid=secret".parse().unwrap());
    let req = Request {
        url: s.url(&path).parse().unwrap(),
        headers,
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let out = Download::start(req, fast_opts()).wait().await.unwrap();
    let mut want = vec![0; 2 << 20];
    content::fill(3, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let log = s.log();
    assert!(!log.is_empty());
    assert!(
        log.iter().all(|e| e.cookie.is_none()),
        "the cookie for 127.0.0.1 reached localhost: {:?}",
        log.iter().map(|e| &e.cookie).collect::<Vec<_>>()
    );
}

/// `/redirect?to=<target>` with the target percent-encoded.
fn redirect_path(target: &str) -> String {
    let enc: String = target
        .chars()
        .map(|c| match c {
            ':' => "%3A".to_owned(),
            '/' => "%2F".to_owned(),
            '?' => "%3F".to_owned(),
            '=' => "%3D".to_owned(),
            '&' => "%26".to_owned(),
            c => c.to_string(),
        })
        .collect();
    format!("/redirect?to={enc}")
}

/// Every kind of redirect in one chain (#28): 301, 307, a page with a meta refresh (and a wait),
/// 308, then a page with a `Refresh` header that sets a cookie, and the file; named by its own
/// address, its wait kept, the cookie on every connection.
#[tokio::test]
async fn every_kind_of_redirect_is_followed() {
    let s = server("").await;
    let enc = |u: &str| url::form_urlencoded::byte_serialize(u.as_bytes()).collect::<String>();
    // At 4 MB/s a connection: long enough for the others to be opened (a small file that comes
    // at once stays on one connection, `ramp`).
    let file = s.url("/gen/8M/the-real-name.bin?seed=31&rate=4M");
    let header_page = s.url(&format!(
        "/hop?how=header&cookie={}&to={}",
        enc("step=2"),
        enc(&file)
    ));
    let to_header_page = s.url(&format!("/redirect?code=308&to={}", enc(&header_page)));
    let meta_page = s.url(&format!("/hop?how=meta&wait=1&to={}", enc(&to_header_page)));
    let to_meta_page = s.url(&format!("/redirect?code=307&to={}", enc(&meta_page)));
    let start = format!("/redirect?code=301&to={}", enc(&to_meta_page));

    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url(&start).parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let started = std::time::Instant::now();
    let out = Download::start(req, fast_opts()).wait().await.unwrap();
    // The meta page's 1-second wait was kept.
    assert!(started.elapsed() >= std::time::Duration::from_secs(1));
    assert_eq!(out.path.file_name().unwrap(), "the-real-name.bin");
    let mut want = vec![0; 8 << 20];
    content::fill(31, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let log = s.log();
    // Several connections fetched the file, every one with the page's cookie.
    assert!(log.len() > 1, "one connection only: {}", log.len());
    assert!(
        log.iter().all(|e| e.cookie.as_deref() == Some("step=2")),
        "the page's cookie went on to the file: {:?}",
        log.iter().map(|e| &e.cookie).collect::<Vec<_>>()
    );
}

/// A web page that leads nowhere is the download itself, asked for again after the look.
#[tokio::test]
async fn a_plain_web_page_is_still_downloaded() {
    let s = server("").await;
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/8K/page.html?seed=32").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let out = Download::start(req, fast_opts()).wait().await.unwrap();
    assert_eq!(out.size, 8 << 10);
}

#[tokio::test]
async fn signed_links_that_expire_while_downloading_are_refreshed() {
    // Each redirect hands out a link good for 4 requests; connections drop every 256 KB, so they
    // keep asking for new ranges after their link expired. Counted in requests, not time (#201:
    // a link valid for 400 ms could expire on a starved CPU before the refresh that asked for it
    // had used it, and the download failed with LinkExpired).
    let s = server("rate=1M&drop_after=256K").await;
    let target = s.url("/gen/4M/signed.bin?seed=23");
    let path = format!("{}&uses=4", redirect_path(&target));
    let opts = Options {
        max_connections: 4,
        ..fast_opts()
    };
    let (log, size) = fetch(&s, &path, 23, opts).await;
    assert_eq!(size, 4 << 20);
    assert!(
        log.iter().any(|e| e.outcome == "expired"),
        "a link expired during the download"
    );
}

#[tokio::test]
async fn a_link_that_cannot_be_refreshed_reports_link_expired() {
    let s = server("rate=1M").await;
    let target = s.url("/gen/8M/x.bin?seed=24");
    let (_dir, state) = paused(&s, &redirect_path(&target)).await;
    // The stored link has expired and the original address is gone too.
    let mut saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    saved.final_url = format!("{target}&expires=1").parse().unwrap();
    saved.url = s.url("/gone").parse().unwrap();
    std::fs::write(&state, serde_json::to_vec(&saved).unwrap()).unwrap();
    let err = Download::resume(state.clone(), Default::default(), fast_opts())
        .unwrap()
        .wait()
        .await
        .unwrap_err();
    assert!(matches!(err, mdm_engine::Error::LinkExpired), "{err}");
    assert!(state.exists(), "the data is kept for a fresh address");
}

#[tokio::test]
async fn resume_follows_the_original_address_when_the_redirected_one_expired() {
    let s = server("rate=1M").await;
    let target = s.url("/gen/8M/e.bin?seed=14");
    let (_dir, state) = paused(&s, &redirect_path(&target)).await;
    // The signed CDN link has expired: the stored final address now answers 404.
    let mut saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    assert_ne!(saved.url, saved.final_url, "the download was redirected");
    saved.final_url = s.url("/expired-link").parse().unwrap();
    std::fs::write(&state, serde_json::to_vec(&saved).unwrap()).unwrap();
    let out = Download::resume(state, Default::default(), fast_opts())
        .unwrap()
        .wait()
        .await
        .expect("resumed from the refreshed address");
    let mut want = vec![0; 8 << 20];
    content::fill(14, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
}

#[tokio::test]
async fn a_dead_link_fails_fast_instead_of_retrying() {
    let s = server("rate=1M").await;
    let (_dir, state) = paused(&s, "/gen/8M/d.bin?seed=15").await;
    // The address now answers 404 (and there is no other address to fall back to); the server
    // logs it ("gone" is no size).
    let mut saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    let gone: url::Url = s.url("/gen/gone/d.bin").parse().unwrap();
    saved.url = gone.clone();
    saved.final_url = gone;
    std::fs::write(&state, serde_json::to_vec(&saved).unwrap()).unwrap();
    s.clear_log();
    // Default options: a retry would wait 1 s first, then longer.
    let err = Download::resume(state, Default::default(), Options::default())
        .unwrap()
        .wait()
        .await
        .unwrap_err();
    assert!(
        matches!(err, mdm_engine::Error::Status(s) if s.as_u16() == 404),
        "{err}"
    );
    asked_once(&s).await;
}

/// Every request the server got since its log was cleared asks for another part: nothing was
/// asked again, so nothing was retried. Counted, not timed (#201: a 3 s budget, against the 1 s
/// a first retry waits, failed on a starved CPU).
async fn asked_once(s: &LabServer) {
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("every request ends");
    let log = s.log();
    let asked: Vec<_> = log
        .iter()
        .map(|e| (e.range.clone(), e.status, e.outcome.clone()))
        .collect();
    let mut ranges: Vec<_> = log.iter().map(|e| e.range.clone()).collect();
    ranges.sort();
    ranges.dedup();
    assert!(!log.is_empty(), "nothing was asked");
    assert_eq!(ranges.len(), log.len(), "a part was asked again: {asked:?}");
}

#[tokio::test]
async fn a_web_page_instead_of_the_file_stops_the_resume() {
    let s = server("rate=1M").await;
    let (_dir, state) = paused(&s, "/gen/8M/w.bin?seed=16").await;
    // The link now leads to a sign-in page.
    with_faults(&state, "html=true");
    s.clear_log();
    // Default options: a retry would wait 1 s first, then longer.
    let err = Download::resume(state.clone(), Default::default(), Options::default())
        .unwrap()
        .wait()
        .await
        .unwrap_err();
    assert!(matches!(err, mdm_engine::Error::GotWebPage), "{err}");
    asked_once(&s).await;
    assert!(state.exists(), "the data is kept for a later resume");
}

#[tokio::test]
async fn cookies_are_sent_to_their_own_host() {
    let s = server("").await;
    let dir = tempfile::tempdir().unwrap();
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(reqwest::header::COOKIE, "sid=secret".parse().unwrap());
    let req = Request {
        url: s.url("/gen/2M/c.bin?seed=4").parse().unwrap(),
        headers,
        dest: Destination::Dir(dir.path().to_owned()),
    };
    Download::start(req, fast_opts()).wait().await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(
        s.log()
            .iter()
            .all(|e| e.cookie.as_deref() == Some("sid=secret"))
    );
}

/// The person's own cookies (Options → Sites Logins, `mdm_engine::cookies`) go to the hosts they
/// belong to only: a redirect from 127.0.0.1 to localhost is followed with localhost's (reqwest
/// alone would have sent none there), never with 127.0.0.1's, and every connection to localhost
/// carries them. Path, secure and expiry rules hold.
#[tokio::test]
async fn own_cookies_go_only_to_their_hosts() {
    let s = server("").await;
    let port = s.addr().port();
    let target = format!("http://localhost:{port}/gen/4M/r.bin?seed=5&rate=2M");
    let jar = mdm_engine::cookies::Jar::new(mdm_engine::cookies::parse_netscape(
        "localhost\tFALSE\t/gen\tFALSE\t0\tsid\tmine\n\
         127.0.0.1\tFALSE\t/\tFALSE\t0\tfirst\tfor-127\n\
         localhost\tFALSE\t/elsewhere\tFALSE\t0\tpath\tnot-here\n\
         localhost\tFALSE\t/\tTRUE\t0\tsecure\thttps-only\n\
         localhost\tFALSE\t/\tFALSE\t1000\told\texpired\n",
    ));
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url(&redirect_path(&target)).parse().unwrap(),
        headers: reqwest::header::HeaderMap::new(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let opts = Options {
        cookies: Some(std::sync::Arc::new(jar)),
        ..fast_opts()
    };
    let out = Download::start(req, opts).wait().await.unwrap();
    let mut want = vec![0; 4 << 20];
    content::fill(5, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let log = s.log();
    let at = |host: &str| -> Vec<Option<String>> {
        log.iter()
            .filter(|e| e.host.as_deref().is_some_and(|h| h.starts_with(host)))
            .map(|e| e.cookie.clone())
            .collect()
    };
    // The redirect itself isn't in the server's log (`Jar::header_for` covers 127.0.0.1's own);
    // every request to localhost is, the first one included: localhost's cookie only.
    let file = at("localhost");
    assert!(
        file.len() > 1 && file.iter().all(|c| c.as_deref() == Some("sid=mine")),
        "{file:?}"
    );
}
