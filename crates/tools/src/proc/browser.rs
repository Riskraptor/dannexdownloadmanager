//! What the browser's request for a page carried, as a helper takes it: its User-Agent, referrer and
//! cookies, the cookies in a private file in the Netscape format.

use super::*;

/// What the browser's request for a page carried, so yt-dlp asks as the browser did: the page
/// that embeds a player (Referer), the browser's User-Agent, and the page's cookies, which sign a
/// member's or a site's own videos in: each with its domain and flags (`jar`), or, from an older
/// extension, a Cookie header's `name=value; …` (`cookies`).
#[derive(Clone, Debug, Default)]
pub struct FromBrowser {
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
    pub jar: Vec<mdm_ipc::BrowserCookie>,
    /// What the player's own request for its stream carried besides (a site's token header,
    /// an Authorization: `mdm_ipc::Command::headers`), and the stream's address it was sent to
    /// (`headers_for`): DDM's own requests to that address's origin repeat them
    /// (`direct::Asked`). Never given to yt-dlp, whose requests go to other sites too, and never
    /// on a command line.
    pub headers: Vec<mdm_ipc::BrowserHeader>,
    pub headers_for: Option<String>,
    /// What YouTube's watch page knew as it played the video (`mdm_ipc::Command::youtube`), for
    /// yt-dlp's look-up of that video only, through its standard input (`proc::youtube`).
    pub youtube: Option<mdm_ipc::page::YouTubeFacts>,
}

/// A private cookie file in the Netscape format yt-dlp's `--cookies` reads, removed when
/// dropped (yt-dlp may write it back at its end: keep it until then).
pub struct CookieFile(pub(super) PathBuf);

impl Drop for CookieFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl FromBrowser {
    /// yt-dlp's arguments for `url`'s page, and the cookie file they name. Cookies never go on
    /// the command line, where other programs can read them.
    pub fn args(&self, url: &str) -> Result<(Vec<String>, Option<CookieFile>), ProcError> {
        self.prepare(url)?.write()
    }

    /// [`FromBrowser::args`] without the disk (#743): the arguments, checked, and the cookies
    /// to write; [`Prepared::write`] writes their file in the system's temporary folder (a drive
    /// that may be slow to answer) on the thread that runs the helper, not the window's.
    pub fn prepare(&self, url: &str) -> Result<Prepared, ProcError> {
        fn given(s: &Option<String>) -> Option<&str> {
            s.as_deref().map(str::trim).filter(|s| !s.is_empty())
        }
        let mut args = Vec::new();
        if let Some(r) = given(&self.referer) {
            args.extend(["--referer".to_owned(), safe(r)?.to_owned()]);
        }
        if let Some(ua) = given(&self.user_agent) {
            args.extend(["--user-agent".to_owned(), safe(ua)?.to_owned()]);
        }
        let host = url::Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned));
        let cookies = match (given(&self.cookies), host) {
            _ if !self.jar.is_empty() => Some(jar_cookies(&self.jar)),
            (Some(cookies), Some(host)) => Some(header_cookies(&host, cookies)),
            _ => own_cookies(url, site_cookies().as_deref()),
        };
        Ok(Prepared { args, cookies })
    }
}

/// The person's own cookies for `url`'s site (Options → Sites Logins by cookies) as a cookie
/// file's text, when the browser passed none (a pasted address, a playlist, a browser whose
/// cookies can't be read): the site's only (`Jar::for_site`), never another's. They win over the
/// browser store Options names (`browser_cookie_args`): the person gave them for this site.
pub(super) fn own_cookies(url: &str, jar: Option<&mdm_engine::cookies::Jar>) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    let mine = jar?.for_site(&url);
    (!mine.is_empty()).then(|| mdm_engine::cookies::netscape(&mine))
}

/// A helper's arguments from the browser's request ([`FromBrowser::prepare`]), its cookie file
/// still to write ([`Prepared::write`]).
pub struct Prepared {
    args: Vec<String>,
    /// The cookie file's text (Netscape format), when the browser gave cookies.
    cookies: Option<String>,
}

impl Prepared {
    /// Whether the browser gave cookies (a cookie file is written for them).
    pub fn has_cookies(&self) -> bool {
        self.cookies.is_some()
    }

