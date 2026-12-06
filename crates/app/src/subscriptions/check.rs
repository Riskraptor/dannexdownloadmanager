//! One check of one subscription, in the background: its newest entries, as lightly as its
//! site allows. A feed (a podcast, YouTube's own feeds) by HTTP with its validators; a YouTube
//! channel through its feeds, the video tools' flat listing standing in when they fail; a
//! playlist or another site's channel through that listing. Never more than two listings run
//! at once (each is a program of its own), and each has its own time limit.

use std::path::{Path, PathBuf};

use url::Url;

use super::fetch::{self, Fail};
use super::listing;
use super::model::{Listed, Problem, Tabs, Validators};
use super::source::{Source, youtube_feeds, youtube_tabs};

/// Entries a listing asks for: a feed's own page of them, a channel's newest.
pub const LISTED: u32 = 15;
/// What a feed is asked as.
const FEED_ACCEPT: &str =
    "application/rss+xml, application/atom+xml, application/xml;q=0.9, text/xml;q=0.9, */*;q=0.5";

/// The video tools' listings at once, over every subscription.
static LISTINGS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

/// What a check needs.
#[derive(Clone, Debug)]
pub struct Job {
    pub id: u64,
    pub source: Source,
    pub tabs: Tabs,
    pub validators: Vec<(String, Validators)>,
    /// yt-dlp, when installed.
    pub ytdlp: Option<PathBuf>,
    /// How many of its newest entries to list (more for a first check's backlog).
    pub limit: u32,
    pub net: mdm_engine::Options,
}

/// What a check found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub title: Option<String>,
    /// Newest first, as far as the site says.
    pub entries: Vec<Listed>,
    /// Every feed answered "not modified": nothing new.
    pub not_modified: bool,
    pub validators: Vec<(String, Validators)>,
    /// What the subscription follows from now on, when the check learned better: a channel's
    /// id, a feed that moved, the feed an Apple page names, what an address turned out to be.
    pub source: Option<Source>,
}

/// A check's end.
#[derive(Debug)]
pub struct Checked {
    pub id: u64,
    pub result: Result<Answer, (Problem, String)>,
}

type Res<T> = Result<T, (Problem, String)>;

/// Check `job`'s subscription.
pub async fn run(job: Job) -> Checked {
    let id = job.id;
    let result = check(&job).await;
    if let Err((p, e)) = &result {
        tracing::info!("subscription {id}: check failed ({p:?}): {e}");
    }
    Checked { id, result }
}

async fn check(job: &Job) -> Res<Answer> {
    match &job.source {
        Source::Feed { url } => feed(job, url).await,
        Source::ApplePodcast {
            page,
            id,
            feed: named,
        } => apple(job, page, id, named.as_deref()).await,
        Source::Auto { url } => auto(job, url).await,
        Source::YoutubeChannel { page, channel_id } => {
            channel(job, page, channel_id.as_deref()).await
        }
        Source::YoutubePlaylist { list } => playlist(job, list).await,
        Source::Site { url } => {
            let exe = tools(job)?;
            let found = list(exe, url, &format!("1:{}", job.limit), &[]).await?;
            Ok(Answer {
                title: found.title,
                entries: found.entries,
                validators: job.validators.clone(),
                ..Default::default()
            })
        }
    }
}

/// yt-dlp, or why there is none (DDM gets it by itself: the check waits for it).
fn tools(job: &Job) -> Res<&PathBuf> {
    job.ytdlp.as_ref().ok_or((
        Problem::NoTools,
        // i18n: Subscriptions window: a check waits for the video tools DDM is getting
        crate::i18n::t("Waiting for the video tools").to_owned(),
    ))
}

