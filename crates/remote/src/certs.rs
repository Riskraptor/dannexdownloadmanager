//! The remote control's certificates.
//!
//! DDM is its own small certificate authority, made once on this computer and good only for
//! local network names (`remote/ca.der`): a phone may install it (the page offers it), and then
//! trusts DDM's page as it trusts any site: no warning, and the page can be installed as an app
//! that the phone's share sheet sends links to. The authority's own key is thrown away as soon
//! as it has signed the issuer under it (`remote/issuer.der`, its key `issuer-key.der`, readable
//! by the user only), whose name constraints (private addresses, `localhost`, this computer's
//! name, `.local`, `.lan`, `.home.arpa`, `.internal`, Tailscale's `.ts.net`) every browser
//! checks: whoever took that key could vouch for no web site, only for local names.
//!
//! The server's certificate (`remote/cert.der`, `key.der`) is signed by the issuer for the
//! addresses DDM listens on, and made again when they change, or 30 days before its 800 days
//! run out (under the limit Apple's systems accept). Its fingerprint, shown in Options, is how a
//! device that hasn't installed the authority can tell it talks to this DDM when its browser
//! warns.

use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;

/// How long the certificate lasts, and how long before its end a new one is made.
const VALID_DAYS: i64 = 800;
const RENEW_DAYS: i64 = 30;
/// How long the authority and its issuer last.
const CA_DAYS: i64 = 3650;
/// The names under which the authority vouches for anything (with this computer's own name and
/// `localhost`): mDNS's, home routers', RFC 8375's, private networks', Tailscale's.
const LOCAL_ZONES: [&str; 5] = ["local", "lan", "home.arpa", "internal", "ts.net"];
/// The certificate in use: the server's TLS settings and the fingerprint people compare.
#[derive(Clone)]
pub struct Identity {
    pub config: Arc<rustls::ServerConfig>,
    /// SHA-256 of the server's certificate, as `AB:CD:…` (what browsers show).
    pub fingerprint: String,
    /// The authority's certificate (DER), what a phone installs to trust DDM.
    pub ca: Vec<u8>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Made {
    /// The last day it is valid, in days since 1970-01-01.
    until: i64,
    /// The names it was made for.
    #[serde(default)]
    names: Vec<String>,
    /// Signed by the issuer (a certificate from Dannex 2.0.1 or earlier signed itself).
    #[serde(default)]
    chained: bool,
}

/// The authority's record: until when it lasts and the host names it vouches for.
#[derive(serde::Serialize, serde::Deserialize)]
struct AuthorityRecord {
    until: i64,
    dns: Vec<String>,
}

/// Today, in days since 1970-01-01 (UTC).
fn today() -> i64 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    secs.div_euclid(86_400)
}

/// The civil date (year, month, day) of `days` since 1970-01-01 (H. Hinnant's algorithm).
fn civil(days: i64) -> (i32, u8, u8) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let y = (yoe + era * 400 + i64::from(m <= 2)) as i32;
    (y, m, d)
}

fn dated(params: &mut rcgen::CertificateParams, days: i64) {
    let (y, m, d) = civil(today() - 1);
    params.not_before = rcgen::date_time_ymd(y, m, d);
    let (y, m, d) = civil(today() + days);
    params.not_after = rcgen::date_time_ymd(y, m, d);
}

fn rc(e: rcgen::Error) -> String {
    e.to_string()
}

/// The private ranges the authority vouches for: IPv4's 10/8, 172.16/12, 192.168/16, loopback,
/// link-local and the shared 100.64/10 (Tailscale's), IPv6's loopback, unique local and
/// link-local.
fn local_ranges() -> Vec<(IpAddr, u8)> {
    let v4 = |a, b, c, d, p| (IpAddr::from([a, b, c, d]), p);
    vec![
        v4(10, 0, 0, 0, 8),
        v4(172, 16, 0, 0, 12),
        v4(192, 168, 0, 0, 16),
        v4(127, 0, 0, 0, 8),
        v4(169, 254, 0, 0, 16),
        v4(100, 64, 0, 0, 10),
        (IpAddr::V6(std::net::Ipv6Addr::LOCALHOST), 128),
        (
            IpAddr::V6(std::net::Ipv6Addr::new(0xfc00, 0, 0, 0, 0, 0, 0, 0)),
            7,
        ),
        (
            IpAddr::V6(std::net::Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 0)),
            10,
        ),
    ]
}

