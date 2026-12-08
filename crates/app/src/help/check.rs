//! Is there a newer DDM? GitHub's latest release, from its release page's address and its files'
//! fixed addresses (never GitHub's API: its 60 requests an hour are per address, shared by
//! everyone behind one, a whole mobile network), through DDM's own connection settings, with
//! every version's notes since the running one; why not, in plain words ([`CheckError`]).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::VERSION;

/// GitHub's page of the newest release, which leads to `releases/tag/<tag>`, and where a
/// release's files are (`<DOWNLOADS>/<tag>/<file>`).
const LATEST_PAGE: &str = "https://github.com/Riskraptor/dannexdownloadmanager/releases/latest";
const DOWNLOADS: &str = "https://github.com/Riskraptor/dannexdownloadmanager/releases/download";
/// A release's own files at its tag (`<RAW>/<tag>/CHANGELOG.md`): every version's notes since
/// the running one.
const RAW: &str = "https://raw.githubusercontent.com/Riskraptor/dannexdownloadmanager";
/// The longest a check may take, all its questions together.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// Its tag as published (`v2.0.1`): its files' and its CHANGELOG's addresses have it.
    pub tag: String,
    /// `YYYY-MM-DD`, or empty when not known.
    pub date: String,
    /// What's new: Markdown, the release's notes or every version's since this one.
    pub notes: String,
    /// The release's page (its files are there too).
    pub page: String,
    /// Its files: (name, download address); Update now takes this copy's from them.
    pub assets: Vec<(String, String)>,
    /// Their sizes in bytes, where GitHub gave them: (name, bytes).
    pub sizes: Vec<(String, u64)>,
}

impl Release {
    pub(super) fn size_of(&self, name: &str) -> Option<u64> {
        self.sizes
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, s)| *s)
            .filter(|s| *s > 0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Latest,
    Newer(Release),
}

/// Why a check got no answer, as the window words it ([`CheckError::words`]).
#[derive(Clone, Debug, PartialEq)]
pub enum CheckError {
    /// No connection to the server; the system's words.
    Offline(String),
    /// No answer in time ([`CHECK_TIMEOUT`]).
    TimedOut,
    /// GitHub turned DDM away for now (403, 429), its release page too.
    Limited,
    /// The proxy asked for a login, or refused (407).
    Proxy,
    /// GitHub answered with another error: its status.
    Server(u16),
    /// The answer wasn't a release; the detail.
    BadAnswer(String),
}

impl CheckError {
    fn from_http(e: &reqwest::Error) -> Self {
        if e.is_timeout() {
            CheckError::TimedOut
        } else if let Some(s) = e.status() {
            CheckError::from_status(s.as_u16())
        } else {
            CheckError::Offline(e.to_string())
        }
    }

    pub fn from_status(status: u16) -> Self {
        match status {
            403 | 429 => CheckError::Limited,
            407 => CheckError::Proxy,
            s => CheckError::Server(s),
        }
    }

    /// The reason, and what to do, in plain words.
    pub fn words(&self) -> String {
        use crate::i18n::{fmt, t};
        match self {
            CheckError::Offline(_) => t(
                // i18n: Check for updates: why it couldn't check: no connection to the update server
                "No connection to the update server.",
            )
            .to_owned(),
            CheckError::TimedOut => t(
                // i18n: Check for updates: why it couldn't check: the server took too long
                "The update server didn't answer. Try again shortly.",
            )
            .to_owned(),
            CheckError::Limited => t(
                // i18n: Check for updates: why it couldn't check: GitHub (where DDM's releases are) refuses too many checks from one network for a while
                "GitHub is limiting checks right now. Try again in an hour.",
            )
            .to_owned(),
            CheckError::Proxy => t(
                // i18n: Check for updates: why it couldn't check: the proxy refused; "Options → Proxy / Socks" names the Options page as it is called
                "The proxy blocked the check (Options → Proxy / Socks).",
            )
            .to_owned(),
            CheckError::Server(status) => fmt(
                // i18n: Check for updates: why it couldn't check: the server answered with an error; {status} its number, like 502
                t("Update server error ({status}). Try again later."),
                &[("status", &crate::i18n::ltr(&status.to_string()))],
            ),
            CheckError::BadAnswer(_) => t(
                // i18n: Check for updates: why it couldn't check: the server's answer wasn't what DDM expects
                "Couldn't read the update server's answer.",
            )
            .to_owned(),
        }
    }

