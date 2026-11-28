//! A grab running: pages fetched breadth-first a few at a time, their links followed or
//! collected, then the files' sizes asked. The window reads its [`Status`] and, once it has
//! ended, its files; a grab that ended early leaves a [`Frontier`] another can go on from.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::header::{CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE, COOKIE, HeaderMap};
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::Spec;
use crate::extract::{self, LinkKind};
use crate::filter::{self, Group, Patterns, Types};
use crate::robots::{self, Robots, Rules};

mod explore;
mod fetch;

use explore::{ask_sizes, explore};
use fetch::Ctx;

/// The most of a page read (the rest of a longer one is left: its links are mostly read).
const MAX_PAGE: usize = 8 * 1024 * 1024;
/// The most of a style sheet read.
const MAX_STYLE: usize = 2 * 1024 * 1024;
/// How long one request may take, its answer read too.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// How long a size is asked for.
const HEAD_TIMEOUT: Duration = Duration::from_secs(20);
/// The longest pause a robots.txt's `Crawl-delay` makes DDM keep (a site asking for an hour
/// would stall the grab for good).
const MAX_ROBOTS_DELAY: Duration = Duration::from_secs(10);
/// The most cookies kept from one site's answers during a grab.
const MAX_JAR: usize = 50;

/// How the grab connects: the engine's options (proxy, DNS, adapter, User-Agent, timeouts), and
/// the login and cookies for the start address's site, if any (sent there only).
#[derive(Clone, Debug, Default)]
pub struct Net {
    pub opts: mdm_engine::Options,
    pub login: Option<(String, String)>,
    /// As a browser sends them: `name=value; name2=value2`.
    pub cookies: Option<String>,
}

/// What a file found is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FoundKind {
    /// Any file (a picture, a document…); what a project from before the kinds knew.
    #[default]
    File,
    /// A page, read as one.
    Page,
    /// A style sheet.
    Style,
}

/// A file found: its address, the page it was found on (sent as the Referer when it is
/// downloaded), its name and, when known, its size.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub url: String,
    #[serde(default)]
    pub page: String,
    pub name: String,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "is_file")]
    pub kind: FoundKind,
    /// Other addresses that led to it: a page's address before the server sent it on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
}

fn is_file(k: &FoundKind) -> bool {
    *k == FoundKind::File
}

/// Why the start page gave nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fault {
    /// The server answered with this status.
    Status(u16),
    /// No answer (the error as the network library says it: for the log).
    Network(String),
    /// Its robots.txt asks robots not to visit it.
    Robots,
    /// It is a file, not a page, and not of a type being collected.
    NotPage,
}

/// How a grab ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum End {
    /// Every page within reach was explored.
    Finished,
    /// It stopped at the most pages it may explore (there were more).
    MaxPages,
    /// It stopped at the most files it may collect.
    MaxFiles,
    /// Stop was clicked.
    Stopped,
    /// The start page couldn't be read.
    Failed(Fault),
}

impl End {
    /// It ended before every page within reach was explored: another grab can go on from where
    /// it stopped ([`Crawl::frontier`]).
    pub fn early(&self) -> bool {
        matches!(self, End::MaxPages | End::MaxFiles | End::Stopped)
    }
}

/// What it is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Exploring,
    /// Asking the files' sizes: `done` of `total`.
    Sizing {
        done: usize,
        total: usize,
    },
    Ended(End),
}

/// How far it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub phase: Phase,
    /// Pages explored (by the grabs it goes on from too).
    pub pages: u32,
    /// Pages waiting to be.
    pub waiting: u32,
    pub files: usize,
    /// The address asked last.
    pub current: Option<String>,
    /// Addresses not visited because robots.txt asks so.
    pub robots_skipped: u32,
    /// Addresses that failed (an error status, no answer).
    pub failed: u32,
}

impl Default for Status {
    fn default() -> Self {
        Status {
            phase: Phase::Exploring,
            pages: 0,
            waiting: 0,
            files: 0,
            current: None,
            robots_skipped: 0,
            failed: 0,
        }
    }
}

