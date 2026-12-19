//! The file tree: folders that open and close, a box on every row (mixed for a folder partly
//! chosen), what each file is and its size; a series' episodes in order. The Name column takes
//! what the Type and Size columns leave, and its edge can be dragged (a double-click fits it to
//! the names shown); a name too long for it is cut in its middle, so its start and its end (an
//! episode's number, the extension) stay in sight, and shows whole with its folders on hover. A
//! torrent of tens of thousands of files is built in a moment and only the rows in view are
//! drawn.

use std::path::Path;

use super::lookup::{ended_lines, lookup_lines};
use super::quick::*;
use super::*;

impl TorrentDialog {
    /// The file tree: folders open and close, every level has a checkbox (a folder's is mixed
    /// when only some files inside are chosen; ticking it chooses or clears them all); sizes
    /// on the right; scrolled by the wheel a row at a time. While looking up: the rows to come
    /// as bones, and what the look-up does.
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
        // Where the Type column starts, from a row's right edge: as dragged in this run, kept
        // within what leaves both columns room.
        let row_w = head.width() - 16.0;
        let type_at = type_at(ui.ctx(), row_w);
        winui::text_right(
            &p,
            head.right() - 24.0,
            head.top() + 14.0,
            // i18n: column title: file size
            crate::i18n::t("Size"),
            winui::TEXT(),
        );
        if self.meta.is_some() {
            let x = head.right() - 16.0 - type_at;
            text(
                &p,
                x,
                head.top() + 14.0,
                // i18n: column title in Add torrent's file list: what each file is (an episode, a sample, subtitles...)
                crate::i18n::t("Type"),
                winui::TEXT(),
            );
            // The Name column's edge: a line in the header, dragged to widen either column.
            let edge = x - 6.0;
            fill(
                &p,
                edge,
                head.top() + 3.0,
                edge,
                head.bottom() - 4.0,
                LIST_LINE(),
            );
            let grip = winui::rect(Rect::from_min_max(
                pos2(edge - 4.0, head.top()),
                pos2(edge + 4.0, head.bottom()),
            ));
            let r = ui
                .interact(
                    grip,
                    ui.scope_id().with("torrent-name-edge"),
                    egui::Sense::click_and_drag(),
                )
                .on_hover_cursor(egui::CursorIcon::ResizeColumn)
                // i18n: Add torrent, on the line between the Name and Type columns' titles
                .on_hover_text(crate::i18n::t(
                    "Drag to widen the names; double-click to fit them",
                ));
            if r.dragged() {
                // English x: a right-to-left window's drag goes the other way on the screen.
                let dx = r.drag_delta().x * if winui::rtl() { -1.0 } else { 1.0 };
                set_type_at(ui.ctx(), row_w, type_at - dx);
            }
            if r.double_clicked() {
                let widest = self.widest_name(&p);
                set_type_at(ui.ctx(), row_w, row_w - widest - 16.0);
            }
        }
        let body = Rect::from_min_max(pos2(inner.left(), head.bottom()), inner.max);

