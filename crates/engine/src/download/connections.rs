//! What every connection needs to fetch a segment (`Ctx`), the body of an answer coming in, and the
//! connections run over the planner's segments: started, ramped up, supervised and stopped.

use super::*;

/// What every connection needs to fetch a segment.
pub(super) struct Ctx {
    /// The file's version; each range request's `If-Range` is chosen from them.
    pub(super) validators: Arc<Mutex<Validators>>,
    /// Held while another of the site's copies of the file is compared with the bytes on disk
    /// (`prove`).
    pub(super) comparing: Arc<tokio::sync::Mutex<()>>,
    /// Where ranges come from now (after redirects); switched when it expires.
    pub(super) target: Arc<Mutex<Target>>,
    /// The servers ranges come from: the main address (`target`), a verified Metalink's
    /// mirrors, other servers proven to have the same file (`crate::sources`). Shared by the
    /// rounds of a repair (`again`).
    pub(super) sources: Arc<Sources>,
    /// The address the user gave and its headers, when it redirected: asked again when the
    /// target expires.
    pub(super) origin: Option<(Url, HeaderMap)>,
    /// When asking the origin last failed to help (one refresh at a time; after a failure,
    /// none for `REFRESH_EVERY`).
    pub(super) refreshed: Arc<tokio::sync::Mutex<Option<std::time::Instant>>>,
    pub(super) size: u64,
    pub(super) file: Arc<File>,
    pub(super) opts: Options,
    pub(super) shared: Arc<Shared>,
    pub(super) cancel: CancellationToken,
    /// `RANGES_*`: learned from the first range answer.
    pub(super) ranges: Arc<AtomicU8>,
    /// The first answer advertised ranges (`Accept-Ranges: bytes`, or a 206): a full answer to
    /// a range request with the same ETag is then an edge that missed the range this time, not
    /// a server without ranges (#136).
    pub(super) advertised: bool,
    /// Further connections wait for a range answer (`range_answered`): a POST whose server
    /// hasn't shown yet that it takes ranges (`Options::post`), or a GET whose first answer
    /// didn't offer them (one range request asks first, `supervise`).
    pub(super) wait_for_ranges: bool,
    /// Signalled by every 206 answer.
    pub(super) range_answered: Arc<tokio::sync::Notify>,
    /// Where a POST download's redirects turned into GETs (refreshing the target).
    pub(super) as_get: AsGet,
    /// The file itself is a web page; otherwise an HTML answer is a sign-in wall or an error.
    pub(super) web_page_ok: bool,
    /// An FTP download's server and its idle sessions (else HTTP through `client`).
    pub(super) ftp: Option<Arc<crate::ftp::Site>>,
    /// The browser-like connection every request goes through instead of `client`, when only it
    /// got past the site's bot check (#668).
    pub(super) browser: Option<Arc<crate::browserlike::Browser>>,
    /// Each connection's own client for the primary address (`Lanes`).
    pub(super) lanes: Arc<Lanes>,
    /// How long the first request took to answer (zero when unknown: a resume): what opening a
    /// connection costs (`ramp`).
    pub(super) ttfb: Duration,
    /// Where its resume state is saved (`naming::new_state_path` for a new download; a resume's
    /// where it was found).
    pub(super) state_file: PathBuf,
    /// The networks the download goes over at once (`Options::networks`, `nets`); None: the one
    /// way out of every download until now.
    pub(super) nets: Option<Arc<Nets>>,
    /// The one of `nets` this connection is held to (a connection's own view, `Ctx::on_net`).
    pub(super) net: Option<Arc<Net>>,
}

/// An answer's body coming in: an HTTP response, or an FTP transfer.
pub(crate) enum Body {
    Http(Response),
    /// An HTTP response whose first bytes were looked at (`Body::peek`): they come first.
    Looked(Looked),
    Ftp(crate::ftp::Transfer),
    /// An answer to the browser-like connection (#668, `crate::browserlike`).
    #[cfg_attr(not(feature = "browser-connection"), allow(dead_code))]
    Browser(crate::browserlike::Stream),
}

/// An HTTP response with its first bytes held, and what it said of itself before they were taken
/// from it.
pub(crate) struct Looked {
    first: Option<Bytes>,
    rest: Response,
    len: Option<u64>,
}

/// How long an answer's first bytes are waited for, to look at them: they follow its headers at
/// once, except where the server makes the file as it goes. The download then goes on unlooked.
const PEEK_WAIT: Duration = Duration::from_millis(500);

impl Body {
    /// The next bytes; None at the end.
    pub(super) async fn chunk(&mut self) -> Result<Option<bytes::Bytes>, Error> {
        match self {
            Body::Http(r) => Ok(r.chunk().await?),
            Body::Looked(l) => match l.first.take() {
                Some(b) => Ok(Some(b)),
                None => Ok(l.rest.chunk().await?),
            },
            Body::Ftp(t) => t.chunk().await,
            Body::Browser(b) => b.chunk().await,
        }
    }

