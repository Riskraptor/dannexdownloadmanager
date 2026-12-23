use super::*;
use std::time::{Duration, Instant};

fn known(id: u64, name: &str, size: Option<u64>) -> Known {
    Known {
        id,
        name: name.into(),
        size,
        validators: Default::default(),
    }
}

fn seen(name: Option<&str>, size: Option<u64>) -> Seen {
    Seen {
        name: name.map(Into::into),
        size,
        ..Default::default()
    }
}

const MB: u64 = 1024 * 1024;

/// The same name and size: that download's. The name as the site gives it, its case aside, and
/// without the number DDM gave a second copy.
#[test]
fn the_same_name_and_size_take_the_link() {
    let waiting = [
        known(1, "setup.exe", Some(30 * MB)),
        known(2, "Movie (2).mkv", Some(700 * MB)),
    ];
    assert_eq!(
        verdict(&waiting, &seen(Some("setup.exe"), Some(30 * MB)), None),
        Verdict::Take(1)
    );
    assert_eq!(
        verdict(&waiting, &seen(Some("movie.MKV"), Some(700 * MB)), None),
        Verdict::Take(2)
    );
    // Another file: none of theirs.
    assert_eq!(
        verdict(&waiting, &seen(Some("other.zip"), Some(5 * MB)), None),
        Verdict::No
    );
    // Another name of the same size, both named: not taken on the size alone.
    assert_eq!(
        verdict(&waiting, &seen(Some("other.exe"), Some(30 * MB)), None),
        Verdict::No
    );
    assert!(matching::same_name("a (12).zip", "A.zip"));
    assert!(!matching::same_name("a (x).zip", "a.zip"));
    assert!(matching::same_name(
        "Report: final?.pdf",
        "Report_ final_.pdf"
    ));
}

/// The same name of another size is asked about, with both sizes.
#[test]
fn the_same_name_of_another_size_is_asked_about() {
    let waiting = [known(1, "setup.exe", Some(30 * MB))];
    assert_eq!(
        verdict(&waiting, &seen(Some("setup.exe"), Some(31 * MB)), None),
        Verdict::Differs {
            id: 1,
            theirs: 31 * MB,
            ours: 30 * MB
        }
    );
    // Another download of that name and the right size, waiting too: that one's.
    let two = [
        known(1, "setup.exe", Some(30 * MB)),
        known(2, "setup (1).exe", Some(31 * MB)),
    ];
    assert_eq!(
        verdict(&two, &seen(Some("setup.exe"), Some(31 * MB)), None),
        Verdict::Take(2)
    );
}

/// A link that doesn't name its file (a script's address): its size alone, when only one
/// waiting download has it and it is no small file.
#[test]
fn a_nameless_link_by_its_size_alone_when_only_one_has_it() {
    let waiting = [
        known(1, "a.iso", Some(600 * MB)),
        known(2, "b.zip", Some(9 * MB)),
    ];
    for name in [None, Some("download.php"), Some("get")] {
        assert_eq!(
            verdict(&waiting, &seen(name, Some(9 * MB)), None),
            Verdict::Take(2),
            "{name:?}"
        );
    }
    // Two of that size: whose it is, nobody can say.
    let twins = [
        known(1, "a.zip", Some(9 * MB)),
        known(2, "b.zip", Some(9 * MB)),
    ];
    assert_eq!(
        verdict(&twins, &seen(None, Some(9 * MB)), None),
        Verdict::No
    );
    // A small file's size says too little.
    let small = [known(1, "a.txt", Some(1000))];
    assert_eq!(verdict(&small, &seen(None, Some(1000)), None), Verdict::No);
    assert!(!matching::names_a_file("download.php"));
    assert!(!matching::names_a_file("get"));
    assert!(!matching::names_a_file(".htaccess"));
    assert!(matching::names_a_file("movie.mkv"));
}

