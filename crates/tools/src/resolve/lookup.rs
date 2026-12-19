//! A page looked up with yt-dlp: one video or a list, within its time, its answer kept for the
//! browser's quality menu.

use super::*;

/// How long one yt-dlp look-up may take. `proc::look_up` may run it twice (the second time
/// without the cookies, #352).
pub const LOOK_UP_TIMEOUT: Duration = Duration::from_secs(90);

/// Look `url` up with yt-dlp: one video (`--no-playlist`: a video in a playlist is that video),
/// or, for a page that is a list, only what it is and its first entry, flat (#69: never every
/// video of a 6,000-long playlist at once; `--flat-playlist -I 1:1` doesn't change a video's
/// look-up). Of a channel, which lists of videos it has as well ([`ListPage::tabs`]).
pub fn look_up(exe: &Path, url: &str, browser: &proc::FromBrowser) -> Result<Looked, ProcError> {
    look_up_kept(exe, url, browser).map(|(looked, _)| looked)
}

/// [`look_up`], with yt-dlp's answer as it gave it: the browser's quality menu keeps it for the
/// download chosen there, which then doesn't read the page again (`video::Preloaded`).
pub fn look_up_kept(
    exe: &Path,
    url: &str,
    browser: &proc::FromBrowser,
) -> Result<(Looked, proc::LookedUp), ProcError> {
    look_up_kept_until(exe, url, browser, None)
}

/// [`look_up_kept`], ended as soon as `stop` is set ([`proc::look_up_until`]).
pub fn look_up_kept_until(
    exe: &Path,
    url: &str,
    browser: &proc::FromBrowser,
    stop: Option<&std::sync::atomic::AtomicBool>,
) -> Result<(Looked, proc::LookedUp), ProcError> {
    // A channel is asked at its own page, whichever of its lists the address names: that says
    // which lists of videos it has (at most three).
    let channel = reqwest::Url::parse(url)
        .ok()
        .and_then(|u| crate::lists::channel(&u));
    let (url, items) = match &channel {
        Some(c) => (c.page.as_str(), "1:3"),
        None => (url, "1:1"),
    };
    let mut args: Vec<String> = [
        "-J",
        "--no-playlist",
        "--flat-playlist",
        "--playlist-items",
        items,
        "--no-warnings",
    ]
    .map(String::from)
    .to_vec();
    // Kept until yt-dlp has answered.
    let (theirs, _cookies) = browser.args(url)?;
    args.extend(theirs);
    let mut out = proc::look_up_with(
        exe,
        &args,
        url,
        LOOK_UP_TIMEOUT,
        stop,
        browser.youtube.as_ref(),
    )?;
    // One video of a post of several (`post::item_page`): that video, not a list of one.
    out.json = crate::post::only_item_json(url, std::mem::take(&mut out.json));
    out.json =
        captions::as_the_player(std::mem::take(&mut out.json), url, browser.youtube.as_ref());
    let looked = parse_looked(&out.json).ok_or_else(|| ProcError::Failed {
        tool: "yt-dlp".into(),
        message: "it gave no video information".into(),
    })?;
    Ok((looked, out))
}

/// Look `url` up as one video (a list is an error here).
pub fn resolve(exe: &Path, url: &str, browser: &proc::FromBrowser) -> Result<Video, ProcError> {
    match look_up(exe, url, browser)? {
        Looked::Video(v) => Ok(v),
        Looked::List(l) => Err(ProcError::Failed {
            tool: "yt-dlp".into(),
            message: format!("the address is a list of videos ({})", l.title),
        }),
    }
}
