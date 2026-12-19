//! A link the server refuses: asked once more over the other of IPv4 and IPv6, and where the
//! browser's own download of it ended.

mod raw_server;

use mdm_engine::{Error, Options};
use raw_server::*;

const ZIP: &str = "200 OK\r\nContent-Type: application/zip\r\nContent-Length: 3000";

/// One site on both of this computer's loopback addresses, at the same port: `six` answers over
/// IPv6, `four` over IPv4. None on a computer without IPv6.
async fn on_both(
    six: impl Fn(&Asked) -> Vec<u8> + Send + Sync + 'static,
    four: impl Fn(&Asked) -> Vec<u8> + Send + Sync + 'static,
) -> Option<(Server, Server, u16)> {
    use tokio::net::TcpListener;
    for _ in 0..20 {
        let v6 = TcpListener::bind("[::1]:0").await.ok()?;
        let port = v6.local_addr().unwrap().port();
        if let Ok(v4) = TcpListener::bind(("127.0.0.1", port)).await {
            return Some((Server::on(v6, six), Server::on(v4, four), port));
        }
    }
    None
}

fn named(host: &str) -> Options {
    Options {
        hosts: vec![(
            host.to_owned(),
            vec!["::1".parse().unwrap(), "127.0.0.1".parse().unwrap()],
        )],
        max_connections: 1,
        ..Options::default()
    }
}

/// A link signed for the address that loaded its page: refused over IPv6, the file over IPv4. The
/// next download of the site goes over IPv4 at once.
#[tokio::test]
async fn refused_over_ipv6_the_file_comes_over_ipv4() {
    let refuses = |_: &Asked| answer("403 Forbidden\r\nContent-Length: 0", b"");
    let serves = |_: &Asked| answer(ZIP, &data(3000));
    let Some((six, four, port)) = on_both(refuses, serves).await else {
        return;
    };
    let url = format!("http://signed.ddm-test.example:{port}/file.zip");
    let got = get(url.clone(), named("signed.ddm-test.example")).await;
    assert_eq!(got.file(), data(3000));
    assert!(
        got.events
            .iter()
            .any(|e| e.ends_with("asking it over IPv4")),
        "{:?}",
        got.events
    );
    assert_eq!((six.count(), four.count()), (1, 1));
    let again = get(url, named("signed.ddm-test.example")).await;
    assert_eq!(again.file(), data(3000));
    assert_eq!(
        (six.count(), four.count()),
        (1, 2),
        "remembered for the site"
    );
}

/// Refused over both: the refusal is told, each asked once.
#[tokio::test]
async fn refused_over_both_it_is_refused() {
    let refuses = |_: &Asked| answer("401 Unauthorized\r\nContent-Length: 0", b"");
    let Some((six, four, port)) = on_both(refuses, refuses).await else {
        return;
    };
    let url = format!("http://closed.ddm-test.example:{port}/file.zip");
    let got = get(url, named("closed.ddm-test.example")).await;
    assert!(
        matches!(got.out, Err(Error::Status(s)) if s.as_u16() == 401),
        "{:?}",
        got.out
    );
    assert_eq!((six.count(), four.count()), (1, 1), "{:?}", got.events);
}

/// Whatever a link the browser already used says, the place where the browser's own download ended
/// is asked.
#[tokio::test]
async fn the_browsers_address_is_asked_whatever_the_link_says() {
    for says in [
        "400 Bad Request",
        "405 Method Not Allowed",
        "409 Conflict",
        "429 Too Many Requests",
        "500 Internal Server Error",
        "403 Forbidden\r\ncf-mitigated: challenge",
        "200 OK\r\nContent-Type: text/html",
    ] {
        let s = Server::start(move |a| match a.0.contains("/spent/") {
            true => answer(says, b"<!doctype html><title>Sorry</title>"),
            false => answer(ZIP, &data(3000)),
        })
        .await;
        let opts = |known: bool| Options {
            browser_final: known.then(|| format!("{}/cdn/file.zip", s.base).parse().unwrap()),
            max_connections: 1,
            max_retries: 1,
            ..Options::default()
        };
        let link = format!("{}/spent/file.zip", s.base);
        let got = get(link.clone(), opts(true)).await;
        assert_eq!(got.file(), data(3000), "{says}");
        assert!(get(link, opts(false)).await.out.is_err(), "{says}");
    }
}
