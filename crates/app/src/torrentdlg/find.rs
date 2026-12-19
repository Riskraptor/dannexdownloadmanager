//! Finding files in Add torrent's list: what is typed (`mdm_torrent::find`) leaves only the files
//! it finds, under their folders, all open; Select all and Select none, and a folder's box, then
//! tick and clear those alone.

use super::*;

/// A torrent of fewer files than this shows no search box: they are all in view.
const FROM: usize = 9;
/// The box's width, at the end of the summary's line.
const BOX_W: f32 = 214.0;

/// What is typed, and what it found in the tree it was asked of.
#[derive(Default)]
pub(super) struct Find {
    typed: String,
    /// The files found (by their index in the torrent) and the rows that show them; None while
    /// nothing is asked.
    found: Option<(Vec<bool>, Vec<usize>)>,
}

impl Find {
    pub(super) fn hits(&self) -> Option<&[bool]> {
        self.found.as_ref().map(|(hits, _)| hits.as_slice())
    }

    pub(super) fn clear(&mut self) {
        *self = Find::default();
    }

    fn look(&mut self, meta: &Meta, tree: &[Node]) {
        let finder = mdm_torrent::find::Finder::new(&self.typed);
        self.found = (!finder.is_empty()).then(|| {
            let hits: Vec<bool> = meta
                .files
                .iter()
                .map(|f| !f.padding && finder.finds(f))
                .collect();
            let rows = rows_of(tree, &hits);
            (hits, rows)
        });
    }
}

/// The rows of the files found and the folders they are in, in the tree's order.
pub(super) fn rows_of(tree: &[Node], hits: &[bool]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut stack = if tree.is_empty() {
        vec![]
    } else {
        vec![0usize]
    };
    while let Some(n) = stack.pop() {
        if tree[n].files.iter().any(|f| hits[*f]) {
            out.push(n);
            stack.extend(tree[n].children.iter().rev().copied());
        }
    }
    out
}

impl TorrentDialog {
    /// The rows the list shows: those found, else every open folder's.
    pub(super) fn shown_rows(&self) -> Vec<usize> {
        match &self.find.found {
            Some((_, rows)) => rows.clone(),
            None => super::tree::visible_rows(&self.tree, &self.open),
        }
    }

    /// Whether the search is shown: there are files enough to look through.
    fn findable(&self) -> bool {
        self.lookup.is_none()
            && self
                .meta
                .as_ref()
                .is_some_and(|m| m.files.iter().filter(|f| !f.padding).take(FROM).count() == FROM)
    }

    /// Where the summary's line ends: before the search box when there is one.
    pub(super) fn summary_end(&self) -> f32 {
        if self.findable() {
            RIGHT - BOX_W - 12.0
        } else {
            RIGHT
        }
    }

    /// The search box over the list's end.
    pub(super) fn find_box(&mut self, ui: &mut Ui, o: Pos2) {
        if !self.findable() {
            return;
        }
        let p = ui.painter().clone();
        let x = RIGHT - BOX_W;
        let mut typed = self.find.typed.clone();
        let field = winui::edit(ui, r(o, x, 34.0, BOX_W, 21.0), &mut typed, true, false);
        // i18n: what a screen reader calls the search box over a torrent's file list
        let name = crate::i18n::t("Find files");
        ui.ctx()
            .accesskit_node_builder(field.id, |n| n.set_label(name));
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            field.request_focus();
        }
        if field.has_focus() {
            // Escape empties it first (the window closes on the next one); Enter goes to the list.
            if !typed.is_empty() && winui::take_key(ui, egui::Key::Escape) {
                typed.clear();
            }
            if winui::take_key(ui, egui::Key::Enter) {
                field.surrender_focus();
            }
        }
        if typed.is_empty() && !field.has_focus() {
            winui::fit(
                ui,
                &p,
                o.x + x + 6.0,
                o.y + 49.0,
                // i18n: the empty search box over a torrent's file list (Ctrl+F is its shortcut)
                crate::i18n::t("Find files (Ctrl+F)"),
                winui::MUTED(),
                o.x + RIGHT - 6.0,
                "torrent-find-hint",
            );
        }
        field.on_hover_text(crate::i18n::t(HOW));
        if typed != self.find.typed {
            self.find.typed = typed;
            if let Some(m) = &self.meta {
                self.find.look(m, &self.tree);
            }
            self.rows = winui::RowList::default();
        }
    }

    /// Ticks (or clears) the files found, every one while nothing is asked.
    pub(super) fn tick_found(&mut self, on: bool) {
        let Some(m) = &self.meta else { return };
        for (i, f) in m.files.iter().enumerate() {
            if self.find.hits().is_none_or(|h| h[i]) {
                self.chosen[i] = on && !f.padding;
            }
        }
    }
}

/// How to ask, on the box's hover.
// i18n: hover text of the search box over a torrent's file list; keep *.srt, >700mb, -sample as they are (they are typed so)
pub(crate) const HOW: &str = crate::i18n::mark(
    "Words of a name or folder, *.srt for a kind of file, >700mb for a size, -sample to leave files out",
);

#[cfg(test)]
mod tests {
    use super::super::tree::{Tri, build_tree, tri_state};
    use super::*;

    #[test]
    fn what_is_found_shows_under_its_folders_and_is_ticked_alone() {
        let m = super::super::tests::meta(&[
            ("Season 1/a.mkv", 9),
            ("Season 1/a.srt", 1),
            ("Season 2/b.mkv", 9),
            ("notes.txt", 1),
        ]);
        let t = build_tree(&m);
        let mut find = Find {
            typed: "*.srt".into(),
            found: None,
        };
        find.look(&m, &t);
        let names = |f: &Find| -> Vec<String> {
            let rows = &f.found.as_ref().unwrap().1;
            rows.iter().map(|n| t[*n].name.clone()).collect()
        };
        assert_eq!(names(&find), ["Set", "Season 1", "a.srt"]);
        // The folder's box speaks of what is found in it, not of the video beside it.
        let season = t.iter().position(|n| n.name == "Season 1").unwrap();
        let mut chosen = vec![false; 4];
        chosen[1] = true;
        assert_eq!(tri_state(&t[season], &chosen, find.hits()), Tri::All);
        assert_eq!(tri_state(&t[season], &chosen, None), Tri::Some);
        find.typed = "nothing like it".into();
        find.look(&m, &t);
        assert!(names(&find).is_empty());
        find.typed = " ".into();
        find.look(&m, &t);
        assert!(find.hits().is_none(), "nothing asked: everything");
    }
}
