//! The Movies page's side of the main window (crate::movies): its node in the Categories tree
//! (how many wait in Watch later), its view in the list's place, and its commands: a free film
//! watched from the Internet Archive's copy (looked up out of sight, then as Add torrent's Watch
//! now) or opened in Add torrent, the person's own copy played from the Library.

use super::*;

use crate::movies::{Getting, MovieCmd, NodeCmd};
use crate::torrentdlg::Quiet;

impl App {
    /// At every tick: Watch later read once, and how the film to watch comes along.
    pub(super) fn movies_tick(&mut self, ctx: &egui::Context) {
        if self.headless {
            return;
        }
        self.movies.start(&self.rt, ctx);
        let Some(mut g) = self.movies.getting.take() else {
            return;
        };
        let Some(dialog) = &mut g.dialog else {
            if self.film_starting(&g.hash) {
                self.movies.getting = Some(g);
            }
            return;
        };
        match dialog.quietly() {
            Quiet::Looking => self.movies.getting = Some(g),
            Quiet::Here(hash) => {
                // In the list already: that one plays.
                if let Some(id) = self.torrent_item(&hash) {
                    self.play(id);
                }
            }
            Quiet::Watch(add) => {
                tracing::info!("movies: the film's files are there, it plays");
                let film = g.film;
                g.hash.clone_from(&add.meta.info_hash);
                g.dialog = None;
                self.movies.getting = Some(g);
                self.watch_torrent(*add, Some(film));
            }
            Quiet::Ask => {
                // Its window says what is wrong; one open already goes first.
                if self.torrent_dlg.is_none() {
                    self.torrent_dlg = g.dialog;
                } else {
                    self.torrent_waiting.push_back((g.link, None));
                }
            }
        }
        ctx.request_repaint();
    }

    /// The film of torrent `hash` was asked to play and its picture hasn't shown yet.
    fn film_starting(&self, hash: &str) -> bool {
        if !self.players.prepared.is_empty() {
            return true;
        }
        self.torrent_item(hash).is_some_and(|id| {
            self.players.waiting.iter().any(|w| w.id == id) || player::starting(id)
        })
    }