    /// The bytes it will carry, if known.
    pub(super) fn len(&self) -> Option<u64> {
        match self {
            Body::Http(r) => r.content_length(),
            Body::Looked(l) => l.len,
            Body::Ftp(t) => t.expected(),
            Body::Browser(b) => b.len(),
        }
    }

    /// The body with its first bytes, which stay in it: None when there are none, or they don't
    /// come within `PEEK_WAIT`. An FTP transfer isn't looked at.
    pub(super) async fn peek(
        self,
        cancel: &CancellationToken,
    ) -> Result<(Body, Option<Bytes>), Error> {
        match self {
            Body::Http(mut rest) => {
                let len = rest.content_length();
                let first = cancellable(cancel, async {
                    // Nothing is lost when the wait ends first: the bytes stay in the response.
                    match tokio::time::timeout(PEEK_WAIT, rest.chunk()).await {
                        Ok(chunk) => Ok(chunk?),
                        Err(_) => Ok(None),
                    }
                })
                .await?;
                let body = Body::Looked(Looked {
                    first: first.clone(),
                    rest,
                    len,
                });
                Ok((body, first))
            }
            Body::Looked(l) => {
                let first = l.first.clone();
                Ok((Body::Looked(l), first))
            }
            Body::Browser(mut b) => {
                let first = cancellable(cancel, b.peek(PEEK_WAIT)).await?;
                Ok((Body::Browser(b), first))
            }
            ftp @ Body::Ftp(_) => Ok((ftp, None)),
        }
    }

    /// Whether the answer says where it ends (`single::tells_its_end`); FTP's server does as the
    /// transfer ends (`done`).
    pub(super) fn tells_its_end(&self) -> bool {
        match self {
            Body::Http(r) => tells_its_end(r.version(), r.headers(), r.content_length()),
            Body::Looked(l) => tells_its_end(l.rest.version(), l.rest.headers(), l.len),
            Body::Ftp(_) => true,
            Body::Browser(b) => b.tells_its_end(),
        }
    }

    /// Done with it, at its end or before: its connection may serve the next request. Whether
    /// its end was whole as far as the protocol says (FTP's server's word; HTTP's length is
    /// checked as it comes).
    pub(super) async fn done(self, at_end: bool) -> bool {
        match self {
            // Read the end of the body so the connection goes back to the pool.
            Body::Http(mut r) | Body::Looked(Looked { rest: mut r, .. }) => {
                if !at_end {
                    let _ = r.chunk().await;
                }
                true
            }
            Body::Ftp(t) => t.done(at_end).await,
            // Its connection isn't pooled for another request: there is only the one.
            Body::Browser(_) => true,
        }
    }
}

/// What the engine reads of an HTTP answer's head, from either client (reqwest's, or the
/// browser-like one's, #668).
#[derive(Clone, Debug)]
pub(crate) struct Head {
    pub(crate) status: StatusCode,
    pub(crate) headers: HeaderMap,
    /// Where the answer came from, its redirects followed.
    pub(crate) url: Url,
    /// The file's bytes it brings, when it says. Not a compressed answer's length (`coding`),
    /// which is what comes, not what the file is.
    pub(crate) len: Option<u64>,
}

impl Head {
    pub(super) fn of(resp: &Response) -> Head {
        Head {
            status: resp.status(),
            headers: resp.headers().clone(),
            url: resp.url().clone(),
            len: resp
                .content_length()
                .filter(|_| coding(resp.headers(), resp.url()).is_none()),
        }
    }
}

impl Ctx {
    pub(super) fn target(&self) -> Target {
        self.target.lock().unwrap().clone()
    }

    /// The table of learned connection caps: the options' (shared with other downloads), else
    /// this download's own.
    pub(super) fn host_limits(&self) -> &Arc<crate::hosts::HostLimits> {
        self.opts
            .host_limits
            .as_ref()
            .unwrap_or(&self.shared.own_limits)
    }

    /// The same download's context for another round of connections (`repair_pieces`): the
    /// connections of the last one stopped with its token cancelled. Its sources are the same
    /// (those left out stay out).
    pub(super) fn again(&self, cancel: CancellationToken) -> Ctx {
        Ctx {
            validators: Arc::new(Mutex::new(self.validators.lock().unwrap().clone())),
            comparing: Default::default(),
            target: Arc::new(Mutex::new(self.target())),
            sources: self.sources.clone(),
            origin: self.origin.clone(),
            refreshed: Default::default(),
            size: self.size,
            file: self.file.clone(),
            opts: self.opts.clone(),
            shared: self.shared.clone(),
            cancel,
            ranges: Arc::new(AtomicU8::new(self.ranges.load(Ordering::SeqCst))),
            advertised: self.advertised,
            wait_for_ranges: false,
            range_answered: Default::default(),
            as_get: self.as_get.clone(),
            web_page_ok: self.web_page_ok,
            ftp: self.ftp.clone(),
            browser: self.browser.clone(),
            lanes: self.lanes.clone(),
            ttfb: self.ttfb,
            state_file: self.state_file.clone(),
            nets: self.nets.clone(),
            net: None,
        }
    }

