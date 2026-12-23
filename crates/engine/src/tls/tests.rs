//! The check of servers: a system without certificates, one that learns of more, and one that
//! doesn't know today's issuers.

use std::sync::atomic::{AtomicU32, Ordering};

use mdm_labserver::{Config, LabServer, ftp};
use rustls::CertificateError as C;

use super::*;

/// A system that says this of every server (None: trusted).
#[derive(Debug)]
struct Says(Option<C>);

impl ServerCertVerifier for Says {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Said {
        match &self.0 {
            Some(e) => Err(rustls::Error::InvalidCertificate(e.clone())),
            None => Ok(ServerCertVerified::assertion()),
        }
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        unreachable!("the checker's own")
    }

    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        unreachable!("the checker's own")
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        unreachable!("the checker's own")
    }
}

/// A client of a system without certificates.
fn without_roots() -> reqwest::Client {
    let checker = Checker::reading(Box::new(|| Err(no_roots())));
    reqwest::Client::builder()
        .tls_backend_preconfigured(config_with(Arc::new(checker)).unwrap())
        .build()
        .expect("a client builds without certificates")
}

#[tokio::test]
async fn without_certificates_plain_http_still_downloads() {
    let lab = LabServer::start(Config::default()).await.unwrap();
    let body = without_roots()
        .get(lab.url("/gen/16K?seed=3"))
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(body.len(), 16 * 1024);
}

