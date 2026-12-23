//! The certificates the helpers check servers with: the system's, as DDM's own connections do,
//! and Mozilla's. The helpers bring Mozilla's list alone, so on a computer whose antivirus or
//! company looks into secure connections (with a certificate of its own, trusted by the system)
//! every video failed with "certificate verify failed" while files downloaded.
//!
//! The check itself is never switched off: a server that neither list vouches for is refused.

use super::*;
use base64::Engine as _;

/// The variables a bundle of certificates is named in, for Python, its libraries and curl.
const VARS: [&str; 3] = ["SSL_CERT_FILE", "REQUESTS_CA_BUNDLE", "CURL_CA_BUNDLE"];
/// The bundle is made again after this long (the system's list may change).
const KEPT: Duration = Duration::from_secs(24 * 60 * 60);

/// `ders` as a PEM bundle, each certificate once.
fn pem(ders: impl IntoIterator<Item = Vec<u8>>) -> String {
    let mut seen = std::collections::HashSet::new();
    let mut out = String::new();
    for der in ders {
        let text = base64::engine::general_purpose::STANDARD.encode(&der);
        if !seen.insert(der) {
            continue;
        }
        out.push_str("-----BEGIN CERTIFICATE-----\n");
        for line in text.as_bytes().chunks(64) {
            out.push_str(std::str::from_utf8(line).unwrap_or_default());
            out.push('\n');
        }
        out.push_str("-----END CERTIFICATE-----\n");
    }
    out
}

/// The system's trusted certificates and Mozilla's.
fn every_root() -> String {
    let system = rustls_native_certs::load_native_certs();
    pem(system.certs.iter().map(|c| c.as_ref().to_vec()).chain(
        webpki_root_certs::TLS_SERVER_ROOT_CERTS
            .iter()
            .map(|c| c.as_ref().to_vec()),
    ))
}

/// The bundle in the helpers' folder, made once a day. None: it couldn't be written (the helpers
/// keep their own list).
fn bundle() -> Option<PathBuf> {
    static MADE: Mutex<Option<(PathBuf, Instant)>> = Mutex::new(None);
    let dir = place::folder()?;
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((file, at)) = made.as_ref()
        && file.parent() == Some(&dir)
        && at.elapsed() < KEPT
        && file.is_file()
    {
        return Some(file.clone());
    }
    let file = dir.join("ddm-certificates.pem");
    // Beside it, then in its place: another DDM's helper may be reading it.
    let fresh = dir.join(format!("ddm-certificates-{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&fresh);
    let put = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&fresh)
        .and_then(|mut f| std::io::Write::write_all(&mut f, every_root().as_bytes()))
        .and_then(|()| std::fs::rename(&fresh, &file));
    if let Err(e) = put {
        let _ = std::fs::remove_file(&fresh);
        // Windows won't replace one a helper is reading: that one does. Elsewhere one that can't
        // be replaced isn't DDM's, and isn't trusted (a temporary folder everyone writes to).
        if !(cfg!(windows) && file.is_file()) {
            tracing::warn!("helpers: the system's certificates can't be given to them: {e}");
            return None;
        }
    }
    *made = Some((file.clone(), Instant::now()));
    Some(file)
}

/// Give `cmd`, a helper about to connect, the certificates to check servers with. Whether it
/// has them (the video helper then has to be told to read them).
pub(super) fn give(cmd: &mut Command) -> bool {
    // The person's own choice for such programs stays.
    if std::env::var_os("SSL_CERT_FILE").is_some() {
        return true;
    }
    let Some(file) = bundle() else { return false };
    for var in VARS {
        cmd.env(var, &file);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bundle_holds_each_certificate_once() {
        let text = pem([vec![1u8; 100], vec![2u8; 3], vec![1u8; 100]]);
        assert_eq!(text.matches("BEGIN CERTIFICATE").count(), 2);
        assert!(text.lines().all(|l| l.len() <= 64));
        let first: String = text
            .lines()
            .skip(1)
            .take_while(|l| !l.starts_with('-'))
            .collect();
        let der = base64::engine::general_purpose::STANDARD
            .decode(first)
            .unwrap();
        assert_eq!(der, vec![1u8; 100]);
    }

    /// The bundle given holds Mozilla's list at least, and what the system trusts.
    #[test]
    fn a_helper_is_given_the_system_s_certificates() {
        let mut cmd = Command::new("helper");
        assert!(give(&mut cmd));
        if std::env::var_os("SSL_CERT_FILE").is_some() {
            return;
        }
        for var in VARS {
            let file = cmd
                .get_envs()
                .find(|(k, _)| *k == var)
                .and_then(|(_, v)| v)
                .unwrap();
            let text = std::fs::read_to_string(file).unwrap();
            assert!(
                text.matches("BEGIN CERTIFICATE").count()
                    >= webpki_root_certs::TLS_SERVER_ROOT_CERTS.len()
            );
        }
    }
}
