//! A page looked up (`yt-dlp -J`): once more without the browser's cookies when they can't be
//! read, are refused or leave no format (#352), and as a browser when the site refuses a program
//! (403, anti-bot pages).

use super::*;

/// A page's `-J` output, and why the page was looked up without cookies, if it was.
pub struct LookedUp {
    pub json: Vec<u8>,
    pub without_cookies: Option<Cookieless>,
}

/// Look a page up (`yt-dlp -J`, `ours` holding its arguments). yt-dlp's `-J` chooses a format too,
/// and fails when none is left. Signed-in cookies make that likely on YouTube (#352): yt-dlp then
/// asks only the players that need a JavaScript runtime to decode their links, and without one
/// (it looks for Deno alone) every video is dropped: "Requested format is not available". The
/// same page without the cookies lists its qualities, so a look-up that fails this way and had
/// cookies is made once more without them; so is one the site refuses with them, and one whose
/// browser's cookies can't be read ([`Cookieless`]). If that fails too, the first error is the
/// one told.
pub fn look_up(
    exe: &Path,
    ours: &[String],
    url: &str,
    timeout: Duration,
) -> Result<LookedUp, ProcError> {
    look_up_until(exe, ours, url, timeout, None)
}

/// How long a site may stay silent while a page or a list is read, in seconds: yt-dlp waits
/// twice as long by itself, for each of its tries.
const SILENCE: &str = "10";

/// `ours` with [`SILENCE`], unless the person's own say how long.
pub fn answering(ours: &[String]) -> Vec<String> {
    let mut args = ours.to_vec();
    if !args.iter().any(|a| a == "--socket-timeout") {
        args.extend(["--socket-timeout".into(), SILENCE.into()]);
    }
    args
}

/// [`look_up`], ended as soon as `stop` is set (the browser's quality menu asked ahead for a
/// video the person then left): yt-dlp is stopped and [`ProcError::Stopped`] said.
pub fn look_up_until(
    exe: &Path,
    ours: &[String],
    url: &str,
    timeout: Duration,
    stop: Option<&AtomicBool>,
) -> Result<LookedUp, ProcError> {
    look_up_with(exe, ours, url, timeout, stop, None)
}

/// [`look_up_until`] with what YouTube's watch page knew as it played the video (`youtube`,
/// taken only for the video `url` names: [`youtube_facts_for`]): a signed-out page's own session
/// first, without the cookies ([`session_config`]), then the usual way with its tokens
/// ([`token_config`]) when that fails.
pub fn look_up_with(
    exe: &Path,
    ours: &[String],
    url: &str,
    timeout: Duration,
    stop: Option<&AtomicBool>,
    youtube: Option<&mdm_ipc::page::YouTubeFacts>,
) -> Result<LookedUp, ProcError> {
    let youtube = youtube_facts_for(youtube, url);
    let ours = &answering(ours);
    if let Some(config) = youtube.and_then(session_config) {
        let bare = reading_input(&without_cookies(ours));
        match output_with(
            ytdlp(exe, &[], &bare, url)?,
            "yt-dlp",
            timeout,
            stop,
            Some(config),
        ) {
            Ok(json) => {
                return Ok(LookedUp {
                    json,
                    without_cookies: Some(Cookieless::SignedOut),
                });
            }
            Err(e @ ProcError::Stopped(_)) => return Err(e),
            Err(_) => {}
        }
    }
    let tokens = youtube.and_then(token_config);
    let run = |args: &[String]| match &tokens {
        Some(t) => output_with(
            ytdlp(exe, &[], &reading_input(args), url)?,
            "yt-dlp",
            timeout,
            stop,
            Some(t.clone()),
        ),
        None => output_until(ytdlp(exe, &[], args, url)?, "yt-dlp", timeout, stop),
    };
    let first = match run(ours) {
        Ok(json) => {
            return Ok(LookedUp {
                json,
                without_cookies: None,
            });
        }
        Err(e) => e,
    };
    let why = Cookieless::of(&first.to_string())
        .filter(|_| with_cookies(ours, browser_cookies().as_ref()));
    let bare = |first: ProcError| match why {
        Some(why) => match run(&without_cookies(ours)) {
            Ok(json) => Ok(LookedUp {
                json,
                without_cookies: Some(why),
            }),
            Err(_) => Err(first),
        },
        None => Err(first),
    };
    // A 403 is more often the program's than the cookies': as a browser first, with them.
    if refuses_program(&first) {
        match refusal_fallback(run, ours, first) {
            Err(e @ ProcError::Stopped(_)) => Err(e),
            other => other.or_else(bare),
        }
    } else {
        bare(first)
    }
}

/// The browsers a refused page is asked as, in turn: a site that refuses one may know the others.
const AS_BROWSERS: [&str; 3] = ["chrome", "safari", "firefox"];
/// No other browser is tried once the tries before took this long: the person is waiting.
const BROWSERS_TIME: Duration = Duration::from_secs(40);

pub(super) fn browser_impersonation(ours: &[String], browser: &str) -> Vec<String> {
    let mut args = ours.to_vec();
    if !args.iter().any(|a| a == "--impersonate") {
        args.extend(["--impersonate".into(), browser.into()]);
    }
    args
}

pub(super) fn generic_impersonation(ours: &[String]) -> Vec<String> {
    let mut args = ours.to_vec();
    if !args.iter().any(|a| a == "--extractor-args") {
        args.extend(["--extractor-args".into(), "generic:impersonate".into()]);
    }
    args
}

/// The site refuses programs: a 403, or a page that keeps them out.
fn refuses_program(error: &ProcError) -> bool {
    let text = error.to_string().to_ascii_lowercase();
    ["403", "forbidden", "anti-bot", "cloudflare", "akamai"]
        .iter()
        .any(|w| text.contains(w))
}

/// The page asked for as a browser does, for a site that [`refuses_program`]s: as each of
/// [`AS_BROWSERS`] while the site goes on refusing and [`BROWSERS_TIME`] isn't over.
pub(super) fn refusal_fallback(
    run: impl Fn(&[String]) -> Result<Vec<u8>, ProcError>,
    ours: &[String],
    first: ProcError,
) -> Result<LookedUp, ProcError> {
    let begun = std::time::Instant::now();
    let found = |json| LookedUp {
        json,
        without_cookies: None,
    };
    // The person's own arguments name the browser: that one alone.
    let own = ours.iter().any(|a| a == "--impersonate");
    let browsers = if own { &AS_BROWSERS[..1] } else { &AS_BROWSERS };
    for (i, browser) in browsers.iter().enumerate() {
        let args = browser_impersonation(ours, browser);
        // A site with a reader of its own first; the reader of any page asks as a browser only
        // when told to.
        if i == 0 {
            match run(&args) {
                Ok(json) => return Ok(found(json)),
                Err(e @ ProcError::Stopped(_)) => return Err(e),
                Err(_) => {}
            }
        }
        match run(&generic_impersonation(&args)) {
            Ok(json) => return Ok(found(json)),
            Err(e @ ProcError::Stopped(_)) => return Err(e),
            // Another browser helps only where this one was refused, or isn't known to yt-dlp.
            Err(e) if !(refuses_program(&e) || e.to_string().contains("mpersonate")) => break,
            Err(_) if begun.elapsed() > BROWSERS_TIME => break,
            Err(_) => {}
        }
    }
    Err(first)
}
