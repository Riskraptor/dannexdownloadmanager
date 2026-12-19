//! The rules a torrent's trackers are held to, and the trackers of a .torrent changed.

use super::*;

const ONE: &[u8] = b"d8:announce9:http://a/4:infod4:name1:xee";
const TIERS: &[u8] =
    b"d8:announce9:http://a/13:announce-listll9:http://a/9:http://b/el9:http://c/ee4:infod4:name1:xee";

fn list(all: &[&str]) -> Vec<String> {
    all.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn the_trackers_are_exactly_those_given() {
    for torrent in [ONE, TIERS] {
        for all in [
            &["http://b/", "http://d/"][..],
            &["http://a/"],
            &["http://c/", "http://a/", "http://b/"],
            &[],
        ] {
            let out = set(torrent, &list(all)).unwrap();
            let mut got = listed(&out);
            let mut want = list(all);
            got.sort();
            want.sort();
            assert_eq!(got, want);
            assert!(out.ends_with(b"4:infod4:name1:xee"), "its info untouched");
        }
    }
    // Those it had keep their tiers; the same list again changes nothing.
    let out = set(TIERS, &list(&["http://b/", "http://c/", "http://d/"])).unwrap();
    assert!(String::from_utf8_lossy(&out).contains("ll9:http://b/el9:http://c/el9:http://d/ee"));
    let same = list(&["http://a/", "http://b/", "http://c/"]);
    assert_eq!(set(TIERS, &same).unwrap(), TIERS);
    assert!(set(b"not a torrent", &same).is_none());
}

#[test]
fn a_published_list_is_read() {
    let text = "udp://tracker.example:1337/announce\n\n# more\nhttp://192.168.1.1/a\r\n\
                https://t.example/announce\r\nhttps://t.example/announce\nhtml <b>\n";
    let all = from_list(text, 10);
    assert_eq!(
        all,
        [
            "udp://tracker.example:1337/announce",
            "https://t.example/announce"
        ]
    );
    assert_eq!(from_list(text, 1).len(), 1);
}

#[test]
fn local_and_odd_trackers_are_dropped() {
    for ok in [
        "http://tracker.example.org:80/announce",
        "https://t.example/announce",
        "udp://tracker.opentrackr.org:1337/announce",
        "http://8.8.8.8/announce",
    ] {
        assert!(allowed(ok, false), "{ok}");
    }
    for bad in [
        "http://127.0.0.1:8080/announce",
        "http://localhost/announce",
        "http://router.local/announce",
        "http://192.168.1.1/announce",
        "http://10.0.0.5/a",
        "http://169.254.1.1/a",
        "http://100.64.0.1/a",
        "http://[::1]/a",
        "http://[fd00::1]/a",
        "http://[::ffff:192.168.0.1]/a",
        "file:///etc/passwd",
        "wss://t.example/a",
        "not a url",
    ] {
        assert!(!allowed(bad, false), "{bad}");
    }
    assert!(
        !allowed("udp://tracker.example:1337/a", true),
        "UDP goes around the proxy"
    );
    assert!(allowed("https://t.example/a", true));
}

#[test]
fn magnets_lose_only_the_trackers_dropped() {
    let m = "magnet:?xt=urn:btih:abc&dn=x&tr=udp%3A%2F%2Ft.example%3A1337&tr=http%3A%2F%2F127.0.0.1%2Fa";
    assert_eq!(
        filter_magnet(m, false),
        "magnet:?xt=urn:btih:abc&dn=x&tr=udp%3A%2F%2Ft.example%3A1337"
    );
    assert_eq!(filter_magnet(m, true), "magnet:?xt=urn:btih:abc&dn=x");
    assert_eq!(
        in_magnet(&format!("{m}&tr=udp%3A%2F%2Ft.example%3A1337&tr=")),
        ["udp://t.example:1337", "http://127.0.0.1/a"]
    );
    assert!(in_magnet("magnet:?xt=urn:btih:abc").is_empty());
}

/// Add trackers (#39): new ones after the ones there, each once, keys still sorted, the info
/// dictionary byte for byte.
#[test]
fn trackers_are_added_after_the_ones_there() {
    let info = b"d6:lengthi5e4:name1:a12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaae";
    let s = |v: &str| format!("{}:{v}", v.len());
    let with = |head: &str| {
        let mut t = format!("d{head}4:info").into_bytes();
        t.extend(info);
        t.push(b'e');
        t
    };
    let (a, b, c) = (
        "http://a.example/announce",
        "udp://b.example:1337/announce",
        "https://c.example/announce",
    );
    let more = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();

    // Only `announce`: a list with it first, then the new ones, each a tier.
    let one = with(&format!("8:announce{}", s(a)));
    let out = add(&one, &more(&[b, a, b, " ", c])).unwrap();
    assert_eq!(
        out,
        with(&format!(
            "8:announce{}13:announce-listll{}el{}el{}ee",
            s(a),
            s(a),
            s(b),
            s(c)
        ))
    );
    assert_eq!(listed(&out), [a, b, c]);

    // A list already: kept as it is, the new one after; a comment key stays in its place.
    let listed_one = with(&format!(
        "8:announce{}13:announce-listll{}{}ee7:comment2:hi",
        s(a),
        s(a),
        s(b)
    ));
    let out = add(&listed_one, &more(&[c])).unwrap();
    assert_eq!(
        out,
        with(&format!(
            "8:announce{}13:announce-listll{}{}el{}ee7:comment2:hi",
            s(a),
            s(a),
            s(b),
            s(c)
        ))
    );

    // None at all (a magnet's): `announce` and a list.
    let bare = with("");
    let out = add(&bare, &more(&[b])).unwrap();
    assert_eq!(
        out,
        with(&format!("8:announce{}13:announce-listll{}ee", s(b), s(b)))
    );
    // Nothing new: the same bytes.
    assert_eq!(add(&out, &more(&[b])).unwrap(), out);
    assert_eq!(add(b"junk", &more(&[a])), None);

    // The hash is the same: the info bytes are untouched.
    let at = |t: &[u8]| t.windows(info.len()).position(|w| w == info).is_some();
    assert!(at(&add(&one, &more(&[c])).unwrap()));
}

/// The trackers change; the info dictionary, and so the hash, doesn't.
#[test]
fn torrents_keep_their_info_byte_for_byte() {
    let info = b"d6:lengthi5e4:name1:a12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaae";
    let s = |v: &str| format!("{}:{v}", v.len());
    let (local, udp) = ("http://127.0.0.1/announce", "udp://t.example:1337/a");
    let mut t = format!(
        "d8:announce{}13:announce-listll{}el{}ee4:info",
        s(local),
        s(local),
        s(udp)
    )
    .into_bytes();
    t.extend(info);
    t.push(b'e');
    let out = filter_torrent(&t, false).unwrap();
    let mut want = format!("d13:announce-listll{}ee4:info", s(udp)).into_bytes();
    want.extend(info);
    want.push(b'e');
    assert_eq!(out, want);
    // With a proxy nothing is left: no tracker keys at all.
    let mut bare = b"d4:info".to_vec();
    bare.extend(info);
    bare.push(b'e');
    assert_eq!(filter_torrent(&t, true).unwrap(), bare);
    assert_eq!(filter_torrent(b"not bencode", false), None);
    assert_eq!(filter_torrent(b"d4:infoi1e", false), None, "unterminated");
}

/// "This" network, the reserved ranges and IPv4 addresses written as IPv6 reach this
/// machine or go nowhere: no tracker there gets a request.
#[test]
fn this_networks_and_reserved_addresses_are_dropped() {
    for bad in [
        "http://0.0.0.1/announce",
        "http://0.255.255.254/announce",
        "http://240.0.0.1/announce",
        "http://192.0.0.170/announce",
        "http://198.18.0.1/announce",
        "http://198.19.255.254/announce",
        "http://[::7f00:1]/announce",
        "http://[64:ff9b::a00:1]/announce",
    ] {
        assert!(!allowed(bad, false), "{bad}");
    }
    // Their public neighbours still pass.
    assert!(allowed("http://192.0.1.1/announce", false));
    assert!(allowed("http://198.20.0.1/announce", false));
    assert!(allowed("http://[2001:4860:4860::8888]/announce", false));
}

/// Only the hash, the name and the trackers go on: a file range (`so=`) and anything else
/// the link carries, however its name is written, never reach librqbit.
#[test]
fn magnets_keep_only_the_parts_librqbit_gets() {
    let hash = "xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
    let tr = "tr=udp%3A%2F%2Ft.example%3A1337";
    let m = format!(
        "magnet:?{hash}&so=0-99999999999&dn=a%20b&%73o=1-99999999999&x.pe=10.0.0.1:6881&\
         ws=http%3A%2F%2F10.0.0.1%2Ff&xl=5&SO=2&{tr}&noequals&&kt=a"
    );
    let out = filter_magnet(&m, false);
    assert_eq!(out, format!("magnet:?{hash}&dn=a%20b&{tr}"));
    let read = librqbit::Magnet::parse(&out).unwrap();
    assert_eq!(read.get_select_only(), None);
    assert_eq!(read.name.as_deref(), Some("a b"));
    assert_eq!(read.trackers, ["udp://t.example:1337"]);
    // librqbit reads a link's range itself; once filtered there is none.
    let small = format!("magnet:?{hash}&so=0-3,7");
    assert_eq!(
        librqbit::Magnet::parse(&small).unwrap().get_select_only(),
        Some(vec![0, 1, 2, 3, 7])
    );
    assert_eq!(
        librqbit::Magnet::parse(&filter_magnet(&small, false))
            .unwrap()
            .get_select_only(),
        None
    );
    // A hybrid link's two hashes both stay.
    let both = format!("magnet:?{hash}&xt=urn:btmh:1220{}", "ab".repeat(32));
    assert_eq!(filter_magnet(&both, false), both);
}

#[test]
fn lowercase_base32_magnet_is_accepted_by_librqbit() {
    let link = "magnet:?xt=urn:btih:hf35t5nbi3bfw5deuy72cauk4m3effi2&tr=udp%3A%2F%2Ftracker.example.org%3A1337%2Fannounce&dn=Show.S01E04.mkv";
    assert!(librqbit::Magnet::parse(link).is_err());
    let filtered = filter_magnet(link, false);
    assert!(filtered.contains("xt=urn:btih:HF35T5NBI3BFW5DEUY72CAUK4M3EFFI2"));
    let parsed = librqbit::Magnet::parse(&filtered).expect("lowercase base32 magnet should parse");
    assert_eq!(
        parsed.as_id20().expect("btih hash").as_string(),
        "3977d9f5a146c25b7464a63fa1028ae33642951a"
    );
    assert_eq!(parsed.trackers, ["udp://tracker.example.org:1337/announce"]);
}

/// Filtering never brings a tracker in: an `announce` that a list replaced stays unused.
#[test]
fn filtering_only_takes_trackers_away() {
    let s = |v: &str| format!("{}:{v}", v.len());
    let (public, local) = ("http://t.example/announce", "http://127.0.0.1/announce");
    // The list names only trackers DDM won't ask: `announce` (not used) doesn't come back.
    let t = format!("d8:announce{}13:announce-listll{}eee", s(public), s(local));
    let out = filter_torrent(t.as_bytes(), false).unwrap();
    assert_eq!(listed(t.as_bytes()), [local]);
    assert!(listed(&out).is_empty(), "{}", String::from_utf8_lossy(&out));
    assert_eq!(out, b"de");
    // An empty tier is a list all the same.
    let t = format!("d8:announce{}13:announce-listlleee", s(public));
    assert!(listed(&filter_torrent(t.as_bytes(), false).unwrap()).is_empty());
    // With a tracker of the list kept, or no list at all, `announce` stays as it was.
    let t = format!(
        "d8:announce{}13:announce-listll{}{}eee",
        s(public),
        s(local),
        s(public)
    );
    assert_eq!(
        listed(&filter_torrent(t.as_bytes(), false).unwrap()),
        [public]
    );
    let t = format!("d8:announce{}e", s(public));
    assert_eq!(filter_torrent(t.as_bytes(), false).unwrap(), t.as_bytes());
}

/// Hosts no tracker on the internet has, each written after `scheme://` and before
/// `:6969/announce`.
const REFUSED_HOSTS: [&str; 30] = [
    "10.0.0.1",
    "127.0.0.1",
    "192.168.1.1",
    "172.16.0.1",
    "169.254.169.254",
    "0.0.0.0",
    "10.0.0.1.",
    "167772161",
    "2130706433",
    "0x0a000001",
    "0xa.0.0.1",
    "012.0.0.1",
    "0177.0.0.1",
    "127.1",
    "0",
    "%31%30.0.0.1",
    "[::1]",
    "[fd00::1]",
    "[fe80::1]",
    "[::ffff:10.0.0.1]",
    "[::ffff:a00:1]",
    "[::ffff:7f00:1]",
    "localhost",
    "LOCALHOST.",
    "tracker.localhost",
    "router.local",
    "nas.home.arpa",
    "tracker.internal",
    "nas",
    "router.",
];

/// Trackers as they are really written, which stay.
const KEPT: [&str; 7] = [
    "udp://tracker.opentrackr.org:1337/announce",
    "udp://open.stealth.si:80/announce",
    "udp://tracker.example.org.:6969/announce",
    "udp://8.8.8.8:6969/announce",
    "udp://[2001:4860:4860::8888]:6969/announce",
    "http://tracker.example.org:80/announce",
    "https://t.example/announce",
];

/// The same host gets the same answer however it is written, for every scheme, with a
/// proxy and without.
#[test]
fn hosts_written_as_addresses_are_checked_as_addresses() {
    for scheme in ["udp", "http", "https"] {
        for host in REFUSED_HOSTS {
            let t = format!("{scheme}://{host}:6969/announce");
            for proxied in [false, true] {
                assert!(!allowed(&t, proxied), "{t} (proxied: {proxied})");
            }
        }
    }
    // Forms a name never takes.
    for t in [
        "udp://010.0.0.1:6969/announce",
        "udp://0x7f.1:6969/announce",
        "udp://tracker.example.1:6969/announce",
        "udp://t%2eexample:6969/announce",
        "udp://t!example.org:6969/announce",
        "udp://a..example.org:6969/announce",
    ] {
        assert!(!allowed(t, false), "{t}");
    }
    for t in KEPT {
        assert!(allowed(t, false), "{t}");
    }
    // A proxy keeps only what goes through it (http and https), as before.
    for t in KEPT {
        assert_eq!(allowed(t, true), !t.starts_with("udp:"), "{t}");
    }
}

/// What librqbit would read from a filtered magnet: only trackers DDM may contact, however
/// the pair was written.
#[test]
fn magnets_keep_only_trackers_ddm_may_contact() {
    let enc = |s: &str| url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
    let mut m = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=x".to_owned();
    for host in REFUSED_HOSTS {
        for scheme in ["udp", "http", "https"] {
            m.push_str(&format!(
                "&tr={}",
                enc(&format!("{scheme}://{host}:6969/a"))
            ));
        }
    }
    // The pair's name encoded, or cut by a line break the parser drops.
    m.push_str("&%74r=udp%3A%2F%2F10.0.0.1%3A6969&TR=http%3A%2F%2F10.0.0.2%2Fa");
    m.push_str("&t\nr=udp%3A%2F%2F10.0.0.3%3A6969&tr=udp://167772161:6969");
    for t in KEPT {
        m.push_str(&format!("&tr={}", enc(t)));
    }
    let read = |m: &str| librqbit::Magnet::parse(m).unwrap().trackers;
    assert!(read(&m).len() > KEPT.len(), "{m}");
    assert_eq!(read(&filter_magnet(&m, false)), KEPT);
    let through_proxy: Vec<&str> = KEPT
        .into_iter()
        .filter(|t| !t.starts_with("udp:"))
        .collect();
    assert_eq!(read(&filter_magnet(&m, true)), through_proxy);
    assert_eq!(in_magnet(&filter_magnet(&m, false)), KEPT);
}

/// What librqbit would read from a filtered .torrent: only trackers DDM may contact, and
/// the same info hash.
#[test]
fn torrents_keep_only_trackers_ddm_may_contact() {
    let info = b"d6:lengthi5e4:name1:a12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaae";
    let s = |v: &str| format!("{}:{v}", v.len());
    let read = |t: &[u8]| -> Vec<String> {
        librqbit::torrent_from_bytes(t)
            .unwrap()
            .iter_announce()
            .map(|u| String::from_utf8_lossy(u.as_ref()).into_owned())
            .collect()
    };
    let hash = |t: &[u8]| librqbit::torrent_from_bytes(t).unwrap().info_hash;
    let mut refused = Vec::new();
    for host in REFUSED_HOSTS {
        for scheme in ["udp", "http", "https"] {
            refused.push(format!("{scheme}://{host}:6969/a"));
        }
    }
    // Every tracker refused, in a tier of its own and in one with a kept tracker.
    let mut list = String::from("l");
    for r in &refused {
        list.push_str(&format!("l{}e", s(r)));
    }
    for (i, k) in KEPT.iter().enumerate() {
        list.push_str(&format!("l{}{}e", s(&refused[i]), s(k)));
    }
    list.push('e');
    let mut t = format!("d8:announce{}13:announce-list{list}4:info", s(&refused[0])).into_bytes();
    t.extend(info);
    t.push(b'e');
    assert_eq!(read(&t).len(), refused.len() + 2 * KEPT.len());
    let out = filter_torrent(&t, false).unwrap();
    assert_eq!(read(&out), KEPT);
    assert_eq!(hash(&out), hash(&t));
    let through_proxy: Vec<&str> = KEPT
        .into_iter()
        .filter(|t| !t.starts_with("udp:"))
        .collect();
    assert_eq!(read(&filter_torrent(&t, true).unwrap()), through_proxy);

    // Only `announce`, refused in each form: nothing left to ask.
    for r in &refused {
        let mut t = format!("d8:announce{}4:info", s(r)).into_bytes();
        t.extend(info);
        t.push(b'e');
        for proxied in [false, true] {
            assert!(
                read(&filter_torrent(&t, proxied).unwrap()).is_empty(),
                "{r}"
            );
        }
    }
}

/// Tracker entries that can't be read go as a whole; the rest stays byte for byte.
#[test]
fn tracker_entries_that_cant_be_read_go() {
    let info = b"d6:lengthi5e4:name1:a12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaae";
    let with = |head: &[u8]| {
        let mut t = b"d".to_vec();
        t.extend(head);
        t.extend(b"4:info");
        t.extend(info);
        t.push(b'e');
        t
    };
    let s = |v: &[u8]| {
        let mut out = format!("{}:", v.len()).into_bytes();
        out.extend(v);
        out
    };
    let cat = |parts: &[&[u8]]| parts.concat();
    let local = b"udp://10.0.0.1:6969/announce";
    let bare = with(b"");
    for head in [
        cat(&[b"8:announcei1e"]),
        cat(&[b"8:announcele"]),
        cat(&[b"8:announce", &s(b"udp://\xff\xfe.example:6969")]),
        cat(&[b"13:announce-list", &s(local)]),
        cat(&[b"13:announce-listl", &s(local), b"e"]),
        cat(&[b"13:announce-listli1ee"]),
        cat(&[
            b"13:announce-listll",
            &s(b"udp://\xff\xfe.example:6969"),
            b"ee",
        ]),
    ] {
        for proxied in [false, true] {
            assert_eq!(
                filter_torrent(&with(&head), proxied).as_deref(),
                Some(&bare[..]),
                "{}",
                String::from_utf8_lossy(&head)
            );
        }
    }
    // A list that can't be read takes nothing else with it.
    let keep = cat(&[
        b"8:announce",
        &s(b"udp://tracker.opentrackr.org:1337/announce"),
    ]);
    let t = with(&cat(&[&keep, b"13:announce-listi1e"]));
    assert_eq!(filter_torrent(&t, false).unwrap(), with(&keep));
    // A key given twice is read at its first; the second goes.
    let t = with(&cat(&[b"8:announce", &s(local), &keep]));
    assert_eq!(filter_torrent(&t, false).unwrap(), bare);
    let t = with(&cat(&[&keep, &keep]));
    assert_eq!(filter_torrent(&t, false).unwrap(), with(&keep));
    // As deep as librqbit reads, it is read here too.
    let deep = with(format!("6:nested{}{}", "l".repeat(100), "e".repeat(100)).as_bytes());
    assert!(librqbit::torrent_from_bytes(&deep).is_ok());
    assert_eq!(filter_torrent(&deep, false).unwrap(), deep);
}

/// A torrent that repeats `announce-list` or `announce` (fuzzing found one): only the first
/// counts, for what's listed and what's written, so a second list never comes through the
/// filter as a tracker the torrent didn't list. The info dictionary stays byte for byte.
#[test]
fn a_repeated_tracker_key_counts_once() {
    let info = b"d6:lengthi5e4:name1:a12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaae";
    let s = |v: &str| format!("{}:{v}", v.len());
    let with = |head: String| {
        let mut t = format!("d{head}4:info").into_bytes();
        t.extend(info);
        t.push(b'e');
        t
    };
    let (public, local, other) = (
        "http://t.example/announce",
        "http://10.0.0.1:69/announce",
        "udp://t2.example:1337/announce",
    );
    let only_info = with(String::new());

    // The crash's shape: the first list names only a local tracker, a second list another.
    let lists = with(format!(
        "8:announce{}13:announce-listll{}ee13:announce-listll{}ee",
        s(public),
        s(local),
        s(other)
    ));
    assert_eq!(listed(&lists), [local]);
    for proxied in [false, true] {
        let out = filter_torrent(&lists, proxied).unwrap();
        assert_eq!(out, only_info, "{}", String::from_utf8_lossy(&out));
    }

    // A first list with one tracker kept: that one, and the second list doesn't come along.
    let kept = with(format!(
        "13:announce-listll{}{}ee13:announce-listll{}ee",
        s(public),
        s(local),
        s(other)
    ));
    let out = filter_torrent(&kept, false).unwrap();
    assert_eq!(out, with(format!("13:announce-listll{}ee", s(public))));
    assert_eq!(listed(&out), [public]);

    // `announce` twice, no list: the first, local, is dropped; the second never counted.
    let announces = with(format!("8:announce{}8:announce{}", s(local), s(public)));
    assert_eq!(listed(&announces), [local]);
    assert_eq!(filter_torrent(&announces, false).unwrap(), only_info);

    // Adding trackers reads the same first list; the second is gone from what's written.
    let more = ["https://c.example/announce".to_owned()];
    let out = add(&kept, &more).unwrap();
    assert_eq!(listed(&out), [public, local, more[0].as_str()]);
    assert_eq!(
        out,
        with(format!(
            "8:announce{}13:announce-listll{}{}el{}ee",
            s(&more[0]),
            s(public),
            s(local),
            s(&more[0])
        ))
    );

    // Whatever is filtered, nothing comes from nowhere.
    for t in [&lists, &kept, &announces] {
        for proxied in [false, true] {
            let out = filter_torrent(t, proxied).unwrap();
            for u in listed(&out) {
                assert!(listed(t).contains(&u), "{u} came from nowhere");
            }
        }
    }
}