    /// The technical detail, shown on hover (and in the log).
    pub(super) fn detail(&self) -> Option<&str> {
        match self {
            CheckError::Offline(d) | CheckError::BadAnswer(d) => Some(d),
            _ => None,
        }
    }
}

pub type Slot = Arc<Mutex<Option<Result<Found, CheckError>>>>;

/// Ask GitHub for the latest release in the background; the answer lands in the slot.
pub fn check(rt: &tokio::runtime::Handle, ctx: &egui::Context) -> Slot {
    let slot: Slot = Arc::new(Mutex::new(None));
    let (out, ctx) = (slot.clone(), ctx.clone());
    rt.spawn(async move {
        let res = latest().await;
        match &res {
            Ok(Found::Newer(rel)) => tracing::info!("update check: {} is out", rel.version),
            Ok(Found::Latest) => tracing::info!("update check: this is the latest"),
            Err(e) => tracing::warn!("update check failed: {e:?}"),
        }
        *out.lock().unwrap() = Some(res);
        ctx.request_repaint();
    });
    slot
}

async fn latest() -> Result<Found, CheckError> {
    let net = crate::settings::own_net();
    // MDM_UPDATE_FEED: a release as GitHub's API words it, at another address (tests of Update
    // now, as MDM_DATA_DIR is for a separate list).
    let asked = async {
        match std::env::var("MDM_UPDATE_FEED") {
            Ok(feed) => ask(&net, &feed).await,
            Err(_) => from_release_page(&net).await,
        }
    };
    tokio::time::timeout(CHECK_TIMEOUT, asked)
        .await
        .unwrap_or(Err(CheckError::TimedOut))
}

/// A client for `url` with DDM's connection: Options' proxy, DNS and network adapter, as
/// downloads have them (#36, #35; the check went around the proxy before).
fn client_for(net: &mdm_engine::Options, url: &str) -> Result<reqwest::Client, CheckError> {
    let at = url::Url::parse(url).map_err(|e| CheckError::BadAnswer(e.to_string()))?;
    mdm_engine::http_client(net, &at).map_err(|e| CheckError::Offline(e.to_string()))
}

/// A test feed's release (`feed`: JSON as GitHub's API words a release).
async fn ask(net: &mdm_engine::Options, feed: &str) -> Result<Found, CheckError> {
    let answer = client_for(net, feed)?
        .get(feed)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| CheckError::from_http(&e))?;
    let status = answer.status().as_u16();
    // No release published yet: nothing newer than this.
    if status == 404 {
        return Ok(Found::Latest);
    }
    if !(200..300).contains(&status) {
        return Err(CheckError::from_status(status));
    }
    let text = answer.text().await.map_err(|e| CheckError::from_http(&e))?;
    let Found::Newer(mut rel) = parse_release(&text, VERSION)? else {
        return Ok(Found::Latest);
    };
    // Every version's notes since this one, releases skipped over too (best effort: the
    // release's own notes otherwise).
    let changelog = url::Url::parse(feed)
        .and_then(|u| u.join("CHANGELOG.md"))
        .map(String::from)
        .unwrap_or_default();
    if let Some(log) = changelog_of(net, &changelog).await
        && let Some(notes) =
            crate::notes::joined_notes(&crate::notes::sections_between(&log, VERSION, &rel.version))
    {
        rel.notes = notes;
    }
    Ok(Found::Newer(rel))
}

/// The CHANGELOG at `url`, when it comes in time.
async fn changelog_of(net: &mdm_engine::Options, url: &str) -> Option<String> {
    let get = async {
        let answer = client_for(net, url).ok()?.get(url).send().await.ok()?;
        answer.error_for_status().ok()?.text().await.ok()
    };
    tokio::time::timeout(Duration::from_secs(15), get)
        .await
        .ok()
        .flatten()
}

