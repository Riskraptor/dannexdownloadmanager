//! The pieces downloaded: several connections taking pieces from one queue, a failed piece going
//! back into it to be tried again later, the list asked for again when its addresses die, the
//! pieces joined in order at the end.

use super::*;

mod fetch;
mod missing;
mod relist;

use self::fetch::fetch_piece;
use self::missing::{Gone, gone};
use self::relist::{dead, key_relisted, relist};

/// What [`download`] takes.
pub struct Job {
    pub pieces: Vec<Piece>,
    /// The stream's file; its pieces wait in [`folder`] of it.
    pub path: PathBuf,
    /// The headers every request carries; a `Cookie` among them goes to `cookie_host` alone.
    pub headers: HeaderMap,
    /// The host the stream's cookie is for (its playlist's): pieces and keys on another host
    /// get none, as the browser's would.
    pub cookie_host: Option<String>,
    /// The browser that played the stream: each request gets the cookies it keeps for that
    /// request's host (over `headers`' one cookie), as its own requests would.
    pub browser: Option<Browser>,
    /// The engine's options: its client, the limit for all downloads, the connections, retries.
    pub opts: mdm_engine::Options,
    /// The download's own speed limit.
    pub limiter: Arc<Limiter>,
    pub cancel: CancellationToken,
    pub shared: Arc<Shared>,
    pub relist: Relist,
    /// The playlist read again from its server, as it is (an HLS stream's): what a refused key
    /// asks first, its key then asked again (a key server may answer only after a playlist was
    /// read, or once for each).
    pub reread: Option<Relist>,
    /// Where the list was read from (the media playlist), kept with it.
    pub source: Option<Url>,
    /// How long the network may stay down ([`PATIENCE`]; tests take less).
    pub patience: Duration,
}

/// Why a piece didn't come.
enum PieceError {
    /// Its address is refused (401, 403): expired, most likely; the list is asked for again.
    Dead(String),
    /// The server has no such piece (404, 410): its address expired, or it is missing there.
    Gone(String),
    /// The network failed (no connection, one dropped, gone quiet, a piece cut short): tried again
    /// as long as the network is down.
    Network(String),
    /// The server's error (5xx, 429, another status), with its `Retry-After`: tried again a few
    /// times.
    Server(String, Option<Duration>),
    /// A web page came instead of the piece (200 OK): tried again once, then as a dead address.
    Page(String),
    Stopped,
    /// The key the piece is locked with was refused (401, 403, 404, 410).
    KeyRefused(String),
    /// Nothing another try would mend: the disk, a server that can't give a file in parts, too
    /// much of the stream missing.
    Final(String),
}

/// Which piece a connection takes next.
enum Take {
    Piece(usize),
    /// Only pieces waiting to be tried again are left: the earliest is due in that long.
    Wait(Duration),
    Done,
}

/// The pieces still to come: those never taken, from `next` on, and those to try again, each
/// from its time on.
#[derive(Default)]
struct Queue {
    next: usize,
    again: Vec<(Instant, usize)>,
    /// A piece's failures, by kind: the server's, a page's, the network's (for its wait).
    server: HashMap<usize, u32>,
    pages: HashMap<usize, u32>,
    network: HashMap<usize, u32>,
    /// The pieces the server doesn't have, while it has the others (`missing`).
    gone: Gone,
    /// How many bytes a piece that came short had the last time.
    short: HashMap<usize, u64>,
}

/// The keys asked for, by address: their bytes, or why they were refused.
type Keys = HashMap<Url, Result<[u8; 16], String>>;

