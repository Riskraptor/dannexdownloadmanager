//! A folder of files somewhere, given by its address and read whole, the folders in it too: an
//! "Index of" page, an FTP server's folder, a Google Drive folder everybody may open, the files of
//! a GitHub release, a model's or a dataset's repository at Hugging Face. Link grabber lists its
//! files to tick, and what is downloaded keeps its folders.
//!
//! Each kind of place knows how its own list is written ([`index`], [`drive`], [`github`],
//! [`hub`]; FTP's is the engine's); this module asks, goes through the folders inside and keeps
//! to the limits. A place is asked as its pages are asked by a browser: nothing it keeps to its
//! members is got at.

use std::collections::{HashSet, VecDeque};
use std::hash::Hash as Key;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mdm_engine::Options;
use mdm_engine::verify::Hash;
use reqwest::header::{ACCEPT, COOKIE, HeaderMap, HeaderValue, USER_AGENT};
use tokio::task::JoinSet;
use url::Url;

use crate::Fault;

mod drive;
mod github;
mod hub;
mod index;
#[cfg(test)]
mod tests;

/// The most files listed of one folder, the most folders read inside it, and how many deep.
const FILES_MAX: usize = 20_000;
const FOLDERS_MAX: usize = 1_000;
const DEPTH_MAX: usize = 20;
/// Folders read at once, from one server.
const AT_ONCE: usize = 3;
/// How long one list may take to come, and all of them together: what has come by then is shown.
const ONE: Duration = Duration::from_secs(60);
const ALL: Duration = Duration::from_secs(300);
/// The most read of one list.
const LIST_MAX: usize = 16 << 20;

/// A file in a folder read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub url: Url,
    /// The folders it is in, from the folder given (which isn't named here).
    pub folders: Vec<String>,
    /// As the place names it, whatever that is: not yet a name the disk takes.
    pub name: String,
    /// The name is the file's; else only its title, and the server names the file when it is
    /// downloaded (a Google document).
    pub named: bool,
    pub size: Option<u64>,
    /// What the file's checksum must be, where the place says it.
    pub hash: Option<Hash>,
    /// Asking its server about it says more: its size.
    pub ask: bool,
}

impl File {
    fn new(url: Url, name: String) -> File {
        File {
            url,
            folders: Vec::new(),
            name,
            named: true,
            size: None,
            hash: None,
            ask: true,
        }
    }
}

/// A folder read: its name and its files. `cut`: there is more in it than was listed (too many,
/// too slow, a folder inside that couldn't be opened).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    pub files: Vec<File>,
    pub cut: bool,
}

/// An address that names a folder by itself, without a look at what is there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place(Kind);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Kind {
    Ftp(Url),
    Drive(drive::At),
    Release(github::At),
    Repository(hub::At),
}

impl Place {
    /// The folder `url` names. None: a file, or a page like any other (an "Index of" page is
    /// known by what is on it, [`indexed`]).
    pub fn of(url: &Url) -> Option<Place> {
        if mdm_engine::ftp::names_folder(url) {
            return Some(Place(Kind::Ftp(url.clone())));
        }
        if !matches!(url.scheme(), "http" | "https") || url.port().is_some() {
            return None;
        }
        (drive::At::of(url).map(Kind::Drive))
            .or_else(|| github::At::of(url).map(Kind::Release))
            .or_else(|| hub::At::of(url).map(Kind::Repository))
            .map(Place)
    }

    /// `url`, of an FTP server, as a folder: one written without its slash is known only by
    /// asking.
    pub fn ftp(url: &Url) -> Option<Place> {
        mdm_engine::ftp::is_ftp(url).then(|| Place(Kind::Ftp(url.clone())))
    }
}

/// The files in the folder at `place`, asked with its link's own `headers` (its cookies, its
/// login) and the person's connection. None: it couldn't be read, or holds nothing.
pub async fn read(place: Place, headers: HeaderMap, opts: Options) -> Option<Folder> {
    let folder = match place.0 {
        Kind::Ftp(url) => ftp(&url, &headers, &opts).await,
        Kind::Drive(at) => {
            let web = Web::new(at.page(), headers, opts)?;
            at.read(web).await
        }
        Kind::Release(at) => {
            let web = Web::new(at.page(), headers, opts)?;
            at.read(&web).await
        }
        Kind::Repository(at) => {
            let web = Web::new(at.page(), headers, opts)?;
            at.read(&web).await
        }
    };
    folder.filter(|f| !f.files.is_empty())
}

/// The files of the "Index of" page `html`, read at `at`, and of the folders it leads to. None:
/// it is no such page, or has none.
pub async fn indexed(html: &str, at: &Url, headers: HeaderMap, opts: Options) -> Option<Folder> {
    let first = index::read(html, at)?;
    let web = Web::new(at.clone(), headers, opts)?;
    let (files, cut) = walk(first, move |url: Url| {
        let web = web.clone();
        async move {
            let page = web.get(&url, "text/html").await.ok()?;
            index::read(&page.text, &page.at)
        }
    })
    .await;
    let name = last_part(at).unwrap_or_else(|| host(at));
    (!files.is_empty()).then_some(Folder { name, files, cut })
}

async fn ftp(url: &Url, headers: &HeaderMap, opts: &Options) -> Option<Folder> {
    let read = mdm_engine::ftp::list_folder(url, headers, opts, FILES_MAX).await;
    let listing = read
        .inspect_err(|e| tracing::info!("folder: the FTP server's list: {e}"))
        .ok()?;
    let files = listing.files.into_iter().map(|f| File {
        folders: f.folders,
        ask: f.size.is_none(),
        size: f.size,
        ..File::new(f.url, f.name)
    });
    Some(Folder {
        name: last_part(url).unwrap_or_else(|| host(url)),
        files: files.collect(),
        cut: listing.cut,
    })
}

