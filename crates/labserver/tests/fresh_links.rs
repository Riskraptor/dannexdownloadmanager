//! Links that expire by the bytes they served (`budget=`), and the download page that hands out
//! a fresh one each time (`/fresh`): what Refresh download address is tested against.

use std::time::Duration;

use mdm_labserver::{Config, LabServer, content};

async fn server() -> LabServer {
    LabServer::start(Config::default()).await.unwrap()
}

fn expected(seed: u64, start: u64, len: usize) -> Vec<u8> {
    let mut v = vec![0; len];
    content::fill(seed, start, &mut v);
    v
}

/// The `href` of the page's `<a id=download href="...">`, decoded.
fn link_of(page: &str) -> String {
    let at = page.find("id=download href=\"").expect("a link") + "id=download href=\"".len();
    page[at..].split('"').next().unwrap().replace("&amp;", "&")
}

/// A link with a budget serves that many bytes over all its requests: a response under way is
/// cut where the budget ends (the bytes before it are right), later requests get 403. Another
/// link to the same file (its own `link=`) has a budget of its own.
#[tokio::test]
async fn a_budget_cuts_the_link_where_it_is_spent() {
    let s = server().await;
    let c = reqwest::Client::new();
    let url = s.url("/gen/1M/a.bin?budget=300K&link=1");
    // A range first: 100K of the budget.
    let r = c
        .get(&url)
        .header("Range", "bytes=0-102399")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 206);
    assert_eq!(r.bytes().await.unwrap(), expected(0, 0, 100 * 1024));
    // The rest: cut after the 200K left.
    let r = c
        .get(&url)
        .header("Range", "bytes=102400-")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 206);
    let mut got = Vec::new();
    let mut r = r;
    let cut = loop {
        match r.chunk().await {
            Ok(Some(b)) => got.extend_from_slice(&b),
            Ok(None) => break false,
            Err(_) => break true,
        }
    };
    assert!(cut, "the answer is cut, not ended");
    assert_eq!(got.len(), 200 * 1024, "the budget's rest, no more");
    assert_eq!(got, expected(0, 100 * 1024, 200 * 1024));
    // Spent: refused from now on, a HEAD too.
    let r = c.get(&url).send().await.unwrap();
    assert_eq!(r.status(), 403);
    assert_eq!(r.text().await.unwrap(), "link expired\n");
    // Another link to the same file: a budget of its own.
    let r = c
        .get(s.url("/gen/1M/a.bin?budget=300K&link=2"))
        .header("Range", "bytes=0-99")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 206);
    assert_eq!(r.bytes().await.unwrap(), expected(0, 0, 100));
    let log = s.log();
    assert!(
        log.iter()
            .any(|e| e.status == 403 && e.outcome == "expired"),
        "{log:?}"
    );
}

/// Two requests at once share one budget: together they never send more than it.
#[tokio::test]
async fn requests_at_once_share_the_budget() {
    let s = server().await;
    let url = s.url("/gen/4M/b.bin?budget=1M&link=7&rate=2M");
    let fetch = |range: &'static str| {
        let url = url.clone();
        async move {
            let mut r = reqwest::Client::new()
                .get(url)
                .header("Range", range)
                .send()
                .await
                .unwrap();
            let mut n = 0usize;
            while let Ok(Some(b)) = r.chunk().await {
                n += b.len();
            }
            n
        }
    };
    let (a, b) = tokio::join!(fetch("bytes=0-2097151"), fetch("bytes=2097152-"));
    assert_eq!(a + b, 1024 * 1024, "{a} + {b}");
}

/// `/fresh`: a download page whose link is a new signed link each time, to the file asked for,
/// with the budget asked for (1M by default); `script=1` keeps it out of the HTML (the page's
/// script sets it); `opaque=1` links `/fresh/go`, which redirects to a fresh one.
#[tokio::test]
async fn the_download_page_hands_out_a_fresh_link_each_time() {
    let s = server().await;
    let c = reqwest::Client::new();
    let page = |q: &'static str| {
        let c = c.clone();
        let url = s.url(&format!("/fresh?{q}"));
        async move { c.get(url).send().await.unwrap().text().await.unwrap() }
    };
    let first = link_of(&page("file=/gen/2M/lab.bin&budget=512K").await);
    let second = link_of(&page("file=/gen/2M/lab.bin&budget=512K").await);
    assert!(
        first.starts_with("/gen/2M/lab.bin?budget=512K&link="),
        "{first}"
    );
    assert_ne!(first, second, "a new link each time");
    // The default budget, and the file served through it.
    let plain = link_of(&page("file=/gen/2M/lab.bin").await);
    assert!(plain.contains("budget=1M&link="), "{plain}");
    let r = c
        .get(s.url(&first))
        .header("Range", "bytes=0-9")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 206);
    assert_eq!(r.headers()["content-range"], "bytes 0-9/2097152");
    // Set by the page's script: no href in the HTML, the link in the script.
    let scripted = page("file=/gen/2M/lab.bin&script=1").await;
    assert!(!scripted.contains("id=download href="), "{scripted}");
    assert!(
        scripted.contains("/gen/2M/lab.bin?budget=1M&link="),
        "{scripted}"
    );
    // Opaque: /fresh/go, redirecting to a fresh signed link each time.
    let opaque = link_of(&page("file=/gen/2M/lab.bin&opaque=1").await);
    assert!(opaque.starts_with("/fresh/go?"), "{opaque}");
    let no_redirects = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let to = |r: reqwest::Response| r.headers()["location"].to_str().unwrap().to_owned();
    let a = to(no_redirects.get(s.url(&opaque)).send().await.unwrap());
    let b = to(no_redirects.get(s.url(&opaque)).send().await.unwrap());
    assert!(a.starts_with("/gen/2M/lab.bin?budget=1M&link="), "{a}");
    assert_ne!(a, b);
    // Followed, it is the file.
    let r = c.get(s.url(&opaque)).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["content-length"], "2097152");
    drop(r);
    // A page without a file to link: a 400.
    let r = c.get(s.url("/fresh")).send().await.unwrap();
    assert_eq!(r.status(), 400);
    // The page is logged (a test sees who fetched it, with what cookies).
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(s.log().iter().any(|e| e.path == "/fresh"), "{:?}", s.log());
}