    /// After `generation`'s address answered as a dead link: ask the original address for
    /// today's target (once for all connections, at most every `REFRESH_EVERY`) and switch to
    /// it if it is the same file. True when there is a newer target to retry with.
    pub(super) async fn refresh_target(&self, generation: u64) -> bool {
        let Some((origin, headers)) = &self.origin else {
            return false;
        };
        let mut failed_at = self.refreshed.lock().await;
        if self.target.lock().unwrap().generation != generation {
            return true; // another connection already switched
        }
        // Signed links may live minutes while the download takes hours: refresh as often as
        // that helps, but after an unhelpful refresh wait before asking again.
        if failed_at.is_some_and(|t| t.elapsed() < REFRESH_EVERY) {
            return false;
        }
        let Some((url, mut headers)) = refresh_final_url(
            &self.plain_client(),
            origin,
            headers,
            self.opts.cookies.as_deref(),
            self.opts.post.as_ref(),
            self.opts.site_agent(),
            self.size,
            &self.cancel,
            self.opts.unlocker.as_ref(),
            &self.shared,
        )
        .await
        .filter(|(u, _)| *u != self.target.lock().unwrap().url) else {
            *failed_at = Some(std::time::Instant::now());
            return false;
        };
        *failed_at = None;
        self.shared.event(format!(
            "The address stopped working; the original address now leads to {}",
            url.host_str().unwrap_or("?")
        ));
        let post = post_for(&self.opts, self.as_get.contains(&url), &mut headers);
        let mut t = self.target.lock().unwrap();
        t.headers = headers;
        t.post = post;
        t.url = url;
        t.generation += 1;
        true
    }

    pub(super) fn learn_ranges(&self, yes: bool) {
        let v = if yes { RANGES_YES } else { RANGES_NO };
        if self
            .ranges
            .compare_exchange(RANGES_UNKNOWN, v, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            self.shared.view.lock().unwrap().resumable = Some(yes);
        }
    }
}

/// Run the connections with the resume state saved every `save_interval`, and once more when
/// they stop. The state file is removed when the download completes.
pub(super) async fn segmented(
    ctx: Arc<Ctx>,
    mut saved: ResumeState,
    first: Option<Body>,
) -> Result<(), Error> {
    let path = ctx.state_file.clone();
    let mut synced = Synced {
        at: std::time::Instant::now(),
        bytes: ctx.shared.with_planner(|p| p.downloaded()),
        took: Duration::ZERO,
        disk: DiskPace::default(),
    };
    save_state(&ctx, &mut saved, &path, &mut synced, true).await?;
    // Offered to the other DDMs on the home network while its connections run (LAN Boost).
    let _offered = offer(&ctx, &saved.dest);
    let interval = ctx.opts.save_interval;
    let result = {
        // Saves until told to stop or a save fails (resolving to that error). It stops only
        // between saves: a save's blocking write can't be cancelled, so dropping the saver
        // mid-save would leave that write running after the download has returned, writing a
        // stale state file next to a finished or already resumed download (#106).
        let stop = CancellationToken::new();
        let saver = async {
            let mut tick = tokio::time::Instant::now() + interval;
            loop {
                tokio::select! {
                    () = tokio::time::sleep(interval.min(LOOK_AT_DISK)) => {}
                    () = stop.cancelled() => return None,
                }
                // Sooner than the next save when much waits for the disk: a fast line brings a
                // hard disk seconds of work between two saves.
                let written = ctx.shared.with_planner(|p| p.downloaded());
                if tokio::time::Instant::now() < tick && !synced.behind(written) {
                    continue;
                }
                if let Err(e) = save_state(&ctx, &mut saved, &path, &mut synced, false).await {
                    return Some(e);
                }
                tick = tokio::time::Instant::now() + interval;
            }
        };
        let supervisor = supervise(ctx.clone(), first);
        tokio::pin!(saver, supervisor);
        tokio::select! {
            r = &mut supervisor => {
                // The connections stopped: let a save under way finish. Its error, if any, is
                // the final save's to report (it writes the same file, forced, just below).
                stop.cancel();
                let _ = saver.await;
                r
            }
            e = &mut saver => Err(e.expect("the saver only stops when told to")),
        }
    };
    // The whole run failed on the network or the link (#4: a network gone, a server restarting,
    // a link answering 403): the refusals its connections met said that, not a connection limit,
    // and what they taught would have the resume go on with one connection.
    if let Err(e) = &result
        && (e.network_lost() || e.link_dead())
        && let Some(host) = ctx.target().url.host_str()
    {
        ctx.host_limits().forget(host);
    }
    match &result {
        // Not resumable on one connection: the state is useless.
        Err(Error::NoRanges) => {
            let _ = std::fs::remove_file(&path);
        }
        // Complete: the final state stays until `finish` has renamed the part file, so a
        // crash in between still resumes (to an immediate rename).
        Ok(()) | Err(_) => save_state(&ctx, &mut saved, &path, &mut synced, true).await?,
    }
    result
}

