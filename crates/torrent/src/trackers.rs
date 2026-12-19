//! Which of a torrent's trackers DDM lets librqbit contact (#40). A torrent names its trackers,
//! and a tracker on this computer or the local network (`127.0.0.1`, `192.168.1.1`, `localhost`)
//! lets a torrent make DDM send requests into the network it sits in: those are dropped. With a
//! proxy, UDP trackers are dropped too: librqbit sends them around the proxy.
//!
//! The list is changed in the torrent itself (`announce`, `announce-list`, outside the info
//! dictionary, so its hash stays the same) and in a magnet link (`tr=`).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Whether DDM may contact `tracker`.
pub fn allowed(tracker: &str, proxied: bool) -> bool {
    let Ok(url) = url::Url::parse(tracker.trim()) else {
        return false;
    };
    match url.scheme() {
        "http" | "https" => {}
        "udp" if !proxied => {}
        _ => return false,
    }
    match url.host() {
        Some(url::Host::Domain(d)) => named(d),
        Some(url::Host::Ipv4(a)) => public(IpAddr::V4(a)),
        Some(url::Host::Ipv6(a)) => public(IpAddr::V6(a)),
        None => false,
    }
}

/// Names (and the names under them) that never lead to a tracker on the internet.
const NOT_PUBLIC_NAMES: [&str; 6] = [
    "localhost",
    "local",
    "localdomain",
    "home.arpa",
    "internal",
    "lan",
];

/// Whether a host given by name may be contacted. A host may reach this as written, and the
/// system then reads an address in it in any of the forms an address takes: a host given as an
/// address is checked as one, and one written in another form than the usual dotted one
/// (`167772161`, `0x0a000001`, `010.0.0.1`, `127.1`) is refused, as no tracker writes its
/// address so.
fn named(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    if let Some(v6) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        return v6.parse::<Ipv6Addr>().is_ok_and(|a| public(IpAddr::V6(a)));
    }
    let host = host.trim_end_matches('.');
    // Plain names only: letters, digits, `-` and `_`, in labels between dots. An escape (`%31`)
    // or any other character could read differently to whatever reads the name next.
    let plain = |label: &str| {
        !label.is_empty()
            && label
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    };
    if !host.split('.').all(plain) {
        return false;
    }
    if let Ok(a) = host.parse::<Ipv4Addr>() {
        return public(IpAddr::V4(a));
    }
    // A name ending in a number is an address in another form (the URL standard's "ends in a
    // number": decimal, or hexadecimal after `0x`).
    let last = host.rsplit('.').next().unwrap_or_default();
    let number = last.bytes().all(|c| c.is_ascii_digit())
        || last
            .strip_prefix("0x")
            .is_some_and(|h| h.bytes().all(|c| c.is_ascii_hexdigit()));
    // A name of one label (`router`) is found nearby, never on the internet.
    let under = |name: &str| {
        host == name
            || host
                .strip_suffix(name)
                .is_some_and(|rest| rest.ends_with('.'))
    };
    !(number || !host.contains('.') || NOT_PUBLIC_NAMES.iter().any(|n| under(n)))
}