/// The newest release from its page's address (`…/releases/tag/<tag>`), its files at their
/// fixed addresses (this copy's, those of its names the release has, with their sizes; and the
/// signed checksum list), its notes and date from its CHANGELOG.
async fn from_release_page(net: &mdm_engine::Options) -> Result<Found, CheckError> {
    let page = client_for(net, LATEST_PAGE)?
        .head(LATEST_PAGE)
        .send()
        .await
        .map_err(|e| CheckError::from_http(&e))?;
    if !page.status().is_success() {
        return Err(CheckError::from_status(page.status().as_u16()));
    }
    let tag = tag_in(page.url())
        .ok_or_else(|| CheckError::BadAnswer(format!("no version in {}", page.url())))?;
    let version = tag.trim_start_matches(['v', 'V']).to_owned();
    if !newer(&version, VERSION) {
        return Ok(Found::Latest);
    }
    let install = mdm_tools::update::Install::detect();
    // This copy's file, by each of its names (the smaller update first, where it fits), as far as
    // the release has it: a name it lacks answers 404.
    let mut assets = Vec::new();
    let mut sizes = Vec::new();
    let client = client_for(net, DOWNLOADS)?;
    for name in install.assets(&version) {
        let url = format!("{DOWNLOADS}/{tag}/{name}");
        let Ok(answer) = client.head(&url).send().await else {
            continue;
        };
        if !answer.status().is_success() {
            continue;
        }
        if let Some(size) = answer.content_length().filter(|s| *s > 0) {
            sizes.push((name.clone(), size));
        }
        assets.push((name, url));
    }
    for name in ["SHA256SUMS.txt", "SHA256SUMS.txt.sig"] {
        assets.push((name.to_owned(), format!("{DOWNLOADS}/{tag}/{name}")));
    }
    let log = changelog_of(net, &format!("{RAW}/{tag}/CHANGELOG.md"))
        .await
        .unwrap_or_default();
    let notes =
        crate::notes::joined_notes(&crate::notes::sections_between(&log, VERSION, &version))
            .unwrap_or_default();
    Ok(Found::Newer(Release {
        date: crate::notes::section_date(&log, &version).unwrap_or_default(),
        notes,
        page: page.url().to_string(),
        assets,
        sizes,
        tag,
        version,
    }))
}

/// The tag a release page's address names (`…/releases/tag/v2.0.1`): letters, digits, dots and
/// dashes only.
fn tag_in(url: &url::Url) -> Option<String> {
    let (_, tag) = url
        .path()
        .trim_end_matches('/')
        .rsplit_once("/releases/tag/")?;
    let ok = !tag.is_empty()
        && tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        && tag
            .trim_start_matches(['v', 'V'])
            .starts_with(|c: char| c.is_ascii_digit());
    ok.then(|| tag.to_owned())
}

/// GitHub's latest-release JSON against the running `current` version.
fn parse_release(json: &str, current: &str) -> Result<Found, CheckError> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| CheckError::BadAnswer(e.to_string()))?;
    let tag = v["tag_name"].as_str().unwrap_or("").trim();
    let version = tag.trim_start_matches(['v', 'V']);
    if version.is_empty() {
        return Err(CheckError::BadAnswer("the release has no version".into()));
    }
    if !newer(version, current) {
        return Ok(Found::Latest);
    }
    let s = |k: &str| v[k].as_str().unwrap_or("").to_owned();
    let files = v["assets"].as_array().cloned().unwrap_or_default();
    Ok(Found::Newer(Release {
        version: version.to_owned(),
        tag: tag.to_owned(),
        date: s("published_at").chars().take(10).collect(),
        notes: s("body"),
        page: s("html_url"),
        assets: files
            .iter()
            .filter_map(|x| {
                Some((
                    x["name"].as_str()?.to_owned(),
                    x["browser_download_url"].as_str()?.to_owned(),
                ))
            })
            .collect(),
        sizes: files
            .iter()
            .filter_map(|x| Some((x["name"].as_str()?.to_owned(), x["size"].as_u64()?)))
            .collect(),
    }))
}

