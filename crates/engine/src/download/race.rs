//! A free connection races one of another network for the download's last parts
//! (`Planner::race`): a slow network's last megabytes no longer keep a finished fast one
//! waiting. What it fetches stays in memory until it has the part whole; only then is the part
//! its own, and only then does it count as downloaded. A race the holder wins, or a pause,
//! leaves nothing behind.

use super::*;
use crate::planner::Race;

/// The race ends however it ends.
struct Racing<'a>(&'a Ctx, WorkerId);

impl Drop for Racing<'_> {
    fn drop(&mut self) {
        self.0.shared.with_planner(|p| p.race_over(self.1));
    }
}

/// Connection `id` has nothing left to take: a part of another network's worth fetching too,
/// fetched. Whether it tried (then it looks for work again).
pub(super) async fn race(ctx: &Ctx, id: WorkerId) -> Result<bool, Error> {
    let (Some(nets), Some(net)) = (&ctx.nets, &ctx.net) else {
        return Ok(false);
    };
    // Only where the server is known to send parts, each in one answer.
    if ctx.ranges.load(Ordering::SeqCst) != RANGES_YES || ctx.opts.cap().is_some() {
        return Ok(false);
    }
    let Some(pace) = net.pace(ctx.ttfb) else {
        return Ok(false);
    };
    let raced = ctx
        .shared
        .with_planner(|p| p.race(id, pace, |holder| !nets.same(holder, id)));
    let Some(raced) = raced else {
        return Ok(false);
    };
    let _racing = Racing(ctx, id);
    ctx.shared.conn(id, |c| {
        c.status = ConnStatus::Connecting;
        c.speed = 0;
    });
    let data = match fetch(ctx, id, &raced).await {
        Ok(Some(data)) => data,
        Ok(None) => return Ok(true),
        Err(e) => {
            ctx.shared
                .conn(id, |c| c.status = ConnStatus::Retrying(e.clone()));
            return Err(e);
        }
    };
    let won = ctx.shared.with_planner(|p| {
        let at = p.race_won(id, &raced)?;
        let rest = raced.to.saturating_sub(at);
        match p.claim(id, at, rest) {
            Claim::Granted(n) => Some((at, n)),
            Claim::Lost => None,
        }
    });
    let Some((at, n)) = won else {
        return Ok(true);
    };
    ctx.shared.event(format!(
        "Connection {}: brought a slower network's last {} sooner",
        id + 1,
        disk::human(n),
    ));
    ctx.brought(id, at, n);
    let skip = (at - raced.from) as usize;
    let mut buf = data[skip..skip + n as usize].to_vec();
    drop(data);
    ctx.shared.held.fetch_add(n, Ordering::Relaxed);
    let mut pos = at;
    flush(ctx, id, &mut pos, &mut buf).await?;
    ctx.shared.with_planner(|p| p.release(id));
    Ok(true)
}

/// `raced`'s bytes, all of them; None once the part's holder has them, or a player waits for
/// others (`Planner::race_on`).
async fn fetch(ctx: &Ctx, id: WorkerId, raced: &Race) -> Result<Option<Vec<u8>>, Error> {
    let target = ctx.target();
    let mut body = request(ctx, id, &target, None, raced.from, raced.to).await?;
    ctx.shared.conn(id, |c| c.status = ConnStatus::Receiving);
    let want = (raced.to - raced.from) as usize;
    let mut data = Vec::with_capacity(want);
    let started = std::time::Instant::now();
    while data.len() < want {
        let next = cancellable(&ctx.cancel, async {
            tokio::time::timeout(ctx.opts.read_timeout, body.chunk())
                .await
                .unwrap_or_else(|_| Err(silent_error()))
        })
        .await?;
        let Some(chunk) = next else {
            return Err(Error::ShortBody);
        };
        let n = chunk.len().min(want - data.len());
        ctx.got_more(n as u64);
        cancellable(&ctx.cancel, async {
            ctx.shared.limiter.acquire(n as u64).await;
            for l in ctx.opts.shared_limits() {
                l.acquire(n as u64).await;
            }
            Ok(())
        })
        .await?;
        data.extend_from_slice(&chunk[..n]);
        let speed = data.len() as f64 / started.elapsed().as_secs_f64().max(0.05);
        ctx.shared.conn(id, |c| c.speed = speed as u64);
        if !ctx.shared.with_planner(|p| p.race_on(id, raced)) {
            return Ok(None);
        }
    }
    // Its connection may serve another request.
    let _ = tokio::time::timeout(Duration::from_secs(1), body.done(false)).await;
    Ok(Some(data))
}
