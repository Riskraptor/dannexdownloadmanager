//! What TMDB is asked, off the window's thread: the window reads what came ([`Answer`]) and is
//! drawn again when more does. Each answer is kept on this computer (`films` in the data folder,
//! five months at most): shown at once the next time, and asked again after a week.

use std::any::Any;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use mdm_films::{self as films, Details, Episode, Film, Kept, Kind, Service, Shelf, Size};

use super::FilmSettings;
use super::pictures::{Picture, Pictures};

/// How long an answer may take.
const TIMEOUT: Duration = Duration::from_secs(15);

/// Asked at most this many at once (a page of posters).
const AT_ONCE: usize = 6;

/// The largest answer read: a film's page is under 1 MB, a picture under 600 KB.
const LARGEST: usize = 8 << 20;

/// One that failed is asked again after this, when still looked at.
const AGAIN: Duration = Duration::from_secs(20);

/// The most room on the disk.
const ROOM: u64 = 256 << 20;

/// The most answers held in memory.
const HELD: usize = 400;

/// What the window has of an answer.
#[derive(Clone, Debug)]
pub enum Answer<T> {
    /// Not asked: there's no key, or it was only to be read if it is kept.
    Unasked,
    Waiting,
    Ready(Arc<T>),
    /// No answer came (why is in the log); asked again in a while.
    Failed,
}

impl<T> Answer<T> {
    pub fn ready(&self) -> Option<&Arc<T>> {
        match self {
            Answer::Ready(a) => Some(a),
            _ => None,
        }
    }

    pub fn waiting(&self) -> bool {
        matches!(self, Answer::Waiting)
    }
}

type Held = Arc<dyn Any + Send + Sync>;

enum State {
    /// Looked for on the disk only, and not there.
    Absent,
    Waiting,
    Ready(Held),
    Failed(Instant),
}

struct Entry {
    state: State,
    used: u64,
}

struct Running {
    rt: tokio::runtime::Handle,
    ctx: egui::Context,
    /// None: there's no key, so TMDB isn't asked; the free films' pictures still come.
    service: Option<Service>,
    kept: Option<Kept>,
    answers: HashMap<String, Entry>,
    pictures: Pictures,
    clock: u64,
    /// Answers asked before the key or the language changed are dropped.
    generation: u64,
}

static RUNNING: LazyLock<Mutex<Option<Running>>> = LazyLock::new(|| Mutex::new(None));
static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(AT_ONCE);

fn running<T>(f: impl FnOnce(&mut Running) -> T) -> Option<T> {
    RUNNING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_mut()
        .map(f)
}

fn folder() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("films"))
}

/// TMDB's name of an interface language: "pt-br" → "pt-BR".
fn language(code: &str) -> String {
    match code.split_once('-') {
        Some((l, region)) if region.len() == 2 => {
            format!("{}-{}", l.to_lowercase(), region.to_uppercase())
        }
        Some((l, _)) => l.to_lowercase(),
        None => code.to_lowercase(),
    }
}

/// The address asked instead of TMDB's, for tests and pictures of the app (its own test server
/// on this computer alone).
fn lab() -> Option<url::Url> {
    let u = url::Url::parse(&std::env::var("MDM_FILMS_AT").ok()?).ok()?;
    let here = matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    here.then_some(u)
}