/// The same size and the same version (ETag, Last-Modified) whatever the name: the same file.
#[test]
fn the_same_version_and_size_take_it_whatever_the_name() {
    let mut w = known(1, "a.bin", Some(5 * MB));
    w.validators.etag = Some("\"abc\"".into());
    let mut s = seen(Some("renamed.bin"), Some(5 * MB));
    s.etag = Some("\"abc\"".into());
    assert_eq!(verdict(&[w.clone()], &s, None), Verdict::Take(1));
    // A weak ETag names no version.
    w.validators.etag = Some("W/\"abc\"".into());
    s.etag = Some("W/\"abc\"".into());
    assert_eq!(verdict(&[w.clone()], &s, None), Verdict::No);
    w.validators.last_modified = Some("Tue, 01 Dec 2026 10:00:00 GMT".into());
    s.last_modified = Some("Tue, 01 Dec 2026 10:00:00 GMT".into());
    assert_eq!(verdict(&[w], &s, None), Verdict::Take(1));
}

/// A link pasted for one download: the same size takes it, a size not known too; another size
/// is asked about; the other waiting downloads aren't looked at.
#[test]
fn a_link_pasted_for_one_download_is_that_ones() {
    let waiting = [
        known(1, "a.bin", Some(5 * MB)),
        known(2, "b.bin", Some(7 * MB)),
    ];
    assert_eq!(
        verdict(&waiting, &seen(Some("x.bin"), Some(5 * MB)), Some(1)),
        Verdict::Take(1)
    );
    assert_eq!(
        verdict(&waiting, &seen(Some("b.bin"), Some(7 * MB)), Some(1)),
        Verdict::Differs {
            id: 1,
            theirs: 7 * MB,
            ours: 5 * MB
        }
    );
    assert_eq!(
        verdict(&waiting, &seen(Some("x.bin"), None), Some(2)),
        Verdict::Take(2)
    );
}

/// Sizes not known: the name decides only when neither side knows one.
#[test]
fn without_sizes_the_name_alone_when_neither_knows_one() {
    assert_eq!(
        verdict(&[known(1, "a.bin", None)], &seen(Some("a.bin"), None), None),
        Verdict::Take(1)
    );
    assert_eq!(
        verdict(
            &[known(1, "a.bin", None)],
            &seen(Some("a.bin"), Some(5)),
            None
        ),
        Verdict::Take(1)
    );
    assert_eq!(
        verdict(
            &[known(1, "a.bin", Some(5))],
            &seen(Some("a.bin"), None),
            None
        ),
        Verdict::No
    );
}

fn url(s: &str) -> url::Url {
    url::Url::parse(s).unwrap()
}

/// Signed addresses' ends, as their parameters say.
#[test]
fn signed_addresses_say_when_they_end() {
    use expiry::signed_expiry;
    // AWS Signature Version 4: 2026-12-02 10:15:00 UTC + one hour.
    let at = 1_796_206_500;
    assert_eq!(
        signed_expiry(&url(
            "https://b.s3.amazonaws.com/f.zip?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Date=20261202T101500Z&X-Amz-Expires=3600&X-Amz-Signature=ab"
        )),
        Some(at + 3600)
    );
    assert_eq!(
        signed_expiry(&url(
            "https://storage.googleapis.com/b/f.zip?X-Goog-Date=20261202T101500Z&X-Goog-Expires=60"
        )),
        Some(at + 60)
    );
    // Azure: its end as a date.
    assert_eq!(
        signed_expiry(&url(
            "https://a.blob.core.windows.net/c/f.zip?sv=2022-11-02&se=2026-12-02T10%3A15%3A00Z&sig=x"
        )),
        Some(at)
    );
    // CloudFront and the lab's: unix seconds, or milliseconds.
    assert_eq!(
        signed_expiry(&url(
            "https://d.cloudfront.net/f.zip?Expires=1796206500&Signature=x"
        )),
        Some(at)
    );
    assert_eq!(
        signed_expiry(&url("http://127.0.0.1:9/gen/1M?expires=1796206500123")),
        Some(at)
    );
    // Akamai's token.
    assert_eq!(
        signed_expiry(&url(
            "https://cdn.test/f.mp4?hdnts=st=1796200000~exp=1796206500~acl=/*~hmac=ab"
        )),
        Some(at)
    );
    // Not signed: an id, a page number.
    assert_eq!(signed_expiry(&url("https://x.test/get?id=5&e=2")), None);
    assert_eq!(signed_expiry(&url("https://x.test/a.zip")), None);
}

