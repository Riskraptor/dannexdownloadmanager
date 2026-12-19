//! What DDM reads of a magnet link beyond librqbit (which takes its hash, name and trackers):
//! the peers it names (`x.pe`, BEP 9), its web seeds (`ws`, BEP 19's servers), the files it
//! selects (`so`, BEP 53), and whether it names a BitTorrent v2 torrent only (`urn:btmh` without
//! `urn:btih`), which librqbit can't download.

use crate::*;

/// The most peers or web seeds read from one link: more is no publisher's.
const MAX_LISTED: usize = 32;

/// A magnet link's `key=value` pairs, decoded, in order.
fn pairs(magnet: &str) -> Vec<(String, String)> {
    let Some((_, query)) = magnet.trim().split_once('?') else {
        return Vec::new();
    };
    url::form_urlencoded::parse(query.as_bytes())
        .map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_owned()))
        .collect()
}

/// The peers a magnet link names (`x.pe=host:port`, BEP 9), as addresses: an IPv4 or bracketed
/// IPv6 address with its port; names are left out (no lookup is made for a link). Only peers
/// on the internet unless `local` (tests): a link must not make DDM connect into the network it
/// sits in, as for trackers (`trackers::allowed`).
pub fn peers(magnet: &str, local: bool) -> Vec<SocketAddr> {
    let mut out: Vec<SocketAddr> = Vec::new();
    for (k, v) in pairs(magnet) {
        if k != "x.pe" || out.len() >= MAX_LISTED {
            continue;
        }
        let Ok(addr) = v.parse::<SocketAddr>() else {
            continue;
        };
        if addr.port() != 0 && (local || crate::trackers::public(addr.ip())) && !out.contains(&addr)
        {
            out.push(addr);
        }
    }
    out
}

/// A magnet link's web seeds (`ws=`), each once, in its order: http and https addresses only
/// (`webseed` asks only those on the internet).
pub fn web_seeds(magnet: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (k, v) in pairs(magnet) {
        if k != "ws" || out.len() >= MAX_LISTED || out.contains(&v) {
            continue;
        }
        if url::Url::parse(&v).is_ok_and(|u| matches!(u.scheme(), "http" | "https")) {
            out.push(v);
        }
    }
    out
}

/// The files a magnet link selects (`so=0,2,4-6`, BEP 53), sorted, each once; None when it
/// selects none (all are offered). Indexes past `count` files are dropped, and so is a range
/// larger than the torrent.
pub fn selected(magnet: &str, count: usize) -> Option<Vec<usize>> {
    let mut out = std::collections::BTreeSet::new();
    for (k, v) in pairs(magnet) {
        if k != "so" {
            continue;
        }
        for part in v.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (a, b) = match part.split_once('-') {
                Some((a, b)) => (a.trim().parse::<usize>(), b.trim().parse::<usize>()),
                None => (part.parse::<usize>(), part.parse::<usize>()),
            };
            let (Ok(a), Ok(b)) = (a, b) else { continue };
            if a > b || a >= count {
                continue;
            }
            out.extend(a..=b.min(count.saturating_sub(1)));
        }
    }
    (!out.is_empty()).then(|| out.into_iter().collect())
}

/// A magnet link's name (`dn`), the first one.
pub fn name(magnet: &str) -> Option<String> {
    pairs(magnet)
        .into_iter()
        .find(|(k, v)| k == "dn" && !v.is_empty())
        .map(|(_, v)| v)
}

