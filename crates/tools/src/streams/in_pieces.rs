//! A stream in pieces (HLS, DASH): listed, downloaded several at once, joined in order.

use super::*;

/// Why a stream's pieces couldn't be listed.
enum Unlisted {
    /// It is yt-dlp's to download.
    Helper(Helper),
    /// The playlist's address is dead (404, 410).
    Dead(String),
    /// It is refused (401, 403), the way a browser connects too: expired, or not for DDM.
    Refused(String),
    /// The network failed (no connection, one dropped): worth waiting for.
    Network(String),
    /// The server is busy for now (429, 5xx), with its Retry-After: asked again a few times.
    Busy(String, Option<Duration>),
    Failed(String),
}

impl Unlisted {
    fn text(self) -> String {
        match self {
            Unlisted::Dead(e)
            | Unlisted::Refused(e)
            | Unlisted::Network(e)
            | Unlisted::Busy(e, _)
            | Unlisted::Failed(e) => e,
            Unlisted::Helper(h) => h.english(),
        }
    }
}

/// How long the pieces wait for the network ([`crate::pieces::PATIENCE`]; the tests' runs take
/// `MDM_PIECES_PATIENCE_S` seconds instead).
pub(crate) fn patience() -> Duration {
    std::env::var("MDM_PIECES_PATIENCE_S")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map_or(crate::pieces::PATIENCE, Duration::from_secs)
}

/// The pieces of stream `s` (an HLS playlist fetched and read, DASH's as listed). `given`: the
/// playlist as the browser's page read it may be taken (the first listing); a list asked for
/// again (its pieces refused) is always the server's, whose addresses may be fresh.
async fn list_pieces(
    s: &Stream,
    opts: &mdm_engine::Options,
    given: bool,
) -> Result<Vec<crate::pieces::Piece>, Unlisted> {
    use crate::pieces::Unlisted as U;
    let (extra, extra_key) = match &s.kind {
        Kind::Dash(p) => return Ok(p.clone()),
        Kind::Hls { extra, extra_key } => (extra.as_deref(), extra_key.as_deref()),
        Kind::File { .. } => return Err(Unlisted::Failed("not a stream in pieces".into())),
    };
    let failed = |e: String| Unlisted::Failed(format!("the playlist: {e}"));
    let listed = |text: &str, base: &Url| {
        crate::pieces::hls(text, base, extra, extra_key).map_err(|e| match e {
            U::Live => Unlisted::Helper(Helper::Live),
            U::Protected(_) => Unlisted::Helper(Helper::Protected),
            U::NoPieces => Unlisted::Failed("the playlist lists no pieces".into()),
        })
    };
    // As the browser's page read it, when it came with the stream (a playlist its server
    // answers once).
    if let Some((base, text)) = crate::direct::given_text(&s.url).filter(|_| given) {
        return listed(&text, &base);
    }
    let client = mdm_engine::http_client(opts, &s.url).map_err(|e| failed(e.to_string()))?;
    let mut headers = header_map(&s.headers);
    // What the player's request for the stream carried besides, to that request's origin.
    for h in s.browser.as_ref().map_or(&[][..], |b| b.sent_for(&s.url)) {
        if let (Ok(n), Ok(v)) = (
            reqwest::header::HeaderName::from_bytes(h.name.as_bytes()),
            reqwest::header::HeaderValue::from_str(&h.value),
        ) {
            headers.insert(n, v);
        }
    }
    // The person's own cookies for it (Options → Sites Logins), after the browser's.
    if let Some(jar) = &opts.cookies {
        jar.attach(&mut headers, &s.url);
    }
    let network = |e: String| Unlisted::Network(format!("the playlist: {e}"));
    let resp = crate::pieces::get(&client, opts, &s.url, headers)
        .await
        .map_err(network)?;
    let status = resp.status().as_u16();
    let said = format!("the playlist: the server answered {status}");
    match status {
        401 | 403 => return Err(Unlisted::Refused(said)),
        404 | 410 => return Err(Unlisted::Dead(said)),
        _ => {}
    }
    if status == 429 || resp.status().is_server_error() {
        let after = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map(Duration::from_secs);
        return Err(Unlisted::Busy(said, after));
    }
    if !resp.status().is_success() {
        return Err(failed(format!("the server answered {status}")));
    }
    // Its pieces' addresses are taken from where it ended up, as hlsnative takes them.
    let base = resp.url().clone();
    let text = match resp.all(crate::direct::MAX_TEXT).await {
        Ok(t) => t,
        Err(crate::pieces::Unread::Network(e)) => return Err(network(e)),
        Err(crate::pieces::Unread::TooBig) => return Err(failed("too big for one".into())),
        Err(crate::pieces::Unread::Coded(e)) => return Err(failed(e)),
    };
    listed(&String::from_utf8_lossy(&text), &base)
}

