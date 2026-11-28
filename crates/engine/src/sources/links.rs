//! What a server's headers say about other copies of a file: RFC 8288 `Link` headers with RFC
//! 6249's `rel=duplicate` (the same file on another server, with its priority and country) and
//! `rel=describedby` (a Metalink document of it), and the hashes it announces (RFC 3230's
//! `Digest`, RFC 9530's `Repr-Digest`, `Content-MD5`, mirrorbits' `Content-Sha256` and
//! `Content-Sha1`, Artifactory's `X-Checksum-*`). MirrorBrain and mirrorbits send them on the
//! redirect to a mirror (`discover` walks the redirects to read them).

use base64::Engine as _;
use reqwest::header::HeaderMap;
use url::Url;

use super::{Candidate, Origin};
use crate::verify::{Algo, Hash};

/// One link of a `Link` header: its target (resolved against the answer's address), its
/// relation types (lower case) and its other parameters (names lower case, values unquoted).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub url: Url,
    pub rel: Vec<String>,
    pub params: Vec<(String, String)>,
}

impl Link {
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn is(&self, rel: &str) -> bool {
        self.rel.iter().any(|r| r == rel)
    }

    /// A Metalink document's link (`type` says so, or its address ends like one).
    pub fn is_metalink(&self) -> bool {
        let typ = self.param("type").unwrap_or("").to_ascii_lowercase();
        let path = self.url.path().to_ascii_lowercase();
        typ.contains("metalink") || path.ends_with(".meta4") || path.ends_with(".metalink")
    }
}

/// The links of one `Link` header value (several, comma-separated; quoted values may hold
/// commas and semicolons). Malformed links are skipped, not the rest.
pub fn parse(value: &str, base: &Url) -> Vec<Link> {
    let mut out = Vec::new();
    let mut rest = value;
    loop {
        rest = rest.trim_start_matches([' ', '\t', ',']);
        let Some(after_lt) = rest.strip_prefix('<') else {
            break;
        };
        let Some(end) = after_lt.find('>') else {
            break;
        };
        let target = &after_lt[..end];
        rest = &after_lt[end + 1..];
        let mut params = Vec::new();
        // Parameters until the next link (a comma outside quotes).
        loop {
            rest = rest.trim_start_matches([' ', '\t']);
            let Some(after_semi) = rest.strip_prefix(';') else {
                break;
            };
            rest = after_semi.trim_start_matches([' ', '\t']);
            let name_end = rest.find(['=', ';', ',']).unwrap_or(rest.len());
            let name = rest[..name_end].trim().to_ascii_lowercase();
            rest = &rest[name_end..];
            let mut value = String::new();
            if let Some(after_eq) = rest.strip_prefix('=') {
                let v = after_eq.trim_start_matches([' ', '\t']);
                if let Some(q) = v.strip_prefix('"') {
                    let mut chars = q.char_indices();
                    let mut end = q.len();
                    while let Some((i, c)) = chars.next() {
                        match c {
                            '\\' => {
                                if let Some((_, n)) = chars.next() {
                                    value.push(n);
                                }
                            }
                            '"' => {
                                end = i + 1;
                                break;
                            }
                            c => value.push(c),
                        }
                    }
                    rest = &q[end.min(q.len())..];
                } else {
                    let e = v.find([';', ',']).unwrap_or(v.len());
                    value = v[..e].trim().to_owned();
                    rest = &v[e..];
                }
            }
            if !name.is_empty() {
                params.push((name, value));
            }
        }
        let rel = params
            .iter()
            .filter(|(n, _)| n == "rel")
            .flat_map(|(_, v)| v.split_whitespace().map(str::to_ascii_lowercase))
            .collect();
        if let Ok(url) = base.join(target.trim()) {
            out.push(Link { url, rel, params });
        }
    }
    out
}

/// Every link of an answer's `Link` headers.
pub fn all(headers: &HeaderMap, base: &Url) -> Vec<Link> {
    headers
        .get_all(reqwest::header::LINK)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| parse(v, base))
        .collect()
}

/// The other copies an answer names (`rel=duplicate`), http(s) only, with their priority
/// (`pri`, lower first) and country (`geo`).
pub fn duplicates(links: &[Link]) -> Vec<Candidate> {
    links
        .iter()
        .filter(|l| l.is("duplicate") && matches!(l.url.scheme(), "http" | "https"))
        .map(|l| Candidate {
            url: l.url.clone(),
            origin: Origin::Duplicate,
            priority: l.param("pri").and_then(|p| p.parse().ok()).unwrap_or(999),
            country: l.param("geo").and_then(country_code),
            headers: HeaderMap::new(),
            needs_hash: false,
        })
        .collect()
}

/// The Metalink documents an answer points to (`rel=describedby` with a Metalink type).
pub fn metalinks(links: &[Link]) -> Vec<Url> {
    links
        .iter()
        .filter(|l| l.is("describedby") && l.is_metalink())
        .map(|l| l.url.clone())
        .collect()
}

/// A two-letter country code, upper case (`de`, `DE`); anything else is none.
pub fn country_code(s: &str) -> Option<String> {
    let s = s.trim();
    (s.len() == 2 && s.chars().all(|c| c.is_ascii_alphabetic())).then(|| s.to_ascii_uppercase())
}

