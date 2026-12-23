//! A kept download's streams brought in and finished ([`run_saved`]): through the engine and the
//! pieces' downloader, then joined, converted or put in place; a stream DDM read itself asked
//! for again, when its addresses die, by reading its manifest again ([`relink`]), and only then,
//! when yt-dlp is there and the stream was played on a page, from the page.

use std::sync::atomic::{AtomicBool, Ordering};

use super::*;
use crate::streams::{Current, Engine, Fetched, Relink, Report};

/// How a kept download's run ended.
#[derive(Debug)]
pub enum Ran {
    /// The finished file.
    Done(PathBuf),
    Stopped,
    /// yt-dlp's to download (a live stream, a key refused to DDM): why.
    Helper(crate::streams::Helper),
    /// Its English words (the failure is told from them: `video::failure_of`).
    Failed(String),
}

/// `saved`'s streams through the engine (`relink` asks for a dead stream's addresses again),
/// then its finished file (ffmpeg joins and converts). `report` follows it and says when it is
/// stopped; `finishing` is called as the streams are all in.
#[allow(clippy::too_many_arguments)]
pub fn run_saved(
    saved: &Saved,
    engine: &Engine,
    current: &Current,
    relink: &Relink,
    ffmpeg: Option<&Path>,
    report: &dyn Report,
    finishing: &dyn Fn(),
    stop: &AtomicBool,
) -> Ran {
    let plan = saved.plan();
    // The address every stream stands under in the engine's resume state (its own expires).
    let page = saved
        .manifest
        .clone()
        .or_else(|| plan.streams.first().map(|s| s.url.clone()))
        .unwrap_or_else(|| Url::parse("https://localhost/").expect("an address"));
    match crate::streams::fetch(&plan, engine, &page, relink, current, report) {
        Fetched::Done => {}
        Fetched::Stopped => return Ran::Stopped,
        Fetched::Helper(h) => return Ran::Helper(h),
        Fetched::Failed(e) => return Ran::Failed(e),
    }
    if report.stopped() || stop.load(Ordering::SeqCst) {
        return Ran::Stopped;
    }
    finishing();
    // Stopped while that waited (for its subtitles): the pieces stay, for Resume to go on with.
    if stop.load(Ordering::SeqCst) {
        return Ran::Stopped;
    }
    match finish(saved, ffmpeg, stop) {
        Ok(f) => {
            if !matches!(saved.finish, Finish::One) {
                report.note(match &saved.finish {
                    Finish::Merge => "The picture and the sound joined".into(),
                    Finish::Remux => "Put in an MP4 as it is".into(),
                    _ => "The sound converted".into(),
                });
            }
            Ran::Done(f)
        }
        Err(Unfinished::Stopped) => Ran::Stopped,
        Err(Unfinished::Failed(e)) => Ran::Failed(e),
    }
}

/// What asks a stream DDM read for its addresses again.
#[derive(Clone)]
pub struct Again {
    /// The stream's manifest.
    pub manifest: Url,
    pub asked: Asked,
    pub opts: mdm_engine::Options,
    pub handle: tokio::runtime::Handle,
    /// yt-dlp and the page the stream was played on: asked when the manifest itself is dead.
    pub page: Option<(PathBuf, String, Vec<String>)>,
    /// The formats as first read (a picture's height, a sound): what a new reading is matched to.
    pub first: Arc<Mutex<Option<Read>>>,
}

/// Format `id` of the stream as it is today: its manifest read again (the same format, else the
/// one of the same height and kind), else the page through yt-dlp. A page or manifest that is
/// gone is said so (`the page answered 404`), for the person to be told.
pub fn relink(again: &Again, id: &str) -> Result<Value, String> {
    let wanted = again
        .first
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|r| r.formats.iter().find(|f| f.id == id).cloned());
    let matched = |read: &Read| -> Option<Value> {
        read.format_json(id, &again.asked).or_else(|| {
            let w = wanted.as_ref()?;
            let f = read.formats.iter().rev().find(|f| {
                f.video == w.video && f.audio == w.audio && (!w.video || f.height == w.height)
            })?;
            Some(f.json(&read.manifest, &again.asked))
        })
    };
    let status = match again
        .handle
        .block_on(read(&again.manifest, &again.asked, &again.opts))
    {
        Ok(r) => {
            let found = matched(&r);
            let mut first = again.first.lock().unwrap();
            if first.is_none() {
                *first = Some(r);
            }
            return found.ok_or_else(|| format!("the stream no longer offers format {id}"));
        }
        Err(Unread::Refused(Refused::Dead(s))) => s,
        Err(Unread::Refused(e)) => return Err(format!("the stream's manifest: {e}")),
        Err(e) => return Err(format!("the stream's manifest can't be read again ({e:?})")),
    };
    // The manifest itself is dead: the page it played on, through yt-dlp.
    let Some((exe, page, browser)) = &again.page else {
        return Err(format!(
            "the stream's addresses expired: its manifest answered {status}, and there is no page to ask"
        ));
    };
    let (info, _) = crate::video::look_up_page(exe, page, browser)?;
    let w = wanted.ok_or_else(|| "the stream's format isn't known".to_owned())?;
    let formats = info
        .get("formats")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let has = |f: &Value, k: &str| {
        f.get(k)
            .and_then(Value::as_str)
            .is_some_and(|c| c != "none")
    };
    formats
        .into_iter()
        .rev()
        .find(|f| {
            let h = f.get("height").and_then(Value::as_u64).map(|h| h as u32);
            has(f, "vcodec") == w.video && (!w.video || h == w.height)
        })
        .ok_or_else(|| {
            format!(
                "the page no longer offers the stream's {}",
                if w.video { "picture" } else { "sound" }
            )
        })
}

/// The engine's [`Relink`] for a stream DDM read ([`relink`]).
pub fn relinker(again: Again) -> Relink {
    Arc::new(move |id: &str| relink(&again, id))
}
