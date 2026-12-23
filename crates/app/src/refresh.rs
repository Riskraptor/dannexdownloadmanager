//! Refresh download address, as IDM has it and more: a download whose link expired gets a new
//! address, and goes on from where it was.
//!
//! First DDM looks by itself (`page`): it fetches the page the download came from, with the
//! cookies it has, for a link to a file of the same name, and takes the first one whose server
//! confirms the same size. When there is none, the page opens in the browser the download came
//! from (else the system's) and the download waits for a new address ([`Waits`]), shown in its
//! Status column ([`status`]) and in a notice in the main window (app/refreshing.rs). Every new
//! download that reaches DDM meanwhile (the browser's, a copied link, Add URL, a paired device's)
//! is looked at first (`probe`: a request for its first byte gives its size, name and
//! validators) and matched against the waiting downloads (`matching`): the same file takes the
//! waiting download's place (its address, referrer and cookies; its resume state follows), with
//! no Download File Info and no duplicate; a file of the same name and another size is asked
//! about; anything else goes on as it would have. A wait ends after [`wait_limit`], saying so.
//!
//! A failure that an expired link explains (403, 404, 410, a web page instead of the file, a
//! signed address whose time is up: `expiry`) offers Refresh download address on the error
//! itself, and DDM looks by itself at once, without opening anything: a link that ran out in
//! the night goes on before anyone sees it (unless failed downloads aren't tried again). A video's
//! or a gallery's address is its page: looked up again as it starts, and a
//! stream's address that dies on the way is looked up again by the engine (`StreamLink`).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use mdm_engine::state::Validators;

mod ask;
mod expiry;
mod matching;
mod page;
mod probe;
#[cfg(test)]
mod tests;

pub use ask::{PasteLink, SizeAnswer, SizeQuestion};
pub use expiry::{expired, offered};
pub use matching::{Known, Seen, Verdict, verdict};
pub use page::{fetch_page, look_on_page, same_link, same_site};
pub use probe::{Probed, probe};

/// How long a download waits for a new address before it waits no more.
const WAIT: Duration = Duration::from_secs(15 * 60);

/// Tests only: a shorter wait, in seconds.
const WAIT_ENV: &str = "MDM_REFRESH_WAIT_SECS";

/// How long a download waits for a new address ([`WAIT`], or a test's).
pub fn wait_limit() -> Duration {
    std::env::var(WAIT_ENV)
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .map_or(WAIT, Duration::from_secs)
}

/// Where a refresh is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// DDM looks on the page the download came from by itself.
    Looking,
    /// Waiting for the person's click on the page (opened in the browser: `opened`), a copied
    /// link, or one pasted.
    Waiting { opened: bool },
    /// A new address was taken (shown in the notice for a moment, then gone).
    Taken { at: Instant, again: bool },
    /// No new address came in time (the notice says so until closed).
    GaveUp,
}

/// One download that waits for a new address.
#[derive(Clone, Debug)]
pub struct Wait {
    pub id: u64,
    /// Its file's name, as the list shows it.
    pub file: String,
    /// What it knows of its file: the size, and the validators of its resume state (read beside
    /// the window once the wait began: None until then).
    pub size: Option<u64>,
    pub validators: Option<Validators>,
    /// The page it came from, and the browser it came from (by Options' names).
    pub page: Option<String>,
    pub browser: Option<String>,
    /// DDM looks by itself, as the link ran out: with nothing found it waits for nobody.
    pub by_itself: bool,
    pub phase: Phase,
    /// When it began waiting for a click (the limit counts from there).
    pub since: Instant,
}

impl Wait {
    /// Still waiting for an address (looking or waiting), not a notice left behind.
    pub fn open(&self) -> bool {
        matches!(self.phase, Phase::Looking | Phase::Waiting { .. })
    }

    /// What matching knows of it.
    pub fn known(&self) -> Known {
        Known {
            id: self.id,
            name: self.file.clone(),
            size: self.size,
            validators: self.validators.clone().unwrap_or_default(),
        }
    }
}

/// How long the notice says a new address was taken.
pub const TAKEN_SHOWN: Duration = Duration::from_secs(6);