/// How often the bytes waiting for the disk are looked at between two saves.
const LOOK_AT_DISK: Duration = Duration::from_millis(250);

/// The connections running, each answering with its number.
pub(super) type Workers = JoinSet<(WorkerId, Result<(), Error>)>;

/// Start connection `id` in `set`.
fn spawn_worker(set: &mut Workers, ctx: &Arc<Ctx>, id: WorkerId, first: Option<Body>) {
    let ctx = ctx.clone();
    set.spawn(async move { (id, worker(ctx, id, first).await) });
}

/// How soon a connection that ended before the download (its retries spent on a network blip, a
/// server that cut it off, an extra one turned away) is opened again, doubled each time the last
/// ones opened so got nothing, up to [`REFILL_MOST`].
pub(super) const REFILL_FIRST: Duration = Duration::from_secs(2);
pub(super) const REFILL_MOST: Duration = Duration::from_secs(120);

/// How long a download started with fewer connections, because its server turned some away
/// before, goes on before it tries one more.
const LIMIT_AGAIN: Duration = Duration::from_secs(10);

/// Connections opened again after others ended before the download did (`supervise`): when the
/// next are, those opened last, how long the wait after them is, and how many a round opens
/// above what the server is known to allow.
struct Refill {
    at: Option<tokio::time::Instant>,
    wait: Duration,
    opened: Vec<WorkerId>,
    step: u32,
}

impl Default for Refill {
    fn default() -> Self {
        Refill {
            at: None,
            wait: REFILL_FIRST,
            opened: Vec::new(),
            step: 1,
        }
    }
}

impl Refill {
    /// A connection ended with `status` while the download goes on: one in its place after the
    /// wait, unless it ended with nothing left to take.
    fn ended(&mut self, status: &ConnStatus) {
        if !matches!(status, ConnStatus::Finished) && self.at.is_none() {
            self.at = Some(tokio::time::Instant::now() + self.wait);
        }
    }

    /// The next round after this one: when the connections opened last round got data, soon, and
    /// twice as many above the server's known limit (a server that takes them all again has them
    /// back in a few rounds); when none did (a real limit turned them away), one, after twice the
    /// wait (up to [`REFILL_MOST`]).
    fn learn(&mut self, got: impl Fn(WorkerId) -> u64) {
        if self.opened.is_empty() {
            return;
        }
        if self.opened.iter().any(|id| got(*id) > 0) {
            self.wait = REFILL_FIRST;
            self.step = (self.step * 2).min(64);
        } else {
            self.wait = (self.wait * 2).min(REFILL_MOST);
            self.step = 1;
        }
        self.opened.clear();
    }
}