/// The strongest hash an answer announces for the file: what `Hash::from_headers` reads (Digest,
/// Repr-Digest, Content-MD5, x-goog-hash), mirrorbits' `Content-Sha256` / `Content-Sha1`
/// (base64) and Artifactory's or Nexus' `X-Checksum-Sha256` / `-Sha1` / `-Md5` (hex). Read on
/// redirects and ranged answers too: it names the file, not the bytes of this answer.
pub fn hash_of(h: &HeaderMap) -> Option<Hash> {
    let mut found: Vec<Hash> = Hash::from_headers(h).into_iter().collect();
    let b64 = |s: &str| {
        base64::engine::general_purpose::STANDARD
            .decode(s.trim())
            .ok()
    };
    for (name, algo) in [
        ("content-sha256", Algo::Sha256),
        ("content-sha1", Algo::Sha1),
    ] {
        if let Some(v) = h.get(name).and_then(|v| v.to_str().ok()).and_then(b64) {
            found.extend(sized(algo, v));
        }
    }
    for (name, algo) in [
        ("x-checksum-sha256", Algo::Sha256),
        ("x-checksum-sha1", Algo::Sha1),
        ("x-checksum-md5", Algo::Md5),
    ] {
        if let Some(v) = h
            .get(name)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| hex::decode(s.trim()).ok())
        {
            found.extend(sized(algo, v));
        }
    }
    found.into_iter().max_by_key(|h| strength(h.algo))
}

fn sized(algo: Algo, value: Vec<u8>) -> Option<Hash> {
    let want = match algo {
        Algo::Crc32 => 4,
        Algo::Md5 => 16,
        Algo::Sha1 => 20,
        Algo::Sha256 => 32,
        Algo::Sha512 => 64,
    };
    (value.len() == want).then_some(Hash { algo, value })
}

/// How much a hash proves: CRC32 nothing (anyone can make a file match it), then by length.
pub(crate) fn strength(a: Algo) -> u8 {
    match a {
        Algo::Crc32 => 0,
        Algo::Md5 => 1,
        Algo::Sha1 => 2,
        Algo::Sha256 => 3,
        Algo::Sha512 => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        "https://download.example.org/pub/app/app-1.0.iso"
            .parse()
            .unwrap()
    }

    #[test]
    fn mirrorbrain_links() {
        let v = "<http://ftp.example.de/pub/app/app-1.0.iso>; rel=duplicate; pri=1; geo=de, \
                 <https://mirror.example.ke/app/app-1.0.iso>; rel=\"duplicate\"; pri=2; geo=KE, \
                 <app-1.0.iso.meta4>; rel=describedby; type=\"application/metalink4+xml\"";
        let links = parse(v, &base());
        assert_eq!(links.len(), 3);
        let dups = duplicates(&links);
        assert_eq!(dups.len(), 2);
        assert_eq!(
            dups[0].url.as_str(),
            "http://ftp.example.de/pub/app/app-1.0.iso"
        );
        assert_eq!(
            (dups[0].priority, dups[0].country.as_deref()),
            (1, Some("DE"))
        );
        assert_eq!(
            (dups[1].priority, dups[1].country.as_deref()),
            (2, Some("KE"))
        );
        assert_eq!(
            metalinks(&links),
            vec![
                "https://download.example.org/pub/app/app-1.0.iso.meta4"
                    .parse::<Url>()
                    .unwrap()
            ]
        );
    }

    #[test]
    fn quoted_values_hold_commas_and_semicolons() {
        let v = r#"<https://a.example/x>; rel="duplicate alternate"; title="a, b; \"c\"", <https://b.example/y>; rel=next"#;
        let links = parse(v, &base());
        assert_eq!(links.len(), 2);
        assert!(links[0].is("duplicate") && links[0].is("alternate"));
        assert_eq!(links[0].param("title"), Some("a, b; \"c\""));
        assert!(links[1].is("next"));
        assert!(duplicates(&links[1..]).is_empty());
    }

    #[test]
    fn malformed_links_are_skipped() {
        assert!(parse("", &base()).is_empty());
        assert!(parse("garbage", &base()).is_empty());
        assert_eq!(
            parse("<https://ok.example/>; rel=duplicate, <broken", &base()).len(),
            1
        );
        // ftp and data links aren't mirrors here.
        let links = parse(
            "<ftp://f.example/a>; rel=duplicate, <data:,x>; rel=duplicate",
            &base(),
        );
        assert!(duplicates(&links).is_empty());
        assert_eq!(country_code("deu"), None);
        assert_eq!(country_code("de"), Some("DE".into()));
    }

    #[test]
    fn hashes_on_a_redirect() {
        // mirrorbits (Kodi's mirrors, measured 2026-11-28).
        let mut h = HeaderMap::new();
        h.insert("content-md5", "6FMEBCQlcgIE8Ht1SSI2eg==".parse().unwrap());
        h.insert(
            "content-sha1",
            "CWUvQNCbUiasFHRnYIiIOdiF6Lc=".parse().unwrap(),
        );
        h.insert(
            "content-sha256",
            "2qxE+tBvQXn2WPIzvHd8R9sks+lxi1lrIjrtwPid4bA="
                .parse()
                .unwrap(),
        );
        let got = hash_of(&h).unwrap();
        assert_eq!(got.algo, Algo::Sha256);
        assert_eq!(got.value.len(), 32);
        // Artifactory's hex.
        let mut h = HeaderMap::new();
        h.insert(
            "x-checksum-sha1",
            "2fd4e1c67a2d28fced849ee1bb76e7391b93eb12".parse().unwrap(),
        );
        assert_eq!(hash_of(&h).unwrap().algo, Algo::Sha1);
        // A value of the wrong length is no hash.
        let mut h = HeaderMap::new();
        h.insert("content-sha256", "AAAA".parse().unwrap());
        assert!(hash_of(&h).is_none());
    }
}
