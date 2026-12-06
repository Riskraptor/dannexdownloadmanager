//! One Find subtitles at a time (a new one takes the place of one under way): the video found
//! and hashed, the providers asked, the best one taken by itself or the person's pick, saved
//! beside the video and loaded into its player. It runs on the runtime; the window reads its
//! state ([`Job`]) at each pass.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Instant;

use mdm_tools::subtitles_find::{
    self as sf, Candidate, Config, Found, OpenSubtitles, Problem, Provider, Query, langs,
};

use super::prefs::{self, Prefs};
use super::target::{self, Ask, Target};
use crate::app::player;

/// Where it is.
#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    /// The video read, the providers asked.
    Searching,
    /// Found, none clearly the one: the person picks.
    Choosing,
    /// Candidate `i`'s file being got.
    Fetching(usize),
    /// Saved (and shown in its player): in which language.
    Done(String),
    /// Nothing found (or offline): said so, in words.
    Nothing(String),
    /// It went wrong: why, in words.
    Failed(String),
}

pub struct Job {
    pub round: u64,
    pub ask: Ask,
    pub target: Option<Target>,
    pub query: Option<Query>,
    pub cfg: Option<Config>,
    /// The languages searched, the most wanted first.
    pub langs: Vec<String>,
    pub stage: Stage,
    pub found: Vec<Candidate>,
    /// What went wrong at a provider, in words (beside the outcome).
    pub notes: Vec<String>,
    /// The window shows (asked from the player: only once there is something to choose).
    pub shown: bool,
    pub from_player: bool,
    pub done_at: Option<Instant>,
    /// An OpenSubtitles account is set, and its username.
    pub account: bool,
    pub account_user: String,
    pub ui: super::window::Ui,
}

static JOB: LazyLock<Mutex<Option<Job>>> = LazyLock::new(Default::default);
static CTX: LazyLock<Mutex<Option<egui::Context>>> = LazyLock::new(Default::default);
static GEN: AtomicU64 = AtomicU64::new(0);

/// A test's own providers in place of the real ones.
#[cfg(test)]
pub static TEST_CONFIG: LazyLock<Mutex<Option<Config>>> = LazyLock::new(Default::default);

pub fn lock() -> MutexGuard<'static, Option<Job>> {
    JOB.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn repaint() {
    if let Some(ctx) = CTX
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
    {
        ctx.request_repaint();
    }
}

/// `p` at `provider`, in words.
pub fn words(p: &Problem, provider: Provider) -> String {
    let source = provider.name();
    match p {
        // i18n: Find subtitles: no network (the subtitle sites can't be reached)
        Problem::Offline => crate::i18n::t("Offline").to_owned(),
        Problem::Unavailable => crate::i18n::fmt(
            // i18n: Find subtitles: a subtitle site ({site}: Gestdown, OpenSubtitles) didn't answer in time or had an error
            crate::i18n::t("{site} didn't answer"),
            &[("site", source)],
        ),
        Problem::RateLimited => crate::i18n::fmt(
            // i18n: Find subtitles: a subtitle site ({site}) asked DDM to wait (too many requests)
            crate::i18n::t("{site} is busy"),
            &[("site", source)],
        ),
        // i18n: Find subtitles: OpenSubtitles refused the person's API key, or their username and password
        Problem::KeyRefused => crate::i18n::t("OpenSubtitles didn't accept the key").to_owned(),
        // i18n: Find subtitles: the person's OpenSubtitles account has no downloads left today
        Problem::Quota(_) => crate::i18n::t("No OpenSubtitles downloads left today").to_owned(),
        // i18n: Find subtitles: what the site sent isn't a subtitle file DDM keeps (SRT, ASS, VTT)
        Problem::NotSubtitle => crate::i18n::t("Not a subtitle file").to_owned(),
        // i18n: Find subtitles: what the site sent is far larger than a subtitle file
        Problem::TooBig => crate::i18n::t("Too large for a subtitle file").to_owned(),
        Problem::Disk(e) => crate::i18n::fmt(
            // i18n: Find subtitles: the subtitle file couldn't be written beside the video, with the reason
            crate::i18n::t("Couldn't save it: {error}"),
            &[("error", e)],
        ),
    }
}

/// "Subtitles: English ✓": what the player and the window say once one is loaded.
pub fn done_words(code: &str) -> String {
    crate::i18n::fmt(
        // i18n: Find subtitles, in the window and on the Dannex Player's picture once a subtitle was found and loaded: {language} is the subtitle's language by its own name ("English", "Deutsch"); keep the check mark
        crate::i18n::t("Subtitles: {language} ✓"),
        &[("language", langs::native(code))],
    )
}