/// What one list holds: its files, and the folders in it, each with how it is asked for.
#[derive(Debug, PartialEq, Eq)]
struct Held<At> {
    files: Vec<File>,
    folders: Vec<(String, At)>,
}

/// The files of `first` and of every folder in it, read with `read` a few at a time; and whether
/// some were left out.
async fn walk<At, Read, Reading>(first: Held<At>, read: Read) -> (Vec<File>, bool)
where
    At: Clone + Eq + Key + Send + 'static,
    Read: Fn(At) -> Reading,
    Reading: Future<Output = Option<Held<At>>> + Send + 'static,
{
    let began = Instant::now();
    let mut files: Vec<File> = Vec::new();
    let mut cut = false;
    let mut waiting: VecDeque<(Vec<String>, At)> = VecDeque::new();
    let mut seen: HashSet<At> = HashSet::new();
    let mut take = |held: Held<At>, folders: Vec<String>, waiting: &mut VecDeque<_>| {
        let room = FILES_MAX - files.len();
        let mut left = held.files.len() > room;
        files.extend(held.files.into_iter().take(room).map(|f| File {
            folders: folders.clone(),
            ..f
        }));
        for (name, at) in held.folders {
            // A folder that leads back to one read already (a link to the folder above).
            if !seen.insert(at.clone()) {
                continue;
            }
            if folders.len() == DEPTH_MAX || seen.len() > FOLDERS_MAX {
                left = true;
                continue;
            }
            let inside = folders.iter().cloned().chain([name]).collect();
            waiting.push_back((inside, at));
        }
        left
    };
    cut |= take(first, Vec::new(), &mut waiting);
    while !waiting.is_empty() {
        if began.elapsed() > ALL {
            cut = true;
            break;
        }
        let now: Vec<_> = waiting.drain(..waiting.len().min(AT_ONCE)).collect();
        let mut asked = JoinSet::new();
        for (k, (_, at)) in now.iter().enumerate() {
            let reading = read(at.clone());
            asked.spawn(async move { (k, reading.await) });
        }
        let mut came: Vec<Option<Held<At>>> = now.iter().map(|_| None).collect();
        while let Some(one) = asked.join_next().await {
            if let Ok((k, held)) = one {
                came[k] = held;
            }
        }
        for ((folders, _), held) in now.into_iter().zip(came) {
            match held {
                Some(held) => cut |= take(held, folders, &mut waiting),
                None => {
                    tracing::info!("folder: one inside couldn't be opened");
                    cut = true;
                }
            }
        }
    }
    (files, cut)
}

/// How a place's lists are asked for: the engine's client (the person's proxy, DNS and adapter),
/// and what the link came with, which goes to the link's own server alone.
#[derive(Clone)]
struct Web(Arc<Asking>);

struct Asking {
    home: Url,
    headers: HeaderMap,
    opts: Options,
    client: reqwest::Client,
}

/// A list as it came: where its redirects ended, its headers, its text.
struct Page {
    at: Url,
    headers: HeaderMap,
    text: String,
}

impl Web {
    /// For the lists on `home`'s server.
    fn new(home: Url, headers: HeaderMap, opts: Options) -> Option<Web> {
        let client = mdm_engine::http_client(&opts, &home)
            .inspect_err(|e| tracing::info!("folder: {e}"))
            .ok()?;
        Some(Web(Arc::new(Asking {
            home,
            headers,
            opts,
            client,
        })))
    }

    async fn get(&self, url: &Url, accept: &'static str) -> Result<Page, Fault> {
        let asking = &*self.0;
        let network = |e: reqwest::Error| Fault::Network(e.without_url().to_string());
        let mut headers = HeaderMap::new();
        if url.origin() == asking.home.origin() {
            headers = asking.headers.clone();
        } else if let Some(agent) = asking.headers.get(USER_AGENT) {
            headers.insert(USER_AGENT, agent.clone());
        }
        if !headers.contains_key(USER_AGENT)
            && let Ok(agent) = HeaderValue::from_str(&asking.opts.user_agent)
        {
            headers.insert(USER_AGENT, agent);
        }
        // The person's own cookies for the site (Options -> Sites Logins), unless the link came
        // with its browser's.
        if !headers.contains_key(COOKIE)
            && let Some(jar) = &asking.opts.cookies
        {
            jar.attach(&mut headers, url);
        }
        headers.insert(ACCEPT, HeaderValue::from_static(accept));
        let request = asking.client.get(url.clone()).headers(headers);
        let mut answer = request.timeout(ONE).send().await.map_err(network)?;
        if !answer.status().is_success() {
            let status = answer.status().as_u16();
            tracing::info!("folder: {} answered {status}", host(url));
            return Err(Fault::Status(status));
        }
        let mut body = Vec::new();
        while let Some(part) = answer.chunk().await.map_err(network)? {
            body.extend_from_slice(&part);
            if body.len() > LIST_MAX {
                return Err(Fault::NotPage);
            }
        }
        Ok(Page {
            at: answer.url().clone(),
            headers: answer.headers().clone(),
            text: String::from_utf8_lossy(&body).into_owned(),
        })
    }
}

fn host(url: &Url) -> String {
    url.host_str().unwrap_or_default().to_owned()
}

/// The last part of `url`'s path that isn't empty, as it reads.
fn last_part(url: &Url) -> Option<String> {
    let path = url.path().split(";type=").next()?;
    let last = path.rsplit('/').find(|p| !p.is_empty())?;
    Some(plain(last))
}

/// A part of an address as it reads (`%20` is a space).
fn plain(part: &str) -> String {
    percent_encoding::percent_decode_str(part)
        .decode_utf8_lossy()
        .into_owned()
}
