//! A post looked up with both helpers at once, each within its time, the look-up stopped as soon
//! as it is no longer wanted. What one helper is sure of is told as soon as it ends
//! ([`look_streaming`]): a post's photos need not wait for its videos, nor its videos for its
//! photos.

use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use super::*;

/// How long each helper may take over a post.
pub const LOOK_TIMEOUT: Duration = Duration::from_secs(60);

/// The helpers a look-up runs: yt-dlp (its program) for the videos, gallery-dl for the photos;
/// either may be missing (the other's finds are the post's then).
#[derive(Clone, Debug, Default)]
pub struct Helpers {
    pub ytdlp: Option<PathBuf>,
    pub gallery_dl: Option<crate::Installed>,
}

impl Helpers {
    /// The helpers in DDM's tools folder `dir` (or the person's own, `chosen`).
    pub fn in_dir(dir: &Path) -> Helpers {
        Helpers {
            ytdlp: crate::installed(dir).map(|i| i.exe),
            gallery_dl: crate::gallery::installed(dir),
        }
    }
}

/// Look the post at `url` up: yt-dlp and gallery-dl at once, as the browser asked for the page
/// (`browser`: its cookies, User-Agent, Referer), their finds put together ([`merge`]). Never an
/// error: a post whose helpers found nothing has no items, and its notes say what they said
/// (`Post::sign_in` when that was a sign-in). Stopped as soon as `stop` is set (nothing then).
pub fn look(helpers: &Helpers, url: &str, browser: &FromBrowser, stop: &AtomicBool) -> Post {
    look_with_page(helpers, url, browser, stop, Vec::new())
}

/// [`look`], with the videos the page named in its own data (`named`, [`page_items`]): the post's
/// videos when neither helper found one (a helper that found the post's videos downloads them
/// better: their qualities, their sound joined).
pub fn look_with_page(
    helpers: &Helpers,
    url: &str,
    browser: &FromBrowser,
    stop: &AtomicBool,
    named: Vec<Item>,
) -> Post {
    look_streaming(helpers, url, browser, stop, named, &|_| {})
}

/// What a helper's look-up came to, and which helper it was.
enum Ended {
    Videos(Result<Videos, String>),
    Files(Result<Files, String>),
}