fn in_range(ip: IpAddr, (net, prefix): (IpAddr, u8)) -> bool {
    match (ip, net) {
        (IpAddr::V4(a), IpAddr::V4(n)) => {
            let mask = u32::MAX.checked_shl(32 - u32::from(prefix)).unwrap_or(0);
            u32::from(a) & mask == u32::from(n) & mask
        }
        (IpAddr::V6(a), IpAddr::V6(n)) => {
            let mask = u128::MAX.checked_shl(128 - u32::from(prefix)).unwrap_or(0);
            u128::from(a) & mask == u128::from(n) & mask
        }
        _ => false,
    }
}

/// The host names the authority vouches for: `localhost`, this computer's name (when it is a
/// DNS label) and [`LOCAL_ZONES`].
fn local_dns(host: Option<&str>) -> Vec<String> {
    let mut dns = vec!["localhost".to_owned()];
    if let Some(h) = host.map(str::to_ascii_lowercase).filter(|h| {
        !h.is_empty()
            && h.len() <= 63
            && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !h.starts_with('-')
    }) {
        dns.push(h);
    }
    dns.extend(LOCAL_ZONES.iter().map(|z| (*z).to_owned()));
    dns
}

/// Whether the authority, vouching for the host names `dns`, vouches for `name` (an address
/// or a host name): a certificate naming anything else would be refused whole by browsers.
fn permitted(name: &str, dns: &[String]) -> bool {
    if let Ok(ip) = name.trim_matches(['[', ']']).parse::<IpAddr>() {
        return local_ranges().into_iter().any(|r| in_range(ip, r));
    }
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    dns.iter()
        .any(|d| name == *d || name.ends_with(&format!(".{d}")))
}

fn constraints(dns: &[String]) -> rcgen::NameConstraints {
    use rcgen::{CidrSubnet, GeneralSubtree};
    let mut permitted: Vec<GeneralSubtree> = local_ranges()
        .into_iter()
        .map(|(ip, p)| GeneralSubtree::IpAddress(CidrSubnet::from_addr_prefix(ip, p)))
        .collect();
    permitted.extend(dns.iter().map(|d| GeneralSubtree::DnsName(d.clone())));
    rcgen::NameConstraints {
        permitted_subtrees: permitted,
        excluded_subtrees: Vec::new(),
    }
}

/// The issuer's name and uses: the same each time it is read back (what its certificates name
/// as their issuer).
fn issuer_params() -> rcgen::CertificateParams {
    use rcgen::{DnType, KeyUsagePurpose};
    let mut p = rcgen::CertificateParams::default();
    p.distinguished_name
        .push(DnType::OrganizationName, "Dannex Download Manager");
    p.distinguished_name
        .push(DnType::CommonName, "Dannex Download Manager remote control");
    p.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    p
}

/// What signs the server's certificates.
struct Signer {
    /// The authority's certificate (what phones install).
    ca: Vec<u8>,
    /// The issuer's certificate (sent with the server's) and the issuer.
    issuer_der: Vec<u8>,
    issuer: rcgen::Issuer<'static, rcgen::KeyPair>,
    /// The host names they vouch for.
    dns: Vec<String>,
}

