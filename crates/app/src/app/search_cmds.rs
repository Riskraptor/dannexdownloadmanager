//! Torrent search's side of the main window (crate::search): its node in the Categories tree
//! (the index's count, after the Library), its view in the list's place, its tick (the crawl
//! told the settings and why it must wait: a metered connection, downloads running), and its
//! commands: Add torrent with a result, Watch now, its magnet link copied, its settings.

use super::*;

use crate::search::SearchCmd;

impl App {
    /// At every tick: the crawl as the settings and the connection say. A run without a window
    /// (a server, #157) crawls too while it is on, for its paired devices' searches.
    pub(super) fn search_tick(&mut self) {
        let shown = self.view == View::Search && !self.hidden;
        let metered = self.net.cost().metered();
        // The data plan's cap reached (Scheduler → Data plan): the crawl waits as downloads do.
        let plan = self.settings.network.plan.clone();
        let capped = plan.applies(metered) && self.plan_room().reached().is_some();
        let downloading = self.items.iter().any(|i| i.live.is_some());
        let pause = crate::search::pause_for(
            metered,
            capped,
            self.settings.search.with_downloads,
            downloading,
        );
        // Its share grows while no download runs (and nothing holds it), falls back when one
        // starts.
        self.search.tick(
            &self.rt,
            &self.ui_ctx,
            &self.settings.search,
            pause,
            downloading,
            shown,
        );
        self.search.open_lane(
            &self.settings.search,
            self.settings.remote_on,
            self.settings.automation_api,
        );
        if let Some((title, body)) = self.search.take_news()
            && !self.headless
        {
            tracing::info!("notification: {title}");
            self.phone_notify(&title, &body);
        }
        // Its traffic counts in the data plan's usage, with the torrents' (it is BitTorrent's).
        let used = self.search.take_bytes();
        if used > 0 {
            let today = crate::clock::now().date_naive();
            let store = self.net.store();
            store.saved.add(today, "", used, metered);
            store.changed(false);
        }
    }

    /// A paired phone asked for torrent search to be turned on: the notice asks the person,
    /// and Turn on turns it on (the phone's next search then finds the index).
    pub(super) fn search_ask(&mut self, ctx: &egui::Context) {
        let Some(device) = self.search.asked_on_by.clone() else {
            return;
        };
        match crate::dialogs::SearchAsk::new(&device).show(ctx) {
            crate::dialogs::Outcome::Open => {}
            crate::dialogs::Outcome::Done(true) => {
                self.search.asked_on_by = None;
                tracing::info!("search: turned on at a paired phone's request");
                let mut s = self.settings.search.clone();
                s.on = true;
                self.search_cmd_set(s);
            }
            _ => self.search.asked_on_by = None,
        }
    }