/// The providers to ask: Gestdown, and OpenSubtitles with the person's key (read from the
/// keychain: not on the window's thread).
fn config(p: &Prefs, dir: Option<&Path>) -> Config {
    #[cfg(test)]
    if let Some(c) = TEST_CONFIG.lock().ok().and_then(|c| c.clone()) {
        return c;
    }
    let mut c = Config::new(crate::settings::own_net());
    c.cache = dir.map(|d| d.join("cache"));
    if p.has_account() {
        let key = prefs::open(&p.os_key);
        if !key.is_empty() {
            c.opensubtitles = Some(OpenSubtitles {
                base: sf::OPENSUBTITLES.to_owned(),
                key,
                user: p.os_user.clone(),
                password: prefs::open(&p.os_password),
            });
        }
    }
    c
}

/// The video's name read, its hash taken, and every provider asked.
pub async fn find(cfg: &Config, t: &Target, langs: Vec<String>) -> (Query, Found) {
    let hash = target::hash(t).await;
    let q = Query {
        name: sf::parse(&t.name(), t.folder.as_deref(), t.episode),
        size: t.size,
        hash,
        langs,
    };
    let found = sf::search(cfg, &q).await;
    (q, found)
}

/// Candidate `c` got and saved beside `video` (a file DDM wrote before may be replaced, never
/// the person's own); the record of files written kept in `dir` (Find subtitles' folder).
/// Where it is, or why not, in words.
pub async fn take(
    cfg: &Config,
    q: &Query,
    c: &Candidate,
    video: &Path,
    dir: Option<PathBuf>,
) -> Result<PathBuf, String> {
    let sub = sf::fetch(cfg, q, c)
        .await
        .map_err(|p| words(&p, c.provider))?;
    let video = video.to_owned();
    crate::launch::blocking_here(move || {
        let mut p = dir.as_deref().map(Prefs::load).unwrap_or_default();
        let path = sf::save(&video, &sub, &|x| p.ours(x))
            .map_err(|e| words(&Problem::Disk(e.to_string()), Provider::Gestdown))?;
        p.wrote(&path);
        if let Some(dir) = &dir
            && let Err(e) = p.save(dir)
        {
            tracing::warn!("subtitles: what was written couldn't be noted: {e}");
        }
        Ok(path)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Find subtitles for `ask`; `from_player`: asked with D in the player (no window unless there
/// is something to choose or to fix).
pub fn open(ask: Ask, rt: &tokio::runtime::Handle, ctx: &egui::Context, from_player: bool) {
    *CTX.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(ctx.clone());
    let round = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    if from_player {
        player::say(
            ask.item,
            // i18n: on the Dannex Player's picture while subtitles are looked for (D)
            crate::i18n::t("Finding subtitles..."),
        );
    }
    *lock() = Some(Job {
        round,
        ask: ask.clone(),
        target: None,
        query: None,
        cfg: None,
        langs: Vec::new(),
        stage: Stage::Searching,
        found: Vec::new(),
        notes: Vec::new(),
        shown: !from_player,
        from_player,
        done_at: None,
        account: false,
        account_user: String::new(),
        ui: Default::default(),
    });
    search(rt, round, ask, None);
    ctx.request_repaint();
}

/// Search again: another language first, or the account changed.
pub fn again(rt: &tokio::runtime::Handle, first: Option<String>) {
    let ask = {
        let mut g = lock();
        let Some(j) = g.as_mut() else { return };
        j.round = GEN.fetch_add(1, Ordering::SeqCst) + 1;
        j.stage = Stage::Searching;
        j.found.clear();
        j.notes.clear();
        j.done_at = None;
        j.ui.rows = Default::default();
        (j.round, j.ask.clone())
    };
    search(rt, ask.0, ask.1, first);
    repaint();
}

/// The search under way for generation `round` (a later one's answer wins).
fn search(rt: &tokio::runtime::Handle, round: u64, ask: Ask, first: Option<String>) {
    let handle = rt.clone();
    rt.spawn(async move {
        let a = ask.clone();
        let ready = crate::launch::blocking_here(move || {
            let dir = prefs::folder();
            let mut p = dir.as_deref().map(Prefs::load).unwrap_or_default();
            if let Some(code) = &first {
                p.picked(code);
                if let Some(dir) = &dir {
                    let _ = p.save(dir);
                }
            }
            let cfg = config(&p, dir.as_deref());
            let wanted = langs::wanted(crate::i18n::code(), &p.languages);
            let wanted = match &first {
                Some(code) => std::iter::once(code.clone())
                    .chain(wanted.into_iter().filter(|w| w != code))
                    .take(4)
                    .collect(),
                None => wanted,
            };
            let account = (p.has_account(), p.os_user.clone());
            (cfg, wanted, account, target::resolve(&a))
        })
        .await;
        let Ok((cfg, wanted, (account, account_user), target)) = ready else {
            return;
        };
        let Some(target) = target else {
            settle_failed(
                round,
                // i18n: Find subtitles: the download has no video file to find subtitles for
                crate::i18n::t("No video in it.").to_owned(),
            );
            return;
        };
        {
            let mut g = lock();
            let Some(j) = g.as_mut().filter(|j| j.round == round) else {
                return;
            };
            j.target = Some(target.clone());
            j.langs = wanted.clone();
            j.account = account;
            j.account_user = account_user;
        }
        repaint();
        let (q, found) = find(&cfg, &target, wanted).await;
        settle(&handle, round, cfg, q, found);
    });
}

fn settle_failed(round: u64, why: String) {
    let mut g = lock();
    let Some(j) = g.as_mut().filter(|j| j.round == round) else {
        return;
    };
    if j.from_player {
        player::say(j.ask.item, &why);
    }
    j.stage = Stage::Failed(why);
    j.shown = true;
    drop(g);
    repaint();
}

/// A search's answer: taken by itself when clearly right, else the list to pick from.
fn settle(rt: &tokio::runtime::Handle, round: u64, cfg: Config, q: Query, found: Found) {
    let asked = cfg.providers().len();
    let mut g = lock();
    let Some(j) = g.as_mut().filter(|j| j.round == round) else {
        return;
    };
    tracing::info!(
        "subtitles: {} found ({}), {} problem(s){}",
        found.candidates.len(),
        if q.hash.is_some() {
            "by hash and name"
        } else {
            "by name"
        },
        found.problems.len(),
        if found.clear {
            ", the first clearly"
        } else {
            ""
        }
    );
    j.notes = found
        .problems
        .iter()
        .filter(|(_, p)| !(found.offline(asked) && *p == Problem::Offline))
        .map(|(provider, p)| words(p, *provider))
        .collect();
    j.found = found.candidates.clone();
    j.query = Some(q);
    j.cfg = Some(cfg);
    if found.candidates.is_empty() {
        let why = if found.offline(asked) {
            words(&Problem::Offline, Provider::Gestdown)
        } else {
            // i18n: Find subtitles: no subtitle was found for the video in the languages asked
            crate::i18n::t("No subtitles found").to_owned()
        };
        if j.from_player {
            player::say(j.ask.item, &why);
        }
        // From the player, offline is all there is to say; otherwise the window offers another
        // language or an account.
        j.shown |= !found.offline(asked);
        j.stage = Stage::Nothing(why);
    } else if found.clear {
        drop(g);
        pick(rt, 0);
        return;
    } else {
        j.stage = Stage::Choosing;
        j.ui.rows.selected = Some(0);
        if j.from_player {
            player::say(j.ask.item, "");
        }
        j.shown = true;
    }
    drop(g);
    repaint();
}

/// Take candidate `i`: got, saved beside the video, loaded into its player.
pub fn pick(rt: &tokio::runtime::Handle, i: usize) {
    let work = {
        let mut g = lock();
        let Some(j) = g.as_mut() else { return };
        let (Some(c), Some(t), Some(q), Some(cfg)) = (
            j.found.get(i).cloned(),
            j.target.clone(),
            j.query.clone(),
            j.cfg.clone(),
        ) else {
            return;
        };
        j.stage = Stage::Fetching(i);
        (j.round, c, t, q, cfg)
    };
    let (round, c, t, q, cfg) = work;
    repaint();
    rt.spawn(async move {
        let res = take(&cfg, &q, &c, &t.video, prefs::folder()).await;
        let mut g = lock();
        let Some(j) = g.as_mut().filter(|j| j.round == round) else {
            return;
        };
        match res {
            Ok(path) => {
                tracing::info!("subtitles: {} saved beside the video", c.lang);
                let said = done_words(&c.lang);
                if let Some(from) = &t.playing {
                    player::add_subtitle(
                        t.item,
                        from,
                        &path,
                        &langs::file_tag(&c.lang),
                        langs::native(&c.lang),
                        &said,
                    );
                }
                j.stage = Stage::Done(c.lang.clone());
                j.done_at = Some(Instant::now());
                // Asked from the player and taken by itself: nothing to show but its picture.
                if !j.shown {
                    *g = None;
                }
            }
            Err(why) => {
                tracing::warn!("subtitles: not taken: {why}");
                if j.from_player {
                    player::say(j.ask.item, &why);
                }
                j.stage = Stage::Failed(why);
                j.shown = true;
            }
        }
        drop(g);
        repaint();
    });
}