/// Why a grab can't start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    /// The start address isn't a web address.
    Address,
    /// No file type is chosen.
    NoTypes,
}

/// A page or style sheet still to read when a grab ended early.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waiting {
    pub url: String,
    pub depth: u32,
    /// A style sheet (else a page).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub style: bool,
    /// The page it was found on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

/// Where a grab that ended early stood: what it had still to read (pages that got no answer
/// too, to be asked again) and every address it had queued or read. A grab started from it
/// ([`Crawl::resume`]) goes on there, reading nothing twice.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frontier {
    pub waiting: Vec<Waiting>,
    pub seen: Vec<String>,
    /// Pages explored so far.
    #[serde(default)]
    pub pages: u32,
}

#[derive(Default)]
struct Inner {
    status: Status,
    files: Vec<Found>,
    frontier: Option<Frontier>,
    /// The cookies the start address's site set, once it has ended.
    cookies: Option<String>,
}

/// A grab under way (or ended). Dropping it stops it.
pub struct Crawl {
    shared: Arc<Mutex<Inner>>,
    cancel: CancellationToken,
}

impl Crawl {
    /// Start grabbing with `spec` on `rt`.
    pub fn start(rt: &tokio::runtime::Handle, spec: &Spec, net: Net) -> Result<Crawl, Invalid> {
        Self::begin(rt, spec, net, None)
    }

    /// Go on from where an earlier grab with the same settings stopped: the files it found and
    /// its `frontier`. Most pages and Most files count afresh from there.
    pub fn resume(
        rt: &tokio::runtime::Handle,
        spec: &Spec,
        net: Net,
        found: Vec<Found>,
        frontier: Frontier,
    ) -> Result<Crawl, Invalid> {
        Self::begin(rt, spec, net, Some((found, frontier)))
    }

    fn begin(
        rt: &tokio::runtime::Handle,
        spec: &Spec,
        net: Net,
        from: Option<(Vec<Found>, Frontier)>,
    ) -> Result<Crawl, Invalid> {
        let spec = spec.clamped();
        let start = crate::start_url(&spec.start).ok_or(Invalid::Address)?;
        if spec.types().is_empty() {
            return Err(Invalid::NoTypes);
        }
        let shared = Arc::new(Mutex::new(Inner::default()));
        let cancel = CancellationToken::new();
        let (s, c) = (shared.clone(), cancel.clone());
        rt.spawn(async move {
            let ctx = Arc::new(Ctx::new(&spec, start, net));
            let (end, frontier) = explore(&spec, &ctx, &s, &c, from).await;
            let end = if spec.sizes && !matches!(end, End::Stopped | End::Failed(_)) {
                ask_sizes(&spec, &ctx, &s, &c).await.unwrap_or(end)
            } else {
                end
            };
            let cookies = ctx.site_cookies();
            let mut inner = s.lock().unwrap_or_else(|e| e.into_inner());
            inner.cookies = cookies;
            inner.frontier = end.early().then_some(frontier);
            inner.status.phase = Phase::Ended(end);
            inner.status.current = None;
            inner.status.waiting = 0;
        });
        Ok(Crawl { shared, cancel })
    }

    pub fn status(&self) -> Status {
        self.lock().status.clone()
    }

    /// The files found so far (all of them once it has ended).
    pub fn files(&self) -> Vec<Found> {
        self.lock().files.clone()
    }

    /// Where it stood, once it has ended early (Stop, Most pages, Most files): what
    /// [`Crawl::resume`] goes on from.
    pub fn frontier(&self) -> Option<Frontier> {
        self.lock().frontier.clone()
    }

    /// Once it has ended: the cookies the downloads of the start address's site's files need
    /// (the user's, and those the site set while it was explored: a session, a consent), as a
    /// browser sends them.
    pub fn site_cookies(&self) -> Option<String> {
        self.lock().cookies.clone()
    }

    pub fn ended(&self) -> bool {
        matches!(self.lock().status.phase, Phase::Ended(_))
    }

    /// Stop: what was found stays.
    pub fn stop(&self) {
        self.cancel.cancel();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for Crawl {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}
