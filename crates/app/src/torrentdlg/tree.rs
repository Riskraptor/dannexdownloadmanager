//! The file tree: folders that open and close, a box on every row (mixed for a folder partly
//! chosen), what each file is and its size; a series' episodes in order.

use super::lookup::{ended_lines, lookup_lines};
use super::quick::*;
use super::*;

impl TorrentDialog {
    /// The file tree: folders open and close, every level has a checkbox (a folder's is mixed
    /// when only some files inside are chosen; ticking it chooses or clears them all); sizes
    /// on the right; scrolled by the wheel a row at a time. While looking up: a spinner.
    pub(super) fn file_list(&mut self, ui: &mut Ui, list: Rect) {
        let p = ui.painter().clone();
        winui::solid(&p, list, winui::FIELD_EDGE());
        // Laid out in English (`list` comes on screen); each part made where it is on screen:
        // names from the leading edge, sizes at the trailing one, folders indenting from the
        // leading edge.
        let list = winui::rect(list);
        let inner = list.shrink(1.0);
        p.rect_filled(winui::rect(inner), 0.0, winui::FIELD());
        let head = Rect::from_min_size(inner.min, vec2(inner.width(), 20.0));
        p.rect_filled(winui::rect(head), 0.0, LIST_HEAD());
        fill(
            &p,
            head.left(),
            head.bottom() - 1.0,
            head.right() - 1.0,
            head.bottom() - 1.0,
            LIST_LINE(),
        );
        text(
            &p,
            head.left() + 25.0,
            head.top() + 14.0,
            // i18n: column title: file name
            crate::i18n::t("Name"),
            winui::TEXT(),
        );
        winui::text_right(
            &p,
            head.right() - 24.0,
            head.top() + 14.0,
            // i18n: column title: file size
            crate::i18n::t("Size"),
            winui::TEXT(),
        );
        if self.meta.is_some() {
            text(
                &p,
                head.right() - 16.0 - TYPE_AT,
                head.top() + 14.0,
                // i18n: column title in Add torrent's file list: what each file is (an episode, a sample, subtitles...)
                crate::i18n::t("Type"),
                winui::TEXT(),
            );
        }
        let body = Rect::from_min_max(pos2(inner.left(), head.bottom()), inner.max);

        if self.lookup.is_some() {
            let c = body.center();
            let centred = |s: &str, y: f32, color: Color32| {
                let w = winui::text_width(&p, s);
                text(&p, c.x - w / 2.0, y, s, color);
            };
            let progress = self.progress.as_ref().filter(|_| self.from_magnet);
            let Some(progress) = progress else {
                spinner(ui, pos2(c.x, c.y - 14.0), 12.0);
                centred(
                    crate::i18n::t("Reading the file list..."),
                    c.y + 22.0,
                    winui::MUTED(),
                );
                return;
            };
            // A magnet (#92): what is happening, where the peers come from, and after a while
            // without one, what may be wrong.
            spinner(ui, pos2(c.x, c.y - 34.0), 12.0);
            let secs = self.started.map_or(0, |s| s.elapsed().as_secs());
            let (now, sources, hint) = lookup_lines(&progress.status(), secs);
            centred(&now, c.y + 2.0, winui::TEXT());
            centred(&sources, c.y + 22.0, winui::MUTED());
            if let Some(hint) = hint {
                winui::paragraph(
                    &p,
                    body.left() + 24.0,
                    c.y + 52.0,
                    hint,
                    winui::MUTED(),
                    body.right() - 24.0,
                    16.0,
                );
            }
            return;
        }
        if let (None, Some(ended)) = (&self.meta, &self.ended) {
            // Ran out of time (the error above says so): what it found and what may be wrong,
            // until the next look-up.
            let c = body.center();
            let centred = |s: &str, y: f32, color: Color32| {
                let w = winui::text_width(&p, s);
                text(&p, c.x - w / 2.0, y, s, color);
            };
            let (found, sources, hint) = ended_lines(ended);
            centred(&found, c.y - 18.0, winui::TEXT());
            centred(&sources, c.y + 2.0, winui::MUTED());
            if let Some(hint) = hint {
                winui::paragraph(
                    &p,
                    body.left() + 24.0,
                    c.y + 32.0,
                    hint,
                    winui::MUTED(),
                    body.right() - 24.0,
                    16.0,
                );
            }
            return;
        }
        if self.meta.is_none() {
            // i18n: "Look up" is the button that reads the torrent: use its translation
            let note =
                crate::i18n::t("Paste a magnet link or choose a .torrent file, then Look up.");
            let w = winui::text_width(&p, note);
            text(
                &p,
                body.center().x - w / 2.0,
                body.center().y + 4.0,
                note,
                winui::MUTED(),
            );
            return;
        }
        let rows = visible_rows(&self.tree, &self.open);
        // What a screen reader calls the tree (its rows carry each file's name).
        self.rows.name = crate::i18n::t("Files");
        // The shared row list over the body (its frame on the list's): a click selects, the
        // box, Space or a double-click on a file ticks, a double-click or the arrow opens a
        // folder, Right / Left open and close the selected one.
        let (tree, open, chosen) = (&self.tree, &self.open, &self.chosen);
        let mut toggle = None;
        let mut flip_open = None;
        let ev = winui::row_list(
            ui,
            "torrent-tree",
            winui::rect(body.expand(1.0)),
            rows.len(),
            ROW,
            &mut self.rows,
            |ui, clip, k, row, look| {
                let n = rows[k];
                let node = &tree[n];
                let top = row.top();
                let x = row.left() + 6.0 + 16.0 * node.depth as f32;
                let is_dir = node.file.is_none();
                if is_dir {
                    let arrow = Rect::from_min_size(pos2(x, top), vec2(14.0, ROW));
                    let ar = ui.interact(
                        winui::rect(arrow),
                        egui::Id::unique(("torrent-arrow", n)),
                        winui::pointer_only(),
                    );
                    if ar.clicked() {
                        flip_open = Some(n);
                    }
                    winui::tree_expander(clip, pos2(x + 4.0, top + 5.0), open[n]);
                }
                let state = tri_state(node, chosen);
                let glyph = pos2(x + 16.0, top + 2.0);
                let mut on = state == Tri::All;
                let size = crate::dialogs::dialog_size(node.size);
                look.name = format!("{}, {size}", node.name);
                if winui::row_check(ui, clip, glyph, &mut on, &node.name, ("torrent-node", n)) {
                    toggle = Some(n);
                }
                if state == Tri::Some {
                    winui::row_check_mixed(clip, glyph);
                }
                // What it is, in its column (a folder: nothing).
                let type_x = row.right() - TYPE_AT;
                if let Some(l) = node.label {
                    let what = label_text(l);
                    let color = if look.selected {
                        look.ink
                    } else {
                        winui::MUTED()
                    };
                    winui::fit(
                        ui,
                        clip,
                        type_x,
                        top + 12.0,
                        &what,
                        color,
                        row.right() - 8.0 - SIZE_W,
                        ("torrent-type", n),
                    );
                }
                // The file's type icon (a folder's for a folder), then its name.
                let kind = if is_dir {
                    crate::fileicons::Kind::Folder
                } else {
                    crate::fileicons::Kind::File(&node.name)
                };
                crate::fileicons::paint_at(
                    ui,
                    clip,
                    kind,
                    pos2(glyph.x + 19.0, top + (ROW - 16.0) / 2.0),
                    16.0,
                );
                let left = glyph.x + 19.0 + crate::fileicons::INDENT;
                // A name keeps its own direction (cut inside its isolate), whole on hover.
                let name = crate::i18n::isolate(&node.name);
                let max = type_x - 10.0;
                winui::fit(
                    ui,
                    clip,
                    left,
                    top + 12.0,
                    &name,
                    look.ink,
                    max,
                    ("torrent-name", n),
                );
                let size_color = if is_dir && !look.selected {
                    winui::MUTED()
                } else {
                    look.ink
                };
                winui::text_right(clip, row.right() - 8.0, top + 12.0, &size, size_color);
            },
        );
        let is_dir = |k: usize| self.tree[rows[k]].file.is_none();
        if let Some(k) = ev.double_clicked {
            if is_dir(k) {
                flip_open = Some(rows[k]);
            } else {
                toggle = Some(rows[k]);
            }
        }
        if let Some(k) = ev.space {
            toggle = Some(rows[k]);
        }
        if ev.focused {
            let tree = &self.tree;
            self.rows.type_to(ui, "torrent-tree", rows.len(), |k| {
                tree[rows[k]].name.clone()
            });
        }
        // Right opens the selected folder, Left closes it.
        if ev.focused
            && let Some(k) = self.rows.selected.filter(|k| *k < rows.len() && is_dir(*k))
        {
            let n = rows[k];
            if (winui::take_key(ui, egui::Key::ArrowRight) && !self.open[n])
                || (winui::take_key(ui, egui::Key::ArrowLeft) && self.open[n])
            {
                flip_open = Some(n);
            }
        }
        if let Some(n) = flip_open {
            self.open[n] = !self.open[n];
        }
        if let Some(n) = toggle {
            // A folder (or file): all of it on, unless it already is all on.
            let on = tri_state(&self.tree[n], &self.chosen) != Tri::All;
            for &f in &self.tree[n].files {
                self.chosen[f] = on;
            }
        }
    }
}

