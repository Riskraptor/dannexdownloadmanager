//! A download with other servers (multi-source, `crate::sources`): the search started beside it
//! (`search`), what its connections do when another server fails or is slow (`another_server`,
//! `paced`), and the end's checks of the other servers' bytes before the file is verified
//! (`settle`): by the file's hash (a part that fails comes again from the main server), else
//! against the main server's own bytes at random places.

use futures::StreamExt as _;

use super::*;
use crate::sources::{FileFacts, discover, known, proof, schedule};

/// Files smaller than this download from their address alone: a search would cost more than it
/// can bring.
pub(super) const MULTI_MIN: u64 = 2 << 20;

/// Measures of a connection's pace count once it has received this long (TCP's slow start
/// left out).
pub(super) const MEASURE_AFTER: Duration = Duration::from_secs(1);

/// Rounds of the end's spot checks (each fetches again what a server failed).
const SPOT_ROUNDS: usize = 2;

/// The end's spot checks asked of the main server at once.
const SPOT_AT_ONCE: usize = 6;

/// A running search for other servers; stopped when dropped.
pub(super) struct Searching {
    _stop: tokio_util::sync::DropGuard,
    _known: Option<known::Registered>,
}

/// Whether the download may take parts from other servers: asked for, a file big enough with a
/// known size, an ordinary GET over HTTP(S) by DDM's own connection, its link the site's own
/// (not a service's, not one that slows long answers down).
pub(super) fn eligible(ctx: &Ctx) -> bool {
    // Plugged-in finders (another DDM on the home network) whatever `multi_source` says.
    (ctx.opts.multi_source || !ctx.opts.finders.is_empty())
        && ctx.size >= MULTI_MIN
        && ctx.ftp.is_none()
        && ctx.browser.is_none()
        && ctx.opts.post.is_none()
        && ctx.opts.unlocker.is_none()
        && ctx.opts.cap().is_none()
        && !ctx.web_page_ok
        // Parts are what other servers bring: a main server that offers none can't mix them.
        && (ctx.advertised || ctx.ranges.load(Ordering::SeqCst) == RANGES_YES)
        && ctx.ranges.load(Ordering::SeqCst) != RANGES_NO
}

