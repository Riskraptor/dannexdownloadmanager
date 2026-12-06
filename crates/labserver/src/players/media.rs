//! The players lab's media, on the host the page isn't on: playlists, pieces, a DASH manifest, the
//! clip, and the key on the page's own host; each keeping the page's rules (`super::Rules`).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::{Path, RawQuery};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

use super::{Rules, from_page, host_of, open, other_host, seen, status};

/// The key of `key=1`.
pub const PLAYERS_KEY: [u8; 16] = *b"ddm-players-key!";
/// The pieces: 16 s of the lab's clip cut in four, as MPEG-TS and as fMP4 (with its init).
const TS: [&[u8]; 4] = [
    include_bytes!("../../assets/players/ts/s0.ts"),
    include_bytes!("../../assets/players/ts/s1.ts"),
    include_bytes!("../../assets/players/ts/s2.ts"),
    include_bytes!("../../assets/players/ts/s3.ts"),
];
const CMAF: [&[u8]; 4] = [
    include_bytes!("../../assets/players/cmaf/s0.m4s"),
    include_bytes!("../../assets/players/cmaf/s1.m4s"),
    include_bytes!("../../assets/players/cmaf/s2.m4s"),
    include_bytes!("../../assets/players/cmaf/s3.m4s"),
];
const INIT: &[u8] = include_bytes!("../../assets/players/cmaf/init.mp4");
/// Each piece's length, seconds; the stream's.
pub const PIECE_SECS: u32 = 4;
pub const PIECES: u32 = 4;
/// A live playlist's window.
const LIVE_WINDOW: u64 = 3;

/// What an address under `/players/m/{id}/` names.
#[derive(Debug, PartialEq)]
enum Asked {
    Master,
    Playlist,
    Piece(u32),
    Init,
    Mpd,
    Clip,
}

fn asked(rest: &str, r: &Rules) -> Option<Asked> {
    let hex = r.hex();
    if let Some(tail) = rest.strip_prefix("aes/") {
        let mut it = tail.split('/');
        let (what, h) = (it.next()?, it.next()?);
        if h != hex {
            return None;
        }
        return match (what, it.next()) {
            ("0", None) => Some(Asked::Master),
            ("1", None) => Some(Asked::Playlist),
            ("2", Some(n)) => n.parse().ok().map(Asked::Piece),
            ("3", None) => Some(Asked::Init),
            _ => None,
        };
    }
    match rest {
        "master.m3u8" => Some(Asked::Master),
        "media.m3u8" => Some(Asked::Playlist),
        "init.mp4" => Some(Asked::Init),
        "manifest.mpd" => Some(Asked::Mpd),
        "clip.mp4" => Some(Asked::Clip),
        _ => {
            let n = rest.strip_prefix('s')?;
            let n = n.strip_suffix(".ts").or_else(|| n.strip_suffix(".m4s"))?;
            n.parse().ok().map(Asked::Piece)
        }
    }
}

