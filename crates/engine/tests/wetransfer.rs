//! A WeTransfer link downloads the file behind its page: the site's names resolve to a small
//! server that answers as the site does, over plain http on its own port.

mod raw_server;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use mdm_engine::{Error, Options, Refusal, ServiceFault};
use raw_server::*;

const ZIP: &str = "200 OK\r\nContent-Type: application/zip\r\n\
                   Content-Disposition: attachment; filename=\"Holiday.zip\"";

/// The site, its file's address given by `api`; and how often that was asked.
async fn site(
    api: impl Fn(usize, &str) -> Vec<u8> + Send + Sync + 'static,
) -> (Server, Arc<AtomicUsize>, Options) {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    let s = Server::start(move |a| {
        let host = a.header("host").unwrap_or_default().to_owned();
        let port = host.rsplit(':').next().unwrap_or_default().to_owned();
        let path = a.0.split(' ').nth(1).unwrap_or_default();
        match (host.split(':').next(), path) {
            (Some("we.tl"), "/t-short1") => answer(
                &format!(
                    "302 Found\r\nLocation: http://wetransfer.com:{port}/downloads/0a1b2c/9f8e7d\
                     \r\nContent-Length: 0"
                ),
                b"",
            ),
            (Some("we.tl"), _) => answer(
                &format!(
                    "302 Found\r\nLocation: http://www.wetransfer.com:{port}/redirect/error\
                     \r\nContent-Length: 0"
                ),
                b"",
            ),
            (Some("wetransfer.com"), "/api/v4/transfers/0a1b2c/download") if a.is_post() => {
                api(count.fetch_add(1, Ordering::SeqCst), &port)
            }
            (Some("download.wetransfer.com"), "/file/holiday.zip?token=1") => {
                answer(&format!("{ZIP}\r\nContent-Length: 3000"), &[7; 3000])
            }
            // Its pages.
            _ => answer(
                "200 OK\r\nContent-Type: text/html\r\nContent-Length: 19",
                b"<!doctype html><p>a",
            ),
        }
    })
    .await;
    let here = || vec!["127.0.0.1".parse().unwrap()];
    let names = [
        "we.tl",
        "wetransfer.com",
        "www.wetransfer.com",
        "download.wetransfer.com",
    ];
    let opts = Options {
        hosts: names.iter().map(|n| (n.to_string(), here())).collect(),
        max_connections: 1,
        max_retries: 1,
        ..Options::default()
    };
    (s, asked, opts)
}

fn port(s: &Server) -> &str {
    s.base.rsplit(':').next().unwrap()
}

fn gives(port: &str) -> Vec<u8> {
    let body = format!(
        "{{\"direct_link\":\"http://download.wetransfer.com:{port}/file/holiday.zip?token=1\"}}"
    );
    answer(
        &format!(
            "200 OK\r\nContent-Type: application/json\r\nContent-Length: {}",
            body.len()
        ),
        body.as_bytes(),
    )
}

#[tokio::test]
async fn a_transfers_link_downloads_its_file() {
    let (s, asked, opts) = site(|_, port| gives(port)).await;
    let port = port(&s);
    for link in [
        format!("http://wetransfer.com:{port}/downloads/0a1b2c/9f8e7d"),
        format!("http://we.tl:{port}/t-short1"),
    ] {
        let got = get(link.clone(), opts.clone()).await;
        assert_eq!(got.file(), &[7; 3000][..], "{link}");
        // The file's address, which needs no login, isn't written down.
        assert!(
            !got.events.iter().any(|e| e.contains("token=")),
            "{:?}",
            got.events
        );
        let (info, _) = mdm_engine::probe_kept(link.parse().unwrap(), Default::default(), &opts)
            .await
            .unwrap();
        assert_eq!(info.file_name, "Holiday.zip");
        assert_eq!(info.size, Some(3000));
    }
    assert_eq!(asked.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn a_transfer_that_is_over_or_wants_its_page_says_so() {
    let (s, _, opts) = site(|n, _| {
        let status = ["404 Not Found", "403 Forbidden"][n.min(1)];
        answer(&format!("{status}\r\nContent-Length: 2"), b"{}")
    })
    .await;
    let port = port(&s);
    let page = format!("http://wetransfer.com:{port}/downloads/0a1b2c/9f8e7d");
    let gone = |e: &Error| {
        matches!(
            e,
            Error::Refused(Refusal::Service {
                fault: ServiceFault::FileUnavailable,
                ..
            })
        )
    };
    let e = get(page.clone(), opts.clone()).await.out.unwrap_err();
    assert!(gone(&e), "{e}");
    let e = get(page, opts.clone()).await.out.unwrap_err();
    assert!(
        matches!(&e, Error::Refused(Refusal::NeedsBrowser { site }) if site == "WeTransfer"),
        "{e}"
    );
    let e = get(format!("http://we.tl:{port}/t-over99"), opts).await;
    let e = e.out.unwrap_err();
    assert!(gone(&e), "{e}");
}