/// What every connection shares.
struct Run {
    client: reqwest::Client,
    /// The engine's options: the browser-like connection's proxy, DNS and adapter.
    opts: mdm_engine::Options,
    /// The browser-like connection of each server that refused DDM's own and answered it: all of
    /// that server's requests go on it from then on.
    like_browser: Mutex<HashMap<String, Arc<mdm_engine::BrowserConnection>>>,
    /// The list for which it was tried last, by server (once for each, whatever came of it).
    tried_as_browser: tokio::sync::Mutex<HashMap<String, u64>>,
    /// The servers that gave something on DDM's own connection.
    answered: Mutex<HashSet<String>>,
    headers: HeaderMap,
    /// The stream's cookie and the host it goes to.
    cookie: Option<(String, HeaderValue)>,
    /// The browser's cookies, for each request's host.
    browser: Option<Browser>,
    /// The person's own cookies (Options → Sites Logins), each request getting those of its
    /// address after the browser's.
    jar: Option<Arc<mdm_engine::cookies::Jar>>,
    pieces: Mutex<Vec<Piece>>,
    source: Mutex<Option<Url>>,
    /// Bumped when the list is asked again: a piece of an older list asks again with the new.
    generation: AtomicU64,
    queue: Mutex<Queue>,
    /// Each key asked once: what its server gave, or why it refused.
    keys: tokio::sync::Mutex<Keys>,
    /// How often a refused key had its list asked again: the playlist read again, then the
    /// stream asked for again.
    key_relist: tokio::sync::Mutex<u8>,
    /// The list whose refused piece was noted last: one line for all its pieces.
    noted: AtomicU64,
    /// When a byte last came, from any piece (the network's patience counts from it).
    last_byte: Mutex<Instant>,
    dir: PathBuf,
    limiter: Arc<Limiter>,
    global: Option<Arc<Limiter>>,
    cancel: CancellationToken,
    shared: Arc<Shared>,
    max_retries: u32,
    retry_delay: Duration,
    patience: Duration,
    relist: Relist,
    reread: Option<Relist>,
    relisted: tokio::sync::Mutex<(u32, Option<Instant>)>,
    /// Why asking for the list again failed last (the page gone, yt-dlp's words).
    relist_failed: Mutex<Option<String>>,
}

impl Run {
    /// The headers for a request to `url`: the cookies the browser keeps for its host (from its
    /// jar), else the stream's cookie, only to its own host, then the person's own that apply to
    /// it; and to the origin the player's request for the stream went to, what that carried
    /// besides (a site's token header).
    fn headers_for(&self, url: &Url) -> HeaderMap {
        let mut h = self.headers.clone();
        for s in self.browser.as_ref().map_or(&[][..], |b| b.sent_for(url)) {
            if let (Ok(n), Ok(v)) = (
                reqwest::header::HeaderName::from_bytes(s.name.as_bytes()),
                HeaderValue::from_str(&s.value),
            ) {
                h.insert(n, v);
            }
        }
        let jar = self
            .browser
            .as_ref()
            .filter(|b| !b.jar.is_empty())
            .and_then(|b| b.cookie_for(url))
            .and_then(|c| HeaderValue::from_str(&c).ok());
        if let Some(c) = jar {
            h.insert(reqwest::header::COOKIE, c);
        } else if let Some((host, c)) = &self.cookie
            && url.host_str().is_some_and(|u| u.eq_ignore_ascii_case(host))
        {
            h.insert(reqwest::header::COOKIE, c.clone());
        }
        if let Some(jar) = &self.jar {
            jar.attach(&mut h, url);
        }
        h
    }

    /// What a request to `url` carried, for a refusal's line: "with the page's Referer, 2
    /// cookies and 1 header of the player's".
    fn carried(&self, url: &Url) -> String {
        let h = self.headers_for(url);
        let mut what = Vec::new();
        if h.contains_key(reqwest::header::REFERER) {
            what.push("the page's Referer".to_owned());
        }
        let cookies = h
            .get(reqwest::header::COOKIE)
            .and_then(|c| c.to_str().ok())
            .map_or(0, |c| c.split(';').filter(|p| p.contains('=')).count());
        what.push(match cookies {
            0 => "no cookie".to_owned(),
            1 => "1 cookie".to_owned(),
            n => format!("{n} cookies"),
        });
        let sent = self.browser.as_ref().map_or(0, |b| b.sent_for(url).len());
        what.push(match sent {
            0 => "no header of the player's".to_owned(),
            1 => "1 header of the player's".to_owned(),
            n => format!("{n} headers of the player's"),
        });
        let last = what.pop().unwrap_or_default();
        format!("asked with {} and {last}", what.join(", "))
    }

