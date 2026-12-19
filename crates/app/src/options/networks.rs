//! Options → Connection → Internet connections...: the computer's networks and which of them
//! downloads use together (`crate::networks`), each with its speed limit, data limit, name and
//! colour, and what stands in the way. A copy of the settings, kept on OK.

use super::*;
use crate::networks::{self as nets, Every, Net, Several};

/// The window's size.
pub(super) const NETS_SIZE: [f32; 2] = [560.0, 452.0];
/// The list: rows of two lines.
const ROW: f32 = 36.0;
const ROWS: f32 = 4.0;

/// The window's copy of the settings, and the selected network's boxes as typed.
#[derive(Default)]
pub(super) struct NetsEdit {
    draft: Several,
    rows: winui::RowList,
    /// Whose boxes these are ("": none yet), and what that network is.
    of: String,
    kind: nets::Kind,
    system: String,
    called: String,
    limit: String,
    data: String,
    day: String,
}

impl NetsEdit {
    pub(super) fn from(s: &Settings) -> NetsEdit {
        NetsEdit {
            draft: s.several.clone(),
            ..NetsEdit::default()
        }
    }

    pub(super) fn save(mut self, s: &mut Settings) {
        self.read();
        // Nothing set for a network: nothing kept of it.
        self.draft.own.retain(|o| !o.plain());
        s.several = self.draft;
    }

    /// The typed boxes into the network they are of.
    fn read(&mut self) {
        if self.of.is_empty() {
            return;
        }
        let own = self.draft.of_mut(&self.of, self.kind, &self.system);
        own.called = self.called.trim().chars().take(40).collect();
        own.limit_kb = winui::number_in(&self.limit, 1, MAX_KB);
        own.data_mb = winui::number_in(&self.data, 1, MAX_MB);
        own.day = winui::number_in(&self.day, 1, 28) as u8;
    }

    /// The boxes of network `n`.
    fn select(&mut self, n: &Net) {
        if self.of == n.id {
            return;
        }
        self.read();
        let own = self.draft.of(&n.id).cloned().unwrap_or_default();
        self.of.clone_from(&n.id);
        self.kind = n.kind;
        self.system.clone_from(&n.system);
        self.called = own.called;
        self.limit = own.limit_kb.to_string();
        self.data = own.data_mb.to_string();
        self.day = own.day.to_string();
    }
}

const MAX_KB: u64 = 9_999_999;
const MAX_MB: u64 = 99_999_999;
/// Where the drop-down of a data limit's period ends.
const PERIOD_END: f32 = 408.0;

/// Where that drop-down begins: after the unit before it, which is a long word in some languages
/// (the Arabic for MB ran under the drop-down), with room left for the drop-down itself.
fn period_at(unit: f32) -> f32 {
    (278.0 + unit + 8.0).clamp(304.0, PERIOD_END - 70.0)
}

