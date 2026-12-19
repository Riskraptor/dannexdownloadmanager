//! One connection's work (`worker`): its requests for a segment, what it receives and writes at its
//! offset, the speed limit, stalls and shedding, and the writes and reads at a file's offset.

use super::*;

/// Bytes buffered per connection before claiming and writing them.
pub(super) const BATCH: usize = 256 * 1024;

/// Received bytes are written at least this often, so a slow connection shows progress and a
/// pause keeps what arrived.
pub(super) const FLUSH_EVERY: Duration = Duration::from_secs(1);

/// Shedding a slow connection (`Options::shed_slow`): after `SHED_GRACE` on a response, a
/// connection under 1/`SHED_RATIO` of what those beside it get (`should_shed`), with more than
/// `SHED_LEFT` of work left at its own pace, reconnects. A slow TCP path (or a slow server
/// slot) rarely survives a new request, and otherwise every free connection can end up stuck
/// on one (measured: 14 s instead of ~2 s for 32 MiB when every third request was slow).
pub(super) const SHED_GRACE: Duration = Duration::from_secs(2);

pub(super) const SHED_RATIO: u64 = 4;

pub(super) const SHED_LEFT: Duration = Duration::from_secs(2);

/// A stalled connection (`stalled`): silent this long (or four times the quickest range
/// answer, when that is longer) while the download's other connections still receive. It
/// reconnects then instead of waiting out `Options::read_timeout` (12 s) with its part.
pub(super) const STALL_AFTER: Duration = Duration::from_secs(3);

/// How often a connection waiting for data looks whether it is stalled.
pub(super) const STALL_TICK: Duration = Duration::from_millis(500);

/// The line still works: the download's other connections got this many bytes after the silent
/// one's last (more than a line that stops for all of them leaves in flight).
pub(super) const OTHERS_GOT: u64 = 1 << 20;

/// A download starts with one connection per this many bytes (at most `max_connections`).
pub(super) const INITIAL_PIECE: u64 = 64 * 1024;

/// A file up to this size starts on its first connection alone, and the others open once its
/// pace says they would bring something (`ramp`): a new connection costs its time to first byte,
/// in which the first one may already have finished. A bigger file opens them all at once: its
/// connections have long enough to pay for their start, and waiting to look only delays them.
pub(super) const RAMP_SIZE: u64 = 16 << 20;

/// When the first connection's pace is first known (`Ramp`): half its time to first byte, within
/// these bounds, measured over its second half (a short look underestimates the pace, which only
/// opens more connections).
pub(super) const RAMP_LOOK_MIN: Duration = Duration::from_millis(50);

pub(super) const RAMP_LOOK_MAX: Duration = Duration::from_millis(400);

/// A pending connection is taken over after this many first-byte times of the probe (and never
/// sooner than PREEMPT_MIN).
pub(super) const PREEMPT_TTFB: u32 = 2;

pub(super) const PREEMPT_MIN: Duration = Duration::from_millis(20);

/// How one answer's body ended in [`receive`].
pub(super) enum Received {
    /// The segment is complete, at this end.
    Complete(u64),
    /// Another connection took the segment over.
    Lost,
    /// All of a capped request (`request_cap`) came, up to here; the segment goes on.
    More(u64),
}

