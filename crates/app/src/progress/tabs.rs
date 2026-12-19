//! The tab strip: the top tabs (`Tab`) and a torrent's details tabs (`TTab`), the one opened by
//! name, the ones Options' Customize leaves out or "Hide tab" takes off, and the row's
//! right-click menu that puts them back (#326).

use super::*;

/// The top tabs: Download status, Networks (a download over several internet connections),
/// Speed Limiter, When done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tab {
    Status,
    Networks,
    Limiter,
    Completion,
}

/// A torrent's details tabs (M15, D-014), in the place of the connections table.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TTab {
    Files,
    Peers,
    Trackers,
    Pieces,
    General,
}

impl Progress {
    /// Open on a tab by its English name in lower case: a top tab ("status", "networks", "limit", "done") or
    /// a torrent's details tab ("peers"; /show progress:peers, for the docs' screenshots and the
    /// fit audit); any other name leaves it as it is. A top tab hidden with "Hide tab" comes back.
    pub fn show_tab(&mut self, name: &str) {
        let top = match name {
            "status" => Some(Tab::Status),
            "networks" => Some(Tab::Networks),
            "limit" => Some(Tab::Limiter),
            "done" => Some(Tab::Completion),
            _ => None,
        };
        if let Some(t) = top {
            self.hidden_tabs.retain(|h| *h != t);
            self.tab = t;
            return;
        }
        let tab = match name {
            "files" => TTab::Files,
            "peers" => TTab::Peers,
            "trackers" => TTab::Trackers,
            "pieces" => TTab::Pieces,
            "general" => TTab::General,
            _ => return,
        };
        self.ttab = tab;
        self.details = true;
    }

    /// Its optional tabs as Options → Downloads → Customize says (`limiter`: Speed Limiter shows,
    /// `completion`: When done shows); one left out starts hidden, as its "Hide
    /// tab" leaves it.
    pub fn with_tabs(mut self, limiter: bool, completion: bool) -> Self {
        if !limiter {
            self.hide(Tab::Limiter);
        }
        if !completion {
            self.hide(Tab::Completion);
        }
        self
    }

    /// Classic 3-D tabs over a raised page frame (spec "Tab strip"); with a tray, the "hide to
    /// the notification area" button at the row's end. True when that button is pressed.
    pub(super) fn tabs(&mut self, ui: &mut Ui, o: Pos2) -> bool {
        // The shared tab strip (the torrent tabs' too): one look in both themes, one Tab stop with
        // the arrows, sized to the translated labels. It had two of its own (classic 3-D in dark).
        let tabs: Vec<(Tab, &str)> = [
            // i18n: tab title: how the download is going
            (Tab::Status, crate::i18n::mark("Download status")),
            // i18n: tab title: the internet connections (Wi-Fi, a cable, a phone) a download goes over
            (Tab::Networks, crate::i18n::mark("Networks")),
            // i18n: tab title: the tool that limits the download speed
            (Tab::Limiter, crate::i18n::mark("Speed Limiter")),
            // i18n: tab title: what happens when the download finishes
            (Tab::Completion, crate::i18n::mark("When done")),
        ]
        .into_iter()
        .filter(|t| !self.hidden_tabs.contains(&t.0))
        .filter(|t| t.0 != Tab::Networks || self.has_networks())
        .collect();
        let p = ui.painter().clone();
        let english: Vec<&str> = tabs.iter().map(|t| t.1).collect();
        // The hide button sits here where the system draws the title bar (Linux, macOS; on
        // Windows it's in ours); the tabs end before it (long translations shorten first).
        let tab_button = self.tray && !cfg!(windows);
        let right = if tab_button { 500.0 } else { 525.0 };
        let light: Vec<winui::LightTab> = winui::tab_row(&p, &english, 20.0, right, 2.0, 8.0)
            .into_iter()
            .zip(tabs.iter())
            .map(|((x0, x1, _), (_, label))| winui::LightTab {
                label,
                sel: (x0 - 2.0, x1 + 2.0),
                unsel: (x0, x1),
            })
            .collect();
        let current = tabs.iter().position(|t| t.0 == self.tab).unwrap_or(0);
        let drop = self.status_drop();
        // The page: x 18..529, y 28..(171 + drop) (tabs_light's pane starts 20 px under its top).
        if let Some(i) =
            winui::tabs_light(ui, o, r(o, 18.0, 8.0, 514.0, 165.0 + drop), &light, current)
            && tabs[i].0 != self.tab
        {
            self.tab = tabs[i].0;
        }
        self.tab_row_menu(ui, r(o, 18.0, 6.0, 514.0, 22.0));
        // DDM's (#63): IDM puts this in its title bar, which here is the system's own (it takes
        // no buttons of ours), so it sits at the tab row's end, over the page's corner.
        tab_button
            && winui::to_tray_button(
                ui,
                r(o, 507.0, 6.0, 22.0, 20.0),
                "progress-hide",
                // The title bar's own button's words (winui::caption).
                crate::i18n::mark("Hide to the notification area (the download goes on)"),
            )
            .clicked()
    }

