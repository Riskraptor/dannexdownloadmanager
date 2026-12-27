//! The details pane beside the list (View → Details pane; `crate::listpane` draws it): how much
//! room it takes, what is chosen, and what its buttons run.

use super::*;
use crate::listpane::{self, Ask};

impl App {
    /// The pane at the trailing edge of `outer` (English), when it is on and there is room for
    /// it; what is left for the list.
    pub(super) fn paint_list_pane(
        &mut self,
        ui: &mut Ui,
        outer: egui::Rect,
        chosen: &mut Option<(Cmd, Option<u64>)>,
    ) -> egui::Rect {
        let ask = self.settings.films.ask;
        let film = self.pane_film(ui.ctx());
        let desk = &self.settings.desk;
        let opens = || desk.list_pane_films && film.as_ref().is_some_and(|c| c.film(ask).is_some());
        let asked = (desk.list_pane || opens()).then_some(desk.list_pane_width);
        let Some(wide) = asked.and_then(|w| listpane::width_in(w, outer.width())) else {
            return outer;
        };
        let left = outer.right() - wide;
        // The gap between the two is dragged sideways, as the Categories pane's.
        let split = winui::rect(egui::Rect::from_min_max(
            pos2(left - listpane::GAP, outer.top()),
            pos2(left, outer.bottom()),
        ));
        let id = egui::Id::unique("list-pane-splitter");
        let grip = ui.interact(split, id, winui::pointer_drag());
        if grip.hovered() || grip.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if grip.dragged()
            && let Some(p) = grip.interact_pointer_pos()
        {
            let asked = outer.right() - winui::mx(p.x) - listpane::GAP / 2.0;
            let fits = listpane::width_in(asked.max(0.0) as u32, outer.width());
            self.settings.desk.list_pane_width = fits.unwrap_or(wide).round() as u32;
        }
        if grip.drag_stopped() {
            self.dirty = true;
        }

        let (shown, one) = self.pane_shows();
        let area = egui::Rect::from_min_max(pos2(left, outer.top()), outer.max);
        let library = &mut self.library;
        let film = film.as_deref().map(|c| (c, ask));
        let asked = listpane::show(ui, area, shown.as_ref(), film, &mut |ui, path, at| {
            library.paint_picture(ui, path, at);
        });
        // One download by its id; several as the list has them chosen.
        match asked {
            Some(Ask::Open) => *chosen = Some((Cmd::Open, one)),
            Some(Ask::Folder) => *chosen = Some((Cmd::OpenFolder, one)),
            Some(Ask::Stop) => *chosen = Some((Cmd::Stop, one)),
            Some(Ask::Resume) => *chosen = Some((Cmd::Resume, one)),
            Some(Ask::Properties) => *chosen = Some((Cmd::Properties, one)),
            Some(Ask::Page) => {
                if let Some(page) = shown.and_then(|s| s.page) {
                    crate::handback::open_page(page, None, "The details pane");
                }
            }
            Some(Ask::Close) => self.set_list_pane(false),
            None => {}
        }
        egui::Rect::from_min_max(outer.min, pos2(left - listpane::GAP, outer.bottom()))
    }

    /// View → Details pane.
    pub(super) fn toggle_list_pane(&mut self) {
        self.set_list_pane(!self.settings.desk.list_pane);
    }

    /// Closed (the pane's × too), a film doesn't open it any more, until it is shown again.
    fn set_list_pane(&mut self, on: bool) {
        self.settings.desk.list_pane = on;
        self.settings.desk.list_pane_films = on;
        self.dirty = true;
    }

    /// What the names of the only torrent chosen say.
    fn pane_film(&self, ctx: &egui::Context) -> Option<std::sync::Arc<crate::films::Card>> {
        let [id] = self.selection.ids() else {
            return None;
        };
        let torrent = model::row(&self.items, *id)?.torrent.as_ref()?;
        crate::films::of_torrent(ctx, &torrent.hash)
    }

    /// What the pane shows of the downloads chosen, and the only one's id.
    fn pane_shows(&self) -> (Option<listpane::Shown>, Option<u64>) {
        let ids = self.selection.ids();
        if let [id] = ids {
            let Some(it) = model::row(&self.items, *id) else {
                return (None, None);
            };
            // Its state as the list words it.
            let mut cells = Self::list_row(it, &Default::default(), &self.extracts).cells;
            let (state, left) = (std::mem::take(&mut cells[3]), std::mem::take(&mut cells[4]));
            return (Some(listpane::one(it, state, left)), Some(*id));
        }
        // Worked out once for all: with every one of 10,000 chosen too.
        let ids: std::collections::HashSet<u64> = ids.iter().copied().collect();
        let items: Vec<&Item> = self.items.iter().filter(|i| ids.contains(&i.id)).collect();
        ((!items.is_empty()).then(|| listpane::several(&items)), None)
    }
}