fn known(validators: &[(String, Validators)], url: &str) -> Validators {
    validators
        .iter()
        .find(|(u, _)| u == url)
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

/// What a fetch's failure means for the subscription.
pub fn fetch_problem(f: &Fail) -> Problem {
    match f {
        Fail::Offline(_) => Problem::Offline,
        Fail::Status(404 | 410) => Problem::Gone,
        Fail::Status(401 | 403 | 429 | 451 | 503) => Problem::Refused,
        Fail::Status(_) | Fail::TooBig | Fail::Other(_) => Problem::Failed,
    }
}

fn fetch_err(f: Fail) -> (Problem, String) {
    (fetch_problem(&f), f.to_string())
}

/// What the video tools' failure means: their last words read.
pub fn tool_problem(e: &mdm_tools::proc::ProcError) -> Problem {
    use mdm_tools::proc::ProcError;
    if matches!(e, ProcError::Start(..)) {
        return Problem::NoTools;
    }
    let t = e.to_string().to_ascii_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if any(&[
        "getaddrinfo",
        "failed to resolve",
        "name or service not known",
        "nodename nor servname",
        "network is unreachable",
        "no route to host",
        "connection refused",
        "timed out",
        "no answer",
    ]) {
        Problem::Offline
    } else if any(&[
        "http error 429",
        "too many requests",
        "sign in to confirm",
        "rate-limit",
        "rate limit",
        "http error 403",
        "forbidden",
        "not a bot",
    ]) {
        Problem::Refused
    } else if any(&[
        "http error 404",
        "http error 410",
        "does not exist",
        "doesn't exist",
        "has been terminated",
        "no longer available",
        "account has been",
        "playlist does not",
        "this channel is not available",
    ]) {
        Problem::Gone
    } else if any(&["unsupported url", "unable to extract", "not a list"]) {
        Problem::Changed
    } else {
        Problem::Failed
    }
}

/// A feed's text: UTF-8 as nearly every feed is (its byte order mark left out).
fn text(body: &[u8]) -> String {
    let body = body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(body);
    String::from_utf8_lossy(body).into_owned()
}

/// A feed at `url`, asked with its validators.
async fn feed(job: &Job, url: &str) -> Res<Answer> {
    let got = fetch::get(
        url,
        &known(&job.validators, url),
        fetch::MAX_FEED,
        &job.net,
        &[],
        FEED_ACCEPT,
    )
    .await
    .map_err(fetch_err)?;
    let at = got.moved.clone().unwrap_or_else(|| url.to_owned());
    let mut ans = Answer {
        validators: vec![(at.clone(), got.validators)],
        ..Default::default()
    };
    let mut moved = got.moved;
    match got.body {
        None => ans.not_modified = true,
        Some(body) => {
            let base = Url::parse(&at).map_err(|e| (Problem::Failed, e.to_string()))?;
            let parsed =
                super::feed::parse(&text(&body), &base).map_err(|e| (Problem::Changed, e))?;
            if parsed.items > 0 && parsed.entries.is_empty() {
                return Err((
                    Problem::Changed,
                    "no sound or video files in this feed".into(),
                ));
            }
            ans.title = Some(parsed.title).filter(|t| !t.is_empty());
            ans.entries = parsed.entries;
            moved = moved.or(parsed.moved_to);
        }
    }
    ans.source = moved.map(|url| Source::Feed { url });
    Ok(ans)
}

/// An Apple Podcasts page: the feed Apple names for it (asked again when the one it named
/// before is gone).
async fn apple(job: &Job, page: &str, id: &str, known_feed: Option<&str>) -> Res<Answer> {
    let follow = |feed: String| Source::ApplePodcast {
        page: page.to_owned(),
        id: id.to_owned(),
        feed: Some(feed),
    };
    let ask = || async {
        fetch::apple_feed(id, &job.net)
            .await
            .map(|(f, _)| f)
            .map_err(fetch_err)
    };
    let (url, learned) = match known_feed {
        Some(f) => (f.to_owned(), false),
        None => (ask().await?, true),
    };
    let mut ans = match feed(job, &url).await {
        Err((Problem::Gone, e)) if !learned => {
            let again = ask().await?;
            if again == url {
                return Err((Problem::Gone, e));
            }
            let mut a = feed(job, &again).await?;
            a.source = Some(follow(match a.source.take() {
                Some(Source::Feed { url }) => url,
                _ => again,
            }));
            return Ok(a);
        }
        r => r?,
    };
    ans.source = match ans.source.take() {
        Some(Source::Feed { url }) => Some(follow(url)),
        _ if learned => Some(follow(url)),
        _ => None,
    };
    Ok(ans)
}

/// An address its shape didn't tell: a feed if it reads as one, else a list of the video
/// tools'.
async fn auto(job: &Job, url: &str) -> Res<Answer> {
    match feed(job, url).await {
        Ok(mut a) => {
            a.source = Some(a.source.unwrap_or_else(|| Source::Feed {
                url: url.to_owned(),
            }));
            Ok(a)
        }
        Err((Problem::Offline, e)) => Err((Problem::Offline, e)),
        Err(_) => {
            let exe = tools(job)?;
            let found = list(exe, url, &format!("1:{}", job.limit), &[]).await?;
            Ok(Answer {
                title: found.title,
                entries: found.entries,
                source: Some(Source::Site {
                    url: url.to_owned(),
                }),
                ..Default::default()
            })
        }
    }
}

/// A YouTube channel: its feeds (one request each, answered 304 while nothing changed), else
/// the video tools' listing of its pages. Its id is read from its page once, when its address
/// doesn't hold it.
async fn channel(job: &Job, page: &str, channel_id: Option<&str>) -> Res<Answer> {
    let mut learned = None;
    let id = match channel_id {
        Some(i) => Some(i.to_owned()),
        None => fetch::youtube_channel_id(page, &job.net)
            .await
            .ok()
            .inspect(|i| {
                learned = Some(i.clone());
            }),
    };
    let follow = |id: &str| Source::YoutubeChannel {
        page: page.to_owned(),
        channel_id: Some(id.to_owned()),
    };
    let mut first_error = None;
    if let Some(id) = &id {
        match youtube_rss(job, id).await {
            Ok(mut a) => {
                a.source = learned.as_deref().map(follow);
                return Ok(a);
            }
            Err((Problem::Offline, e)) => return Err((Problem::Offline, e)),
            Err(e) => first_error = Some(e),
        }
    }
    let Ok(exe) = tools(job) else {
        return Err(first_error.unwrap_or_else(|| tools(job).map(|_| ()).unwrap_err()));
    };
    let mut ans = Answer {
        validators: job.validators.clone(),
        ..Default::default()
    };
    let mut errors = Vec::new();
    let extra = [
        "--extractor-args".to_owned(),
        "youtubetab:approximate_date".to_owned(),
    ];
    for tab in youtube_tabs(page, job.tabs) {
        match list(exe, &tab, &format!("1:{}", job.limit), &extra).await {
            Ok(found) => {
                ans.title = ans.title.or(found.title);
                if channel_id.is_none() && learned.is_none() {
                    learned = found.channel_id;
                }
                ans.entries.extend(found.entries);
            }
            // A channel without Shorts or live streams says so: that list is empty.
            Err(e) => errors.push(e),
        }
    }
    if ans.entries.is_empty()
        && let Some(e) = errors.into_iter().next()
    {
        return Err(e);
    }
    ans.source = learned.as_deref().map(follow);
    Ok(ans)
}

/// A channel's YouTube feeds: every one answered 304 is "not modified"; a list a channel
/// doesn't have (404) is empty while another answers; all of them gone is the feeds' failure.
async fn youtube_rss(job: &Job, id: &str) -> Res<Answer> {
    let mut ans = Answer::default();
    let mut modified = false;
    let mut first_error = None;
    let mut answered = 0;
    for url in youtube_feeds(id, job.tabs) {
        match feed(job, &url).await {
            Ok(a) => {
                answered += 1;
                modified |= !a.not_modified;
                ans.title = ans.title.or(a.title);
                ans.entries.extend(a.entries);
                ans.validators.extend(a.validators);
            }
            Err((Problem::Offline, e)) => return Err((Problem::Offline, e)),
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
    }
    if answered == 0 {
        return Err(first_error.unwrap_or((Problem::Failed, "no feed".into())));
    }
    ans.not_modified = !modified;
    Ok(ans)
}

/// A YouTube playlist: both ends of it through the video tools (a playlist grows at its end, or
/// at its top when its owner says so); its feed (its first entries) without them.
async fn playlist(job: &Job, id: &str) -> Res<Answer> {
    let url = format!("https://www.youtube.com/playlist?list={id}");
    let Some(exe) = job.ytdlp.as_ref() else {
        let rss = format!("https://www.youtube.com/feeds/videos.xml?playlist_id={id}");
        return feed(job, &rss).await.map(|mut a| {
            a.source = None;
            a
        });
    };
    let n = job.limit;
    let found = list(exe, &url, &format!("1:{n},-{n}:"), &[]).await?;
    // Its end first: where a playlist usually grows.
    let mut entries = found.entries;
    entries.reverse();
    Ok(Answer {
        title: found.title,
        entries,
        validators: job.validators.clone(),
        ..Default::default()
    })
}

/// The video tools' flat listing of `url`, on a thread of its own, two at most at once.
async fn list(exe: &Path, url: &str, items: &str, extra: &[String]) -> Res<listing::Found> {
    let _turn = LISTINGS
        .acquire()
        .await
        .map_err(|e| (Problem::Failed, e.to_string()))?;
    let (exe, url, items, extra) = (
        exe.to_path_buf(),
        url.to_owned(),
        items.to_owned(),
        extra.to_vec(),
    );
    let out = crate::launch::blocking_here(move || listing::run(&exe, &url, &items, &extra, None))
        .await
        .map_err(|e| (Problem::Failed, e.to_string()))?;
    let json = out.map_err(|e| (tool_problem(&e), e.to_string()))?;
    listing::parse(&json).map_err(|e| (Problem::Changed, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdm_tools::proc::ProcError;

    #[test]
    fn failures_in_plain_kinds() {
        assert_eq!(fetch_problem(&Fail::Status(404)), Problem::Gone);
        assert_eq!(fetch_problem(&Fail::Status(429)), Problem::Refused);
        assert_eq!(fetch_problem(&Fail::Status(500)), Problem::Failed);
        assert_eq!(fetch_problem(&Fail::Offline("x".into())), Problem::Offline);
        let tool = |m: &str| {
            tool_problem(&ProcError::Failed {
                tool: "yt-dlp".into(),
                message: m.into(),
            })
        };
        assert_eq!(
            tool("[youtube:tab] @x: This channel does not exist."),
            Problem::Gone
        );
        assert_eq!(
            tool("Sign in to confirm you're not a bot"),
            Problem::Refused
        );
        assert_eq!(tool("HTTP Error 429: Too Many Requests"), Problem::Refused);
        assert_eq!(
            tool("Unsupported URL: https://example.org/"),
            Problem::Changed
        );
        assert_eq!(
            tool("Unable to download webpage: <urlopen error [Errno 11001] getaddrinfo failed>"),
            Problem::Offline
        );
        assert_eq!(tool("something else"), Problem::Failed);
        assert_eq!(
            tool_problem(&ProcError::Start(
                "yt-dlp".into(),
                std::io::Error::from(std::io::ErrorKind::NotFound)
            )),
            Problem::NoTools
        );
    }
}
