//! A choice's streams downloaded with the engine, one after another, each followed to its end.

use std::sync::atomic::AtomicU64;
use std::time::Instant;

use super::*;

/// How long a stream may go without a byte (its first, or the next) before its address is taken
/// for a dead one. The engine would go on asking it with its long timeouts and retries: minutes
/// of "Connecting..." on the same address, from a server that takes the connection and never
/// answers, or stops answering midway (an ISP's YouTube cache that hangs: its answers come in
/// 0.1 to 3 s, its hangs last 7 to 15 s and more, measured 2026-12-06). The stream is asked of
/// another server the site lists for it instead (`mn`, [`crate::servers::alternatives_of`]),
/// then at a fresh address from the page (`relink`), and the download fails with the reason
/// after that. What came before is kept: the stream goes on from it.
static STALL_MS: AtomicU64 = AtomicU64::new(8_000);

/// Tests only: how long a stream may go without a byte ([`STALL_MS`]).
#[doc(hidden)]
pub fn stall_after(d: Duration) {
    STALL_MS.store(d.as_millis() as u64, Ordering::Relaxed);
}

fn stall_limit() -> Duration {
    Duration::from_millis(STALL_MS.load(Ordering::Relaxed))
}

/// How long a stream's address may be asked of the page (the look-up runs) before the wait
/// counts as the server's silence again.
const ASKING: Duration = Duration::from_secs(90);

/// How long a stream waits for its first byte before the next server the site lists for it is
/// asked whether it answers: when it does, at once, the stream goes there (a cache that hangs
/// costs seconds, not [`stall_limit`]). A working server's first byte comes in 0.1 to 0.9 s
/// (YouTube, measured 2026-12-06).
const HEDGE: Duration = Duration::from_secs(2);

/// How long that server has to answer.
const PROBE: Duration = Duration::from_secs(2);

/// The most fresh addresses a stream asks the page for in one run when its servers go quiet
/// (each a look-up the site counts: a burst of them gets a home's address a bot check), however
/// much came in between.
const FRESH: u32 = 2;

/// How long a stream's last address (no other server left, a fresh address asked already) may
/// stay silent before the download fails: a slow server is given longer than a swap needs.
fn last_limit() -> Duration {
    stall_limit() * 4
}

/// How long a stream's try waits for bytes, and the address that may stand in for it.
struct Wait<'a> {
    limit: Duration,
    /// The stream's address on the next server the site lists for it.
    hedge: Option<&'a Url>,
}

/// Whether `url` answers a stream's request (`headers`, its first byte) within [`PROBE`].
fn answers(engine: &Engine, url: &Url, headers: &[(String, String)]) -> bool {
    asked_for(engine, url, headers, 1).is_some_and(|s| s.is_success())
}

/// What `url` answers, within [`PROBE`], when its first `len` bytes are asked for.
fn asked_for(
    engine: &Engine,
    url: &Url,
    headers: &[(String, String)],
    len: u64,
) -> Option<reqwest::StatusCode> {
    let mut asked = header_map(headers);
    asked.insert(
        reqwest::header::RANGE,
        HeaderValue::from_str(&format!("bytes=0-{}", len - 1)).ok()?,
    );
    // The person's own cookies for it (Options → Sites Logins), as the download would send.
    if let Some(jar) = &engine.opts.cookies {
        jar.attach(&mut asked, url);
    }
    // The client is made inside the engine's runtime, as its connections need.
    engine.handle.block_on(async {
        let client = mdm_engine::http_client(&engine.opts, url).ok()?;
        let sent = client.get(url.clone()).headers(asked).send();
        tokio::time::timeout(PROBE, sent)
            .await
            .ok()
            .and_then(Result::ok)
            .map(|r| r.status())
    })
}

/// The size a server that refuses a whole file is asked for at a time: some give theirs out in
/// small pieces only (Bilibili's, as their own player asks).
const PIECE: u64 = 1 << 20;

/// The servers found so, for the rest of the session: asked so from the start.
static SMALL: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A server's name and port.
fn server(url: &Url) -> String {
    let port = url.port_or_known_default().unwrap_or_default();
    format!("{}:{port}", url.host_str().unwrap_or("?"))
}

