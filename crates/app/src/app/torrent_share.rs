//! Sharing finished torrents: which are shared, at the start and when Torrent settings or a
//! torrent's own choice change (`TorrentSpec::share`).

use super::*;

impl App {
    /// The finished torrents to share (Torrent settings' "Keep sharing", or their own choice):
    /// those that haven't reached a seeding limit.
    fn to_share(&self) -> Vec<crate::torrents::TorrentSpec> {
        let all = self.settings.sharing();
        self.items
            .iter()
            .filter(|i| i.status == Status::Complete && i.live.is_none())
            .filter_map(|i| i.torrent.as_ref().map(|t| (t, i.downloaded)))
            .filter(|(t, done)| t.sharing(all).goes_on(t, *done))
            .map(|(t, _)| t.clone())
            .collect()
    }

    /// The finished torrents that go on being shared, put in the session when it has none of them
    /// (`share_waits`): DDM started, or the network adapter changed, which stops the session and
    /// all it shared with it. Not while the chosen adapter is away: once it is back.
    pub(super) fn share_tick(&mut self) {
        if !self.share_waits || matches!(self.route, mdm_engine::Route::Down { .. }) {
            return;
        }
        self.share_waits = false;
        let session = self.torrent_host.get();
        for spec in self.to_share() {
            if self.torrent_host.busy(&spec.hash) {
                // What it is busy with was the session's before: asked again next time.
                self.share_waits = true;
            } else if session
                .as_ref()
                .is_none_or(|t| t.seen(&spec.hash).is_none())
            {
                self.share_torrent(&spec);
            }
        }
    }

    /// Looks at its files and shares it when they are all there (`torrent_outcomes` says when
    /// they aren't).
    fn share_torrent(&self, spec: &crate::torrents::TorrentSpec) {
        if !self.torrent_host.busy(&spec.hash) {
            self.torrent_host.act(
                &self.rt,
                self.session_hashes(),
                spec,
                crate::torrents::Act::Share,
            );
        }
    }

    /// A torrent's own sharing chosen in its progress window: kept with it, and at once. One that
    /// is finished starts or stops being shared; one downloading takes it when it finishes.
    pub(super) fn set_own_share(&mut self, id: u64, share: crate::torrents::OwnShare) {
        let Some(spec) = self.item(id).and_then(|i| i.torrent.as_mut()) else {
            return;
        };
        if spec.share == share {
            return;
        }
        self.change_sharing(|app| {
            if let Some(spec) = app.item(id).and_then(|i| i.torrent.as_mut()) {
                spec.share = share;
            }
        });
    }

    /// Makes `change` to how torrents are shared and follows it. Finished torrents that may be
    /// shared now start, those whose sharing is off now stop, and the rest go on as they were.
    /// One past a new limit is left to the tick, which notes why it stopped.
    pub(super) fn change_sharing(&mut self, change: impl FnOnce(&mut Self)) {
        let before: Vec<String> = self.to_share().into_iter().map(|s| s.hash).collect();
        change(self);
        self.dirty = true;
        let all = self.settings.sharing();
        let mut off = Vec::new();
        for i in &self.items {
            let Some(spec) = &i.torrent else { continue };
            let keep = spec.sharing(all).keep;
            if let Some(model::Job::Torrent(run)) = i.live.as_ref().map(|l| &l.dl) {
                // Downloading still: what it does once finished.
                run.set_keep_sharing(keep);
            } else if !keep && before.contains(&spec.hash) {
                off.push(spec.hash.clone());
            }
        }
        self.torrent_host.stop_sharing(&self.rt, off);
        for spec in self.to_share() {
            if !before.contains(&spec.hash) {
                self.share_torrent(&spec);
            }
        }
    }
}
