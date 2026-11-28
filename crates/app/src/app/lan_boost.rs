//! LAN Boost's side in the main window's work (crate::lan, crates/lan): the download list handed
//! over as what the paired DDMs may get, once a second while LAN Boost is on.

use super::*;

/// How often the list is handed over (a finished file, a download started).
const HAND_EVERY: Duration = Duration::from_secs(1);

impl App {
    /// The list as LAN Boost may offer it (`crate::lan::catalog`), while it is on.
    pub(super) fn lan_catalog(&mut self) {
        let Some(lan) = &self.lan else { return };
        if !lan.is_on() || self.lan_handed.elapsed() < HAND_EVERY {
            return;
        }
        self.lan_handed = Instant::now();
        lan.set_catalog(crate::lan::catalog(&self.items));
    }
}