/// An address on the internet (not this computer, the local network or a reserved range).
pub(crate) fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let o = a.octets();
            !(a.is_loopback()
                || a.is_private()
                || a.is_link_local()
                || a.is_unspecified()
                || a.is_broadcast()
                || a.is_multicast()
                // 0.0.0.0/8, "this network": 0.0.0.1 reaches the machine's own stack.
                || o[0] == 0
                // 100.64.0.0/10, carrier-grade NAT.
                || (o[0] == 100 && (o[1] & 0xc0) == 64)
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                // 198.18.0.0/15, the benchmark ranges.
                || (o[0] == 198 && (o[1] & 0xfe) == 18)
                // 240.0.0.0/4, reserved (255.255.255.255 is the broadcast, above).
                || o[0] >= 240)
        }
        IpAddr::V6(a) => {
            let s = a.segments();
            // IPv4 inside IPv6 that isn't the mapped form: compatible (::a.b.c.d) and NAT64
            // (64:ff9b::a.b.c.d). Whichever it is, its IPv4 rules decide.
            let embedded = (s[..6] == [0; 6] && !a.is_unspecified() && !a.is_loopback())
                .then_some([s[6], s[7]])
                .or_else(|| {
                    (s[0] == 0x64 && s[1] == 0xff9b && s[2..6] == [0; 4]).then_some([s[6], s[7]])
                });
            if let Some([hi, lo]) = embedded {
                let v4 = Ipv4Addr::new((hi >> 8) as u8, hi as u8, (lo >> 8) as u8, lo as u8);
                return public(IpAddr::V4(v4));
            }
            !(a.is_loopback()
                || a.is_unspecified()
                || a.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local
                || (s[0] & 0xffc0) == 0xfe80 // link local
                || a.to_ipv4_mapped().is_some_and(|v4| !public(IpAddr::V4(v4))))
        }
    }
}

/// A magnet link as librqbit reads it (`Magnet::parse`): through the URL parser, which drops
/// tabs, line breaks and the fragment. None when it has no query or can't be read (librqbit
/// refuses it then, with the same parser).
fn magnet_url(magnet: &str) -> Option<url::Url> {
    url::Url::parse(magnet).ok().filter(|u| u.query().is_some())
}

/// A magnet link's trackers (`tr=`), each once, in its order.
pub fn in_magnet(magnet: &str) -> Vec<String> {
    let Some(url) = magnet_url(magnet) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for (k, v) in url.query_pairs() {
        let v = v.trim();
        if k.eq_ignore_ascii_case("tr") && !v.is_empty() && !out.iter().any(|t| t == v) {
            out.push(v.to_owned());
        }
    }
    out
}

/// The parts of a magnet link librqbit gets (BEP 9): its hash (`xt`), its name (`dn`) and its
/// trackers (`tr`). DDM reads the rest itself, from the link as it was given: the files it
/// selects (`so=`), its web seeds (`ws=`) and its peers (`x.pe`), each with DDM's own limits.
const MAGNET_KEYS: [&str; 3] = ["xt", "dn", "tr"];

/// Normalizes a `xt=urn:btih:<32-char base32>` parameter to uppercase so `librqbit::Magnet::parse`
/// accepts lowercase RFC 4648 Base32 info hashes. Other pairs are kept unchanged.
fn normalize_magnet_xt<'a>(pair: &'a str, value: &str) -> std::borrow::Cow<'a, str> {
    let Some(rest) = value
        .get(..9)
        .filter(|p| p.eq_ignore_ascii_case("urn:btih:"))
        .map(|_| &value[9..])
    else {
        return std::borrow::Cow::Borrowed(pair);
    };
    let is_base32 = rest.len() == 32
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphabetic() || matches!(b, b'2'..=b'7'));
    if is_base32
        && (rest.bytes().any(|b| b.is_ascii_lowercase()) || !value.starts_with("urn:btih:"))
    {
        std::borrow::Cow::Owned(format!("xt=urn:btih:{}", rest.to_ascii_uppercase()))
    } else {
        std::borrow::Cow::Borrowed(pair)
    }
}

/// A magnet link with only the parts librqbit gets ([`MAGNET_KEYS`]), and of its trackers only those
/// DDM may contact. Each pair is read decoded, its name as well as its value (`%74r=` is a
/// `tr=`), with the names as librqbit matches them; the pairs kept stay as they were written
/// (except lowercase Base32 `urn:btih:` hashes, which are uppercased for `librqbit`).
pub fn filter_magnet(magnet: &str, proxied: bool) -> String {
    let Some(url) = magnet_url(magnet) else {
        return magnet.to_owned();
    };
    let kept: Vec<std::borrow::Cow<'_, str>> = url
        .query()
        .unwrap_or_default()
        .split('&')
        .filter_map(
            |pair| match url::form_urlencoded::parse(pair.as_bytes()).next() {
                Some((k, v)) if k == "tr" => {
                    allowed(&v, proxied).then_some(std::borrow::Cow::Borrowed(pair))
                }
                Some((k, v)) if k == "xt" => Some(normalize_magnet_xt(pair, &v)),
                Some((k, _)) if MAGNET_KEYS.contains(&k.as_ref()) => {
                    Some(std::borrow::Cow::Borrowed(pair))
                }
                _ => None,
            },
        )
        .collect();
    format!("{}?{}", &url[..url::Position::AfterPath], kept.join("&"))
}

