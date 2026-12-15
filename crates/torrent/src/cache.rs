//! Torrent cache websites: sites that keep torrents' .torrent files by info hash. Torrent
//! settings may ask them (off unless the person turns it on, `Torrents::set_cache`): a magnet
//! link's file list is then asked of them alongside the peers (`Torrents::metadata`), and the
//! first to bring it wins. A cached .torrent comes in about a second; the peers' file list
//! (BEP 9) in seconds, or minutes when few share the torrent.
//!
//! What a cache sees: the info hash asked for, and this computer's IP address (the proxy's, with
//! Torrent settings' proxy). A private torrent can't be known before its file list comes, so its
//! hash is asked too. Off, nothing is ever sent to one.
//!
//! An answer is taken only when it is the torrent the link names: the SHA-1 of its bencoded
//! `info` dictionary is the link's info hash (BEP 3), and its names pass `safe_names`. Only that
//! dictionary is kept: the .torrent built from it names the link's own trackers, as the peers'
//! answer does, never the ones a cache's file lists. A request goes over HTTPS only and follows
//! no redirect (`http::no_redirects`): an unknown hash is answered with a redirect elsewhere, a
//! challenge page or a 404, all "not there"; at most [`MAX_FETCHED`] bytes, within
//! [`FETCH_TIMEOUT`]. A BitTorrent v2-only link (`btmh` alone) has no v1 hash to ask: never.

use std::time::Duration;

/// The caches asked, `{HASH}` where the info hash goes (40 hex digits, upper case). Each
/// answers over HTTPS; one that answers only over plain HTTP would show what is looked up to
/// everyone on the way, and isn't listed. itorrents.org redirects to plain-HTTP itorrents.net
/// (checked 2026-12-15): itorrents.net is asked over HTTPS itself, and itorrents.org never.
pub const CACHES: &[&str] = &["https://itorrents.net/torrent/{HASH}.torrent"];

/// How long a cache has. A cached file comes in under a second most times (0.7 s measured);
/// a cache slower than this isn't faster than the peers.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(4);

/// The most a cached .torrent may be (`crate::MAX_TORRENT_FILE`).
const MAX_FETCHED: usize = crate::MAX_TORRENT_FILE as usize;

/// The hosts of the caches DDM asks ([`CACHES`]), for Torrent settings' tooltip.
pub fn hosts() -> Vec<String> {
    CACHES
        .iter()
        .filter_map(|c| url::Url::parse(&c.replace("{HASH}", "0")).ok())
        .filter_map(|u| u.host_str().map(str::to_owned))
        .collect()
}

/// Cache `template`'s address for `info_hash`: None unless over HTTPS (`local`: a test's server
/// over HTTP).
fn address(template: &str, info_hash: &[u8; 20], local: bool) -> Option<url::Url> {
    let hex: String = info_hash.iter().map(|b| format!("{b:02X}")).collect();
    let url = url::Url::parse(&template.replace("{HASH}", &hex)).ok()?;
    (url.scheme() == "https" || (local && url.scheme() == "http")).then_some(url)
}

/// The info dictionary's bytes of what `url` answers, when it is torrent `info_hash` with names
/// fit for this system; else why not ("not there" whatever it was: none is asked again).
async fn fetch(
    client: &reqwest::Client,
    url: url::Url,
    info_hash: [u8; 20],
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let get = async {
        let mut resp = client.get(url).send().await.map_err(crate::http::failure)?;
        let status = resp.status();
        // A redirect (an unknown hash sent elsewhere), a challenge page (403, 503), a 404.
        if status != reqwest::StatusCode::OK {
            return Err(format!("it answered {status}"));
        }
        let kind = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if kind.starts_with("text/html") {
            return Err("a web page, not a torrent".to_owned());
        }
        if resp
            .content_length()
            .is_some_and(|n| n > MAX_FETCHED as u64)
        {
            return Err("too large".to_owned());
        }
        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(crate::http::failure)? {
            body.extend_from_slice(&chunk);
            if body.len() > MAX_FETCHED {
                return Err("too large".to_owned());
            }
        }
        Ok(body)
    };
    let body = tokio::time::timeout(timeout, get)
        .await
        .map_err(|_| format!("no answer in {:.0} s", timeout.as_secs_f64()))??;
    let meta = librqbit::torrent_from_bytes(&body).map_err(|_| "not a torrent".to_owned())?;
    if meta.info_hash.0 != info_hash {
        return Err("another torrent".to_owned());
    }
    let info = meta
        .info
        .data
        .validate()
        .map_err(|_| "not a torrent".to_owned())?;
    // Which name, never: DDM's log names no download.
    crate::meta::safe_names(info.iter_file_details())
        .map_err(|_| "a file name unsafe here".to_owned())?;
    Ok(meta.info.raw_bytes.as_ref().to_vec())
}

/// A .torrent of `info` (an info dictionary's bytes, untouched) naming `trackers`.
fn torrent_of(info: &[u8], trackers: &[String]) -> Option<Vec<u8>> {
    let mut t = b"d4:info".to_vec();
    t.extend_from_slice(info);
    t.push(b'e');
    crate::trackers::add(&t, trackers)
}

/// A magnet link's torrent from the caches `templates` ([`CACHES`], or a test's), all asked at
/// once within `timeout`, the first good answer taken: its info dictionary with `magnet`'s
/// trackers (only those DDM may contact: `trackers::filter_magnet` first). None when none has
/// it, said in DDM's log.
pub(crate) async fn from_caches(
    magnet: &str,
    client: Option<&reqwest::Client>,
    templates: &[String],
    local: bool,
    timeout: Duration,
) -> Option<Vec<u8>> {
    let client = client?;
    if crate::magnet::v2_only(magnet) {
        return None;
    }
    let hash = crate::magnet::info_hash(magnet)?;
    let t0 = std::time::Instant::now();
    let mut asked = tokio::task::JoinSet::new();
    for template in templates {
        let Some(url) = address(template, &hash, local) else {
            tracing::warn!("torrents: a torrent cache's address isn't HTTPS: not asked");
            continue;
        };
        let (client, host) = (client.clone(), url.host_str().unwrap_or("").to_owned());
        asked.spawn(async move { (host, fetch(&client, url, hash, timeout).await) });
    }
    let mut missed = Vec::new();
    while let Some(done) = asked.join_next().await {
        let Ok((host, got)) = done else { continue };
        let built = got.and_then(|info| {
            torrent_of(&info, &crate::trackers::in_magnet(magnet))
                .ok_or_else(|| "not a torrent".to_owned())
        });
        match built {
            Ok(torrent) => {
                tracing::info!(
                    "torrents: a magnet link's file list from a torrent cache website ({host}, \
                     {:.1} s)",
                    t0.elapsed().as_secs_f64()
                );
                return Some(torrent);
            }
            Err(why) => missed.push(format!("{host}: {why}")),
        }
    }
    tracing::info!(
        "torrents: no torrent cache website had the file list ({}; {:.1} s)",
        missed.join(", "),
        t0.elapsed().as_secs_f64()
    );
    None
}

#[cfg(test)]
pub(crate) mod fake;

#[cfg(test)]
mod tests;
