//! Servers that hold only parts of the file (another computer's DDM still downloading it,
//! `sources::Have`): a connection on one takes work only inside what it holds
//! (`Planner::assign_within`), another server when it holds nothing left to fetch, or waits a
//! moment for it to get more. And the other way: this download's own file, offered to the other
//! DDMs while its connections run (`crate::sharing`), the parts its main server sent.

use super::*;
use crate::planner::Assignment;

/// How long a connection waits before asking again when the only work left to it is what a
/// server that holds parts of the file doesn't have yet.
pub(super) const PARTS_WAIT: Duration = Duration::from_millis(250);

/// What a free connection does next.
pub(super) enum Work {
    /// This part, from this server.
    Go(Picked, Assignment),
    /// Nothing now: a server that holds parts of the file may soon have more (`PARTS_WAIT`).
    Wait,
    /// Nothing left worth a connection.
    Done,
}

/// Connection `id`'s next part (`after`: where its last one ended): from the server it `picked`,
/// inside what that server holds when it holds only parts of the file; else from another server.
pub(super) fn take_work(ctx: &Ctx, id: WorkerId, picked: Picked, after: Option<u64>) -> Work {
    // A connection opened for a DDM next door that would be one too many on the internet's
    // servers ends here (the download's own connections go on).
    if !picked.src.peer && ctx.sources.internet_active() > ctx.most_connections() {
        return Work::Done;
    }
    // While servers that hold parts of the file are in, the others leave them what they have
    // and fetch (`Planner::assign_avoiding`).
    let (theirs, coming) = if ctx.sources.is_multi() {
        ctx.sources.left_to_others(&ctx.shared)
    } else {
        Default::default()
    };
    let avoided = !theirs.is_empty() || !coming.is_empty();

    let assign = |p: &Picked| {
        let pace = match &ctx.net {
            // Over several networks: what this one brings, beside the others'.
            Some(net) => net.pace(ctx.ttfb),
            None if ctx.sources.is_multi() => p.src.pace(ctx.ttfb),
            // One server: by its connections' speeds, once measured. A limit holds them back on
            // purpose: halves.
            None if !limited(ctx) => p.src.pace(quickest_answer(ctx)),
            None => None,
        };
        // A split must be worth a request (`worth`); one server counts them, so there half the
        // wait for its answer too.
        let one_server = ctx.net.is_none() && !ctx.sources.is_multi();
        let gain = pace.filter(|_| one_server).map(|p| p.setup / 2);
        let gain = gain.unwrap_or_default().max(worth(ctx));
        let floor = split_floor(ctx, &p.src);
        // What one connection brings, a speed limit counted in: how long the player's parts are.
        let quick = p.src.pace(ctx.ttfb).map_or(0, |p| p.speed);
        let held = p.src.holds();
        let a = ctx.shared.with_planner(|pl| {
            pl.set_split_floor(floor);
            pl.set_play_part(quick.saturating_mul(2));
            pl.set_play_most(share(ctx).map_or(0, |v| v.saturating_mul(2)));
            pl.set_least_gain(gain);
            match &held {
                // Played meanwhile (`Reading::play_from`), the player's next part comes first,
                // whoever else has it.
                None if avoided && !pl.playing() => {
                    pl.assign_avoiding(id, after, pace, &theirs, &coming)
                }
                None => pl.assign_paced(id, after, pace),
                Some(h) => pl.assign_within(id, after, pace, h),
            }
        });
        (a, held.is_some())
    };
    let (a, partial) = assign(&picked);
    if let Some(a) = a {
        return Work::Go(picked, a);
    }
    if !partial {
        // What is left comes from the other DDMs: wait for it, unless they go.
        let complete = ctx.shared.with_planner(|p| p.is_complete());
        return if avoided && !complete {
            Work::Wait
        } else {
            Work::Done
        };
    }
    // That server holds nothing left to fetch now: another one, unless that would take the
    // internet more connections than the download may open (a DDM next door has its own).
    let index = picked.src.index;
    drop(picked);
    if ctx.sources.internet_active() < ctx.connections()
        && let Some(other) = ctx.sources.pick_except(id, index)
        && let (Some(a), _) = assign(&other)
    {
        return Work::Go(other, a);
    }
    if ctx.shared.with_planner(|p| p.is_complete()) || !ctx.sources.awaits_parts() {
        Work::Done
    } else {
        // Shown as that DDM's while it waits for its next parts.
        ctx.sources.note_waiting(id, index);
        Work::Wait
    }
}

/// This download as another computer's DDM reads it (`crate::sharing`).
impl crate::sharing::Running for Ctx {
    fn facts(&self) -> crate::sharing::Facts {
        let target = self.target();
        let v = self.validators.lock().unwrap();
        crate::sharing::Facts {
            url: self
                .origin
                .as_ref()
                .map_or_else(|| target.url.clone(), |(u, _)| u.clone()),
            final_url: target.url,
            size: self.size,
            etag: v.etag.clone(),
            modified: v.last_modified.clone(),
        }
    }

    fn held(&self) -> Vec<(u64, u64)> {
        let written: Vec<(u64, u64)> = self
            .shared
            .planner
            .lock()
            .unwrap()
            .as_ref()
            .map(|p| {
                p.segments()
                    .iter()
                    .filter(|s| s.cursor > s.start)
                    .map(|s| (s.start, s.cursor))
                    .collect()
            })
            .unwrap_or_default();
        let written = crate::sources::proof::merged(written);
        crate::sharing::minus(&written, &self.sources.foreign_ranges())
    }

    fn coming(&self) -> Vec<(u64, u64)> {
        let parts: Vec<(u64, u64)> = self
            .shared
            .planner
            .lock()
            .unwrap()
            .as_ref()
            .map(|p| {
                p.segments()
                    .iter()
                    .filter(|s| s.worker.is_some() && s.end > s.cursor)
                    .map(|s| (s.cursor, s.end))
                    .collect()
            })
            .unwrap_or_default();
        crate::sources::proof::merged(parts)
    }

    fn read(&self, at: u64, len: usize) -> io::Result<Vec<u8>> {
        read_at(&self.file, at, len)
    }
}

/// `ctx`'s file offered to the other DDMs while it runs (the guard takes it back).
pub(super) fn offer(ctx: &Arc<Ctx>, dest: &Path) -> crate::sharing::Offered {
    let running: std::sync::Weak<dyn crate::sharing::Running> = Arc::downgrade(ctx) as _;
    crate::sharing::offer(dest, running)
}
