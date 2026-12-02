//! What a torrent's trackers say of its swarm (`mdm_torrent::scrape`: seeds, peers, finished
//! downloads), for its Trackers tab: asked when the tab shows the torrent, again at most every
//! [`SCRAPE_EVERY`] (trackers ask clients not to scrape them often), off the window's thread.

use super::*;

/// How long a torrent's scrapes are shown before its trackers are asked again.
pub const SCRAPE_EVERY: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// The most torrents whose scrapes are kept (the progress windows open at once, at most).
const KEPT: usize = 32;

/// A torrent's trackers as last asked.
#[derive(Clone, Debug, Default)]
pub struct Scraped {
    /// When they were last asked (None: never answered yet).
    pub at: Option<std::time::Instant>,
    /// Asking now.
    pub busy: bool,
    /// Each tracker and what it said.
    pub trackers: Vec<(String, mdm_torrent::Scrape)>,
}

impl Host {
    /// What `hash`'s trackers said when last asked; they are asked again in the background when
    /// that is older than [`SCRAPE_EVERY`] (or never was), the session running. Never waits:
    /// the window's thread asks this; `ctx` is drawn again when the answers come.
    pub fn scrapes(&self, rt: &tokio::runtime::Handle, hash: &str, ctx: &egui::Context) -> Scraped {
        let mut all = self.scrapes.lock().unwrap();
        let now = all.get(hash).cloned().unwrap_or_default();
        let stale = now.at.is_none_or(|t| t.elapsed() >= SCRAPE_EVERY);
        if !stale || now.busy {
            return now;
        }
        let Some(t) = self.get() else {
            return now;
        };
        if all.len() >= KEPT && !all.contains_key(hash) {
            all.clear();
        }
        all.entry(hash.to_owned()).or_default().busy = true;
        let (cache, key, ctx) = (self.scrapes.clone(), hash.to_owned(), ctx.clone());
        rt.spawn(async move {
            let trackers = t.scrape(&key).await;
            cache.lock().unwrap().insert(
                key,
                Scraped {
                    at: Some(std::time::Instant::now()),
                    busy: false,
                    trackers,
                },
            );
            ctx.request_repaint();
        });
        all.get(hash).cloned().unwrap_or_default()
    }
}

/// What a tracker said, in a few words for its row: its numbers, or why there are none.
pub fn scrape_status(s: &mdm_torrent::Scrape) -> String {
    use mdm_torrent::Scrape as S;
    match s {
        // i18n: a tracker's status in a torrent's Trackers tab: it answered with the swarm's numbers
        S::Counts(_) => crate::i18n::t("Working").to_owned(),
        // i18n: a tracker's status in a torrent's Trackers tab: it answered, without numbers for this torrent
        S::NotListed => crate::i18n::t("Doesn't list it").to_owned(),
        // i18n: a tracker's status in a torrent's Trackers tab: its address doesn't allow asking it for numbers
        S::Unsupported => crate::i18n::t("Can't be asked").to_owned(),
        // i18n: a tracker's status in a torrent's Trackers tab: DDM doesn't contact it (on this computer or the local network, or UDP behind a proxy)
        S::Skipped => crate::i18n::t("Not contacted").to_owned(),
        S::Failed(why) if why.is_empty() => crate::i18n::t("Not working").to_owned(),
        S::Failed(why) => crate::i18n::fmt(
            // i18n: a tracker's status in a torrent's Trackers tab: it failed; {reason} why (the tracker's own words or the error)
            crate::i18n::t("Not working: {reason}"),
            &[("reason", &crate::i18n::ltr(why))],
        ),
    }
}
