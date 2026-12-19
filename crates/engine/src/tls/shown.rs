//! A server's certificate as it shows it, looked at without trusting it: who signed it, for whom,
//! until when, and its fingerprint. The connection ends at the certificate: nothing is asked of
//! the server and nothing it says is used.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use sha2::{Digest, Sha256};

/// A certificate, in what a person can tell it by.
#[derive(Clone, PartialEq, Eq)]
pub struct Shown {
    /// Who signed it ("Example CA"), and for whom ("files.test"); empty: it doesn't say.
    pub issuer: String,
    pub owner: String,
    /// The end of its dates.
    pub until: Option<SystemTime>,
    /// SHA-256 of the whole certificate.
    pub fingerprint: [u8; 32],
}

/// Its fingerprint as text in quotes: a report about a fault leaves those out of the log's lines
/// (a certificate's fingerprint tells whose site it is).
impl std::fmt::Debug for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shown")
            .field("issuer", &self.issuer)
            .field("owner", &self.owner)
            .field("until", &self.until)
            .field("fingerprint", &written(&self.fingerprint))
            .finish()
    }
}

impl Shown {
    /// Signed by itself: nobody else vouches for it.
    pub fn by_itself(&self) -> bool {
        !self.issuer.is_empty() && self.issuer == self.owner
    }
}

/// The certificate the server at the other end of `stream` shows for `host`, at most `wait` for
/// it; None: it showed none.
pub async fn shown(stream: tokio::net::TcpStream, host: &str, wait: Duration) -> Option<Shown> {
    let name = host.trim_matches(['[', ']']).to_owned();
    let name = ServerName::try_from(name).ok()?;
    let look = Arc::new(Look(Mutex::new(None)));
    let provider = super::provider();
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .ok()?
        .dangerous()
        .with_custom_certificate_verifier(look.clone())
        .with_no_client_auth();
    let shake = tokio_rustls::TlsConnector::from(Arc::new(config)).connect(name, stream);
    // It always fails: `Look` accepts nothing.
    let _ = tokio::time::timeout(wait, shake).await;
    let der = look.0.lock().unwrap().take()?;
    read(&der)
}

/// Keeps the certificate it is asked about, and refuses it.
#[derive(Debug)]
struct Look(Mutex<Option<Vec<u8>>>);