/// One connection: take an assignment, fetch it, repeat until there is nothing left to do.
pub(super) async fn worker(
    ctx: Arc<Ctx>,
    id: WorkerId,
    mut first: Option<Body>,
) -> Result<(), Error> {
    let mut after = None;
    let mut failures = 0u32;
    // Bytes this connection had received at its last failure: progress since resets the budget.
    let mut at_last_failure = 0u64;
    // Its last failure was a refusal (503, 429, a refused connect), with nothing received since.
    let mut refused_last = false;
    // The server turned it away while DDM's other downloads hold its connections.
    let mut turn = Turn::default();
    loop {
        if ctx.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        // Fewer connections are wanted since (`Download::set_connections`).
        if ctx.leaves(id) {
            ctx.shared.conn(id, |c| c.status = ConnStatus::Finished);
            return Ok(());
        }
        // The server this part comes from (`Sources::pick`): the main address for the first
        // answer; with several, whichever brings the most. None: every one is full.
        let Some(picked) = ctx.sources.pick(id, first.is_some()) else {
            ctx.shared.conn(id, |c| c.status = ConnStatus::Finished);
            return Ok(());
        };
        // Its part: inside what the server holds when it holds only parts of the file
        // (another DDM still downloading it, `take_work`).
        let at = after.take();
        let (picked, a) = match take_work(&ctx, id, picked, at) {
            Work::Go(picked, a) => (picked, a),
            Work::Wait => {
                after = at;
                cancellable(&ctx.cancel, async {
                    tokio::time::sleep(PARTS_WAIT).await;
                    Ok(())
                })
                .await?;
                continue;
            }
            Work::Done => {
                // Over several networks: the last parts of a slow one, fetched too (`race`).
                if race(&ctx, id).await? {
                    continue;
                }
                ctx.shared.conn(id, |c| c.status = ConnStatus::Finished);
                return Ok(());
            }
        };
        ctx.shared.conn(id, |c| {
            c.status = ConnStatus::Connecting;
            c.speed = 0;
        });
        let target = picked.target(&ctx);

        // The server ignores ranges: only the probe's plain GET can bring data. While it
        // still streams it takes this segment over as it gets there; once it has stopped,
        // the download starts over on one connection.
        if first.is_none() && ctx.ranges.load(Ordering::SeqCst) == RANGES_NO {
            ctx.shared.with_planner(|p| p.release(id));
            return if ctx.shared.with_planner(|p| p.holds(0)) {
                ctx.shared.conn(id, |c| c.status = ConnStatus::Finished);
                Ok(())
            } else {
                Err(Error::NoRanges)
            };
        }
        let whole = first.is_some();
        // Re-fetch the last few bytes already on disk and compare them before going on.
        let overlap = if first.is_some() {
            0
        } else {
            a.written.min(ctx.opts.verify_overlap)
        };
        let result = match first.take() {
            Some(body) if a.from == 0 => {
                let to = request_end(&ctx, id, 0).unwrap_or(a.to);
                receive_all(&ctx, id, &picked, &target, Some(body), 0, to, 0, whole).await
            }
            Some(_) => Err(Error::BadRange(
                "probe segment no longer starts at 0".into(),
            )),
            None => {
                let to = request_end(&ctx, id, a.from).unwrap_or(a.to);
                let overlap = if picked.mirror().is_some() {
                    0
                } else {
                    overlap
                };
                receive_all(&ctx, id, &picked, &target, None, a.from, to, overlap, false).await
            }
        };
        match result {
            Ok(Some(end)) => {
                failures = 0;
                refused_last = false;
                turn = Turn::default();
                after = Some(end);
            }
            Ok(None) => {
                // Preempted (another connection took the segment over): ask again.
                ctx.shared.with_planner(|p| p.release(id));
            }
            Err(Error::NoRanges) => {
                // The server ignores ranges: connection 0 (the probe) keeps the whole file if it
                // can, every other connection stops. If it can't have it all at once (it was
                // split), it still takes each segment over as it reaches it, while it streams.
                ctx.shared.with_planner(|p| p.release(id));
                return if ctx.shared.with_planner(|p| p.make_single(0) || p.holds(0)) {
                    ctx.shared.conn(id, |c| c.status = ConnStatus::Finished);
                    Ok(())
                } else {
                    Err(Error::NoRanges)
                };
            }
            Err(e) => {
                ctx.shared.with_planner(|p| p.release(id));
                if e.is_fatal() {
                    return Err(e);
                }
                // Another server failed this part, or the main one turned an extra connection
                // away while others are in: the next server at once (`another_server`).
                if another_server(&ctx, id, &picked, &e) {
                    continue;
                }
                // Shed: reconnect at once for the rest of the segment (not a failure), on a new
                // connection (`Lanes::renew`: over HTTP/2 the lane's would carry the next request).
                if matches!(e, Error::SlowConnection) {
                    ctx.renew(id);
                    continue;
                }
                // A mirror left out (`Ctx::drop_mirror` said why): the next source, at once.
                if matches!(e, Error::MirrorDropped) {
                    continue;
                }
                // Given up for another download (`Ctx::gives_way`): back once there is room.
                if matches!(e, Error::GaveWay) {
                    if ctx.leaves(id) {
                        continue; // it ends there
                    }
                    let host = picked.src.host(&ctx);
                    let cap = ctx.host_limits().others(&host, 0);
                    ctx.shared
                        .conn(id, |c| c.status = ConnStatus::Retired { host, cap });
                    return Ok(());
                }
                // Over several networks, what a failure says (of the server, of this network) and
                // when it is tried again is their supervisor's to judge (`nets::supervise`).
                if ctx.net.is_some() {
                    if e.link_dead()
                        && !matches!(e, Error::LinkExpired)
                        && failures < ctx.opts.max_retries
                        && ctx.refresh_target(target.generation).await
                    {
                        failures += 1;
                        continue;
                    }
                    ctx.shared
                        .conn(id, |c| c.status = ConnStatus::Retrying(e.clone()));
                    return Err(e);
                }
                let (working, receiving) = ctx
                    .shared
                    .with_planner(|p| (p.active_workers(), p.receiving_workers()));
                let others = working > 0;
                let mut received = 0;
                ctx.shared.conn(id, |c| received = c.downloaded);
                let waits = (&ctx.opts, &*ctx.shared, &ctx.cancel);
                if !others && turn.wait(waits, id, &picked.src.host(&ctx), &e).await? {
                    continue;
                }
                // A refusal retried (a 503, not a 403) counts as the host's limit only when its
                // retry, sent at once, is refused too: a limit still holds then, while a server
                // that turns a request away now and then (busy for a moment) takes the retry.
                // Counted at the first one, a flaky server taught a cap below what it allows and
                // the download went on with fewer connections (flaky-50m, 2026-12-05: 2-3
                // connections of 8, and 7-10 s instead of 2 s, in 2 runs of 12).
                let refused_again =
                    e.refused() && (e.link_dead() || (refused_last && received == at_last_failure));
                refused_last = e.refused() && !e.link_dead();
                // A site that checks for browsers (#668) is taken at its first word.
                let turned_away = ctx.browser.is_some() && (e.refused() || e.link_dead());
                // An extra connection refused while others work: the host's connection limit.
                // Once learned (twice seen), this connection retires instead of retrying — if the
                // others fill the cap. Below it the server most likely still counts a connection
                // of ours that just closed (a shed or a split reconnects at once): retry as usual
                // (benchmark 2026-10-29: retiring here left 50 MiB on one connection for 12 s).
                // Only while others are receiving data (`HostLimits::refused`): with none, the
                // whole server or the network is gone (#4: a server restarting refused every
                // connection, and taught a cap of 1 the download then resumed with).
                if (refused_again || turned_away) && others && receiving > 0 {
                    let host = ctx.host();
                    let limits = ctx.host_limits();
                    // The server counts the other downloads' connections too.
                    let all = limits.held(&host).max(receiving as u32);
                    if turned_away {
                        limits.refused(&host, all);
                    }
                    if let Some(cap) = limits.refused(&host, all)
                        && working as u32 + limits.others(&host, ctx.shared.number()) >= cap
                    {
                        ctx.shared.event(format!(
                            "Connection {}: {host} allows {cap} connection(s) (learned)",
                            id + 1
                        ));
                        ctx.shared
                            .conn(id, |c| c.status = ConnStatus::Retired { host, cap });
                        return Ok(());
                    }
                }
                // A dead or forbidden link is not retried. While other connections work it
                // means this extra one is refused (a per-client connection limit): retire it.
                if e.link_dead() {
                    // A redirected address that expired (signed CDN links): go where the
                    // original address leads now, if that is still this file.
                    if !matches!(e, Error::LinkExpired)
                        && ctx.refresh_target(target.generation).await
                    {
                        // Counted, and waited as a retry is: a one-time link the refresh's own
                        // check used up is refused again at once, and refreshed again, without
                        // end otherwise (each one a request to the site).
                        if received > at_last_failure {
                            failures = 0;
                        }
                        at_last_failure = received;
                        failures += 1;
                        if failures <= ctx.opts.max_retries {
                            ctx.shared.conn(id, |c| c.status = ConnStatus::Connecting);
                            if let Some(delay) = retry_wait(&ctx.opts, failures, &e) {
                                cancellable(&ctx.cancel, async {
                                    tokio::time::sleep(delay).await;
                                    Ok(())
                                })
                                .await?;
                            }
                            continue;
                        }
                    }
                    let e = match e {
                        Error::Status(_) if ctx.origin.is_some() => Error::LinkExpired,
                        e => e,
                    };
                    ctx.shared
                        .conn(id, |c| c.status = ConnStatus::Failed(e.clone()));
                    return if others { Ok(()) } else { Err(e) };
                }
                if received > at_last_failure {
                    failures = 0;
                }
                at_last_failure = received;
                failures += 1;
                if failures > ctx.opts.max_retries {
                    let others = ctx.shared.with_planner(|p| p.active_workers()) > 0;
                    ctx.shared
                        .conn(id, |c| c.status = ConnStatus::Failed(e.clone()));
                    return if others { Ok(()) } else { Err(e) };
                }
                ctx.shared
                    .event(format!("Connection {}: {e}; retrying", id + 1));
                ctx.shared
                    .conn(id, |c| c.status = ConnStatus::Retrying(e.clone()));
                if let Some(delay) = retry_wait(&ctx.opts, failures, &e) {
                    cancellable(&ctx.cancel, async {
                        tokio::time::sleep(delay).await;
                        Ok(())
                    })
                    .await?;
                }
            }
        }
    }
}