/// Run connections until the planner is complete. Respawns a connection when work is left
/// and none is running (e.g. the others retired), and opens again those that ended before the
/// download (`Refill`): a network blip, a server that cut connections or turned extra ones away
/// for a while never leaves the rest of the download on fewer connections.
pub(super) async fn supervise(ctx: Arc<Ctx>, first: Option<Body>) -> Result<(), Error> {
    if let Some(nets) = ctx.nets.clone() {
        return nets::supervise(ctx, nets, first).await;
    }
    let mut set = Workers::new();
    let mut next_id: WorkerId = 0;
    if let Some(body) = first {
        // The probe's body is byte 0 onward: reserve that segment for connection 0 before any
        // other connection can split or take it.
        ctx.shared.with_planner(|p| p.assign(0, None));
        spawn_worker(&mut set, &ctx, 0, Some(body));
        next_id = 1;
    }
    // No more connections than the host is known to allow, beside the other downloads'.
    let host = ctx.host();
    let others = ctx.host_limits().others(&host, ctx.shared.number());
    ctx.shared.asked.begin();
    let mut wanted = ctx.connections();
    let max = ctx.may_have(wanted, 0);
    if let Some(cap) = ctx.host_limits().cap(&host).filter(|_| max < wanted) {
        let theirs = match others {
            0 => String::new(),
            n => format!(", {n} of them in use by other downloads"),
        };
        ctx.shared.event(format!(
            "{host} allows {cap} connection(s) (learned){theirs}"
        ));
    }
    // Several servers: the main one takes no more than it allows, the others the rest.
    if max < wanted {
        ctx.sources.main().cap.store(max, Ordering::Relaxed);
    }
    // A small file starts with fewer connections (one per INITIAL_PIECE): opened all at once
    // they would cut it into slivers and fetch some twice (benchmark 2026-10-30: 256 KiB took
    // 13-19 requests; IDM, which ramps up in waves, took 4). Later splits still go down to
    // `min_split` as connections free up.
    let (size, left, parts) = ctx
        .shared
        .with_planner(|p| (p.size(), p.size() - p.downloaded(), p.parts_left()));
    // A resume counts what is left, and a connection for each part of it.
    let by_size = u32::try_from(left.div_ceil(INITIAL_PIECE).max(parts as u64));
    let by_size = by_size.unwrap_or(u32::MAX).max(1);
    let mut max = max.min(by_size).max(1);
    // With other servers in, as many as they and the main one allow together.
    let wanted_now = |ctx: &Ctx, wanted: u32| {
        let most = match ctx.sources.is_multi() {
            true => ctx.sources.workers(wanted),
            false => wanted,
        };
        most.min(by_size).max(1)
    };
    if ctx.sources.is_multi() {
        max = max.max(wanted_now(&ctx, wanted));
    }
    // Those told to end (`Number::leave`) count no more.
    let running = |ctx: &Ctx, set: &Workers| {
        let all = set.len() as u32;
        all.saturating_sub(ctx.shared.asked.leaving())
    };
    // A POST the server hasn't shown to take ranges: one connection, until a 206 says the
    // others may follow (a second POST may do the form's work twice). A GET whose first answer
    // didn't offer ranges (no `Accept-Ranges: bytes`): one range request beside it first, not
    // all of them at once, each answered with the whole file until it is dropped (Cloudflare's
    // speed test, 2026-11-27: 7 such answers competed with the first one at the start).
    let mut held = ctx.wait_for_ranges;
    let alone = ctx.target().post.is_some() || (ctx.browser.is_some() && next_id == 0);
    let first_wave = if alone { 1 } else { 2 };
    // A small file: the first connection alone until its pace is known (`ramp`). Not with
    // several servers (a Metalink's): each is tried from the start (and one that fails is
    // left out, `Sources::drop_source`) whatever the file's size.
    let started = tokio::time::Instant::now();
    let ramps = next_id == 1 && !held && max > 1 && size <= RAMP_SIZE && !ctx.sources.is_multi();
    let mut ramp = ramps.then(|| Ramp::new(&ctx, started));
    let first_count = match (held, &ramp) {
        (true, _) => first_wave.min(max),
        (false, Some(_)) => 1,
        (false, None) => max,
    };
    // Opened together, they share what is left equally, each asking for its own part alone.
    if ramp.is_none() {
        ctx.shared
            .with_planner(|p| p.share(max as usize, 0, INITIAL_PIECE));
    }
    while next_id < first_count {
        spawn_worker(&mut set, &ctx, next_id, None);
        next_id += 1;
    }
    let mut last_err = None;
    let mut refill = Refill::default();
    // Held back by what the host allowed before, or by the other downloads there: looked at
    // again in a while, as limits go up and downloads end.
    if ramp.is_none() && !ctx.sources.is_multi() && max < wanted.min(by_size) {
        let soon = if others > 0 {
            REFILL_FIRST
        } else {
            LIMIT_AGAIN
        };
        refill.at = Some(started + soon);
    }
    loop {
        let far = started + Duration::from_secs(86_400);
        let joined = tokio::select! {
            joined = set.join_next() => match joined {
                Some(joined) => joined,
                None => break,
            },
            () = ctx.range_answered.notified(), if held => {
                held = false;
                while next_id < max {
                    spawn_worker(&mut set, &ctx, next_id, None);
                    next_id += 1;
                }
                continue;
            }
            () = tokio::time::sleep_until(ramp.as_ref().map_or(far, |r| r.at)), if ramp.is_some() => {
                let Some(want) = ramp.as_mut().and_then(|r| r.look(&ctx, max)) else {
                    continue; // it looks again
                };
                let pace = ramp.take().map_or(0.0, |r| r.pace);
                let more = want.saturating_sub(set.len() as u32);
                if more > 0 {
                    ctx.shared.event(format!("Opening {more} more connection(s)"));
                    // Equal shares of what is left, the first connection's larger by what it
                    // receives while the others' requests wait.
                    let head = (pace * ctx.ttfb.as_secs_f64()) as u64;
                    ctx.shared
                        .with_planner(|p| p.share(want as usize, head, INITIAL_PIECE));
                }
                for _ in 0..more {
                    spawn_worker(&mut set, &ctx, next_id, None);
                    next_id += 1;
                }
                continue;
            }
            // Another server came in (`crate::sources`): the connections it makes room for.
            () = ctx.sources.changed.notified(), if !held => {
                max = max.max(wanted_now(&ctx, wanted));
                if ramp.is_none() {
                    while running(&ctx, &set) < max {
                        spawn_worker(&mut set, &ctx, next_id, None);
                        next_id += 1;
                    }
                }
                continue;
            }
            // Another number of connections was chosen (`Download::set_connections`).
            () = ctx.shared.asked.changed.notified() => {
                let now = ctx.connections();
                if now == wanted {
                    continue;
                }
                ctx.shared
                    .event(format!("At most {now} connection(s) from now on, {wanted} before"));
                wanted = now;
                let main = ctx.may_have(now, 0);
                ctx.sources.main().cap.store(main, Ordering::Relaxed);
                let want = wanted_now(&ctx, wanted);
                max = match ctx.sources.is_multi() {
                    true => want,
                    false => ctx.may_have(want, 0),
                };
                let on = running(&ctx, &set);
                if on > want {
                    ctx.let_go(on - want);
                } else if on < want {
                    // Opened at once, as those that ended are opened again.
                    refill.at = Some(tokio::time::Instant::now());
                }
                continue;
            }
            // Connections that ended before the download, opened again (`Refill`).
            () = tokio::time::sleep_until(refill.at.unwrap_or(far)),
                if refill.at.is_some() && !held && ramp.is_none() =>
            {
                refill.at = None;
                refill.learn(|id| {
                    let mut got = 0;
                    ctx.shared.conn(id, |c| got = c.downloaded);
                    got
                });
                let wanted = wanted_now(&ctx, wanted);
                let on = running(&ctx, &set);
                let room = ctx.may_have(wanted, refill.step).saturating_sub(on);
                if room > 0 && !ctx.shared.with_planner(|p| p.is_complete()) {
                    ctx.shared.event(format!("Opening {room} more connection(s)"));
                    for _ in 0..room {
                        refill.opened.push(next_id);
                        spawn_worker(&mut set, &ctx, next_id, None);
                        next_id += 1;
                    }
                }
                // Fewer than it wants: another round after the wait (more above a learned cap each
                // time they are taken, until the server's real limit or what it wants).
                if running(&ctx, &set) < wanted {
                    refill.at = Some(tokio::time::Instant::now() + refill.wait);
                }
                continue;
            }
        };
        let (id, ended) = joined.expect("worker panicked");
        ctx.shared.asked.ended(id);
        match ended {
            Err(e) if e.is_fatal() => {
                stop_connections(&ctx, &mut set).await;
                return Err(e);
            }
            Err(e) => last_err = Some(e),
            Ok(()) => {}
        }
        let complete = ctx.shared.with_planner(|p| p.is_complete());
        // Every byte is in: the connections still asking (a retry under way, an answer late on
        // a busy machine) have nothing left to fetch. Stopped now, a late answer can't start
        // the download over (#136: a server without ranges sent the whole file twice).
        if complete {
            stop_connections(&ctx, &mut set).await;
            break;
        }
        if set.is_empty() {
            if let Some(e) = last_err.take() {
                return Err(e); // the last connection exhausted its retries
            }
            spawn_worker(&mut set, &ctx, next_id, None);
            next_id += 1;
        } else {
            // It ended while others go on: one in its place later, unless it ended with nothing
            // left to take.
            let mut status = ConnStatus::Finished;
            ctx.shared.conn(id, |c| status = c.status.clone());
            refill.ended(&status);
        }
    }
    Ok(())
}