/// `a` is a later version than `b` (numeric parts; a pre-release `-…` counts before its
/// release).
pub fn newer(a: &str, b: &str) -> bool {
    fn key(v: &str) -> (Vec<u64>, bool) {
        let (main, pre) = v.split_once('-').map_or((v, false), |(m, _)| (m, true));
        (
            main.split('.')
                .map(|p| p.trim().parse().unwrap_or(0))
                .collect(),
            !pre,
        )
    }
    let (mut ka, mut kb) = (key(a), key(b));
    let n = ka.0.len().max(kb.0.len());
    ka.0.resize(n, 0);
    kb.0.resize(n, 0);
    ka > kb
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::help::REPO;

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("0.2.0", "0.1.0"));
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("1.0", "0.9.9"));
        assert!(
            newer("1.0.0", "1.0.0-rc.1"),
            "a release is newer than its pre-release"
        );
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.1.0-beta", "0.1.0"));
        assert!(!newer("0.0.9", "0.1.0"));
    }

    #[test]
    fn a_release_is_read_from_github() {
        let json = r###"{"tag_name":"v0.2.0","published_at":"2026-11-05T10:00:00Z",
            "html_url":"https://github.com/x/y/releases/tag/v0.2.0","body":"## New\n- Faster",
            "assets":[{"name":"SHA256SUMS.txt","browser_download_url":"https://x/SHA256SUMS.txt","size":312}]}"###;
        let found = parse_release(json, "0.1.0").unwrap();
        assert_eq!(
            found,
            Found::Newer(Release {
                version: "0.2.0".into(),
                tag: "v0.2.0".into(),
                date: "2026-11-05".into(),
                notes: "## New\n- Faster".into(),
                page: "https://github.com/x/y/releases/tag/v0.2.0".into(),
                assets: vec![("SHA256SUMS.txt".into(), "https://x/SHA256SUMS.txt".into())],
                sizes: vec![("SHA256SUMS.txt".into(), 312)],
            })
        );
        let Found::Newer(rel) = found else {
            unreachable!()
        };
        assert_eq!(rel.size_of("SHA256SUMS.txt"), Some(312));
        assert_eq!(rel.size_of("other"), None);
        assert_eq!(parse_release(json, "0.2.0").unwrap(), Found::Latest);
        assert!(matches!(
            parse_release("{}", "0.1.0"),
            Err(CheckError::BadAnswer(_))
        ));
        assert!(matches!(
            parse_release("not json", "0.1.0"),
            Err(CheckError::BadAnswer(_))
        ));
    }

    /// The release page's address names the newest release (never GitHub's API, whose hourly
    /// limit is shared by everyone behind one address).
    #[test]
    fn the_release_page_names_the_newest_release() {
        let tag = |u: &str| tag_in(&url::Url::parse(u).unwrap());
        assert_eq!(
            tag("https://github.com/Riskraptor/dannexdownloadmanager/releases/tag/v2.0.1")
                .as_deref(),
            Some("v2.0.1")
        );
        assert_eq!(
            tag("https://github.com/Riskraptor/dannexdownloadmanager/releases/tag/2.1.0-rc.1/")
                .as_deref(),
            Some("2.1.0-rc.1")
        );
        // Still on the page of all releases (none published), or a strange tag: no version.
        assert_eq!(
            tag("https://github.com/Riskraptor/dannexdownloadmanager/releases"),
            None
        );
        assert_eq!(tag("https://github.com/x/y/releases/tag/v1;rm"), None);
        assert_eq!(tag("https://github.com/x/y/releases/tag/latest"), None);
        assert!(LATEST_PAGE.starts_with(REPO) && DOWNLOADS.starts_with(REPO));
    }

    /// Why a check failed, by what GitHub answered: its limit, the proxy, else its status.
    #[test]
    fn a_failed_check_says_why_in_plain_words() {
        assert_eq!(CheckError::from_status(403), CheckError::Limited);
        assert_eq!(CheckError::from_status(429), CheckError::Limited);
        assert_eq!(CheckError::from_status(407), CheckError::Proxy);
        assert_eq!(CheckError::from_status(502), CheckError::Server(502));
        for e in [
            CheckError::Offline("x".into()),
            CheckError::TimedOut,
            CheckError::Limited,
            CheckError::Proxy,
            CheckError::Server(502),
            CheckError::BadAnswer("y".into()),
        ] {
            let words = e.words();
            assert!(!words.is_empty());
            // Plain words: no developer's terms in what the window says.
            for jargon in ["reqwest", "error sending request", "HTTP", "os error"] {
                assert!(!words.contains(jargon), "{words}");
            }
        }
        assert!(CheckError::Server(502).words().contains("502"));
    }
}