/// `Range: bytes=<from>-<from + len - 1>`.
pub(super) fn range_value(from: u64, len: u64) -> HeaderValue {
    HeaderValue::from_str(&format!("bytes={from}-{}", from + len - 1)).expect("ascii")
}

/// Where connection `id`'s next request starting at `from` ends: its segment's end, or sooner
/// under `request_cap` (HTTP). None: the segment is no longer its own.
pub(super) fn request_end(ctx: &Ctx, id: WorkerId, from: u64) -> Option<u64> {
    let end = from + ctx.shared.with_planner(|p| p.room(id, from))?;
    Some(match ctx.opts.cap().filter(|_| ctx.ftp.is_none()) {
        Some(cap) => end.min(from.saturating_add(cap)),
        None => end,
    })
}

/// Connection `id`'s part from `from`: `body` (the first answer) or a request for `[from, to)`;
/// then, under `request_cap`, one request after another on the same connection until its
/// segment is complete. As [`receive`]: the segment's end, or None when it was taken over.
#[allow(clippy::too_many_arguments)]
pub(super) async fn receive_all(
    ctx: &Ctx,
    id: WorkerId,
    picked: &Picked,
    target: &Target,
    body: Option<Body>,
    from: u64,
    to: u64,
    overlap: u64,
    whole: bool,
) -> Result<Option<u64>, Error> {
    let (mut from, mut to, mut overlap, mut whole) = (from, to, overlap, whole);
    let mut body = body;
    loop {
        let b = match body.take() {
            Some(b) => b,
            None => {
                // Another server's bytes are checked by the file's hash or the main server's
                // samples, not against the disk (`overlap` 0): its copy is its own.
                let mirror = picked.mirror();
                // The bytes re-read to check the resume (`overlap`) count in the cap too.
                if let Some(cap) = ctx.opts.cap().filter(|c| overlap < *c && ctx.ftp.is_none()) {
                    to = to.min(from - overlap + cap);
                }
                request(ctx, id, target, mirror, from - overlap, to).await?
            }
        };
        match receive(ctx, id, &picked.src, b, from, to, overlap, whole).await? {
            Received::Complete(end) => return Ok(Some(end)),
            Received::Lost => return Ok(None),
            // The capped request came whole, its segment goes on: the next piece of it.
            Received::More(pos) => {
                let Some(end) = request_end(ctx, id, pos) else {
                    return Ok(None);
                };
                (from, to, overlap, whole) = (pos, end, 0, false);
            }
        }
    }
}