/// The window's contents; `adapter`: the one chosen in Options → Proxy / Socks ("" none).
pub(super) fn networks_dialog(
    ui: &mut Ui,
    o: Pos2,
    e: &mut NetsEdit,
    adapter: &str,
) -> Outcome<()> {
    let p = ui.painter().clone();
    let found = nets::found(Some(ui.ctx()));
    // What it sees and how much was used change while it is open.
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs(1));
    let used = nets::used();
    let today = crate::clock::now().date_naive();
    let plan = nets::plan(&e.draft, &found, adapter, today, |id, from| {
        nets::used_since(&used, id, from)
    });
    winui::checkbox_light_until(
        ui,
        o + vec2(16.0, 14.0),
        &mut e.draft.on,
        // i18n: Options → Connection → Internet connections: the switch of the whole feature: Wi-Fi, a cable and a phone bring one download together
        "Download over several internet connections at once",
        true,
        Some(o.x + 544.0),
    );
    let state = match &plan.off {
        Some(off) => nets::off_text(off),
        None => crate::i18n::fmt(
            // i18n: Options → Connection → Internet connections: how many of the list downloads go through now
            crate::i18n::t("In use now: {n} of {all}"),
            &[
                ("n", &crate::i18n::integer(plan.working() as u64)),
                ("all", &crate::i18n::integer(plan.nets.len() as u64)),
            ],
        ),
    };
    winui::fit(
        ui,
        &p,
        o.x + 32.0,
        o.y + 44.0,
        &state,
        LIGHT_DISABLED(),
        o.x + 544.0,
        "nets-state",
    );
    list(ui, o, e, &plan);
    let y = 56.0 + ROWS * ROW + 4.0;
    let selected = e.rows.selected.and_then(|i| plan.nets.get(i));
    match selected {
        Some(n) => one(ui, o, y + 14.0, e, n),
        None => {
            let why = if found.read {
                // i18n: Options → Connection → Internet connections: the computer has no network adapter connected
                crate::i18n::t("No internet connection was found.")
            } else {
                // i18n: Options → Connection → Internet connections: the list of networks is being read
                crate::i18n::t("Looking for internet connections...")
            };
            winui::text(&p, o.x + 24.0, o.y + 80.0, why, LIGHT_DISABLED());
        }
    }
    // What is worth knowing: as many lines as there is room for, the rest on hover.
    let hints: Vec<String> = plan.hints.iter().map(nets::hint_text).collect();
    let mut at = y + 130.0;
    const END: f32 = 410.0;
    for (i, hint) in hints.iter().enumerate() {
        let lines = winui::wrap_lines(&p, hint, 512.0);
        if at + 14.0 * (lines.len() as f32 - 1.0) > END {
            let rest = winui::text(&p, o.x + 32.0, o.y + at.min(END), "...", LIGHT_TEXT());
            winui::full_on_hover(ui, rest.expand(4.0), "nets-more", &hints[i..].join("\n\n"));
            break;
        }
        winui::text(&p, o.x + 18.0, o.y + at, "\u{2022}", LIGHT_TEXT());
        winui::paragraph(
            &p,
            o.x + 32.0,
            o.y + at,
            hint,
            LIGHT_TEXT(),
            o.x + 544.0,
            14.0,
        );
        at += 14.0 * lines.len() as f32 + 5.0;
    }
    ok_cancel(ui, o, 390.0, NETS_SIZE[1] - 32.0, true)
}

/// The networks: ticked or not, their colour, name, kind, address, state and data.
fn list(ui: &mut Ui, o: Pos2, e: &mut NetsEdit, plan: &nets::Plan) {
    // i18n: Options → Connection: name of the list of the computer's networks, for screen readers
    e.rows.name = crate::i18n::t("Internet connections");
    let n = plan.nets.len();
    if e.rows.selected.is_none_or(|i| i >= n) {
        // The one whose boxes are shown, wherever it is in the list now.
        let same = plan.nets.iter().position(|x| x.id == e.of);
        e.rows.selected = same.or((n > 0).then_some(0));
    }
    let mut ticked = None;
    let dark = crate::theme::dark();
    let quiet = winui::MUTED();
    let ev = winui::row_list(
        ui,
        "nets",
        r(o, 16.0, 56.0, 528.0, ROWS * ROW + 4.0),
        n,
        ROW,
        &mut e.rows,
        |ui, clip, i, row, look| {
            let net = &plan.nets[i];
            let (left, top) = (row.left(), row.top());
            let mut on = net.on;
            if winui::row_check(
                ui,
                clip,
                pos2(left + 6.0, top + 11.0),
                &mut on,
                &net.name,
                ("net", &net.id),
            ) {
                ticked = Some(i);
            }
            let colour = nets::colour(net.colour, dark);
            let dot = Rect::from_min_size(pos2(left + 27.0, top + 12.0), vec2(11.0, 11.0));
            clip.rect_filled(winui::rect(dot), 3.0, colour);
            let state = nets::reach_text(net);
            let data = data_text(net);
            let side = row.right() - 8.0;
            let middle = left + 290.0;
            let dim = if look.ink == winui::TEXT() {
                quiet
            } else {
                look.ink
            };
            winui::fit(
                ui,
                clip,
                left + 46.0,
                top + 15.0,
                &net.name,
                look.ink,
                middle - 8.0,
                ("net-name", i),
            );
            let about = about(net);
            winui::fit(
                ui,
                clip,
                left + 46.0,
                top + 29.0,
                &about,
                dim,
                middle - 8.0,
                ("net-about", i),
            );
            winui::fit(
                ui,
                clip,
                middle,
                top + 15.0,
                &state,
                look.ink,
                side,
                ("net-state", i),
            );
            winui::fit(
                ui,
                clip,
                middle,
                top + 29.0,
                &data,
                dim,
                side,
                ("net-data", i),
            );
            look.name = [net.name.as_str(), &about, &state, &data].join(", ");
        },
    );
    if let Some(i) = ticked.or(ev.space) {
        let net = &plan.nets[i];
        let own = e.draft.of_mut(&net.id, net.kind, &net.system);
        own.on = Some(!net.on);
        e.rows.selected = Some(i);
    }
    if let Some(net) = e.rows.selected.and_then(|i| plan.nets.get(i)) {
        e.select(net);
    }
}