    /// The arguments, `--cookies` naming the file now written (removed when dropped).
    pub fn write(self) -> Result<(Vec<String>, Option<CookieFile>), ProcError> {
        let mut args = self.args;
        let file = match self.cookies {
            Some(text) => {
                let file = cookie_file(&text).map_err(|e| ProcError::Start("yt-dlp".into(), e))?;
                args.extend([
                    "--cookies".to_owned(),
                    file.0.to_string_lossy().into_owned(),
                ]);
                Some(file)
            }
            None => None,
        };
        Ok((args, file))
    }
}

/// The first line of a cookie file in the Netscape format (yt-dlp's `--cookies`). Each cookie is
/// a line: domain, sent to its subdomains too (TRUE, FALSE), path, HTTPS only (TRUE, FALSE),
/// expiry (seconds since 1970; 0: a session cookie), name, value, separated by tabs.
const NETSCAPE: &str = "# Netscape HTTP Cookie File\n";

/// Can `s` go in a cookie file's field (no tab or line break to shift the others)?
fn field(s: &str) -> bool {
    !s.contains(['\t', '\r', '\n', '\0'])
}

/// The browser's cookies (`cookies.getAll`'s), each for its own domain, path and flags: yt-dlp
/// sends a cookie of `.youtube.com` to www.youtube.com when the page was music.youtube.com, and
/// one of the page's host alone to that host only.
fn jar_cookies(jar: &[mdm_ipc::BrowserCookie]) -> String {
    let flag = |b: bool| if b { "TRUE" } else { "FALSE" };
    let mut text = String::from(NETSCAPE);
    for c in jar {
        let host = c.domain.trim_start_matches('.');
        let usable = !c.name.is_empty()
            && !host.is_empty()
            && !host.contains([' ', '/'])
            && [&c.name, &c.value, &c.domain, &c.path]
                .iter()
                .all(|s| field(s));
        if !usable {
            continue;
        }
        let domain = if c.host_only {
            host.to_owned()
        } else {
            format!(".{host}")
        };
        let path = if c.path.starts_with('/') {
            c.path.as_str()
        } else {
            "/"
        };
        let expires = c
            .expires
            .filter(|e| e.is_finite() && *e >= 1.0)
            .map_or(0, |e| e as u64);
        text.push_str(&format!(
            "{domain}\t{}\t{path}\t{}\t{expires}\t{}\t{}\n",
            flag(!c.host_only),
            flag(c.secure),
            c.name,
            c.value
        ));
    }
    text
}

/// An older extension's Cookie header (`a=1; b=2`, the page's cookies without their domains),
/// for the site's domain and its subdomains ([`header_domain`]), as session cookies.
fn header_cookies(host: &str, cookies: &str) -> String {
    let domain = header_domain(host);
    let mut text = String::from(NETSCAPE);
    for pair in cookies.split(';') {
        let Some((name, value)) = pair.trim().split_once('=') else {
            continue;
        };
        if ![domain, name, value].iter().all(|s| field(s)) {
            continue;
        }
        text.push_str(&format!(".{domain}\tTRUE\t/\tFALSE\t0\t{name}\t{value}\n"));
    }
    text
}

/// Where a page's cookies without their domains go: its host, or the site's own domain where
/// yt-dlp asks another of its hosts. Every YouTube host (music., m., www.: yt-dlp looks videos
/// up on www.youtube.com, and the sign-in cookies are `.youtube.com`'s), and a site's mobile
/// pages (m., mobile.), whose sign-in is the site's.
pub(super) fn header_domain(host: &str) -> &str {
    let host = host.trim_end_matches('.');
    let youtube = "youtube.com";
    let lower = host.to_ascii_lowercase();
    if lower == youtube || lower.ends_with(".youtube.com") {
        return &host[host.len() - youtube.len()..];
    }
    for mobile in ["m.", "mobile."] {
        if let Some(site) = host.strip_prefix(mobile)
            && site.contains('.')
        {
            return site;
        }
    }
    host
}

/// A cookie file's `text` ([`jar_cookies`], [`header_cookies`]) in a file only this user can
/// read.
fn cookie_file(text: &str) -> std::io::Result<CookieFile> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "ddm-cookies-{}-{}.txt",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    // The temporary folder is the user's own on Windows; elsewhere it may be shared.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let file = CookieFile(path);
    open.open(&file.0)?.write_all(text.as_bytes())?;
    Ok(file)
}
