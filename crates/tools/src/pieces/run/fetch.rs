//! One piece fetched: its key first, then its bytes under the limits, decrypted, taken by its
//! content, saved whole. What a server says of a piece isn't taken on trust: a part of a file is
//! the part that was asked for, and a piece of no said length ends where its media does.

use super::*;
use reqwest::StatusCode;

/// The most a piece reserves for its bytes before any came, whatever length its server announces
/// (it grows with what comes).
const RESERVED: u64 = 1 << 20;
/// The most a piece sent compressed may hold: a piece is seconds of a video.
const MOST: usize = 512 << 20;
/// The most an answer may hold that is to be a key's 16 bytes.
const MOST_OF_A_KEY: usize = 64 << 10;
/// The most read and thrown away to reach a piece in a file its server only sends whole: past it
/// a long video would come down again and again, longer for each piece.
const MOST_SKIPPED: u64 = 64 << 20;

/// `url` (a part of it, `range`: its start and length) asked as the stream's requests go: on
/// DDM's own connection, or the way a browser connects once its site refused that as a program's.
/// An answer that isn't a success is an error, `what` (a piece, a key) in its words.
pub(super) async fn ask(
    run: &Run,
    url: &Url,
    range: Option<(u64, u64)>,
    what: &str,
) -> Result<Answer, PieceError> {
    let mut headers = run.headers_for(url);
    if let Some((start, len)) = range {
        let r = format!("bytes={start}-{}", start.saturating_add(len.max(1) - 1));
        headers.insert(RANGE, HeaderValue::from_str(&r).expect("ascii"));
    }
    let host = server(url);
    let known = run.like_browser.lock().unwrap().get(&host).cloned();
    if let Some(b) = known {
        return on_it(run, &b, url, headers, range.is_some(), what).await;
    }
    if only_browsers(url)
        && let Some(answer) = like_a_browser(run, &host, url, &headers, range.is_some()).await
    {
        return Ok(answer);
    }
    let resp = run
        .client
        .get(url.clone())
        .headers(headers.clone())
        .send()
        .await
        .map_err(|e| PieceError::Network(plain(&e)))?;
    if resp.status().is_success() {
        run.answered.lock().unwrap().insert(host);
        return Ok(Answer::Own(resp));
    }
    // Refused as a program's: it says so; or it is a plain 403 from a server that gave nothing
    // yet (one that did refuses an address, not DDM). A key's plain 403 is its server's own
    // business: its playlist is read again first.
    let plain_403 = resp.status() == StatusCode::FORBIDDEN && !run.answered(&host);
    let program =
        mdm_engine::refuses_programs(resp.status(), resp.headers()) || (plain_403 && what != KEY);
    let refusal = refused(resp.status(), resp.headers(), what);
    drop(resp);
    if !program {
        return Err(refusal);
    }
    like_a_browser(run, &host, url, &headers, range.is_some())
        .await
        .ok_or(refusal)
}

/// What [`ask`] calls a key in its words.
const KEY: &str = "the key";

/// A request on `b`, the browser-like connection `url`'s host answers.
async fn on_it(
    run: &Run,
    b: &mdm_engine::BrowserConnection,
    url: &Url,
    headers: HeaderMap,
    ranged: bool,
    what: &str,
) -> Result<Answer, PieceError> {
    match b.get(url.clone(), headers, ranged, &run.cancel).await {
        Ok(a) if a.status.is_success() => Ok(Answer::Browser(a)),
        Ok(a) => Err(refused(a.status, &a.headers, what)),
        Err(mdm_engine::Error::Cancelled) => Err(PieceError::Stopped),
        Err(e) => Err(PieceError::Network(e.to_string())),
    }
}

/// `url` of `host`, refused to DDM's own connection, asked the way a browser connects: its answer,
/// all of the host's requests going that way from then on. None: refused that way too (tried once
/// for each list: a new one may have an address that works).
async fn like_a_browser(
    run: &Run,
    host: &str,
    url: &Url,
    headers: &HeaderMap,
    ranged: bool,
) -> Option<Answer> {
    // One connection asks, the others wait for what comes of it.
    let mut tried = run.tried_as_browser.lock().await;
    let known = run.like_browser.lock().unwrap().get(host).cloned();
    if let Some(b) = known {
        drop(tried);
        return on_it(run, &b, url, headers.clone(), ranged, "").await.ok();
    }
    let generation = run.generation.load(Ordering::SeqCst);
    if tried.insert(host.to_owned(), generation) == Some(generation) {
        return None;
    }
    let (connection, answer) = as_a_browser(&run.opts, url, headers, ranged, &run.cancel).await?;
    run.like_browser
        .lock()
        .unwrap()
        .insert(host.to_owned(), Arc::new(connection));
    run.shared.note(format!(
        "{host} refuses programs: going on the way a browser connects"
    ));
    Some(answer)
}

