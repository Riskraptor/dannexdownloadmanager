//! The notes drawn in a box that scrolls and copies its text.

use egui::{Color32, Rect, Ui, pos2};

use super::layout::{CODE_PAD, LINE, lay_out};
use super::{Block, Style, to_plain};
use crate::winui;

/// The font a style is drawn in, and whether it is drawn twice a pixel apart (bold without a bold
/// face, as the download list's names are).
fn font_of(style: Style) -> (egui::FontId, bool) {
    let body = winui::tahoma();
    match style {
        // The bold face at the text's own size (winui::tahoma_bold is a title's, larger).
        Style::Bold if winui::bold_face() => (
            egui::FontId::new(body.size, winui::tahoma_bold().family),
            false,
        ),
        Style::Bold => (body, true),
        Style::Plain | Style::Code => (body, false),
    }
}

/// A run's width in its style.
fn width_of(p: &egui::Painter, text: &str, style: Style) -> f32 {
    let (font, twice) = font_of(style);
    let w = winui::text_width_font(p, font, text);
    match style {
        Style::Code => w + 2.0 * CODE_PAD,
        _ if twice => w + 1.0,
        _ => w,
    }
}

/// Notes in `area` (English coordinates; its frame drawn by the caller), read left to right in
/// every language as data: scrolled by the wheel or a trackpad over it, its scroll bar when they
/// are longer than the box, and with `keys` the window's Up, Down, Page Up, Page Down, Home and
/// End; their text copied from its right-click menu. Where it is scrolled to is kept under `id`.
pub fn view(ui: &mut Ui, id: egui::Id, area: Rect, blocks: &[Block], ink: Color32, keys: bool) {
    use crate::scrollbar;
    const PAD: f32 = 7.0;
    let p = ui.painter().clone();
    let measure = |t: &str, s: Style| width_of(&p, t, s);
    let inner_h = area.height() - 6.0;
    let mut text_right = area.right() - PAD;
    let mut laid = lay_out(blocks, text_right - (area.left() + PAD), &measure);
    let bar = laid.height > inner_h;
    if bar {
        text_right = area.right() - 1.0 - scrollbar::THICK - 4.0;
        laid = lay_out(blocks, text_right - (area.left() + PAD), &measure);
    }
    let total = laid.height;
    let max_top = (total - inner_h).max(0.0);
    let mut top: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
    let resp = ui.interact(winui::rect(area), id.with("area"), winui::pointer_only());
    if resp.hovered() {
        top += winui::wheel_rows(ui, LINE, (inner_h / LINE).floor().max(1.0)) * LINE;
    }
    let plain = to_plain(blocks);
    winui::copy_menu(&resp, &plain);
    // What a screen reader reads of the box: the notes as text.
    ui.ctx().accesskit_node_builder(resp.id, |node| {
        node.set_role(egui::accesskit::Role::Document);
        node.set_value(plain.clone());
    });
    if keys {
        let page = (inner_h - LINE).max(LINE);
        ui.input(|i| {
            for (key, by) in [
                (egui::Key::ArrowUp, -LINE),
                (egui::Key::ArrowDown, LINE),
                (egui::Key::PageUp, -page),
                (egui::Key::PageDown, page),
                (egui::Key::Home, -total),
                (egui::Key::End, total),
            ] {
                if i.key_pressed(key) {
                    top += by;
                }
            }
        });
    }
    top = top.clamp(0.0, max_top);
    if ui
        .data(|d| d.get_temp::<f32>(id))
        .is_some_and(|was| was != top)
    {
        ui.ctx().request_repaint();
    }
    let clip = p.with_clip_rect(winui::rect(area.shrink(2.0)));
    // Data keeps its direction: from the room's left edge on screen, in an RTL window too.
    let left = winui::data_left(area.left() + PAD, text_right);
    let ppp = ui.ctx().pixels_per_point();
    let scrolled = (top * ppp).round() / ppp;
    let y0 = area.top() + 3.0 - scrolled;
    let shown = |baseline: f32| baseline > area.top() - LINE && baseline < area.bottom() + LINE;
    let shade = ink.gamma_multiply(0.12);
    for run in &laid.runs {
        let baseline = y0 + run.baseline;
        if !shown(baseline) {
            continue;
        }
        let x = left + run.x;
        let (font, twice) = font_of(run.style);
        if run.style == Style::Code {
            clip.rect_filled(
                Rect::from_min_max(pos2(x, baseline - 11.0), pos2(x + run.w, baseline + 3.0)),
                2.0,
                shade,
            );
            winui::data_run(&clip, font, x + CODE_PAD, baseline, &run.text, ink);
            continue;
        }
        winui::data_run(&clip, font.clone(), x, baseline, &run.text, ink);
        if twice {
            winui::data_run(&clip, font, x + 1.0, baseline, &run.text, ink);
        }
    }
    for mark in &laid.marks {
        let baseline = y0 + mark.baseline;
        if !shown(baseline) {
            continue;
        }
        match mark.number {
            Some(n) => {
                winui::data_run(
                    &clip,
                    winui::tahoma(),
                    left + mark.x,
                    baseline,
                    &format!("{n}."),
                    ink,
                );
            }
            None => {
                clip.circle_filled(pos2(left + mark.x + 4.0, baseline - 3.5), 2.0, ink);
            }
        }
    }
    if bar {
        let track = winui::rect(Rect::from_min_max(
            pos2(area.right() - 1.0 - scrollbar::THICK, area.top() + 1.0),
            pos2(area.right() - 1.0, area.bottom() - 1.0),
        ));
        if scrollbar::bar(
            ui,
            id.with("bar"),
            track,
            true,
            total,
            inner_h,
            LINE,
            &mut top,
        ) {
            ui.ctx().request_repaint();
        }
    }
    ui.data_mut(|d| d.insert_temp(id, top));
}
