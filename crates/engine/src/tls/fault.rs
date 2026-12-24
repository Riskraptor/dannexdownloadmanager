//! What a failed connection says for certain: what is wrong with the server's certificate, or that
//! its name has no address. Told from the errors other crates wrap, and said as itself, with the
//! server's name, instead of "cannot connect to the server".

use std::error::Error as StdError;
use std::io;

use crate::dns::DnsError;
use crate::download::Error;

/// What is wrong with a server's certificate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CertFault {
    /// Out of its dates, or this computer's clock is wrong.
    Expired,
    /// Another site's.
    OtherName,
    /// Nobody this computer knows vouches for it.
    UnknownIssuer,
    /// Its issuer took it back.
    Revoked,
    /// Anything else, as rustls or the system words it.
    Other(String),
}

impl CertFault {
    /// What rustls' `words` for a failed handshake say of the certificate; None when the failure
    /// isn't the certificate's. The words rather than the error: the FTP client gives no more.
    pub(crate) fn said(words: &str) -> Option<CertFault> {
        let (_, what) = words.split_once("invalid peer certificate: ")?;
        let is = |starts: &[&str]| starts.iter().any(|s| what.starts_with(s));
        let expired = [
            "Expired",
            "certificate expired",
            "NotValidYet",
            "certificate not valid yet",
        ];
        Some(if is(&expired) && !is(&["ExpiredRevocationList"]) {
            CertFault::Expired
        } else if is(&["NotValidForName", "certificate not valid for name"]) {
            CertFault::OtherName
        } else if is(&["UnknownIssuer"]) {
            CertFault::UnknownIssuer
        } else if is(&["Revoked"]) {
            CertFault::Revoked
        } else if let Some(fault) = CertFault::by_apples_number(what) {
            fault
        } else {
            CertFault::Other(crate::download::strip_os_error_code(what))
        })
    }

    /// What macOS found, by its own number at the end of its words, for the faults rustls gives no
    /// name of its own: `Other(OtherError("“files.test” certificate is not trusted: -67843"))`.
    fn by_apples_number(what: &str) -> Option<CertFault> {
        let (_, number) = what.rsplit_once(": -")?;
        match number.trim_end_matches(|c: char| !c.is_ascii_digit()) {
            // errSecNotTrusted
            "67843" => Some(CertFault::UnknownIssuer),
            // errSecCertificateExpired, errSecCertificateNotValidYet
            "67818" | "67819" => Some(CertFault::Expired),
            _ => None,
        }
    }

    /// In English, of `host`'s certificate (the command line, the event log).
    pub(crate) fn describe(&self, host: &str) -> String {
        match self {
            CertFault::Expired => {
                format!("{host}'s certificate is out of date, or this computer's clock is wrong")
            }
            CertFault::OtherName => format!("{host} showed another site's certificate"),
            CertFault::UnknownIssuer => {
                format!("{host}'s certificate comes from an issuer this computer doesn't know")
            }
            CertFault::Revoked => format!("{host}'s certificate was taken back by its issuer"),
            CertFault::Other(why) => format!("{host}'s certificate can't be trusted ({why})"),
        }
    }
}

/// What `e`, or an error inside it, says for certain of the request to `host`.
pub(crate) fn known(e: &(dyn StdError + 'static), host: &str) -> Option<Error> {
    let of = |e: &(dyn StdError + 'static)| {
        if let Some(name) = e.downcast_ref::<DnsError>() {
            // The adapter's refusal is the network's, told as before.
            return (!matches!(name, DnsError::Adapter(_))).then(|| Error::Name(name.clone()));
        }
        let fault = CertFault::said(&e.downcast_ref::<rustls::Error>()?.to_string())?;
        Some(Error::Certificate {
            host: host.to_owned(),
            fault,
        })
    };
    let mut next = Some(e);
    while let Some(e) = next {
        if let Some(known) = of(e) {
            return Some(known);
        }
        // What an `io::Error` carries (another one, often) isn't among its sources.
        let carried = e.downcast_ref::<io::Error>().and_then(io::Error::get_ref);
        next = match carried {
            Some(inside) => Some(inside),
            None => e.source(),
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::CertificateError as C;
    use rustls::pki_types::{ServerName, UnixTime};

    #[test]
    fn a_certificates_fault_is_told_from_rustls_words() {
        let said =
            |e: C| CertFault::said(&rustls::Error::InvalidCertificate(e).to_string()).unwrap();
        let at = |s| UnixTime::since_unix_epoch(std::time::Duration::from_secs(s));
        for e in [
            C::Expired,
            C::NotValidYet,
            C::ExpiredContext {
                time: at(9),
                not_after: at(5),
            },
            C::NotValidYetContext {
                time: at(5),
                not_before: at(9),
            },
        ] {
            assert_eq!(said(e.clone()), CertFault::Expired, "{e:?}");
        }
        for e in [
            C::NotValidForName,
            C::NotValidForNameContext {
                expected: ServerName::try_from("files.test").unwrap(),
                presented: vec!["other.test".into()],
            },
        ] {
            assert_eq!(said(e.clone()), CertFault::OtherName, "{e:?}");
        }
        assert_eq!(said(C::UnknownIssuer), CertFault::UnknownIssuer);
        assert_eq!(said(C::Revoked), CertFault::Revoked);
        assert!(matches!(said(C::BadSignature), CertFault::Other(_)));
        let list = said(C::ExpiredRevocationList);
        assert!(matches!(list, CertFault::Other(_)));
        assert_eq!(CertFault::said("connection reset by peer"), None);
    }

    /// A home server's own certificate on a Mac was "can't be trusted (Other(...))", without the
    /// button that allows it.
    #[test]
    fn a_certificates_fault_is_told_from_macos_words() {
        let said = |found: &str| {
            let words: Box<dyn StdError + Send + Sync> = found.into();
            let e = C::Other(rustls::OtherError(words.into()));
            CertFault::said(&rustls::Error::InvalidCertificate(e).to_string()).unwrap()
        };
        let not_trusted = said("“files.test” certificate is not trusted: -67843");
        assert_eq!(not_trusted, CertFault::UnknownIssuer);
        for expired in [
            "“files.test” certificate is expired: -67818",
            "“files.test” certificate is not valid yet: -67819",
        ] {
            assert_eq!(said(expired), CertFault::Expired, "{expired}");
        }
        let weak = said("“files.test” certificate uses a weak key: -67901");
        assert!(matches!(weak, CertFault::Other(_)));
    }

    /// Wherever it is in the error: rustls' travels inside an `io::Error`.
    #[test]
    fn what_is_certain_is_found_inside_other_errors() {
        let tls = rustls::Error::InvalidCertificate(C::Expired);
        let Some(Error::Certificate { host, fault }) = known(&io::Error::other(tls), "files.test")
        else {
            panic!("a certificate's fault");
        };
        assert_eq!((host.as_str(), fault), ("files.test", CertFault::Expired));
        let name = DnsError::System {
            host: "nowhere.test".into(),
            why: String::new(),
        };
        let found = known(&io::Error::other(name.clone()), "files.test");
        assert!(matches!(found, Some(Error::Name(n)) if n == name));
        assert!(known(&io::Error::other("reset"), "files.test").is_none());
    }
}