        if self.lookup.is_some() {
            // The file list to come (item 27): a few rows' bones under the header (a box, the
            // file's icon, its name, its size), after a moment; a quick read shows nothing.
            let Some(alpha) = crate::loading::shown(ui, egui::Id::unique("torrent-looking"), true)
            else {
                return;
            };
            let rows_h = (ROW * 4.0).min(body.height() / 2.0);
            let bones = Rect::from_min_size(
                pos2(body.left(), body.top() + 2.0),
                vec2(body.width(), rows_h),
            );
            crate::loading::rows(
                ui,
                &p,
                winui::rect(bones),
                ROW,
                &TREE_BONES,
                winui::FIELD(),
                alpha,
            );
            let below = Rect::from_min_max(pos2(body.left(), bones.bottom()), body.max);
            let c = below.center();
            let centred = |s: &str, y: f32, color: Color32| {
                let w = winui::text_width(&p, s);
                text(&p, c.x - w / 2.0, y, s, color);
            };
            let progress = self.progress.as_ref().filter(|_| self.from_magnet);
            let Some(progress) = progress else {
                centred(
                    crate::i18n::t("Reading the file list..."),
                    c.y + 4.0,
                    winui::MUTED(),
                );
                return;
            };
            // A magnet (#92): what is happening, where the peers come from, and after a while
            // without one, what may be wrong (the status line's ring says it goes on).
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
        let rows = self.shown_rows();
        if rows.is_empty() && self.find.hits().is_some() {
            // i18n: a torrent's file list: the search box's words match none of its files
            let note = crate::i18n::t("No file here matches.");
            let w = winui::text_width(&p, note);
            let c = body.center();
            text(&p, c.x - w / 2.0, c.y + 4.0, note, winui::MUTED());
            return;
        }
        // What a screen reader calls the tree (its rows carry each file's name).
        self.rows.name = crate::i18n::t("Files");
        // The shared row list over the body (its frame on the list's): a click selects, the
        // box, Space or a double-click on a file ticks, a double-click or the arrow opens a
        // folder, Right / Left open and close the selected one.
        let (tree, open, chosen) = (&self.tree, &self.open, &self.chosen);
        // While something is looked for, every folder shown is open, and its box speaks of the
        // files found in it.
        let hits = self.find.hits();
        let series = self.series;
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
                    winui::tree_expander(clip, pos2(x + 4.0, top + 5.0), hits.is_some() || open[n]);
                }
                let state = tri_state(node, chosen, hits);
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
                let type_x = row.right() - type_at;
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
                // A name cut in its middle (its start and its end stay), keeping its own
                // direction; whole on hover, with its folders.
                let room = (type_x - 10.0 - left).max(0.0);
                let shown = winui::ellipsize_middle(clip, &winui::tahoma(), &node.name, room);
                let rect = text(
                    clip,
                    left,
                    top + 12.0,
                    &crate::i18n::isolate(&shown),
                    look.ink,
                );
                if shown != node.name {
                    winui::full_on_hover(
                        ui,
                        rect,
                        ("torrent-name", n),
                        &crate::i18n::isolate(&node.path),
                    );
                }
                // An episode's own name after it, in the room there is.
                let after = left + winui::text_width(clip, &shown) + 10.0;
                if let Some(series) = series
                    && !is_dir
                    && shown == node.name
                    && type_x - 10.0 - after > 48.0
                    && let Some(name) = series.name(Path::new(&node.path))
                {
                    let color = if look.selected {
                        look.ink
                    } else {
                        winui::MUTED()
                    };
                    let name = crate::i18n::isolate(&name);
                    winui::text_fit(clip, after, top + 12.0, &name, color, type_x - 10.0);
                }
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
        if let Some(n) = flip_open.filter(|_| self.find.hits().is_none()) {
            self.open[n] = !self.open[n];
        }
        if let Some(n) = toggle {
            // A folder (or file): all of it on, unless it already is all on.
            let hits = self.find.hits();
            let on = tri_state(&self.tree[n], &self.chosen, hits) != Tri::All;
            for &f in &self.tree[n].files {
                if hits.is_none_or(|h| h[f]) {
                    self.chosen[f] = on;
                }
            }
        }
    }
}

impl TorrentDialog {
    /// How far the widest name of the rows shown reaches from a row's left edge (its indent,
    /// box and icon), for a double-click on the Name column's edge.
    pub(super) fn widest_name(&self, p: &egui::Painter) -> f32 {
        self.shown_rows()
            .into_iter()
            .map(|n| {
                let node = &self.tree[n];
                6.0 + 16.0 * node.depth as f32
                    + 16.0
                    + 19.0
                    + crate::fileicons::INDENT
                    + winui::text_width(p, &node.name)
                    + 12.0
            })
            .fold(0.0, f32::max)
    }
}