/// `GET` bytes `[from, to)` of `target` on connection `id` (`mirror`: another server, None the
/// main address, asked on the connection's own client, `Lanes`); checks the server returned
/// exactly that range of the same file. FTP: `REST from` and `RETR`.
pub(super) async fn request(
    ctx: &Ctx,
    id: WorkerId,
    target: &Target,
    mirror: Option<&Source>,
    from: u64,
    to: u64,
) -> Result<Body, Error> {
    if let Some(src) = mirror {
        return mirror_request(ctx, id, src, from, to).await;
    }
    if let Some(site) = &ctx.ftp {
        return match cancellable(&ctx.cancel, site.open_at(from, Some(ctx.size))).await {
            Ok(t) => {
                if from > 0 {
                    ctx.learn_ranges(true);
                }
                Ok(Body::Ftp(t))
            }
            // REST refused ("not implemented", "syntax error") where it wasn't known to work.
            Err(Error::FtpReply {
                code: 500 | 501 | 502 | 504,
                ..
            }) if from > 0 && ctx.ranges.load(Ordering::SeqCst) != RANGES_YES => {
                ctx.learn_ranges(false);
                Err(Error::NoRanges)
            }
            Err(e) => Err(e),
        };
    }
    // Asked again when the answer came from another of the site's copies of the file, once that
    // copy is proven (`copies`).
    for _ in 0..COPIES_IN_A_ROW {
        if let Some(body) = part_of(ctx, id, target, from, to).await? {
            return Ok(body);
        }
    }
    Err(Error::RangesUnavailable)
}

/// How many of a site's copies one connection meets and compares before it waits a little, as
/// after any failure.
const COPIES_IN_A_ROW: usize = 4;