/// Looks for other servers with the file in the background (`crate::sources::discover`), and
/// adds those proven the same file to the download's sources: the download goes on meanwhile,
/// its connections taking them as they come. `name` is the server's name for the file, `dest`
/// where it is saved (its progress window shows the servers by it); `asked`: the address the
/// user gave and its headers, `first`: the first answer's headers; `hashed`: a hash or piece
/// hashes check the file already. None when it isn't `eligible`.
#[allow(clippy::too_many_arguments)]
pub(super) fn search(
    ctx: &Arc<Ctx>,
    asked: (&Url, &HeaderMap),
    first: &HeaderMap,
    name: String,
    (dest, part): (&Path, &Path),
    hashed: bool,
    cancel: &CancellationToken,
) -> Option<Searching> {
    if !eligible(ctx) || ctx.nets.is_some() {
        return None;
    }
    let target = ctx.target();
    let registered = known::register(&name, ctx.size, &target.url);
    let if_range = ctx
        .validators
        .lock()
        .unwrap()
        .if_range(target.url.host_str())
        .map(str::to_owned);
    let walk_from = (*asked.0 != target.url && !discover::private(asked.1))
        .then(|| (asked.0.clone(), asked.1.clone()));
    let mut skip: Vec<Url> = vec![target.url.clone()];
    skip.extend(
        ctx.sources
            .all()
            .iter()
            .filter_map(|s| s.target.as_ref().map(|t| t.url.clone())),
    );
    let (etag, modified) = {
        let v = ctx.validators.lock().unwrap();
        (v.etag.clone(), v.last_modified.clone())
    };
    let ask = discover::Ask {
        opts: ctx.opts.clone(),
        facts: FileFacts {
            url: asked.0.clone(),
            final_url: target.url.clone(),
            name,
            size: ctx.size,
            hash: ctx.opts.checksum.clone(),
            country: ctx.opts.country.clone(),
            etag,
            modified,
        },
        walk_from,
        first: first.clone(),
        main: discover::Main {
            disk: Some(disk_samples(&ctx.shared, part)),
            disk_at: Some(disk_at(ctx, part)),
            client: target.client.clone(),
            url: target.url.clone(),
            headers: target.headers.clone(),
            if_range,
        },
        hashed,
        skip,
        early: None,
    };
    let stop = cancel.child_token();
    let (sources, shared, opts) = (ctx.sources.clone(), ctx.shared.clone(), ctx.opts.clone());
    let seen = shared.seen.get_or_init(Default::default).clone();
    let (dest, main_headers) = (dest.to_owned(), target.headers.clone());
    let running = stop.clone();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let ask = discover::Ask {
        early: Some(tx),
        ..ask
    };
    tokio::spawn(async move {
        // Each proven server joins as soon as it is (the hashes that prove it before it).
        let take = |e: discover::Early| match e {
            discover::Early::Hashes(hash, pieces) => {
                if hash.is_some() || pieces.is_some() {
                    *sources.found.lock().unwrap() = (hash, pieces.map(Arc::new));
                }
            }
            discover::Early::Proven(p) => {
                let c = &p.cand;
                // Named again later (a DDM's own word, `Finder::later`): already in.
                if sources
                    .all()
                    .iter()
                    .any(|s| s.target.as_ref().is_some_and(|t| t.url == c.url))
                {
                    return;
                }
                let headers = mirror_headers(&c.headers, &main_headers);
                let made = mirror_source(
                    &discover::own_options(&opts, c),
                    0,
                    c.origin,
                    &c.url,
                    headers,
                    &seen,
                    schedule::MIRROR_CONNECTIONS,
                );
                let Some(made) = made else { return };
                // Its probe's figures until its first real transfer says better.
                made.speed.store(p.speed, Ordering::Relaxed);
                made.setup_ms
                    .store(p.setup.as_millis() as u64, Ordering::Relaxed);
                let made = Source {
                    place: c.label.clone().unwrap_or(made.place),
                    have: c.have.clone(),
                    vouched: c.vouched.clone(),
                    peer: c.label.is_some() && c.local,
                    ..made
                };
                if let Some(s) = sources.add(Some(&dest), |index| Source { index, ..made }) {
                    shared.event(format!("Also downloading from {}", s.place));
                }
            }
        };
        let search = discover::run(&ask);
        tokio::pin!(search);
        let report = loop {
            tokio::select! {
                () = running.cancelled() => return,
                Some(e) = rx.recv() => take(e),
                r = &mut search => break r,
            }
        };
        while let Ok(e) = rx.try_recv() {
            take(e);
        }
        for note in &report.notes {
            shared.event(note.clone());
        }
        // Candidates named while it downloads (`Finder::later`: a DDM that starts the same file
        // after this one), each proven as the search's were.
        let facts = FileFacts {
            hash: ask.facts.hash.clone().or_else(|| report.hash.clone()),
            ..ask.facts.clone()
        };
        let streams: Vec<_> = ask
            .opts
            .finders
            .iter()
            .filter_map(|f| f.later(&facts))
            .collect();
        if streams.is_empty() {
            return;
        }
        let mut later = futures::stream::select_all(streams);
        loop {
            let c = tokio::select! {
                () = running.cancelled() => return,
                c = later.next() => match c {
                    Some(c) => c,
                    None => return,
                },
            };
            match discover::prove(&ask, report.basis, &c).await {
                Ok(p) => take(discover::Early::Proven(Box::new(p))),
                Err(why) => shared.event(why),
            }
        }
    });
    Some(Searching {
        _stop: stop.drop_guard(),
        _known: registered,
    })
}

/// What the main server already sent (the planner's segments' written heads), read from the part
/// file at `n` random windows of `len` bytes: None while it hasn't sent that much in pieces of
/// `len` at least. Read through a handle of its own, closed at once.
fn disk_samples(shared: &Arc<Shared>, part: &Path) -> discover::DiskSamples {
    let (shared, part) = (shared.clone(), part.to_owned());
    Arc::new(move |n, len| {
        use rand::SeedableRng;
        let ranges: Vec<(u64, u64)> = shared
            .planner
            .lock()
            .unwrap()
            .as_ref()?
            .segments()
            .iter()
            .filter(|s| s.cursor - s.start >= len)
            .map(|s| (s.start, s.cursor))
            .collect();
        let held: u64 = ranges.iter().map(|(a, b)| b - a).sum();
        if held < len.saturating_mul(n as u64 * 2) {
            return None;
        }
        let mut rng = rand::rngs::StdRng::from_os_rng();
        let windows = proof::spot_windows(&ranges, n, len, &mut rng);
        if windows.len() < n {
            return None;
        }
        let file = std::fs::File::open(&part).ok()?;
        windows
            .into_iter()
            .map(|(a, b)| read_at(&file, a, (b - a) as usize).ok().map(|d| (a, d)))
            .collect()
    })
}