    /// The list and its keys as they are, kept with the pieces.
    fn keep(&self, keys: &HashMap<Url, Result<[u8; 16], String>>) {
        let pieces = self.pieces.lock().unwrap().clone();
        let source = self.source.lock().unwrap().clone();
        save(&self.dir, source.as_ref(), &pieces, keys);
    }

    fn take(&self) -> Take {
        let mut q = self.queue.lock().unwrap();
        let now = Instant::now();
        if let Some(k) = (0..q.again.len())
            .filter(|&k| q.again[k].0 <= now)
            .min_by_key(|&k| q.again[k].0)
        {
            return Take::Piece(q.again.remove(k).1);
        }
        let n = self.pieces.lock().unwrap().len();
        // The network down: no new piece until one that waits comes again (a byte from any
        // piece says it is back, `arrived`).
        let down = self.shared.waiting();
        while !down && q.next < n {
            let i = q.next;
            q.next += 1;
            if !piece_file(&self.dir, i).exists() {
                return Take::Piece(i);
            }
        }
        match q.again.iter().map(|(t, _)| *t).min() {
            Some(t) => Take::Wait(t.saturating_duration_since(now)),
            // New pieces held back while the network is down: not done yet.
            None if down && q.next < n => Take::Wait(Duration::from_millis(250)),
            None => Take::Done,
        }
    }

    /// Piece `i` back in the queue, to be tried again in `wait`.
    fn again(&self, i: usize, wait: Duration) {
        self.queue
            .lock()
            .unwrap()
            .again
            .push((Instant::now() + wait, i));
    }

    /// Piece `i` came short with `got` bytes, as it did the last time: that is all there is of it.
    fn as_before(&self, i: usize, got: u64) -> bool {
        self.queue.lock().unwrap().short.insert(i, got) == Some(got)
    }

    /// Whether `host` gave something on DDM's own connection.
    fn answered(&self, host: &str) -> bool {
        self.answered.lock().unwrap().contains(host)
    }

    /// A byte came: the network is there (said once, after a wait for it).
    fn arrived(&self) {
        *self.last_byte.lock().unwrap() = Instant::now();
        if self.shared.waiting.swap(false, Ordering::Relaxed) {
            self.shared
                .note("The network is back; the pieces go on".into());
        }
    }
}