fn small(url: &Url) -> bool {
    let known = SMALL.lock().unwrap_or_else(|e| e.into_inner());
    known.contains(&server(url))
}

fn remember_small(url: &Url) {
    let (mut known, server) = (SMALL.lock().unwrap_or_else(|e| e.into_inner()), server(url));
    if !known.contains(&server) {
        // (A site has a handful of them.)
        if known.len() >= 100 {
            known.remove(0);
        }
        known.push(server);
    }
}

/// Whether `e` is a server's refusal, which may be of the whole file only.
fn refusal(e: &mdm_engine::Error) -> bool {
    use mdm_engine::Error as E;
    matches!(e, E::BotCheck | E::LinkExpired) || matches!(e, E::Status(s) if s.as_u16() == 403)
}

/// How following a stream's engine download ended.
enum Followed {
    Ended(DlState),
    /// Nothing came from its address in time: the download is cancelled. `got`: bytes came
    /// from it before it went quiet; `early`: the server standing in for it answers ([`HEDGE`]).
    Stalled {
        got: bool,
        early: bool,
    },
}

/// Download `plan`'s streams with the engine, one after another, each over every connection it
/// may open, into the files yt-dlp looks for. A stream already whole is kept; one with a resume
/// state continues (its address asked for again through `relink`). `page` stands for every
/// stream's address in the list and the resume state (its own address expires). A stream whose
/// address sends nothing at all is asked elsewhere ([`STALL_MS`]).
pub fn fetch(
    plan: &Plan,
    engine: &Engine,
    page: &Url,
    relink: &Relink,
    current: &Current,
    report: &dyn Report,
) -> Fetched {
    let mut known: Vec<Option<u64>> = vec![None; plan.streams.len()];
    // Servers that sent nothing, each with the one that stands in for it.
    let mut instead: Vec<(String, String)> = Vec::new();
    for (i, s) in plan.streams.iter().enumerate() {
        if report.stopped() {
            return Fetched::Stopped;
        }
        // An earlier run's files under their former names (`.mdm.*`) go on as today's.
        mdm_engine::state::migrate_legacy(&s.path);
        let state = mdm_engine::state::state_path(&s.path);
        // Whole already (an earlier run's, its merge not done): yt-dlp takes it as it is.
        if !state.exists() && s.path.is_file() {
            known[i] = std::fs::metadata(&s.path).ok().map(|m| m.len());
            continue;
        }
        if let Some(dir) = s.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if !wait::until(s.available_at, &plan.label(i), report) {
            return Fetched::Stopped;
        }
        if matches!(s.kind, Kind::Hls { .. } | Kind::Dash(_)) {
            match fetch_pieces(plan, i, &mut known, engine, relink, current, report) {
                Fetched::Done => continue,
                other => return other,
            }
        }
        let mut stream = s.clone();
        // A server found hanging for an earlier stream: this one goes to its stand-in too.
        let stand_in = stream
            .url
            .host_str()
            .and_then(|host| instead.iter().find(|(h, _)| h == host))
            .map(|(_, alt)| alt.clone());
        if let Some(alt) = stand_in {
            let _ = stream.url.set_host(Some(&alt));
        }
        if matches!(stream.kind, Kind::File { chunk: None }) && small(&stream.url) {
            stream.kind = Kind::File { chunk: Some(PIECE) };
        }
        // What the engine began without keeping a state of it goes; a state is gone on from.
        let tidy = || {
            if !mdm_engine::state::state_path(&s.path).exists() {
                mdm_engine::naming::remove_files_of(&s.path);
            }
        };
        let mut tried: Vec<String> = stream
            .url
            .host_str()
            .map(str::to_owned)
            .into_iter()
            .collect();
        let mut relinked = false;
        let mut fresh = 0u32;
        loop {
            let next = crate::servers::alternatives_of(&stream.url)
                .into_iter()
                .find(|a| !tried.contains(a));
            let last = relinked || fresh >= FRESH;
            let limit = if next.is_none() && last {
                last_limit()
            } else {
                stall_limit()
            };
            let hedge = next.and_then(|alt| {
                let mut u = stream.url.clone();
                u.set_host(Some(&alt)).ok().map(|()| u)
            });
            let wait = Wait {
                limit,
                hedge: hedge.as_ref(),
            };
            let ended = fetch_file(
                plan, i, &stream, &mut known, engine, page, relink, current, report, wait,
            );
            let (got, early) = match ended {
                Ok(()) => break,
                Err(Ended::Other(out)) => return out,
                // Refused as a whole: asked for a small piece of itself, a server that gives it
                // out so answers, and the stream comes in such pieces.
                Err(Ended::Refused(e)) => {
                    if asked_for(engine, &stream.url, &stream.headers, PIECE)
                        != Some(reqwest::StatusCode::PARTIAL_CONTENT)
                    {
                        return Fetched::Failed(e);
                    }
                    report.note(format!(
                        "{}{} gives it out in small pieces only; asking for one at a time",
                        plan.label(i),
                        stream.url.host_str().unwrap_or("?")
                    ));
                    remember_small(&stream.url);
                    stream.kind = Kind::File { chunk: Some(PIECE) };
                    tidy();
                    continue;
                }
                Err(Ended::Stalled { .. }) if report.stopped() => return Fetched::Stopped,
                Err(Ended::Stalled { got, early }) => (got, early),
            };
            tidy();
            let host = stream.url.host_str().unwrap_or("?").to_owned();
            let secs = if early { HEDGE } else { limit }.as_secs_f32();
            let alternatives = crate::servers::alternatives_of(&stream.url);
            // Bytes came before it went quiet: every server is worth asking again.
            if got {
                tried = vec![host.clone()];
                relinked = false;
            }
            // Neither this server nor any other of the stream's takes a connection: the network
            // is down. Waited for, as the engine waits, rather than every server tried in vain.
            // All asked at once: a server that can't be reached takes its whole time to say so.
            let up = || {
                std::thread::scope(|sc| {
                    let checks: Vec<_> = std::iter::once(&host)
                        .chain(&alternatives)
                        .map(|h| sc.spawn(move || crate::servers::alive(h)))
                        .collect();
                    checks.into_iter().any(|c| c.join().unwrap_or(false))
                })
            };
            if !early && !up() {
                report.note(format!(
                    "{}{host} can't be reached; waiting for the network to come back",
                    plan.label(i)
                ));
                let since = Instant::now();
                while !up() {
                    if report.stopped() {
                        return Fetched::Stopped;
                    }
                    if since.elapsed() >= patience() {
                        return Fetched::Failed(format!(
                            "{host} couldn't be reached for {} minutes",
                            patience().as_secs() / 60
                        ));
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
                continue;
            }
            let quiet = if got {
                format!("{host} stopped sending for {secs:.0} s")
            } else {
                format!("nothing came from {host} in {secs:.0} s")
            };
            let alt = alternatives.into_iter().find(|a| !tried.contains(a));
            if let Some(alt) = alt
                && stream.url.set_host(Some(&alt)).is_ok()
            {
                let asking = if early {
                    format!("{alt} answers; going there")
                } else {
                    format!("asking {alt} instead")
                };
                report.note(format!("{}{quiet}; {asking}", plan.label(i)));
                tried.push(alt.clone());
                instead.retain(|(h, _)| *h != host);
                instead.push((host, alt));
                continue;
            }
            // (Bytes that came give the stream another fresh address, up to [`FRESH`].)
            if relinked || fresh >= FRESH {
                return Fetched::Failed(format!(
                    "the media server {host} sent nothing in {secs:.0} s, nor did the other \
                     addresses tried for this stream"
                ));
            }
            relinked = true;
            fresh += 1;
            report.note(format!(
                "{}{quiet}; asking the page for a fresh address",
                plan.label(i)
            ));
            match relink(&s.format_id).map(|f| stream_of(&f)) {
                Ok(Some(fresh)) => {
                    if !wait::until(fresh.available_at, &plan.label(i), report) {
                        return Fetched::Stopped;
                    }
                    stream.url = fresh.url;
                    stream.headers = fresh.headers;
                    tried = stream
                        .url
                        .host_str()
                        .map(str::to_owned)
                        .into_iter()
                        .collect();
                }
                Ok(None) => {
                    return Fetched::Failed(format!(
                        "the page gave no address for format {}",
                        s.format_id
                    ));
                }
                Err(e) => return Fetched::Failed(e),
            }
        }
    }
    Fetched::Done
}

/// How a stream's download ended short of its file.
enum Ended {
    /// Nothing came from its address in time ([`Followed::Stalled`]).
    Stalled {
        got: bool,
        early: bool,
    },
    /// Its server refused the whole file (why): perhaps not a piece of it.
    Refused(String),
    Other(Fetched),
}

/// Stream `i` of `plan` (`s`: its address now) downloaded by the engine into its file, as long
/// as bytes come (`wait`).
#[allow(clippy::too_many_arguments)]
fn fetch_file(
    plan: &Plan,
    i: usize,
    s: &Stream,
    known: &mut [Option<u64>],
    engine: &Engine,
    page: &Url,
    relink: &Relink,
    current: &Current,
    report: &dyn Report,
    wait: Wait<'_>,
) -> Result<(), Ended> {
    let state = mdm_engine::state::state_path(&s.path);
    let chunk = match &s.kind {
        Kind::File { chunk } => *chunk,
        Kind::Hls { .. } | Kind::Dash(_) => None,
    };
    let mut opts = engine.opts.clone();
    opts.unlocker = Some(Arc::new(StreamLink::new(s, relink.clone())));
    opts.request_cap = chunk;
    opts.speed_limit = current.limit();
    // yt-dlp's headers are the stream's: no other User-Agent, address, type or form.
    if let Some((_, ua)) = s
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
    {
        opts.speak_as(ua.clone());
    }
    opts.agent_fallback = None;
    opts.browser_final = None;
    opts.expected_type = None;
    opts.post = None;
    opts.checksum = None;
    opts.on_file_created = None;
    let dl = {
        let _rt = engine.handle.enter();
        if state.exists() {
            match Download::resume(state.clone(), HeaderMap::new(), opts.clone()) {
                Ok(dl) => dl,
                Err(e) => {
                    // A state that can't be read (another release's, damaged): the stream
                    // starts again rather than the video failing.
                    report.note(format!(
                        "{}its saved progress can't be continued ({e}); starting it again",
                        plan.label(i)
                    ));
                    mdm_engine::naming::remove_files_of(&s.path);
                    fresh(page, s, opts)
                }
            }
        } else {
            fresh(page, s, opts)
        }
    };
    current.busy.store(true, Ordering::Release);
    *current.dl.lock().unwrap() = Some(dl);
    let probe = wait.hedge.map(|u| move || answers(engine, u, &s.headers));
    let hedge = probe.as_ref().map(|p| p as &dyn Fn() -> bool);
    let followed = follow(plan, i, known, current, report, wait.limit, hedge);
    let dl = current.dl.lock().unwrap().take();
    let out = dl.map(|dl| engine.handle.block_on(dl.wait()));
    current.busy.store(false, Ordering::Release);
    let ended = match followed {
        Followed::Stalled { got, early } => return Err(Ended::Stalled { got, early }),
        Followed::Ended(e) => e,
    };
    match (ended, out) {
        (DlState::Done, Some(Ok(o))) if o.path == s.path => {
            known[i] = Some(o.size);
            Ok(())
        }
        (DlState::Done, Some(Ok(o))) => Err(Ended::Other(Fetched::Failed(format!(
            "the stream was saved as {} instead of {}",
            o.path.display(),
            s.path.display()
        )))),
        (DlState::Cancelled, _) | (_, Some(Err(mdm_engine::Error::Cancelled))) => {
            Err(Ended::Other(Fetched::Stopped))
        }
        (_, Some(Err(e))) if chunk.is_none() && refusal(&e) => Err(Ended::Refused(e.to_string())),
        (_, Some(Err(e))) => Err(Ended::Other(Fetched::Failed(e.to_string()))),
        (_, _) => Err(Ended::Other(Fetched::Failed("the engine stopped".into()))),
    }
}

fn fresh(page: &Url, s: &Stream, opts: mdm_engine::Options) -> Download {
    Download::start(
        Request {
            url: page.clone(),
            headers: HeaderMap::new(),
            dest: Destination::File(s.path.clone()),
        },
        opts,
    )
}

/// Follow stream `i`'s engine download until it ends, reporting the whole choice's progress;
/// Stop cancels it. Its state at the end; stalled (and cancelled) when not one byte came for
/// `limit`, since it began or since the last one, or none came in [`HEDGE`] while `hedge` says
/// the server standing in for it answers.
fn follow(
    plan: &Plan,
    i: usize,
    known: &mut [Option<u64>],
    current: &Current,
    report: &dyn Report,
    limit: Duration,
    hedge: Option<&dyn Fn() -> bool>,
) -> Followed {
    let mut seen = 0u64;
    let mut cancelled = false;
    // Since when nothing came: the start, the last byte, a fresh address.
    let mut quiet = Instant::now();
    // The stream's address asked of the page since then (`StreamLink`): no server's silence.
    let mut asking: Option<Instant> = None;
    // What it had at the last look (a resumed stream's earlier bytes are none of this address').
    let mut had: Option<u64> = None;
    let mut got = false;
    let mut hedged = hedge.is_none();
    loop {
        let Some(s) = current.dl.lock().unwrap().as_ref().map(Download::snapshot) else {
            return Followed::Ended(DlState::Failed);
        };
        let from = seen;
        for e in s.events.iter().filter(|e| e.seq > from) {
            seen = e.seq;
            if e.text.starts_with("Looking the page up again") {
                asking = Some(Instant::now());
            } else if e.text.starts_with("New address") {
                asking = None;
                quiet = Instant::now();
            }
            report.note(e.text.clone());
        }
        if s.size.is_some() {
            known[i] = s.size;
        }
        let sizes = sizes(plan, known);
        let before: u64 = sizes[..i].iter().map(|s| s.unwrap_or(0)).sum();
        let total = sizes.iter().copied().sum::<Option<u64>>();
        let speed: u64 = s.connections.iter().map(|c| c.speed).sum();
        report.progress(
            before + s.downloaded,
            total,
            sizes_exact(plan, known, None),
            speed as f64,
            View {
                segments: segments(&sizes, i, &s.segments),
                connections: s.connections.clone(),
                server: s.server.clone(),
            },
        );
        if matches!(
            s.state,
            DlState::Done | DlState::Failed | DlState::Cancelled
        ) {
            return Followed::Ended(s.state);
        }
        if report.stopped() && !cancelled {
            cancelled = true;
            current.cancel();
        }
        if had.is_some_and(|h| s.downloaded > h) {
            quiet = Instant::now();
            got = true;
        }
        had = Some(s.downloaded);
        // Receiving still, or its bytes all in (the file being finished): nothing to wait for.
        let receiving = matches!(s.state, DlState::Probing | DlState::Downloading)
            && !s.size.is_some_and(|n| s.downloaded >= n);
        let looking = asking.is_some_and(|t| t.elapsed() < ASKING);
        let waiting = !cancelled && receiving && !looking;
        if waiting && !got && !hedged && quiet.elapsed() >= HEDGE {
            hedged = true;
            if hedge.is_some_and(|answers| answers()) {
                // Still nothing after the question (it took a moment): the stream goes there.
                let now = current
                    .dl
                    .lock()
                    .unwrap()
                    .as_ref()
                    .map(|d| d.snapshot().downloaded);
                if now == Some(s.downloaded) {
                    current.cancel();
                    return Followed::Stalled {
                        got: false,
                        early: true,
                    };
                }
            }
        }
        if waiting && quiet.elapsed() >= limit {
            current.cancel();
            return Followed::Stalled { got, early: false };
        }
        // Looked at often until the first bytes, so the window shows them as they come.
        let pace = if got { 200 } else { 20 };
        std::thread::sleep(Duration::from_millis(pace));
    }
}