/// "Cable, 192.168.1.20, main connection".
fn about(n: &Net) -> String {
    let kind = nets::kind_name(n.kind);
    let mut parts = Vec::new();
    // Not twice what its name says.
    if !n.name.to_lowercase().contains(&kind.to_lowercase()) {
        parts.push(kind.to_owned());
    }
    if n.called {
        parts.push(n.system.clone());
    }
    if let Some(ip) = n.address {
        parts.push(ip.to_string());
    }
    if n.main {
        // i18n: Options → Connection → Internet connections: beside the network the computer uses for everything else
        parts.push(crate::i18n::t("main connection").to_owned());
    }
    if n.metered {
        // i18n: beside a network whose data is counted or paid for (a phone's, a hotspot's)
        parts.push(crate::i18n::t("metered").to_owned());
    }
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    crate::regional::list(&parts)
}

/// "1.2 GB of 5 GB used, again from 1/1".
fn data_text(n: &Net) -> String {
    match n.allowance {
        Some(most) => crate::i18n::fmt(
            // i18n: Options → Connection → Internet connections: a network's data limit: {used} 1.2 GB, {most} 5 GB, {date} the day it counts from zero again
            crate::i18n::t("{used} of {most}, again from {date}"),
            &[
                ("used", &crate::model::size(n.used)),
                ("most", &crate::model::size(most)),
                ("date", &crate::regional::month_day(n.again)),
            ],
        ),
        None if n.used > 0 => crate::i18n::fmt(
            // i18n: Options → Connection → Internet connections: the bytes DDM downloaded over a network this month
            crate::i18n::t("{used} this month"),
            &[("used", &crate::model::size(n.used))],
        ),
        None => String::new(),
    }
}

