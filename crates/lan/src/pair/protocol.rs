//! Pairing's cryptography (pure, tested without a network).
//!
//! 1. The initiator commits to everything of its own: its X25519 key, a nonce, its certificate
//!    authority, its id and its name (`commitment`), and sends only the commitment.
//! 2. The responder answers with everything of its own: its key, its authority, its id and name.
//!    It has seen nothing of the initiator's but a hash.
//! 3. The initiator reveals; the responder checks the reveal against the commitment in full
//!    (`opens`). Each side refuses an authority that isn't a small CA certificate (`ca_ok`).
//! 4. Both derive the pair's key and a six-digit code from the shared secret and everything both
//!    sent, the responder's certificate as the initiator's connection saw it too (`agree`).
//!
//! A device in the middle runs two exchanges. Toward the responder it must commit to all of its
//! values before it sees the responder's; toward the initiator it must send all of its values
//! before the initiator's key is revealed. Neither code can be steered, so the two match by
//! chance only, one in a million for each try; the Pair window locks after a few failed tries.
//! The person who sees the same code on both computers and pairs on both is the proof. The two
//! "paired" confirmations and a cancel's come from the pair's key.

use aws_lc_rs::agreement;

use crate::keys::{digest, mac};

/// The largest certificate authority taken (DDM's own is about 600 bytes).
pub const CA_MOST: usize = 4096;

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

/// One side's own values in an exchange.
#[derive(Clone, Copy, Debug)]
pub struct Side<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub key: &'a [u8],
    pub ca: &'a [u8],
}

/// What the initiator commits to before it sees anything of the responder's: all of its own
/// values, with a nonce.
pub fn commitment(own: &Side, nonce: &[u8]) -> [u8; 32] {
    digest(&[
        b"ddm-lan commit v2",
        own.key,
        nonce,
        own.ca,
        own.id.as_bytes(),
        own.name.as_bytes(),
    ])
}

/// Whether `revealed` (with `nonce`) is what `commit` committed to, every value of it.
pub fn opens(commit: &[u8], revealed: &Side, nonce: &[u8]) -> bool {
    crate::keys::same(&commitment(revealed, nonce), commit)
}

/// Whether `der` is a certificate authority as DDM makes one: one small, self-signed X.509
/// certificate allowed to sign others, nothing after it.
pub fn ca_ok(der: &[u8]) -> bool {
    if der.is_empty() || der.len() > CA_MOST {
        return false;
    }
    match x509_parser::parse_x509_certificate(der) {
        Ok((rest, cert)) => rest.is_empty() && cert.is_ca() && cert.subject() == cert.issuer(),
        Err(_) => false,
    }
}

/// Everything both sides sent, as each one saw it, and the responder's certificate (its SHA-256,
/// as the initiator's connection saw it; a device in the middle shows its own).
pub struct Transcript<'a> {
    pub initiator: Side<'a>,
    pub responder: Side<'a>,
    pub commit: &'a [u8],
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
    let (i, r) = (&t.initiator, &t.responder);
    let th = digest(&[
        b"ddm-lan pairing v2",
        i.id.as_bytes(),
        i.name.as_bytes(),
        i.key,
        i.ca,
        r.id.as_bytes(),
        r.name.as_bytes(),
        r.key,
        r.ca,
        t.commit,
        t.responder_cert.as_bytes(),
    ]);
    let key = mac(shared, &[b"ddm-lan key v2", &th]);
    let sas = mac(shared, &[b"ddm-lan code v2", &th]);
    let n = u32::from_be_bytes([sas[0], sas[1], sas[2], sas[3]]) % 1_000_000;
    Agreed {
        key,
        code: format!("{n:06}"),
    }
}

