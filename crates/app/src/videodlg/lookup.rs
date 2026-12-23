//! Looking a page up with yt-dlp for the window and the browser's quality menu, and keeping
//! yt-dlp current: once a session, and again when a look-up fails in a way a newer one may fix.

use super::*;

/// Keep yt-dlp current: video sites change often and an old yt-dlp is the usual reason a page
/// stops working. Once per session, when the video window opens and yt-dlp is installed, the
/// newest release is fetched in the background (mdm_tools::install_latest: signed by yt-dlp's
/// developers, never older, switched atomically, the previous version kept). Quiet: a failure
/// leaves the installed version in use. A system copy is left to its package manager. Not on a
/// metered connection.
pub fn refresh_ytdlp(rt: &tokio::runtime::Handle) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    let Some(dir) = mdm_tools::tools_dir() else {
        return;
    };
    if DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    rt.spawn(async move {
        // Whether there is one to refresh is read off the window's thread (#743); none (not
        // installed yet, the system's, the person's own): a later look asks again.
        let look = dir.clone();
        let refreshable = crate::launch::blocking_here(move || mdm_tools::refreshable(&look))
            .await
            .unwrap_or(false);
        if !refreshable {
            DONE.store(false, Ordering::SeqCst);
            // Missing, it is wanted now, whatever the connection costs.
            crate::autohelpers::nudge();
            return;
        }
        // Paid for by the amount: a later look asks again, and one that fails gets it even so.
        if crate::network::own_downloads_wait() {
            DONE.store(false, Ordering::SeqCst);
            return;
        }
        // One update at a time: a failed look-up's waits for this one and takes what it got.
        let mut asked = UPDATING.lock().await;
        *asked = Some(std::time::Instant::now());
        match mdm_tools::install_latest(&dir, &crate::settings::own_net(), None).await {
            // A new version: the quality menu and the next start take it.
            Ok(_) => tools_changed(None),
            Err(e) => eprintln!("yt-dlp update check: {e}"), // not translated: a log line
        }
    });
}

/// The title of the page the browser played video `v` on (`mdm_ipc::Command::video_title`,
/// trimmed: what the page's player says it plays first, its Media Session, else the page's), when
/// yt-dlp knows `v` only by the address it looked up, `page`: it has no page reader for the
/// site, and on some servers that part is a long hash (#345); or when its generic page reader
/// read it, whose title is the page's `<title>` (an artist's page named every song on it); or
/// when yt-dlp's title names nothing a person knows the file by (`naming::says_nothing`: a bare
/// number such as a Facebook video's id, "videoplayback", "master"). Never a page title that
/// itself says nothing ("(3) Facebook"); a count of unread items before it comes off. None
/// otherwise: yt-dlp's title stays. The Download video window and the browser's quality menu both
/// name a video by it.
pub(crate) fn page_title<'a>(
    context: &'a mdm_ipc::Command,
    v: &Video,
    page: &str,
) -> Option<&'a str> {
    use mdm_engine::naming::{says_nothing, without_count};
    context
        .video_title
        .as_deref()
        .map(|t| without_count(t.trim()))
        .filter(|t| {
            !says_nothing(t, &[page])
                && (v.generic
                    || mdm_tools::resolve::named_after_address(&v.title, page)
                    || says_nothing(&v.title, &[page]))
        })
}

/// The file name a choice of type `c` gets for a video titled `title`, found on `page`: the
/// site's name and the page's words off, readable and safe (`naming::nice_title`), with the
/// choice's type.
pub(crate) fn file_name(title: &str, page: &str, c: &Choice) -> String {
    let stem = mdm_engine::naming::nice_title(title, Some(page).filter(|p| !p.is_empty()));
    format!("{stem}.{}", c.ext)
}

/// yt-dlp's look-up of `page` with the browser's context, as the Download video window and the
/// browser's quality menu make it: a plain file's size is asked of its server, as yt-dlp doesn't
/// say it (#320).
pub(crate) fn look_up(
    exe: &std::path::Path,
    page: &str,
    browser: &mdm_tools::proc::FromBrowser,
    rt: &tokio::runtime::Handle,
) -> Result<Looked, String> {
    look_up_kept(exe, page, browser, rt, None).0
}