/// One try of [`request`] at the main address over HTTP. None: the answer came from another of the
/// site's copies of the file, now known to be the same; asked again, its bytes may be used.
async fn part_of(
    ctx: &Ctx,
    id: WorkerId,
    target: &Target,
    from: u64,
    to: u64,
) -> Result<Option<Body>, Error> {
    let if_range = ctx
        .validators
        .lock()
        .unwrap()
        .if_range(target.url.host_str())
        .and_then(|v| HeaderValue::from_str(v).ok());
    let (head, body) = ask(ctx, id, target, from, to, if_range.as_ref()).await?;
    if head.status.is_success() && !ctx.web_page_ok && is_web_page(&head.headers) {
        return Err(Error::GotWebPage);
    }
    match head.status {
        StatusCode::PARTIAL_CONTENT => {
            ctx.learn_ranges(true);
            ctx.shared.partial_seen.store(true, Ordering::Relaxed);
            ctx.range_answered.notify_one();
            // Several copies: no `If-Range` went (it names one), this one is told by its own word.
            let theirs = tag_of(&head.headers);
            let known = {
                let v = ctx.validators.lock().unwrap();
                v.copies.is_empty() || v.knows(&theirs)
            };
            if !known {
                drop(body);
                prove(ctx, id, target, theirs).await?;
                return Ok(None);
            }
        }
        // The same file under another ETag (each CDN node has its own): go on with the date.
        StatusCode::OK if per_node_etag(ctx, if_range.as_ref(), &head) => {
            return Err(Error::RangesUnavailable);
        }
        // A full body for a ranged request. Either this answer just lacks the range (always so from
        // a server without ranges), or `If-Range` failed: the file changed, or it is another of the
        // site's copies of it, whose bytes are compared.
        StatusCode::OK => {
            let ranges = ctx.ranges.load(Ordering::SeqCst) == RANGES_YES;
            if ranges || ctx.advertised {
                let differs = {
                    let v = ctx.validators.lock().unwrap();
                    differs(
                        &v,
                        if_range.is_some() || !v.copies.is_empty(),
                        ctx.size,
                        &head,
                    )
                };
                drop(body);
                match differs {
                    Differs::Tag => {
                        prove(ctx, id, target, tag_of(&head.headers)).await?;
                        return Ok(None);
                    }
                    Differs::Length => return Err(Error::FileChanged),
                    Differs::No if ranges && !same_file(ctx, &head) => {
                        return Err(Error::FileChanged);
                    }
                    Differs::No => {}
                }
            }
            return Err(whole_for_a_part(ctx));
        }
        s if s == StatusCode::TOO_MANY_REQUESTS || s == StatusCode::SERVICE_UNAVAILABLE => {
            return Err(Error::Throttled(s, retry_after(&head.headers)));
        }
        s => return Err(Error::Status(s)),
    }
    let (start, _, total) = parse_content_range(&head.headers)?;
    if start != from || total.is_some_and(|t| t != ctx.size) {
        return Err(Error::BadRange(format!(
            "asked {from}-{}, got {start}..",
            to - 1
        )));
    }
    Ok(Some(body))
}

/// The answer of the main address, over HTTP, to a request for `[from, to)`: on the connection's own
/// client (`Lanes`, or its network's: `Ctx::send`), or the browser-like one.
pub(super) async fn ask(
    ctx: &Ctx,
    id: WorkerId,
    target: &Target,
    from: u64,
    to: u64,
    if_range: Option<&HeaderValue>,
) -> Result<(Head, Body), Error> {
    let range = format!("bytes={from}-{}", to - 1);
    // The browser-like connection's own (#668): its redirects followed as `get` does.
    if let Some(b) = &ctx.browser {
        let mut headers = target.headers.clone();
        headers.insert(header::RANGE, HeaderValue::from_str(&range).expect("ascii"));
        if let Some(v) = if_range {
            headers.insert(header::IF_RANGE, v.clone());
        }
        let (head, body, _) = b
            .get(id, target.url.clone(), headers, true, &ctx.cancel)
            .await?;
        return Ok((head, body));
    }
    let client = match &ctx.net {
        None => {
            ctx.lanes.at_least(ctx.connections());
            ctx.lanes.client(id)
        }
        Some(_) => ctx.lanes.single.clone(),
    };
    let mut req = build(
        &client,
        target.url.clone(),
        target.post.as_ref(),
        &target.headers,
        ctx.opts.site_agent(),
    )
    .header(header::RANGE, range);
    if let Some(v) = if_range {
        req = req.header(header::IF_RANGE, v);
    }
    let asked = std::time::Instant::now();
    // A lane's client has no read timeout (`Lanes`): the answer gets as long as one would.
    let wait = ctx.opts.read_timeout;
    let resp = cancellable(&ctx.cancel, async {
        match tokio::time::timeout(wait, ctx.send(id, req)).await {
            Ok(sent) => sent,
            Err(_) => Err(silent_error()),
        }
    })
    .await?;
    if resp.status() == StatusCode::PARTIAL_CONTENT {
        ctx.range_ttfb()
            .fetch_min(asked.elapsed().as_millis() as u64, Ordering::Relaxed);
    }
    Ok((Head::of(&resp), Body::Http(resp)))
}

pub(super) fn header_str(h: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    h.get(name).and_then(|v| v.to_str().ok())
}

