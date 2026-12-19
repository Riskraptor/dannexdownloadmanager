//! How fast a connection goes, and what follows from it: the best a connection sustained, how
//! small a split may be, whether one is stalled or far slower than it could be. With several
//! networks (`nets`) a connection is only ever measured against its own network's.

use super::*;

/// How much a connection may hold in memory while the part file is flushed (`FLUSH_HOLD_MAX`,
/// shared by the connections this download may open).
pub(super) fn hold_cap(ctx: &Ctx) -> usize {
    FLUSH_HOLD_MAX / ctx.most_connections().max(1) as usize
}

/// Remember the speed of a response that carried enough (256 KiB) to say what this server can
/// do over one connection (`on_net`: the time it took, waits for the disk not counted).
pub(super) fn note_best(ctx: &Ctx, received: u64, on_net: Duration) {
    let secs = on_net.as_secs_f64();
    if received >= 256 * 1024 && secs > 0.0 {
        ctx.best_speed()
            .fetch_max((received as f64 / secs) as u64, Ordering::Relaxed);
    }
}

/// The smallest half a split may leave now (`Planner::set_split_floor`): what one connection
/// receives (the best speed one sustained) while a range request waits for its answer (the
/// quickest one seen). A smaller half would arrive sooner where it is: splitting it only costs
/// the server a request and, over HTTP/1.1, the shortened connection. 0 until both are known
/// (the start, FTP).
pub(super) fn split_floor(ctx: &Ctx) -> u64 {
    let ttfb = ctx.range_ttfb().load(Ordering::Relaxed);
    let best = ctx.best_speed().load(Ordering::Relaxed);
    if ttfb == u64::MAX {
        return 0;
    }
    best.saturating_mul(ttfb) / 1000
}

/// How long a request waits for its first byte: the quickest range answer seen, else the first
/// request's.
pub(super) fn quickest_answer(ctx: &Ctx) -> Duration {
    match ctx.range_ttfb().load(Ordering::Relaxed) {
        u64::MAX => ctx.ttfb,
        ms => Duration::from_millis(ms),
    }
}

/// A connection that heard nothing for `Options::read_timeout` (its waits for the disk left
/// out): as reqwest words its own timeout.
pub(super) fn silent_error() -> Error {
    Error::Net {
        kind: NetKind::Timeout,
        cause: String::new(),
    }
}

/// A speed limit makes this download's connections slow on purpose: the limiter, not the
/// connection, holds them back.
pub(super) fn limited(ctx: &Ctx) -> bool {
    ctx.shared.limiter.get().is_some() || ctx.opts.shared_limits().any(|l| l.get().is_some())
}

/// What a speed limit leaves one connection when all of them receive, bytes a second; None
/// without a limit. The best speed one sustained says nothing then: the first bytes of a limited
/// download come in one burst, and the limit may have been set since.
pub(super) fn share(ctx: &Ctx) -> Option<u64> {
    ctx.opts
        .shared_limits()
        .filter_map(|l| l.get())
        .chain(ctx.shared.limiter.get())
        .min()
        .map(|limit| (limit / u64::from(ctx.most_connections().max(1))).max(1))
}

/// Whether a connection silent for `silent` is stalled: nothing for `STALL_AFTER` (or four of
/// the quickest range answer's time, when longer: a slow server's own pace) while the download's
/// other connections got `OTHERS_GOT` bytes since its last (`got_then`: the download's total
/// then; they may have finished since, and this one holds the end). Then the path or the
/// server's slot this connection got is stuck, not the line: a new connection asks for the rest
/// of its part at once instead of after `Options::read_timeout`. When every connection went
/// silent together (the line, the server) none reconnects, and the read timeout decides. Never
/// under a speed limit, which holds connections back on purpose.
pub(super) fn stalled(ctx: &Ctx, silent: Duration, got_then: u64) -> bool {
    if !ctx.opts.shed_slow || limited(ctx) {
        return false;
    }
    let ttfb = ctx.range_ttfb().load(Ordering::Relaxed);
    let wait = match ttfb {
        u64::MAX => STALL_AFTER,
        ms => STALL_AFTER.max(Duration::from_millis(ms.saturating_mul(4))),
    };
    let others_got = ctx.got().load(Ordering::Relaxed).saturating_sub(got_then);
    silent >= wait && others_got >= OTHERS_GOT
}

/// Whether connection `id` (at `speed` for `elapsed` on this response, next byte `at`) should
/// reconnect: far slower than the best a connection of this download sustained (comparing
/// with the others fails once they are all stuck on slow paths), with a lot left at its pace.
/// Never while a speed limit makes connections slow on purpose, nor under `request_cap`: each
/// request ends soon by itself, and the server's pace varies from one to the next (YouTube's,
/// #769: reconnecting cost more than it won).
/// With several servers, the best of its own server's connections: one server slower than
/// another isn't a slow path (`paced` sees to slow servers).
pub(super) fn should_shed(
    ctx: &Ctx,
    id: WorkerId,
    src: &Source,
    speed: u64,
    elapsed: Duration,
    at: u64,
) -> bool {
    if !ctx.opts.shed_slow || limited(ctx) || ctx.opts.cap().is_some() || elapsed < SHED_GRACE {
        return false;
    }
    let best = if ctx.sources.is_multi() && ctx.net.is_none() {
        src.best.load(Ordering::Relaxed)
    } else {
        ctx.best_speed().load(Ordering::Relaxed)
    };
    let left = ctx.shared.with_planner(|p| p.room(id, at)).unwrap_or(0);
    speed.saturating_mul(SHED_RATIO) < best
        && left as f64 / speed.max(1) as f64 > SHED_LEFT.as_secs_f64()
}
