//! A download in the small window: its icon and name, its bar, how far and how fast it is, and the
//! one button that fits how it stands.

use egui::{Pos2, pos2};

use super::{Event, ROW, State};
use crate::model::{self, Item};
use crate::winui::{self, r};

/// One download as it is drawn.
pub struct Row {
    id: u64,
    state: State,
    name: String,
    fraction: f32,
    /// How far and how fast ("45%, 4.2 MB/s"), or how it ended.
    said: String,
    /// The time left, as far as known.
    left: String,
    /// How much of how much, on hover.
    much: String,
}

impl Row {
    pub fn of(i: &Item, state: State) -> Row {
        let done = model::size(i.downloaded);
        let much = match i.size.filter(|s| *s > 0) {
            Some(all) => crate::i18n::fmt(
                crate::i18n::t("{done} of {size}"),
                &[("done", &done), ("size", &model::size(all))],
            ),
            None => done.clone(),
        };
        let far = match i.fraction() {
            Some(f) => crate::i18n::percent(f, 0),
            None => done,
        };
        let (said, left) = match state {
            State::Running => (
                format!("{far}, {}", model::rate_short(i.rate())),
                i.time_left(),
            ),
            State::Paused => (
                format!("{far}, {}", crate::i18n::t("Paused")),
                String::new(),
            ),
            State::Done => (crate::i18n::t("Complete").to_owned(), String::new()),
            State::Failed => (crate::i18n::t("Error").to_owned(), String::new()),
        };
        let fraction = match state {
            State::Done => 1.0,
            _ => i.fraction().unwrap_or(0.0) as f32,
        };
        Row {
            id: i.id,
            state,
            name: i.file_name.clone(),
            fraction,
            said,
            left,
            much,
        }
    }

    /// Draw it from `y` down in a window `w` wide. A double click opens its progress window.
    pub fn draw(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        o: Pos2,
        y: f32,
        w: f32,
        events: &mut Vec<Event>,
    ) {
        let name = crate::i18n::isolate(&self.name);
        let whole = ui
            .interact(
                r(o, 1.0, y, w - 40.0, ROW - 1.0),
                ui.scope_id().with(("small-row", self.id)),
                winui::pointer_only(),
            )
            .on_hover_text(format!("{name}\n{}", self.much));
        if whole.double_clicked() {
            events.push(Event::Open(self.id));
        }
        crate::fileicons::paint_at(
            ui,
            p,
            crate::fileicons::Kind::File(&self.name),
            pos2(o.x + 12.0, o.y + y + 4.0),
            16.0,
        );
        let (x, right) = (34.0, w - 44.0);
        let name = winui::ellipsize(p, &winui::tahoma(), &name, right - x);
        winui::text(p, o.x + x, o.y + y + 16.0, &name, winui::TEXT());
        winui::meter(p, r(o, x, y + 22.0, right - x, 6.0), self.fraction);
        let ink = match self.state {
            State::Failed => winui::ERROR(),
            State::Done => winui::SUCCESS(),
            _ => winui::MUTED(),
        };
        let line = o.y + y + 40.0;
        let said = winui::text(p, o.x + x, line, &self.said, ink);
        if !self.left.is_empty() {
            // In English coordinates: where `said` ends, whichever way it runs on the screen.
            let near = o.x + x + said.width() + 10.0;
            winui::text_right_within(p, o.x + right, line, &self.left, ink, near);
        }
        let (tip, event) = match self.state {
            State::Running => (crate::i18n::mark("Pause"), Event::Pause(self.id)),
            State::Done => (crate::i18n::mark("Open"), Event::Open(self.id)),
            _ => (crate::i18n::mark("Resume"), Event::Resume(self.id)),
        };
        let rc = r(o, w - 36.0, y + 10.0, 26.0, 26.0);
        let button = winui::flat_button(ui, rc, ("small-do", self.id), tip, None);
        let glyph = match self.state {
            State::Running => winui::pause_glyph,
            State::Done => winui::open_glyph,
            _ => winui::play_glyph,
        };
        glyph(p, rc.center(), winui::TEXT());
        if button.clicked() {
            events.push(event);
        }
        winui::etched_h(p, o.x + 1.0, o.y + y + ROW - 2.0, w - 2.0);
    }
}