/// A .torrent with only the trackers DDM may contact; everything else byte for byte, so its
/// info hash is the same. An `announce` or `announce-list` that can't be read goes as a whole.
/// None when it isn't a bencoded dictionary: the torrent is then refused.
pub fn filter_torrent(bytes: &[u8], proxied: bool) -> Option<Vec<u8>> {
    let entries = tracker_entries(bytes)?;
    // An `announce-list` replaces `announce` ([`listed`]): when none of its trackers is kept,
    // `announce` goes too, or the torrent would ask a tracker it never named for its peers.
    let list = entries
        .iter()
        .find(|(k, _)| *k == b"announce-list")
        .map(|e| e.1);
    let replaced = list.and_then(list_of_lists).is_some_and(|t| !t.is_empty());
    let none_kept = list
        .and_then(|v| kept(v, proxied))
        .is_some_and(|t| t.is_empty());
    let mut out = b"d".to_vec();
    for (key, value) in entries {
        match key {
            b"announce" => {
                let ok = string_at(value).is_some_and(|url| may_contact(url, proxied));
                if ok && !(replaced && none_kept) {
                    push_string(&mut out, key);
                    out.extend_from_slice(value);
                }
            }
            b"announce-list" => {
                let tiers = kept(value, proxied).unwrap_or_default();
                if !tiers.is_empty() {
                    push_string(&mut out, key);
                    out.push(b'l');
                    for tier in tiers {
                        out.push(b'l');
                        for u in tier {
                            push_string(&mut out, u);
                        }
                        out.push(b'e');
                    }
                    out.push(b'e');
                }
            }
            _ => {
                push_string(&mut out, key);
                out.extend_from_slice(value);
            }
        }
    }
    out.push(b'e');
    Some(out)
}

/// An `announce-list`'s tiers with only the trackers DDM may contact, and only the tiers left
/// with one. None when it isn't a list of lists.
fn kept(value: &[u8], proxied: bool) -> Option<Vec<Vec<&[u8]>>> {
    Some(
        list_of_lists(value)?
            .into_iter()
            .map(|tier| {
                tier.into_iter()
                    .filter(|u| may_contact(u, proxied))
                    .collect::<Vec<_>>()
            })
            .filter(|tier| !tier.is_empty())
            .collect(),
    )
}

/// [`allowed`] for a tracker as a torrent stores it: bytes, which must be text.
fn may_contact(url: &[u8], proxied: bool) -> bool {
    std::str::from_utf8(url).is_ok_and(|u| allowed(u, proxied))
}

/// A .torrent's trackers, each once, in its order: `announce-list`'s tiers, or `announce` when
/// it has no list (BEP 12: a list replaces it).
pub fn listed(bytes: &[u8]) -> Vec<String> {
    let Some(entries) = tracker_entries(bytes) else {
        return Vec::new();
    };
    let value = |k: &[u8]| entries.iter().find(|(key, _)| *key == k).map(|e| e.1);
    let urls: Vec<&[u8]> = match value(b"announce-list").and_then(list_of_lists) {
        Some(tiers) if !tiers.is_empty() => tiers.into_iter().flatten().collect(),
        _ => value(b"announce").and_then(string_at).into_iter().collect(),
    };
    let mut out: Vec<String> = Vec::new();
    for u in urls {
        let u = String::from_utf8_lossy(u).trim().to_owned();
        if !u.is_empty() && !out.contains(&u) {
            out.push(u);
        }
    }
    out
}

