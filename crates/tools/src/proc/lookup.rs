//! A page looked up (`yt-dlp -J`): once more without the browser's cookies when they leave no
//! format (#352), and as a browser when the site refuses a program (403, anti-bot pages).

use super::*;

/// A page's `-J` output, and whether it took looking the page up without cookies.
pub struct LookedUp {
    pub json: Vec<u8>,
    pub without_cookies: bool,
}

/// Look a page up (`yt-dlp -J`, `ours` holding its arguments). yt-dlp's `-J` chooses a format too,
/// and fails when none is left. Signed-in cookies make that likely on YouTube (#352): yt-dlp then
/// asks only the players that need a JavaScript runtime to decode their links, and without one
/// (it looks for Deno alone) every video is dropped: "Requested format is not available". The
/// same page without the cookies lists its qualities, so a look-up that fails this way and had
/// cookies is made once more without them; if that fails too, the first error is the one told.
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
                    without_cookies: true,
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
    match run(ours) {
        Ok(json) => Ok(LookedUp {
            json,
            without_cookies: false,
        }),
        Err(first)
            if with_cookies(ours, browser_cookies().as_ref())
                && crate::servers::format_unavailable(&first.to_string()) =>
        {
            match run(&without_cookies(ours)) {
                Ok(json) => Ok(LookedUp {
                    json,
                    without_cookies: true,
                }),
                Err(_) => refusal_fallback(run, ours, first),
            }
        }
        Err(first) => refusal_fallback(run, ours, first),
    }
}

pub(super) fn browser_impersonation(ours: &[String]) -> Vec<String> {
    let mut args = ours.to_vec();
    if !args.iter().any(|a| a == "--impersonate") {
        args.extend(["--impersonate".into(), "chrome".into()]);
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

fn refusal_fallback(
    run: impl Fn(&[String]) -> Result<Vec<u8>, ProcError>,
    ours: &[String],
    first: ProcError,
) -> Result<LookedUp, ProcError> {
    let text = first.to_string().to_ascii_lowercase();
    if !(text.contains("403")
        || text.contains("forbidden")
        || text.contains("anti-bot")
        || text.contains("cloudflare")
        || text.contains("akamai"))
    {
        return Err(first);
    }
    if let Ok(json) = run(&browser_impersonation(ours)) {
        return Ok(LookedUp {
            json,
            without_cookies: false,
        });
    }
    let generic = generic_impersonation(&browser_impersonation(ours));
    match run(&generic) {
        Ok(json) => Ok(LookedUp {
            json,
            without_cookies: false,
        }),
        Err(_) => Err(first),
    }
}
