//! One secret on disk (the proxy's password, a debrid account's credential, #44). In the
//! system's keychain once it holds it: the settings then keep its reference (secrets.rs,
//! `keychain:…`, written by [`Settings::for_disk`]). Until then, and where no keychain is used:
//! Windows seals it with DPAPI, for this account on this computer; Linux and macOS keep it as it
//! is, in the data folder only its owner may read (mdm_ipc::private_dir). A secret that can't be
//! opened (the file copied to another account) reads as none: sign in again.

use serde::{Deserialize, Deserializer, Serializer};

use crate::secrets::REF;

#[cfg(windows)]
const SEALED: &str = "dpapi:";
/// Before a secret kept as it is that would read as a reference (`keychain:…`), or as one
/// of these.
const PLAIN: &str = "plain:";

pub fn serialize<S: Serializer>(v: &str, s: S) -> Result<S::Ok, S::Error> {
    if crate::secrets::is_prepared() {
        return s.serialize_str(v);
    }
    s.serialize_str(&seal(v))
}

pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(open(&String::deserialize(d)?))
}

pub(crate) fn seal(pw: &str) -> String {
    #[cfg(windows)]
    if !pw.is_empty()
        && let Some(sealed) = crate::win32::protect(pw)
    {
        use base64::Engine as _;
        return format!(
            "{SEALED}{}",
            base64::engine::general_purpose::STANDARD.encode(sealed)
        );
    }
    if pw.starts_with(REF) || escaped(pw).is_some() {
        return format!("{PLAIN}{pw}");
    }
    pw.to_owned()
}

/// What `seal` escaped: `plain:` before a reference or another `plain:` (a plain secret from
/// before that starts with `plain:` alone reads as it is).
fn escaped(stored: &str) -> Option<&str> {
    stored
        .strip_prefix(PLAIN)
        .filter(|rest| rest.starts_with(REF) || rest.starts_with(PLAIN))
}

pub(crate) fn open(stored: &str) -> String {
    // Read as the disk has it (store::keep_generations only checks that a list reads).
    if crate::secrets::is_prepared() {
        return stored.to_owned();
    }
    if stored.starts_with(REF) {
        return crate::secrets::vault().open(stored);
    }
    if let Some(plain) = escaped(stored) {
        return plain.to_owned();
    }
    #[cfg(windows)]
    if let Some(b64) = stored.strip_prefix(SEALED) {
        use base64::Engine as _;
        return base64::engine::general_purpose::STANDARD
            .decode(b64)
            .ok()
            .and_then(|b| crate::win32::unprotect(&b))
            .unwrap_or_default();
    }
    stored.to_owned()
}