/// Stream a response into the file at `from`. `Some(end)` when the segment is complete,
/// `None` when the segment was taken over by another connection.
///
/// Every chunk is claimed from the planner as soon as it arrives (not when the buffer is
/// flushed), so a split can never fall inside data this connection has already received.
#[allow(clippy::too_many_arguments)]
pub(super) async fn receive(
    ctx: &Ctx,
    id: WorkerId,
    src: &Source,
    mut body: Body,
    from: u64,
    to: u64,
    mut verify: u64,
    whole: bool,
) -> Result<Received, Error> {
    ctx.shared.conn(id, |c| c.status = ConnStatus::Receiving);
    // Where this answer ends: it reads on past its segment's end, as far as that, into the next
    // segments nothing has arrived for yet (`Planner::absorb_next`). A plain GET (`whole`) runs
    // to the end of the file; a range answer to the end it was asked for, though a split has
    // shortened its segment since.
    let runs_to = body
        .len()
        .map_or(if whole { ctx.size } else { to }, |n| from - verify + n);
    // Written and committed up to `pos`; `buf` holds claimed bytes not yet written.
    let mut pos = from;
    let mut buf = Waiting::new(&ctx.shared);
    let mut flushed_at = std::time::Instant::now();
    // The first answer may have waited to be read while the download's window was open.
    let mut meter = Meter::new(whole);
    let _among_the_others = Receiving(ctx, id);
    let _of_its_host = ctx.hold(src);
    // When this connection last got a byte (or came back from the disk): a stall's clock; and
    // what the whole download had received then (`Shared::got`).
    let mut heard = flushed_at;
    let mut got_then = ctx.got().load(Ordering::Relaxed);
    let watchdog = tokio::time::sleep(STALL_TICK);
    tokio::pin!(watchdog);
    loop {
        let next = {
            let chunk = body.chunk();
            tokio::pin!(chunk);
            loop {
                tokio::select! {
                    _ = ctx.cancel.cancelled() => {
                        return stopped(ctx, id, pos, buf).await;
                    }
                    n = &mut chunk => break n,
                    () = &mut watchdog => {
                        watchdog.as_mut().reset(tokio::time::Instant::now() + STALL_TICK);
                        let silent = heard.elapsed();
                        // What arrived is written though nothing follows: a silent server's last
                        // bytes would otherwise wait here and keep the file from being whole, its
                        // part's rest fetched by another connection meanwhile (`race`).
                        if silent >= STALL_TICK
                            && buf.len() > 0
                            && !ctx.shared.flushing.load(Ordering::Acquire)
                            && let Some(end) = flush(ctx, id, &mut pos, &mut buf).await?
                        {
                            return Ok(Received::Complete(end));
                        }
                        if ctx.leaves(id) {
                            flush(ctx, id, &mut pos, &mut buf).await?;
                            return Err(Error::GaveWay);
                        }
                        // The read timeout, the waits for the disk left out (`Lanes`).
                        if silent >= ctx.opts.read_timeout && ctx.timed_here() {
                            flush(ctx, id, &mut pos, &mut buf).await?;
                            return Err(silent_error());
                        }
                        if stalled(ctx, id, silent, got_then, pos + buf.len() > from) {
                            flush(ctx, id, &mut pos, &mut buf).await?;
                            ctx.shared.event(format!(
                                "Connection {}: no data for {:.1} s while the others went on; \
                                 reconnecting",
                                id + 1,
                                silent.as_secs_f64()
                            ));
                            return Err(Error::SlowConnection);
                        }
                    }
                }
            }
        };
        if let Ok(Some(chunk)) = &next {
            heard = std::time::Instant::now();
            got_then = ctx.got_more(chunk.len() as u64);
        }
        let (ended, err) = match next {
            Ok(Some(mut chunk)) => {
                // The response starts `verify` bytes before `from`: they must equal the disk.
                if verify > 0 {
                    let k = verify.min(chunk.len() as u64);
                    let (file, at) = (ctx.file.clone(), from - verify);
                    let disk = tokio::task::spawn_blocking(move || read_at(&file, at, k as usize))
                        .await
                        .expect("reader panicked")?;
                    if disk[..] != chunk[..k as usize] {
                        return Err(Error::FileChanged);
                    }
                    verify -= k;
                    chunk = chunk.slice(k as usize..);
                    if chunk.is_empty() {
                        continue;
                    }
                }
                let want = chunk.len() as u64;
                // Pay first: the wait is when other connections may split this segment, and
                // the claim below then grants only what still belongs to it. Stop ends the
                // wait (under a low limit it is seconds long; Stop used to wait it out). Bytes
                // from another computer's DDM on the home network don't count: a speed limit
                // leaves room on the internet line, which they never cross.
                let free = src.peer;
                let paid = async {
                    if free {
                        return;
                    }
                    ctx.shared.limiter.acquire(want).await;
                    for l in ctx.opts.shared_limits() {
                        l.acquire(want).await;
                    }
                };
                tokio::select! {
                    _ = ctx.cancel.cancelled() => {
                        // Not claimed yet: this chunk isn't ours to keep.
                        return stopped(ctx, id, pos, buf).await;
                    }
                    _ = paid => {}
                }
                let at = pos + buf.len();
                // At its segment's end the answer takes over the segments after it that nothing
                // has arrived for yet, as far as it runs (`runs_to`), rather than dropping bytes
                // it is already receiving for a request not yet answered: one the server may
                // ignore (a range the probe's plain GET runs over), answer late, or refuse (#13:
                // a signed link that stops taking requests while its answers still arrive; a
                // split refused so failed the download with the bytes on their way).
                let claimed = ctx.shared.with_planner(|p| {
                    let Claim::Granted(mut n) = p.claim(id, at, want) else {
                        return None;
                    };
                    while n < want && p.absorb_next(id, runs_to) {
                        match p.claim(id, at + n, want - n) {
                            Claim::Granted(m) => n += m,
                            Claim::Lost => break,
                        }
                    }
                    // Ending exactly at the boundary: take the next segment over too.
                    let full = p.room(id, at + n) == Some(0) && !p.absorb_next(id, runs_to);
                    Some((n, full))
                });
                // Claimed bytes can't be taken over, so a lost segment has an empty buffer.
                let refund = |n: u64| {
                    if free {
                        return;
                    }
                    ctx.shared.limiter.refund(n);
                    for l in ctx.opts.shared_limits() {
                        l.refund(n);
                    }
                };
                let Some((n, full)) = claimed else {
                    refund(want);
                    return Ok(Received::Lost);
                };
                if n < want {
                    refund(want - n);
                }
                if meter.fresh() && n > 0 {
                    // This connection's first data.
                    ctx.first_bytes();
                    note_first(ctx, id, src);
                }
                ctx.brought(id, at, n);
                buf.push(&chunk[..n as usize]);
                meter.got(n);
                if let Some(look) = meter.due() {
                    ctx.shared.conn(id, |c| c.speed = look.speed);
                    note_pace(ctx, id, src, &look);
                    ctx.going_at(id, &look);
                    // Several servers: this one's pace, and whether it is too slow to keep.
                    if let Some(stop) = paced(ctx, id, src, &look) {
                        flush(ctx, id, &mut pos, &mut buf).await?;
                        return Err(stop);
                    }
                    if ctx.leaves(id) {
                        flush(ctx, id, &mut pos, &mut buf).await?;
                        return Err(Error::GaveWay);
                    }
                    if ctx.gives_way(src) {
                        flush(ctx, id, &mut pos, &mut buf).await?;
                        ctx.shared
                            .event(format!("Connection {}: {}", id + 1, Error::GaveWay));
                        return Err(Error::GaveWay);
                    }
                    if should_shed(ctx, id, src, &look, pos + buf.len()) {
                        flush(ctx, id, &mut pos, &mut buf).await?;
                        ctx.shared.event(format!(
                            "Connection {}: {}",
                            id + 1,
                            Error::SlowConnection
                        ));
                        return Err(Error::SlowConnection);
                    }
                }
                if !full
                    && ctx.shared.flushing.load(Ordering::Acquire)
                    && buf.may_grow(ctx.most_connections())
                {
                    continue; // the disk is busy flushing: this waits in memory (#361)
                }
                if buf.len() < BATCH as u64 && !full && flushed_at.elapsed() < FLUSH_EVERY {
                    continue;
                }
                (false, None)
            }
            Err(e) => (true, Some(e)),
            Ok(None) => (true, None),
        };
        let waiting = std::time::Instant::now();
        let flushed = flush(ctx, id, &mut pos, &mut buf).await?;
        flushed_at = std::time::Instant::now();
        meter.waited(flushed_at - waiting);
        ctx.shared
            .disk_wait
            .fetch_add((flushed_at - waiting).as_nanos() as u64, Ordering::Relaxed);
        // Waiting for the disk isn't silence on the network.
        if flushed_at > heard {
            heard = flushed_at;
            got_then = ctx.got().load(Ordering::Relaxed);
        }
        ctx.disk_took(flushed_at - waiting);
        match flushed {
            Some(end) => {
                if let Some(speed) = meter.ended() {
                    note_ended(ctx, src, speed);
                }
                // A segment another connection shortened leaves an HTTP body far from its end
                // (dropped); an FTP session is kept either way.
                if err.is_none() && (pos >= to || matches!(body, Body::Ftp(_))) {
                    // Not past a stop (`stop_connections` waits for this connection), nor longer
                    // than a silence may last (a lane's client has no read timeout).
                    tokio::select! {
                        _ = ctx.cancel.cancelled() => {}
                        _ = tokio::time::timeout(ctx.opts.read_timeout, body.done(ended)) => {}
                    }
                }
                return Ok(Received::Complete(end));
            }
            // A capped request (`request_cap`) answered in full: the next one goes on.
            None if ended && err.is_none() && pos >= to && ctx.opts.cap().is_some() => {
                return Ok(Received::More(pos));
            }
            None if ended => return Err(err.unwrap_or(Error::ShortBody)),
            None => {}
        }
    }
}

