//! The Scheduler's Data plan page (beyond IDM, crate::network): cheap hours ("night bundle")
//! when big or chosen downloads run, a monthly and a daily cap, and what DDM downloaded this
//! month, by day and by site.

use super::*;

/// The page's draft: the plan, with its number boxes as typed.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PlanForm {
    pub(super) plan: crate::network::DataPlan,
    pub(super) month_gb: String,
    pub(super) month_day: String,
    pub(super) day_mb: String,
    pub(super) cheap_mb: String,
}

impl PlanForm {
    pub(super) fn of(plan: &crate::network::DataPlan) -> Self {
        PlanForm {
            plan: plan.clone(),
            month_gb: plan.month_gb.to_string(),
            month_day: plan.month_day.to_string(),
            day_mb: plan.day_mb.to_string(),
            cheap_mb: plan.cheap_mb.to_string(),
        }
    }

    /// The plan as it would be applied.
    pub(super) fn plan(&self) -> crate::network::DataPlan {
        let mut p = self.plan.clone();
        p.month_gb = self.month_gb.parse().unwrap_or(20).max(1);
        p.month_day = self.month_day.parse().unwrap_or(1).clamp(1, 28);
        p.day_mb = self.day_mb.parse().unwrap_or(2048).max(1);
        p.cheap_mb = self.cheap_mb.parse().unwrap_or(500).max(1);
        p
    }
}

// i18n: the Scheduler's page (and its checkbox) for the data plan: cheap hours and caps on what is downloaded
pub(super) const PLAN_LABEL: &str = crate::i18n::mark("Data plan");

