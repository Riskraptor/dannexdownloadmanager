//! Discovery's packets (pure, tested without a network). One line of text each:
//!
//! - `DDM-LAN/2 hello <port> <minute> <nonce> <tag>...`: a DDM asks who of its paired DDMs is
//!   there; `reply` the same, answering one. Each tag is the first 8 bytes of HMAC-SHA-256 under
//!   one pair's key of the nonce, the port and the minute: only that pair's other DDM can tell it,
//!   and to anyone else the packet is random bytes, a port and the time (a new nonce each time,
//!   the tags padded with random ones to a multiple of `PAD`, so neither the computer nor how many
//!   DDMs it is paired with can be told). A hello is judged (`judge`) by its tags first (one that
//!   isn't from a pair leaves no trace), then taken within `FRESH` minutes of this clock and once
//!   (`Seen`); what it says of an address is believed only once that DDM answered there
//!   (`Inner::announced`), and one from a pair at a time too far off makes this DDM ask that
//!   DDM its time (`Inner::off_time`).
//! - `DDM-LAN/2 pair <port> <id> <name>`: a DDM whose Pair window is open, by its computer's name
//!   (only then, as the person asked for).

use std::collections::VecDeque;

use crate::keys::mac;

/// The UDP port DDMs announce themselves on (beside the remote control's TCP 8463).
pub const PORT: u16 = 8464;

/// The most tags in one packet.
pub const MOST_TAGS: usize = 64;

/// The tags come in multiples of this (random ones fill up).
pub const PAD: usize = 8;

/// The largest packet read.
pub const MOST_BYTES: usize = 1400;

/// How many minutes apart a hello and its receiver's clock may be.
pub const FRESH: u64 = 5;

const MAGIC: &str = "DDM-LAN/2";

/// A packet read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Packet {
    /// Who is there (`reply`: an answer to one).
    Hello {
        reply: bool,
        port: u16,
        /// When it was sent, in minutes since 1970.
        minute: u64,
        nonce: [u8; 8],
        tags: Vec<[u8; 8]>,
    },
    /// A Pair window open.
    Pair { port: u16, id: String, name: String },
}

/// Now, in minutes since 1970.
pub fn minute_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() / 60)
        .unwrap_or(0)
}

/// The tag under a pair's `key` for an announcement with `nonce` naming `port` at `minute`.
pub fn tag(key: &[u8], nonce: &[u8; 8], port: u16, minute: u64) -> [u8; 8] {
    let m = mac(
        key,
        &[
            b"ddm-lan hello v2",
            nonce,
            &port.to_be_bytes(),
            &minute.to_be_bytes(),
        ],
    );
    let mut t = [0u8; 8];
    t.copy_from_slice(&m[..8]);
    t
}

/// A hello (or reply) naming `port` at `minute`, with a tag for each of `keys` (never an empty
/// one), padded with random ones to a multiple of `PAD`, in random order.
pub fn hello(reply: bool, port: u16, minute: u64, nonce: [u8; 8], keys: &[Vec<u8>]) -> Vec<u8> {
    let mut tags: Vec<[u8; 8]> = keys
        .iter()
        .filter(|k| !k.is_empty())
        .take(MOST_TAGS)
        .map(|k| tag(k, &nonce, port, minute))
        .collect();
    let padded = tags.len().div_ceil(PAD).max(1) * PAD;
    while tags.len() < padded.min(MOST_TAGS) {
        tags.push(crate::keys::random(8).try_into().unwrap_or([0; 8]));
    }
    // Shuffled by a sort on random keys: the real ones aren't first.
    let mut keyed: Vec<([u8; 8], [u8; 8])> = tags
        .into_iter()
        .map(|t| (crate::keys::random(8).try_into().unwrap_or([0; 8]), t))
        .collect();
    keyed.sort_unstable();
    let mut s = format!(
        "{MAGIC} {} {port} {minute} {}",
        if reply { "reply" } else { "hello" },
        hex::encode(nonce)
    );
    for (_, t) in keyed {
        s.push(' ');
        s.push_str(&hex::encode(t));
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
            let minute: u64 = words.next()?.parse().ok()?;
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
                minute,
                nonce,
                tags,
            })
        }
        "pair" => {
            let id = crate::pair::id_of(words.next()?)?;
            let name = String::from_utf8(hex::decode(words.next()?).ok()?).ok()?;
            let name = mdm_remote::devices::clean_name(&name);
            if name.is_empty() || words.next().is_some() {
                return None;
            }
            Some(Packet::Pair { port, id, name })
        }
        _ => None,
    }
}

