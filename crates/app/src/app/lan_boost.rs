//! LAN Boost's side in the main window's work (crate::lan, crates/lan): the download list handed
//! over as what the paired DDMs may get, and the torrents shared now with the torrent session's
//! port, once a second while LAN Boost is on; and the prompt when another computer's DDM asks to
//! pair (`dialogs::PairAsk`).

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
        // The torrents running now (downloading or shared), as a paired DDM starting one asks.
        let port = self
            .torrent_host
            .get()
            .and_then(|t| t.listen_addr())
            .map(|a| a.port());
        let running = self
            .items
            .iter()
            .filter(|i| i.live.is_some())
            .filter_map(|i| i.torrent.as_ref().map(|t| t.hash.clone()));
        lan.set_torrents(port, running);
    }

    /// Another computer's DDM asks to pair while no Pair with DDM window is open here: its
    /// prompt, until it is answered or the request ends (LAN Boost wakes the app when one comes).
    pub(super) fn lan_prompt(&mut self, ctx: &egui::Context) {
        let Some(lan) = self.lan.clone() else { return };
        if self.lan_ask.is_none() {
            if !lan.is_on() || lan.request().is_none() {
                return;
            }
            self.lan_ask = Some(dialogs::PairAsk::default());
        }
        if let Some(d) = &mut self.lan_ask
            && !matches!(d.show(ctx, &lan), Outcome::Open)
        {
            self.lan_ask = None;
        }
    }
}