/// [`look_up`], with yt-dlp's answer as it gave it, when it gave one (the browser's quality menu
/// keeps it for the download chosen there, `mdm_tools::video::Preloaded`); yt-dlp stopped as
/// soon as `stop` is set (a look-up the menu asked ahead for a page since left).
pub(crate) fn look_up_kept(
    exe: &std::path::Path,
    page: &str,
    browser: &mdm_tools::proc::FromBrowser,
    rt: &tokio::runtime::Handle,
    stop: Option<&std::sync::atomic::AtomicBool>,
) -> (Result<Looked, String>, Option<mdm_tools::proc::LookedUp>) {
    let stopped = || stop.is_some_and(|s| s.load(std::sync::atomic::Ordering::SeqCst));
    let mut found = mdm_tools::resolve::look_up_kept_until(exe, page, browser, stop);
    // YouTube gives its videos' addresses with a script, which nothing on this computer reads:
    // the part that does is got, and a look-up that found no video without it is made again. The
    // browser's menu, asked ahead (`stop`), doesn't wait for it.
    if !stopped() && crate::autohelpers::scripts::missing_for(page) {
        if stop.is_none() && no_video(&found) && crate::autohelpers::scripts::get(rt) {
            found = mdm_tools::resolve::look_up_kept_until(exe, page, browser, stop);
        } else {
            crate::autohelpers::scripts::later();
        }
    }
    // yt-dlp may be too old for the site now (YouTube changes every few weeks): updated, or the
    // session's update taken, and the page looked up once more with the newer one.
    if let Err(e) = &found
        && !stopped()
        && tools_outdated(&e.to_string())
        && let Some(newer) = ytdlp_after_failure(exe, rt)
    {
        tracing::info!("video look-up: again with the updated yt-dlp");
        found = mdm_tools::resolve::look_up_kept_until(&newer, page, browser, stop);
    }
    let (mut res, kept) = match found {
        Ok((looked, out)) => (Ok(looked), Some(out)),
        Err(e) => (Err(e.to_string()), None),
    };
    if let Ok(Looked::Video(v)) = &mut res
        && v.needs_size()
        && let Some(size) = direct_size(rt, page, browser)
    {
        v.set_size(size);
    }
    (res, kept)
}

/// Whether a look-up found no picture to download: none at all, or the sound alone.
fn no_video(
    found: &Result<(Looked, mdm_tools::proc::LookedUp), mdm_tools::proc::ProcError>,
) -> bool {
    match found {
        Ok((Looked::Video(v), _)) => !v.live && !v.formats.iter().any(|f| f.video),
        Ok((Looked::List(_), _)) => false,
        Err(e) => super::words::no_format(&e.to_string()),
    }
}

/// The stream at `page`, read by DDM itself when it is one (an address that names an HLS
/// playlist or a DASH manifest, or whatever the browser's player loaded itself: `own`), with the
/// browser's context; None for anything else, or a stream DDM doesn't read (yt-dlp looks it up
/// then). A page or a file is known from its first bytes, never read whole.
pub(crate) fn read_stream(
    page: &str,
    own: bool,
    browser: &mdm_tools::proc::FromBrowser,
    rt: &tokio::runtime::Handle,
) -> Option<mdm_tools::direct::Read> {
    if !own && !crate::videolookup::stream_address(page) {
        return None;
    }
    let url = url::Url::parse(page).ok()?;
    let asked = mdm_tools::direct::Asked::of(browser);
    let begun = std::time::Instant::now();
    let read = rt.block_on(mdm_tools::direct::read(
        &url,
        &asked,
        &crate::settings::own_net(),
    ));
    match &read {
        Ok(_) => tracing::info!(
            "start time: Download video: read by DDM in {} ms, no yt-dlp",
            begun.elapsed().as_millis()
        ),
        Err(e) => tracing::info!("Download video: not a stream DDM reads ({e:?}); yt-dlp reads it"),
    }
    read.ok()
}