/// Which failures an expired link explains.
#[test]
fn expired_links_are_told_by_the_failure_or_the_address() {
    use mdm_engine::Error;
    use reqwest::StatusCode;
    let plain = url("https://x.test/a.zip");
    let now = 1_796_206_500;
    for (failure, yes) in [
        (Error::Status(StatusCode::FORBIDDEN), true),
        (Error::Status(StatusCode::NOT_FOUND), true),
        (Error::Status(StatusCode::GONE), true),
        (Error::LinkExpired, true),
        (Error::GotWebPage, true),
        (Error::GotMessage("expired".into()), true),
        (Error::Status(StatusCode::UNAUTHORIZED), false),
        (Error::DiskFull, false),
        (Error::BotCheck, false),
    ] {
        assert_eq!(expired(Some(&failure), &plain, now), yes, "{failure:?}");
    }
    assert!(!expired(None, &plain, now), "finished, or stopped");
    // A signed address past its end: whatever the failure said.
    let signed = url("https://d.cloudfront.net/f.zip?Expires=1796206000&Signature=x");
    assert!(expired(Some(&Error::ShortBody), &signed, now));
    assert!(!expired(Some(&Error::ShortBody), &signed, 1_796_205_000));
}

fn row(status: crate::model::Status) -> crate::model::Item {
    let mut i = crate::model::Item::new(
        1,
        url("https://x.test/a.zip"),
        std::path::PathBuf::from("a.zip"),
        crate::model::Category::General,
    );
    i.status = status;
    i
}

/// Offered on a failed web download whose link expired, nowhere else.
#[test]
fn offered_on_a_failed_download_whose_link_expired() {
    use crate::model::Status;
    let mut item = row(Status::Error);
    assert!(!offered(&item), "another failure");
    item.link_expired = true;
    assert!(offered(&item));
    for status in [Status::Stopped, Status::Complete, Status::Downloading] {
        item.status = status;
        assert!(!offered(&item), "{status:?}");
    }
    item.status = Status::Error;
    item.url = url("magnet:?xt=urn:btih:abc");
    assert!(!offered(&item), "not a web address");
}

fn wait(id: u64, phase: Phase, now: Instant) -> Wait {
    Wait {
        id,
        file: format!("{id}.bin"),
        size: Some(MB),
        validators: None,
        page: None,
        browser: None,
        by_itself: false,
        phase,
        since: now,
    }
}

/// Several wait at once, each with its own time; one past it gives up (and says so until its
/// notice is closed), never stuck; a taken one's notice goes by itself.
#[test]
fn waits_end_by_themselves() {
    let now = Instant::now();
    let limit = Duration::from_secs(900);
    let mut waits = Waits::default();
    waits.begin(wait(1, Phase::Waiting { opened: true }, now), now);
    waits.begin(wait(2, Phase::Looking, now), now + Duration::from_secs(60));
    assert_eq!(waits.open().count(), 2);
    assert!(waits.any_open());
    assert_eq!(status(1).as_deref(), Some("Waiting for a new address"));
    assert_eq!(status(2).as_deref(), Some("Looking for a new address..."));
    assert_eq!(waits.next_due(now, limit), Some(limit));
    // Its look found nothing: the second waits now, its time from there.
    waits.set(
        2,
        Phase::Waiting { opened: true },
        now + Duration::from_secs(120),
    );
    assert!(
        waits
            .due(now + limit - Duration::from_secs(1), limit)
            .is_empty()
    );
    assert_eq!(waits.due(now + limit, limit), [1]);
    assert_eq!(waits.get(1).unwrap().phase, Phase::GaveUp);
    assert_eq!(status(1), None, "no longer waiting");
    assert_eq!(waits.open().count(), 1);
    assert_eq!(
        waits.due(now + limit + Duration::from_secs(120), limit),
        [2]
    );
    assert!(!waits.any_open());
    assert!(waits.end(1).is_some() && waits.end(2).is_some());
    // Taken: said for a moment, then gone.
    waits.begin(wait(3, Phase::Looking, now), now);
    waits.set(
        3,
        Phase::Taken {
            at: now,
            again: false,
        },
        now,
    );
    assert_eq!(status(3), None);
    assert_eq!(waits.next_due(now, limit), Some(TAKEN_SHOWN));
    waits.due(now + TAKEN_SHOWN, limit);
    assert!(waits.all().is_empty());
    // Begun again: one wait, not two.
    waits.begin(wait(4, Phase::Looking, now), now);
    waits.begin(wait(4, Phase::Looking, now), now);
    assert_eq!(waits.all().len(), 1);
}