impl Scheduler {
    pub(super) fn plan_page(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let at = |x: f32, y: f32| o + vec2(x, y);
        let f = &mut self.plan;
        winui::checkbox_light(ui, at(239.0, 33.0), &mut f.plan.on, PLAN_LABEL, true);
        let on = f.plan.on;
        let metered = winui::checkbox_light(
            ui,
            at(257.0, 53.0),
            &mut f.plan.metered_only,
            // i18n: Scheduler → Data plan: checkbox; the plan applies only while the connection is metered (a phone's data, a hotspot)
            "Only on metered connections",
            on && crate::network::CAN_TELL,
        );
        if !crate::network::CAN_TELL {
            let why =
                crate::i18n::t("Not on this system yet: DDM can't tell a metered connection here");
            metered.on_hover_text(why).on_disabled_hover_text(why);
        }
        winui::etched_h(&p, o.x + 239.0, o.y + 76.0, 388.0);

        // The captions share one column: the boxes after the longest in this language.
        let captions = [CHEAP, MONTH, DAY];
        let column = captions
            .iter()
            .map(|c| winui::checkbox_caption_end(&p, 239.0, c) + 8.0)
            .fold(345.0, f32::max)
            // Both time boxes and "to" fit before the page's edge (627).
            .min(400.0);

        // Cheap hours: from, to, and what waits for them.
        winui::checkbox_light_until(
            ui,
            at(239.0, 92.0),
            &mut f.plan.cheap_on,
            CHEAP,
            on,
            Some(o.x + column),
        );
        let cheap = on && f.plan.cheap_on;
        time_picker(
            ui,
            r(o, column, 86.0, 89.0, 24.0),
            &mut f.plan.cheap_from,
            cheap,
            "plan-from",
            &mut self.focus,
        );
        // i18n: Scheduler → Data plan: between the two times of the cheap hours (from … to …)
        let to = crate::i18n::t("to");
        winui::label(&p, o.x + column + 97.0, o.y + 103.0, to, cheap);
        let to_x = column + 97.0 + winui::text_width(&p, to).ceil() + 8.0;
        time_picker(
            ui,
            r(o, to_x, 86.0, 89.0, 24.0),
            &mut f.plan.cheap_to,
            cheap,
            "plan-to",
            &mut self.focus,
        );
        let big_x = winui::checkbox_caption_end(&p, 257.0, BIG) + 6.0;
        let big = winui::radio_light_until(
            ui,
            at(257.0, 122.0),
            f.plan.cheap_big,
            BIG,
            cheap,
            Some(o.x + big_x),
        );
        winui::number_field(
            ui,
            r(o, big_x, 117.0, 52.0, 21.0),
            &mut f.cheap_mb,
            1,
            999_999,
            cheap && f.plan.cheap_big,
            LIGHT_BG(),
        );
        winui::label(
            &p,
            o.x + big_x + 58.0,
            o.y + 131.0,
            crate::i18n::t("MB"),
            cheap && f.plan.cheap_big,
        );
        let chosen = winui::radio_light(
            ui,
            at(257.0, 144.0),
            !f.plan.cheap_big,
            // i18n: Scheduler → Data plan: what waits for the cheap hours: only the downloads chosen with right-click → Wait for cheap hours
            "Only the files I choose",
            cheap,
        );
        if big.clicked() && cheap {
            f.plan.cheap_big = true;
        }
        if chosen.clicked() && cheap {
            f.plan.cheap_big = false;
        }
        if let Some(i) = winui::radio_keys(ui, &[big, chosen]) {
            f.plan.cheap_big = i == 0;
        }
        winui::etched_h(&p, o.x + 239.0, o.y + 168.0, 388.0);

        // Caps.
        winui::checkbox_light_until(
            ui,
            at(239.0, 184.0),
            &mut f.plan.month_on,
            MONTH,
            on,
            Some(o.x + column),
        );
        let month = on && f.plan.month_on;
        winui::number_field(
            ui,
            r(o, column, 179.0, 52.0, 21.0),
            &mut f.month_gb,
            1,
            99_999,
            month,
            LIGHT_BG(),
        );
        // i18n: unit after a number box: gigabytes
        let gb = crate::i18n::t("GB");
        winui::label(&p, o.x + column + 58.0, o.y + 193.0, gb, month);
        // i18n: Scheduler → Data plan: before a number box, the day of the month the monthly cap starts again (a billing day)
        let from_day = crate::i18n::t("from day");
        let day_x = column + 58.0 + winui::text_width(&p, gb).ceil() + 14.0;
        winui::label(&p, o.x + day_x, o.y + 193.0, from_day, month);
        let day_box = day_x + winui::text_width(&p, from_day).ceil() + 6.0;
        winui::number_field(
            ui,
            r(o, day_box, 179.0, 34.0, 21.0),
            &mut f.month_day,
            1,
            28,
            month,
            LIGHT_BG(),
        );
        winui::checkbox_light_until(
            ui,
            at(239.0, 210.0),
            &mut f.plan.day_on,
            DAY,
            on,
            Some(o.x + column),
        );
        let day = on && f.plan.day_on;
        winui::number_field(
            ui,
            r(o, column, 205.0, 52.0, 21.0),
            &mut f.day_mb,
            1,
            999_999,
            day,
            LIGHT_BG(),
        );
        winui::label(
            &p,
            o.x + column + 58.0,
            o.y + 219.0,
            crate::i18n::t("MB"),
            day,
        );
        winui::checkbox_light(
            ui,
            at(239.0, 236.0),
            &mut f.plan.warn,
            // i18n: Scheduler → Data plan: checkbox; ask before a download whose size would pass a cap starts, and say when a cap is reached
            "Ask before a download would pass a cap",
            on && (f.plan.month_on || f.plan.day_on),
        );
        for s in [
            &mut f.month_gb,
            &mut f.day_mb,
            &mut f.cheap_mb,
            &mut f.month_day,
        ] {
            s.retain(|c| c.is_ascii_digit());
            s.truncate(6);
        }
        winui::etched_h(&p, o.x + 239.0, o.y + 260.0, 388.0);
        self.usage(ui, o);
    }