/// Download `job`'s pieces into its folder (a piece already whole there is kept; the list kept
/// there, and its keys, are taken instead of `job.pieces`), as many at once as the engine gives a
/// file, with the job's headers, under its limiter (the download's own limit) and the engine's
/// (the limit for all downloads, retries); then join them in order into the stream's file.
pub async fn download(job: Job) -> Ended {
    let Job {
        pieces,
        path,
        mut headers,
        cookie_host,
        browser,
        opts,
        limiter,
        cancel,
        shared,
        relist,
        reread,
        source,
        patience,
    } = job;
    let mut dir = folder(&path);
    let old = legacy_folder(&path);
    if !dir.exists() && old.is_dir() {
        // Today's name, where it is (its pieces may be gigabytes).
        dir = mdm_engine::naming::beside(&path, mdm_engine::naming::PIECES);
        let _ = std::fs::rename(&old, &dir);
    }
    if let Err(e) =
        mdm_engine::naming::make_folder_of(&dir).and_then(|()| std::fs::create_dir_all(&dir))
    {
        return Ended::Failed(format!("Cannot make the pieces' folder: {e}"));
    }
    // The list this stream had (an earlier run's): its pieces' addresses and its keys.
    let kept = saved_in(&dir);
    let (pieces, source, keys) = match kept {
        Some(s) => {
            let keys = s.keys();
            (s.pieces, s.source.or(source), keys)
        }
        None => (pieces, source, HashMap::new()),
    };
    let Some(first) = pieces.first() else {
        return Ended::Failed("no pieces".into());
    };
    let client = match mdm_engine::http_client(&opts, &first.url) {
        Ok(c) => c,
        Err(e) => return Ended::Failed(e.to_string()),
    };
    let n = pieces.len();
    // The pieces already whole (an earlier run's).
    {
        let mut each = shared.each.lock().unwrap();
        *each = vec![(0, None); n];
        for (i, slot) in each.iter_mut().enumerate() {
            if let Ok(m) = std::fs::metadata(piece_file(&dir, i)) {
                *slot = (m.len(), Some(m.len()));
                shared.downloaded.fetch_add(m.len(), Ordering::Relaxed);
                shared.whole_bytes.fetch_add(m.len(), Ordering::Relaxed);
                shared.whole.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    let had = shared.whole.load(Ordering::Relaxed);
    if had > 0 {
        shared.note(format!("Resuming: {had} of {n} pieces on disk"));
    }
    let connections = opts.connections().min(n as u32).max(1) as usize;
    shared.note(format!(
        "{n} pieces, {connections} at once, from {}",
        first.url.host_str().unwrap_or("?")
    ));
    *shared.conns.lock().unwrap() = (0..connections)
        .map(|i| ConnView {
            id: i as u32,
            downloaded: 0,
            status: ConnStatus::Connecting,
            speed: 0,
        })
        .collect();
    let cookie = headers.remove(reqwest::header::COOKIE);
    let cookie = match (cookie, cookie_host) {
        (Some(c), Some(host)) => Some((host, c)),
        // No host named: the cookie goes with every request, as given.
        (Some(c), None) => {
            headers.insert(reqwest::header::COOKIE, c);
            None
        }
        _ => None,
    };
    let run = Arc::new(Run {
        client,
        headers,
        cookie,
        browser,
        jar: opts.cookies.clone(),
        pieces: Mutex::new(pieces),
        source: Mutex::new(source),
        generation: AtomicU64::new(0),
        queue: Default::default(),
        keys: tokio::sync::Mutex::new(keys),
        key_relist: Default::default(),
        noted: AtomicU64::new(u64::MAX),
        last_byte: Mutex::new(Instant::now()),
        dir: dir.clone(),
        limiter,
        global: opts.global.clone(),
        like_browser: Default::default(),
        tried_as_browser: Default::default(),
        answered: Default::default(),
        cancel,
        shared: shared.clone(),
        max_retries: opts.max_retries,
        retry_delay: opts.retry_delay,
        patience,
        relist,
        reread,
        relisted: Default::default(),
        relist_failed: Default::default(),
        opts,
    });
    run.keep(&*run.keys.lock().await);
    let mut set = tokio::task::JoinSet::new();
    for c in 0..connections {
        set.spawn(connection(run.clone(), c));
    }
    let mut failure = None;
    while let Some(r) = set.join_next().await {
        match r {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                if failure.is_none() {
                    failure = Some(e);
                }
                run.cancel.cancel();
            }
            Err(_) => failure = Some(PieceError::Server("a connection stopped".into(), None)),
        }
    }
    shared.waiting.store(false, Ordering::Relaxed);
    match failure {
        Some(PieceError::Stopped) => return Ended::Stopped,
        Some(PieceError::Network(e)) => return Ended::Network(e),
        // Refused from the first piece on, with new addresses too: DDM's connection, not they.
        Some(PieceError::Dead(e)) if run.shared.whole.load(Ordering::Relaxed) == 0 => {
            return Ended::Refused(e);
        }
        Some(PieceError::Dead(e) | PieceError::Gone(e) | PieceError::Page(e)) => {
            return Ended::Gone(match run.relist_failed.lock().unwrap().take() {
                Some(why) => format!("{e}; asked again: {why}"),
                None => e,
            });
        }
        Some(PieceError::Server(e, _) | PieceError::Final(e)) => return Ended::Failed(e),
        // Kept: the stream read from the browser goes on from them once its key is handed over
        // (the person plays it again). Where yt-dlp takes over instead, it clears them
        // (video/by_engine.rs: it downloads from the start).
        Some(PieceError::KeyRefused(e)) => return Ended::KeyRefused(e),
        None if run.cancel.is_cancelled() => return Ended::Stopped,
        None => {}
    }
    let left_out = {
        let q = run.queue.lock().unwrap();
        let pieces = run.pieces.lock().unwrap();
        if let Some(said) = q.gone.said(&pieces) {
            shared.note(said);
        }
        q.gone.left_out()
    };
    let joined = tokio::task::spawn_blocking(move || join(&dir, n, &left_out, &path)).await;
    match joined {
        Ok(Ok(size)) => Ended::Done(size),
        Ok(Err(e)) => Ended::Failed(format!("Cannot join the pieces: {e}")),
        Err(_) => Ended::Failed("Cannot join the pieces".into()),
    }
}

/// The pieces in `dir` (`n` of them, but those `left_out`) one after another into `path` (through
/// its part file), then the folder removed. The file's size.
fn join(
    dir: &Path,
    n: usize,
    left_out: &std::collections::BTreeSet<usize>,
    path: &Path,
) -> std::io::Result<u64> {
    use std::io::Write;
    // Beside the pieces (DDM's temporary folder, or where they are), then put in place: a rename,
    // or a checked copy onto another drive.
    let part = dir.with_extension("part");
    let mut out = std::io::BufWriter::new(std::fs::File::create(&part)?);
    let mut size = 0;
    for i in (0..n).filter(|i| !left_out.contains(i)) {
        let mut f = std::fs::File::open(piece_file(dir, i))?;
        size += std::io::copy(&mut f, &mut out)?;
    }
    out.flush()?;
    out.into_inner()
        .map_err(std::io::IntoInnerError::into_error)?
        .sync_all()?;
    if let Err(e) = mdm_engine::naming::place_file(&part, path, &|| false, &|_, _| {}) {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(dir);
    mdm_engine::naming::tidy_folder_of(dir);
    Ok(size)
}

/// The wait before a piece's `failures`th try again: `retry_delay` doubling, at most [`MAX_WAIT`].
/// How often one piece may break off while the network works (bytes came within the last
/// minute) before the stream is given up: about half an hour of tries at the longest waits. An
/// outage brings no bytes, and is waited for as long as PATIENCE says.
const PIECE_BREAKS: u32 = 50;

fn backoff(run: &Run, failures: u32) -> Duration {
    (run.retry_delay * 2u32.saturating_pow(failures.saturating_sub(1).min(10))).min(MAX_WAIT)
}

/// One connection: the next piece from the queue, until none is left.
async fn connection(run: Arc<Run>, c: usize) -> Result<(), PieceError> {
    loop {
        if run.cancel.is_cancelled() {
            return Err(PieceError::Stopped);
        }
        let i = match run.take() {
            Take::Piece(i) => i,
            Take::Done => {
                set_conn(&run, c, |v| {
                    v.status = ConnStatus::Finished;
                    v.speed = 0;
                });
                return Ok(());
            }
            Take::Wait(d) => {
                set_conn(&run, c, |v| {
                    v.status = ConnStatus::Connecting;
                    v.speed = 0;
                });
                tokio::select! {
                    _ = run.cancel.cancelled() => return Err(PieceError::Stopped),
                    _ = tokio::time::sleep(d.clamp(Duration::from_millis(20), Duration::from_secs(1))) => {}
                }
                continue;
            }
        };
        let generation = run.generation.load(Ordering::SeqCst);
        let piece = run.pieces.lock().unwrap()[i].clone();
        set_conn(&run, c, |v| v.status = ConnStatus::Connecting);
        match fetch_piece(&run, c, i, &piece).await {
            Ok(()) => {
                // A piece came whole: the network is there (an empty one says so too).
                run.arrived();
                let mut q = run.queue.lock().unwrap();
                q.network.remove(&i);
                q.server.remove(&i);
            }
            Err(PieceError::Stopped) => return Err(PieceError::Stopped),
            Err(PieceError::Final(e)) => return Err(PieceError::Final(e)),
            Err(PieceError::KeyRefused(e)) => {
                if !unless_stopped(&run, key_relisted(&run, generation, &e)).await? {
                    return Err(PieceError::KeyRefused(e));
                }
                run.again(i, Duration::ZERO);
            }
            Err(PieceError::Dead(e)) => {
                dead(&run, generation, i, &e);
                if !unless_stopped(&run, relist(&run, generation)).await? {
                    return Err(PieceError::Dead(e));
                }
                run.again(i, Duration::ZERO);
            }
            Err(PieceError::Gone(e)) => {
                if unless_stopped(&run, gone(&run, i, &e)).await?? {
                    continue;
                }
                // The server has none of them there any more: their addresses died, like a
                // refusal's.
                dead(&run, generation, i, &e);
                if !unless_stopped(&run, relist(&run, generation)).await? {
                    return Err(PieceError::Gone(e));
                }
                run.again(i, Duration::ZERO);
            }
            Err(PieceError::Page(e)) => {
                let pages = {
                    let mut q = run.queue.lock().unwrap();
                    let n = q.pages.entry(i).or_default();
                    *n += 1;
                    *n
                };
                // Once may be a server's hiccup; twice is an address that no longer serves it.
                if pages >= 2 {
                    dead(&run, generation, i, &e);
                    if !unless_stopped(&run, relist(&run, generation)).await? {
                        return Err(PieceError::Page(e));
                    }
                    run.queue.lock().unwrap().pages.remove(&i);
                }
                run.again(i, run.retry_delay);
            }
            Err(PieceError::Network(e)) => {
                let since = run.last_byte.lock().unwrap().elapsed();
                if since > run.patience {
                    let gone = if since.as_secs() >= 120 {
                        format!("{} minutes", since.as_secs() / 60)
                    } else {
                        format!("{} s", since.as_secs())
                    };
                    return Err(PieceError::Network(format!(
                        "piece {}: {e} (no network for {gone})",
                        i + 1
                    )));
                }
                if !run.shared.waiting.swap(true, Ordering::Relaxed) {
                    run.shared.note(format!(
                        "Piece {}: {e}; waiting for the network to come back",
                        i + 1
                    ));
                }
                let failures = {
                    let mut q = run.queue.lock().unwrap();
                    let n = q.network.entry(i).or_default();
                    *n += 1;
                    *n
                };
                // A piece that breaks off again and again while bytes keep coming (its own, part
                // of the way, or the others'): no outage the patience above would end, but a
                // server that never sends it whole. Given up on, saying so.
                if failures >= PIECE_BREAKS && since < 2 * crate::pieces::MAX_WAIT {
                    return Err(PieceError::Server(
                        format!(
                            "piece {}: {e} ({failures} times, while the network worked)",
                            i + 1
                        ),
                        None,
                    ));
                }
                set_conn(&run, c, |v| {
                    v.status = ConnStatus::Connecting;
                    v.speed = 0;
                });
                run.again(i, backoff(&run, failures));
            }
            Err(PieceError::Server(e, after)) => {
                let failures = {
                    let mut q = run.queue.lock().unwrap();
                    let n = q.server.entry(i).or_default();
                    *n += 1;
                    *n
                };
                if failures > run.max_retries {
                    return Err(PieceError::Server(format!("piece {}: {e}", i + 1), None));
                }
                run.shared
                    .note(format!("Connection {}: {e}; retrying", c + 1));
                let wait = after.unwrap_or_else(|| backoff(&run, failures));
                run.again(i, wait.min(Duration::from_secs(300)));
            }
        }
    }
}

/// `step`, or Stopped as soon as the download is stopped: a list asked for again may take
/// minutes (the page looked up again), and Stop ends the download at once, not after it.
async fn unless_stopped<T>(
    run: &Run,
    step: impl std::future::Future<Output = T>,
) -> Result<T, PieceError> {
    tokio::select! {
        _ = run.cancel.cancelled() => Err(PieceError::Stopped),
        v = step => Ok(v),
    }
}

fn set_conn(run: &Run, c: usize, f: impl FnOnce(&mut ConnView)) {
    if let Some(v) = run.shared.conns.lock().unwrap().get_mut(c) {
        f(v);
    }
}
