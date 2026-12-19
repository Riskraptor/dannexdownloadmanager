//! Options → Regional (ours): how dates, times and speeds are written, and the languages
//! subtitles are wanted in.

use super::*;

impl OptionsDialog {
    /// Regional (ours): how dates and times are written in the list and the Scheduler, as the
    /// system's region writes them or the user's own way.
    pub(super) fn regional(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        header(ui, o, Icon::PageRegional, "Dates and times");
        let reg = &mut self.s.regional;
        group(ui, o, 16.0, 92.0, 392.0, 250.0, "Write dates and times");
        let system = winui::radio_light(
            ui,
            o + vec2(30.0, 112.0),
            !reg.custom,
            // i18n: Options → Regional: dates and times written the way of DDM's language (the system's region's own way when that is in the same language)
            "As the language and the system's region write them",
            true,
        );
        let own = winui::radio_light(ui, o + vec2(30.0, 140.0), reg.custom, "My own way:", true);
        match winui::radio_keys(ui, &[system.clone(), own.clone()]) {
            Some(i) => reg.custom = i == 1,
            None if system.clicked() => reg.custom = false,
            None if own.clicked() => reg.custom = true,
            None => {}
        }
        let on = reg.custom;
        // Each choice: its label right-aligned before its box.
        let row = |ui: &mut Ui, y: f32, label: &str, items: &[&str], at: usize, id: &str| {
            let label = crate::i18n::t(label);
            let color = if on { LIGHT_TEXT() } else { LIGHT_DISABLED() };
            let (rect, cut) =
                winui::text_right_within(&p, o.x + 186.0, o.y + y + 15.0, label, color, o.x + 48.0);
            if cut {
                winui::full_on_hover(ui, rect, ("regional-label", y as i32), label);
            }
            winui::combo_light(ui, r(o, 192.0, y, 200.0, 21.0), items, at, on, id)
        };
        let orders = [
            // i18n: a date's order: day first (30/10/2026)
            crate::i18n::mark("Day, month, year"),
            // i18n: a date's order: month first (10/30/2026)
            crate::i18n::mark("Month, day, year"),
            // i18n: a date's order: year first (2026-10-30)
            crate::i18n::mark("Year, month, day"),
        ];
        let order_at = match reg.order {
            DateOrder::Dmy => 0,
            DateOrder::Mdy => 1,
            DateOrder::Ymd => 2,
        };
        // i18n: label before the choice of a date's order
        if let Some(i) = row(
            ui,
            168.0,
            crate::i18n::mark("Date order:"),
            &orders,
            order_at,
            "regional-order",
        ) {
            reg.order = [DateOrder::Dmy, DateOrder::Mdy, DateOrder::Ymd][i];
        }
        let clocks = [
            // i18n: a 12-hour clock, with an example
            crate::i18n::mark("12-hour (9:41 PM)"),
            // i18n: a 24-hour clock, with an example
            crate::i18n::mark("24-hour (21:41)"),
        ];
        // i18n: label before the choice of a 12- or 24-hour clock
        if let Some(i) = row(
            ui,
            198.0,
            crate::i18n::mark("Clock:"),
            &clocks,
            reg.clock24 as usize,
            "regional-clock",
        ) {
            reg.clock24 = i == 1;
        }
        let days = [
            crate::i18n::mark("Sunday"),
            crate::i18n::mark("Monday"),
            crate::i18n::mark("Saturday"),
        ];
        let day_at = match reg.week_start {
            1 => 1,
            6 => 2,
            _ => 0,
        };
        // i18n: label before the choice of the week's first day (in the Scheduler's calendar)
        if let Some(i) = row(
            ui,
            228.0,
            crate::i18n::mark("First day of the week:"),
            &days,
            day_at,
            "regional-week",
        ) {
            reg.week_start = [0, 1, 6][i];
        }
        // What it looks like, now.
        let now = crate::clock::now().naive_local();
        let sample = crate::regional::sample(reg, now);
        // i18n: label before an example date and time written the chosen way
        let label = crate::i18n::t("Example:");
        text(&p, o.x + 48.0, o.y + 290.0, label, LIGHT_TEXT());
        let lw = winui::text_width(&p, label);
        winui::text_in_window(
            ui,
            &p,
            o.x + 48.0 + lw + 8.0,
            o.y + 290.0,
            &crate::i18n::ltr(&sample),
            LIGHT_TEXT(),
        );
        // i18n: a note under the date and time choices
        winui::text_in_window(
            ui,
            &p,
            o.x + 30.0,
            o.y + 320.0,
            crate::i18n::t("Used by the list of downloads and the Scheduler."),
            LIGHT_DISABLED(),
        );
        self.subtitle_languages(ui, o);
        // Speeds: what internet plans are sold in, or what files are counted in.
        // i18n: Options → Regional: label before the unit speeds are written in
        let label = crate::i18n::t("Show speeds in:");
        let (rect, cut) = winui::text_right_within(
            &p,
            o.x + 186.0,
            o.y + 479.0,
            label,
            LIGHT_TEXT(),
            o.x + 16.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, "regional-speeds-label", label);
        }
        let units = [
            // i18n: Options → Regional: speeds in bytes a second; keep the units in brackets as DDM writes them elsewhere
            crate::i18n::mark("Bytes (KB/sec, MB/sec)"),
            // i18n: Options → Regional: speeds in bits a second, as internet plans name theirs
            crate::i18n::mark("Bits (kbit/s, Mbit/s)"),
        ];
        let place = r(o, 192.0, 464.0, 200.0, 21.0);
        let at = usize::from(self.s.regional.speed_bits);
        if let Some(i) = winui::combo_light(ui, place, &units, at, true, "regional-speeds") {
            self.s.regional.speed_bits = i == 1;
        }
    }

    /// Preferred subtitle languages: ticked already for each video, whole playlist and
    /// subscription (`settings.preferred_subs`).
    fn subtitle_languages(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        // i18n: Options → Regional: group box title: the languages subtitles are downloaded in, with videos from web pages
        group(ui, o, 16.0, 354.0, 392.0, 100.0, "Subtitles with videos");
        // i18n: Options → Regional → Subtitles with videos: label before the list of languages (several can be ticked)
        let label = crate::i18n::t("Preferred languages:");
        let (rect, cut) = winui::text_right_within(
            &p,
            o.x + 186.0,
            o.y + 387.0,
            label,
            LIGHT_TEXT(),
            o.x + 30.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, "preferred-subs-label", label);
        }
        let rc = r(o, 192.0, 372.0, 200.0, 21.0);
        if self.preferred_subs.show(ui, rc, true, "opt-preferred-subs") {
            self.keep_preferred_subs();
        }
        let any = self.preferred_subs.any();
        let mut embed = self.s.preferred_subs.embed && any;
        if winui::checkbox_light_until(
            ui,
            o + vec2(30.0, 402.0),
            &mut embed,
            "Put them into the video",
            any,
            Some(o.x + 402.0),
        )
        .clicked()
        {
            self.s.preferred_subs.embed = embed;
        }
        winui::paragraph(
            &p,
            o.x + 30.0,
            o.y + 434.0,
            // i18n: Options → Regional → Subtitles with videos: a note under the languages
            crate::i18n::t(
                "Ticked already for each video, playlist and subscription; change them there at any time.",
            ),
            LIGHT_DISABLED(),
            o.x + 400.0,
            13.0,
        );
    }

    /// The drop-down's languages into the settings the dialog edits.
    pub(super) fn keep_preferred_subs(&mut self) {
        let embed = self.s.preferred_subs.embed;
        self.s.preferred_subs = mdm_tools::video::Subs {
            // Kept while no language is ticked: the box is as it was for the next one.
            embed,
            ..self.preferred_subs.subs(embed)
        };
    }
}