/// The key at `uri` (16 bytes), asked once for all the pieces it locks, and kept with the list:
/// refused, every piece gets the refusal without asking again.
async fn key_of(run: &Run, uri: &Url) -> Result<[u8; 16], PieceError> {
    let mut keys = run.keys.lock().await;
    match keys.get(uri) {
        Some(Ok(k)) => return Ok(*k),
        Some(Err(e)) => return Err(PieceError::KeyRefused(e.clone())),
        None => {}
    }
    // The key as the browser's page got it, for this playlist: nothing to ask.
    let list = run.source.lock().unwrap().clone();
    if let Some(k) = given(uri, list.as_ref()) {
        run.shared.note(format!(
            "The key from {}: the browser's, as its page got it",
            uri.host_str().unwrap_or("?")
        ));
        keys.insert(uri.clone(), Ok(k));
        run.keep(&keys);
        return Ok(k);
    }
    let resp = match ask(run, uri, None, KEY).await {
        Ok(r) => r,
        Err(PieceError::Dead(e) | PieceError::Gone(e)) => {
            let e = format!(
                "{e} ({}, {})",
                uri.host_str().unwrap_or("?"),
                run.carried(uri)
            );
            // In the log too (its host and what went, never the address or a value): what a
            // person's report shows of a key their stream couldn't get.
            tracing::warn!("stream pieces: {e}");
            keys.insert(uri.clone(), Err(e.clone()));
            return Err(PieceError::KeyRefused(e));
        }
        Err(PieceError::Network(e)) => return Err(PieceError::Network(format!("{KEY}: {e}"))),
        Err(e) => return Err(e),
    };
    let (got, key) = match resp.all(MOST_OF_A_KEY).await {
        Ok(body) => (format!("{} bytes", body.len()), key_in(&body)),
        Err(Unread::Network(e)) => return Err(PieceError::Network(format!("{KEY}: {e}"))),
        Err(Unread::TooBig) => (format!("more than {MOST_OF_A_KEY} bytes"), None),
        Err(Unread::Coded(e)) => (e, None),
    };
    // A server that answers with something else than a key (a page or an error's text with
    // 200 OK) refused it as surely as with 403: said so, once, never taken for dead addresses
    // (asked for again five times, then "expired").
    let Some(key) = key else {
        let e = format!(
            "{KEY}: the server answered {got}, not a key ({}, {})",
            uri.host_str().unwrap_or("?"),
            run.carried(uri)
        );
        tracing::warn!("stream pieces: {e}");
        keys.insert(uri.clone(), Err(e.clone()));
        return Err(PieceError::KeyRefused(e));
    };
    keys.insert(uri.clone(), Ok(key));
    run.keep(&keys);
    Ok(key)
}

/// A refusal's kind: a refused address (401, 403), one the server doesn't have (404, 410), or the
/// server's error, with its `Retry-After` (seconds).
fn refused(status: StatusCode, headers: &HeaderMap, what: &str) -> PieceError {
    let status = status.as_u16();
    let e = format!("{what}: the server answered {status}");
    match status {
        401 | 403 => return PieceError::Dead(e),
        404 | 410 => return PieceError::Gone(e),
        _ => {}
    }
    let after = headers
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Duration::from_secs);
    PieceError::Server(e, after)
}