#[test]
fn the_wait_is_fifteen_minutes_unless_a_test_says() {
    if std::env::var_os(WAIT_ENV).is_none() {
        assert_eq!(wait_limit(), Duration::from_secs(15 * 60));
    }
}

/// The page's links that may be the file: those named so first, then nameless ones of the
/// site's (a script's address with a query), never the old address, each once.
#[test]
fn the_pages_links_to_the_file() {
    let page = url("https://host.test/files/123");
    let old = url("https://cdn.test/dl/abc/setup.exe?token=old");
    let html = r#"<base href="/files/">
        <a href="https://cdn.test/dl/abc/setup.exe?token=old">old</a>
        <a href="https://cdn.test/dl/xyz/Setup.exe?token=new">new</a>
        <a href="https://cdn.test/dl/xyz/Setup.exe?token=new">again</a>
        <a href="other.zip">another file</a>
        <a href="get.php?id=123">get it</a>
        <a href="https://ads.test/click?id=1">ad</a>
        <a href="/about">about</a>"#;
    let found: Vec<String> = page::links_to(html, &page, &old, "setup.exe")
        .into_iter()
        .map(String::from)
        .collect();
    assert_eq!(
        found,
        [
            "https://cdn.test/dl/xyz/Setup.exe?token=new",
            "https://host.test/files/get.php?id=123"
        ]
    );
}

/// A link a page keeps for its button, in a script: read as the script writes it.
#[test]
fn a_link_written_in_the_pages_script() {
    let page = url("https://host.test/file/abc/setup.exe");
    let old = url("https://cdn.test/dl/abc/setup.exe?token=old");
    let html = r#"<script>
        var ad = "https://ads.test/banner.js", old = 'https://cdn.test/dl/abc/setup.exe?token=old';
        var file = {"size": 5, "url": "https:\/\/cdn.test\/dl\/xyz\/setup.exe?token=new\u0026x=1"};
        window.http = "http"; var page = "https://host.test/file/abc/setup.exe";
        var cut = "https://cdn.test/dl/cut/setup.exe"#;
    let found = page::links_to(html, &page, &old, "setup.exe");
    let found: Vec<&str> = found.iter().map(url::Url::as_str).collect();
    assert_eq!(found, ["https://cdn.test/dl/xyz/setup.exe?token=new&x=1"]);
}

#[test]
fn the_size_in_a_content_range() {
    assert_eq!(probe::total_of("bytes 0-0/12345"), Some(12345));
    assert_eq!(probe::total_of("bytes 0-0/*"), None);
}

fn opts() -> mdm_engine::Options {
    mdm_engine::Options {
        user_agent: "DDM test".into(),
        ..Default::default()
    }
}

