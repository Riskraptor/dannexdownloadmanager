//! Sites Logins' passwords on disk: in the system's keychain once it holds them (secrets.rs),
//! else sealed as `sealed` seals them. A list from before reads as before, and a password that
//! can't be opened (the list copied to another account) reads as none.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::sealed::{open, seal};

pub fn serialize<S: Serializer>(v: &[(String, String, String)], s: S) -> Result<S::Ok, S::Error> {
    if crate::secrets::is_prepared() {
        return v.serialize(s);
    }
    v.iter()
        .map(|(site, user, pw)| (site, user, seal(pw)))
        .collect::<Vec<_>>()
        .serialize(s)
}

pub fn deserialize<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Vec<(String, String, String)>, D::Error> {
    let v = Vec::<(String, String, String)>::deserialize(d)?;
    Ok(v.into_iter()
        .map(|(site, user, pw)| (site, user, open(&pw)))
        .collect())
}
