//! Link grabber's rows, painted from the model: a link's box, its file's icon and name (with what
//! is known of it: in the list, on the disk), its size or what looking it up found, its text on
//! the page and its address; a split archive's row (its parts, their size together, "Extract when
//! done"); a site's row when grouped by site, an open tab's when the links are the tabs'.

use egui::{Color32, Painter, Rect, Ui, pos2, vec2};

use super::list::{CELL_PAD, Column};
use super::{LIST_HEAD, WARNING};
use crate::grabber::{Grabber, LinkState, Row};
use crate::winui::{self, RowLook, text};

/// What the rows' controls asked this frame (the painter can't change the model).
#[derive(Default)]
pub(super) struct Acts {
    pub(super) toggle: Option<Row>,
    pub(super) flip: Option<Row>,
    /// A split archive's "Extract when done" clicked: its set and the new value.
    pub(super) extract: Option<(usize, bool)>,
}

/// How far in a row's box is: under a site's row (grouped), under a split archive's.
const INDENT: f32 = 20.0;
/// A split archive's or a site's arrow, before its box: a link's box leaves it room when the
/// list has such rows, so the boxes of one level line up.
const ARROW: f32 = 14.0;

/// Row `row` painted; `arrows`: the list has rows with an arrow (split archives, sites).
#[allow(clippy::too_many_arguments)]
pub(super) fn paint(
    g: &Grabber,
    cols: &[Column; 4],
    arrows: bool,
    ui: &mut Ui,
    clip: &Painter,
    row: Row,
    rc: Rect,
    look: &mut RowLook,
    acts: &mut Acts,
) {
    let grouped = if g.grouped { INDENT } else { 0.0 };
    match row {
        Row::Link(i) => {
            let under_set = if g.links[i].set().is_some() {
                INDENT
            } else {
                0.0
            };
            let lead = if arrows { ARROW } else { 0.0 };
            let indent = lead + grouped + under_set;
            link_row(g, cols, ui, clip, i, rc, indent, look, acts);
        }
        Row::Set(_) => group_row(g, cols, ui, clip, row, rc, grouped, look, acts),
        Row::Site(_) => group_row(g, cols, ui, clip, row, rc, 0.0, look, acts),
    }
}

/// A row's text baseline, and its icon's and its box's tops.
fn heights(rc: Rect) -> (f32, f32, f32) {
    let h = rc.height();
    let top = rc.top();
    (
        top + (h / 2.0).floor() + 4.0,
        top + ((h - 16.0) / 2.0).floor(),
        top + ((h - 13.0) / 2.0).floor(),
    )
}

/// The cell of column `c` in row `rc`: its text's left and right.
fn cell(cols: &[Column; 4], rc: Rect, c: usize) -> (f32, f32) {
    (
        rc.left() + cols[c].left + CELL_PAD,
        rc.left() + cols[c].right - CELL_PAD,
    )
}

/// A size, or what looking the link up found, right-aligned in the Size column; on hover what
/// stands behind it (`tip`), or all of it when cut.
#[allow(clippy::too_many_arguments)]
fn size_cell(
    ui: &Ui,
    clip: &Painter,
    cols: &[Column; 4],
    rc: Rect,
    base: f32,
    s: &str,
    tip: Option<&str>,
    ink: Color32,
    salt: (&str, usize),
) {
    let (left, right) = cell(cols, rc, 1);
    let (drawn, cut) = winui::text_right_within(clip, right, base, s, ink, left);
    if let Some(tip) = tip.or(cut.then_some(s)) {
        // `drawn` is on screen already.
        let id = ui.scope_id().with(salt);
        ui.interact(drawn, id, winui::pointer_only())
            .on_hover_text(tip);
    }
}