/// A row of the file tree: a folder or a file.
pub(super) struct Node {
    pub(super) name: String,
    pub(super) depth: usize,
    /// The file's index in `Meta::files`; None for a folder.
    pub(super) file: Option<usize>,
    pub(super) children: Vec<usize>,
    /// Every file at or under this node (padding files left out).
    pub(super) files: Vec<usize>,
    pub(super) size: u64,
    /// What a file is (a folder: None).
    pub(super) label: Option<Label>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tri {
    None,
    Some,
    All,
}

pub(super) fn tri_state(node: &Node, chosen: &[bool]) -> Tri {
    let on = node.files.iter().filter(|f| chosen[**f]).count();
    match on {
        0 => Tri::None,
        n if n == node.files.len() => Tri::All,
        _ => Tri::Some,
    }
}

/// The tree of a torrent's files: folders first, then files, each by name. A torrent of several
/// files has its own folder (named after it) at the top, as on disk (`Meta::folder_in`).
pub(super) fn build_tree(meta: &Meta) -> Vec<Node> {
    let multi = meta.files.iter().filter(|f| !f.padding).count() > 1;
    let mut nodes = vec![Node {
        name: meta.name.clone(),
        depth: 0,
        file: None,
        children: Vec::new(),
        files: Vec::new(),
        size: 0,
        label: None,
    }];
    for (i, f) in meta.files.iter().enumerate().filter(|(_, f)| !f.padding) {
        let parts: Vec<String> = f
            .path
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        let mut at = 0;
        nodes[0].files.push(i);
        nodes[0].size += f.size;
        for (k, part) in parts.iter().enumerate() {
            let last = k + 1 == parts.len();
            let found = nodes[at]
                .children
                .iter()
                .copied()
                .find(|c| !last && nodes[*c].file.is_none() && nodes[*c].name == *part);
            let next = match found {
                Some(c) => c,
                None => {
                    nodes.push(Node {
                        name: part.clone(),
                        depth: nodes[at].depth + 1,
                        file: last.then_some(i),
                        children: Vec::new(),
                        files: Vec::new(),
                        size: 0,
                        label: last.then(|| media::label(&f.path)),
                    });
                    let id = nodes.len() - 1;
                    nodes[at].children.push(id);
                    id
                }
            };
            nodes[next].files.push(i);
            nodes[next].size += f.size;
            at = next;
        }
    }
    // Folders first, by name as people sort them ("Season 2" before "Season 10"), a sample's or
    // extras' folder ("Sample", "Featurettes", "Screens") after the others; then files, a series'
    // episodes in order (`media::file_order`), at every level.
    let extras = |name: &str| media::is_extra(&std::path::Path::new(name).join("file"));
    for n in 0..nodes.len() {
        let mut kids = std::mem::take(&mut nodes[n].children);
        kids.sort_by(|a, b| {
            let (x, y) = (&nodes[*a], &nodes[*b]);
            match (x.file, y.file) {
                (None, None) => extras(&x.name)
                    .cmp(&extras(&y.name))
                    .then_with(|| media::natural_cmp(&x.name, &y.name)),
                (None, Some(_)) => std::cmp::Ordering::Less,
                (Some(_), None) => std::cmp::Ordering::Greater,
                (Some(i), Some(j)) => media::file_order(&meta.files[i].path, &meta.files[j].path),
            }
        });
        nodes[n].children = kids;
    }
    if !multi {
        // One file: just its row, no folder above it.
        let only = nodes[0].children.first().copied();
        if let Some(c) = only {
            nodes[c].depth = 0;
            nodes[0].children.clear();
            nodes.swap(0, c);
            // The old root, now at `c`, is unreachable.
            nodes[c].files.clear();
        }
    }
    nodes
}

/// The rows shown: the root, and the children of every open folder, depth first.
pub(super) fn visible_rows(tree: &[Node], open: &[bool]) -> Vec<usize> {
    let mut out = Vec::new();
    if tree.is_empty() {
        return out;
    }
    let mut stack = vec![0usize];
    while let Some(n) = stack.pop() {
        out.push(n);
        if open[n] {
            stack.extend(tree[n].children.iter().rev().copied());
        }
    }
    out
}

/// Where the file list's Type column starts, from a row's right edge (the size's column and the
/// gaps after it).
pub(super) const TYPE_AT: f32 = 214.0;

/// The size column's width.
pub(super) const SIZE_W: f32 = 74.0;
