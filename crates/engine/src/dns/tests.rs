use super::*;

#[tokio::test]
async fn a_listening_address_wins_over_a_dead_one() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    // 192.0.2.1 is TEST-NET-1: never routed (silently dropped or unreachable).
    let dead: IpAddr = "192.0.2.1".parse().unwrap();
    let live: IpAddr = "127.0.0.1".parse().unwrap();
    let started = Instant::now();
    let ips = reachable_first("race.test", vec![dead, live], port, &Route::Any).await;
    assert_eq!(ips, vec![live, dead]);
    // The live address answered without the dead one's whole budget waited out (a busy CI
    // machine took 1.03 s once: the race itself is what is checked, not the machine).
    assert!(started.elapsed() < RACE_BUDGET, "{:?}", started.elapsed());
}

#[test]
fn local_names_stay_with_the_system() {
    for n in [
        "localhost",
        "nas",
        "printer.local",
        "a.b.lan",
        "x.home.arpa",
        "svc.internal",
        "app.localhost",
    ] {
        assert!(local_name(n), "{n}");
    }
    for n in [
        "github.com",
        "example.org",
        "local.example.com",
        "internal.net",
    ] {
        assert!(!local_name(n), "{n}");
    }
}

#[test]
fn servers_parse_with_and_without_ports() {
    let s = parse_servers("9.9.9.9, 1.1.1.1:5353; [2620:fe::fe]:853 2620:fe::9", 53).unwrap();
    let want: Vec<SocketAddr> = vec![
        "9.9.9.9:53".parse().unwrap(),
        "1.1.1.1:5353".parse().unwrap(),
        "[2620:fe::fe]:853".parse().unwrap(),
        "[2620:fe::9]:53".parse().unwrap(),
    ];
    assert_eq!(s, want);
    assert_eq!(
        parse_servers("9.9.9.9 dns.google", 53),
        Err("dns.google".into())
    );
    assert_eq!(parse_servers("", 53), Ok(vec![]));
}

#[test]
fn presets_make_their_choices() {
    let n = Preset::by_id("nextdns").unwrap();
    assert!(!n.offers(Mode::Plain) && n.offers(Mode::Https));
    let c = n.choice(Mode::Https, "abc123", false, "NextDNS".into());
    assert_eq!(
        c.dns,
        Dns::Https {
            url: "https://dns.nextdns.io/abc123".into(),
            bootstrap: n.plain.iter().map(|a| a.parse().unwrap()).collect()
        }
    );
    match n.choice(Mode::Tls, "abc123", false, String::new()).dns {
        Dns::Tls { name, servers } => {
            assert_eq!(name, "abc123.dns.nextdns.io");
            assert!(servers.iter().all(|s| s.port() == 853));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(published("dns.quad9.net").len(), 4);
    assert_eq!(
        published("One.One.One.One."),
        published("cloudflare-dns.com")
    );
    assert_eq!(published("abc123.dns.nextdns.io").len(), 4);
    assert!(published("dns.quad9.net.example").is_empty());
    assert!(valid_nextdns_profile("") && valid_nextdns_profile("a1b2c3"));
    assert!(!valid_nextdns_profile("xyz") && !valid_nextdns_profile("a1b2c3d"));
}

#[tokio::test]
async fn an_unreachable_dns_fails_without_asking_the_system() {
    // TEST-NET-1: never answers. Strict: the error names the DNS, no system answer.
    let choice = DnsChoice {
        dns: Dns::Plain(vec!["192.0.2.1:53".parse().unwrap()]),
        fallback: false,
        label: "Dead DNS".into(),
    };
    let started = Instant::now();
    match lookup(&choice, "github.com", 443, &[], &Route::Any).await {
        Err(DnsError::Unreachable { dns, host, .. }) => {
            assert_eq!((dns.as_str(), host.as_str()), ("Dead DNS", "github.com"))
        }
        other => panic!("{other:?}"),
    }
    assert!(
        started.elapsed() < DNS_TIMEOUT * 3,
        "{:?}",
        started.elapsed()
    );
    // Local names don't go to it at all.
    assert!(
        lookup(&choice, "localhost", 80, &[], &Route::Any)
            .await
            .is_ok()
    );
}

/// Every preset in every mode it offers, against the real services, plus fallback and an
/// IP-literal DoH address (`cargo test -p mdm-engine dns::tests::real -- --ignored`).
#[tokio::test]
#[ignore = "asks the real public DNS services"]
async fn real_providers_answer_in_every_mode() {
    let mut failed = Vec::new();
    for p in PRESETS {
        for mode in [Mode::Plain, Mode::Tls, Mode::Https] {
            if !p.offers(mode) {
                continue;
            }
            let label = format!("{} {mode:?}", p.name);
            let choice = p.choice(mode, "", false, label.clone());
            match test(&choice, "github.com", &[], &Route::Any).await {
                Ok((took, ips)) => eprintln!("{label}: {took:?} {ips:?}"),
                Err(e) => {
                    eprintln!("{label}: {e}");
                    failed.push(label);
                }
            }
        }
    }
    let literal = DnsChoice {
        dns: Dns::Https {
            url: "https://1.1.1.1/dns-query".into(),
            bootstrap: vec![],
        },
        fallback: false,
        label: "1.1.1.1 DoH".into(),
    };
    match test(&literal, "github.com", &[], &Route::Any).await {
        Ok((took, ips)) => eprintln!("1.1.1.1 DoH: {took:?} {ips:?}"),
        Err(e) => failed.push(format!("1.1.1.1 DoH: {e}")),
    }
    // A name that doesn't exist is reported as such, not as unreachable.
    let q9 = Preset::by_id("quad9")
        .unwrap()
        .choice(Mode::Https, "", false, "Quad9".into());
    assert!(matches!(
        lookup(
            &q9,
            "no-such-name.invalid-test-mdm.example",
            443,
            &[],
            &Route::Any
        )
        .await,
        Err(DnsError::NoSuchName { .. })
    ));
    // Fallback: a dead DNS with fallback on is answered by the system's.
    let dead = DnsChoice {
        dns: Dns::Plain(vec!["192.0.2.1:53".parse().unwrap()]),
        fallback: true,
        label: "Dead DNS".into(),
    };
    assert!(
        lookup(&dead, "github.com", 443, &[], &Route::Any)
            .await
            .is_ok()
    );
    assert!(failed.is_empty(), "failed: {failed:?}");
}

#[tokio::test]
async fn one_address_is_not_raced() {
    let ip: IpAddr = "192.0.2.1".parse().unwrap();
    let started = Instant::now();
    assert_eq!(
        reachable_first("single.test", vec![ip], 9, &Route::Any).await,
        vec![ip]
    );
    assert!(started.elapsed() < Duration::from_millis(50));
}