/// The look at a link: its size, name and version, from its first byte; a refusal and a web
/// page are no file.
#[tokio::test]
async fn a_look_at_a_link_gives_its_size_name_and_version() {
    let lab = mdm_labserver::LabServer::start(Default::default())
        .await
        .unwrap();
    let got = probe(
        url(&lab.url("/gen/3M/lab.bin?cd=Lab%20File.bin&seed=4")),
        Default::default(),
        opts(),
    )
    .await
    .unwrap();
    assert_eq!(got.size, Some(3 * MB));
    assert_eq!(got.given_name.as_deref(), Some("Lab File.bin"));
    assert_eq!(got.url_name, "lab.bin");
    assert!(got.etag.is_some() && got.last_modified.is_some());
    assert_eq!(
        got.seen(Some("browser.bin")).name.as_deref(),
        Some("Lab File.bin")
    );
    // Without a Content-Disposition: the browser's name, else the address's.
    let bare = probe(
        url(&lab.url("/gen/1M/x.bin?inline=bare")),
        Default::default(),
        opts(),
    )
    .await
    .unwrap();
    assert_eq!(bare.given_name, None);
    assert_eq!(bare.seen(Some("y.bin")).name.as_deref(), Some("y.bin"));
    assert_eq!(bare.seen(None).name.as_deref(), Some("x.bin"));
    assert!(
        probe(
            url(&lab.url("/gen/1M/a.bin?refuse=403")),
            Default::default(),
            opts()
        )
        .await
        .is_err()
    );
    assert!(
        probe(
            url(&lab.url("/gen/1M/a.bin?html=1")),
            Default::default(),
            opts()
        )
        .await
        .is_err()
    );
    // Only its first byte was asked for.
    let log = lab.log();
    assert!(
        log.iter()
            .filter(|e| e.path.starts_with("/gen/3M"))
            .all(|e| e.range.as_deref() == Some("bytes=0-0") && e.bytes_sent <= 1),
        "{log:?}"
    );
}

/// The quiet look: the page's fresh link to a file of that name and size is found; a page whose
/// link its script makes has none; a file of the same name and another size isn't taken. The
/// download's cookies go to its own site's page only.
#[tokio::test]
async fn the_page_is_looked_on_for_a_fresh_link() {
    let lab = mdm_labserver::LabServer::start(Default::default())
        .await
        .unwrap();
    let old = url(&lab.url("/gen/2M/lab.bin?budget=1K&link=old"));
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(reqwest::header::COOKIE, "session=1".parse().unwrap());
    let want = known(1, "lab.bin", Some(2 * MB));
    let look = |q: &str, want: Known| {
        let page = url(&lab.url(&format!("/fresh?{q}")));
        look_on_page(page, old.clone(), want, headers.clone(), opts())
    };
    let (found, probed) = look("file=/gen/2M/lab.bin", want.clone()).await.unwrap();
    assert!(
        found.as_str().contains("/gen/2M/lab.bin?budget=1M&link="),
        "{found}"
    );
    assert_eq!(probed.size, Some(2 * MB));
    // Behind a redirect that doesn't name the file: its server names it.
    let (found, _) = look("file=/gen/2M/lab.bin&opaque=1", want.clone())
        .await
        .unwrap();
    assert!(found.path().starts_with("/fresh/go"), "{found}");
    // Made by the page's script: nothing to find.
    assert!(
        look("file=/gen/2M/lab.bin&script=1", want.clone())
            .await
            .is_none()
    );
    // The same name, another size.
    assert!(look("file=/gen/3M/lab.bin", want).await.is_none());
    let log = lab.log();
    let pages: Vec<_> = log.iter().filter(|e| e.path == "/fresh").collect();
    assert_eq!(pages.len(), 4);
    assert!(
        pages
            .iter()
            .all(|e| e.cookie.as_deref() == Some("session=1")),
        "the download's site: its cookies"
    );
    assert!(
        log.iter()
            .filter(|e| e.path.starts_with("/gen/"))
            .all(|e| e.referer.as_deref().is_some_and(|r| r.contains("/fresh"))),
        "the page is the referrer (or the redirect it links): {log:?}"
    );
}

/// A download's cookies and login go only to its own host, never to another site's link, nor
/// from HTTPS down to HTTP.
#[test]
fn credentials_stay_on_their_site() {
    let same = |a: &str, b: &str| super::same_site(&url(a), &url(b));
    assert!(same(
        "https://files.example.com/a?t=2",
        "https://files.example.com/a?t=1"
    ));
    assert!(same(
        "https://FILES.example.com/b",
        "https://files.example.com/a"
    ));
    assert!(!same(
        "https://cdn.other.net/a",
        "https://files.example.com/a"
    ));
    assert!(!same(
        "https://cdn.example.com/a",
        "https://files.example.com/a"
    ));
    assert!(!same(
        "http://files.example.com/a",
        "https://files.example.com/a"
    ));
    assert!(same(
        "https://files.example.com/a",
        "http://files.example.com/a"
    ));
}