/// [`look_with_page`], telling `sure` what is sure of the post as soon as the first helper ends
/// while the other still looks: yt-dlp's videos (the post keeps each of them, [`merge`]), or
/// gallery-dl's photos (likewise); never its sounds and videos, which yt-dlp's may replace. The
/// post given has its address, the words that helper read and those items; the post returned
/// at the end holds them again with the rest.
pub fn look_streaming(
    helpers: &Helpers,
    url: &str,
    browser: &FromBrowser,
    stop: &AtomicBool,
    named: Vec<Item>,
    sure: &(dyn Fn(&Post) + Sync),
) -> Post {
    let mut post = Post {
        page: url.to_owned(),
        ..Default::default()
    };
    if proc::safe(url).is_err() || url::Url::parse(url).is_err() {
        post.notes.push("not a web address".into());
        post.errors.push("not a web address".into());
        return post;
    }
    // A share button's short link: the post it leads to (the helpers know few of them).
    if is_share_link(url) {
        let asked = Instant::now();
        match expand(url, browser.user_agent.as_deref()) {
            Some(to) => {
                post.notes.push(format!(
                    "the share link leads to {to} (told in {} ms)",
                    asked.elapsed().as_millis()
                ));
                post.page = to;
            }
            None => post
                .notes
                .push("the share link didn't say where it leads: given as it is".into()),
        }
    }
    let url = post.page.clone();
    let url = url.as_str();
    let started = Instant::now();
    let mut videos: Option<Result<Videos, String>> = None;
    let mut files: Option<Result<Files, String>> = None;
    std::thread::scope(|s| {
        let (tx, rx) = std::sync::mpsc::channel::<Ended>();
        let mut running = 0;
        if let Some(exe) = helpers.ytdlp.as_ref() {
            let tx = tx.clone();
            running += 1;
            s.spawn(move || {
                let _ = tx.send(Ended::Videos(ytdlp_look(exe, url, browser, stop)));
            });
        }
        if let Some(tool) = helpers.gallery_dl.as_ref() {
            let tx = tx.clone();
            running += 1;
            s.spawn(move || {
                let _ = tx.send(Ended::Files(gallery_look(tool, url, browser, stop)));
            });
        }
        drop(tx);
        let mut first = true;
        while running > 0 {
            // A helper's thread that ended without a word (a panic): taken as failed below.
            let Ok(ended) = rx.recv() else { break };
            running -= 1;
            let early = first && running > 0 && !stop.load(Ordering::SeqCst);
            first = false;
            match ended {
                Ended::Videos(v) => {
                    if early
                        && let Ok(v) = &v
                        && !v.items.is_empty()
                    {
                        sure(&Post {
                            page: url.to_owned(),
                            author: v.author.clone(),
                            title: v.title.clone(),
                            date: v.date.clone(),
                            items: v.items.clone(),
                            ..Default::default()
                        });
                    }
                    post.notes.push(format!(
                        "the video look-up ended after {} ms",
                        started.elapsed().as_millis()
                    ));
                    videos = Some(v);
                }
                Ended::Files(f) => {
                    let photos: Vec<Item> = f
                        .as_ref()
                        .map(|f| {
                            f.items
                                .iter()
                                .filter(|i| i.kind == Kind::Photo)
                                .cloned()
                                .collect()
                        })
                        .unwrap_or_default();
                    if early
                        && !photos.is_empty()
                        && let Ok(f) = &f
                    {
                        sure(&Post {
                            page: url.to_owned(),
                            author: f.author.clone(),
                            title: f.title.clone(),
                            date: f.date.clone(),
                            items: photos,
                            ..Default::default()
                        });
                    }
                    post.notes.push(format!(
                        "the gallery look-up ended after {} ms",
                        started.elapsed().as_millis()
                    ));
                    files = Some(f);
                }
            }
        }
    });
    const LOST: &str = "the look-up stopped on an internal error";
    if helpers.ytdlp.is_none() {
        post.notes
            .push("the video helper isn't installed: no video looked for".into());
    } else if videos.is_none() {
        videos = Some(Err(LOST.to_owned()));
    }
    if helpers.gallery_dl.is_none() {
        post.notes
            .push("the gallery helper isn't installed: no photo looked for".into());
    } else if files.is_none() {
        files = Some(Err(LOST.to_owned()));
    }
    let videos = match videos {
        Some(Ok(v)) => v,
        Some(Err(e)) => {
            post.sign_in |= needs_sign_in(&e);
            post.notes.push(format!("the video look-up: {e}"));
            post.errors.push(e);
            Videos::default()
        }
        None => Videos::default(),
    };
    let gallery_read = matches!(&files, Some(Ok(f)) if f.errors.is_empty());
    let files = match files {
        Some(Ok(f)) => f,
        Some(Err(e)) => {
            post.sign_in |= needs_sign_in(&e);
            post.notes.push(format!("the gallery look-up: {e}"));
            post.errors.push(e);
            Files::default()
        }
        None => Files::default(),
    };
    for e in &files.errors {
        post.sign_in |= needs_sign_in(e);
        post.notes.push(format!("the gallery look-up: {e}"));
        post.errors.push(e.clone());
    }
    post.author = files.author.clone().or(videos.author.clone());
    post.title = files.title.clone().or(videos.title.clone());
    post.date = files.date.clone().or(videos.date.clone());
    let (n_files, n_videos) = (files.items.len(), videos.items.len());
    post.items = merge(files.items, videos.items);
    let n_named = named.len();
    if !named.is_empty() && !post.items.iter().any(|i| i.kind == Kind::Video) {
        post.items.extend(named);
        let mut seen = std::collections::HashSet::new();
        post.items.retain(|i| seen.insert(i.url.clone()));
    }
    // yt-dlp found no video and said why (Facebook: "check if this post is accessible in your
    // browser without being logged-in"): with nothing found and the gallery helper unable to read
    // the post either, that is why: a post shown only to people signed in.
    if let Some(said) = &videos.said {
        post.notes
            .push(format!("the video look-up found no video: {said}"));
        if post.items.is_empty() && !gallery_read && needs_sign_in(said) {
            post.sign_in = true;
            post.errors.push(said.clone());
        }
    }
    post.notes.push(format!(
        "found {} items: {n_files} listed as files, {n_videos} videos, the page's own data \
         {n_named}",
        post.items.len()
    ));
    if stop.load(Ordering::SeqCst) {
        post.items.clear();
    }
    post
}

