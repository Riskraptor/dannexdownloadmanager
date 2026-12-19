//! How a site's machine translations of subtitles are asked for: one at a time and not one right
//! after another, whatever number of videos download at once (a whole playlist's), and hardly at
//! all while the site refuses them. YouTube answers them with HTTP 429 sooner than anything else,
//! and asking on and on only makes that last longer.

use super::*;

/// Refused this many times in a row, a site is refusing them all: no video waits to ask it
/// again, and it is only asked now and then.
const REFUSING: u32 = 3;

/// A refusal older than this says nothing about now.
const FORGOTTEN: Duration = Duration::from_secs(30 * 60);

/// The longest one run holds the site's turn: a helper that never ends holds up nobody else.
const LONGEST_TURN: Duration = Duration::from_secs(60);

#[derive(Clone, Copy)]
struct Site {
    /// When the next one may ask.
    free_at: Instant,
    /// Refusals since it last gave any, the last one's time, and when it was last asked.
    refused: u32,
    refused_at: Instant,
    asked_at: Instant,
}

static SITES: Mutex<std::collections::BTreeMap<String, Site>> =
    Mutex::new(std::collections::BTreeMap::new());

fn sites() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<String, Site>> {
    SITES.lock().unwrap_or_else(|e| e.into_inner())
}

/// This run's turn to ask `0`; the next one's starts a moment after it is over.
pub(super) struct Turn(String);

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(s) = sites().get_mut(&self.0) {
            s.free_at = Instant::now() + subs_retry_delay() / 10;
        }
    }
}

pub(super) enum Ask {
    Now(Turn),
    /// The site is refusing them and was asked a moment ago: not asked for this video.
    Not,
    /// The download was stopped while it waited.
    Stopped,
}

/// Wait for a turn to ask `site` for translations.
pub(super) fn ask(site: &str, progress: &Mutex<Progress>) -> Ask {
    loop {
        {
            let now = Instant::now();
            let mut all = sites();
            let s = all.entry(site.to_owned()).or_insert(Site {
                free_at: now,
                refused: 0,
                refused_at: now,
                asked_at: now,
            });
            if s.refused >= REFUSING && now < s.asked_at + subs_retry_delay() * 3 {
                return Ask::Not;
            }
            if now >= s.free_at {
                s.free_at = now + LONGEST_TURN;
                s.asked_at = now;
                return Ask::Now(Turn(site.to_owned()));
            }
        }
        if !pause(Duration::from_millis(100), progress) {
            return Ask::Stopped;
        }
    }
}

/// What `site` answered: gave them (`gave`) or refused one.
pub(super) fn answered(site: &str, gave: bool) {
    let now = Instant::now();
    if let Some(s) = sites().get_mut(site) {
        if gave || now > s.refused_at + FORGOTTEN {
            s.refused = 0;
        }
        if !gave {
            s.refused += 1;
            s.refused_at = now;
        }
    }
}

/// Whether waiting to ask `site` again is worth it.
pub(super) fn worth_waiting(site: &str) -> bool {
    sites()
        .get(site)
        .is_none_or(|s| s.refused < REFUSING || Instant::now() > s.refused_at + FORGOTTEN)
}

/// The site the translations in `ours` (a run's arguments) are asked of, from their addresses on
/// the looked-up page. None: none is a translation.
pub(super) fn site_of(ours: &[String], info: &serde_json::Value) -> Option<String> {
    asked_codes(ours).into_iter().find_map(|code| {
        let url = translation_url(info, code)?;
        url::Url::parse(&url).ok()?.host_str().map(str::to_owned)
    })
}
