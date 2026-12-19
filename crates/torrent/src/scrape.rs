//! What a tracker says of a torrent's swarm (a scrape): how many peers have it whole (seeds),
//! how many are still downloading it, and how many downloads it has seen finish. librqbit only
//! announces; the Trackers tab asks this, as other clients show it. HTTP and HTTPS trackers:
//! the announce address with `scrape` for `announce` (BEP 48), the info hash in its query; UDP
//! trackers: BEP 15's connect, then its scrape. Only trackers DDM may contact are asked
//! (`trackers::allowed`), and through the session's proxy and adapter as its announces go (a
//! UDP tracker isn't asked through a proxy, which librqbit's announces don't use either).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use mdm_engine::Route;

/// A tracker's numbers for one torrent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Peers that have the whole torrent.
    pub seeds: u32,
    /// Peers still downloading it.
    pub peers: u32,
    /// Downloads it has seen finish.
    pub downloaded: u32,
}

/// What asking a tracker came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scrape {
    Counts(Counts),
    /// It answered, without numbers for this torrent (it doesn't know it, or keeps them).
    NotListed,
    /// It can't be asked: its address has no `announce` to make a scrape address of (BEP 48).
    Unsupported,
    /// DDM doesn't contact it (on this computer or the local network, or UDP through a proxy).
    Skipped,
    /// It didn't answer, or said why not.
    Failed(String),
}

/// How long one tracker may take (a UDP tracker's two tries together).
pub const TIMEOUT: Duration = Duration::from_secs(12);