/// Connection `id` was told to stop (a pause, the download's end): what it holds is written
/// when that is little and the disk keeps up; else it is thrown away and asked for again, and
/// the saved state doesn't have it. A pause that first waited until a slow disk had taken all of
/// it was answered half a minute later.
async fn stopped(
    ctx: &Ctx,
    id: WorkerId,
    mut pos: u64,
    mut buf: Waiting,
) -> Result<Received, Error> {
    if buf.len() <= BATCH as u64 && !ctx.disk_behind() {
        flush(ctx, id, &mut pos, &mut buf).await?;
    }
    Err(Error::Cancelled)
}

/// Write the claimed bytes in `buf` at `pos` and commit them. `Some(end)` when the segment is
/// now complete. Told to stop meanwhile, it leaves the rest of them unwritten.
pub(super) async fn flush(
    ctx: &Ctx,
    id: WorkerId,
    pos: &mut u64,
    buf: &mut Waiting,
) -> Result<Option<u64>, Error> {
    let mut data = std::mem::replace(buf, Waiting::new(&ctx.shared));
    let all = data.len();
    let mut n = 0;
    if all > 0 {
        let file = ctx.file.clone();
        let (at, stop) = (*pos, ctx.cancel.clone());
        let slow = ctx.opts.slow_flush.clone();
        let (written, data) = tokio::task::spawn_blocking(move || {
            let _waits_for_flush = slow.as_ref().map(|s| s.gate.read().unwrap());
            (data.write(&file, at, &stop), data)
        })
        .await
        .expect("writer panicked");
        drop(data); // no longer held: `commit` counts it
        n = written?;
        ctx.sources.note_written(id, at, n);
    }
    *pos += n;
    ctx.shared.conn(id, |c| c.downloaded += n);
    let end = ctx.shared.with_planner(|p| p.commit(id, *pos));
    if n < all {
        return Err(Error::Cancelled);
    }
    Ok(end)
}