/// Piece `i` on connection `c`: its key first (asked once for all its pieces: a refused one ends
/// the piece before any of its bytes come), then downloaded under the limits, decrypted, taken by
/// its content, saved whole.
pub(super) async fn fetch_piece(
    run: &Run,
    c: usize,
    i: usize,
    piece: &Piece,
) -> Result<(), PieceError> {
    let key = match &piece.key {
        Some(k) => Some((
            tokio::select! {
                _ = run.cancel.cancelled() => return Err(PieceError::Stopped),
                key = key_of(run, &k.uri) => key?,
            },
            k.iv,
        )),
        None => None,
    };
    let mut resp = tokio::select! {
        _ = run.cancel.cancelled() => return Err(PieceError::Stopped),
        r = ask(run, &piece.url, piece.range, "the piece") => r?,
    };
    // (A part of a compressed file couldn't be undone alone: taken as it comes.)
    let coding = resp.coding().filter(|_| piece.range.is_none());
    let said = resp.size();
    // A part of a file from a server that ignored that and sends it whole: what is before it is
    // thrown away, what is after it never read.
    let cut = piece
        .range
        .filter(|_| resp.status() != StatusCode::PARTIAL_CONTENT);
    let mut skip = cut.map_or(0, |(start, _)| start);
    if skip > MOST_SKIPPED {
        return Err(PieceError::Final(format!(
            "piece {}: the server sends the whole file for each of its parts",
            i + 1
        )));
    }
    let len = cut.map_or(said, |(start, len)| Some(start.saturating_add(len)));
    let mut body = Vec::with_capacity(len.unwrap_or(0).min(RESERVED) as usize);
    run.shared.each.lock().unwrap()[i] = (0, len);
    set_conn(run, c, |v| v.status = ConnStatus::Receiving);
    let started = Instant::now();
    let mut got = 0u64;
    let undo = |got: u64| {
        run.shared.downloaded.fetch_sub(got, Ordering::Relaxed);
        run.shared.each.lock().unwrap()[i] = (0, None);
    };
    while cut.is_none_or(|(_, len)| (body.len() as u64) < len) {
        let chunk = tokio::select! {
            _ = run.cancel.cancelled() => {
                undo(got);
                return Err(PieceError::Stopped);
            }
            c = resp.chunk() => c,
        };
        let chunk = match chunk {
            Ok(Some(c)) => c,
            Ok(None) => break,
            Err(e) => {
                undo(got);
                return Err(PieceError::Network(e));
            }
        };
        let n = chunk.len() as u64;
        let paid = async {
            run.limiter.acquire(n).await;
            if let Some(g) = &run.global {
                g.acquire(n).await;
            }
        };
        tokio::select! {
            _ = run.cancel.cancelled() => {
                undo(got);
                return Err(PieceError::Stopped);
            }
            _ = paid => {}
        }
        let thrown = skip.min(n);
        skip -= thrown;
        body.extend_from_slice(&chunk[thrown as usize..]);
        got += n;
        run.arrived();
        run.shared.downloaded.fetch_add(n, Ordering::Relaxed);
        run.shared.each.lock().unwrap()[i].0 = got;
        let secs = started.elapsed().as_secs_f64().max(0.001);
        set_conn(run, c, |v| {
            v.downloaded += n;
            v.speed = (got as f64 / secs) as u64;
        });
    }
    set_conn(run, c, |v| v.speed = 0);
    let short = || PieceError::Network("the piece came short".into());
    match piece.range {
        // Exactly the part asked for. One that comes as short again is all its server has.
        Some((_, want)) => {
            body.truncate(want as usize);
            if (body.len() as u64) < want && !run.as_before(i, got) {
                undo(got);
                return Err(short());
            }
        }
        None if said.is_some_and(|l| l != got) => {
            undo(got);
            return Err(short());
        }
        None => {}
    }
    let page = |e: String| {
        undo(got);
        Err(PieceError::Page(e))
    };
    let body = match uncoded(body, coding, MOST) {
        Ok(b) => b,
        Err(e) => return page(format!("the piece: {e}")),
    };
    let data = match &key {
        Some((key, iv)) => decrypt(&body, key, iv),
        None => Some(body),
    };
    // Encrypted bytes that don't decrypt may be a page that came in its place.
    let Some(data) = data else {
        return page("the piece can't be decrypted".into());
    };
    let data = match taken(data) {
        Ok(d) => d,
        Err(e) => return page(e),
    };
    // Its server never said how long it is: cut off in the middle of a packet or a box, it came
    // short (as before: that is how the server has it).
    if said.is_none() && piece.range.is_none() && !ends_whole(&data) && !run.as_before(i, got) {
        undo(got);
        return Err(short());
    }
    let file = piece_file(&run.dir, i);
    let part = file.with_extension("part");
    let size = data.len() as u64;
    let written = tokio::task::spawn_blocking(move || {
        std::fs::write(&part, &data).and_then(|_| std::fs::rename(&part, &file))
    })
    .await;
    match written {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            undo(got);
            return Err(PieceError::Final(format!("the piece can't be saved: {e}")));
        }
        Err(_) => {
            undo(got);
            return Err(PieceError::Final("the piece can't be saved".into()));
        }
    }
    // What came over the network counts as it came; the piece as kept (a picture's header off,
    // decrypted) is what the stream's size is made of.
    run.shared.whole_bytes.fetch_add(size, Ordering::Relaxed);
    run.shared.whole.fetch_add(1, Ordering::Relaxed);
    // Whole: nothing more to come of it (a server that gave no length says so now).
    run.shared.each.lock().unwrap()[i] = (got, Some(got));
    run.have.lock().unwrap()[i] = Some(size);
    Ok(())
}
