//! VirusTotal, by a file's hash only: never the file. Without a key, File Properties' "Check on
//! VirusTotal" opens the hash's page in the browser ([`page`]). With the user's own free API key
//! and Options' switch, programs and archives are looked up as they finish ([`Checker`]): the
//! free API's budget (4 lookups a minute, 500 a day) is kept, a "too many requests" waits, a
//! refused key stops until the key changes, and no network waits and tries again later, so
//! nothing ever holds a download or the opening of a file.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// The API's address (a test gives its own server's).
pub const API: &str = "https://www.virustotal.com/api/v3";

/// The hash's page on VirusTotal's site.
pub fn page(sha256: &str) -> String {
    format!("https://www.virustotal.com/gui/file/{sha256}")
}

/// Where a free key is had (an account on VirusTotal's site; the key is on its profile page).
pub const JOIN: &str = "https://www.virustotal.com/gui/join-us";

/// Whether `key` looks like a VirusTotal API key (64 hex digits).
pub fn key_ok(key: &str) -> bool {
    super::hash::is_sha256(key.trim())
}

/// VirusTotal's answer about one hash, as kept with the download.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vt {
    /// It has analysed the file.
    pub known: bool,
    /// Engines that flag it as malicious, of those that gave a verdict.
    pub malicious: u32,
    pub of: u32,
    /// When it was asked (seconds since 1970).
    pub at: i64,
}

impl Vt {
    pub fn flagged(&self) -> bool {
        self.known && self.malicious > 0
    }

    pub fn clean(&self) -> bool {
        self.known && self.malicious == 0 && self.of > 0
    }
}

/// What an answer from the API means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Known {
        malicious: u32,
        of: u32,
    },
    /// VirusTotal has never seen the file (or hasn't analysed it yet).
    Unknown,
    /// The key was refused (wrong, or revoked).
    BadKey,
    /// Too many requests: the minute's or the day's budget is spent.
    TooMany,
    /// Anything else (the service's error, an answer that isn't its JSON): asked again later.
    Other(String),
}

/// The answer an HTTP `status` with `body` is (`GET /files/{hash}`).
pub fn parse(status: u16, body: &str) -> Answer {
    let json: Option<serde_json::Value> = serde_json::from_str(body).ok();
    let code = json
        .as_ref()
        .and_then(|j| j["error"]["code"].as_str())
        .unwrap_or_default()
        .to_owned();
    match status {
        200 => {
            let Some(stats) = json
                .as_ref()
                .map(|j| &j["data"]["attributes"]["last_analysis_stats"])
                .filter(|s| s.is_object())
            else {
                return if json.is_some() {
                    Answer::Unknown
                } else {
                    Answer::Other("not VirusTotal's answer".into())
                };
            };
            let n = |k: &str| stats[k].as_u64().unwrap_or(0) as u32;
            let malicious = n("malicious");
            let of = malicious + n("suspicious") + n("undetected") + n("harmless");
            if of == 0 {
                Answer::Unknown
            } else {
                Answer::Known { malicious, of }
            }
        }
        404 => Answer::Unknown,
        401 => Answer::BadKey,
        403 if code == "WrongCredentialsError" || code == "AuthenticationRequiredError" => {
            Answer::BadKey
        }
        429 => Answer::TooMany,
        _ if code == "QuotaExceededError" => Answer::TooMany,
        _ if code == "WrongCredentialsError" => Answer::BadKey,
        _ => Answer::Other(if code.is_empty() {
            format!("HTTP {status}")
        } else {
            code
        }),
    }
}

/// The free API's budget: `per_minute` lookups in any minute, `per_day` a day, none at all
/// until a pause asked for ends.
pub struct Budget {
    per_minute: usize,
    per_day: u32,
    sent: VecDeque<Instant>,
    /// (day number, lookups that day).
    day: (i64, u32),
    paused_until: Option<Instant>,
}

impl Budget {
    pub const FREE_PER_MINUTE: usize = 4;
    pub const FREE_PER_DAY: u32 = 500;

