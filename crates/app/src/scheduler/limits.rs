//! The Scheduler's Download limits page (IDM's): at most so many MBytes in any so many hours.

use super::*;

impl Scheduler {
    pub(super) fn limits_page(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let l = &mut self.limits;
        winui::checkbox_light(ui, o + vec2(239.0, 33.0), &mut l.on, LIMITS_LABEL, true);
        let c = if l.on { LIGHT_TEXT() } else { LIGHT_DISABLED() };
        // The labels end where `text_right(380)` ended them: at 381.
        let line = |y: f32, baseline: f32, gap: f32| winui::SentenceLine {
            lead: winui::Lead::Right(o.x + 381.0),
            lead_baseline: o.y + baseline,
            boxes: o + vec2(387.0, y),
            gap,
            baseline: o.y + baseline,
        };
        let boxes = winui::sentence(
            ui,
            &p,
            crate::i18n::t(crate::quota::LIMITS_SENTENCE),
            &[line(64.0, 77.0, 8.0), line(95.0, 108.0, 11.0)],
            &[("mb", vec2(36.0, 20.0)), ("hours", vec2(36.0, 20.0))],
            |p, x, baseline, s| {
                text(p, x, baseline, s, c);
            },
        );
        winui::number_field(
            ui,
            boxes[0],
            &mut self.limits_mb,
            1,
            999_999,
            l.on,
            LIGHT_BG(),
        );
        winui::number_field(
            ui,
            boxes[1],
            &mut self.limits_hours,
            1,
            999,
            l.on,
            LIGHT_BG(),
        );
        winui::checkbox_light(
            ui,
            o + vec2(239.0, 127.0),
            &mut l.warn,
            // i18n: Scheduler → Download limits: checkbox; a message says so when the limit stops the downloads, and when they go on
            "Warn me before downloads are stopped",
            l.on,
        );
        self.limits_mb.retain(|c| c.is_ascii_digit());
        self.limits_mb.truncate(6);
        self.limits_hours.retain(|c| c.is_ascii_digit());
        self.limits_hours.truncate(3);
    }
}