impl ServerCertVerifier for Look {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        *self.0.lock().unwrap() = Some(end_entity.to_vec());
        Err(refused())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(refused())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(refused())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        super::provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn refused() -> rustls::Error {
    rustls::Error::General("looked at, not trusted".into())
}

/// What the certificate `der` (X.509, RFC 5280) says of itself.
pub fn read(der: &[u8]) -> Option<Shown> {
    const SEQUENCE: u8 = 0x30;
    const VERSION: u8 = 0xa0;
    let (tag, certificate, _) = value(der)?;
    let (inner, signed, _) = value(certificate)?;
    if (tag, inner) != (SEQUENCE, SEQUENCE) {
        return None;
    }
    let mut rest = signed;
    let mut next = || {
        let (tag, value, after) = value(rest)?;
        rest = after;
        Some((tag, value))
    };
    // The version (left out by the first of them), the number, the algorithm.
    if next()?.0 == VERSION {
        next()?;
    }
    next()?;
    let (_, issuer) = next()?;
    let (_, dates) = next()?;
    let (_, owner) = next()?;
    let (_, _, after) = value(dates)?;
    Some(Shown {
        issuer: name(issuer),
        owner: name(owner),
        until: value(after).and_then(|(tag, v, _)| date(tag, v)),
        fingerprint: fingerprint(der),
    })
}

/// The SHA-256 of a certificate.
pub(super) fn fingerprint(der: &[u8]) -> [u8; 32] {
    Sha256::digest(der).into()
}

/// A fingerprint as browsers write it: `3A:0F:…`.
pub fn written(fingerprint: &[u8; 32]) -> String {
    let pairs: Vec<String> = fingerprint.iter().map(|b| format!("{b:02X}")).collect();
    pairs.join(":")
}

/// A fingerprint read back, with or without its colons.
pub fn fingerprint_of(text: &str) -> Option<[u8; 32]> {
    let plain: String = text.chars().filter(|c| !matches!(c, ':' | ' ')).collect();
    hex::decode(plain).ok()?.try_into().ok()
}

/// The DER value `bytes` begin with: its tag, its content, and what follows it.
fn value(bytes: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = bytes.split_first()?;
    let (&first, rest) = rest.split_first()?;
    let (len, rest) = match first {
        0..=0x7f => (usize::from(first), rest),
        // So many bytes of length follow (a certificate needs three at the most).
        0x81..=0x84 => {
            let (len, rest) = rest.split_at_checked(usize::from(first & 0x7f))?;
            let len = len.iter().fold(0usize, |n, b| n << 8 | usize::from(*b));
            (len, rest)
        }
        _ => return None,
    };
    let (content, after) = rest.split_at_checked(len)?;
    Some((tag, content, after))
}

/// A name's common name, else its organisation's; "" when it has neither.
fn name(mut parts: &[u8]) -> String {
    const COMMON_NAME: &[u8] = &[0x55, 4, 3];
    const ORGANISATION: &[u8] = &[0x55, 4, 10];
    let mut organisation = String::new();
    while let Some((_, set, after)) = value(parts) {
        parts = after;
        let part = value(set).and_then(|(_, pair, _)| {
            let (_, kind, rest) = value(pair)?;
            let (tag, v, _) = value(rest)?;
            Some((kind, words(tag, v)))
        });
        match part {
            Some((COMMON_NAME, words)) if !words.is_empty() => return words,
            Some((ORGANISATION, words)) => organisation = words,
            _ => {}
        }
    }
    organisation
}

/// A text of a name, on one line and no longer than one.
fn words(tag: u8, v: &[u8]) -> String {
    const UTF_16: u8 = 0x1e;
    const MOST: usize = 100;
    let text = if tag == UTF_16 {
        let units = v.as_chunks().0.iter().map(|b| u16::from_be_bytes(*b));
        String::from_utf16_lossy(&units.collect::<Vec<u16>>())
    } else {
        String::from_utf8_lossy(v).into_owned()
    };
    let shown = text.chars().filter(|c| !c.is_control()).take(MOST);
    shown.collect::<String>().trim().to_owned()
}

/// A date: `YYMMDDHHMMSSZ`, or with the whole year.
fn date(tag: u8, v: &[u8]) -> Option<SystemTime> {
    const SHORT: u8 = 0x17;
    let digits = std::str::from_utf8(v).ok()?.strip_suffix('Z')?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (year, rest) = digits.split_at_checked(if tag == SHORT { 2 } else { 4 })?;
    let year: u64 = year.parse().ok()?;
    let year = match tag {
        SHORT if year < 50 => 2000 + year,
        SHORT => 1900 + year,
        _ => year,
    };
    let two = |at: usize| rest.get(at..at + 2)?.parse::<u64>().ok();
    let (month, day) = (two(0)?, two(2)?);
    let (hour, minute, second) = (two(4)?, two(6)?, two(8)?);
    if !(1970..10_000).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let secs = days(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(secs))
}

/// The days from 1970 to this one.
fn days(year: u64, month: u64, day: u64) -> u64 {
    // Years that begin in March: the leap day is their last.
    let (y, m) = match month {
        1 | 2 => (year - 1, month + 9),
        _ => (year, month - 3),
    };
    let leaps = y / 4 - y / 100 + y / 400;
    365 * y + leaps + (153 * m + 2) / 5 + day - 1 - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(t: SystemTime) -> u64 {
        t.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs()
    }

    #[test]
    fn a_certificate_in_the_log_has_its_fingerprint_in_quotes() {
        let shown = Shown {
            issuer: "Example CA".into(),
            owner: "files.test".into(),
            until: None,
            fingerprint: [0xab; 32],
        };
        let said = format!("{shown:?}");
        assert!(said.contains("fingerprint: \"AB:AB:"), "{said}");
    }

    #[test]
    fn a_certificate_tells_who_signed_it_and_until_when() {
        // Built by hand: SEQ { SEQ { version, number, algorithm, issuer, dates, owner } }.
        fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
            let body = parts.concat();
            let mut out = vec![tag];
            match body.len() {
                n @ 0..=0x7f => out.push(n as u8),
                n => out.extend([0x82, (n >> 8) as u8, n as u8]),
            }
            out.extend(body);
            out
        }
        let part = |kind: u8, tag: u8, text: &[u8]| {
            let pair = der(0x30, &[&der(6, &[&[0x55, 4, kind]]), &der(tag, &[text])]);
            der(0x31, &[&pair])
        };
        let issuer = der(
            0x30,
            &[
                &part(10, 0x13, b"Example Ltd"),
                &part(3, 0x0c, "Prüf CA".as_bytes()),
            ],
        );
        let owner = der(0x30, &[&part(10, 0x1e, b"\0D\0D\0M")]);
        let dates = der(
            0x30,
            &[
                &der(0x17, &[b"260101000000Z"]),
                &der(0x17, &[b"271231235959Z"]),
            ],
        );
        let signed = der(
            0x30,
            &[
                &der(0xa0, &[&der(2, &[&[2]])]),
                &der(2, &[&[1; 20]]),
                &der(0x30, &[&der(6, &[&[42]])]),
                &issuer,
                &dates,
                &owner,
                &[0x30, 0x82, 0, 0],
            ],
        );
        let whole = der(0x30, &[&signed]);
        let c = read(&whole).unwrap();
        assert_eq!((c.issuer.as_str(), c.owner.as_str()), ("Prüf CA", "DDM"));
        // 2027-12-31 23:59:59.
        assert_eq!(c.until.map(secs), Some(1_830_297_599));
        assert!(!c.by_itself());
        // Cut anywhere, it is no certificate, and nothing breaks.
        for n in 0..whole.len() {
            assert_eq!(read(&whole[..n]), None, "{n}");
        }
    }

    #[test]
    fn a_fingerprint_is_read_back_as_written() {
        let print: [u8; 32] = std::array::from_fn(|i| i as u8 * 8);
        let text = written(&print);
        assert!(
            text.starts_with("00:08:10:18") && text.len() == 95,
            "{text}"
        );
        assert_eq!(fingerprint_of(&text), Some(print));
        assert_eq!(
            fingerprint_of(&text.to_lowercase().replace(':', "")),
            Some(print)
        );
        assert_eq!(fingerprint_of(&text[..80]), None);
        assert_eq!(fingerprint_of(""), None);
    }

    #[test]
    fn dates_are_read_in_both_writings() {
        assert_eq!(date(0x17, b"700101000000Z").map(secs), Some(0));
        assert_eq!(
            date(0x18, b"20240229120000Z").map(secs),
            Some(1_709_208_000)
        );
        assert_eq!(date(0x17, b"261332000000Z"), None);
        assert_eq!(date(0x17, b"2601010000Z"), None);
        assert_eq!(date(0x18, "２０".as_bytes()), None);
    }
}