/// A .torrent with `more` trackers (each a tier of its own, after the ones it has; those it
/// has already are skipped); everything else byte for byte, so its info hash is the same. One
/// with only `announce` gets a list holding it first; one with none gets `announce` too. None
/// when it isn't a bencoded dictionary.
pub fn add(bytes: &[u8], more: &[String]) -> Option<Vec<u8>> {
    let entries = tracker_entries(bytes)?;
    let have = listed(bytes);
    let mut fresh: Vec<&str> = Vec::new();
    for u in more.iter().map(|u| u.trim()) {
        if !u.is_empty() && !have.iter().any(|h| h == u) && !fresh.contains(&u) {
            fresh.push(u);
        }
    }
    if fresh.is_empty() {
        return Some(bytes.to_vec());
    }
    let mut tiers: Vec<Vec<&[u8]>> = match entries
        .iter()
        .find(|(k, _)| *k == b"announce-list")
        .map(|e| list_of_lists(e.1))
    {
        Some(None) => return None,
        Some(Some(list)) if !list.is_empty() => list,
        _ => have.iter().map(|u| vec![u.as_bytes()]).collect(),
    };
    tiers.extend(fresh.iter().map(|u| vec![u.as_bytes()]));
    Some(with_tiers(entries, &tiers))
}

/// A .torrent with exactly the trackers of `all`, in its tiers where it had them and each new
/// one in a tier of its own after them; everything else byte for byte, so its info hash is the
/// same. None when it isn't a bencoded dictionary.
pub fn set(bytes: &[u8], all: &[String]) -> Option<Vec<u8>> {
    let entries = tracker_entries(bytes)?;
    let have = listed(bytes);
    let mut tiers: Vec<Vec<&[u8]>> = match entries
        .iter()
        .find(|(k, _)| *k == b"announce-list")
        .map(|e| list_of_lists(e.1))
    {
        Some(None) => return None,
        Some(Some(list)) if !list.is_empty() => list,
        _ => have.iter().map(|u| vec![u.as_bytes()]).collect(),
    };
    let wanted = |u: &&[u8]| {
        let u = String::from_utf8_lossy(u);
        all.iter().any(|a| a.trim() == u.trim())
    };
    for tier in &mut tiers {
        tier.retain(wanted);
    }
    tiers.retain(|t| !t.is_empty());
    let mut new: Vec<&str> = Vec::new();
    for u in all.iter().map(|u| u.trim()) {
        if !u.is_empty() && !have.iter().any(|h| h == u) && !new.contains(&u) {
            new.push(u);
        }
    }
    tiers.extend(new.iter().map(|u| vec![u.as_bytes()]));
    Some(with_tiers(entries, &tiers))
}

/// The dictionary `entries` with these tiers of trackers (none: without any).
fn with_tiers(entries: Vec<(&[u8], &[u8])>, tiers: &[Vec<&[u8]>]) -> Vec<u8> {
    let mut out: Vec<(&[u8], Vec<u8>)> = entries
        .into_iter()
        .filter(|(k, _)| *k != b"announce-list")
        .map(|(k, v)| (k, v.to_vec()))
        .collect();
    let first = tiers.iter().flatten().next().copied();
    // `announce` stays while it is still one of them; else the first, or none.
    let keeps = out
        .iter()
        .find(|(k, _)| *k == b"announce")
        .and_then(|(_, v)| string_at(v))
        .is_some_and(|u| tiers.iter().flatten().any(|t| *t == u));
    if !keeps {
        out.retain(|(k, _)| *k != b"announce");
        if let Some(u) = first {
            let mut one = Vec::new();
            push_string(&mut one, u);
            out.push((b"announce", one));
        }
    }
    if first.is_some() {
        let mut list = b"l".to_vec();
        for tier in tiers {
            list.push(b'l');
            for u in tier {
                push_string(&mut list, u);
            }
            list.push(b'e');
        }
        list.push(b'e');
        out.push((b"announce-list", list));
    }
    // A dictionary's keys are sorted (bencode); the info dictionary's bytes are untouched.
    out.sort_by(|a, b| a.0.cmp(b.0));
    let mut done = b"d".to_vec();
    for (k, v) in out {
        push_string(&mut done, k);
        done.extend_from_slice(&v);
    }
    done.push(b'e');
    done
}

