//! A stream in pieces (HLS, DASH): listed, downloaded several at once, joined in order.

use super::*;

/// Why a stream's pieces couldn't be listed.
enum Unlisted {
    /// It is yt-dlp's to download.
    Helper(Helper),
    Failed(String),
}

/// The pieces of stream `s` (an HLS playlist fetched and read, DASH's as yt-dlp listed them).
async fn list_pieces(
    s: &Stream,
    opts: &mdm_engine::Options,
) -> Result<Vec<crate::pieces::Piece>, Unlisted> {
    use crate::pieces::Unlisted as U;
    let (extra, extra_key) = match &s.kind {
        Kind::Dash(p) => return Ok(p.clone()),
        Kind::Hls { extra, extra_key } => (extra.as_deref(), extra_key.as_deref()),
        Kind::File { .. } => return Err(Unlisted::Failed("not a stream in pieces".into())),
    };
    let failed = |e: String| Unlisted::Failed(format!("the playlist: {e}"));
    let client = mdm_engine::http_client(opts, &s.url).map_err(|e| failed(e.to_string()))?;
    let resp = client
        .get(s.url.clone())
        .headers(header_map(&s.headers))
        .send()
        .await
        .map_err(|e| failed(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(failed(format!("the server answered {}", resp.status())));
    }
    // Its pieces' addresses are taken from where it ended up, as hlsnative takes them.
    let base = resp.url().clone();
    let text = resp.text().await.map_err(|e| failed(e.to_string()))?;
    crate::pieces::hls(&text, &base, extra, extra_key).map_err(|e| match e {
        U::Live => Unlisted::Helper(Helper::Live),
        U::Protected(_) => Unlisted::Helper(Helper::Protected),
        U::NoPieces => Unlisted::Failed("the playlist lists no pieces".into()),
    })
}

/// Stream `i` of `plan`, in pieces: listed, downloaded several at once into its pieces' folder
/// (a stop keeps the pieces whole), joined into its file. A piece refused has the stream asked of
/// yt-dlp again (`relink`) for today's list.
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
    let list = match engine.handle.block_on(list_pieces(s, &engine.opts)) {
        Ok(l) => l,
        Err(Unlisted::Helper(why)) => return Fetched::Helper(why),
        Err(Unlisted::Failed(e)) => return Fetched::Failed(e),
    };
    let n = list.len();
    let relist: crate::pieces::Relist = {
        let (relink, id, opts) = (relink.clone(), s.format_id.clone(), engine.opts.clone());
        let handle = engine.handle.clone();
        Arc::new(move || {
            let f = relink(&id)?;
            let s =
                stream_of(&f).ok_or_else(|| format!("yt-dlp gave no address for format {id}"))?;
            handle
                .block_on(list_pieces(&s, &opts))
                .map_err(|e| match e {
                    Unlisted::Failed(e) => e,
                    Unlisted::Helper(h) => h.english(),
                })
        })
    };
    let token = CancellationToken::new();
    *current.pieces.lock().unwrap() = Some(token.clone());
    current.busy.store(true, Ordering::Release);
    let shared = Arc::new(crate::pieces::Shared::default());
    let task = engine.handle.spawn(crate::pieces::download(
        list,
        s.path.clone(),
        header_map(&s.headers),
        engine.opts.clone(),
        current.limiter.clone(),
        token.clone(),
        shared.clone(),
        relist,
    ));
    let mut cancelled = false;
    while !task.is_finished() {
        for note in shared.take_notes() {
            report.note(format!("{}{note}", plan.label(i)));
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
        report.note(format!("{}{note}", plan.label(i)));
    }
    *current.pieces.lock().unwrap() = None;
    current.busy.store(false, Ordering::Release);
    match ended {
        Ok(crate::pieces::Ended::Done(size)) => {
            known[i] = Some(size);
            report.note(format!(
                "{}{n} pieces joined into {}",
                plan.label(i),
                s.path.display()
            ));
            Fetched::Done
        }
        Ok(crate::pieces::Ended::Stopped) => Fetched::Stopped,
        Ok(crate::pieces::Ended::Failed(e)) => Fetched::Failed(e),
        Ok(crate::pieces::Ended::KeyRefused(_)) => Fetched::Helper(Helper::KeyRefused),
        Err(_) => Fetched::Failed("the pieces stopped on an internal error".into()),
    }
}