/// What the main server already sent at chosen offsets (`len` bytes each), read from the part
/// file: None unless each window lies in bytes it wrote (none of another server's).
fn disk_at(ctx: &Arc<Ctx>, part: &Path) -> discover::DiskAt {
    let (shared, sources, part) = (ctx.shared.clone(), ctx.sources.clone(), part.to_owned());
    Arc::new(move |offsets: &[u64], len: u64| {
        let written: Vec<(u64, u64)> = shared
            .planner
            .lock()
            .unwrap()
            .as_ref()?
            .segments()
            .iter()
            .map(|s| (s.start, s.cursor))
            .collect();
        let mains = crate::sharing::minus(&proof::merged(written), &sources.foreign_ranges());
        let inside = |o: u64| mains.iter().any(|&(a, b)| a <= o && o + len <= b);
        if !offsets.iter().all(|&o| inside(o)) {
            return None;
        }
        let file = std::fs::File::open(&part).ok()?;
        offsets
            .iter()
            .map(|&o| read_at(&file, o, len as usize).ok())
            .collect()
    })
}

/// After connection `id`'s part failed with `e` on the server it `picked`: whether it asks the
/// next server at once instead of retrying as usual. Another server's failure counts against it
/// (`Sources::strike`; said already when it was its answer, `mirror_request`). The main address
/// turning an extra connection away while other servers are in: it keeps the connections it
/// has, the others go to the other servers.
pub(super) fn another_server(ctx: &Ctx, id: WorkerId, picked: &Picked, e: &Error) -> bool {
    if let Some(m) = picked.mirror() {
        match e {
            Error::MirrorDropped => {}
            Error::SlowConnection => {
                ctx.sources.strike(m.index, "too slow", &ctx.shared);
                if let Some(l) = &m.lanes {
                    l.renew(id);
                }
            }
            e => ctx.sources.strike(m.index, &e.to_string(), &ctx.shared),
        }
        return true;
    }
    if ctx.sources.others() > 0 && e.refused() {
        let main = &picked.src;
        let others_on_it = main.active.load(Ordering::Relaxed).saturating_sub(1);
        // A refusal once may be a busy moment (retried as ever); the second says its limit.
        let again = main.strikes.fetch_add(1, Ordering::Relaxed) >= 1;
        if again && others_on_it > 0 {
            if main.cap.swap(others_on_it, Ordering::Relaxed) > others_on_it {
                ctx.shared.event(format!(
                    "{} allows {others_on_it} connection(s); the others go to the other servers",
                    main.place
                ));
            }
            return true;
        }
    }
    false
}

/// Connection `id`'s pace on `src` (`speed` after `on_net`, `received` bytes): the planner splits
/// by it and the server's figures follow it. With several servers, one far slower than the
/// others is left out, and a connection a better server has room for moves there (both
/// `SlowConnection`: its part goes on from where it is, on the other server). Never under a
/// speed limit, which slows every connection on purpose.
pub(super) fn paced(
    ctx: &Ctx,
    id: WorkerId,
    src: &Source,
    speed: u64,
    received: u64,
    on_net: Duration,
) -> Option<Error> {
    if ctx.net.is_some() || limited(ctx) {
        return None;
    }
    let measured = on_net >= MEASURE_AFTER;
    if measured {
        ctx.shared.with_planner(|p| p.set_speed(id, speed));
        src.measure(speed);
        if received >= 256 * 1024 {
            src.best.fetch_max(speed, Ordering::Relaxed);
        }
    }
    if !ctx.sources.is_multi() {
        return None;
    }
    if measured {
        if !src.is_main() && on_net >= SHED_GRACE && ctx.sources.too_slow(src.index) {
            ctx.sources
                .drop_source(src.index, "much slower than the others", &ctx.shared);
            return Some(Error::SlowConnection);
        }
    }
    // Before its own pace is known, a connection moves only to try a server no one has yet.
    if ctx.sources.others() > 0 && ctx.sources.should_move(src.index, speed, measured) {
        return Some(Error::SlowConnection);
    }
    None
}