    pub fn new(per_minute: usize, per_day: u32) -> Self {
        Budget {
            per_minute,
            per_day,
            sent: VecDeque::new(),
            day: (i64::MIN, 0),
            paused_until: None,
        }
    }

    /// One lookup now (`today`: the day's number), or how long to wait for one.
    pub fn take(&mut self, now: Instant, today: i64) -> Result<(), Duration> {
        if let Some(until) = self.paused_until {
            if until > now {
                return Err(until - now);
            }
            self.paused_until = None;
        }
        if self.day.0 != today {
            self.day = (today, 0);
        }
        if self.day.1 >= self.per_day {
            // Until the day changes (checked again in a while).
            return Err(Duration::from_secs(15 * 60));
        }
        while self
            .sent
            .front()
            .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(60))
        {
            self.sent.pop_front();
        }
        if self.sent.len() >= self.per_minute {
            let oldest = self.sent[0];
            return Err(Duration::from_secs(60).saturating_sub(now.duration_since(oldest)));
        }
        self.sent.push_back(now);
        self.day.1 += 1;
        Ok(())
    }

    /// Nothing for `d` (the service said "too many requests").
    pub fn pause(&mut self, now: Instant, d: Duration) {
        self.paused_until = Some(now + d);
    }
}

/// How the automatic check stands, for Options and File Properties.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ready,
    /// The key was refused: nothing more until it changes.
    BadKey,
    /// The last lookup couldn't reach VirusTotal: tried again later.
    Offline,
}

static STATUS: AtomicU8 = AtomicU8::new(0);

pub fn status() -> Status {
    match STATUS.load(Ordering::Relaxed) {
        1 => Status::BadKey,
        2 => Status::Offline,
        _ => Status::Ready,
    }
}

fn set_status(s: Status) {
    STATUS.store(
        match s {
            Status::Ready => 0,
            Status::BadKey => 1,
            Status::Offline => 2,
        },
        Ordering::Relaxed,
    );
}

/// Look `sha256` up with `key` at `api`.
pub async fn lookup(client: &reqwest::Client, api: &str, key: &str, sha256: &str) -> Answer {
    let sent = client
        .get(format!("{api}/files/{sha256}"))
        .header("x-apikey", key)
        .header("accept", "application/json")
        .timeout(Duration::from_secs(30))
        .send()
        .await;
    match sent {
        Ok(r) => {
            let status = r.status().as_u16();
            let body = r.text().await.unwrap_or_default();
            parse(status, &body)
        }
        Err(e) => Answer::Other(e.to_string()),
    }
}

/// One answer from the checker: download `id`'s hash `sha256` is `vt`.
pub struct Found {
    pub id: u64,
    pub sha256: String,
    pub vt: Vt,
}

#[derive(Default)]
struct State {
    key: String,
    on: bool,
    jobs: VecDeque<(u64, String)>,
    /// The key the service refused: nothing is asked with it again.
    refused: Option<String>,
    api: String,
}

/// The running checker's queue, for File Properties ("Asking VirusTotal...").
static RUNNING: std::sync::OnceLock<Arc<(Mutex<State>, Condvar)>> = std::sync::OnceLock::new();

/// Whether VirusTotal is being asked (or will be) about download `id`.
pub fn asking(id: u64) -> bool {
    RUNNING
        .get()
        .is_some_and(|s| s.0.lock().unwrap().jobs.iter().any(|(i, _)| *i == id))
}

/// The automatic lookups, one at a time on a thread of their own, within the free budget.
#[derive(Clone)]
pub struct Checker {
    shared: Arc<(Mutex<State>, Condvar)>,
}

impl Checker {
    /// Answers go to `found`; `wake` is called after each (the window's repaint).
    pub fn start(
        api: &str,
        found: std::sync::mpsc::Sender<Found>,
        wake: impl Fn() + Send + 'static,
    ) -> Checker {
        let shared = Arc::new((
            Mutex::new(State {
                api: api.to_owned(),
                ..Default::default()
            }),
            Condvar::new(),
        ));
        let c = Checker {
            shared: shared.clone(),
        };
        let _ = RUNNING.set(shared.clone());
        let _ = std::thread::Builder::new()
            .name("virustotal".into())
            .spawn(move || run(&shared, &found, &wake));
        c
    }

