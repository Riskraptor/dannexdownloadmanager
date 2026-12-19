//! The certificates secure connections (HTTPS, FTPS, DNS over TLS or HTTPS) check servers with:
//! the system's ([`Checker`]). They are read at the first secure connection, once for all of DDM:
//! making a client reads nothing (Linux reads its whole bundle, which held the window up at the
//! start).
//!
//! A system without any (a minimal Linux without the `ca-certificates` package, #264) still gives
//! every client: plain HTTP and FTP work, and each secure connection fails with [`NO_ROOTS`],
//! which the engine reports as `Error::NoCertificates`. The torrent session's HTTP clients take
//! the same setup (mdm-torrent), so a session still starts there: DHT, peers and plain HTTP
//! trackers work, HTTPS trackers fail with [`NO_ROOTS`].

use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};

pub mod allowed;
pub(crate) mod fault;
pub mod shown;

use self::allowed::Allowing;
pub(crate) use self::allowed::Trust;

/// Why a secure connection failed on a system without certificates: the error its handshake
/// gives, in English (the command line and the event log); the interfaces word it themselves.
pub const NO_ROOTS: &str = "this system has no trusted certificates to check the server with \
                            (install the ca-certificates package)";

/// The crypto provider DDM's own TLS configurations use (the one reqwest uses too).
pub(crate) fn provider() -> Arc<CryptoProvider> {
    static PROVIDER: OnceLock<Arc<CryptoProvider>> = OnceLock::new();
    PROVIDER
        .get_or_init(|| Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .clone()
}

/// `builder` with DDM's own check of servers ([`web_config`]). DDM's own clients get it through
/// `net::bind_client`; the torrent session's (trackers, UPnP) through librqbit's
/// `SessionOptions::configure_http_client` (mdm-torrent).
pub fn configure(builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    match web_config(Trust::default()) {
        Ok(tls) => builder.tls_backend_preconfigured(tls),
        // Only a provider without today's protocol versions: reqwest's own words for it.
        Err(_) => builder,
    }
}

/// [`config`] for the web: HTTP/2 offered, as browsers do.
pub(crate) fn web_config(trust: Trust<'_>) -> Result<ClientConfig, rustls::Error> {
    let mut tls = config(trust)?;
    tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(tls)
}

/// DDM's own TLS client configuration: servers checked as the system does, and as `trust` says
/// beside it. One for each client: what it keeps of its servers to connect faster again stays
/// its own.
pub(crate) fn config(trust: Trust<'_>) -> Result<ClientConfig, rustls::Error> {
    if trust.only.is_empty() {
        let checker = if trust.extra.is_empty() {
            Checker::system()
        } else {
            Arc::new(Checker::trusting(trust.extra))
        };
        if trust.allowed.is_empty() {
            return config_with(checker);
        }
        return config_with(Arc::new(Allowing {
            checker,
            allowed: trust.allowed.to_vec(),
        }));
    }
    let mut roots = RootCertStore::empty();
    let only = trust.only.iter();
    roots.add_parsable_certificates(only.map(|der| CertificateDer::from(der.clone())));
    Ok(ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth())
}

fn config_with(checker: System) -> Result<ClientConfig, rustls::Error> {
    Ok(ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(checker)
        .with_no_client_auth())
}

/// Whether `e` (or one of its causes) is a secure connection refused for want of certificates.
pub fn is_no_roots(e: &(dyn std::error::Error + 'static)) -> bool {
    let mut next = Some(e);
    while let Some(e) = next {
        if e.to_string().contains(NO_ROOTS) {
            return true;
        }
        next = e.source();
    }
    false
}

fn no_roots() -> rustls::Error {
    rustls::Error::General(NO_ROOTS.to_owned())
}

type System = Arc<dyn ServerCertVerifier>;
type Read = Box<dyn Fn() -> Result<System, rustls::Error> + Send + Sync>;
type Issuers = Box<dyn Fn() -> Vec<CertificateDer<'static>> + Send + Sync>;
type Said = Result<ServerCertVerified, rustls::Error>;

/// How old the system's list must be to be read again for a server whose issuer isn't in it.
const READ_AGAIN: Duration = Duration::from_secs(30);

/// Checks a server's certificate with the system's list.
///
/// Windows and macOS are asked at each connection. Linux's list is read once and kept; a server
/// whose issuer isn't in it has it read again first (a company's certificate installed since, or
/// the `ca-certificates` package itself).
///
/// On Windows, which gets its issuers from Microsoft as it needs them, one that can't (an older
/// Windows, or one kept from asking) knows few of today's: sites opened in browsers that bring
/// lists of their own, and failed in DDM alone. There an unknown issuer is looked up in Mozilla's
/// list, which comes with DDM ([`Checker::second_look`]). Only an unknown one: a certificate
/// Windows calls revoked, distrusted, expired or another site's stays refused. Not on Linux, whose
/// list is Mozilla's already, nor on macOS, which keeps its own up to date: an issuer missing
/// there was taken out on purpose.
pub(crate) struct Checker {
    provider: Arc<CryptoProvider>,
    read: Read,
    system: Mutex<Option<(System, Instant)>>,
    /// Read again when older than this ([`READ_AGAIN`]), where it is a list that DDM reads.
    again: Option<Duration>,
    /// The issuers looked through when the system doesn't know one.
    own: Option<Issuers>,
}

impl std::fmt::Debug for Checker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Checker").finish_non_exhaustive()
    }
}