/// Which of `keys` (each pair's) a hello is tagged for: their indexes (an empty key never
/// matches).
pub fn tagged_for(
    nonce: &[u8; 8],
    port: u16,
    minute: u64,
    tags: &[[u8; 8]],
    keys: &[Vec<u8>],
) -> Vec<usize> {
    keys.iter()
        .enumerate()
        .filter(|(_, k)| !k.is_empty())
        .filter(|(_, k)| {
            let t = tag(k, nonce, port, minute);
            tags.iter().any(|x| crate::keys::same(x, &t))
        })
        .map(|(i, _)| i)
        .collect()
}

/// What a hello heard comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Not from a pair (no tag of theirs), or played back within its time: nothing.
    Ignored,
    /// From these pairs (indexes into the keys), fresh and new: taken.
    Taken(Vec<usize>),
    /// From these pairs, but sent at a time more than `FRESH` minutes from this clock's (that
    /// DDM's clock is off, or it was played back later).
    OffTime(Vec<usize>),
}

/// A hello with `nonce`, `port`, `minute` and `tags`, judged against the pairs' `keys` at `now`
/// (minutes): its tags first, so that one not from a pair (anyone's junk) never takes a place in
/// `seen`; then its time; then whether it was taken before.
pub fn judge(
    seen: &mut Seen,
    hello: (&[u8; 8], u16, u64),
    tags: &[[u8; 8]],
    keys: &[Vec<u8>],
    now: u64,
) -> Verdict {
    let (nonce, port, minute) = hello;
    let tagged = tagged_for(nonce, port, minute, tags, keys);
    if tagged.is_empty() {
        return Verdict::Ignored;
    }
    if minute.abs_diff(now) > FRESH {
        return Verdict::OffTime(tagged);
    }
    if !seen.take(minute, *nonce, now) {
        return Verdict::Ignored;
    }
    Verdict::Taken(tagged)
}

/// The hellos taken lately (their nonces): one played back again is not taken twice.
#[derive(Default)]
pub struct Seen {
    nonces: VecDeque<(u64, [u8; 8])>,
}

impl Seen {
    /// The most nonces kept (a hello's lifetime, `FRESH` minutes either way, is covered by the
    /// minute check; this one only stops a replay within it).
    const MOST: usize = 1024;