#[tokio::test]
async fn without_certificates_https_says_why() {
    // An implicit-FTPS server opens with a TLS handshake, as an HTTPS server does: the
    // client sees its certificate and refuses it before any HTTP.
    let server = ftp::FtpServer::start(
        "127.0.0.1:0".parse().unwrap(),
        ftp::FtpConfig {
            tls: ftp::FtpTls::Implicit,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let e = without_roots()
        .get(format!("https://{}/", server.addr()))
        .send()
        .await
        .unwrap_err();
    assert!(is_no_roots(&e), "{e:?}");
    let e = crate::Error::from(e);
    assert!(matches!(e, crate::Error::NoCertificates), "{e:?}");
    assert_eq!(e.to_string(), NO_ROOTS);
}

#[test]
fn other_tls_failures_are_not_mistaken_for_it() {
    let e = std::io::Error::other(rustls::Error::InvalidCertificate(C::UnknownIssuer));
    assert!(!is_no_roots(&e));
    assert!(is_no_roots(&std::io::Error::other(no_roots())));
}

/// Nothing is read to make a client: the window's thread makes some at the start, and Linux
/// takes a while to read its certificates.
#[test]
fn a_client_reads_no_certificates_before_it_connects() {
    static READ: AtomicU32 = AtomicU32::new(0);
    let checker = Arc::new(Checker::reading(Box::new(|| {
        READ.fetch_add(1, Ordering::Relaxed);
        Ok(Arc::new(Says(None)))
    })));
    let _ = config_with(checker.clone()).unwrap();
    assert_eq!(READ.load(Ordering::Relaxed), 0);
    let (_, leaf) = issued("files.test");
    for _ in 0..3 {
        asked(&checker, &leaf, "files.test").unwrap();
    }
    assert_eq!(READ.load(Ordering::Relaxed), 1, "once for all connections");
}

/// An issuer's certificate and one it gave `name`.
fn issued(name: &str) -> (CertificateDer<'static>, CertificateDer<'static>) {
    let mut p = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    p.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    let key = rcgen::KeyPair::generate().unwrap();
    let ca = p.self_signed(&key).unwrap().der().clone();
    let issuer = rcgen::Issuer::new(p, key);
    let leaf = rcgen::CertificateParams::new(vec![name.to_owned()])
        .unwrap()
        .signed_by(&rcgen::KeyPair::generate().unwrap(), &issuer)
        .unwrap();
    (ca, leaf.der().clone())
}

fn asked(checker: &Checker, leaf: &CertificateDer<'_>, name: &str) -> Said {
    let name = ServerName::try_from(name.to_owned()).unwrap();
    checker.verify_server_cert(leaf, &[], &name, &[], UnixTime::now())
}

/// A checker whose system says `said`, with `own` as DDM's list.
fn checker(said: C, own: Vec<CertificateDer<'static>>) -> Checker {
    Checker {
        own: Some(Box::new(move || own.clone())),
        ..Checker::reading(Box::new(move || Ok(Arc::new(Says(Some(said.clone()))))))
    }
}

/// How rustls' Windows verifier hands on a failure it has no word for: the system's text.
fn windows_says(code: i32) -> C {
    let e: Box<dyn std::error::Error + Send + Sync> = format!("… (os error {code})").into();
    C::Other(rustls::OtherError(e.into()))
}

/// An older Windows that doesn't know today's issuers: a site browsers open works in DDM.
#[test]
fn an_issuer_windows_does_not_know_is_looked_up_in_ddms_list() {
    let (ca, leaf) = issued("files.test");
    // CERT_E_CHAINING: the issuer isn't on this computer at all.
    for said in [C::UnknownIssuer, windows_says(-2146762486)] {
        let knows = checker(said.clone(), vec![ca.clone()]);
        asked(&knows, &leaf, "files.test").unwrap_or_else(|e| panic!("{said:?}: {e}"));
        // Another site's certificate stays refused, and for what it is.
        let e = asked(&knows, &leaf, "other.test").unwrap_err();
        assert!(e.to_string().contains("other.test"), "{e}");
        // One nobody knows: the system's word.
        let nobody = checker(said.clone(), vec![issued("x.test").0]);
        let e = asked(&nobody, &leaf, "files.test").unwrap_err();
        assert_eq!(
            e.to_string(),
            rustls::Error::InvalidCertificate(said).to_string()
        );
    }
}

/// What Windows has something against stays refused, whoever else trusts it.
#[test]
fn a_certificate_windows_refuses_stays_refused() {
    let (ca, leaf) = issued("files.test");
    for said in [
        C::Revoked,
        C::Expired,
        C::NotValidForName,
        C::InvalidPurpose,
        // TRUST_E_EXPLICIT_DISTRUST, and a chain that breaks a limit its issuer set.
        windows_says(-2146762479),
        windows_says(-2146762477),
    ] {
        let e = asked(
            &checker(said.clone(), vec![ca.clone()]),
            &leaf,
            "files.test",
        );
        assert_eq!(
            e.unwrap_err().to_string(),
            rustls::Error::InvalidCertificate(said).to_string()
        );
    }
}

/// Linux's list is kept, and read again for an issuer that isn't in it: one installed since.
#[test]
fn an_issuer_installed_since_is_found() {
    static READ: AtomicU32 = AtomicU32::new(0);
    let (_, leaf) = issued("files.test");
    let reads = Box::new(|| {
        let n = READ.fetch_add(1, Ordering::Relaxed);
        Ok(Arc::new(Says((n == 0).then_some(C::UnknownIssuer))) as System)
    });
    let mut c = Checker {
        own: None,
        again: Some(Duration::from_secs(3600)),
        ..Checker::reading(reads)
    };
    asked(&c, &leaf, "files.test").unwrap_err();
    asked(&c, &leaf, "files.test").unwrap_err();
    assert_eq!(READ.load(Ordering::Relaxed), 1, "not at every connection");
    c.again = Some(Duration::ZERO);
    asked(&c, &leaf, "files.test").unwrap();
    assert_eq!(READ.load(Ordering::Relaxed), 2);
}

/// The certificate `lab` shows.
async fn certificate_of(lab: &LabServer) -> shown::Shown {
    let stream = tokio::net::TcpStream::connect(lab.addr()).await.unwrap();
    let wait = Duration::from_secs(5);
    shown::shown(stream, "localhost", wait).await.unwrap()
}

/// A certificate allowed for a site is taken from that site alone, and no other one there.
#[tokio::test]
async fn a_certificate_is_allowed_for_its_site_alone() {
    let cfg = || Config {
        tls: true,
        ..Config::default()
    };
    let lab = LabServer::start(cfg()).await.unwrap();
    let its = certificate_of(&lab).await;
    assert!(!its.issuer.is_empty() && its.until.is_some(), "{its:?}");
    let asked = async |lab: &LabServer, checker: Option<Checker>, site: &str| {
        let allowed = vec![allowed::Allowed {
            site: site.into(),
            fingerprint: its.fingerprint,
        }];
        let tls = match checker {
            Some(checker) => config_with(Arc::new(Allowing {
                checker: Arc::new(checker),
                allowed,
            })),
            None => config(Trust {
                allowed: &allowed,
                ..Trust::default()
            }),
        };
        let client = reqwest::Client::builder().tls_backend_preconfigured(tls.unwrap());
        let client = client.build().unwrap();
        client.get(lab.url("/gen/1K")).send().await.is_ok()
    };
    assert!(asked(&lab, None, "localhost").await);
    assert!(asked(&lab, None, "*.LocalHost").await);
    assert!(!asked(&lab, None, "files.test").await, "another site's");
    let other = LabServer::start(cfg()).await.unwrap();
    assert!(!asked(&other, None, "localhost").await, "it changed");
    // Its issuer took it back: nobody's word helps.
    let says = |e: C| Checker::reading(Box::new(move || Ok(Arc::new(Says(Some(e.clone()))))));
    assert!(asked(&lab, Some(says(C::Expired)), "localhost").await);
    assert!(!asked(&lab, Some(says(C::Revoked)), "localhost").await);
}