/// BEP 48: the scrape address of an HTTP tracker's announce address, when its last part starts
/// with `announce` (`/announce`, `/announce.php`, `/x/announce?passkey=…`); None otherwise.
pub fn scrape_url(announce: &str) -> Option<url::Url> {
    let mut url = url::Url::parse(announce.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let last = url.path_segments()?.next_back()?.to_owned();
    let rest = last.strip_prefix("announce")?;
    url.path_segments_mut()
        .ok()?
        .pop()
        .push(&format!("scrape{rest}"));
    Some(url)
}

/// The info hash as a query value: each byte percent-encoded unless it is unreserved (BEP 3).
fn hash_query(hash: &[u8; 20]) -> String {
    hash.iter()
        .map(|b| match b {
            b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'-' | b'.' | b'_' | b'~' => {
                (*b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// An integer value (`i…e`) of a bencoded dictionary's entries.
fn int(entries: &[(&[u8], &[u8])], key: &[u8]) -> Option<u32> {
    let (_, v) = entries.iter().find(|(k, _)| *k == key)?;
    let digits = v.strip_prefix(b"i")?.strip_suffix(b"e")?;
    let n: i64 = std::str::from_utf8(digits).ok()?.parse().ok()?;
    Some(n.clamp(0, i64::from(u32::MAX)) as u32)
}

/// An HTTP tracker's scrape answer for `hash`: `files` → hash → complete / incomplete /
/// downloaded; or its `failure reason`.
pub(crate) fn read_http(body: &[u8], hash: &[u8; 20]) -> Scrape {
    let Some(top) = crate::trackers::top_level(body) else {
        return Scrape::Failed("its answer isn't a scrape".into());
    };
    if let Some((_, why)) = top.iter().find(|(k, _)| *k == b"failure reason") {
        let why = crate::trackers::string(why, 0)
            .map(|(s, _)| String::from_utf8_lossy(s).into_owned())
            .unwrap_or_default();
        return Scrape::Failed(why);
    }
    let files = top
        .iter()
        .find(|(k, _)| *k == b"files")
        .and_then(|(_, v)| crate::trackers::top_level(v));
    let Some(files) = files else {
        return Scrape::Failed("its answer isn't a scrape".into());
    };
    let Some(entry) = files
        .iter()
        .find(|(k, _)| *k == hash)
        .and_then(|(_, v)| crate::trackers::top_level(v))
    else {
        return Scrape::NotListed;
    };
    Scrape::Counts(Counts {
        seeds: int(&entry, b"complete").unwrap_or(0),
        peers: int(&entry, b"incomplete").unwrap_or(0),
        downloaded: int(&entry, b"downloaded").unwrap_or(0),
    })
}

/// Ask an HTTP tracker.
async fn http(client: &reqwest::Client, announce: &str, hash: &[u8; 20]) -> Scrape {
    let Some(mut url) = scrape_url(announce) else {
        return Scrape::Unsupported;
    };
    // The hash's bytes encoded as BEP 3 says, as they are (query_pairs_mut would encode the
    // % signs again).
    let q = format!("info_hash={}", hash_query(hash));
    match url.query() {
        Some(old) if !old.is_empty() => {
            let joined = format!("{old}&{q}");
            url.set_query(Some(&joined));
        }
        _ => url.set_query(Some(&q)),
    }
    let resp = match client.get(url).send().await {
        Ok(r) => r,
        Err(e) => return Scrape::Failed(e.without_url().to_string()),
    };
    if !resp.status().is_success() {
        return Scrape::Failed(format!("it answered {}", resp.status()));
    }
    // A scrape of one torrent is small: more is something else.
    match resp.bytes().await {
        Ok(b) if b.len() <= 64 << 10 => read_http(&b, hash),
        Ok(_) => Scrape::Failed("its answer is too long".into()),
        Err(e) => Scrape::Failed(e.without_url().to_string()),
    }
}

/// BEP 15's protocol id, sent with every connect.
const UDP_MAGIC: u64 = 0x0417_2710_1980;
const CONNECT: u32 = 0;
const SCRAPE: u32 = 2;
const ERROR: u32 = 3;

/// One request and its answer from a UDP tracker, sent again once after a silence.
async fn exchange(
    sock: &tokio::net::UdpSocket,
    to: SocketAddr,
    request: &[u8],
    tid: u32,
    wait: Duration,
) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; 2048];
    for k in 0..2u32 {
        sock.send_to(request, to).await.map_err(|e| e.to_string())?;
        let deadline = tokio::time::Instant::now() + wait * (k + 1);
        loop {
            match tokio::time::timeout_at(deadline, sock.recv_from(&mut buf)).await {
                Err(_) => break,
                Ok(Err(e)) => return Err(e.to_string()),
                Ok(Ok((n, from))) => {
                    // Another sender's packet, or an answer to an earlier transaction: ignored.
                    if from != to || n < 8 || buf[4..8] != tid.to_be_bytes() {
                        continue;
                    }
                    return Ok(buf[..n].to_vec());
                }
            }
        }
    }
    Err("it didn't answer".into())
}

/// A transaction id: different for every request, nothing secret in it.
fn transaction() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    t ^ NEXT.fetch_add(0x9e37_79b9, Ordering::Relaxed)
}

/// An error answer's message (action 3).
fn udp_error(answer: &[u8]) -> Option<String> {
    (answer.len() >= 8 && answer[..4] == ERROR.to_be_bytes())
        .then(|| String::from_utf8_lossy(&answer[8..]).trim().to_owned())
}

/// How a scrape's UDP leaves the computer.
#[derive(Clone, Debug, Default)]
pub(crate) struct Udp {
    /// Through the session's adapter only.
    pub route: Route,
    /// From this address (tests, on loopback); None: any the route has.
    pub from: Option<IpAddr>,
}

impl Udp {
    fn reaches(&self, to: SocketAddr) -> bool {
        self.route.check(to.ip()).is_ok() && self.from.is_none_or(|ip| ip.is_ipv4() == to.is_ipv4())
    }

    async fn socket(&self, to: SocketAddr) -> std::io::Result<tokio::net::UdpSocket> {
        let from = self.from.unwrap_or(match to {
            SocketAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
            SocketAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
        });
        mdm_engine::net::udp_bind(&self.route, SocketAddr::new(from, 0)).await
    }
}

/// Ask a UDP tracker (BEP 15): connect, then scrape `hash`, its packets leaving as `out` says.
async fn udp(announce: &str, hash: &[u8; 20], out: &Udp, wait: Duration, local: bool) -> Scrape {
    let Ok(url) = url::Url::parse(announce.trim()) else {
        return Scrape::Unsupported;
    };
    let (Some(host), Some(port)) = (url.host_str(), url.port()) else {
        return Scrape::Unsupported;
    };
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_owned();
    let addrs: Vec<SocketAddr> = match tokio::net::lookup_host((host.as_str(), port)).await {
        Ok(a) => a.collect(),
        Err(e) => return Scrape::Failed(e.to_string()),
    };
    // The adapter's family only (a session held to an adapter sends nothing else).
    let Some(to) = addrs.into_iter().find(|a| out.reaches(*a)) else {
        return Scrape::Failed("it has no address of the adapter's kind".into());
    };
    // Its resolved address may be one DDM doesn't contact (a name pointing into the network).
    if !crate::trackers::allowed(&format!("udp://{to}"), false) && !(local && to.ip().is_loopback())
    {
        return Scrape::Skipped;
    }
    let sock = match out.socket(to).await {
        Ok(s) => s,
        Err(e) => return Scrape::Failed(e.to_string()),
    };
    let tid = transaction();
    let mut connect = Vec::with_capacity(16);
    connect.extend_from_slice(&UDP_MAGIC.to_be_bytes());
    connect.extend_from_slice(&CONNECT.to_be_bytes());
    connect.extend_from_slice(&tid.to_be_bytes());
    let answer = match exchange(&sock, to, &connect, tid, wait).await {
        Ok(a) => a,
        Err(e) => return Scrape::Failed(e),
    };
    if let Some(why) = udp_error(&answer) {
        return Scrape::Failed(why);
    }
    if answer.len() < 16 || answer[..4] != CONNECT.to_be_bytes() {
        return Scrape::Failed("its answer isn't BEP 15's".into());
    }
    let connection = &answer[8..16];
    let tid = transaction();
    let mut ask = Vec::with_capacity(36);
    ask.extend_from_slice(connection);
    ask.extend_from_slice(&SCRAPE.to_be_bytes());
    ask.extend_from_slice(&tid.to_be_bytes());
    ask.extend_from_slice(hash);
    let answer = match exchange(&sock, to, &ask, tid, wait).await {
        Ok(a) => a,
        Err(e) => return Scrape::Failed(e),
    };
    if let Some(why) = udp_error(&answer) {
        return Scrape::Failed(why);
    }
    if answer.len() < 20 || answer[..4] != SCRAPE.to_be_bytes() {
        return Scrape::Failed("its answer isn't BEP 15's".into());
    }
    let n = |at: usize| u32::from_be_bytes(answer[at..at + 4].try_into().unwrap_or_default());
    Scrape::Counts(Counts {
        seeds: n(8),
        downloaded: n(12),
        peers: n(16),
    })
}

/// Ask `tracker` about the torrent `hash` (40 hex digits). `client`: the HTTP client
/// (`crate::http`, through the session's proxy and adapter); `proxied`: UDP trackers aren't
/// asked; `out`: how UDP leaves; `local`: trackers on this computer are asked too (tests).
pub(crate) async fn ask(
    tracker: &str,
    hash: &str,
    client: &reqwest::Client,
    proxied: bool,
    out: &Udp,
    local: bool,
) -> Scrape {
    let Some(hash) = parse_hash(hash) else {
        return Scrape::Unsupported;
    };
    let allowed = crate::trackers::allowed(tracker, proxied);
    let scheme = url::Url::parse(tracker.trim()).map(|u| u.scheme().to_owned());
    let work = async {
        match scheme.as_deref() {
            Ok("http" | "https") if allowed || local => http(client, tracker, &hash).await,
            Ok("udp") if proxied => Scrape::Skipped,
            Ok("udp") if allowed || local => udp(tracker, &hash, out, TIMEOUT / 3, local).await,
            Ok("http" | "https" | "udp") => Scrape::Skipped,
            _ => Scrape::Unsupported,
        }
    };
    tokio::time::timeout(TIMEOUT, work)
        .await
        .unwrap_or_else(|_| Scrape::Failed("it didn't answer".into()))
}

/// 40 hex digits as 20 bytes.
fn parse_hash(hex: &str) -> Option<[u8; 20]> {
    let hex = hex.trim().as_bytes();
    if hex.len() != 40 {
        return None;
    }
    let mut out = [0u8; 20];
    for (i, pair) in hex.chunks(2).enumerate() {
        out[i] = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrape_addresses_follow_bep_48() {
        let s = |a: &str| scrape_url(a).map(|u| u.to_string());
        assert_eq!(
            s("http://t.example:6969/announce").as_deref(),
            Some("http://t.example:6969/scrape")
        );
        assert_eq!(
            s("https://t.example/x/announce.php?passkey=abc").as_deref(),
            Some("https://t.example/x/scrape.php?passkey=abc")
        );
        assert_eq!(s("http://t.example/a"), None);
        assert_eq!(s("http://t.example/announce/x"), None);
        assert_eq!(s("udp://t.example:80/announce"), None);
        assert_eq!(
            hash_query(&[
                0x12, b'a', b' ', 0xff, b'~', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
            ]),
            "%12a%20%FF~%00%00%00%00%00%00%00%00%00%00%00%00%00%00%00"
        );
        assert_eq!(parse_hash(&"ab".repeat(20)), Some([0xab; 20]));
        assert_eq!(parse_hash("xyz"), None);
    }

    #[test]
    fn http_answers_are_read() {
        let hash = [7u8; 20];
        let mut body = b"d5:filesd20:".to_vec();
        body.extend(hash);
        body.extend(b"d8:completei12e10:downloadedi340e10:incompletei5eeee");
        assert_eq!(
            read_http(&body, &hash),
            Scrape::Counts(Counts {
                seeds: 12,
                peers: 5,
                downloaded: 340
            })
        );
        assert_eq!(read_http(b"d5:filesdee", &hash), Scrape::NotListed);
        assert_eq!(
            read_http(b"d14:failure reason9:not today", &hash),
            Scrape::Failed("its answer isn't a scrape".into()),
            "unfinished: not bencode"
        );
        assert_eq!(
            read_http(b"d14:failure reason9:not todaye", &hash),
            Scrape::Failed("not today".into())
        );
        assert!(matches!(read_http(b"<html>", &hash), Scrape::Failed(_)));
    }
}