/// A magnet link's v1 info hash (`xt=urn:btih:`, 40 hex digits or 32 base32 letters).
pub fn info_hash(magnet: &str) -> Option<[u8; 20]> {
    pairs(magnet).into_iter().find_map(|(k, v)| {
        if k != "xt" && !k.starts_with("xt.") {
            return None;
        }
        let v = v.to_ascii_lowercase();
        let h = v.strip_prefix("urn:btih:")?;
        let mut out = [0u8; 20];
        match h.len() {
            40 => {
                for (i, b) in out.iter_mut().enumerate() {
                    *b = u8::from_str_radix(h.get(i * 2..i * 2 + 2)?, 16).ok()?;
                }
            }
            // Base32 (RFC 4648): 5 bits a letter, 160 in all.
            32 => {
                let (mut acc, mut bits, mut at) = (0u32, 0, 0);
                for c in h.bytes() {
                    let v = match c {
                        b'a'..=b'z' => c - b'a',
                        b'2'..=b'7' => c - b'2' + 26,
                        _ => return None,
                    };
                    acc = ((acc << 5) | u32::from(v)) & 0x1fff;
                    bits += 5;
                    if bits >= 8 {
                        bits -= 8;
                        out[at] = (acc >> bits) as u8;
                        at += 1;
                    }
                }
            }
            _ => return None,
        }
        Some(out)
    })
}

/// Whether a magnet link names only a BitTorrent v2 torrent (`xt=urn:btmh:` and no
/// `urn:btih:`): librqbit 9.1 reads v1 torrents (a hybrid's v1 part too), not v2 alone.
pub fn v2_only(magnet: &str) -> bool {
    let xts: Vec<String> = pairs(magnet)
        .into_iter()
        .filter(|(k, _)| k == "xt" || k.starts_with("xt."))
        .map(|(_, v)| v.to_ascii_lowercase())
        .collect();
    xts.iter().any(|x| x.starts_with("urn:btmh:"))
        && !xts.iter().any(|x| x.starts_with("urn:btih:"))
}