/// Follows the settings and the interface language (cheap while neither changed).
pub fn configure(rt: &tokio::runtime::Handle, ctx: &egui::Context, s: &FilmSettings) {
    static LAST: Mutex<Option<(String, &'static str)>> = Mutex::new(None);
    {
        let mut last = LAST
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let code = crate::i18n::code();
        if last
            .as_ref()
            .is_some_and(|(key, c)| *key == s.key && *c == code)
        {
            return;
        }
        *last = Some((s.key.clone(), code));
    }
    let country = crate::regional::country().unwrap_or_else(|| "US".to_owned());
    let lab = lab();
    let token = match (s.token(), &lab) {
        ("", Some(_)) => "lab",
        (t, _) => t,
    };
    let service =
        Service::new(token, &language(crate::i18n::code()), &country).and_then(|s| match &lab {
            Some(at) => s.at(at),
            None => Some(s),
        });
    start(rt, ctx, service, folder().map(|d| Kept::at(&d)));
}

/// Asks `service` from now on (None: nobody), its answers kept in `kept`.
fn start(
    rt: &tokio::runtime::Handle,
    ctx: &egui::Context,
    service: Option<Service>,
    kept: Option<Kept>,
) {
    let mut running = RUNNING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if running.as_ref().is_some_and(|r| r.service == service) {
        return;
    }
    // The same folder goes on with its handle, which knows what was forgotten.
    let before = running.as_ref().and_then(|r| r.kept.clone());
    let kept = match (before, kept) {
        (Some(b), Some(k)) if b.same_folder(&k) => Some(b),
        (_, k) => k,
    };
    if let Some(k) = kept.clone() {
        crate::launch::blocking(rt, move || k.tidy(ROOM));
    }
    let generation = running.as_ref().map_or(0, |r| r.generation) + 1;
    *running = Some(Running {
        rt: rt.clone(),
        ctx: ctx.clone(),
        service,
        kept,
        answers: HashMap::new(),
        pictures: Pictures::default(),
        clock: 0,
        generation,
    });
}

/// Whether films can be looked up at all: there's a key.
pub fn ready() -> bool {
    running(|r| r.service.is_some()).unwrap_or(false)
}

/// The window is drawn again in `after`.
pub fn look_again(after: Duration) {
    running(|r| r.ctx.request_repaint_after(after));
}

/// Everything looked up is forgotten, on the disk too (beside the window).
pub fn forget_all() {
    running(|r| {
        r.answers.clear();
        r.pictures = Pictures::default();
        r.generation += 1;
        // Nothing of it is read again from now on, however long the disk takes.
        if let Some(k) = r.kept.take().map(|k| k.forget()) {
            r.kept = Some(k.clone());
            crate::launch::blocking(&r.rt, move || {
                if let Err(e) = k.settle() {
                    tracing::warn!("films: what was looked up couldn't all be removed: {e}");
                }
            });
        }
    });
}

/// Films and series named `words`. `ask`: TMDB may be asked (else only what is kept).
pub fn found(words: &str, kind: Option<Kind>, year: Option<u16>, ask: bool) -> Answer<Vec<Film>> {
    get(
        ask,
        |s| s.search(words, kind, year),
        move |b| films::found(b, kind.unwrap_or_default()),
    )
}

/// A row of films to look through.
pub fn shelf(shelf: Shelf) -> Answer<Vec<Film>> {
    get(
        true,
        |s| s.shelf(shelf),
        move |b| films::found(b, shelf.kind()),
    )
}

/// All a film's page shows.
pub fn details(kind: Kind, id: u64, ask: bool) -> Answer<Details> {
    get(
        ask,
        |s| s.details(kind, id),
        move |b| films::details(b, kind),
    )
}

/// A season's episodes.
pub fn season(series: u64, number: u16, ask: bool) -> Answer<Vec<Episode>> {
    get(ask, |s| s.season(series, number), films::season)
}

/// A picture of TMDB's, by the path an answer gave.
pub fn picture(path: &str, size: Size) -> Picture {
    let url = running(|r| r.service.as_ref()?.picture(path, size)).flatten();
    url.map_or(Picture::None, picture_at)
}

/// The picture at `url` (the Internet Archive's of a free film).
pub fn picture_at(url: url::Url) -> Picture {
    running(|r| {
        r.clock += 1;
        let (now, generation) = (r.clock, r.generation);
        if let Some(p) = r.pictures.get(&r.ctx, url.as_str(), now) {
            return p;
        }
        let name = url.to_string();
        r.pictures.waits(&name, now);
        let (kept, ctx) = (r.kept.clone(), r.ctx.clone());
        r.rt.spawn(async move {
            let image = match bytes(&name, &url, None, kept.as_ref(), true).await {
                Ok((bytes, _)) => super::pictures::decode(bytes).await,
                Err(e) => {
                    tracing::debug!("films: a picture didn't come: {e}");
                    None
                }
            };
            running(|r| {
                if r.generation == generation {
                    r.pictures.came(&name, image);
                }
            });
            ctx.request_repaint();
        });
        Picture::Waiting
    })
    .unwrap_or(Picture::None)
}

/// The answer to a question, asked now when it wasn't.
fn get<T: Send + Sync + 'static>(
    may_ask: bool,
    question: impl FnOnce(&Service) -> Option<films::Ask>,
    read: impl Fn(&[u8]) -> Result<T, String> + Send + Sync + 'static,
) -> Answer<T> {
    running(|r| {
        let Some(q) = r.service.as_ref().and_then(question) else {
            return Answer::Unasked;
        };
        r.clock += 1;
        let clock = r.clock;
        if let Some(e) = r.answers.get_mut(&q.name) {
            e.used = clock;
            match &e.state {
                State::Ready(a) => {
                    return match a.clone().downcast::<T>() {
                        Ok(a) => Answer::Ready(a),
                        Err(_) => Answer::Unasked,
                    };
                }
                State::Waiting => return Answer::Waiting,
                State::Failed(at) if !may_ask || at.elapsed() < AGAIN => {
                    return Answer::Failed;
                }
                State::Absent if !may_ask => return Answer::Unasked,
                State::Absent | State::Failed(..) => {}
            }
        }
        r.let_go();
        r.answers.insert(
            q.name.clone(),
            Entry {
                state: State::Waiting,
                used: clock,
            },
        );
        let (kept, ctx, generation) = (r.kept.clone(), r.ctx.clone(), r.generation);
        r.rt.spawn(async move {
            let name = q.name.clone();
            let say = |state: State| {
                running(|r| {
                    if r.generation == generation
                        && let Some(e) = r.answers.get_mut(&name)
                    {
                        e.state = state;
                    }
                });
                ctx.request_repaint();
            };
            let read = |b: &[u8]| read(b).map(|t| Arc::new(t) as Held);
            // What is kept shows at once; after a week it is asked again all the same.
            let old = from_disk(kept.as_ref(), &q.name).await;
            let mut shown = false;
            if let Some((b, age)) = &old
                && let Ok(a) = read(b)
            {
                say(State::Ready(a));
                shown = true;
                if *age < films::FRESH {
                    return;
                }
            }
            if !may_ask {
                if !shown {
                    say(State::Absent);
                }
                return;
            }
            let answer = match bytes(&q.name, &q.url, Some(&q.bearer), kept.as_ref(), false).await {
                Ok((b, fresh)) => read(&b).map(|a| (a, b, fresh)),
                Err(e) => Err(e),
            };
            match answer {
                Ok((a, b, _)) => {
                    say(State::Ready(a));
                    keep(kept, q.name, b).await;
                }
                Err(why) => {
                    tracing::info!("films: no answer from TMDB: {why}");
                    if !shown {
                        say(State::Failed(Instant::now()));
                    }
                }
            }
        });
        Answer::Waiting
    })
    .unwrap_or(Answer::Unasked)
}

