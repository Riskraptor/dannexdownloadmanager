//! Certificates a person allowed for a site by their fingerprint: a server of one's own, or a
//! company's, whose certificate nobody this computer knows vouches for. Each is that very
//! certificate, from that site alone: the server still proves that it holds its key, another
//! certificate there is refused as before, and so is one its issuer took back.

use super::*;
use crate::download::Options;

/// A certificate allowed for a site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Allowed {
    /// Its server, or `*.example.com` for that one and every one under it.
    pub site: String,
    /// SHA-256 of the certificate ([`shown::Shown::fingerprint`]).
    pub fingerprint: [u8; 32],
}

/// Whom a connection trusts.
#[derive(Clone, Copy, Default)]
pub(crate) struct Trust<'a> {
    /// These alone, when there are any (a paired device's).
    pub only: &'a [Vec<u8>],
    /// These beside the system's (the tests' own CA).
    pub extra: &'a [Vec<u8>],
    pub allowed: &'a [Allowed],
}

impl<'a> Trust<'a> {
    pub fn of(opts: &'a Options) -> Trust<'a> {
        Trust {
            only: &opts.trust_only,
            extra: &opts.extra_roots,
            allowed: &opts.allowed,
        }
    }
}

/// [`Checker`], with the person's word where it refuses.
#[derive(Debug)]
pub(super) struct Allowing {
    pub checker: Arc<Checker>,
    pub allowed: Vec<Allowed>,
}

impl Allowing {
    fn allows(&self, shown: &CertificateDer<'_>, server: &ServerName<'_>) -> bool {
        let host = server.to_str();
        let print = shown::fingerprint(shown);
        let mut its = self.allowed.iter().filter(|a| a.fingerprint == print);
        its.any(|a| crate::cookies::site_takes(&a.site, &host))
            // Not one somebody distrusted on this computer.
            && distrusted().is_some_and(|all| all.iter().all(|c| c.as_slice() != shown.as_ref()))
    }
}

/// Whether the refusal `e` is one a person may overrule.
fn may_overrule(e: &rustls::Error) -> bool {
    use rustls::{CertificateError, Error};
    match e {
        Error::InvalidCertificate(e) => !matches!(e, CertificateError::Revoked),
        // A system without certificates can't vouch for anyone.
        e => *e == no_roots(),
    }
}

impl ServerCertVerifier for Allowing {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Said {
        let said = self.checker.verify_server_cert(
            end_entity,
            intermediates,
            server_name,
            ocsp_response,
            now,
        );
        match said {
            Err(e) if may_overrule(&e) && self.allows(end_entity, server_name) => {
                Ok(ServerCertVerified::assertion())
            }
            said => said,
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.checker.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.checker.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.checker.supported_verify_schemes()
    }
}