/// A row of the file tree: a folder or a file.
pub(super) struct Node {
    pub(super) name: String,
    /// Its path in the torrent ("Season 1/Show.S01E01.mkv"), as its hover and the line under
    /// the list show it whole.
    pub(super) path: String,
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

/// A row's box: how much at or under it is chosen; of the files found alone, while something is
/// looked for.
pub(super) fn tri_state(node: &Node, chosen: &[bool], hits: Option<&[bool]>) -> Tri {
    let (mut on, mut of) = (0, 0);
    for f in node.files.iter().filter(|f| hits.is_none_or(|h| h[**f])) {
        of += 1;
        on += usize::from(chosen[*f]);
    }
    match on {
        0 => Tri::None,
        n if n == of => Tri::All,
        _ => Tri::Some,
    }
}

/// The tree of a torrent's files: folders first, then files, each by name. A torrent of several
/// files has its own folder (named after it) at the top, as on disk (`Meta::folder_in`). Each
/// folder's children are found through a map and each file's place in the order is read once
/// (`media::OrderKey`): a torrent of tens of thousands of files in one folder took seconds.
pub(super) fn build_tree(meta: &Meta) -> Vec<Node> {
    let multi = meta.files.iter().filter(|f| !f.padding).count() > 1;
    let sep = std::path::MAIN_SEPARATOR_STR;
    let mut nodes = vec![Node {
        name: meta.name.clone(),
        path: meta.name.clone(),
        depth: 0,
        file: None,
        children: Vec::new(),
        files: Vec::new(),
        size: 0,
        label: None,
    }];
    // A folder's node by its parent's and its name.
    let mut folders: std::collections::HashMap<(usize, String), usize> = Default::default();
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
            let found = (!last)
                .then(|| folders.get(&(at, part.clone())).copied())
                .flatten();
            let next = match found {
                Some(c) => c,
                None => {
                    nodes.push(Node {
                        name: part.clone(),
                        path: parts[..=k].join(sep),
                        depth: nodes[at].depth + 1,
                        file: last.then_some(i),
                        children: Vec::new(),
                        files: Vec::new(),
                        size: 0,
                        label: last.then(|| media::label(&f.path)),
                    });
                    let id = nodes.len() - 1;
                    nodes[at].children.push(id);
                    if !last {
                        folders.insert((at, part.clone()), id);
                    }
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
    let extras = |name: &str| media::is_extra(&Path::new(name).join("file"));
    for n in 0..nodes.len() {
        let kids = std::mem::take(&mut nodes[n].children);
        let (mut dirs, mut files): (Vec<usize>, Vec<usize>) =
            kids.into_iter().partition(|c| nodes[*c].file.is_none());
        dirs.sort_by_cached_key(|c| (extras(&nodes[*c].name), Natural(nodes[*c].name.clone())));
        files.sort_by_cached_key(|c| {
            let i = nodes[*c].file.unwrap_or_default();
            media::OrderKey::of(&meta.files[i].path)
        });
        dirs.extend(files);
        nodes[n].children = dirs;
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

/// A name ordered as people sort them (`media::natural_cmp`).
#[derive(PartialEq, Eq)]
struct Natural(String);

impl Ord for Natural {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        media::natural_cmp(&self.0, &o.0)
    }
}

impl PartialOrd for Natural {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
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

/// Where the file list's Type column starts by default, from a row's right edge (the size's
/// column and the gaps after it).
pub(super) const TYPE_AT: f32 = 214.0;

/// A file's row to come while the list is looked up: its box, its icon, its name, its size at
/// the trailing edge (where a row at the top level draws them).
const TREE_BONES: [crate::loading::Col; 4] = [
    crate::loading::Col::icon(23.0, 11.0),
    crate::loading::Col::icon(41.0, 15.0),
    crate::loading::Col::text(41.0 + crate::fileicons::INDENT, 260.0),
    crate::loading::Col::end(9.0, 46.0),
];

/// The Type column and the Size column's room together at least (a name can't push them out).
const TYPE_AT_MIN: f32 = SIZE_W + 70.0;
/// The Name column's room at least.
const NAME_MIN: f32 = 150.0;

fn type_at_key() -> egui::Id {
    egui::Id::unique("add-torrent-type-at")
}

/// Where the Type column starts in rows `row_w` wide: as dragged in this run (each Add torrent
/// opened since keeps it), else the default; never leaving either column too little.
pub(super) fn type_at(ctx: &egui::Context, row_w: f32) -> f32 {
    let at = ctx
        .data(|d| d.get_temp::<f32>(type_at_key()))
        .unwrap_or(TYPE_AT);
    clamp_type_at(at, row_w)
}

pub(super) fn set_type_at(ctx: &egui::Context, row_w: f32, at: f32) {
    let at = clamp_type_at(at, row_w);
    ctx.data_mut(|d| d.insert_temp(type_at_key(), at));
}

pub(super) fn clamp_type_at(at: f32, row_w: f32) -> f32 {
    at.min(row_w - NAME_MIN).max(TYPE_AT_MIN)
}

/// The size column's width.
pub(super) const SIZE_W: f32 = 74.0;