/// The trackers of a text that lists them one a line (`#` starts a comment): those DDM may
/// contact, each once, at most `most`.
pub fn from_list(text: &str, most: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || line.len() > 512 {
            continue;
        }
        if allowed(line, false) && !out.iter().any(|o| o == line) {
            out.push(line.to_owned());
            if out.len() == most {
                break;
            }
        }
    }
    out
}

pub(crate) fn push_string(out: &mut Vec<u8>, s: &[u8]) {
    out.extend_from_slice(s.len().to_string().as_bytes());
    out.push(b':');
    out.extend_from_slice(s);
}

/// The top-level dictionary's entries, with `announce` and `announce-list` each where it first
/// appears: a key a dictionary repeats (bencode doesn't allow it, a crafted file can) counts once,
/// so what [`listed`] reads, what [`filter_torrent`] checks and what is written back are the same
/// trackers, and a second list can't slip past the filter. Every other entry stays as it is.
fn tracker_entries(bytes: &[u8]) -> Option<Vec<(&[u8], &[u8])>> {
    let mut entries = top_level(bytes)?;
    let (mut announce, mut list) = (false, false);
    entries.retain(|(key, _)| {
        let seen = match *key {
            b"announce" => &mut announce,
            b"announce-list" => &mut list,
            _ => return true,
        };
        !std::mem::replace(seen, true)
    });
    Some(entries)
}

/// The top-level dictionary's entries: each key and its value's bytes.
pub(crate) fn top_level(b: &[u8]) -> Option<Vec<(&[u8], &[u8])>> {
    if b.first() != Some(&b'd') {
        return None;
    }
    let mut at = 1;
    let mut out = Vec::new();
    while *b.get(at)? != b'e' {
        let (key, next) = string(b, at)?;
        let end = skip(b, next, 0)?;
        out.push((key, &b[next..end]));
        at = end;
    }
    (at + 1 == b.len()).then_some(out)
}

/// A string at `at`: its bytes, and where it ends.
pub(crate) fn string(b: &[u8], at: usize) -> Option<(&[u8], usize)> {
    let colon = at + b.get(at..)?.iter().position(|&c| c == b':')?;
    let len: usize = std::str::from_utf8(&b[at..colon]).ok()?.parse().ok()?;
    let start = colon + 1;
    let end = start.checked_add(len)?;
    Some((b.get(start..end)?, end))
}

fn string_at(value: &[u8]) -> Option<&[u8]> {
    let (s, end) = string(value, 0)?;
    (end == value.len()).then_some(s)
}

fn list_of_lists(value: &[u8]) -> Option<Vec<Vec<&[u8]>>> {
    if value.first() != Some(&b'l') {
        return None;
    }
    let mut at = 1;
    let mut tiers = Vec::new();
    while *value.get(at)? != b'e' {
        if value[at] != b'l' {
            return None;
        }
        at += 1;
        let mut tier = Vec::new();
        while *value.get(at)? != b'e' {
            let (s, next) = string(value, at)?;
            tier.push(s);
            at = next;
        }
        at += 1;
        tiers.push(tier);
    }
    Some(tiers)
}

/// Where the value at `at` ends; nesting is limited (librqbit 9.0.1's crash was unbounded depth),
/// as deep as librqbit reads (its `DEFAULT_MAX_DEPTH`): a torrent it reads is one read here.
fn skip(b: &[u8], at: usize, depth: usize) -> Option<usize> {
    if depth > 128 {
        return None;
    }
    match *b.get(at)? {
        b'i' => Some(at + b.get(at..)?.iter().position(|&c| c == b'e')? + 1),
        b'l' | b'd' => {
            let mut at = at + 1;
            while *b.get(at)? != b'e' {
                at = skip(b, at, depth + 1)?;
            }
            Some(at + 1)
        }
        b'0'..=b'9' => string(b, at).map(|(_, end)| end),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