/// The looks at a small file's first connection before the others open (`RAMP_SIZE`, `ramp`):
/// the first half a look after the start (`look`: half its time to first byte, `RAMP_LOOK_MIN`
/// to `RAMP_LOOK_MAX`), then one each half look until the pace says how many, or the file is in.
/// The pace is the slowest since an earlier look (`slowest`), never since the start: what the
/// server sent before reading began comes at once, an answer kept unread while the file's
/// information window was open, or while a busy machine opened the file. Counted as pace from
/// the start, it made a server slow to answer and slow to send look fast enough to finish on one
/// connection before another could start, and the download stayed on one (CI on a busy machine,
/// 2026-12-05: 4 MiB at 512 KB/s, answers 1 s late, read 2 s after the answer: 6 s on one
/// connection).
pub(super) struct Ramp {
    /// When it looks next.
    pub(super) at: tokio::time::Instant,
    /// The looks so far: when, and what the download had received then (the first always kept).
    seen: Vec<(tokio::time::Instant, u64)>,
    /// Between two looks.
    every: Duration,
    /// It said one connection is enough (told once).
    told: bool,
    /// The first connection's pace when the others were decided on, bytes/s; 0 unknown.
    pub(super) pace: f64,
}

/// The looks a `Ramp` keeps, the first and the latest (it looks every 25-200 ms while one
/// connection is enough).
const RAMP_SEEN: usize = 32;

