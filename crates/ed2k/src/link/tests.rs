use super::*;

const HASH: &str = "31D6CFE0D16AE931B73C59D7E0C089C0";

fn file_link(s: &str) -> FileLink {
    FileLink::parse(s).unwrap_or_else(|e| panic!("{s}: {e}"))
}

#[test]
fn a_plain_file_link() {
    let l = file_link(&format!(
        "ed2k://|file|debian-12.5.0-amd64-netinst.iso|659554304|{HASH}|/"
    ));
    assert_eq!(l.name, "debian-12.5.0-amd64-netinst.iso");
    assert_eq!(l.size, 659_554_304);
    assert_eq!(l.hash_hex(), HASH);
    assert!(l.sources.is_empty() && l.part_hashes.is_empty() && l.aich.is_none());
}

#[test]
fn names_are_decoded_and_case_does_not_matter() {
    let l = file_link(&format!(
        "  ED2K://|FILE|My%20Linux%20%C3%A9dition.iso|12345|{}|/  ",
        HASH.to_lowercase()
    ));
    assert_eq!(l.name, "My Linux édition.iso");
    assert_eq!(l.hash_hex(), HASH);
}

#[test]
fn without_the_trailing_slash_and_with_encoded_bars() {
    let a = file_link(&format!("ed2k://|file|a.iso|10|{HASH}|"));
    let b = file_link(&format!("ed2k://%7Cfile%7Ca.iso%7C10%7C{HASH}%7C/"));
    let c = file_link(&format!("ed2k://%7cfile%7ca.iso%7c10%7c{HASH}%7c%2F"));
    assert_eq!(a, b);
    assert_eq!(a.name, c.name);
}

#[test]
fn optional_parts_and_sources() {
    let p1 = "0123456789ABCDEF0123456789ABCDEF";
    let p2 = "FEDCBA9876543210FEDCBA9876543210";
    let l = file_link(&format!(
        "ed2k://|file|big.iso|19456001|{HASH}|h=ABCDEFGHIJKLMNOPQRSTUVWXYZ234567|p={p1}:{p2}|\
         s=http://example.org/big.iso|/|sources,10.0.0.1:4662,host.example.org:4711,bad,10.0.0.1:4662|/"
    ));
    assert_eq!(l.aich.as_deref(), Some("ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"));
    assert_eq!(l.part_hashes.len(), 2);
    assert_eq!(hex::encode_upper(l.part_hashes[1]), p2);
    assert_eq!(l.web_sources, vec!["http://example.org/big.iso".to_owned()]);
    assert_eq!(
        l.sources,
        vec![
            ServerAddr::parse("10.0.0.1:4662").unwrap(),
            ServerAddr::parse("host.example.org:4711").unwrap(),
        ]
    );
    // Written back whole, and read back the same.
    assert_eq!(file_link(&l.to_link()), l);
}

#[test]
fn bad_part_hashes_are_left_out_not_fatal() {
    let l = file_link(&format!("ed2k://|file|a.iso|10|{HASH}|p=XYZ:123|/"));
    assert!(l.part_hashes.is_empty());
}

#[test]
fn what_is_refused() {
    let cases = [
        ("http://example.org/a.iso", LinkError::NotEd2k),
        ("magnet:?xt=urn:btih:abc", LinkError::NotEd2k),
        (
            "ed2k://|search|linux|/",
            LinkError::Unsupported("search".into()),
        ),
        (&format!("ed2k://|file||10|{HASH}|/"), LinkError::BadName),
        (
            &format!("ed2k://|file|a.iso|0|{HASH}|/"),
            LinkError::BadSize,
        ),
        (
            &format!("ed2k://|file|a.iso|-5|{HASH}|/"),
            LinkError::BadSize,
        ),
        (
            &format!("ed2k://|file|a.iso|{}|{HASH}|/", MAX_FILE_SIZE + 1),
            LinkError::BadSize,
        ),
        ("ed2k://|file|a.iso|10|ABC|/", LinkError::BadHash),
        (
            "ed2k://|file|a.iso|10|ZZD6CFE0D16AE931B73C59D7E0C089C0|/",
            LinkError::BadHash,
        ),
        ("ed2k://|server|1.2.3.4|0|/", LinkError::BadServer),
        ("ed2k://|server|bad host|4661|/", LinkError::BadServer),
        ("ed2k://|serverlist|ftp://a/b.met|/", LinkError::BadAddress),
    ];
    for (text, want) in cases {
        assert_eq!(Link::parse(text), Err(want), "{text}");
    }
}

#[test]
fn server_and_server_list_links() {
    assert_eq!(
        Link::parse("ed2k://|server|45.82.80.155|5687|/"),
        Ok(Link::Server(ServerAddr {
            host: "45.82.80.155".into(),
            port: 5687
        }))
    );
    assert_eq!(
        Link::parse("ed2k://|server|Big.Example.ORG|4242|/").unwrap(),
        Link::Server(ServerAddr::parse("big.example.org:4242").unwrap())
    );
    assert_eq!(
        Link::parse("ed2k://|serverlist|http://example.org/server.met|/"),
        Ok(Link::ServerList("http://example.org/server.met".into()))
    );
    // A server's link isn't a file's.
    assert!(FileLink::parse("ed2k://|server|1.2.3.4|4661|/").is_err());
}

#[test]
fn the_address_form_parses_and_reads_back() {
    let l = file_link(&format!(
        "ed2k://|file|a b?c#d%7Ce%25.iso|77|{HASH}|/|sources,1.2.3.4:5|/"
    ));
    assert_eq!(l.name, "a b?c#d|e%.iso");
    let url = l.to_url();
    assert_eq!(url.scheme(), "ed2k");
    assert!(url.query().is_none() && url.fragment().is_none());
    let back = file_link(url.as_str());
    assert_eq!((back.name, back.size, back.hash), (l.name, l.size, l.hash));
    // DDM's earlier form with three slashes too.
    assert!(FileLink::parse(&format!("ed2k:///|file|x|1|{HASH}|/")).is_ok());
}

#[test]
fn is_ed2k_is_only_the_scheme() {
    assert!(is_ed2k("ed2k://|file|a|1|x|/"));
    assert!(is_ed2k("  ED2K:anything"));
    assert!(!is_ed2k("ed2"));
    assert!(!is_ed2k("éd2k://"));
}