/// Whether a .torrent that librqbit can't read is a BitTorrent v2-only one: its info dictionary
/// has `meta version` 2 and no v1 `pieces` (a hybrid has both, and is read through its v1 part).
pub fn torrent_v2_only(torrent: &[u8]) -> bool {
    let Some(top) = crate::trackers::top_level(torrent) else {
        return false;
    };
    let Some((_, info)) = top.iter().find(|(k, _)| *k == b"info") else {
        return false;
    };
    let Some(info) = crate::trackers::top_level(info) else {
        return false;
    };
    let has = |key: &[u8]| info.iter().any(|(k, _)| *k == key);
    has(b"meta version") && has(b"file tree") && !has(b"pieces")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hash_alone_is_a_magnet_link_where_one_is_typed() {
        let hex = "08ada5a7a6183aae1e09d831df6748d566095a10";
        let of = |t: &str| match Source::typed(t) {
            Some(Source::Magnet(m)) => info_hash(&m),
            _ => None,
        };
        let sintel = info_hash(&format!("magnet:?xt=urn:btih:{hex}"));
        assert!(sintel.is_some());
        assert_eq!(of(&format!(" {hex}\r\n")), sintel);
        assert_eq!(of(&hex.to_uppercase()), sintel);
        assert!(of("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA").is_some());
        // Not hashes: too short, not its letters, a file's MD5, other characters.
        for t in [
            "08ada5a7",
            "zzada5a7a6183aae1e09d831df6748d566095a10",
            "d41d8cd98f00b204e9800998ecf8427e",
            "08ada5a7a6183aae1e09&831df6748d566095a10",
        ] {
            assert!(Source::typed(t).is_none(), "{t}");
        }
        // Text DDM finds by itself is never taken for one.
        assert!(Source::magnet(hex).is_none());
    }

    #[test]
    fn peers_are_read_from_x_pe_on_the_internet_only() {
        let m = "magnet:?xt=urn:btih:abc&x.pe=93.184.216.34:6881&X.PE=%5B2001%3Adb8%3A%3A1%5D%3A51413\
                 &x.pe=192.168.1.20:6881&x.pe=127.0.0.1:7000&x.pe=tracker.example:80\
                 &x.pe=93.184.216.34:6881&x.pe=8.8.8.8:0";
        let got: Vec<String> = peers(m, false).iter().map(|a| a.to_string()).collect();
        // 2001:db8::/32 is documentation space, not a local range: kept as public here.
        assert_eq!(got, ["93.184.216.34:6881", "[2001:db8::1]:51413"]);
        let local: Vec<String> = peers(m, true).iter().map(|a| a.to_string()).collect();
        assert_eq!(
            local,
            [
                "93.184.216.34:6881",
                "[2001:db8::1]:51413",
                "192.168.1.20:6881",
                "127.0.0.1:7000"
            ]
        );
    }

    #[test]
    fn web_seeds_and_selected_files() {
        let m = "magnet:?xt=urn:btih:abc&ws=https%3A%2F%2Fa.example%2Fpub%2F&ws=ftp://b.example/x\
                 &ws=https%3A%2F%2Fa.example%2Fpub%2F&ws=http://c.example/set&so=0,2,4-6&so=9";
        assert_eq!(
            web_seeds(m),
            ["https://a.example/pub/", "http://c.example/set"]
        );
        assert_eq!(selected(m, 8), Some(vec![0, 2, 4, 5, 6]));
        assert_eq!(selected(m, 10), Some(vec![0, 2, 4, 5, 6, 9]));
        assert_eq!(selected("magnet:?xt=urn:btih:abc&so=5-2,x,", 10), None);
        assert_eq!(
            selected("magnet:?xt=urn:btih:abc&so=3-99", 5),
            Some(vec![3, 4])
        );
        assert_eq!(selected("magnet:?xt=urn:btih:abc", 5), None);
    }

    #[test]
    fn a_links_name_and_info_hash() {
        let hex = "magnet:?xt=urn:btih:2FD2895C3A0F3DFE0B26B22D1BE21D5818F0C800&dn=actuarial_books";
        let want: [u8; 20] = [
            0x2f, 0xd2, 0x89, 0x5c, 0x3a, 0x0f, 0x3d, 0xfe, 0x0b, 0x26, 0xb2, 0x2d, 0x1b, 0xe2,
            0x1d, 0x58, 0x18, 0xf0, 0xc8, 0x00,
        ];
        assert_eq!(info_hash(hex), Some(want));
        assert_eq!(name(hex).as_deref(), Some("actuarial_books"));
        // The same hash in base32.
        let b32 = "magnet:?xt=urn:btih:F7JISXB2B4674CZGWIWRXYQ5LAMPBSAA&dn=a%20b";
        assert_eq!(info_hash(b32), Some(want));
        assert_eq!(name(b32).as_deref(), Some("a b"));
        assert_eq!(info_hash("magnet:?xt=urn:btih:abc"), None);
        assert_eq!(info_hash("magnet:?xt=urn:btmh:1220ab"), None);
        assert_eq!(name("magnet:?xt=urn:btih:abc&dn="), None);
    }

    #[test]
    fn a_v2_only_link_or_torrent_is_told_from_a_hybrid() {
        let v1 = "magnet:?xt=urn:btih:a621779b5e3d486e127c3efbca9b6f8d135f52e5";
        let v2 = "magnet:?xt=urn:btmh:1220caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e";
        let hybrid = format!(
            "{v1}&xt=urn:btmh:1220caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e"
        );
        assert!(!v2_only(v1));
        assert!(v2_only(v2));
        assert!(!v2_only(&hybrid));
        // A v2-only info dictionary: `meta version` 2 and a file tree, no `pieces`.
        let only = b"d4:infod9:file treed1:ad0:d6:lengthi5e11:pieces root32:\
                     0123456789abcdef0123456789abcdefeee12:meta versioni2e4:name1:a12:piece lengthi16384eee";
        assert!(torrent_v2_only(only));
        // A hybrid has v1 `pieces` too.
        let hybrid = b"d4:infod9:file treed1:ad0:d6:lengthi5e11:pieces root32:\
                       0123456789abcdef0123456789abcdefeee6:lengthi5e12:meta versioni2e4:name1:a\
                       12:piece lengthi16384e6:pieces20:01234567890123456789ee";
        assert!(!torrent_v2_only(hybrid));
        assert!(!torrent_v2_only(b"not a torrent"));
    }
}