impl Ramp {
    pub(super) fn new(ctx: &Ctx, started: tokio::time::Instant) -> Ramp {
        let look = (ctx.ttfb / 2).clamp(RAMP_LOOK_MIN, RAMP_LOOK_MAX);
        Ramp {
            at: started + look / 2,
            seen: Vec::new(),
            every: look / 2,
            told: false,
            pace: 0.0,
        }
    }

    /// How many connections the download has, once decided; `None` to look again at `at`.
    pub(super) fn look(&mut self, ctx: &Ctx, max: u32) -> Option<u32> {
        let now = tokio::time::Instant::now();
        let got = ctx.shared.got.load(Ordering::Relaxed);
        self.at = now + self.every;
        let Some(&(then, before)) = self.seen.first() else {
            self.seen.push((now, got));
            return None; // the first look: where the pace is measured from
        };
        if got >= ctx.size {
            return Some(1);
        }
        // Nothing for as long as a new connection takes to start (two looks at least) is a
        // first connection stuck: all of them.
        let patience = ctx.ttfb.max(self.every * 2);
        if got == before {
            if got == 0 || now - then >= patience {
                return Some(max);
            }
            return None;
        }
        let (received, over) = slowest(&self.seen, now, got, self.every * 2, patience);
        if self.seen.len() == RAMP_SEEN {
            self.seen.remove(1);
        }
        self.seen.push((now, got));
        let want = ramp(max, ctx.size - got, received, over, ctx.ttfb);
        if want > 1 {
            self.pace = received as f64 / over.as_secs_f64().max(1e-3);
            return Some(want);
        }
        if !self.told {
            self.told = true;
            ctx.shared
                .event("One connection: it finishes sooner than another would start");
        }
        None
    }
}

/// The slowest pace the looks `seen` show at `now`, with `got` received by then: what arrived
/// since the first look, or since a later one at least `span` ago; a span in which nothing
/// arrived counts once it lasts `patience`. A pile that came at once and was still coming in at
/// the first look (a slow disk, a busy machine) is out of the spans that begin after it, and
/// short gaps and bursts of a busy machine are in no span of their own. Received and over how
/// long.
fn slowest(
    seen: &[(tokio::time::Instant, u64)],
    now: tokio::time::Instant,
    got: u64,
    span: Duration,
    patience: Duration,
) -> (u64, Duration) {
    seen.iter()
        .enumerate()
        .map(|(i, &(at, then))| (i, got.saturating_sub(then), now - at))
        .filter(|&(i, received, over)| {
            i == 0 || (over >= span && (received > 0 || over >= patience))
        })
        .map(|(_, received, over)| (received, over))
        .min_by(|a, b| {
            let pace = |(r, o): &(u64, Duration)| *r as f64 / o.as_secs_f64().max(1e-3);
            pace(a).total_cmp(&pace(b))
        })
        .unwrap_or((got, Duration::ZERO))
}

/// How many connections a small file gets with `rest` bytes still to come, its first connection
/// having received `received` bytes in `over` (`Ramp`): one while that connection, at that pace,
/// finishes the rest within two of its times to first byte (`setup`: a new connection would only
/// start by then; measured 2026-11-27 by the video work: TikTok's CDN answers a new connection in
/// 1.3 s, and 1.3 MB took 1.6 s on one connection, 3.7 s on eight); else one for each part of
/// the rest that a connection would receive while a new one waits for its first byte, at most
/// `max`.
pub(super) fn ramp(max: u32, rest: u64, received: u64, over: Duration, setup: Duration) -> u32 {
    let pace = received as f64 / over.as_secs_f64().max(1e-3);
    let setup = setup.as_secs_f64();
    if rest == 0 {
        return 1;
    }
    if pace <= 0.0 {
        return max;
    }
    if rest as f64 / pace <= 2.0 * setup {
        return 1;
    }
    let each = (pace * setup).max(1.0);
    ((rest as f64 / each).ceil() as u32).clamp(1, max)
}

/// Stop the connections still running, and wait until each has. They are told to stop, not
/// aborted: a connection aborted in a blocking read or write of the part file (the check of
/// its overlap, a write) leaves that call running, with the file open, after the download has
/// ended. A finished download then failed with "part file still in use", the rename's handle
/// still taken (#201: a connection taken over in its overlap check, on a busy machine), and a
/// stopped one went on writing after it had returned. Every wait of a connection ends on its
/// token, and a blocking call only takes as long as one read or write.
pub(super) async fn stop_connections(ctx: &Ctx, set: &mut Workers) {
    ctx.cancel.cancel();
    while set.join_next().await.is_some() {}
}