    /// What DDM downloaded: this month (against its cap) and today, the last 30 days as bars,
    /// the busiest sites.
    fn usage(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let s = crate::network::status();
        let ink = LIGHT_TEXT();
        let grey = LIGHT_DISABLED();
        let plan = self.plan.plan();
        // i18n: Scheduler → Data plan, what was downloaded: the label before this month's (or billing cycle's) total
        let month_label = crate::i18n::t("This month");
        // i18n: Scheduler → Data plan, what was downloaded: the label before today's total
        let today_label = crate::i18n::t("Today");
        let value_x = 239.0
            + winui::text_width(&p, month_label)
                .max(winui::text_width(&p, today_label))
                .ceil()
            + 12.0;
        text(&p, o.x + 239.0, o.y + 280.0, month_label, ink);
        let used = s.room.map_or(s.cycle, |r| r.month_used);
        let month_value = match plan.month_limit().filter(|_| plan.on) {
            Some(limit) => crate::i18n::fmt(
                // i18n: Scheduler → Data plan: this month's total against its cap, "12.4 GB of 20 GB"
                crate::i18n::t("{used} of {limit}"),
                &[
                    ("used", &crate::network::size(used)),
                    ("limit", &crate::network::size(limit)),
                ],
            ),
            None => crate::network::size(used),
        };
        text(&p, o.x + value_x, o.y + 280.0, &month_value, ink);
        if let Some(limit) = plan.month_limit().filter(|_| plan.on) {
            // After the value, in English pixels (`r` places it on the screen, mirrored in RTL).
            let x = value_x + winui::text_width(&p, &month_value).ceil() + 12.0;
            let w = (627.0 - x).max(40.0);
            winui::meter(
                &p,
                r(o, x, 271.0, w, 10.0),
                (used as f32 / limit.max(1) as f32).min(1.0),
            );
        }
        text(&p, o.x + 239.0, o.y + 298.0, today_label, ink);
        let today_used = s.room.map_or(s.today, |r| r.day_used);
        text(
            &p,
            o.x + value_x,
            o.y + 298.0,
            &crate::network::size(today_used),
            ink,
        );
        // The last 30 days, a bar each, today's at the right.
        let chart = r(o, 239.0, 308.0, 388.0, 34.0);
        let most = s.days.iter().copied().max().unwrap_or(0).max(1);
        let n = s.days.len().max(1) as f32;
        let bar_w = chart.width() / n;
        let accent = crate::theme::colors().accent;
        for (k, b) in s.days.iter().enumerate() {
            let h = (*b as f32 / most as f32 * chart.height()).max(if *b > 0 { 1.0 } else { 0.0 });
            // Today at the line's end: the right, or the left in a right-to-left language.
            let slot = if winui::rtl() {
                s.days.len() - 1 - k
            } else {
                k
            };
            let x = chart.left() + slot as f32 * bar_w;
            let bar = Rect::from_min_max(
                pos2(x + 1.0, chart.bottom() - h),
                pos2(x + bar_w - 1.0, chart.bottom()),
            );
            p.rect_filled(bar, 0.0, accent);
        }
        p.line_segment(
            [chart.left_bottom(), chart.right_bottom()],
            egui::Stroke::new(1.0, grey),
        );
        // The busiest sites this month.
        // i18n: Scheduler → Data plan: heading over the sites DDM downloaded the most from this month
        text(
            &p,
            o.x + 239.0,
            o.y + 362.0,
            crate::i18n::t("Busiest sites"),
            ink,
        );
        if s.sites.is_empty() {
            // i18n: Scheduler → Data plan, under Busiest sites: nothing downloaded this month yet
            text(
                &p,
                o.x + 257.0,
                o.y + 380.0,
                crate::i18n::t("Nothing yet"),
                grey,
            );
        }
        for (k, (site, bytes)) in s.sites.iter().take(4).enumerate() {
            let y = 380.0 + 16.0 * k as f32;
            let name = if site.is_empty() {
                // i18n: Scheduler → Data plan, Busiest sites: what torrents downloaded (from their peers, no site)
                crate::i18n::t("Torrents").to_owned()
            } else {
                crate::i18n::ltr(site)
            };
            let size = crate::network::size(*bytes);
            let size_w = winui::text_width(&p, &size).ceil();
            winui::fit(
                ui,
                &p,
                o.x + 257.0,
                o.y + y,
                &name,
                ink,
                o.x + 627.0 - size_w - 12.0,
                ("plan-site", k),
            );
            text(&p, o.x + 627.0 - size_w, o.y + y, &size, grey);
        }
    }
}

// i18n: Scheduler → Data plan: checkbox before the cheap hours' times (from … to …), when data costs less (a "night bundle")
const CHEAP: &str = crate::i18n::mark("Cheap hours");
// i18n: Scheduler → Data plan: checkbox before a number box (gigabytes): stop downloading when this much came this month
const MONTH: &str = crate::i18n::mark("Monthly cap");
// i18n: Scheduler → Data plan: checkbox before a number box (megabytes): stop downloading when this much came today
const DAY: &str = crate::i18n::mark("Daily cap");
// i18n: Scheduler → Data plan: radio button before a number box (megabytes): files bigger than this wait for the cheap hours
const BIG: &str = crate::i18n::mark("Files over");