/// The authority kept in `dir`, or a new one.
fn authority(dir: &Path) -> Result<Signer, String> {
    let (ca_path, issuer_path, key_path, json_path) = (
        dir.join("ca.der"),
        dir.join("issuer.der"),
        dir.join("issuer-key.der"),
        dir.join("ca.json"),
    );
    let kept = (|| {
        let a: AuthorityRecord = serde_json::from_slice(&std::fs::read(&json_path).ok()?).ok()?;
        (a.until - today() > RENEW_DAYS).then_some(())?;
        let key = rcgen::KeyPair::try_from(std::fs::read(&key_path).ok()?).ok()?;
        Some(Signer {
            ca: std::fs::read(&ca_path).ok()?,
            issuer_der: std::fs::read(&issuer_path).ok()?,
            issuer: rcgen::Issuer::new(issuer_params(), key),
            dns: a.dns,
        })
    })();
    if let Some(k) = kept {
        return Ok(k);
    }
    use rcgen::{BasicConstraints, DnType, IsCa, KeyPair, KeyUsagePurpose};
    let host = crate::addrs::host_name();
    let dns = local_dns(host.as_deref());
    // The authority: its key lives only in this function.
    let root_key = KeyPair::generate().map_err(rc)?;
    let mut root = rcgen::CertificateParams::default();
    root.distinguished_name
        .push(DnType::OrganizationName, "Dannex Download Manager");
    let label = match &host {
        Some(h) => format!("Dannex Download Manager ({h})"),
        None => "Dannex Download Manager".to_owned(),
    };
    root.distinguished_name.push(DnType::CommonName, label);
    root.is_ca = IsCa::Ca(BasicConstraints::Constrained(1));
    root.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    root.name_constraints = Some(constraints(&dns));
    dated(&mut root, CA_DAYS);
    let root_cert = root.self_signed(&root_key).map_err(rc)?;
    let root_issuer = rcgen::Issuer::new(root, root_key);
    // The issuer under it, held to local names, whose key is kept.
    let issuer_key = KeyPair::generate().map_err(rc)?;
    let mut issuer = issuer_params();
    issuer.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    issuer.name_constraints = Some(constraints(&dns));
    dated(&mut issuer, CA_DAYS - 1);
    let issuer_cert = issuer.signed_by(&issuer_key, &root_issuer).map_err(rc)?;
    drop(root_issuer);
    let w = |p: &Path, b: &[u8]| mdm_ipc::private_write(p, b).map_err(|e| e.to_string());
    w(&key_path, &issuer_key.serialize_der())?;
    w(&issuer_path, issuer_cert.der())?;
    w(&ca_path, root_cert.der())?;
    let record = serde_json::to_vec(&AuthorityRecord {
        until: today() + CA_DAYS - 1,
        dns: dns.clone(),
    })
    .map_err(|e| e.to_string())?;
    w(&json_path, &record)?;
    // A server certificate signed before (by itself, or by an authority before this one) is
    // no longer good.
    let _ = std::fs::remove_file(dir.join("cert.json"));
    Ok(Signer {
        ca: root_cert.der().to_vec(),
        issuer_der: issuer_cert.der().to_vec(),
        issuer: rcgen::Issuer::new(issuer_params(), issuer_key),
        dns,
    })
}

/// The certificates kept in `dir`, or new ones for `names` (the computer's name, `localhost`
/// and its addresses: those the authority vouches for) when there are none, the names changed
/// or the server's certificate runs out soon.
pub fn identity(dir: &Path, names: &[String]) -> Result<Identity, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let auth = authority(dir)?;
    let mut names: Vec<String> = names
        .iter()
        .filter(|n| permitted(n, &auth.dns))
        .map(|n| n.trim_end_matches('.').to_ascii_lowercase())
        .collect();
    names.sort();
    names.dedup();
    if names.is_empty() {
        names.push("localhost".into());
    }
    let (cert_path, key_path, made_path) = (
        dir.join("cert.der"),
        dir.join("key.der"),
        dir.join("cert.json"),
    );
    let kept = (|| {
        let made: Made = serde_json::from_slice(&std::fs::read(&made_path).ok()?).ok()?;
        (made.chained
            && made.until - today() > RENEW_DAYS
            && names.iter().all(|n| made.names.contains(n)))
        .then_some(())?;
        Some((
            std::fs::read(&cert_path).ok()?,
            std::fs::read(&key_path).ok()?,
        ))
    })();
    let (cert, key) = match kept {
        Some(pair) => pair,
        None => {
            let (cert, key) = make(&names, &auth.issuer)?;
            mdm_ipc::private_write(&key_path, &key).map_err(|e| e.to_string())?;
            mdm_ipc::private_write(&cert_path, &cert).map_err(|e| e.to_string())?;
            let made = serde_json::to_vec(&Made {
                until: today() + VALID_DAYS,
                names: names.clone(),
                chained: true,
            })
            .map_err(|e| e.to_string())?;
            mdm_ipc::private_write(&made_path, &made).map_err(|e| e.to_string())?;
            (cert, key)
        }
    };
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.clone().into(), auth.issuer_der.into()],
            rustls::pki_types::PrivateKeyDer::Pkcs8(key.into()),
        )
        .map_err(|e| e.to_string())?;
    Ok(Identity {
        config: Arc::new(config),
        fingerprint: fingerprint(&cert),
        ca: auth.ca,
    })
}