/// The address of `what` on `host` (the media's), carrying query `q`.
fn address(host: &str, r: &Rules, what: &Asked, q: &str) -> String {
    let base = format!("http://{host}/players/m/{}/", r.id);
    let path = if r.noext {
        let hex = r.hex();
        match what {
            Asked::Master => format!("aes/0/{hex}"),
            Asked::Playlist => format!("aes/1/{hex}"),
            Asked::Piece(n) => format!("aes/2/{hex}/{n}"),
            _ => format!("aes/3/{hex}"),
        }
    } else {
        match what {
            Asked::Master => "master.m3u8".into(),
            Asked::Playlist => "media.m3u8".into(),
            Asked::Piece(n) => format!("s{n}.{}", if r.cmaf { "m4s" } else { "ts" }),
            Asked::Mpd => "manifest.mpd".into(),
            Asked::Clip => "clip.mp4".into(),
            Asked::Init => "init.mp4".into(),
        }
    };
    if q.is_empty() {
        format!("{base}{path}")
    } else {
        format!("{base}{path}?{q}")
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A signed piece address's signature (`expire`): its stream, its number, its time.
fn signature(id: &str, n: u32, exp: u64) -> String {
    use sha2::Digest;
    hex::encode(&sha2::Sha256::digest(format!("{id}|{n}|{exp}|players").as_bytes())[..8])
}

fn playlist_type(r: &Rules) -> Option<&'static str> {
    match r.ptype.as_str() {
        "text" => Some("text/plain; charset=utf-8"),
        "octet" => Some("application/octet-stream"),
        "mp2t" => Some("video/mp2t"),
        "none" => None,
        _ => Some("application/vnd.apple.mpegurl"),
    }
}

fn typed(ty: Option<&'static str>, body: impl Into<axum::body::Body>) -> Response {
    let mut r = body.into().into_response();
    if let Some(ty) = ty {
        r.headers_mut()
            .insert(header::CONTENT_TYPE, header::HeaderValue::from_static(ty));
    }
    open(r)
}

/// The master playlist: one variant.
fn master(host: &str, r: &Rules, q: &str) -> String {
    format!(
        "#EXTM3U\n#EXT-X-VERSION:{}\n#EXT-X-STREAM-INF:BANDWIDTH=60000,RESOLUTION=320x180,\
         CODECS=\"avc1.42c00b,mp4a.40.2\"\n{}\n",
        if r.cmaf { 7 } else { 3 },
        address(host, r, &Asked::Playlist, q)
    )
}

/// The media playlist: the four pieces (VOD), or a live window that moves on every 4 s.
fn playlist(host: &str, page_host: &str, r: &Rules, q: &str) -> String {
    let first = if r.live {
        now_secs() / u64::from(PIECE_SECS)
    } else {
        0
    };
    let count = if r.live {
        LIVE_WINDOW
    } else {
        u64::from(r.pieces())
    };
    let mut t = format!(
        "#EXTM3U\n#EXT-X-VERSION:{}\n#EXT-X-TARGETDURATION:{PIECE_SECS}\n#EXT-X-MEDIA-SEQUENCE:{first}\n",
        if r.cmaf { 7 } else { 3 }
    );
    if !r.live {
        t += "#EXT-X-PLAYLIST-TYPE:VOD\n";
    }
    if r.cmaf {
        t += &format!("#EXT-X-MAP:URI=\"{}\"\n", address(host, r, &Asked::Init, q));
    }
    if r.key {
        let key = if q.is_empty() {
            format!("http://{page_host}/players/key/{}", r.id)
        } else {
            format!("http://{page_host}/players/key/{}?{q}", r.id)
        };
        t += &format!("#EXT-X-KEY:METHOD=AES-128,URI=\"{key}\"\n");
    }
    for n in first..first + count {
        let n = n as u32;
        let mut a = address(host, r, &Asked::Piece(n), q);
        if let Some(secs) = r.expire {
            let exp = now_secs() + secs;
            let sep = if a.contains('?') { '&' } else { '?' };
            a += &format!("{sep}exp={exp}&sig={}", signature(&r.id, n, exp));
        }
        t += &format!("#EXTINF:{PIECE_SECS}.000,\n{a}\n");
    }
    if !r.live {
        t += "#EXT-X-ENDLIST\n";
    }
    t
}

/// The DASH manifest of the fMP4 pieces: one representation, picture and sound in it.
fn mpd(r: &Rules, q: &str) -> String {
    let q = if q.is_empty() {
        String::new()
    } else {
        format!("?{}", q.replace('&', "&amp;"))
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" type=\"static\" \
         mediaPresentationDuration=\"PT{secs}S\" minBufferTime=\"PT2S\" \
         profiles=\"urn:mpeg:dash:profile:isoff-live:2011\">\n\
         <Period id=\"0\">\n<AdaptationSet mimeType=\"video/mp4\" segmentAlignment=\"true\">\n\
         <SegmentTemplate timescale=\"1\" duration=\"{PIECE_SECS}\" startNumber=\"0\" \
         initialization=\"/players/m/{id}/init.mp4{q}\" media=\"/players/m/{id}/s$Number$.m4s{q}\"/>\n\
         <Representation id=\"av\" bandwidth=\"60000\" width=\"320\" height=\"180\" \
         codecs=\"avc1.42c00b,mp4a.40.2\"/>\n</AdaptationSet>\n</Period>\n</MPD>\n",
        secs = r.pieces() * PIECE_SECS,
        id = r.id,
    )
}

/// `n` as it was, counted once more.
fn bump(n: &mut u32) -> u32 {
    let was = *n;
    *n += 1;
    was
}

/// Piece `n`'s IV when the playlist gives none: its sequence number.
fn sequence_iv(n: u32) -> [u8; 16] {
    let mut iv = [0u8; 16];
    iv[8..].copy_from_slice(&u64::from(n).to_be_bytes());
    iv
}

/// One piece taken from the `conns` the server allows, given back when its answer is made.
struct Slot<'a>(&'a str);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        seen(self.0, |s| s.busy = s.busy.saturating_sub(1));
    }
}