/// Whether a helper's words say the post needs signing in, or isn't public.
pub fn needs_sign_in(said: &str) -> bool {
    let s = said.to_ascii_lowercase();
    [
        "login",
        "log in",
        "logged-in",
        "sign in",
        "signed in",
        "authorizationerror",
        "authrequired",
        "authenticationerror",
        "authentication",
        "cookies",
        "private",
        "not available to you",
        "restricted",
        "age-restricted",
        "requires an account",
        "401",
        "unauthorized",
        "blocked by network security",
    ]
    .iter()
    .any(|w| s.contains(w))
}

/// Why a post looked up has nothing to download ([`Post::why_nothing`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhyNothing {
    /// Only people signed in see it, or it is private ([`Post::sign_in`]).
    SignIn,
    /// The site says there is no such post: deleted, or a wrong address.
    Removed,
    /// The site turned the helpers away for now: too many requests, forbidden, blocked.
    Refused,
    /// A helper took too long.
    Timeout,
    /// A helper failed otherwise.
    Failed,
    /// The helpers read it and found no photo or video in it.
    Empty,
}

/// A site's words for "not now" (checked before [`REMOVED`]: a busy server is "unavailable" too).
const REFUSED: [&str; 14] = [
    "http error 403",
    "403 forbidden",
    "forbidden",
    "http error 429",
    "429 too many requests",
    "too many requests",
    "rate limit",
    "rate-limit",
    "ratelimit",
    "http error 503",
    "service unavailable",
    "captcha",
    "temporarily blocked",
    "blocked",
];

/// A site's words for "no such post".
const REMOVED: [&str; 14] = [
    "http error 404",
    "404 not found",
    "http error 410",
    "410 gone",
    "page not found",
    "post not found",
    "does not exist",
    "doesn't exist",
    "no longer available",
    "has been removed",
    "has been deleted",
    "was deleted",
    "was removed",
    "unavailable",
];

impl Post {
    /// Why it has nothing to download, as its helpers said ([`Post::errors`]): a sign-in first,
    /// then a site that said no for now, no such post, a helper that took too long or failed,
    /// else nothing in it.
    pub fn why_nothing(&self) -> WhyNothing {
        if self.sign_in {
            return WhyNothing::SignIn;
        }
        let said = |words: &[&str]| {
            self.errors.iter().any(|e| {
                let e = e.to_ascii_lowercase();
                words.iter().any(|w| e.contains(w))
            })
        };
        if said(&REFUSED) {
            WhyNothing::Refused
        } else if said(&REMOVED) {
            WhyNothing::Removed
        } else if said(&["took too long"]) {
            WhyNothing::Timeout
        } else if self.errors.is_empty() {
            WhyNothing::Empty
        } else {
            WhyNothing::Failed
        }
    }
}

