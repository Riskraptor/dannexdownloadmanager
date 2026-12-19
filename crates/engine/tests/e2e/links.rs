//! Links from elsewhere: a PAC script's proxy, a one-time link, a refused browser agent, links
//! handed over by the browser (#630).

use super::*;

#[tokio::test]
async fn a_pac_script_routes_through_its_proxy() {
    // The lab server stands in for the proxy: a proxy is sent the whole address and the lab
    // server answers by path, so a host that can't exist only works through the script's proxy.
    let s = server("").await;
    let port = s.url("/").parse::<url::Url>().unwrap().port().unwrap();
    let script = format!(
        "function FindProxyForURL(url, host) {{ \
           return dnsDomainIs(host, '.invalid') ? 'PROXY 127.0.0.1:{port}' : 'DIRECT'; }}"
    );
    let opts = Options {
        proxy: mdm_engine::Proxy::Pac {
            script: std::sync::Arc::from(script.as_str()),
        },
        max_connections: 1,
        ..fast_opts()
    };
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: "http://nowhere.invalid/gen/64K?seed=23".parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let out = Download::start(req, opts)
        .wait()
        .await
        .expect("downloaded through the proxy");
    let mut want = vec![0; 64 << 10];
    content::fill(23, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
}

/// #28: a one-time link (the second request for it is refused). The look Download File Info
/// makes is kept and the download reads it, with one connection or several (the others are
/// refused and connection 1 goes on alone); without it the download is refused, as reported.
#[tokio::test]
async fn a_one_time_link_is_read_from_the_kept_answer() {
    let s = server("").await;
    for (n, connections) in [(1u64, 1u32), (2, 8)] {
        let url: url::Url = s
            .url(&format!("/gen/2M/once{n}.zip?once=1&seed={n}"))
            .parse()
            .unwrap();
        let opts = Options {
            max_connections: connections,
            ..fast_opts()
        };
        let (info, kept) = mdm_engine::probe_kept(url.clone(), Default::default(), &opts)
            .await
            .unwrap();
        assert_eq!(info.size, Some(2 << 20));
        assert!(kept.is_some(), "a 200 from byte 0 is kept");
        let dir = tempfile::tempdir().unwrap();
        let req = Request {
            url: url.clone(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        };
        let out = Download::start_with(req, opts.clone(), kept)
            .wait()
            .await
            .unwrap_or_else(|e| panic!("{connections} connection(s): {e}"));
        let data = std::fs::read(&out.path).unwrap();
        let mut want = vec![0; data.len()];
        content::fill(n, 0, &mut want);
        assert!(data == want && data.len() == 2 << 20, "content");
    }
    // Asked again (the look's answer not kept): refused.
    let url: url::Url = s.url("/gen/1M/once9.zip?once=1&seed=9").parse().unwrap();
    mdm_engine::probe(url.clone(), Default::default(), &fast_opts())
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url,
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    assert!(Download::start(req, fast_opts()).wait().await.is_err());
}

/// The look's answer came through one network adapter; the download goes through another one
/// (chosen meanwhile): it asks the server again through its own, the kept answer closed.
#[tokio::test]
async fn an_answer_kept_through_another_adapter_is_not_read() {
    let s = server("").await;
    let url: url::Url = s.url("/gen/1M/kept.bin?seed=5").parse().unwrap();
    let opts = Options {
        max_connections: 1,
        ..fast_opts()
    };
    let (_, kept) = mdm_engine::probe_kept(url.clone(), Default::default(), &opts)
        .await
        .unwrap();
    assert!(kept.is_some());
    s.clear_log();
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url,
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    // 127.0.0.1 stands for the other adapter's address.
    let opts = Options {
        route: mdm_engine::Route::Bound(std::sync::Arc::new(mdm_engine::net::Binding {
            label: "another adapter".into(),
            v4: Some(std::net::Ipv4Addr::LOCALHOST),
            ..Default::default()
        })),
        ..opts
    };
    Download::start_with(req, opts, kept).wait().await.unwrap();
    assert!(!s.log().is_empty(), "read on over the first adapter");
}

/// #372: a server that refuses a browser's User-Agent with 403 (seen on a public
/// PDF) is asked once more with DDM's own, and the download goes on.
#[tokio::test]
async fn a_refused_browser_agent_is_asked_again_as_mdm() {
    let s = server("rate=20M&refuse_agent=Chrome").await;
    let browser = "Mozilla/5.0 (Windows NT 10.0) AppleWebKit/537.36 Chrome/156.0 Safari/537.36";
    let dir = tempfile::tempdir().unwrap();
    // Without the fallback, the 403 is the end of it.
    let refused = Download::start(
        Request {
            url: s.url("/gen/2M/a.bin?seed=372").parse().unwrap(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        Options {
            user_agent: browser.to_owned(),
            automatic_agent: false,
            ..fast_opts()
        },
    )
    .wait()
    .await;
    assert!(
        matches!(refused, Err(mdm_engine::Error::Status(s)) if s.as_u16() == 403),
        "{refused:?}"
    );
    // With it, the same download succeeds under DDM's agent, every connection.
    let out = Download::start(
        Request {
            url: s.url("/gen/2M/a.bin?seed=372").parse().unwrap(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        Options {
            user_agent: browser.to_owned(),
            automatic_agent: false,
            agent_fallback: Some("DDM-test".to_owned()),
            ..fast_opts()
        },
    )
    .wait()
    .await
    .expect("download succeeds after the fallback");
    assert_eq!(out.size, 2 << 20);
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("every request ends");
    let log = s.log();
    assert!(
        log.iter().any(|e| e.outcome.contains("refuse_agent")),
        "{log:?}"
    );
    assert!(
        log.iter()
            .filter(|e| e.status == 200 || e.status == 206)
            .all(|e| e.user_agent.as_deref() == Some("DDM-test")),
        "{log:?}"
    );
}

/// A download handed over by the browser: `link` with a session cookie and the page as Referer,
/// and where the browser's own download of it ended (`browser_final`).
async fn handed_over(
    link: String,
    browser_final: Option<&str>,
    dir: &std::path::Path,
) -> Result<mdm_engine::Outcome, mdm_engine::Error> {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(reqwest::header::COOKIE, "sid=1".parse().unwrap());
    headers.insert(
        reqwest::header::REFERER,
        "http://127.0.0.1/program/".parse().unwrap(),
    );
    Download::start(
        Request {
            url: link.parse().unwrap(),
            headers,
            dest: Destination::Dir(dir.to_owned()),
        },
        Options {
            browser_final: browser_final.map(|u| u.parse().unwrap()),
            ..fast_opts()
        },
    )
    .wait()
    .await
}

/// #630: a site that refuses DDM the link (FileHippo's 412) while the browser's own download of
/// it ended on another host (its CDN): the download goes on from there, without the link's
/// cookie (another host) but with the page as Referer.
#[tokio::test]
async fn a_refused_link_goes_on_where_the_browser_download_ended() {
    let s = server("rate=20M").await;
    let port = s.addr().port();
    let link = s.url("/gen/2M/fh.bin?seed=630&refuse=412");
    let cdn = format!("http://localhost:{port}/gen/2M/fh.bin?seed=630");
    let dir = tempfile::tempdir().unwrap();
    // Without the browser's address, the 412 is the end of it (what 0.5.2 did).
    let refused = handed_over(link.clone(), None, dir.path()).await;
    assert!(
        matches!(refused, Err(mdm_engine::Error::Status(s)) if s.as_u16() == 412),
        "{refused:?}"
    );
    let out = handed_over(link, Some(&cdn), dir.path())
        .await
        .expect("the download goes on where the browser's ended");
    let mut want = vec![0; 2 << 20];
    content::fill(630, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
    assert_eq!(out.path.file_name().unwrap(), "fh.bin");
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("every request ends");
    let log = s.log();
    let refused = |browser_like: bool| {
        log.iter()
            .filter(|e| e.outcome == "fault:refuse" && e.sec_fetch_mode.is_some() == browser_like)
            .count()
    };
    assert_eq!(
        refused(false),
        2,
        "the link was asked once per download: {log:?}"
    );
    // Without the browser's address, it was asked once more the way a browser connects (#668),
    // refused too; with it, the browser's address got the file first.
    let once_more = if cfg!(feature = "browser-connection") {
        1
    } else {
        0
    };
    assert_eq!(refused(true), once_more, "{log:?}");
    let served: Vec<_> = log
        .iter()
        .filter(|e| e.status == 200 || e.status == 206)
        .collect();
    assert!(!served.is_empty());
    for e in served {
        assert!(
            e.host
                .as_deref()
                .is_some_and(|h| h.starts_with("localhost")),
            "{e:?}"
        );
        assert_eq!(e.cookie, None, "the link's cookie reached another host");
        assert_eq!(e.referer.as_deref(), Some("http://127.0.0.1/program/"));
    }
}

/// #630: a one-time link the browser already spent (410) is followed on the same site, where
/// the session's cookie still goes; when the browser's address is refused too, the link's own
/// refusal is the one told.
#[tokio::test]
async fn a_spent_link_goes_on_where_the_browser_download_ended() {
    let s = server("rate=20M").await;
    let link = s.url("/gen/1M/once.bin?seed=631&once=1");
    // The browser's own download used it up.
    let spent = reqwest::get(&link).await.unwrap();
    assert_eq!(spent.status(), 200);
    drop(spent.bytes().await);
    let dir = tempfile::tempdir().unwrap();
    let final_url = s.url("/gen/1M/once.bin?seed=631&require_cookie=sid=1");
    let out = handed_over(link.clone(), Some(&final_url), dir.path())
        .await
        .expect("the download goes on where the browser's ended");
    let mut want = vec![0; 1 << 20];
    content::fill(631, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
    // Both refused: the link's 410 is told, not the other address's 403.
    let gone = s.url("/gen/1M/once.bin?seed=631&refuse=403");
    let refused = handed_over(link, Some(&gone), dir.path()).await;
    assert!(
        matches!(refused, Err(mdm_engine::Error::Status(s)) if s.as_u16() == 410),
        "{refused:?}"
    );
}

/// #13: a link that stops taking new requests while its answers are still arriving (a signed
/// link good for so many requests, or whose time runs out mid-way: WeTransfer's are signed).
/// Here it takes two: the first connection's plain GET (slow) and the second's range (fast).
/// The second ends its half first and splits the first's; that request is refused. The first
/// connection's answer, which runs to the end of the file, reads on through the part nothing
/// arrived for instead of stopping at the split for a request the link refuses: the file is
/// whole, where it used to fail at the split with 403.
#[tokio::test]
async fn answers_under_way_read_on_where_the_link_refuses_new_requests() {
    use mdm_engine::download::State;
    let s = server("").await;
    let path = "/gen/4M/spent.zip?seed=13&uses=2&rate=1M&range_rate=16M";
    let opts = Options {
        max_connections: 2,
        ..fast_opts()
    };
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url(path).parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let dl = Download::start(req, opts);
    // What it went through, told if it fails.
    let events = loop {
        let snap = dl.snapshot();
        if matches!(snap.state, State::Done | State::Failed | State::Cancelled) {
            break snap.events;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };
    let told: Vec<&str> = events.iter().map(|e| e.text.as_str()).collect();
    let out = dl
        .wait()
        .await
        .unwrap_or_else(|e| panic!("{e}; events: {told:#?}"));
    let mut want = vec![0; 4 << 20];
    content::fill(13, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("every request ends");
    let log = s.log();
    let served: Vec<_> = log.iter().filter(|e| e.status < 400).collect();
    assert_eq!(served.len(), 2, "the link's two requests: {log:#?}");
    // The parts asked for after it was spent were refused: the split was, at least.
    assert!(log.iter().any(|e| e.status == 403), "{log:#?}");
}