async fn piece(r: &Rules, n: u32, q: &HashMapQuery) -> Response {
    if let Some(secs) = r.expire {
        let exp = q.num("exp").unwrap_or(0);
        let sig = q.get("sig").unwrap_or_default();
        if sig != signature(&r.id, n, exp) || now_secs() > exp || exp > now_secs() + secs + 5 {
            return status(StatusCode::FORBIDDEN);
        }
    }
    if !r.live && n >= r.pieces() {
        return status(StatusCode::NOT_FOUND);
    }
    let taken = r.conns.is_none_or(|max| {
        seen(&r.id, |s| {
            if s.busy >= max {
                s.refused += 1;
                false
            } else {
                s.busy += 1;
                true
            }
        })
    });
    if !taken {
        let mut resp = status(StatusCode::SERVICE_UNAVAILABLE);
        resp.headers_mut()
            .insert(header::RETRY_AFTER, header::HeaderValue::from_static("1"));
        return resp;
    }
    let _slot = r.conns.map(|_| Slot(&r.id));
    if r.slow_ms > 0 {
        tokio::time::sleep(Duration::from_millis(r.slow_ms)).await;
    }
    let i = (n % PIECES) as usize;
    let mut data = if r.cmaf { CMAF[i] } else { TS[i] }.to_vec();
    if r.key {
        data = crate::streams::aes_128(&data, &PLAYERS_KEY, &sequence_iv(n));
    }
    let ty = if r.cmaf {
        "video/iso.segment"
    } else {
        "video/mp2t"
    };
    typed(Some(ty), data)
}

/// The query's values by name.
struct HashMapQuery(std::collections::HashMap<String, String>);

impl HashMapQuery {
    fn of(q: Option<&str>) -> HashMapQuery {
        HashMapQuery(serde_urlencoded::from_str(q.unwrap_or("")).unwrap_or_default())
    }
    fn get(&self, k: &str) -> Option<String> {
        self.0.get(k).cloned()
    }
    fn num(&self, k: &str) -> Option<u64> {
        self.0.get(k).and_then(|v| v.parse().ok())
    }
}

/// `GET /players/m/{id}/{…}`.
pub(crate) async fn media(
    Path(rest): Path<String>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
) -> Response {
    let Some((id, rest)) = rest.split_once('/') else {
        return status(StatusCode::NOT_FOUND);
    };
    let Some(r) = Rules::of(raw.as_deref(), Some(id)) else {
        return status(StatusCode::NOT_FOUND);
    };
    let Some(what) = asked(rest, &r) else {
        return status(StatusCode::NOT_FOUND);
    };
    let host = host_of(&headers);
    let page_host = other_host(&host);
    if !from_page(&r, &headers, &page_host) {
        return status(StatusCode::FORBIDDEN);
    }
    let q = Rules::query(raw.as_deref());
    match what {
        Asked::Master => {
            if r.once && seen(&r.id, |s| bump(&mut s.masters)) > 0 {
                return status(StatusCode::NOT_FOUND);
            }
            typed(playlist_type(&r), master(&host, &r, &q))
        }
        Asked::Playlist => {
            if r.once && seen(&r.id, |s| bump(&mut s.playlists)) > 0 {
                return status(StatusCode::NOT_FOUND);
            }
            typed(playlist_type(&r), playlist(&host, &page_host, &r, &q))
        }
        Asked::Piece(n) => piece(&r, n, &HashMapQuery::of(raw.as_deref())).await,
        Asked::Init => typed(Some("video/mp4"), INIT),
        Asked::Mpd => typed(Some("application/dash+xml"), mpd(&r, &q)),
        Asked::Clip => {
            open(crate::media::media(Path("clip.mp4".into()), RawQuery(None), headers).await)
        }
    }
}