/// [`list_pieces`], tried again while the network is down (up to [`patience`]), or while its
/// server is busy (as many times as a piece would be, after its Retry-After), or until `stop`.
fn list_waiting(
    s: &Stream,
    engine: &Engine,
    report: &dyn Report,
    label: &str,
) -> Result<Vec<crate::pieces::Piece>, Unlisted> {
    let began = std::time::Instant::now();
    let (mut failures, mut busy) = (0u32, 0u32);
    let backoff = |n: u32| {
        (engine.opts.retry_delay * 2u32.saturating_pow(n.clamp(1, 10) - 1))
            .min(crate::pieces::MAX_WAIT)
    };
    loop {
        let wait = match engine.handle.block_on(list_pieces(s, &engine.opts, true)) {
            Err(Unlisted::Network(e)) if began.elapsed() < patience() => {
                failures += 1;
                if failures == 1 {
                    report.note(format!("{label}{e}; waiting for the network to come back"));
                }
                backoff(failures)
            }
            Err(Unlisted::Busy(e, after)) if busy < engine.opts.max_retries => {
                busy += 1;
                report.note(format!("{label}{e}; asking again"));
                after
                    .unwrap_or_else(|| backoff(busy))
                    .min(Duration::from_secs(300))
            }
            Err(Unlisted::Busy(e, _)) => return Err(Unlisted::Failed(e)),
            other => return other,
        };
        let end = std::time::Instant::now() + wait;
        while std::time::Instant::now() < end {
            if report.stopped() {
                return Err(Unlisted::Failed("stopped".into()));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Stream `i` of `plan`, in pieces: listed (the list its pieces on disk came from when there is
/// one, else the playlist read), downloaded several at once into its pieces' folder (a stop keeps
/// the pieces whole), joined into its file. A refused piece has the list asked for again: the
/// playlist read again first, and when that gives no new addresses, the stream asked for again
/// (`relink`: yt-dlp, or DDM's own reading of the stream).
pub(super) fn fetch_pieces(
    plan: &Plan,
    i: usize,
    known: &mut [Option<u64>],
    engine: &Engine,
    relink: &Relink,
    current: &Current,
    report: &dyn Report,
) -> Fetched {
    let s = &plan.streams[i];
    let label = plan.label(i);
    let relink_list = {
        let (relink, id, opts) = (relink.clone(), s.format_id.clone(), engine.opts.clone());
        let handle = engine.handle.clone();
        move || -> Result<Vec<crate::pieces::Piece>, Unlisted> {
            let f = relink(&id).map_err(Unlisted::Failed)?;
            let s = stream_of(&f)
                .ok_or_else(|| Unlisted::Failed(format!("no address for format {id}")))?;
            if let Some(wait) = left(s.available_at) {
                std::thread::sleep(wait);
            }
            handle.block_on(list_pieces(&s, &opts, false))
        }
    };
    // The list the pieces on disk came from: taken as it is (the pieces' module reads it).
    let list = match crate::pieces::saved_for(&s.path) {
        Some(saved) => saved.pieces,
        None => match list_waiting(s, engine, report, &label) {
            Ok(l) => l,
            Err(Unlisted::Helper(why)) => return Fetched::Helper(why),
            _ if report.stopped() => return Fetched::Stopped,
            // The playlist's address died before a piece came: the stream asked for again.
            Err(Unlisted::Dead(e) | Unlisted::Refused(e)) => {
                report.note(format!("{label}{e}; asking for the stream again"));
                match relink_list() {
                    Ok(l) => l,
                    // A new address refused as well: it is DDM that is refused.
                    Err(Unlisted::Refused(e)) => {
                        report.note(format!("{label}{e}"));
                        return Fetched::Helper(Helper::Refused);
                    }
                    Err(e) => {
                        return Fetched::Failed(format!(
                            "the stream's addresses expired: {}",
                            e.text()
                        ));
                    }
                }
            }
            Err(Unlisted::Network(e)) => {
                return Fetched::Failed(format!(
                    "{e} (no network for {} minutes)",
                    patience().as_secs() / 60
                ));
            }
            Err(Unlisted::Busy(e, _) | Unlisted::Failed(e)) => return Fetched::Failed(e),
        },
    };
    // A kept stream whose pieces aren't listed yet (a DASH stream not begun): asked for again.
    let list = if list.is_empty() {
        match relink_list() {
            Ok(l) => l,
            Err(e) => {
                return Fetched::Failed(format!("the stream's addresses expired: {}", e.text()));
            }
        }
    } else {
        list
    };
    let n = list.len();
    let relist: crate::pieces::Relist = {
        let (opts, handle) = (engine.opts.clone(), engine.handle.clone());
        let stream = s.clone();
        let last = Mutex::new(list.clone());
        Arc::new(move || {
            // The playlist again: its pieces' addresses may be fresh (a signed playlist that
            // lives longer than its pieces').
            if matches!(stream.kind, Kind::Hls { .. })
                && let Ok(new) = handle.block_on(list_pieces(&stream, &opts, false))
            {
                let mut last = last.lock().unwrap();
                if *last != new {
                    *last = new.clone();
                    return Ok(new);
                }
            }
            let new = relink_list().map_err(Unlisted::text)?;
            *last.lock().unwrap() = new.clone();
            Ok(new)
        })
    };
    // A refused key's first try: the playlist read again from its server as it is (a key server
    // that answers only after its playlist was read, or once for each read).
    let reread: Option<crate::pieces::Relist> = matches!(s.kind, Kind::Hls { .. }).then(|| {
        let (opts, handle) = (engine.opts.clone(), engine.handle.clone());
        let stream = s.clone();
        Arc::new(move || {
            handle
                .block_on(list_pieces(&stream, &opts, false))
                .map_err(Unlisted::text)
        }) as crate::pieces::Relist
    });
    let token = CancellationToken::new();
    *current.pieces.lock().unwrap() = Some(token.clone());
    current.busy.store(true, Ordering::Release);
    let shared = Arc::new(crate::pieces::Shared::default());
    let task = engine
        .handle
        .spawn(crate::pieces::download(crate::pieces::Job {
            pieces: list,
            path: s.path.clone(),
            headers: header_map(&s.headers),
            cookie_host: s.url.host_str().map(str::to_owned),
            browser: s.browser.clone(),
            opts: engine.opts.clone(),
            limiter: current.limiter.clone(),
            cancel: token.clone(),
            shared: shared.clone(),
            relist,
            reread,
            source: matches!(s.kind, Kind::Hls { .. }).then(|| s.url.clone()),
            patience: patience(),
            batch: crate::pieces::BATCH,
        }));
    let mut cancelled = false;
    while !task.is_finished() {
        for note in shared.take_notes() {
            report.note(format!("{label}{note}"));
        }
        known[i] = shared.total(n, s.size);
        let sizes = sizes(plan, known);
        let before: u64 = sizes[..i].iter().map(|s| s.unwrap_or(0)).sum();
        let total = sizes.iter().copied().sum::<Option<u64>>();
        let connections = shared.connections();
        let speed: u64 = connections.iter().map(|c| c.speed).sum();
        let here = shared.segments(known[i].unwrap_or(0));
        report.progress(
            before + shared.downloaded(),
            total,
            sizes_exact(plan, known, Some(i)),
            speed as f64,
            View {
                segments: segments(&sizes, i, &here),
                connections,
                server: None,
            },
        );
        if report.stopped() && !cancelled {
            cancelled = true;
            token.cancel();
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let ended = engine.handle.block_on(task);
    for note in shared.take_notes() {
        report.note(format!("{label}{note}"));
    }
    *current.pieces.lock().unwrap() = None;
    current.busy.store(false, Ordering::Release);
    use crate::pieces::Ended as E;
    match ended {
        Ok(E::Done(size)) => {
            known[i] = Some(size);
            if let Some(ms) = shared.missing() {
                report.missing(ms);
            }
            report.note(format!(
                "{label}{n} pieces joined into {}",
                s.path.display()
            ));
            Fetched::Done
        }
        Ok(E::Stopped) => Fetched::Stopped,
        Ok(E::Failed(e)) => Fetched::Failed(e),
        Ok(E::Network(e)) => Fetched::Failed(e),
        Ok(E::Gone(e)) => Fetched::Failed(format!("the stream's addresses expired: {e}")),
        Ok(E::KeyRefused(_)) => Fetched::Helper(Helper::KeyRefused),
        Ok(E::Refused(e)) => {
            report.note(format!("{label}{e}"));
            Fetched::Helper(Helper::Refused)
        }
        Err(_) => Fetched::Failed("the pieces stopped on an internal error".into()),
    }
}