/// The end's checks of other servers' bytes (see the module), before the file is verified with
/// what this returns: the download's own hash and pieces when no other server sent anything (as
/// without them); with other servers' bytes, the hash or pieces that prove them (the download's,
/// else those found with the servers: pieces are verified and repaired as usual), or none left
/// to verify once checked here (a whole-file hash, the main server's samples).
pub(super) async fn settle(
    ctx: &Arc<Ctx>,
    saved: &ResumeState,
    cancel: &CancellationToken,
    part: &Path,
    checksum: Option<&crate::verify::Hash>,
    pieces: Option<&Arc<crate::verify::Pieces>>,
) -> Result<
    (
        Option<crate::verify::Hash>,
        Option<Arc<crate::verify::Pieces>>,
    ),
    Error,
> {
    let shared = &ctx.shared;
    if ctx.sources.foreign().is_empty() {
        return Ok((checksum.cloned(), pieces.cloned()));
    }
    let (found_hash, found_pieces) = ctx.sources.found.lock().unwrap().clone();
    let pieces = pieces
        .cloned()
        .or(found_pieces)
        .filter(|p| p.fits(ctx.size));
    if pieces.is_some() {
        return Ok((checksum.cloned().or(found_hash), pieces));
    }
    let Some(hash) = checksum.cloned().or_else(|| found_hash.clone()) else {
        spot_check(ctx, saved, cancel).await?;
        vouched_check(ctx, saved, cancel, part).await?;
        return Ok((None, None));
    };
    match verify_part(shared, part, Some(&hash)).await {
        Ok(()) => return Ok((None, None)),
        Err(Error::ChecksumMismatch(_)) => {}
        Err(e) => return Err(e),
    }
    // Who sent the bad bytes can't be told without pieces: every other server's part comes
    // again from the main address.
    shared.event(format!(
        "The file's {} doesn't match: the other servers' parts come again from the main server",
        hash.algo.name()
    ));
    let ranges = ctx.sources.foreign_ranges();
    ctx.sources
        .only_main("its parts failed the file's checksum", shared);
    refetch(ctx, saved, cancel, &ranges).await?;
    match (checksum, verify_part(shared, part, Some(&hash)).await) {
        (_, Ok(())) => Ok((None, None)),
        // The download's own hash (the user's, the server's): a mismatch fails it, as ever.
        (Some(_), Err(e)) => Err(e),
        // Only a hash found with the servers: the main server's file stands.
        (None, Err(Error::ChecksumMismatch(_))) => {
            shared.event(
                "The published checksum doesn't match the main server's file; the file is kept as the main server sent it",
            );
            Ok((None, None))
        }
        (None, Err(e)) => Err(e),
    }
}

/// Without a hash, after the spot checks: when every other server whose bytes are in the file
/// says what its own copy's hash is (another DDM's SHA-256 of its finished file), and they say
/// the same, the file is checked against it: a mismatch means one of them sent bytes its own copy
/// doesn't have, and everything they sent comes again from the main server, whose file stands.
async fn vouched_check(
    ctx: &Arc<Ctx>,
    saved: &ResumeState,
    cancel: &CancellationToken,
    part: &Path,
) -> Result<(), Error> {
    let shared = &ctx.shared;
    let foreign = ctx.sources.foreign();
    let mut said = None;
    for (i, _) in &foreign {
        let vouched = (*i != EARLIER)
            .then(|| ctx.sources.get(*i))
            .flatten()
            .and_then(|s| s.vouched.clone());
        match (vouched, &said) {
            (None, _) => return Ok(()),
            (Some(h), None) => said = Some(h),
            (Some(h), Some(s)) if h == *s => {}
            (Some(_), Some(_)) => return Ok(()),
        }
    }
    let Some(hash) = said else { return Ok(()) };
    match verify_part(shared, part, Some(&hash)).await {
        Ok(()) => {
            shared.event(format!(
                "The file's {} matches the other computer's copy",
                hash.algo.name()
            ));
            Ok(())
        }
        Err(Error::ChecksumMismatch(_)) => {
            shared.event(format!(
                "The file's {} differs from the other computer's copy: its parts come again from the main server",
                hash.algo.name()
            ));
            let ranges = ctx.sources.foreign_ranges();
            ctx.sources
                .only_main("its bytes differ from its own copy", shared);
            refetch(ctx, saved, cancel, &ranges).await
        }
        Err(e) => Err(e),
    }
}