/// SHA-256 of a certificate, as browsers write it (`AB:CD:…`).
pub fn fingerprint(der: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(der)
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// A new server certificate for `names`, signed by `issuer`: (certificate, key), both DER.
fn make(
    names: &[String],
    issuer: &rcgen::Issuer<'_, rcgen::KeyPair>,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    use rcgen::{CertificateParams, DnType, ExtendedKeyUsagePurpose, KeyPair, KeyUsagePurpose};
    let mut params = CertificateParams::new(names.to_vec()).map_err(rc)?;
    params
        .distinguished_name
        .push(DnType::CommonName, "Dannex Download Manager");
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    params.use_authority_key_identifier_extension = true;
    dated(&mut params, VALID_DAYS);
    let key = KeyPair::generate().map_err(rc)?;
    let cert = params.signed_by(&key, issuer).map_err(rc)?;
    Ok((cert.der().to_vec(), key.serialize_der()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(19_723), (2024, 1, 1));
        assert_eq!(civil(20_398), (2025, 11, 6));
    }

    #[test]
    fn kept_until_it_runs_out() {
        let dir = tempfile::tempdir().unwrap();
        let names = vec!["localhost".to_owned(), "127.0.0.1".to_owned()];
        let a = identity(dir.path(), &names).unwrap();
        let b = identity(dir.path(), &names).unwrap();
        assert_eq!(
            a.fingerprint, b.fingerprint,
            "the same certificate each start"
        );
        assert_eq!(a.fingerprint.len(), 32 * 3 - 1);
        // Near its end: a new one, from the same authority.
        let made = serde_json::to_vec(&Made {
            until: today() + 5,
            names: names.clone(),
            chained: true,
        })
        .unwrap();
        std::fs::write(dir.path().join("cert.json"), made).unwrap();
        let c = identity(dir.path(), &names).unwrap();
        assert_ne!(a.fingerprint, c.fingerprint);
        assert_eq!(a.ca, c.ca, "phones keep trusting it");
        // Another address to listen on: a new certificate naming it, the same authority.
        let more = vec!["localhost".to_owned(), "192.168.1.20".to_owned()];
        let d = identity(dir.path(), &more).unwrap();
        assert_ne!(c.fingerprint, d.fingerprint);
        assert_eq!(c.ca, d.ca);
        let e = identity(dir.path(), &more).unwrap();
        assert_eq!(d.fingerprint, e.fingerprint);
    }

    /// The chain a phone checks once it installed the authority.
    fn verify(ca: &[u8], chain: &[Vec<u8>], name: &str) -> Result<(), rustls::Error> {
        use rustls::client::danger::ServerCertVerifier;
        use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
        let mut roots = rustls::RootCertStore::empty();
        roots.add(CertificateDer::from(ca.to_vec())).unwrap();
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let verifier =
            rustls::client::WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider)
                .build()
                .unwrap();
        let end = CertificateDer::from(chain[0].clone());
        let rest: Vec<CertificateDer> = chain[1..]
            .iter()
            .map(|c| CertificateDer::from(c.clone()))
            .collect();
        verifier
            .verify_server_cert(
                &end,
                &rest,
                &ServerName::try_from(name.to_owned()).unwrap(),
                &[],
                UnixTime::now(),
            )
            .map(|_| ())
    }

    #[test]
    fn trusted_for_local_names_only() {
        let dir = tempfile::tempdir().unwrap();
        let names = vec![
            "localhost".to_owned(),
            "192.168.1.20".to_owned(),
            "fd00::20".to_owned(),
            // A cable straight to another computer (LAN Boost).
            "169.254.88.16".to_owned(),
            // Never vouched for: left out of the certificate.
            "203.0.113.9".to_owned(),
            "example.com".to_owned(),
        ];
        let id = identity(dir.path(), &names).unwrap();
        let cert = std::fs::read(dir.path().join("cert.der")).unwrap();
        let issuer = std::fs::read(dir.path().join("issuer.der")).unwrap();
        let chain = vec![cert, issuer.clone()];
        for ok in ["192.168.1.20", "localhost", "fd00::20", "169.254.88.16"] {
            verify(&id.ca, &chain, ok).unwrap_or_else(|e| panic!("{ok}: {e}"));
        }
        for refused in ["203.0.113.9", "example.com", "192.168.1.21"] {
            assert!(verify(&id.ca, &chain, refused).is_err(), "{refused}");
        }
        // The issuer's key, stolen, makes nothing a browser takes for a web site: its name
        // constraints refuse it.
        let key =
            rcgen::KeyPair::try_from(std::fs::read(dir.path().join("issuer-key.der")).unwrap())
                .unwrap();
        let thief = rcgen::Issuer::new(issuer_params(), key);
        let (forged, _) = make(&["bank.example".to_owned()], &thief).unwrap();
        let err = verify(&id.ca, &[forged, issuer.clone()], "bank.example").unwrap_err();
        assert!(format!("{err:?}").contains("Name"), "{err:?}");
        let (local, _) = make(&["10.0.0.5".to_owned()], &thief).unwrap();
        verify(&id.ca, &[local, issuer], "10.0.0.5").unwrap();
        // The authority's own key is kept nowhere: only these files.
        let mut files: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        assert_eq!(
            files,
            [
                "ca.der",
                "ca.json",
                "cert.der",
                "cert.json",
                "issuer-key.der",
                "issuer.der",
                "key.der"
            ]
        );
    }

    /// A certificate from Dannex 2.0.1 or earlier (signed by itself) is replaced by one from
    /// the authority.
    #[test]
    fn a_self_signed_certificate_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("cert.der"), b"old").unwrap();
        std::fs::write(dir.path().join("key.der"), b"old").unwrap();
        std::fs::write(
            dir.path().join("cert.json"),
            format!("{{\"until\":{}}}", today() + 400),
        )
        .unwrap();
        let id = identity(dir.path(), &["127.0.0.1".to_owned()]).unwrap();
        let cert = std::fs::read(dir.path().join("cert.der")).unwrap();
        assert_ne!(cert, b"old");
        let issuer = std::fs::read(dir.path().join("issuer.der")).unwrap();
        verify(&id.ca, &[cert, issuer], "127.0.0.1").unwrap();
    }

    #[test]
    fn local_names() {
        let dns = local_dns(Some("Desktop-1"));
        assert!(dns.contains(&"desktop-1".to_owned()));
        assert!(!local_dns(Some("bad name")).iter().any(|d| d.contains(' ')));
        for ok in [
            "127.0.0.1",
            "10.1.2.3",
            "172.31.0.1",
            "192.168.0.1",
            "100.100.1.1",
            "fd12::1",
            "fe80::1",
            "::1",
            "desktop-1",
            "nas.local",
            "x.home.arpa",
            "pc.tail1234.ts.net",
            "localhost",
        ] {
            assert!(permitted(ok, &dns), "{ok}");
        }
        for no in [
            "8.8.8.8",
            "172.32.0.1",
            "2001:db8::1",
            "example.com",
            "local.example.com",
            "evillocal",
        ] {
            assert!(!permitted(no, &dns), "{no}");
        }
    }
}