impl Checker {
    /// The one all of DDM's connections share.
    fn system() -> Arc<Checker> {
        static SYSTEM: OnceLock<Arc<Checker>> = OnceLock::new();
        SYSTEM
            .get_or_init(|| {
                Arc::new(Checker::reading(Box::new(|| {
                    rustls_platform_verifier::Verifier::new(provider())
                        .map(|v| Arc::new(v) as System)
                        // Only a Linux without any.
                        .map_err(|_| no_roots())
                })))
            })
            .clone()
    }

    /// The system's, with `extra` certificates also trusted.
    fn trusting(extra: &[Vec<u8>]) -> Checker {
        let extra: Vec<CertificateDer<'static>> = extra.iter().map(|c| c.clone().into()).collect();
        Checker::reading(Box::new(move || {
            rustls_platform_verifier::Verifier::new_with_extra_roots(extra.clone(), provider())
                .map(|v| Arc::new(v) as System)
        }))
    }

    fn reading(read: Read) -> Checker {
        Checker {
            provider: provider(),
            read,
            system: Mutex::default(),
            again: (!cfg!(any(windows, target_vendor = "apple"))).then_some(READ_AGAIN),
            own: cfg!(windows)
                .then(|| Box::new(|| webpki_root_certs::TLS_SERVER_ROOT_CERTS.to_vec()) as Issuers),
        }
    }

    /// The system's list and when it was read: now when it wasn't yet, or longer than `most` ago.
    fn list(&self, most: Option<Duration>) -> Result<(System, Instant), rustls::Error> {
        let mut held = self.system.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((list, at)) = &*held
            && most.is_none_or(|most| at.elapsed() < most)
        {
            return Ok((list.clone(), *at));
        }
        let list = (self.read)()?;
        let at = Instant::now();
        *held = Some((list.clone(), at));
        Ok((list, at))
    }

    /// What DDM's own list of issuers says of the certificates `shown`, `asked` of it; None: the
    /// system's word stays (an issuer it doesn't know either, or one distrusted here).
    fn second_look(
        &self,
        shown: &[&CertificateDer<'_>],
        asked: impl Fn(&dyn ServerCertVerifier) -> Said,
    ) -> Option<Said> {
        let own = self.own.as_ref()?;
        let banned = distrusted()?;
        let allowed = |c: &CertificateDer<'_>| banned.iter().all(|b| b.as_slice() != c.as_ref());
        if !shown.iter().all(|c| allowed(c)) {
            return None;
        }
        let mut roots = RootCertStore::empty();
        roots.add_parsable_certificates(own().into_iter().filter(|c| allowed(c)));
        let checker =
            WebPkiServerVerifier::builder_with_provider(roots.into(), self.provider.clone())
                .build()
                .ok()?;
        Some(asked(&*checker)).filter(|said| !unknown_issuer(said) && !only_its_name(said))
    }
}

/// Signed by another than the one listed under its issuer's name: as unknown as any.
fn only_its_name(said: &Said) -> bool {
    use rustls::{CertificateError, Error};
    matches!(
        said,
        Err(Error::InvalidCertificate(CertificateError::BadSignature))
    )
}

/// The issuer isn't known, and nothing else was found wrong.
fn unknown_issuer(said: &Said) -> bool {
    use rustls::{CertificateError, Error};
    match said {
        Err(Error::InvalidCertificate(CertificateError::UnknownIssuer)) => true,
        // Windows' CERT_E_CHAINING, which rustls has no word for: the issuer's own certificate
        // isn't on this computer.
        Err(Error::InvalidCertificate(CertificateError::Other(e))) => {
            e.to_string().ends_with("(os error -2146762486)")
        }
        _ => false,
    }
}

/// The certificates someone distrusted on this computer ("Untrusted Certificates"); None when
/// that can't be told.
#[cfg(windows)]
fn distrusted() -> Option<Vec<Vec<u8>>> {
    // The user's store shows the computer's too.
    let store = schannel::cert_store::CertStore::open_current_user("Disallowed").ok()?;
    Some(store.certs().map(|c| c.to_der().to_vec()).collect())
}

/// Elsewhere the system's word is the last (`Checker::own`).
#[cfg(not(windows))]
fn distrusted() -> Option<Vec<Vec<u8>>> {
    Some(Vec::new())
}

impl ServerCertVerifier for Checker {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Said {
        let ask = |list: &dyn ServerCertVerifier| {
            list.verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now)
        };
        let (list, read) = self.list(None)?;
        let mut said = ask(&*list);
        if unknown_issuer(&said) && self.again.is_some_and(|again| read.elapsed() >= again) {
            said = ask(&*self.list(self.again)?.0);
        }
        if unknown_issuer(&said) {
            let shown: Vec<_> = std::iter::once(end_entity).chain(intermediates).collect();
            if let Some(better) = self.second_look(&shown, ask) {
                return better;
            }
        }
        said
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let known = &self.provider.signature_verification_algorithms;
        verify_tls12_signature(message, cert, dss, known)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let known = &self.provider.signature_verification_algorithms;
        verify_tls13_signature(message, cert, dss, known)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[cfg(test)]
mod tests;