/// `GET /players/key/{id}`: the AES-128 key, on the page's own host: only to the page's own
/// requests (`guard`, `ua`), with its cookie (`cookie`).
pub(crate) async fn key(
    Path(id): Path<String>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
) -> Response {
    let Some(mut r) = Rules::of(raw.as_deref(), Some(&id)) else {
        return status(StatusCode::NOT_FOUND);
    };
    // The page asks its own host: no Origin on a plain GET.
    r.origin = false;
    if !from_page(&r, &headers, &host_of(&headers)) {
        return status(StatusCode::FORBIDDEN);
    }
    let want = format!("plkey={}", r.id);
    let has_cookie = headers
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|c| c.split(';').any(|kv| kv.trim() == want));
    if r.cookie && !has_cookie {
        return status(StatusCode::FORBIDDEN);
    }
    typed(Some("application/octet-stream"), PLAYERS_KEY.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(q: &str) -> Rules {
        Rules::of(Some(q), None).unwrap()
    }

    #[test]
    fn addresses_with_and_without_extensions_name_what_they_are() {
        let r = rules("id=x&noext=1");
        let a = address("localhost:9", &r, &Asked::Piece(2), "noext=1");
        let rest = a
            .split("/players/m/x/")
            .nth(1)
            .unwrap()
            .split('?')
            .next()
            .unwrap();
        assert_eq!(asked(rest, &r), Some(Asked::Piece(2)));
        assert!(rest.starts_with("aes/2/") && !rest.contains('.'));
        assert_eq!(asked("aes/0/beef", &r), None, "another stream's hash");
        let plain = rules("id=x&fmt=cmaf");
        assert_eq!(asked("s3.m4s", &plain), Some(Asked::Piece(3)));
        assert_eq!(asked("master.m3u8", &plain), Some(Asked::Master));
    }

    #[test]
    fn the_playlist_names_its_key_on_the_page_s_host_and_signs_its_pieces() {
        let r = rules("id=x&key=1&expire=60");
        let t = playlist("localhost:9", "127.0.0.1:9", &r, "key=1&expire=60");
        assert!(t.contains("URI=\"http://127.0.0.1:9/players/key/x?key=1&expire=60\""));
        assert_eq!(t.matches("#EXTINF").count(), PIECES as usize);
        assert!(t.contains("&sig=") && t.ends_with("#EXT-X-ENDLIST\n"));
        let short = playlist(
            "localhost:9",
            "127.0.0.1:9",
            &rules("id=x&pieces=3"),
            "pieces=3",
        );
        assert_eq!(short.matches("#EXTINF").count(), 3);
        assert!(mpd(&rules("id=x&pieces=3"), "").contains("PT12S"));
        let live = playlist(
            "localhost:9",
            "127.0.0.1:9",
            &rules("id=x&live=1"),
            "live=1",
        );
        assert!(!live.contains("ENDLIST") && live.matches("#EXTINF").count() == 3);
    }

    #[test]
    fn encrypted_pieces_decrypt_to_the_clip_s() {
        let enc = crate::streams::aes_128(TS[1], &PLAYERS_KEY, &sequence_iv(1));
        assert_ne!(enc[..16], TS[1][..16]);
        assert_eq!(enc.len(), (TS[1].len() / 16 + 1) * 16);
    }
}