/// The selected network's own settings, from `y` down.
fn one(ui: &mut Ui, o: Pos2, y: f32, e: &mut NetsEdit, n: &Net) {
    let p = ui.painter().clone();
    group(ui, o, 16.0, y, 528.0, 98.0, &n.name);
    // Its name and colour.
    winui::label_before(
        ui,
        &p,
        o.x + 28.0,
        o.y + y + 27.0,
        // i18n: Options → Connection → Internet connections: label before the box with the user's own name for a network
        crate::i18n::t("Name:"),
        LIGHT_TEXT(),
        o.x + 92.0,
        o.x + 22.0,
    );
    winui::edit_light(
        ui,
        r(o, 92.0, y + 13.0, 180.0, 21.0),
        &mut e.called,
        true,
        false,
    );
    if e.called.is_empty() {
        winui::fit(
            ui,
            &p,
            o.x + 98.0,
            o.y + y + 27.0,
            &n.system,
            LIGHT_DISABLED(),
            o.x + 268.0,
            "nets-system",
        );
    }
    winui::label_before(
        ui,
        &p,
        o.x + 296.0,
        o.y + y + 27.0,
        // i18n: Options → Connection → Internet connections: label before the colours a network can have in the progress window
        crate::i18n::t("Colour:"),
        LIGHT_TEXT(),
        o.x + 352.0,
        o.x + 280.0,
    );
    let dark = crate::theme::dark();
    for c in 0..nets::COLOURS {
        let at = r(o, 352.0 + 22.0 * f32::from(c), y + 15.0, 17.0, 17.0);
        let resp = ui.interact(at, ui.scope_id().with(("net-colour", c)), Sense::click());
        let resp = winui::enter_is_not_a_click(ui, resp);
        let on = n.colour == c;
        let name = crate::i18n::fmt(
            // i18n: name of one of a network's eight colours, for screen readers
            crate::i18n::t("Colour {n}"),
            &[("n", &crate::i18n::integer(u64::from(c) + 1))],
        );
        winui::expose(&resp, egui::Role::RadioButton, &name, true, Some(on));
        p.rect_filled(at.shrink(2.0), 3.0, nets::colour(c, dark));
        if on {
            let line = egui::Stroke::new(1.5, LIGHT_TEXT());
            p.rect_stroke(at, 4.0, line, egui::StrokeKind::Inside);
        }
        winui::show_focus(ui, &resp, at.expand(2.0));
        if resp.clicked() {
            e.draft.of_mut(&n.id, n.kind, &n.system).colour = Some(c);
        }
    }
    let mut own = e.draft.of(&n.id).cloned().unwrap_or_default();
    let before = own.clone();
    // "Limit its speed to [1024] KBytes/sec".
    winui::checkbox_light_until(
        ui,
        o + vec2(28.0, y + 45.0),
        &mut own.limit_on,
        // i18n: Options → Connection → Internet connections: checkbox before a number box (KB/s): the most one network downloads at
        "Limit its speed to",
        true,
        Some(o.x + 208.0),
    );
    winui::number_field(
        ui,
        r(o, 212.0, y + 41.0, 60.0, 21.0),
        &mut e.limit,
        1,
        MAX_KB,
        own.limit_on,
        LIGHT_PAGE(),
    );
    winui::label(
        &p,
        o.x + 278.0,
        o.y + y + 55.0,
        // i18n: unit after a number box: kilobytes per second
        crate::i18n::t("KBytes/sec"),
        own.limit_on,
    );
    // "Use at most [5120] MB [a month] from day [1]".
    winui::checkbox_light_until(
        ui,
        o + vec2(28.0, y + 71.0),
        &mut own.data_on,
        // i18n: Options → Connection → Internet connections: checkbox before a number box (megabytes) and a period ("a month"): the most data DDM downloads over one network
        "Use at most",
        true,
        Some(o.x + 208.0),
    );
    winui::number_field(
        ui,
        r(o, 212.0, y + 67.0, 60.0, 21.0),
        &mut e.data,
        1,
        MAX_MB,
        own.data_on,
        LIGHT_PAGE(),
    );
    let unit = crate::i18n::t("MB");
    winui::label(&p, o.x + 278.0, o.y + y + 81.0, unit, own.data_on);
    const PERIODS: [Every; 3] = [Every::Day, Every::Week, Every::Month];
    let names = PERIODS.map(nets::every_text);
    let at = PERIODS.iter().position(|x| *x == own.every).unwrap_or(2);
    let x = period_at(winui::text_width(&p, unit));
    if let Some(i) = winui::combo_light(
        ui,
        r(o, x, y + 67.0, PERIOD_END - x, 21.0),
        &names,
        at,
        own.data_on,
        "nets-every",
    ) {
        own.every = PERIODS[i];
    }
    if own.every == Every::Month {
        winui::label_before(
            ui,
            &p,
            o.x + 420.0,
            o.y + y + 81.0,
            // i18n: Options → Connection → Internet connections: before a box with the day of the month (1 to 28) a monthly data limit starts again
            crate::i18n::t("from day"),
            if own.data_on {
                LIGHT_TEXT()
            } else {
                LIGHT_DISABLED()
            },
            o.x + 486.0,
            o.x + 412.0,
        );
        winui::spin_box(
            ui,
            r(o, 486.0, y + 67.0, 48.0, 21.0),
            &mut e.day,
            1,
            28,
            own.data_on,
            "nets-day",
        );
    }
    if own != before {
        let to = e.draft.of_mut(&n.id, n.kind, &n.system);
        (to.limit_on, to.data_on, to.every) = (own.limit_on, own.data_on, own.every);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_unit_moves_the_period_and_never_squeezes_it_away() {
        assert_eq!(period_at(16.0), 304.0);
        assert_eq!(period_at(50.0), 336.0);
        assert_eq!(period_at(400.0), PERIOD_END - 70.0);
    }
}