    /// The switch and the key (Options).
    pub fn configure(&self, on: bool, key: &str) {
        let (m, cv) = &*self.shared;
        let mut s = m.lock().unwrap();
        s.on = on;
        s.key = key.trim().to_owned();
        if s.refused.as_deref() != Some(s.key.as_str()) {
            s.refused = None;
            if status() == Status::BadKey {
                set_status(Status::Ready);
            }
        }
        cv.notify_all();
    }

    /// Ask about download `id`'s hash (once: a hash already waiting isn't queued twice).
    pub fn ask(&self, id: u64, sha256: &str) {
        let (m, cv) = &*self.shared;
        let mut s = m.lock().unwrap();
        if !s.jobs.iter().any(|(i, h)| *i == id && h == sha256) {
            s.jobs.push_back((id, sha256.to_owned()));
            cv.notify_all();
        }
    }

    /// Download `id` left the list: not asked about.
    pub fn forget(&self, id: u64) {
        self.shared.0.lock().unwrap().jobs.retain(|(i, _)| *i != id);
    }
}

fn today() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| (d.as_secs() / 86_400) as i64)
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn run(
    shared: &Arc<(Mutex<State>, Condvar)>,
    found: &std::sync::mpsc::Sender<Found>,
    wake: &dyn Fn(),
) {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    let (m, cv) = &**shared;
    let mut budget = Budget::new(Budget::FREE_PER_MINUTE, Budget::FREE_PER_DAY);
    // After a failed lookup: the wait before the next (doubling up to ten minutes).
    let mut backoff = Duration::from_secs(30);
    loop {
        // Wait for something to ask, with the switch on and a key not refused.
        let (id, sha, key, api) = {
            let mut s = m.lock().unwrap();
            loop {
                let ready = s.on && !s.key.is_empty() && s.refused.is_none();
                if ready && let Some((id, sha)) = s.jobs.front().cloned() {
                    break (id, sha, s.key.clone(), s.api.clone());
                }
                s = cv.wait(s).unwrap();
            }
        };
        if let Err(wait) = budget.take(Instant::now(), today()) {
            let s = m.lock().unwrap();
            let _ = cv.wait_timeout(s, wait).unwrap();
            continue;
        }
        let Ok(url) = url::Url::parse(&api) else {
            return;
        };
        let answer = match mdm_engine::http_client(&crate::settings::own_net(), &url) {
            Ok(client) => rt.block_on(lookup(&client, &api, &key, &sha)),
            Err(e) => Answer::Other(e.to_string()),
        };
        let vt = match answer {
            Answer::Known { malicious, of } => Some(Vt {
                known: true,
                malicious,
                of,
                at: now_secs(),
            }),
            Answer::Unknown => Some(Vt {
                known: false,
                malicious: 0,
                of: 0,
                at: now_secs(),
            }),
            Answer::BadKey => {
                tracing::warn!("VirusTotal: the API key was refused");
                set_status(Status::BadKey);
                m.lock().unwrap().refused = Some(key);
                wake();
                continue;
            }
            Answer::TooMany => {
                tracing::info!("VirusTotal: too many requests, waiting a minute");
                budget.pause(Instant::now(), Duration::from_secs(60));
                continue;
            }
            Answer::Other(why) => {
                tracing::info!("VirusTotal: lookup failed ({why}), again in {backoff:?}");
                set_status(Status::Offline);
                wake();
                let s = m.lock().unwrap();
                let _ = cv.wait_timeout(s, backoff).unwrap();
                backoff = (backoff * 2).min(Duration::from_secs(600));
                continue;
            }
        };
        backoff = Duration::from_secs(30);
        set_status(Status::Ready);
        {
            let mut s = m.lock().unwrap();
            if let Some(at) = s.jobs.iter().position(|(i, h)| *i == id && *h == sha) {
                s.jobs.remove(at);
            }
        }
        if let Some(vt) = vt {
            let _ = found.send(Found {
                id,
                sha256: sha,
                vt,
            });
            wake();
        }
    }
}