impl Running {
    /// The answers used longest ago go, past [`HELD`] (they are on the disk).
    fn let_go(&mut self) {
        if self.answers.len() < HELD {
            return;
        }
        let mut by_use: Vec<(u64, String)> = self
            .answers
            .iter()
            .filter(|(_, e)| !matches!(e.state, State::Waiting))
            .map(|(n, e)| (e.used, n.clone()))
            .collect();
        by_use.sort_unstable();
        for (_, n) in by_use.into_iter().take(HELD / 4) {
            self.answers.remove(&n);
        }
    }
}

async fn from_disk(kept: Option<&Kept>, name: &str) -> Option<(Vec<u8>, Duration)> {
    let (k, name) = (kept?.clone(), name.to_owned());
    crate::launch::blocking_here(move || k.get(&name))
        .await
        .ok()?
}

async fn keep(kept: Option<Kept>, name: String, bytes: Vec<u8>) {
    let Some(k) = kept else { return };
    let put = crate::launch::blocking_here(move || k.put(&name, &bytes)).await;
    if let Ok(Err(e)) = put {
        tracing::warn!("films: an answer couldn't be kept: {e}");
    }
}

/// `url`'s bytes: kept as `name` (`kept_first`: a picture never changes), else asked of the
/// web through the person's proxy, DNS and adapter. Whether they came from the web.
async fn bytes(
    name: &str,
    url: &url::Url,
    bearer: Option<&str>,
    kept: Option<&Kept>,
    kept_first: bool,
) -> Result<(Vec<u8>, bool), String> {
    if kept_first && let Some((b, _)) = from_disk(kept, name).await {
        return Ok((b, false));
    }
    let _slot = SLOTS.acquire().await.map_err(|e| e.to_string())?;
    let b = tokio::time::timeout(TIMEOUT, fetch(url, bearer))
        .await
        .map_err(|_| "no answer".to_owned())??;
    if kept_first {
        keep(kept.cloned(), name.to_owned(), b.clone()).await;
    }
    Ok((b, true))
}

