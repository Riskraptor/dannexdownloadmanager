//! A live broadcast as a server sends one, made up here: a list of pieces that moves on with the
//! clock from the first time it is asked for, each piece 4 s of real MPEG-TS (silence, some 45 KB of it).
//! - `GET /on-air/{name}/live.m3u8` the list, the newest five pieces. Each name is a broadcast of
//!   its own. `end=SECS`: over after so long, the list then closed (`#EXT-X-ENDLIST`).
//!   `at=N&times=K&how=H`: from the Nth time it is asked for, K times (0: for good) it isn't
//!   given: `hang` (no answer), `drop` (the connection is cut) or an HTTP status (`503`).
//! - `GET /on-air/{name}/seg{n}.ts` a piece.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use axum::body::Body;
use axum::extract::{Path, Query};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::streams::{SEGMENT_SECS, ts_of};

/// Pieces in the list.
const WINDOW: u64 = 5;

/// Each broadcast: when it was first asked for, and how often its list was.
static BROADCASTS: LazyLock<Mutex<HashMap<String, (Instant, u64)>>> = LazyLock::new(Mutex::default);

/// The list `secs` after the broadcast was first asked for.
fn list(secs: u64, end: Option<u64>) -> String {
    let over = end.is_some_and(|e| secs >= e);
    let last = end.map_or(secs, |e| secs.min(e)) / u64::from(SEGMENT_SECS) + WINDOW;
    let first = last - WINDOW;
    let mut out = format!(
        "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:{SEGMENT_SECS}\n\
         #EXT-X-MEDIA-SEQUENCE:{first}\n"
    );
    for n in first..last {
        out += &format!("#EXTINF:{SEGMENT_SECS}.000,\nseg{n}.ts\n");
    }
    if over {
        out += "#EXT-X-ENDLIST\n";
    }
    out
}

/// `GET /on-air/{name}/{file}`.
pub(crate) async fn file(
    Path((name, file)): Path<(String, String)>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    if let Some(n) = file
        .strip_prefix("seg")
        .and_then(|f| f.strip_suffix(".ts")?.parse::<u32>().ok())
    {
        let piece = ts_of(0, n, 188 * 400, 360);
        return ([(header::CONTENT_TYPE, "video/mp2t")], piece).into_response();
    }
    if file != "live.m3u8" {
        return StatusCode::NOT_FOUND.into_response();
    }
    let number = |key: &str| q.get(key).and_then(|v| v.parse::<u64>().ok());
    let (secs, asked) = {
        let mut all = BROADCASTS.lock().unwrap_or_else(|p| p.into_inner());
        let (began, asked) = all.entry(name).or_insert_with(|| (Instant::now(), 0));
        *asked += 1;
        (began.elapsed().as_secs(), *asked)
    };
    let (at, times) = (number("at"), number("times").unwrap_or(1));
    if at.is_some_and(|at| asked >= at && (times == 0 || asked < at + times)) {
        match q.get("how").map_or("hang", String::as_str) {
            "hang" => std::future::pending::<()>().await,
            "drop" => {
                let cut = futures::stream::iter([Err::<Vec<u8>, _>(std::io::Error::other("cut"))]);
                return Body::from_stream(cut).into_response();
            }
            status => {
                let status = status
                    .parse()
                    .ok()
                    .and_then(|s| StatusCode::from_u16(s).ok());
                return status
                    .unwrap_or(StatusCode::SERVICE_UNAVAILABLE)
                    .into_response();
            }
        }
    }
    let ty = "application/vnd.apple.mpegurl";
    ([(header::CONTENT_TYPE, ty)], list(secs, number("end"))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A piece's sound takes more packets than a byte counts: its counters still go round.
    #[test]
    fn a_heavy_piece_is_made() {
        for n in [0, 1, 7] {
            let piece = ts_of(0, n, 188 * 400, 360);
            assert_eq!(piece.len(), 188 * 400);
            let sound: Vec<u8> = piece
                .chunks(188)
                .filter(|p| p[1] & 0x1f == 0x01 && p[2] == 0x00)
                .map(|p| p[3] & 15)
                .collect();
            assert!(sound.len() > 250, "{}", sound.len());
            assert!(sound.windows(2).all(|w| (w[0] + 1) % 16 == w[1]));
        }
    }

    #[test]
    fn the_list_moves_on_and_closes() {
        let first = |t: &str| {
            t.lines()
                .find_map(|l| {
                    l.strip_prefix("#EXT-X-MEDIA-SEQUENCE:")?
                        .parse::<u64>()
                        .ok()
                })
                .unwrap()
        };
        let now = list(0, None);
        assert_eq!((first(&now), now.matches("#EXTINF").count()), (0, 5));
        assert!(!now.contains("ENDLIST"));
        assert_eq!(first(&list(9, None)), 2);
        assert!(!list(9, Some(10)).contains("ENDLIST"));
        let over = list(60, Some(10));
        assert!(over.ends_with("#EXT-X-ENDLIST\n") && first(&over) == 2);
    }
}