    /// The Search's node, after the Library: its count is the index's torrents.
    pub(super) fn search_tree_row(&self, rows: &mut Vec<(TreeRow<'static>, Option<View>, Branch)>) {
        let n = self
            .search
            .indexed()
            .map(|n| n.min(usize::MAX as u64) as usize);
        rows.push((
            TreeRow {
                level: 0,
                // i18n: the Categories tree's node of torrent search (torrents DDM found on the BitTorrent DHT, searched on this computer); keep it short
                label: crate::i18n::mark("Search").into(),
                expander: None,
                selected: self.view == View::Search,
                icon: IconKey::Themed("cat-search", "search"),
                badge: None,
                count: n,
            },
            Some(View::Search),
            Branch::Leaf,
        ));
    }

    /// The Search in the list's place (`outer`, English), the status strip under it.
    pub(super) fn search_paint(
        &mut self,
        ui: &mut Ui,
        outer: egui::Rect,
        frame: (Pos2, f32, f32),
        chosen: &mut Option<(Cmd, Option<u64>)>,
    ) {
        let (o, w, h) = frame;
        // No download is selected behind it (Delete, Move/Rename act on none).
        self.selection.retain(&[]);
        let settings = self.settings.search.clone();
        self.search.view.films = self.settings.films.ask;
        if self.search.paint(ui, outer, &settings, &self.movies.later) {
            *chosen = Some((Cmd::Search, None));
        }
        let n = self.items.iter().filter(|i| i.listed()).count();
        if self.status_strip(ui, o, w, h, n) {
            *chosen = Some((Cmd::ClearFilters, None));
        }
    }

    /// A torrent search question from a paired device (the remote control's `/api/search`) or
    /// the automation API: as the other questions, only while the remote control (or the API)
    /// is on; then the search answers it, off the window's thread.
    pub(super) fn answer_search(
        &mut self,
        cmd: &ipc::Command,
        reply: std::sync::mpsc::SyncSender<String>,
    ) {
        use ipc::api::{ErrorAnswer, line};
        let refused = if cmd.remote && !self.settings.remote_on {
            Some(("the remote control is off", "remote-off"))
        } else if !cmd.remote && !self.settings.automation_api {
            Some((
                "the automation API is off (Options → Remote, or dannexdownloadmanager-cli api on)",
                ipc::api::API_OFF,
            ))
        } else {
            None
        };
        if let Some((error, code)) = refused {
            let _ = reply.send(line(&ErrorAnswer {
                error: error.into(),
                code: Some(code.into()),
            }));
            return;
        }
        let settings = self.settings.search.clone();
        self.search
            .answer_remote(cmd, &settings, &self.rt, &self.ui_ctx, reply);
    }

    /// A command of the Search node's right-click menu.
    pub(super) fn search_node_cmd(&mut self, c: crate::search::NodeCmd) {
        use crate::search::NodeCmd;
        match c {
            NodeCmd::Open => self.view = View::Search,
            NodeCmd::Setup => {
                self.view = View::Search;
                self.search.view.page = crate::search::Page::Setup;
            }
            NodeCmd::Toggle => {
                let mut s = self.settings.search.clone();
                s.on = !s.on;
                self.search_cmd_set(s);
            }
        }
    }

    fn search_cmd_set(&mut self, s: crate::search::SearchSettings) {
        if s.on != self.settings.search.on {
            tracing::info!(
                "search: looking for torrents turned {}",
                if s.on { "on" } else { "off" }
            );
        }
        self.settings.search = s;
        self.dirty = true;
    }

    /// A command of the Search's view.
    pub(super) fn search_cmd(&mut self, c: SearchCmd, ctx: &egui::Context) {
        match c {
            SearchCmd::Add(link) => self.open_torrent_dialog(Some(link), ctx),
            SearchCmd::Watch(link) => {
                // In the list already (watched before, or downloading): that one plays.
                if let Some(id) = mdm_torrent::magnet::info_hash(&link)
                    .and_then(|h| self.torrent_item(&crate::safety::hex(&h)))
                {
                    self.play(id);
                    return;
                }
                self.open_torrent_dialog(Some(link.clone()), ctx);
                // Add torrent plays it as its own Watch now once it has the files (a torrent
                // with nothing to play stays open, for the person to choose).
                if let Some(d) = &mut self.torrent_dlg
                    && d.source() == link
                {
                    d.watch_when_ready();
                }
            }
            SearchCmd::Later(hash, title, link) => {
                self.movies.later.toggle(crate::movies::Entry {
                    what: crate::movies::What::Torrent { hash, link },
                    title,
                    year: None,
                    added: crate::library::unix_now(),
                    private: None,
                });
            }
            SearchCmd::Copy(link) => crate::copy_text(ctx, link),
            SearchCmd::Page(page) => crate::launch::open(page),
            SearchCmd::Set(s) => self.search_cmd_set(s),
        }
    }

    /// `/show search` (`:sample` with made-up results, `:setup` its settings page, `:ask` the
    /// notice of a phone asking for it to be turned on; `:looking` and `:details` the sample
    /// loading; `:type:WORDS` the box's words as if typed, off the screens).
    pub(super) fn search_show(&mut self, tab: &str) {
        self.view = View::Search;
        match tab {
            "sample" => self.search.show_sample(),
            "looking" | "details" => self.search.show_loading(tab),
            "setup" => self.search.view.page = crate::search::Page::Setup,
            // The notice of a phone asking for the search to be turned on (its picture).
            "ask" => self.search.asked_on_by = Some("Pixel 9".to_owned()),
            // The box's words as if typed (the lab's timing, off the screens only).
            t if t.starts_with("type:") && crate::offscreen() => {
                self.search.view.typed = Some(t["type:".len()..].to_owned());
            }
            _ => {}
        }
    }
}