#[cfg(test)]
mod refill_tests {
    use super::*;

    /// A connection that ended with nothing left to take has none in its place; one that failed
    /// has, after the wait. While those opened again are taken, the rounds come soon and open
    /// twice as many; while a real limit turns them away, one at a time, ever more slowly.
    #[test]
    fn rounds_grow_while_taken_and_slow_down_while_refused() {
        let mut r = Refill::default();
        r.ended(&ConnStatus::Finished);
        assert!(r.at.is_none(), "nothing left to take");
        r.ended(&ConnStatus::Failed(Error::ShortBody));
        assert!(r.at.is_some(), "a failed one is opened again");
        r.opened = vec![5];
        r.learn(|_| 1000);
        assert_eq!((r.step, r.wait), (2, REFILL_FIRST));
        r.opened = vec![6, 7];
        r.learn(|id| if id == 7 { 10 } else { 0 });
        assert_eq!((r.step, r.wait), (4, REFILL_FIRST), "one taken is enough");
        r.opened = vec![8];
        r.learn(|_| 0);
        assert_eq!((r.step, r.wait), (1, REFILL_FIRST * 2));
        for n in 9..20 {
            r.opened = vec![n];
            r.learn(|_| 0);
        }
        assert_eq!((r.step, r.wait), (1, REFILL_MOST));
        // Nothing opened this round: nothing learnt.
        r.learn(|_| 1000);
        assert_eq!((r.step, r.wait), (1, REFILL_MOST));
    }

    /// A small file's connections from its first one's pace: one while it finishes within two
    /// of its times to first byte, else enough for the rest. What piled up unread before the
    /// first look isn't pace: the same server measured from the start (1 MiB that came at once,
    /// then 512 KB/s for 200 ms) looked fast enough for one connection; measured from the first
    /// look, it gets six.
    #[test]
    fn a_small_file_opens_connections_by_its_pace() {
        let ms = Duration::from_millis;
        let second = Duration::from_secs(1);
        // 1.3 MB from a CDN 1.3 s slow to answer, 4 MB/s: one finishes first.
        assert_eq!(ramp(8, 1_000_000, 400_000, ms(100), ms(1300)), 1);
        // 3 MB at 512 KB/s, a second to answer: each new one brings 512 KB, so six.
        assert_eq!(ramp(8, 3_000_000, 51_200, ms(100), second), 6);
        // Nothing received in the time: all of them; nothing left: one.
        assert_eq!(ramp(8, 3_000_000, 0, ms(100), second), 8);
        assert_eq!(ramp(8, 0, 51_200, ms(100), second), 1);
        // The pile counted as pace: 1 MiB + 100 KB in 200 ms looks like 5.6 MB/s.
        let rest = (4 << 20) - (1 << 20) - 102_400;
        assert_eq!(ramp(8, rest, (1 << 20) + 102_400, ms(200), second), 1);
        // Measured from the first look (the pile read by then): 512 KB/s.
        assert_eq!(ramp(8, rest, 51_200, ms(100), second), 6);
    }

    /// The pace from the looks: the slowest since the first look or a later one a span ago. A
    /// pile still coming in at the first look passes for speed in the span from the first look,
    /// not in those that begin after it; a gap counts once it lasts `patience`.
    #[test]
    fn the_pace_is_the_slowest_since_an_earlier_look() {
        let ms = Duration::from_millis;
        let t0 = tokio::time::Instant::now();
        let span = ms(400);
        let patience = Duration::from_secs(1);
        // Looks every 200 ms: a pile still coming in after the first look, then about 500 KB/s.
        let seen = [
            (t0, 0),
            (t0 + ms(200), 900_000),
            (t0 + ms(400), 1_100_000),
            (t0 + ms(600), 1_190_000),
        ];
        // At 1 s, 1.4 MB in: since the first look 1.4 MB/s, since the second 625 KB/s, since the
        // third 500 KB/s, since the fourth 525 KB/s.
        assert_eq!(
            slowest(&seen, t0 + ms(1000), 1_400_000, span, patience),
            (300_000, ms(600))
        );
        // Only the first look yet: what came since it.
        assert_eq!(
            slowest(&seen[..1], t0 + ms(200), 900_000, span, patience),
            (900_000, ms(200))
        );
        // Nothing since the fourth look: 400 ms of it isn't a span of its own, a second is.
        let gap = |at| slowest(&seen, at, 1_190_000, span, patience);
        assert_eq!(gap(t0 + ms(1000)), (90_000, ms(600)));
        assert_eq!(gap(t0 + ms(1600)), (0, ms(1000)));
    }
}