async fn fetch(url: &url::Url, bearer: Option<&str>) -> Result<Vec<u8>, String> {
    let client = client(url)?;
    let mut tries = 0;
    let mut answer = loop {
        let mut q = client.get(url.as_str());
        if let Some(b) = bearer {
            q = q.bearer_auth(b);
        }
        let a = q.send().await.map_err(|e| e.without_url().to_string())?;
        // Too many at once: as long as it says, a few seconds at most.
        if a.status().as_u16() == 429 && tries < 2 {
            tries += 1;
            let wait = a
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
                .unwrap_or(1);
            tokio::time::sleep(Duration::from_secs(wait.clamp(1, 5))).await;
            continue;
        }
        break a;
    };
    let status = answer.status();
    let mut out = Vec::new();
    while let Some(part) = answer
        .chunk()
        .await
        .map_err(|e| e.without_url().to_string())?
    {
        if out.len() + part.len() > LARGEST {
            return Err("too large".to_owned());
        }
        out.extend_from_slice(&part);
    }
    // A refusal says why in its body (`mdm_films::read`).
    if !status.is_success() && bearer.is_none() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    if !status.is_success() && !out.starts_with(b"{") {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    Ok(out)
}

/// A server's client, with how DDM connected when it was made.
type Made = (String, String, reqwest::Client);

/// A client for `url`'s server, kept while the person's proxy, DNS and adapter stay as they
/// are (a page of posters comes over one connection).
fn client(url: &url::Url) -> Result<reqwest::Client, String> {
    static CLIENTS: Mutex<Vec<Made>> = Mutex::new(Vec::new());
    let net = crate::settings::own_net();
    let how = format!("{:?}{:?}{:?}", net.route, net.proxy, net.dns);
    let host = url.host_str().unwrap_or_default().to_owned();
    let mut clients = CLIENTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    clients.retain(|(_, h, _)| *h == how);
    if let Some((_, _, c)) = clients.iter().find(|(h, _, _)| *h == host) {
        return Ok(c.clone());
    }
    let c = mdm_engine::http_client(&net, url).map_err(|e| e.to_string())?;
    clients.push((host, how, c.clone()));
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_as_tmdb_names_them() {
        assert_eq!(language("en"), "en");
        assert_eq!(language("pt-br"), "pt-BR");
        assert_eq!(language("zh-hans"), "zh");
        assert_eq!(language("DE"), "de");
    }

    /// `f`'s answer once it isn't waiting.
    fn settled<T>(mut f: impl FnMut() -> Answer<T>) -> Answer<T> {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let a = f();
            if !a.waiting() {
                return a;
            }
            assert!(Instant::now() < until, "no answer");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The whole way, against the test server's film service: nothing goes out before the
    /// person's word; then the film, its page and its picture come, are kept on the disk, and
    /// show without anyone being asked again.
    #[test]
    fn nothing_is_asked_before_the_person_says_so_and_answers_are_kept() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let at = url::Url::parse(&lab.url("/")).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let service = |key: &str| Service::new(key, "en", "US").unwrap().at(&at);
        let film = |ask| found("Sintel", Some(Kind::Film), Some(2010), ask);
        let kept = || Some(Kept::at(dir.path()));
        start(rt.handle(), &ctx, service("first-key"), kept());

        assert!(matches!(settled(|| film(false)), Answer::Unasked));
        assert!(matches!(settled(|| film(false)), Answer::Unasked));
        assert_eq!(lab.log().len(), 0, "asked without the person's word");

        let list = settled(|| film(true)).ready().cloned().expect("an answer");
        assert_eq!((list.len(), list[0].title.as_str()), (1, "Sintel"));
        let id = list[0].id;
        let page = settled(|| details(Kind::Film, id, true));
        let page = page.ready().expect("its page");
        assert_eq!((page.minutes, page.trailer.is_some()), (Some(15), true));
        let path = list[0].poster.clone().unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        while !matches!(picture(&path, Size::Large), Picture::Ready(..)) {
            assert!(Instant::now() < until, "no picture");
            std::thread::sleep(Duration::from_millis(10));
        }
        let asked = lab.log();
        assert_eq!(asked.len(), 3);
        // The key goes with a question, never with a picture, and never in an address.
        for q in &asked {
            let picture = q.path.starts_with("/t/p/");
            assert_eq!(q.authorization.is_none(), picture, "{}", q.path);
            assert!(!q.query.as_deref().unwrap_or("").contains("first-key"));
        }

        // Another run (another key, so that nothing is held in memory): from the disk alone.
        start(rt.handle(), &ctx, service("second-key"), kept());
        assert!(settled(|| film(false)).ready().is_some());
        assert!(settled(|| details(Kind::Film, id, true)).ready().is_some());
        assert_eq!(lab.log().len(), 3, "a fresh answer was asked again");

        // Refused: said, and not asked over and over.
        let refused = || found("refused", None, None, true);
        assert!(matches!(settled(refused), Answer::Failed));
        assert!(matches!(refused(), Answer::Failed));
        assert_eq!(lab.log().len(), 4);

        forget_all();
        assert!(matches!(settled(|| film(false)), Answer::Unasked));
        start(rt.handle(), &ctx, None, None);
        assert!(!ready());
    }
}
