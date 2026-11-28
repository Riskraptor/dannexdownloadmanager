//! Discovery's packets (pure, tested without a network). One line of text each:
//!
//! - `DDM-LAN/1 hello <port> <nonce> <tag>...`: a DDM asks who of its paired DDMs is there;
//!   `reply` the same, answering one. Each tag is the first 8 bytes of HMAC-SHA-256 under one
//!   pair's key of the nonce and the port: only that pair's other DDM can tell it, and to anyone
//!   else the packet is random bytes and a port (a new nonce each time, so no two can be told to
//!   come from the same computer).
//! - `DDM-LAN/1 pair <port> <id> <name>`: a DDM whose Pair window is open, by its computer's name
//!   (only then, as the person asked for).

use crate::keys::mac;

/// The UDP port DDMs announce themselves on (beside the remote control's TCP 8463).
pub const PORT: u16 = 8464;

/// The most tags in one packet (DDMs paired with this one).
pub const MOST_TAGS: usize = 64;

/// The largest packet read.
pub const MOST_BYTES: usize = 1400;

const MAGIC: &str = "DDM-LAN/1";

/// A packet read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Packet {
    /// Who is there (`reply`: an answer to one).
    Hello {
        reply: bool,
        port: u16,
        nonce: [u8; 8],
        tags: Vec<[u8; 8]>,
    },
    /// A Pair window open.
    Pair { port: u16, id: String, name: String },
}

/// The tag under a pair's `key` for an announcement with `nonce` naming `port`.
pub fn tag(key: &[u8], nonce: &[u8; 8], port: u16) -> [u8; 8] {
    let m = mac(key, &[b"ddm-lan hello v1", nonce, &port.to_be_bytes()]);
    let mut t = [0u8; 8];
    t.copy_from_slice(&m[..8]);
    t
}

/// A hello (or reply) naming `port`, with a tag for each of `keys`.
pub fn hello(reply: bool, port: u16, nonce: [u8; 8], keys: &[Vec<u8>]) -> Vec<u8> {
    let mut s = format!(
        "{MAGIC} {} {port} {}",
        if reply { "reply" } else { "hello" },
        hex::encode(nonce)
    );
    for k in keys.iter().take(MOST_TAGS) {
        s.push(' ');
        s.push_str(&hex::encode(tag(k, &nonce, port)));
    }
    s.into_bytes()
}

/// A Pair window's announcement.
pub fn pair(port: u16, id: &str, name: &str) -> Vec<u8> {
    let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    format!("{MAGIC} pair {port} {id} {}", hex::encode(name.as_bytes())).into_bytes()
}

/// A packet, or None for anything else (another program's, a broken one).
pub fn parse(bytes: &[u8]) -> Option<Packet> {
    if bytes.len() > MOST_BYTES {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let mut words = text.split_ascii_whitespace();
    if words.next()? != MAGIC {
        return None;
    }
    let kind = words.next()?;
    let port: u16 = words.next()?.parse().ok().filter(|p| *p > 0)?;
    match kind {
        "hello" | "reply" => {
            let nonce: [u8; 8] = hex::decode(words.next()?).ok()?.try_into().ok()?;
            let mut tags = Vec::new();
            for w in words {
                if tags.len() >= MOST_TAGS {
                    return None;
                }
                tags.push(hex::decode(w).ok()?.try_into().ok()?);
            }
            Some(Packet::Hello {
                reply: kind == "reply",
                port,
                nonce,
                tags,
            })
        }
        "pair" => {
            let id = words.next()?;
            if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let name = String::from_utf8(hex::decode(words.next()?).ok()?).ok()?;
            let name = mdm_remote::devices::clean_name(&name);
            if name.is_empty() || words.next().is_some() {
                return None;
            }
            Some(Packet::Pair {
                port,
                id: id.to_ascii_lowercase(),
                name,
            })
        }
        _ => None,
    }
}

/// Which of `keys` (each pair's) a hello is tagged for: their indexes.
pub fn tagged_for(nonce: &[u8; 8], port: u16, tags: &[[u8; 8]], keys: &[Vec<u8>]) -> Vec<usize> {
    keys.iter()
        .enumerate()
        .filter(|(_, k)| {
            let t = tag(k, nonce, port);
            tags.iter().any(|x| crate::keys::same(x, &t))
        })
        .map(|(i, _)| i)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hello_tells_only_its_pairs() {
        let keys = vec![vec![1u8; 32], vec![2u8; 32]];
        let bytes = hello(false, 8463, [9; 8], &keys);
        let Some(Packet::Hello {
            reply,
            port,
            nonce,
            tags,
        }) = parse(&bytes)
        else {
            panic!("{:?}", String::from_utf8_lossy(&bytes));
        };
        assert!(!reply);
        assert_eq!((port, nonce, tags.len()), (8463, [9; 8], 2));
        // Each side knows its own pair's key only.
        assert_eq!(tagged_for(&nonce, port, &tags, &[vec![2u8; 32]]), vec![0]);
        assert!(tagged_for(&nonce, port, &tags, &[vec![3u8; 32]]).is_empty());
        // Another port named: the tags no longer match (a packet can't be redirected).
        assert!(tagged_for(&nonce, 9999, &tags, &keys).is_empty());
        // Nothing in it names the computer or its pairs.
        let text = String::from_utf8(bytes).unwrap();
        assert!(!text.contains(&hex::encode(&keys[0])), "{text}");
        assert_eq!(
            text.split(' ').count(),
            6,
            "magic, kind, port, nonce, two tags"
        );
    }

    #[test]
    fn a_pair_window_says_its_name() {
        let id = "0123456789abcdef0123456789abcdef";
        let p = parse(&pair(8463, id, "LIVING-ROOM-PC")).unwrap();
        assert_eq!(
            p,
            Packet::Pair {
                port: 8463,
                id: id.into(),
                name: "LIVING-ROOM-PC".into()
            }
        );
        // Spaces and other scripts survive.
        let p = parse(&pair(8463, id, "Salon \u{645}\u{643}\u{62a}\u{628}")).unwrap();
        assert!(
            matches!(p, Packet::Pair { name, .. } if name == "Salon \u{645}\u{643}\u{62a}\u{628}")
        );
    }

    #[test]
    fn anything_else_is_ignored() {
        for bad in [
            &b""[..],
            b"M-SEARCH * HTTP/1.1",
            b"DDM-LAN/1 hello 0 0909090909090909",
            b"DDM-LAN/1 hello 8463 09",
            b"DDM-LAN/1 hello 8463 0909090909090909 zz",
            b"DDM-LAN/1 pair 8463 short 41",
            b"DDM-LAN/2 hello 8463 0909090909090909",
        ] {
            assert_eq!(parse(bad), None, "{:?}", String::from_utf8_lossy(bad));
        }
        assert_eq!(parse(&vec![b'a'; MOST_BYTES + 1]), None);
    }
}