/// yt-dlp's view of the browser's request context.
pub fn from_browser(c: &mdm_ipc::Command) -> mdm_tools::proc::FromBrowser {
    mdm_tools::proc::FromBrowser {
        referer: c.referer.clone(),
        user_agent: c.user_agent.clone(),
        cookies: c.cookies.clone(),
        jar: c.cookie_jar.clone(),
        // What the player's request for its stream carried, for that stream's origin alone.
        headers: c.headers.clone(),
        headers_for: c.video_page.clone().filter(|_| c.video_src),
        youtube: c.youtube.clone(),
    }
}

/// The size the server says for a plain file at `page`, asked as the browser would (its Referer,
/// its cookies, its user agent). None when it won't say: the window then says "size unknown", as
/// it always did. A cookie jar (a whole site's cookies, for yt-dlp) isn't used: the header is.
pub(super) fn direct_size(
    rt: &tokio::runtime::Handle,
    page: &str,
    browser: &mdm_tools::proc::FromBrowser,
) -> Option<u64> {
    use reqwest::header::{COOKIE, HeaderMap, HeaderValue, REFERER};
    let url = url::Url::parse(page).ok()?;
    let mut headers = HeaderMap::new();
    for (name, value) in [(REFERER, &browser.referer), (COOKIE, &browser.cookies)] {
        if let Some(v) = value.as_deref().and_then(|v| HeaderValue::from_str(v).ok()) {
            headers.insert(name, v);
        }
    }
    let mut opts = crate::settings::own_net();
    if let Some(agent) = &browser.user_agent {
        opts.speak_as(agent.clone());
    }
    rt.block_on(mdm_engine::probe(url, headers, &opts))
        .ok()?
        .size
}

/// One update of DDM's yt-dlp at a time: the session's ([`refresh_ytdlp`]) and a failed look-up's
/// ([`ytdlp_after_failure`]), each waiting for the other's and taking what it installed.
pub(super) static UPDATING: tokio::sync::Mutex<Option<std::time::Instant>> =
    tokio::sync::Mutex::const_new(None);

/// How often a failed look-up may ask yt-dlp's releases for a newer one (GitHub answers 60
/// questions an hour from one address, everyone behind it together).
pub(super) const ASK_RELEASES_EVERY: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// A look-up with yt-dlp `used` failed in a way that says yt-dlp may be too old
/// ([`tools_outdated`]): the newer yt-dlp to try once more with, when there is one — installed
/// meanwhile (the session's update), or now, its releases asked at most every
/// [`ASK_RELEASES_EVERY`]; DDM's own in place of the system's, when that one is older. None:
/// nothing newer (the error stands), the person's own copy (theirs to update), or no tools folder. Blocks the look-up's thread meanwhile.
pub(crate) fn ytdlp_after_failure(
    used: &std::path::Path,
    rt: &tokio::runtime::Handle,
) -> Option<std::path::PathBuf> {
    let dir = mdm_tools::tools_dir()?;
    let current = |dir: &std::path::Path| mdm_tools::installed(dir).map(|i| i.exe);
    rt.block_on(async {
        // An update under way: its end, and what it installed.
        let mut asked = UPDATING.lock().await;
        let look = dir.clone();
        let now = crate::launch::blocking_here(move || current(&look))
            .await
            .ok()
            .flatten();
        if let Some(now) = now.filter(|n| n != used) {
            return Some(now);
        }
        let look = dir.clone();
        let (refreshable, system) = crate::launch::blocking_here(move || {
            let system = mdm_tools::installed(&look).is_some_and(|i| i.is_system());
            (mdm_tools::refreshable(&look), system)
        })
        .await
        .unwrap_or_default();
        if !(refreshable || system) || asked.is_some_and(|at| at.elapsed() < ASK_RELEASES_EVERY) {
            return None;
        }
        *asked = Some(std::time::Instant::now());
        let net = crate::settings::own_net();
        let newest = if system {
            mdm_tools::install_over_old_system_copy(&dir, &net).await
        } else {
            mdm_tools::install_latest(&dir, &net, None).await.map(Some)
        };
        match newest {
            Ok(None) => None,
            Ok(Some(i)) => {
                tracing::info!("yt-dlp after a failed look-up: {}", i.version);
                tools_changed(None);
                (i.exe != used).then_some(i.exe)
            }
            Err(e) => {
                tracing::info!("yt-dlp after a failed look-up: no update: {e}");
                None
            }
        }
    })
}
