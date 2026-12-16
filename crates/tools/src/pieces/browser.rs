//! What the browser that played a stream gives its pieces' requests: its cookies for each host, as
//! it sends them (a key on the site's own host gets the site's session; a piece on a CDN gets the
//! CDN's), and the keys its page got itself.
//!
//! A stream's key is often kept on the site's own server, behind its session, its bot check
//! (a browser's cookie that a program's request doesn't pass), or an address signed for a moment:
//! the player's page fetches it as the page, and the extension asks for it the same way when the
//! stream is handed over (`streamKeys`). Those keys wait here, in memory only, for the pieces they
//! lock ([`given`]); a key DDM asks for itself is asked only when the browser gave none.

use std::sync::LazyLock;

use super::*;

/// The browser's context for a stream's requests.
#[derive(Clone, Debug, Default)]
pub struct Browser {
    /// Its cookies, each with its domain and path: each request gets those the browser would send
    /// to its address.
    pub jar: Vec<mdm_ipc::BrowserCookie>,
    /// What the player's request for the stream carried besides (a site's token header, an
    /// Authorization), for requests to the origin it went to (`sent_to`) only.
    pub sent: Vec<mdm_ipc::BrowserHeader>,
    pub sent_to: Option<String>,
}

impl Browser {
    /// The Cookie header the browser would send to `url`.
    pub fn cookie_for(&self, url: &Url) -> Option<String> {
        crate::direct::cookies_for(&self.jar, url)
    }

    /// What the player's request carried besides, if `url` is on the origin it went to.
    pub fn sent_for(&self, url: &Url) -> &[mdm_ipc::BrowserHeader] {
        match &self.sent_to {
            Some(o) if *o == url.origin().ascii_serialization() => &self.sent,
            _ => &[],
        }
    }
}

impl PartialEq for Browser {
    fn eq(&self, other: &Browser) -> bool {
        let key = |c: &mdm_ipc::BrowserCookie| {
            (
                c.name.clone(),
                c.value.clone(),
                c.domain.clone(),
                c.host_only,
                c.path.clone(),
                c.secure,
                c.expires.map(f64::to_bits),
            )
        };
        self.jar.len() == other.jar.len()
            && self.jar.iter().map(key).eq(other.jar.iter().map(key))
            && self.sent == other.sent
            && self.sent_to == other.sent_to
    }
}

impl Eq for Browser {}

/// How long a key the browser gave is kept for the download it was given for.
const GIVEN_FOR: Duration = Duration::from_secs(12 * 3600);
/// The most keys kept at once.
const GIVEN_MAX: usize = 256;

/// The keys browsers gave, by their address and the media playlist each locks ([`list_of`]:
/// none, any playlist naming the address), with when.
type Given = HashMap<(Url, Option<String>), (Instant, [u8; 16])>;
static GIVEN: LazyLock<Mutex<Given>> = LazyLock::new(Default::default);

/// A media playlist as given keys name it: its address without its query (a site's playlist
/// address carries a token that changes at every play, its path the song).
fn list_of(u: &Url) -> String {
    format!("{}{}", u.origin().ascii_serialization(), u.path())
}

/// Keeps the keys a browser's page got for a stream it handed over (`(address, hex)`; anything
/// else than an http(s) address and 16 bytes is ignored), for any playlist naming the address.
/// How many were kept.
pub fn give_keys(keys: &[(String, String)]) -> usize {
    let keys: Vec<(String, String, String)> = keys
        .iter()
        .map(|(u, k)| (u.clone(), k.clone(), String::new()))
        .collect();
    give_list_keys(&keys)
}

/// As [`give_keys`], each key with the media playlist it locks (`(address, hex, playlist)`; an
/// empty playlist: any): a site whose songs' playlists all name one key address, each song's key
/// its own, never gets one song's key for another.
pub fn give_list_keys(keys: &[(String, String, String)]) -> usize {
    let now = Instant::now();
    let mut given = GIVEN.lock().unwrap_or_else(|e| e.into_inner());
    given.retain(|_, (at, _)| now.duration_since(*at) < GIVEN_FOR);
    let mut kept = 0;
    for (url, hex, list) in keys {
        let Ok(u) = Url::parse(url.trim()) else {
            continue;
        };
        let list = match list.trim() {
            "" => None,
            l => match Url::parse(l) {
                Ok(l) => Some(list_of(&l)),
                Err(_) => continue,
            },
        };
        if !matches!(u.scheme(), "http" | "https") {
            continue;
        }
        let Some(key) = hex::decode(hex.trim())
            .ok()
            .and_then(|b| <[u8; 16]>::try_from(b).ok())
        else {
            continue;
        };
        given.insert((u, list), (now, key));
        kept += 1;
    }
    while given.len() > GIVEN_MAX {
        let Some(oldest) = given
            .iter()
            .min_by_key(|(_, (at, _))| *at)
            .map(|(u, _)| u.clone())
        else {
            break;
        };
        given.remove(&oldest);
    }
    kept
}

/// The key at `uri` for media playlist `list` as a browser's page got it, if one was given: one
/// given for that playlist, else one given for any.
pub fn given(uri: &Url, list: Option<&Url>) -> Option<[u8; 16]> {
    let given = GIVEN.lock().unwrap_or_else(|e| e.into_inner());
    let fresh = |k: (Url, Option<String>)| {
        given
            .get(&k)
            .filter(|(at, _)| at.elapsed() < GIVEN_FOR)
            .map(|(_, k)| *k)
    };
    list.and_then(|l| fresh((uri.clone(), Some(list_of(l)))))
        .or_else(|| fresh((uri.clone(), None)))
}