/// `ranges` fetched again, in another round of connections over them alone (from the sources
/// still in).
async fn refetch(
    ctx: &Arc<Ctx>,
    saved: &ResumeState,
    cancel: &CancellationToken,
    ranges: &[(u64, u64)],
) -> Result<(), Error> {
    let shared = &ctx.shared;
    let ranges = proof::merged(ranges.to_vec());
    ctx.sources.forget(&ranges);
    let segments = reopened(&ranges, ctx.size);
    let mut planner = Planner::resume(ctx.size, ctx.opts.min_split, &segments)
        .map_err(|_| Error::BadState("ranges to fetch again don't tile the file".into()))?;
    planner.set_preempt_after(PREEMPT_MIN);
    *shared.planner.lock().unwrap() = Some(planner);
    {
        let downloaded = shared.with_planner(|p| p.downloaded());
        let mut v = shared.view.lock().unwrap();
        v.state = State::Downloading;
        v.downloaded = downloaded;
    }
    let next = Arc::new(ctx.again(cancel.child_token()));
    segmented(next, saved.clone(), None).await
}

/// Without a hash: random windows of what each other server sent (`proof::spot_windows`) asked
/// again of the main server and compared with the disk. A server whose bytes differ is left
/// out and everything it sent comes again (`SPOT_ROUNDS` at most). A window the main server
/// doesn't answer now isn't held against anyone: those bytes were proven at the start.
async fn spot_check(
    ctx: &Arc<Ctx>,
    saved: &ResumeState,
    cancel: &CancellationToken,
) -> Result<(), Error> {
    use rand::SeedableRng;
    let shared = &ctx.shared;
    let mut rng = rand::rngs::StdRng::from_os_rng();
    for _ in 0..SPOT_ROUNDS {
        let foreign = ctx.sources.foreign();
        if foreign.is_empty() {
            return Ok(());
        }
        shared.set_state(State::Verifying);
        let target = ctx.target();
        let if_range = ctx
            .validators
            .lock()
            .unwrap()
            .if_range(target.url.host_str())
            .map(str::to_owned);
        // Every window of every server, asked of the main server a few at a time.
        let mut windows = Vec::new();
        for (k, (_, ranges)) in foreign.iter().enumerate() {
            let bytes: u64 = ranges.iter().map(|(a, b)| b - a).sum();
            let n = proof::spot_count(bytes);
            windows.extend(
                proof::spot_windows(ranges, n, crate::sources::probe::SAMPLE, &mut rng)
                    .into_iter()
                    .map(|(from, _)| (k, from)),
            );
        }
        let (target, if_range) = (&target, if_range.as_deref());
        let looks = futures::stream::iter(windows.into_iter().map(|(k, from)| async move {
            let main = crate::sources::probe::main_samples(
                &target.client,
                &target.url,
                &target.headers,
                if_range,
                &[from],
                ctx.size,
            )
            .await?
            .into_iter()
            .next()?;
            let (file, len) = (ctx.file.clone(), main.len());
            let disk = tokio::task::spawn_blocking(move || read_at(&file, from, len))
                .await
                .ok()?
                .ok()?;
            Some((k, disk == main))
        }))
        .buffer_unordered(SPOT_AT_ONCE)
        .collect::<Vec<_>>();
        let looked = cancellable(cancel, async { Ok(looks.await) }).await?;
        let checked = looked.iter().flatten().count();
        let mut differ: Vec<usize> = looked
            .iter()
            .flatten()
            .filter(|(_, same)| !same)
            .map(|(k, _)| *k)
            .collect();
        differ.sort_unstable();
        differ.dedup();
        let bad: Vec<(usize, Vec<(u64, u64)>)> =
            differ.into_iter().map(|k| foreign[k].clone()).collect();
        if bad.is_empty() {
            if checked > 0 {
                shared.event(format!(
                    "Other servers' parts checked against the main server ({checked} places)"
                ));
            }
            return Ok(());
        }
        let mut again = Vec::new();
        for (src, ranges) in bad {
            match ctx.sources.get(src) {
                Some(s) if src != EARLIER => {
                    ctx.sources.drop_source(
                        s.index,
                        "its bytes differ from the main server's",
                        shared,
                    );
                }
                _ => shared.event(
                    "Bytes from before the resume differ from the main server's; they come again",
                ),
            }
            again.extend(ranges);
        }
        refetch(ctx, saved, cancel, &again).await?;
    }
    Ok(())
}