/// What a side sends once its person said yes (`role`: "initiator" or "responder"), or to
/// cancel ("cancel").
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

    /// A certificate authority as DDM makes one (its own, self-signed), or a leaf.
    pub(crate) fn ca(name: &str, is_ca: bool) -> Vec<u8> {
        let mut p = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
        p.distinguished_name
            .push(rcgen::DnType::CommonName, name.to_owned());
        if is_ca {
            p.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Constrained(1));
        }
        let key = rcgen::KeyPair::generate().unwrap();
        p.self_signed(&key).unwrap().der().to_vec()
    }

    fn side<'a>(id: &'a str, name: &'a str, e: &'a Ephemeral, ca: &'a [u8]) -> Side<'a> {
        Side {
            id,
            name,
            key: e.public(),
            ca,
        }
    }

    #[test]
    fn both_sides_end_with_the_same_key_and_code() {
        let (ei, er) = (Ephemeral::new(), Ephemeral::new());
        let (cai, car) = (ca("I", true), ca("R", true));
        let (i, r) = (
            side("i", "WORK-PC", &ei, &cai),
            side("r", "LIVING-ROOM-PC", &er, &car),
        );
        let nonce = [1u8; 16];
        let commit = commitment(&i, &nonce);
        assert!(opens(&commit, &i, &nonce));
        let si = ei.agree(er.public()).unwrap();
        let sr = er.agree(ei.public()).unwrap();
        assert_eq!(si, sr);
        let t = Transcript {
            initiator: i,
            responder: r,
            commit: &commit,
            responder_cert: "AB:CD",
        };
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

    /// The attack the commitment stops: a device in the middle that has seen the responder's key
    /// and authority tries other authorities (or names, or keys) to make its code match; none
    /// opens the commitment it had to send first, so the responder refuses each one.
    #[test]
    fn nothing_committed_can_be_changed_after_seeing_the_other_side() {
        let (em, er) = (Ephemeral::new(), Ephemeral::new());
        let (cam, car) = (ca("M", true), ca("R", true));
        let m = side("m", "WORK-PC", &em, &cam);
        let nonce = [7u8; 16];
        let commit = commitment(&m, &nonce);
        // The responder's values are now known to it: it tries others of its own.
        let _ = (er.public(), &car);
        for k in 0..64 {
            let other_ca = ca(&format!("M{k}"), true);
            assert!(
                !opens(&commit, &Side { ca: &other_ca, ..m }, &nonce),
                "a CA"
            );
        }
        assert!(
            !opens(
                &commit,
                &Side {
                    name: "WORK-PC2",
                    ..m
                },
                &nonce
            ),
            "a name"
        );
        assert!(!opens(&commit, &Side { id: "n", ..m }, &nonce), "an id");
        let other_key = Ephemeral::new();
        assert!(
            !opens(
                &commit,
                &Side {
                    key: other_key.public(),
                    ..m
                },
                &nonce
            ),
            "a key"
        );
        assert!(!opens(&commit, &m, &[8u8; 16]), "a nonce");
        assert!(opens(&commit, &m, &nonce));
    }

    #[test]
    fn a_device_in_the_middle_shows_other_codes() {
        // The initiator talks to M, M to the responder: two exchanges, two keys.
        let (ei, em1, em2, er) = (
            Ephemeral::new(),
            Ephemeral::new(),
            Ephemeral::new(),
            Ephemeral::new(),
        );
        let (cai, cam, car) = (ca("I", true), ca("M", true), ca("R", true));
        let nonce = [2u8; 16];
        let i = side("i", "WORK-PC", &ei, &cai);
        let m1 = side("i", "WORK-PC", &em1, &cam);
        let m2 = side("r", "LIVING-ROOM-PC", &em2, &cam);
        let r = side("r", "LIVING-ROOM-PC", &er, &car);
        let (ci, cm) = (commitment(&i, &nonce), commitment(&m1, &nonce));
        let at_i = agree(
            &ei.agree(em2.public()).unwrap(),
            &Transcript {
                initiator: i,
                responder: m2,
                commit: &ci,
                responder_cert: "MM:MM",
            },
        );
        let at_r = agree(
            &er.agree(em1.public()).unwrap(),
            &Transcript {
                initiator: m1,
                responder: r,
                commit: &cm,
                responder_cert: "RR:RR",
            },
        );
        assert_ne!(at_i.key, at_r.key);
        assert!(i.key != m1.key && r.ca != m2.ca);
        // The same keys, the middle's certificate seen, or another name: another code.
        let s = ei.agree(er.public()).unwrap();
        let t = |cert, name| Transcript {
            initiator: Side { name, ..i },
            responder: r,
            commit: &ci,
            responder_cert: cert,
        };
        let honest = agree(&s, &t("RR:RR", "WORK-PC"));
        assert_ne!(honest.key, agree(&s, &t("MM:MM", "WORK-PC")).key);
        assert_ne!(honest.key, agree(&s, &t("RR:RR", "OTHER-PC")).key);
        assert!(ei.agree(b"not a key").is_none());
    }

    #[test]
    fn only_a_small_self_signed_authority_is_taken() {
        assert!(ca_ok(&ca("DDM", true)));
        assert!(!ca_ok(&ca("leaf", false)), "not a CA");
        assert!(!ca_ok(b""), "empty");
        assert!(!ca_ok(&[0x30; 100]), "not a certificate");
        let mut long = ca("DDM", true);
        long.extend_from_slice(&[0; 8]);
        assert!(!ca_ok(&long), "something after it");
        assert!(!ca_ok(&vec![0x30; CA_MOST + 1]), "too big");
        // DDM's own authority, as the remote control makes it.
        let dir = tempfile::tempdir().unwrap();
        let id = mdm_remote::certs::identity(dir.path(), &["127.0.0.1".to_owned()]).unwrap();
        assert!(ca_ok(&id.ca), "{} bytes", id.ca.len());
    }
}