    /// The tab row's right-click menu (#326): "Show hidden tabs" puts back the tabs hidden in
    /// this window, greyed while none is. From the keyboard too, on the focused tab: Shift+F10
    /// or the Menu key.
    fn tab_row_menu(&mut self, ui: &Ui, row: egui::Rect) {
        use crate::chrome::{MenuEntry, MenuKind, PopupResult};
        let ctx = ui.ctx();
        let key = egui::Id::unique(("progress-tab-menu", self.id));
        let by_pointer = ui.input(|i| {
            i.pointer
                .secondary_clicked()
                .then(|| i.pointer.interact_pos())
                .flatten()
                .filter(|p| row.contains(*p))
        });
        let by_keys = || {
            let tab = ctx
                .memory(|m| m.focused())
                .and_then(|f| ctx.read_response(f))
                .map(|r| r.rect)
                .filter(|r| row.contains(r.center()))?;
            ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Menu)
            })
            // Under the tab, from its leading edge (a menu's top-right in right to left).
            .then(|| {
                if winui::rtl() {
                    tab.right_bottom()
                } else {
                    tab.left_bottom()
                }
            })
        };
        if let Some(at) = by_pointer.or_else(by_keys) {
            ctx.data_mut(|d| d.insert_temp(key, at));
        }
        let Some(at) = ctx.data(|d| d.get_temp::<Pos2>(key)) else {
            return;
        };
        let entries = [MenuEntry::Item(
            // i18n: right-click menu of a download window's tab row: bring back the tabs taken off with "Hide tab"
            "&Show hidden tabs",
            (),
            !self.hidden_tabs.is_empty(),
            false,
        )];
        let id = format!("progress-tab-menu-{}", self.id);
        match crate::chrome::popup(ctx, MenuKind::Context, &id, at, &entries, &|_| None) {
            PopupResult::Open | PopupResult::Neighbor(_) => return,
            PopupResult::Chosen(()) => {
                self.show_hidden_tabs();
                ctx.request_repaint();
            }
            PopupResult::Dismissed => {}
        }
        ctx.data_mut(|d| d.remove::<Pos2>(key));
    }

    /// Puts every tab hidden with "Hide tab" back on the strip, in its own place.
    pub(super) fn show_hidden_tabs(&mut self) {
        self.hidden_tabs.clear();
    }

    /// Takes `tab` off the strip (its "Hide tab" button, #326) and shows Download status, which
    /// has no such button and so always stays.
    pub(super) fn hide(&mut self, tab: Tab) {
        if tab != Tab::Status && !self.hidden_tabs.contains(&tab) {
            self.hidden_tabs.push(tab);
        }
        self.tab = Tab::Status;
    }
}