#[allow(clippy::too_many_arguments)]
fn link_row(
    g: &Grabber,
    cols: &[Column; 4],
    ui: &mut Ui,
    clip: &Painter,
    i: usize,
    rc: Rect,
    indent: f32,
    look: &mut RowLook,
    acts: &mut Acts,
) {
    let l = &g.links[i];
    let (base, icon_y, check_y) = heights(rc);
    let muted = if look.selected {
        look.ink
    } else {
        winui::MUTED()
    };
    let glyph = pos2(rc.left() + 8.0 + indent, check_y);
    let mut on = l.on;
    if winui::row_check(ui, clip, glyph, &mut on, &l.name, ("grabber-link", i)) {
        acts.toggle = Some(Row::Link(i));
    }
    crate::fileicons::paint_at(
        ui,
        clip,
        // A video's page: its name is a title, the icon a video's.
        crate::fileicons::Kind::File(if l.video() { "video.mp4" } else { &l.name }),
        pos2(glyph.x + 19.0, icon_y),
        16.0,
    );
    // The marks after the name: measured first, so the name leaves them room.
    let mut marks = Vec::new();
    if l.known() {
        // i18n: Link grabber: a mark after a link's name: the download list has it already
        marks.push(crate::i18n::t("In the list"));
    } else if l.on_disk() {
        // i18n: Link grabber: a mark after a link's name: its file is in the folder already
        marks.push(crate::i18n::t("On disk"));
    }
    let left = glyph.x + 19.0 + crate::fileicons::INDENT;
    let name_right = rc.left() + cols[1].left - 8.0;
    let mark_w: f32 = marks
        .iter()
        .map(|m| winui::text_width(clip, m) + 14.0)
        .sum();
    let name = crate::i18n::isolate(&l.name);
    let name_room = (name_right - left - mark_w).max(40.0);
    let dim = l.known() || l.on_disk() || l.page();
    let drawn = winui::fit(
        ui,
        clip,
        left,
        base,
        &name,
        if dim { muted } else { look.ink },
        left + name_room,
        ("grabber-name", i),
    );
    let mut mx = left + drawn.width().min(name_room) + 6.0;
    for m in &marks {
        let w = winui::text_width(clip, m) + 10.0;
        let pill = Rect::from_min_size(
            pos2(mx, rc.top() + ((rc.height() - 16.0) / 2.0).floor()),
            vec2(w, 16.0),
        );
        clip.rect_filled(winui::rect(pill), 8.0, LIST_HEAD());
        text(clip, pill.left() + 5.0, base - 1.0, m, muted);
        mx += w + 4.0;
    }
    // Its size, else what its look-up found.
    let (size, ink) = match (&l.state, l.size) {
        (LinkState::Online, Some(b)) => (crate::dialogs::dialog_size(b), look.ink),
        (s, _) => (crate::grabber::state_text(s), state_ink(s)),
    };
    let ink = if look.selected { look.ink } else { ink };
    let tip = crate::grabber::state_tip(&l.state);
    let salt = ("grabber-size", i);
    size_cell(ui, clip, cols, rc, base, &size, tip, ink, salt);
    let (a, b) = cell(cols, rc, 2);
    winui::fit(ui, clip, a, base, l.text(), muted, b, ("grabber-text", i));
    let (a, b) = cell(cols, rc, 3);
    let address = l.address().as_str();
    winui::fit_middle(ui, clip, a, base, address, muted, b, ("grabber-address", i));
    // A screen reader hears the whole sentence.
    look.name = [l.name.as_str(), tip.unwrap_or(&size), l.text()]
        .into_iter()
        .chain(marks.iter().copied())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
}

/// The colour of what a look-up found: waiting grey, a file's as text, a page grey, a refusal
/// or a wait in the warning colour, a link that leads nowhere in the error colour.
fn state_ink(s: &LinkState) -> Color32 {
    match s {
        LinkState::Unchecked | LinkState::Checking | LinkState::Page | LinkState::Torrent => {
            winui::MUTED()
        }
        LinkState::Online => winui::TEXT(),
        LinkState::NeedsLogin | LinkState::Busy => WARNING(),
        LinkState::Offline(_) | LinkState::Failed { .. } => winui::ERROR(),
    }
}

