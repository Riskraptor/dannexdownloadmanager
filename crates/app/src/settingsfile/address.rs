//! An address as anyone may read it: without the name, password or key it carries, before its
//! host (`http://me:secret@host`) or among its parameters (`?list=x&username=me&pin=1234`).

use serde_json::Value;

/// The settings whose text is an address, or several.
pub(super) const ADDRESSES: [&str; 8] = [
    "proxy_host",
    "proxy_script",
    "remote_relay",
    "torrent_blocklist",
    "torrent_trackers",
    "ed2k_server_met",
    "dns_doh_url",
    "excluded_addresses",
];

/// The parameters that hold a login or a key, in small letters without `-` and `_` (`api_key`
/// and `API-Key` are `apikey`).
const LOGINS: [&str; 21] = [
    "user",
    "username",
    "login",
    "email",
    "pin",
    "pass",
    "password",
    "passwd",
    "pwd",
    "key",
    "apikey",
    "token",
    "accesstoken",
    "auth",
    "secret",
    "sig",
    "signature",
    // A private tracker's.
    "passkey",
    "authkey",
    "authtoken",
    "torrentpass",
];

/// What a parameter ends at: `;` as `&` in older addresses, `?` where another address is one's
/// value as it is.
const ENDS: [char; 3] = ['&', ';', '?'];

/// `v`, setting `key`'s, with its addresses' logins taken out.
pub(super) fn without_logins(key: &str, v: &Value) -> Value {
    match v {
        _ if !ADDRESSES.contains(&key) => v.clone(),
        Value::String(s) => Value::String(bare(s)),
        Value::Array(list) => Value::Array(list.iter().map(|v| without_logins(key, v)).collect()),
        v => v.clone(),
    }
}

/// `said` (the file's) with what this computer has, `have`, wherever a login is all the two
/// differ by: the file leaves logins out, which is no reason to lose the one here.
pub(super) fn with_logins_here(key: &str, have: &Value, said: &Value) -> Value {
    if !ADDRESSES.contains(&key) {
        return said.clone();
    }
    match (have, said) {
        (Value::Array(mine), Value::Array(theirs)) => {
            let here = |t: &Value| {
                let whole = mine.iter().find(|m| without_logins(key, m) == *t);
                whole.filter(|_| !mine.contains(t)).unwrap_or(t).clone()
            };
            Value::Array(theirs.iter().map(here).collect())
        }
        _ if without_logins(key, have) == *said => have.clone(),
        _ => said.clone(),
    }
}

/// `text`, an address or several a space or a line apart, without their logins.
pub(super) fn bare(text: &str) -> String {
    let one = |word: &str| {
        let (address, gap) = word.split_at(word.trim_end().len());
        bare_address(address) + gap
    };
    text.split_inclusive(char::is_whitespace).map(one).collect()
}

fn bare_address(s: &str) -> String {
    // "://" further on is in a parameter.
    let (scheme, rest) = match s.find("://") {
        Some(i) if !s[..i].contains(['/', '?', '#']) => s.split_at(i + 3),
        _ => ("", s),
    };
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..host_end].rfind('@').map_or(0, |at| at + 1);
    let rest = &rest[host..];
    let (address, mark) = rest.split_at(rest.find('#').unwrap_or(rest.len()));
    let (place, query) = match address.find('?') {
        Some(q) => address.split_at(q + 1),
        None => (address, ""),
    };
    let query: String = query.split_inclusive(ENDS).map(bare_parameter).collect();
    format!("{scheme}{place}{query}{mark}")
}

/// `name=value` (with what ends it), its value gone when it is a login: the name stays, to say
/// what the address lacks.
fn bare_parameter(s: &str) -> String {
    let (pair, end) = s.split_at(s.find(ENDS).unwrap_or(s.len()));
    match pair.split_once('=') {
        // "Leave these addresses to the browser" writes "any" as *.
        Some((name, value)) if value != "*" && is_login(name) => format!("{name}={end}"),
        _ => s.to_owned(),
    }
}

fn is_login(name: &str) -> bool {
    let name: String = percent_encoding::percent_decode_str(name)
        .decode_utf8_lossy()
        .chars()
        .filter(|c| !matches!(c, '-' | '_'))
        .collect();
    LOGINS.contains(&name.trim().to_ascii_lowercase().as_str())
}