/// yt-dlp's look at the post: `-J --flat-playlist` (a list's entries as the site lists them; a
/// post's few are each read whole), as the browser asked. "There's no video here" is no error:
/// a post of photos has none.
fn ytdlp_look(
    exe: &Path,
    url: &str,
    browser: &FromBrowser,
    stop: &AtomicBool,
) -> Result<Videos, String> {
    let mut args: Vec<String> = ["-J", "--flat-playlist", "--no-warnings"]
        .map(String::from)
        .to_vec();
    // Kept until yt-dlp has answered.
    let (theirs, _cookies) = browser.args(url).map_err(|e| e.to_string())?;
    args.extend(theirs);
    match proc::look_up_until(exe, &args, url, LOOK_TIMEOUT, Some(stop)) {
        Ok(out) => Ok(videos_of(url, &out.json)),
        Err(e) if no_video(&e.to_string()) => Ok(Videos {
            said: Some(e.to_string()),
            ..Default::default()
        }),
        Err(e) => Err(e.to_string()),
    }
}

/// yt-dlp's words for a page that has no video (a post of photos, a text).
fn no_video(said: &str) -> bool {
    let s = said.to_ascii_lowercase();
    [
        "no video",
        "there is no video",
        "no media found",
        "unable to extract video",
        "does not contain a video",
        "no video formats found",
        "unsupported url",
    ]
    .iter()
    .any(|w| s.contains(w))
}

/// gallery-dl's look at the post (`-j`: every file with its metadata, nothing downloaded), as the
/// browser asked: its cookies (else the browser chosen in Options, when this gallery-dl reads
/// one) and its User-Agent. Its list as far as it got, even when it ended on an error.
fn gallery_look(
    tool: &crate::Installed,
    url: &str,
    browser: &FromBrowser,
    stop: &AtomicBool,
) -> Result<Files, String> {
    let prepared = browser.prepare(url).map_err(|e| e.to_string())?;
    let (theirs, _cookies) = prepared.write().map_err(|e| e.to_string())?;
    let accepts = crate::gallery::Accepts::of(&tool.version);
    let mut args: Vec<String> = vec!["-j".into(), "--range".into(), format!("1-{MAX_ITEMS}")];
    let given_cookies = theirs.iter().any(|a| a == "--cookies");
    args.extend(crate::gallery::browser_args(theirs, accepts));
    if !given_cookies
        && accepts.user_agent
        && let Some(c) = proc::browser_cookies()
    {
        args.extend(["--cookies-from-browser".into(), c.spec()]);
    }
    let cmd = proc::gallery_dl(tool, &args, url).map_err(|e| e.to_string())?;
    let (json, failure) = output_kept(cmd, "gallery-dl", LOOK_TIMEOUT, stop);
    let files = files_of(&json);
    match failure {
        // Its list as far as it got (an error after some files: those files).
        Some(e) if files.items.is_empty() && files.errors.is_empty() => Err(e.to_string()),
        _ => Ok(files),
    }
}

/// Run `cmd` to its end within `timeout` (killed on timeout or when `stop` is set): its whole
/// stdout, and how it failed when it did: gallery-dl prints what it listed before an error.
fn output_kept(
    cmd: std::process::Command,
    name: &str,
    timeout: Duration,
    stop: &AtomicBool,
) -> (Vec<u8>, Option<ProcError>) {
    let mut s = match proc::spawn(cmd, name) {
        Ok(s) => s,
        Err(e) => return (Vec::new(), Some(e)),
    };
    let Some(mut out) = s.child.stdout.take() else {
        s.kill();
        return (Vec::new(), Some(ProcError::Timeout(name.to_owned())));
    };
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out.read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + timeout;
    loop {
        match s.child.try_wait() {
            Ok(Some(status)) => {
                let stdout = reader.join().unwrap_or_default();
                let failure = (!status.success()).then(|| s.failure());
                return (stdout, failure);
            }
            Ok(None) if Instant::now() >= deadline || stop.load(Ordering::SeqCst) => {
                s.kill();
                let _ = s.child.wait();
                let why = if stop.load(Ordering::SeqCst) {
                    ProcError::Stopped(name.to_owned())
                } else {
                    ProcError::Timeout(name.to_owned())
                };
                return (Vec::new(), Some(why));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return (Vec::new(), Some(ProcError::Start(name.to_owned(), e))),
        }
    }
}
