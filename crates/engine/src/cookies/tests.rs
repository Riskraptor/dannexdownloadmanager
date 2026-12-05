use super::*;

fn u(s: &str) -> Url {
    Url::parse(s).unwrap()
}

/// A file as a browser add-on exports it: CRLF, a byte-order mark, comments, `#HttpOnly_`, a
/// session cookie, an expired one, decimals, an empty value, a line with spaces for tabs.
const FILE: &str = "\u{feff}# Netscape HTTP Cookie File\r\n\
# https://curl.se/docs/http-cookies.html\r\n\
\r\n\
.example.com\tTRUE\t/\tTRUE\t4102444800\tsid\tabc123\r\n\
#HttpOnly_www.example.com\tFALSE\t/account\tTRUE\t0\tauth\txyz\r\n\
.example.com\tTRUE\t/\tFALSE\t1000\told\tgone\r\n\
media.example.com\tFALSE\t/\tFALSE\t4102444800.5\tm\t1\r\n\
.example.com\tTRUE\t/\tFALSE\t0\tempty\t\r\n\
other.test FALSE / FALSE 0 o 2\r\n\
not a cookie line\r\n\
.bad.test\tTRUE\t/\tFALSE\t0\tbad;name\tv\r\n";

#[test]
fn a_cookies_txt_file_reads_with_its_quirks() {
    let c = parse_netscape(FILE);
    let names: Vec<&str> = c.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["sid", "auth", "old", "m", "empty", "o"]);
    assert_eq!(c[0].domain, "example.com");
    assert!(c[0].subdomains && c[0].secure);
    assert_eq!(c[0].expires, Some(4_102_444_800));
    // `#HttpOnly_` is a cookie, not a comment; 0 is a session cookie.
    assert_eq!(
        (c[1].domain.as_str(), c[1].path.as_str()),
        ("www.example.com", "/account")
    );
    assert!(!c[1].subdomains);
    assert_eq!(c[1].expires, None);
    assert_eq!(c[1].value, "xyz", "no CR left on the value");
    assert_eq!(c[3].expires, Some(4_102_444_800));
    assert_eq!(c[4].value, "");
    assert_eq!(c[5].domain, "other.test");
    // LF alone reads the same.
    assert_eq!(parse_netscape(&FILE.replace("\r\n", "\n")), c);
}

#[test]
fn a_pasted_header_is_for_its_site_over_https() {
    let c = from_header("example.com/members", "Cookie: a=1; b = two ;; junk; c=x=y");
    let pairs: Vec<(&str, &str)> = c
        .iter()
        .map(|c| (c.name.as_str(), c.value.as_str()))
        .collect();
    assert_eq!(pairs, [("a", "1"), ("b", "two"), ("c", "x=y")]);
    assert!(
        c.iter()
            .all(|c| c.domain == "example.com" && c.subdomains && c.secure && c.path == "/members")
    );
    let plain = from_header("http://*.example.com:8080/", "a=1");
    assert_eq!(
        (plain[0].domain.as_str(), plain[0].secure),
        ("example.com", false)
    );
    assert!(from_header("", "a=1").is_empty());
}

#[test]
fn cookies_go_only_where_they_belong() {
    let jar = Jar::new(parse_netscape(FILE));
    // The domain's cookie at its subdomains, the host-only one at its host and path only.
    assert_eq!(
        jar.header_for(&u("https://www.example.com/account/x"))
            .as_deref(),
        Some("auth=xyz; sid=abc123; empty=")
    );
    assert_eq!(
        jar.header_for(&u("https://dl.example.com/f.zip"))
            .as_deref(),
        Some("sid=abc123; empty=")
    );
    // Path rules: /accounts isn't under /account.
    assert!(
        !jar.header_for(&u("https://www.example.com/accounts"))
            .unwrap()
            .contains("auth")
    );
    // Secure ones never over plain http; expired ones never.
    assert_eq!(
        jar.header_for(&u("http://dl.example.com/")).as_deref(),
        Some("empty=")
    );
    assert!(
        !jar.header_for(&u("https://example.com/"))
            .unwrap()
            .contains("old")
    );
    // Host-only: not at its subdomains.
    assert!(
        jar.header_for(&u("https://x.media.example.com/"))
            .is_none_or(|h| !h.contains("m="))
    );
    // Another site, a look-alike, a parent, ftp: nothing.
    for other in [
        "https://example.org/",
        "https://badexample.com/",
        "https://com/",
        "ftp://example.com/",
    ] {
        assert_eq!(jar.header_for(&u(other)), None, "{other}");
        assert!(!jar.has_for(&u(other)), "{other}");
    }
    assert!(jar.has_for(&u("https://example.com/")));
}

#[test]
fn the_browsers_own_cookies_win_over_the_same_names() {
    let jar = Jar::new(from_header("example.com", "sid=mine; extra=1"));
    let mut h = HeaderMap::new();
    h.insert(header::COOKIE, HeaderValue::from_static("sid=browser"));
    jar.attach(&mut h, &u("https://example.com/"));
    assert_eq!(h[header::COOKIE], "sid=browser; extra=1");
    let mut none = HeaderMap::new();
    jar.attach(&mut none, &u("https://elsewhere.test/"));
    assert!(none.get(header::COOKIE).is_none());
    // Attached twice, the same.
    jar.attach(&mut h, &u("https://example.com/"));
    assert_eq!(h[header::COOKIE], "sid=browser; extra=1");
}

#[test]
fn a_helper_gets_the_sites_cookies_only() {
    let mut all = parse_netscape(FILE);
    all.extend(from_header("elsewhere.test", "z=1"));
    let jar = Jar::new(all);
    let names = |url: &str| {
        jar.for_site(&u(url))
            .into_iter()
            .map(|c| c.name)
            .collect::<Vec<_>>()
    };
    // The site's (its subdomains' too: the helper asks them), never the expired one or another
    // site's.
    assert_eq!(
        names("https://www.example.com/watch"),
        ["sid", "auth", "m", "empty"]
    );
    assert_eq!(names("https://elsewhere.test/v"), ["z"]);
    assert!(names("https://example.org/").is_empty());
    let text = netscape(&jar.for_site(&u("https://example.com/")));
    assert!(text.starts_with("# Netscape HTTP Cookie File\n"));
    assert!(text.contains(".example.com\tTRUE\t/\tTRUE\t4102444800\tsid\tabc123\n"));
    assert!(text.contains("www.example.com\tFALSE\t/account\tTRUE\t0\tauth\txyz\n"));
    // What it writes reads back the same.
    assert_eq!(
        parse_netscape(&text),
        jar.for_site(&u("https://example.com/"))
    );
}

#[test]
fn related_sites_and_patterns() {
    assert!(related("example.com", "www.example.com"));
    assert!(related(".Example.com", "example.com"));
    assert!(related("cdn.example.com", "example.com"));
    assert!(!related("com", "example.com"));
    assert!(!related("ample.com", "example.com"));
    assert!(!related("example.org", "example.com"));
    assert_eq!(
        site_parts("HTTPS://*.Example.COM:8443/a/b*"),
        ("example.com".into(), "/a/b".into(), false)
    );
    assert_eq!(
        site_parts("http://[::1]:80"),
        ("::1".into(), "/".into(), true)
    );
}

#[test]
fn values_never_reach_debug() {
    let jar = Jar::new(from_header("example.com", "sid=SECRET"));
    assert!(!format!("{jar:?} {:?}", from_header("example.com", "sid=SECRET")).contains("SECRET"));
}
