//! The browser yt-dlp reads cookies from (#229): the app's choice, which runs take its cookies, and
//! yt-dlp's words when it couldn't read them.

/// The browsers yt-dlp reads cookies from (`--cookies-from-browser`; yt-dlp's
/// `cookies.SUPPORTED_BROWSERS`), in the order Options lists them. Safari only on macOS.
pub const COOKIE_BROWSERS: [&str; 9] = [
    "firefox", "chrome", "edge", "brave", "opera", "vivaldi", "chromium", "whale", "safari",
];

/// The browsers this system offers (Safari is macOS's only).
pub fn cookie_browsers() -> Vec<&'static str> {
    COOKIE_BROWSERS
        .iter()
        .copied()
        .filter(|b| *b != "safari" || cfg!(target_os = "macos"))
        .collect()
}

/// Options → Sites Logins → Cookies for video sites (#229): the browser whose cookies yt-dlp
/// reads on this computer, and its profile (a name, or a profile folder: a Chromium fork's
/// `chromium:<its profile folder>`), for the runs the browser's extension passed no cookies to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserCookies {
    pub browser: String,
    pub profile: Option<String>,
}

impl BrowserCookies {
    /// `browser` (one of [`COOKIE_BROWSERS`]) and its profile; None for any other name.
    pub fn new(browser: &str, profile: &str) -> Option<Self> {
        let browser = browser.trim().to_ascii_lowercase();
        (!browser.is_empty() && COOKIE_BROWSERS.contains(&browser.as_str())).then(|| {
            BrowserCookies {
                browser,
                profile: Some(profile.trim().to_owned()).filter(|p| !p.is_empty()),
            }
        })
    }

    /// yt-dlp's `BROWSER[:PROFILE]`.
    pub fn spec(&self) -> String {
        match &self.profile {
            Some(p) => format!("{}:{p}", self.browser),
            None => self.browser.clone(),
        }
    }
}

/// The browser yt-dlp reads cookies from, as the app shares it ([`set_browser_cookies`]).
static BROWSER_COOKIES: std::sync::RwLock<Option<BrowserCookies>> = std::sync::RwLock::new(None);

/// Options → Sites Logins → Cookies for video sites (the app's setting; None: off).
pub fn set_browser_cookies(chosen: Option<BrowserCookies>) {
    if *BROWSER_COOKIES.read().unwrap() != chosen {
        *BROWSER_COOKIES.write().unwrap() = chosen;
    }
}

pub fn browser_cookies() -> Option<BrowserCookies> {
    BROWSER_COOKIES.read().unwrap().clone()
}

/// The person's own cookies (Options → Sites Logins by cookies), as the app shares them
/// ([`set_site_cookies`]): a run whose browser passed none gets its site's in its cookie file
/// (`FromBrowser::prepare`).
static SITE_COOKIES: std::sync::RwLock<Option<std::sync::Arc<mdm_engine::cookies::Jar>>> =
    std::sync::RwLock::new(None);

/// Options → Sites Logins' cookies (the app's settings; None: none given).
pub fn set_site_cookies(jar: Option<std::sync::Arc<mdm_engine::cookies::Jar>>) {
    let same = match (&*SITE_COOKIES.read().unwrap(), &jar) {
        (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    };
    if !same {
        *SITE_COOKIES.write().unwrap() = jar;
    }
}

pub fn site_cookies() -> Option<std::sync::Arc<mdm_engine::cookies::Jar>> {
    SITE_COOKIES.read().unwrap().clone()
}

/// The cookies a yt-dlp run with arguments `args` gets from the chosen browser: none when the
/// run has cookies already, else `--cookies-from-browser BROWSER[:PROFILE]`.
///
/// The browser's extension passes the cookies of the very page (or stream) the video was on,
/// from the window and profile it was in (a private window, a Firefox container), as the
/// browser sent them a moment ago (`FromBrowser`, written to the file `--cookies` names). Those
/// win: they are that session's, and reading the whole cookie store of a browser may give
/// another profile's, an older session's, or nothing at all (Chrome on Windows). The browser's
/// store is read only when nothing came: a pasted address, a link typed into Add URL, a
/// playlist listed later. yt-dlp would merge the two if given both; it never is.
pub(super) fn browser_cookie_args(args: &[String], chosen: Option<&BrowserCookies>) -> Vec<String> {
    let settled = args
        .iter()
        .any(|a| a == "--cookies" || a == "--cookies-from-browser" || a == NO_COOKIES);
    match chosen {
        Some(c) if !settled => vec!["--cookies-from-browser".into(), c.spec()],
        _ => Vec::new(),
    }
}

/// yt-dlp's "no cookies from any browser": a run told this gets none of the chosen browser's.
pub(super) const NO_COOKIES: &str = "--no-cookies-from-browser";

/// `ours` for a look-up without cookies (#352): the cookie file taken out, the browser's store
/// refused.
pub(super) fn without_cookies(ours: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(ours.len() + 1);
    let mut args = ours.iter();
    while let Some(a) = args.next() {
        if a == "--cookies" || a == "--cookies-from-browser" {
            args.next();
        } else {
            out.push(a.clone());
        }
    }
    out.push(NO_COOKIES.to_owned());
    out
}

/// Does a run with arguments `ours` have cookies (its own, or the chosen browser's)?
pub(super) fn with_cookies(ours: &[String], chosen: Option<&BrowserCookies>) -> bool {
    chosen.is_some()
        || ours
            .iter()
            .any(|a| a == "--cookies" || a == "--cookies-from-browser")
}

/// Does yt-dlp's `WARNING:` (or `ERROR:`) line say it couldn't read the browser's cookies?
/// Kept on the failure's message (`Spawned::failure`), where `lookup_error` names it.
pub fn cookie_trouble(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    [
        "cookie database",
        "cookies database",
        "decrypt",
        "unknown cookie version",
        "keyring",
        "secretstorage",
        "kwallet",
        "local state",
        "failed to load cookies",
    ]
    .iter()
    .any(|k| l.contains(k))
}