pub(super) fn read_at(file: &File, mut at: u64, len: usize) -> io::Result<Vec<u8>> {
    let mut buf = vec![0u8; len];
    let mut got = 0;
    while got < len {
        #[cfg(windows)]
        let n = std::os::windows::fs::FileExt::seek_read(file, &mut buf[got..], at)?;
        #[cfg(unix)]
        let n = std::os::unix::fs::FileExt::read_at(file, &mut buf[got..], at)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        got += n;
        at += n as u64;
    }
    Ok(buf)
}

pub(super) fn write_all_at(file: &File, mut at: u64, mut data: &[u8]) -> io::Result<()> {
    while !data.is_empty() {
        #[cfg(windows)]
        let n = std::os::windows::fs::FileExt::seek_write(file, data, at)?;
        #[cfg(unix)]
        let n = std::os::unix::fs::FileExt::write_at(file, data, at)?;
        if n == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        at += n as u64;
        data = &data[n..];
    }
    Ok(())
}

/// `Content-Range: bytes a-b/total` → `(a, b, total)`; `total` is `None` for `*`.
pub(crate) fn parse_content_range(h: &HeaderMap) -> Result<(u64, u64, Option<u64>), Error> {
    let raw = h
        .get(header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let bad = || Error::BadRange(raw.to_owned());
    let rest = raw.strip_prefix("bytes ").ok_or_else(bad)?;
    let (range, total) = rest.split_once('/').ok_or_else(bad)?;
    let (a, b) = range.split_once('-').ok_or_else(bad)?;
    let a = a.trim().parse().map_err(|_| bad())?;
    let b = b.trim().parse().map_err(|_| bad())?;
    let total = match total.trim() {
        "*" => None,
        t => Some(t.parse().map_err(|_| bad())?),
    };
    Ok((a, b, total))
}

/// `Retry-After`: delay in seconds, or an HTTP date.
pub(crate) fn retry_after(h: &HeaderMap) -> Option<Duration> {
    let v = h.get(header::RETRY_AFTER)?.to_str().ok()?.trim();
    if let Ok(secs) = v.parse::<u64>() {
        return Some(Duration::from_secs(secs));
    }
    let when = httpdate::parse_http_date(v).ok()?;
    Some(
        when.duration_since(std::time::SystemTime::now())
            .unwrap_or_default(),
    )
}

pub(crate) async fn cancellable<T>(
    cancel: &CancellationToken,
    fut: impl Future<Output = Result<T, Error>>,
) -> Result<T, Error> {
    tokio::select! {
        _ = cancel.cancelled() => Err(Error::Cancelled),
        r = fut => r,
    }
}