/// A split archive's row or a site's: its arrow, its box (all its links, some, none), its icon,
/// its name in bold and how many links it has, their size together; a split archive's "Extract
/// when done" in the Link text column.
#[allow(clippy::too_many_arguments)]
fn group_row(
    g: &Grabber,
    cols: &[Column; 4],
    ui: &mut Ui,
    clip: &Painter,
    row: Row,
    rc: Rect,
    indent: f32,
    look: &mut RowLook,
    acts: &mut Acts,
) {
    let (base, icon_y, check_y) = heights(rc);
    let muted = if look.selected {
        look.ink
    } else {
        winui::MUTED()
    };
    let counts = g.counts_now(row);
    let (name, what, icon, salt) = match row {
        Row::Set(k) => (
            g.sets[k].name.clone(),
            // i18n: Link grabber: a split archive's row: {n} is how many parts (volumes) of it are listed
            crate::i18n::tn(counts.shown as u64, "{n} part", "{n} parts"),
            crate::fileicons::Kind::File("archive.zip"),
            ("grabber-set", k),
        ),
        Row::Site(k) => (
            g.sites[k].name.clone(),
            // i18n: Link grabber: a package's row: {n} is its number of links
            crate::i18n::tn(counts.shown as u64, "{n} file", "{n} files"),
            match g.sites[k].tab {
                Some(_) => crate::fileicons::Kind::File("page.html"),
                None => crate::fileicons::Kind::Folder,
            },
            ("grabber-site", k),
        ),
        Row::Link(_) => return,
    };
    let x = rc.left() + 6.0 + indent;
    let arrow = Rect::from_min_size(pos2(x, rc.top()), vec2(14.0, rc.height()));
    if ui
        .interact(
            winui::rect(arrow),
            ui.scope_id().with((salt, "arrow")),
            winui::pointer_only(),
        )
        .clicked()
    {
        acts.flip = Some(row);
    }
    winui::tree_expander(
        clip,
        pos2(x + 2.0, rc.top() + (rc.height() / 2.0).floor() - 2.0),
        g.row_open(row),
    );
    let glyph = pos2(x + 16.0, check_y);
    let ticked = counts.ticked();
    let mut on = ticked == Some(true);
    if winui::row_check(ui, clip, glyph, &mut on, &name, salt) {
        acts.toggle = Some(row);
    }
    if ticked.is_none() {
        winui::row_check_mixed(clip, glyph);
    }
    crate::fileicons::paint_at(ui, clip, icon, pos2(glyph.x + 19.0, icon_y), 16.0);
    let left = glyph.x + 19.0 + crate::fileicons::INDENT;
    let name_right = rc.left() + cols[1].left - 8.0;
    // Bold at the rows' own size.
    let bold = egui::FontId::new(
        crate::theme::metrics().font_dialog,
        egui::FontFamily::Name("tahoma-bold".into()),
    );
    let shown_name = crate::i18n::isolate(&name);
    let label = winui::ellipsize(clip, &bold, &shown_name, (name_right - left).max(20.0));
    let label_w = winui::text_width_font(clip, bold.clone(), &label);
    winui::text_font(clip, bold, left, base, &label, look.ink);
    winui::fit(
        ui,
        clip,
        left + label_w + 8.0,
        base,
        &what,
        muted,
        name_right,
        (salt, "what"),
    );
    if let Some(b) = counts.size.filter(|_| counts.shown > 0) {
        let size = crate::dialogs::dialog_size(b);
        size_cell(ui, clip, cols, rc, base, &size, None, look.ink, salt);
    }
    if let Row::Set(k) = row {
        let (a, b) = cell(cols, rc, 2);
        let mut extract = g.sets[k].extract;
        let glyph = pos2(a, check_y);
        // i18n: Link grabber check box: extract the package's archives once they are downloaded
        let caption = crate::i18n::t("Extract when done");
        if winui::row_check(ui, clip, glyph, &mut extract, caption, (salt, "extract")) {
            acts.extract = Some((k, extract));
        }
        let ink = if look.selected {
            look.ink
        } else {
            winui::TEXT()
        };
        winui::fit(ui, clip, a + 19.0, base, caption, ink, b, (salt, "x"));
    }
    // An open tab's row: its page's site, where its links have their addresses.
    let tab = match row {
        Row::Site(k) => g.sites[k].tab.as_deref(),
        _ => None,
    };
    if let Some(tab) = tab.filter(|t| t.title != t.site) {
        let (a, b) = cell(cols, rc, 3);
        let site = crate::i18n::ltr(&tab.site);
        winui::fit(ui, clip, a, base, &site, muted, b, (salt, "tab"));
    }
    look.name = crate::regional::list(&[&name, &what]);
}