    /// Whether a hello sent at `minute` with `nonce` is taken now (`now`, in minutes): fresh,
    /// and never seen before. Noted when it is.
    pub fn take(&mut self, minute: u64, nonce: [u8; 8], now: u64) -> bool {
        if minute.abs_diff(now) > FRESH {
            return false;
        }
        self.nonces.retain(|(m, _)| m.abs_diff(now) <= FRESH);
        if self.nonces.iter().any(|(_, n)| *n == nonce) {
            return false;
        }
        if self.nonces.len() >= Self::MOST {
            self.nonces.pop_front();
        }
        self.nonces.push_back((minute, nonce));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hello_tells_only_its_pairs() {
        let keys = vec![vec![1u8; 32], vec![2u8; 32]];
        let bytes = hello(false, 8463, 29_000_000, [9; 8], &keys);
        let Some(Packet::Hello {
            reply,
            port,
            minute,
            nonce,
            tags,
        }) = parse(&bytes)
        else {
            panic!("{:?}", String::from_utf8_lossy(&bytes));
        };
        assert!(!reply);
        assert_eq!((port, minute, nonce), (8463, 29_000_000, [9; 8]));
        // Padded: two pairs or eight look the same.
        assert_eq!(tags.len(), PAD);
        let keys8: Vec<Vec<u8>> = (1..=8u8).map(|k| vec![k; 32]).collect();
        let Some(Packet::Hello { tags: t8, .. }) = parse(&hello(false, 8463, 1, [9; 8], &keys8))
        else {
            panic!()
        };
        assert_eq!(t8.len(), PAD);
        // Each side knows its own pair's key only.
        assert_eq!(
            tagged_for(&nonce, port, minute, &tags, &[vec![2u8; 32]]),
            vec![0]
        );
        assert!(tagged_for(&nonce, port, minute, &tags, &[vec![3u8; 32]]).is_empty());
        // Another port or minute named: the tags no longer match (a packet can't be redirected
        // nor kept for later).
        assert!(tagged_for(&nonce, 9999, minute, &tags, &keys).is_empty());
        assert!(tagged_for(&nonce, port, minute + 60, &tags, &keys).is_empty());
        let text = String::from_utf8(bytes).unwrap();
        assert!(!text.contains(&hex::encode(&keys[0])), "{text}");
    }

    /// A hello played back is taken once; an old one (or one from the future) not at all.
    #[test]
    fn a_hello_is_taken_once_and_only_fresh() {
        let mut seen = Seen::default();
        let now = 29_000_000;
        assert!(seen.take(now, [1; 8], now));
        assert!(!seen.take(now, [1; 8], now), "played back");
        assert!(seen.take(now - FRESH, [2; 8], now));
        assert!(!seen.take(now - FRESH - 1, [3; 8], now), "too old");
        assert!(!seen.take(now + FRESH + 1, [4; 8], now), "from the future");
        // Its nonce forgotten once it couldn't be fresh any more.
        assert!(seen.take(now + 20, [1; 8], now + 20));
    }

    /// Finding: junk hellos (no pair's tag) took places in the window of nonces, pushing a real
    /// one out so it could be played back. Only a pair's hello takes a place; one from a pair at
    /// a time too far off is told apart.
    #[test]
    fn only_a_pairs_hello_takes_a_place() {
        let keys = vec![vec![1u8; 32]];
        let now = 29_000_000;
        let mut seen = Seen::default();
        let real = [7u8; 8];
        let tags = [tag(&keys[0], &real, 8463, now)];
        let heard = |seen: &mut Seen, nonce: &[u8; 8], tags: &[[u8; 8]]| {
            judge(seen, (nonce, 8463, now), tags, &keys, now)
        };
        assert_eq!(heard(&mut seen, &real, &tags), Verdict::Taken(vec![0]));
        for k in 0..2 * Seen::MOST as u32 {
            let mut junk = [0u8; 8];
            junk[..4].copy_from_slice(&k.to_be_bytes());
            assert_eq!(heard(&mut seen, &junk, &[[0xee; 8]]), Verdict::Ignored);
        }
        assert_eq!(
            heard(&mut seen, &real, &tags),
            Verdict::Ignored,
            "played back"
        );
        // From the pair, 30 minutes old (or its clock is behind).
        let old = [8u8; 8];
        let t = [tag(&keys[0], &old, 8463, now - 30)];
        assert_eq!(
            judge(&mut seen, (&old, 8463, now - 30), &t, &keys, now),
            Verdict::OffTime(vec![0])
        );
    }

    #[test]
    fn a_pair_window_says_its_name() {
        let id = "0123456789ABCDEF0123456789abcdef";
        let p = parse(&pair(8463, id, "LIVING-ROOM-PC")).unwrap();
        assert_eq!(
            p,
            Packet::Pair {
                port: 8463,
                id: id.to_ascii_lowercase(),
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
            b"DDM-LAN/2 hello 0 1 0909090909090909",
            b"DDM-LAN/2 hello 8463 1 09",
            b"DDM-LAN/2 hello 8463 x 0909090909090909",
            b"DDM-LAN/2 hello 8463 1 0909090909090909 zz",
            b"DDM-LAN/2 pair 8463 short 41",
            b"DDM-LAN/1 hello 8463 0909090909090909",
        ] {
            assert_eq!(parse(bad), None, "{:?}", String::from_utf8_lossy(bad));
        }
        assert_eq!(parse(&vec![b'a'; MOST_BYTES + 1]), None);
    }
}
