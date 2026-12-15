//! Torrents the service has already (#44): asked before a torrent goes anywhere, so one the
//! user's service holds goes through it and is ready at once, and every other goes to peers
//! without waiting for the service. Each service from its public API documentation (read
//! 2026-12-15):
//!
//! - TorBox: `GET torrents/checkcached` (`hash`, `format=list`): an entry for each hash it has.
//! - Premiumize: `POST cache/check` (`items[]`): one boolean per link.
//! - AllDebrid: no endpoint to ask any more; `magnet/upload` answers `ready: true` for a magnet it
//!   has. So the check adds it: kept when ready (the torrent then continues from that id, nothing
//!   is sent twice), deleted at once when not.
//! - Real-Debrid: none since November 2024 (`torrents/instantAvailability` was removed): it can't
//!   say, and a torrent goes as it always did.
//!
//! Every request counts in the service's budget a minute, as any (`Http::send`); one refused
//! ("too many requests") pauses the service and the answer is "can't say".

use std::time::Duration;

use url::Url;

use crate::{Debrid, Fault, ServiceKind, alldebrid, premiumize, torbox};

/// What the service said about a torrent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cached {
    /// It has it: through it, the torrent is ready at once. AllDebrid: its id there, added by the
    /// check ([`Debrid::discard`] it when it isn't taken).
    Yes { transfer: Option<String> },
    /// It doesn't: the torrent goes to peers.
    No,
    /// It can't say (Real-Debrid), it didn't in time, or it failed: the torrent goes to peers.
    Unknown,
}

impl ServiceKind {
    /// Whether the service can say which torrents it has already.
    pub fn checks_cache(self) -> bool {
        !matches!(self, ServiceKind::RealDebrid)
    }
}

/// A magnet link's info hash (`xt=urn:btih:`), 40 hex digits in lower case: written so, or in
/// base32 (32 letters and digits). None: no hash DDM can read (a v2-only magnet).
pub fn info_hash(magnet: &Url) -> Option<String> {
    if magnet.scheme() != "magnet" {
        return None;
    }
    magnet.query_pairs().find_map(|(k, v)| {
        let hash = v.strip_prefix("urn:btih:").filter(|_| k == "xt")?;
        match hash.len() {
            40 if hash.chars().all(|c| c.is_ascii_hexdigit()) => Some(hash.to_ascii_lowercase()),
            32 => base32_hex(hash),
            _ => None,
        }
    })
}

/// RFC 4648 base32 (no padding), 32 characters, as 40 hex digits.
fn base32_hex(s: &str) -> Option<String> {
    let mut bits: u64 = 0;
    let mut have = 0;
    let mut out = String::with_capacity(40);
    for c in s.chars() {
        let v = match c.to_ascii_uppercase() {
            c @ 'A'..='Z' => c as u64 - 'A' as u64,
            c @ '2'..='7' => c as u64 - '2' as u64 + 26,
            _ => return None,
        };
        bits = (bits << 5) | v;
        have += 5;
        while have >= 8 {
            have -= 8;
            out.push_str(&format!("{:02x}", (bits >> have) & 0xff));
        }
    }
    (out.len() == 40).then_some(out)
}

impl Debrid {
    /// The account torrents are checked at, and taken from when it has them: the first whose
    /// service can say what it has.
    pub fn cache_account(&self) -> Option<(u64, ServiceKind)> {
        self.sessions
            .read()
            .unwrap()
            .iter()
            .find(|s| s.account.service.checks_cache())
            .map(|s| (s.account.id, s.account.service))
    }

    /// Whether account `id`'s service has `magnet`'s torrent already, within `within` (the app:
    /// 3 s). Past it, or on any failure, [`Cached::Unknown`]. Never waits longer than `within`:
    /// an AllDebrid check still under way then finishes on its own, and the magnet it added is
    /// deleted.
    pub async fn cached(&self, id: u64, magnet: &Url, within: Duration) -> Cached {
        let Some(s) = self.session(id) else {
            return Cached::Unknown;
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        let magnet = magnet.clone();
        tokio::spawn(async move {
            let answer = ask(&s, &magnet).await;
            // Not waited for any more (too late): a magnet the check added is taken away.
            if let Err(Ok(Cached::Yes { transfer: Some(t) })) = tx.send(answer) {
                let _ = s.torrent_delete(&t).await;
            }
        });
        match tokio::time::timeout(within, rx).await {
            Ok(Ok(Ok(c))) => c,
            // Failed (the app's log says "can't say"), or too late.
            _ => Cached::Unknown,
        }
    }

    /// A torrent a check added to account `id` (AllDebrid's) that went elsewhere: taken off the
    /// account's list.
    pub async fn discard(&self, id: u64, transfer: &str) -> Result<(), Fault> {
        match self.session(id) {
            Some(s) => s.torrent_delete(transfer).await,
            None => Ok(()),
        }
    }
}

/// The question, without a time limit.
async fn ask(s: &crate::Session, magnet: &Url) -> Result<Cached, Fault> {
    let yes_no = |b: bool| {
        if b {
            Cached::Yes { transfer: None }
        } else {
            Cached::No
        }
    };
    match s.account.service {
        ServiceKind::RealDebrid => Ok(Cached::Unknown),
        ServiceKind::TorBox => {
            let Some(hash) = info_hash(magnet) else {
                return Ok(Cached::Unknown);
            };
            let key = s.token(false).await?;
            torbox::cached(&s.http, &key, &hash).await.map(yes_no)
        }
        ServiceKind::Premiumize => {
            let key = s.token(false).await?;
            premiumize::cached(&s.http, &key, magnet.as_str())
                .await
                .map(yes_no)
        }
        ServiceKind::AllDebrid => {
            let key = s.token(false).await?;
            let (id, ready) = alldebrid::upload(&s.http, &key, magnet.as_str()).await?;
            if ready {
                return Ok(Cached::Yes { transfer: Some(id) });
            }
            // Not there: off the list at once, and the torrent goes to peers.
            alldebrid::magnet_delete(&s.http, &key, &id).await?;
            Ok(Cached::No)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_magnets_hash_reads_in_hex_and_base32() {
        let hex = "c12fe1c06bba254a9dc9f519b335aa7c1367a88a";
        let m = |h: &str| Url::parse(&format!("magnet:?xt=urn:btih:{h}&dn=x")).unwrap();
        assert_eq!(info_hash(&m(&hex.to_uppercase())).as_deref(), Some(hex));
        // The same hash in base32.
        assert_eq!(
            info_hash(&m("YEX6DQDLXISUVHOJ6UM3GNNKPQJWPKEK")).as_deref(),
            Some(hex)
        );
        assert_eq!(info_hash(&m("1234abcd")), None);
        assert_eq!(
            info_hash(&Url::parse("https://example.com/?xt=urn:btih:1").unwrap()),
            None
        );
        assert!(ServiceKind::TorBox.checks_cache() && !ServiceKind::RealDebrid.checks_cache());
    }
}
