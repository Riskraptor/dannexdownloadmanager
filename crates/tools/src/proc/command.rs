//! A helper's command line: the user's extras, ours, then the fixed arguments and `--` before the
//! address, with line breaks and NUL refused.

use super::*;

/// What the ffmpeg yt-dlp starts may open while an adapter is chosen: HTTP(S) through the relay
/// (`httpproxy`, `tls` and `tcp` are the layers under them; HLS and DASH open nothing else) and
/// what stays on this computer.
pub(super) const FFMPEG_PROTOCOLS: &str = "file,crypto,data,http,https,tls,tcp,httpproxy";

/// `gallery-dl` (#58) with arguments in the same layers as [`ytdlp`]: `ours`, then the fixed
/// ones (no configuration file of the person's, never a question on the console), then `--` and
/// the address. Its output is read as UTF-8, as yt-dlp's is (#79). With an adapter chosen it goes
/// through the relay (#35, [`through_adapter`]). Only options `tool`'s version accepts
/// (`gallery::Accepts`, #236: a distribution's may be older than DDM's own copy).
pub fn gallery_dl(
    tool: &crate::Installed,
    ours: &[String],
    url: &str,
) -> Result<Command, ProcError> {
    let mut cmd = Command::new(&tool.exe);
    let route = through_adapter(&mut cmd, Helper::GalleryDl, Some(url))?;
    roots::give(&mut cmd);
    cmd.env("PYTHONIOENCODING", "utf-8");
    // Each line as it is printed: `--print`'s lines (the files' list, #769) are written without
    // a flush, so through a pipe they would come in blocks of several kilobytes, a small
    // gallery's only at its end, holding DDM's downloads back.
    cmd.env("PYTHONUNBUFFERED", "1");
    for a in ours {
        cmd.arg(safe(a)?);
    }
    cmd.arg("--ignore-config");
    // Its lines in UTF-8, as they are read (1.25.0 on; an older one takes the options without
    // effect): Windows' gallery-dl.exe writes the console's code page otherwise, whatever
    // PYTHONIOENCODING says, with `?` for what it can't, and a name in another script came
    // unrecognised (#769: a file it saved counted as one it couldn't).
    cmd.args(["-o", "output.stdout=utf-8", "-o", "output.stderr=utf-8"]);
    if crate::gallery::Accepts::of(&tool.version).no_input {
        cmd.arg("--no-input");
    }
    cmd.args(route);
    cmd.arg("--");
    cmd.arg(safe(url)?);
    Ok(cmd)
}

/// Text that may go into an argument list: no line breaks or NUL (they would let a page title
/// or URL smuggle in options or split a line-based protocol).
pub fn safe(s: &str) -> Result<&str, ProcError> {
    if s.contains(['\r', '\n', '\0']) {
        Err(ProcError::BadArgument)
    } else {
        Ok(s)
    }
}

/// What yt-dlp prints is read as UTF-8 (#79): on a Windows with a legacy code page (Turkish,
/// Russian…) Python writes to a pipe in that code page, and a title's letters made the
/// final-path line unreadable. `--encoding` sets yt-dlp's own output, `PYTHONIOENCODING`
/// Python's.
const UTF8: [&str; 2] = ["--encoding", "utf-8"];

fn ytdlp_command(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.env("PYTHONIOENCODING", "utf-8");
    cmd
}

/// The fixed arguments of every yt-dlp run; with the system's certificates ([`roots`]) read
/// instead of its own list.
fn fixed(cmd: &mut Command) {
    cmd.args(["--ignore-config", "--no-exec", "--no-update"]);
    if roots::give(cmd) {
        cmd.args(["--compat-options", "no-certifi"]);
    }
    cmd.args(js_runtime_args());
    cmd.args(UTF8);
}

/// The address of the page looked up into `info` (`webpage_url`), for a proxy that depends on it.
fn page_of(info: &Path) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Page {
        webpage_url: Option<String>,
    }
    let file = std::fs::File::open(info).ok()?;
    let page: Page = serde_json::from_reader(BufReader::new(file)).ok()?;
    page.webpage_url
}

/// The user's extras and ours, then the chosen browser's cookies when the run has none
/// ([`browser_cookie_args`]). Reading them, yt-dlp's warnings stay on (a look-up's
/// `--no-warnings` is dropped): the one saying the browser's cookies couldn't be decrypted is
/// what explains the site's "sign in" that follows (`Spawned::failure`).
fn layers(cmd: &mut Command, user: &[String], ours: &[String]) -> Result<(), ProcError> {
    layers_with(cmd, user, ours, browser_cookies().as_ref())
}

pub(super) fn layers_with(
    cmd: &mut Command,
    user: &[String],
    ours: &[String],
    chosen: Option<&BrowserCookies>,
) -> Result<(), ProcError> {
    let all: Vec<String> = user.iter().chain(ours).cloned().collect();
    let from_store = browser_cookie_args(&all, chosen);
    for a in &all {
        if from_store.is_empty() || a != "--no-warnings" {
            cmd.arg(safe(a)?);
        }
    }
    for a in &from_store {
        cmd.arg(safe(a)?);
    }
    Ok(())
}

/// `yt-dlp` with arguments in layers: `user` extras, then `ours` (then the chosen browser's
/// cookies when neither brought any, [`layers`]), then the fixed ones last (so nothing can
/// switch them off), then `--` and the URL (so a URL starting with `-` is never read as an
/// option). One video of a post of several (`crate::post::item_page`: the post's address marked
/// with its place) is the post with `--playlist-items` that place: the mark never reaches the
/// site.
pub fn ytdlp(
    exe: &Path,
    user: &[String],
    ours: &[String],
    url: &str,
) -> Result<Command, ProcError> {
    let (url, item) = crate::post::split_item(url);
    let mut cmd = ytdlp_command(exe);
    let route = through_adapter(&mut cmd, Helper::YtDlp, Some(url))?;
    layers(&mut cmd, user, ours)?;
    fixed(&mut cmd);
    cmd.args(beside(route, ours));
    if let Some(n) = item {
        cmd.args(["--playlist-items".to_owned(), n.to_string()]);
    }
    cmd.arg("--");
    cmd.arg(safe(url)?);
    Ok(cmd)
}

/// `yt-dlp` working from a looked-up page (`-J` output, maybe edited) instead of an address:
/// the same layers, then `--load-info-json` and the file.
pub fn ytdlp_info(
    exe: &Path,
    user: &[String],
    ours: &[String],
    info: &Path,
) -> Result<Command, ProcError> {
    let mut cmd = ytdlp_command(exe);
    let page = proxy_by_address().then(|| page_of(info)).flatten();
    let route = through_adapter(&mut cmd, Helper::YtDlp, page.as_deref())?;
    layers(&mut cmd, user, ours)?;
    fixed(&mut cmd);
    cmd.args(beside(route, ours));
    cmd.arg("--load-info-json");
    cmd.arg(info);
    Ok(cmd)
}
