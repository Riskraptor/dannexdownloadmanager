//! The keys LAN Boost's requests and announcements are made with: HMAC-SHA-256 under a paired
//! device's key, compared in constant time; the tokens a request carries; random values.

use aws_lc_rs::hmac;

/// `n` random bytes from the system's generator.
pub fn random(n: usize) -> Vec<u8> {
    mdm_remote::devices::random(n)
}

/// HMAC-SHA-256 of `parts`, one after another, each prefixed with its length (so that
/// ("ab", "c") and ("a", "bc") differ), under `key`.
pub fn mac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let k = hmac::Key::new(hmac::HMAC_SHA256, key);
    let mut ctx = hmac::Context::with_key(&k);
    for p in parts {
        ctx.update(&(p.len() as u64).to_be_bytes());
        ctx.update(p);
    }
    let tag = ctx.sign();
    let mut out = [0u8; 32];
    out.copy_from_slice(tag.as_ref());
    out
}

/// SHA-256 of `parts`, each prefixed with its length.
pub fn digest(parts: &[&[u8]]) -> [u8; 32] {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    for p in parts {
        h.update((p.len() as u64).to_be_bytes());
        h.update(p);
    }
    h.finalize().into()
}

/// Whether `a` and `b` are the same, in time that doesn't depend on where they differ.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    aws_lc_rs::constant_time::verify_slices_are_equal(a, b).is_ok()
}

/// The token DDM `from` sends with its requests to DDM `to`, both ids, under their pair's
/// `key`: one for each direction, so one side's can't be played back as the other's.
pub fn token(key: &[u8], from: &str, to: &str) -> String {
    hex::encode(mac(
        key,
        &[b"ddm-lan request v1", from.as_bytes(), to.as_bytes()],
    ))
}

/// The `Authorization` header DDM `from` sends to `to`.
pub fn authorization(key: &[u8], from: &str, to: &str) -> String {
    format!("DDM-Peer {from} {}", token(key, from, to))
}

/// An `Authorization` header's sender and token (`DDM-Peer <id> <token>`).
pub fn parse_authorization(header: &str) -> Option<(&str, &str)> {
    let rest = header.trim().strip_prefix("DDM-Peer ")?;
    let (id, token) = rest.trim().split_once(' ')?;
    let ok = |s: &str| !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_hexdigit());
    (ok(id) && ok(token.trim())).then(|| (id, token.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_per_direction_and_per_key() {
        let k = [7u8; 32];
        let ab = token(&k, "aa", "bb");
        assert_eq!(ab.len(), 64);
        assert_ne!(ab, token(&k, "bb", "aa"), "each direction its own");
        assert_ne!(ab, token(&[8u8; 32], "aa", "bb"), "each pair its own");
        assert_eq!(ab, token(&k, "aa", "bb"));
        let h = authorization(&k, "aa", "bb");
        assert_eq!(parse_authorization(&h), Some(("aa", ab.as_str())));
        assert_eq!(parse_authorization("Bearer x"), None);
        assert_eq!(parse_authorization("DDM-Peer aa"), None);
        assert_eq!(parse_authorization("DDM-Peer a;a 00"), None);
    }

    #[test]
    fn parts_are_kept_apart() {
        assert_ne!(mac(b"k", &[b"ab", b"c"]), mac(b"k", &[b"a", b"bc"]));
        assert_ne!(digest(&[b"ab", b"c"]), digest(&[b"a", b"bc"]));
        assert!(same(b"abc", b"abc"));
        assert!(!same(b"abc", b"abd"));
        assert!(!same(b"abc", b"ab"));
        assert_ne!(random(16), random(16));
    }
}