    /// The page's node, after the Library: its count is how many wait in Watch later.
    pub(super) fn movies_tree_row(&self, rows: &mut Vec<(TreeRow<'static>, Option<View>, Branch)>) {
        let n = self.movies.later.len();
        rows.push((
            TreeRow {
                level: 0,
                // i18n: the Categories tree's node of films to look through, search and watch (free ones), and the Watch later list; keep it short
                label: crate::i18n::mark("Movies").into(),
                expander: None,
                selected: self.view == View::Movies,
                icon: IconKey::Themed("cat-movies", "clapper"),
                badge: None,
                count: (n > 0).then_some(n),
            },
            Some(View::Movies),
            Branch::Leaf,
        ));
    }

    /// The page in the list's place (`outer`, English), the status strip under it.
    pub(super) fn movies_paint(
        &mut self,
        ui: &mut Ui,
        outer: egui::Rect,
        frame: (Pos2, f32, f32),
        chosen: &mut Option<(Cmd, Option<u64>)>,
    ) {
        let (o, w, h) = frame;
        // No download is selected behind it (Delete, Move/Rename act on none).
        self.selection.retain(&[]);
        let library = self.library.snapshot();
        let ask = self.settings.films.ask;
        if self.movies.paint(ui, outer, ask, &library) {
            *chosen = Some((Cmd::Movies, None));
        }
        let n = self.items.iter().filter(|i| i.listed()).count();
        if self.status_strip(ui, o, w, h, n) {
            *chosen = Some((Cmd::ClearFilters, None));
        }
    }

    /// The node's right-click menu.
    pub(super) fn movies_node_cmd(&mut self, c: NodeCmd, ctx: &egui::Context) {
        match c {
            NodeCmd::Open => self.view = View::Movies,
            NodeCmd::Settings => self.movies_cmd(MovieCmd::Settings, ctx),
        }
    }

    /// What the page asked for.
    pub(super) fn movies_cmd(&mut self, c: MovieCmd, ctx: &egui::Context) {
        match c {
            MovieCmd::Watch(id) => self.watch_film(id, ctx),
            MovieCmd::Stop => {
                if let Some(g) = &mut self.movies.getting
                    && let Some(d) = &mut g.dialog
                {
                    d.give_up();
                    self.movies.getting = None;
                }
            }
            MovieCmd::Download(id) => {
                if let Some(link) = film_link(id) {
                    self.open_torrent_dialog(Some(link.clone()), ctx);
                    if let Some(d) = &mut self.torrent_dlg
                        && d.source() == link
                    {
                        d.one_copy();
                    }
                }
            }
            MovieCmd::Play(id) => self.library_cmd(crate::library::LibCmd::Play(id)),
            MovieCmd::WatchLink(link) => {
                self.search_cmd(crate::search::SearchCmd::Watch(link), ctx);
            }
            MovieCmd::AddLink(link) => self.open_torrent_dialog(Some(link), ctx),
            MovieCmd::Resume(hash) => {
                if let Some(id) = self.torrent_item(&hash) {
                    self.play(id);
                }
            }
            MovieCmd::Keep(hash) => {
                if let Some(id) = self.torrent_item(&hash) {
                    self.keep_watched(id, None);
                }
            }
            MovieCmd::Drop(hash) => {
                if let Some(id) = self.torrent_item(&hash)
                    && player::watch::unsaved(&hash)
                    && !player::playing(id)
                {
                    self.drop_watched(id);
                }
            }
            MovieCmd::Web(page) => crate::launch::open(page),
            MovieCmd::Settings => {
                if self.movies.settings.is_none() {
                    let now =
                        crate::films::FilmOptions::new(&self.settings.films, &self.settings.watch);
                    self.movies.settings = Some(now);
                }
            }
        }
    }

    /// Movies settings' answer.
    pub(super) fn movies_settings_answer(&mut self, ctx: &egui::Context) {
        let Some(w) = &mut self.movies.settings else {
            return;
        };
        match w.show(ctx) {
            Outcome::Open => return,
            Outcome::Closed => {}
            Outcome::Done((films, watched)) => {
                self.settings.films = films;
                self.settings.watch = watched;
                // What waits is looked over by the new rules.
                self.players.tidied = None;
                self.dirty = true;
            }
        }
        self.movies.settings = None;
        ctx.request_repaint();
    }

    fn watch_film(&mut self, id: u64, ctx: &egui::Context) {
        let Some(link) = film_link(id) else {
            return;
        };
        if let Some(g) = &mut self.movies.getting {
            if g.link == link {
                return;
            }
            if let Some(d) = &mut g.dialog {
                d.give_up();
            }
        }
        tracing::info!("movies: gets a film ready to watch");
        let dialog = crate::torrentdlg::TorrentDialog::new(
            Some(link.clone()),
            None,
            self.torrent_host.clone(),
            self.session_hashes(),
            self.downloads.clone(),
            self.settings.category_dirs.clone(),
            &self.rt,
            ctx,
        );
        self.movies.getting = Some(Getting {
            film: id,
            link,
            dialog: Some(dialog),
            hash: String::new(),
        });
        ctx.request_repaint();
    }

    /// `/show movies` (`:later`, `:free`, `:film:ID`, `:series:ID`, `:find:WORDS`, `:settings`).
    pub(super) fn movies_show(&mut self, tab: &str, ctx: &egui::Context) {
        self.view = View::Movies;
        if tab == "settings" {
            self.movies_cmd(MovieCmd::Settings, ctx);
        }
        self.movies.show_page(tab);
    }
}

/// The address of free film `id`'s torrent.
fn film_link(id: u64) -> Option<String> {
    mdm_films::free_film(id).map(|f| f.torrent().to_string())
}