/// The downloads waiting for a new address, in the order they began.
#[derive(Default)]
pub struct Waits {
    list: Vec<Wait>,
}

impl Waits {
    /// Download `id` begins a refresh, looking on its page first (`looking`) or waiting at once.
    /// One that already waits begins again.
    pub fn begin(&mut self, mut wait: Wait, now: Instant) {
        self.list.retain(|w| w.id != wait.id);
        wait.since = now;
        self.list.push(wait);
        self.publish();
    }

    pub fn get(&self, id: u64) -> Option<&Wait> {
        self.list.iter().find(|w| w.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Wait> {
        self.list.iter_mut().find(|w| w.id == id)
    }

    /// Download `id`'s refresh moves on to `phase` (waiting: the limit counts from `now`).
    pub fn set(&mut self, id: u64, phase: Phase, now: Instant) {
        if let Some(w) = self.get_mut(id) {
            if matches!(phase, Phase::Waiting { .. }) && !matches!(w.phase, Phase::Waiting { .. }) {
                w.since = now;
            }
            w.phase = phase;
        }
        self.publish();
    }

    /// Download `id` waits no more (and its notice goes).
    pub fn end(&mut self, id: u64) -> Option<Wait> {
        let at = self.list.iter().position(|w| w.id == id)?;
        let w = self.list.remove(at);
        self.publish();
        Some(w)
    }

    /// Every refresh, notices left behind too, oldest first.
    pub fn all(&self) -> &[Wait] {
        &self.list
    }

    /// The downloads still waiting for an address (looking or waiting).
    pub fn open(&self) -> impl Iterator<Item = &Wait> {
        self.list.iter().filter(|w| w.open())
    }

    /// Whether any download waits for an address: new downloads are looked at first.
    pub fn any_open(&self) -> bool {
        self.open().next().is_some()
    }

    /// The waits whose time is up at `now` (they give up), and the taken notices to take down.
    pub fn due(&mut self, now: Instant, limit: Duration) -> Vec<u64> {
        let mut gave_up = Vec::new();
        for w in &mut self.list {
            if matches!(w.phase, Phase::Waiting { .. }) && now.duration_since(w.since) >= limit {
                w.phase = Phase::GaveUp;
                gave_up.push(w.id);
            }
        }
        self.list.retain(
            |w| !matches!(w.phase, Phase::Taken { at, .. } if now.duration_since(at) >= TAKEN_SHOWN),
        );
        if !gave_up.is_empty() {
            self.publish();
        }
        gave_up
    }

    /// When the window must look again (a wait running out, a notice to take down).
    pub fn next_due(&self, now: Instant, limit: Duration) -> Option<Duration> {
        self.list
            .iter()
            .filter_map(|w| match w.phase {
                Phase::Waiting { .. } => Some((w.since + limit).saturating_duration_since(now)),
                Phase::Taken { at, .. } => Some((at + TAKEN_SHOWN).saturating_duration_since(now)),
                _ => None,
            })
            .min()
    }

    /// The statuses the list shows for [`status`].
    fn publish(&self) {
        let shown: HashMap<u64, Phase> = self
            .list
            .iter()
            .filter(|w| w.open())
            .map(|w| (w.id, w.phase))
            .collect();
        if let Ok(mut s) = SHOWN.lock() {
            *s = Some(shown);
        }
    }
}

/// The phases of the downloads that wait, for the list's Status column (published by [`Waits`]).
static SHOWN: Mutex<Option<HashMap<u64, Phase>>> = Mutex::new(None);

/// What download `id`'s Status column says while it waits for a new address, if it does.
pub fn status(id: u64) -> Option<String> {
    let phase = *SHOWN.lock().ok()?.as_ref()?.get(&id)?;
    Some(match phase {
        // i18n: a download's status (Status column) while Refresh download address looks for a new link to its file on the web page it came from
        Phase::Looking => crate::i18n::t("Looking for a new address...").to_owned(),
        // i18n: a download's status (Status column) while Refresh download address waits for the person to click the download link again in the browser (or copy it): DDM then takes the new address and goes on
        _ => crate::i18n::t("Waiting for a new address").to_owned(),
    })
}
