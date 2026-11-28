//! Pairing's cryptography (pure, tested without a network): an X25519 key exchange whose
//! initiator commits to its key before it sees the other's, then a six-digit code from
//! everything both sides sent, shown on both screens. A device in the middle has to commit to
//! its own key before it knows the other's, so its two exchanges end in the same code only by
//! chance (one in a million); the person who sees the same code on both computers and pairs on
//! both is the proof. The pair's key comes from the same exchange, as do the two "paired"
//! confirmations each side sends once its person said yes.

use aws_lc_rs::agreement;

use crate::keys::{digest, mac};

/// One side's key pair, for one pairing only.
pub struct Ephemeral {
    private: agreement::PrivateKey,
    public: Vec<u8>,
}

impl Ephemeral {
    pub fn new() -> Ephemeral {
        let private = agreement::PrivateKey::generate(&agreement::X25519)
            .expect("the system's random number generator");
        let public = private
            .compute_public_key()
            .expect("an X25519 public key")
            .as_ref()
            .to_vec();
        Ephemeral { private, public }
    }

    pub fn public(&self) -> &[u8] {
        &self.public
    }

    /// The secret shared with the side whose public key is `theirs`; None for a key that isn't
    /// one.
    pub fn agree(&self, theirs: &[u8]) -> Option<Vec<u8>> {
        let peer = agreement::UnparsedPublicKey::new(&agreement::X25519, theirs);
        agreement::agree(&self.private, peer, (), |s| Ok(s.to_vec())).ok()
    }
}

impl Default for Ephemeral {
    fn default() -> Self {
        Ephemeral::new()
    }
}

/// What the initiator commits to before it sees the responder's key: its own, with a nonce.
pub fn commitment(public: &[u8], nonce: &[u8]) -> [u8; 32] {
    digest(&[b"ddm-lan commit v1", public, nonce])
}

/// Everything both sides sent, as each one saw it: the ids, the commitment, both keys, both
/// certificate authorities and the responder's certificate (its SHA-256, as the initiator's
/// connection saw it; a device in the middle shows its own).
pub struct Transcript<'a> {
    pub initiator: &'a str,
    pub responder: &'a str,
    pub commit: &'a [u8],
    pub initiator_key: &'a [u8],
    pub responder_key: &'a [u8],
    pub initiator_ca: &'a [u8],
    pub responder_ca: &'a [u8],
    pub responder_cert: &'a str,
}

/// What an exchange ends with: the pair's key and the code both screens show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agreed {
    pub key: [u8; 32],
    /// Six digits.
    pub code: String,
}

/// The pair's key and code from the exchange's shared secret and its transcript.
pub fn agree(shared: &[u8], t: &Transcript) -> Agreed {
    let th = digest(&[
        b"ddm-lan pairing v1",
        t.initiator.as_bytes(),
        t.responder.as_bytes(),
        t.commit,
        t.initiator_key,
        t.responder_key,
        t.initiator_ca,
        t.responder_ca,
        t.responder_cert.as_bytes(),
    ]);
    let key = mac(shared, &[b"ddm-lan key v1", &th]);
    let sas = mac(shared, &[b"ddm-lan code v1", &th]);
    let n = u32::from_be_bytes([sas[0], sas[1], sas[2], sas[3]]) % 1_000_000;
    Agreed {
        key,
        code: format!("{n:06}"),
    }
}

/// What a side sends once its person said yes (`role`: "initiator" or "responder").
pub fn confirmation(key: &[u8], role: &str) -> [u8; 32] {
    mac(key, &[b"ddm-lan paired v1", role.as_bytes()])
}

/// The code as shown: two groups of three digits.
pub fn shown(code: &str) -> String {
    if code.len() == 6 {
        format!("{} {}", &code[..3], &code[3..])
    } else {
        code.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One side's view of an exchange.
    struct Side {
        eph: Ephemeral,
    }

    fn transcript<'a>(
        commit: &'a [u8],
        ik: &'a [u8],
        rk: &'a [u8],
        cert: &'a str,
    ) -> Transcript<'a> {
        Transcript {
            initiator: "i",
            responder: "r",
            commit,
            initiator_key: ik,
            responder_key: rk,
            initiator_ca: b"ca-i",
            responder_ca: b"ca-r",
            responder_cert: cert,
        }
    }

    #[test]
    fn both_sides_end_with_the_same_key_and_code() {
        let (i, r) = (
            Side {
                eph: Ephemeral::new(),
            },
            Side {
                eph: Ephemeral::new(),
            },
        );
        let nonce = [1u8; 16];
        let commit = commitment(i.eph.public(), &nonce);
        // The responder checks the commitment once the key is revealed.
        assert_eq!(commit, commitment(i.eph.public(), &nonce));
        let si = i.eph.agree(r.eph.public()).unwrap();
        let sr = r.eph.agree(i.eph.public()).unwrap();
        assert_eq!(si, sr);
        let t = transcript(&commit, i.eph.public(), r.eph.public(), "AB:CD");
        let (ai, ar) = (agree(&si, &t), agree(&sr, &t));
        assert_eq!(ai, ar);
        assert_eq!(ai.code.len(), 6);
        assert!(ai.code.bytes().all(|b| b.is_ascii_digit()));
        assert_eq!(shown("482913"), "482 913");
        assert_ne!(
            confirmation(&ai.key, "initiator"),
            confirmation(&ai.key, "responder")
        );
    }

    #[test]
    fn a_device_in_the_middle_shows_other_codes() {
        // The initiator talks to M, M to the responder: two exchanges, two keys.
        let (i, m1, m2, r) = (
            Ephemeral::new(),
            Ephemeral::new(),
            Ephemeral::new(),
            Ephemeral::new(),
        );
        let nonce = [2u8; 16];
        let ci = commitment(i.public(), &nonce);
        let cm = commitment(m1.public(), &nonce);
        let at_i = agree(
            &i.agree(m2.public()).unwrap(),
            &transcript(&ci, i.public(), m2.public(), "MM:MM"),
        );
        let at_r = agree(
            &r.agree(m1.public()).unwrap(),
            &transcript(&cm, m1.public(), r.public(), "RR:RR"),
        );
        assert_ne!(at_i.key, at_r.key);
        // The codes differ but by a one-in-a-million chance; not for these keys.
        assert_ne!(at_i.code, at_r.code);
        // The same keys, but the middle's certificate seen: another code.
        let s = i.agree(r.public()).unwrap();
        let honest = agree(&s, &transcript(&ci, i.public(), r.public(), "RR:RR"));
        let seen_m = agree(&s, &transcript(&ci, i.public(), r.public(), "MM:MM"));
        assert_ne!(honest.code, seen_m.code);
        assert!(i.agree(b"not a key").is_none());
    }
}
