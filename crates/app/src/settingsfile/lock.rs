//! The part of a settings file locked with a password: the sign-ins and keys, which are never
//! written so that anyone could read them. PBKDF2 makes the key of the password (slow on
//! purpose, so a file that falls into other hands can't be tried quickly), AES-256-GCM locks and
//! notices a wrong password or a changed file.

use std::num::NonZeroU32;

use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use aws_lc_rs::pbkdf2;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};

/// What a new file's key is made with (OWASP's advice for PBKDF2 with SHA-256).
const ROUNDS: u32 = 600_000;
/// Read in a file: fewer would be no lock, more would keep the computer busy for minutes.
const ROUNDS_READ: std::ops::RangeInclusive<u32> = 100_000..=10_000_000;
const KDF: &str = "pbkdf2-sha256";
const CIPHER: &str = "aes-256-gcm";
/// Bound to what it locks: the part can't be passed off as another file's kind.
const KIND: &[u8] = b"ddm settings, locked part, 1";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Locked {
    kdf: String,
    rounds: u32,
    salt: String,
    cipher: String,
    nonce: String,
    data: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// The password isn't the one it was locked with (or the file was changed).
    WrongPassword,
    /// Locked in a way this DDM doesn't know, or damaged.
    Unreadable,
}

fn key(password: &str, salt: &[u8], rounds: u32) -> Option<LessSafeKey> {
    let mut key = [0u8; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(rounds)?,
        salt,
        password.as_bytes(),
        &mut key,
    );
    let unbound = UnboundKey::new(&AES_256_GCM, &key).ok()?;
    key.fill(0);
    Some(LessSafeKey::new(unbound))
}

/// `plain` locked with `password`. Takes a good part of a second: never on the window's thread.
/// None when the system gives no random numbers.
pub fn lock(plain: &[u8], password: &str) -> Option<Locked> {
    let mut salt = [0u8; 16];
    let mut nonce = [0u8; NONCE_LEN];
    aws_lc_rs::rand::fill(&mut salt).ok()?;
    aws_lc_rs::rand::fill(&mut nonce).ok()?;
    let mut data = plain.to_vec();
    key(password, &salt, ROUNDS)?
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(KIND),
            &mut data,
        )
        .ok()?;
    Some(Locked {
        kdf: KDF.into(),
        rounds: ROUNDS,
        salt: BASE64.encode(salt),
        cipher: CIPHER.into(),
        nonce: BASE64.encode(nonce),
        data: BASE64.encode(data),
    })
}

/// What `locked` holds, with `password` (as slow as [`lock`]).
pub fn open(locked: &Locked, password: &str) -> Result<Vec<u8>, Closed> {
    if locked.kdf != KDF || locked.cipher != CIPHER || !ROUNDS_READ.contains(&locked.rounds) {
        return Err(Closed::Unreadable);
    }
    let bytes = |s: &str| BASE64.decode(s).map_err(|_| Closed::Unreadable);
    let (salt, nonce, mut data) = (
        bytes(&locked.salt)?,
        bytes(&locked.nonce)?,
        bytes(&locked.data)?,
    );
    let nonce: [u8; NONCE_LEN] = nonce.try_into().map_err(|_| Closed::Unreadable)?;
    let key = key(password, &salt, locked.rounds).ok_or(Closed::Unreadable)?;
    let len = key
        .open_in_place(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(KIND),
            &mut data,
        )
        .map_err(|_| Closed::WrongPassword)?
        .len();
    data.truncate(len);
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_with_its_password_alone() {
        let locked = lock(b"{\"a\":1}", "four wet socks").unwrap();
        assert_eq!(open(&locked, "four wet socks").unwrap(), b"{\"a\":1}");
        assert_eq!(open(&locked, "four wet sock"), Err(Closed::WrongPassword));
        // Never the same twice, for the same content and password.
        assert_ne!(lock(b"{\"a\":1}", "four wet socks").unwrap(), locked);
    }

    #[test]
    fn a_changed_or_foreign_file_doesnt_open() {
        let locked = lock(b"secret", "password").unwrap();
        let mut data = BASE64.decode(&locked.data).unwrap();
        data[0] ^= 1;
        let mut changed = locked.clone();
        changed.data = BASE64.encode(data);
        assert_eq!(open(&changed, "password"), Err(Closed::WrongPassword));
        let strange: [fn(&mut Locked); 5] = [
            |l| l.rounds = u32::MAX,
            |l| l.rounds = 1,
            |l| l.kdf = "rot13".into(),
            |l| l.nonce = "AA==".into(),
            |l| l.salt = "not base64!".into(),
        ];
        for spoil in strange {
            let mut l = locked.clone();
            spoil(&mut l);
            assert_eq!(open(&l, "password"), Err(Closed::Unreadable));
        }
    }
}
