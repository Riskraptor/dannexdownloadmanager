//! The Networks tab (beyond IDM): the internet connections a download goes over at once, what
//! each brings, and a tick to take one out or bring it in while it runs. And their colours on
//! the segment map and the speed graph.

use super::*;
use crate::networks::{self as nets, Share, Shown};

/// A row: its name and state, its speed and share.
const ROW: f32 = 32.0;

impl Progress {
    /// The Networks tab is there: the download goes over several networks, or may.
    pub(super) fn has_networks(&self) -> bool {
        self.nets.as_ref().is_some_and(|n| n.list.len() > 1)
    }

    pub(super) fn networks_page(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let Some(shown) = self.nets.clone() else {
            return;
        };
        let line = summary(&shown);
        winui::fit(
            ui,
            &p,
            o.x + 33.0,
            o.y + 50.0,
            &line,
            winui::TEXT(),
            o.x + PAGE_TEXT_RIGHT,
            ("nets-line", self.id),
        );
        // i18n: progress window's Networks tab: name of the list of internet connections, for screen readers
        self.net_rows.name = crate::i18n::t("Networks");
        let mut switched = None;
        let dark = crate::theme::dark();
        let on_now = shown.list.iter().filter(|s| s.on).count();
        let ev = winui::row_list(
            ui,
            ("progress-nets", self.id),
            r(o, 33.0, 58.0, 482.0, 4.0 * ROW + 4.0),
            shown.list.len(),
            ROW,
            &mut self.net_rows,
            |ui, clip, i, row, look| {
                let s = &shown.list[i];
                let (left, top) = (row.left(), row.top());
                let mut on = s.on;
                if winui::row_check(
                    ui,
                    clip,
                    pos2(left + 6.0, top + 9.0),
                    &mut on,
                    &s.name,
                    ("net", self.id, &s.id),
                ) {
                    switched = Some(i);
                }
                let dot =
                    egui::Rect::from_min_size(pos2(left + 27.0, top + 10.0), vec2(11.0, 11.0));
                clip.rect_filled(winui::rect(dot), 3.0, nets::colour(s.colour, dark));
                let (state, speed, came) = words(s);
                let dim = if look.ink == winui::TEXT() {
                    winui::MUTED()
                } else {
                    look.ink
                };
                let (middle, side) = (left + 300.0, row.right() - 8.0);
                let put = |x: f32, y: f32, text: &str, ink: Color32, end: f32, k: u8| {
                    winui::fit(ui, clip, x, top + y, text, ink, end, ("net", i, k));
                };
                put(left + 46.0, 13.0, &s.name, look.ink, middle - 8.0, 0);
                put(left + 46.0, 26.0, &state, dim, middle - 8.0, 1);
                put(middle, 13.0, &speed, look.ink, side, 2);
                put(middle, 26.0, &came, dim, side, 3);
                look.name = [s.name.as_str(), &state, &speed, &came].join(", ");
            },
        );
        if let Some(s) = switched.or(ev.space).and_then(|i| shown.list.get(i)) {
            // The last one stays in.
            if !s.on || on_now > 1 {
                self.pending_net = Some((s.id.clone(), !s.on));
            }
        }
    }
}

/// What they add up to, in a line.
fn summary(shown: &Shown) -> String {
    match shown.gain() {
        // Measured over a few seconds without one of them, which says more than their sum.
        _ if shown.no_gain => {
            // i18n: progress window's Networks tab: measured while downloading
            crate::i18n::t(
                "Together they are no faster than one of them: they share a line, or the server is the limit.",
            )
            .to_owned()
        }
        Some((n, times)) => gain_text(n, times),
        None => {
            // i18n: progress window's Networks tab, over the list of the computer's internet connections
            crate::i18n::t("The internet connections this download goes over:").to_owned()
        }
    }
}

/// "1.8x with 2 networks".
pub(super) fn gain_text(n: usize, times: f64) -> String {
    crate::i18n::fmt(
        &crate::i18n::tn(
            n as u64,
            // i18n: progress window: {x} is how many times as fast several internet connections are together as the fastest of them, like 1.8
            "{x}x with {n} network",
            "{x}x with {n} networks",
        ),
        &[("x", &crate::i18n::decimal(times, 1))],
    )
}

/// A network's state, its speed (with its limit) and what it brought.
fn words(s: &Share) -> (String, String, String) {
    let Some(v) = &s.view else {
        let state = if s.on {
            // i18n: progress window's Networks tab: the download will use this internet connection when it goes on
            crate::i18n::t("Will be used")
        } else {
            crate::i18n::t("Off")
        };
        return (state.to_owned(), String::new(), String::new());
    };
    let mut state = nets::state_text(v);
    if let Some(cap) = v.cap {
        state = crate::i18n::fmt(
            // i18n: progress window's Networks tab: {state} is what the internet connection does ("Downloading, 2 connections"), {n} how many connections the server takes from it
            crate::i18n::t("{state} (the server takes {n})"),
            &[
                ("state", &state),
                ("n", &crate::i18n::integer(u64::from(cap))),
            ],
        );
    }
    let speed = match v.limit {
        _ if v.receiving == 0 && v.speed == 0 => String::new(),
        Some(limit) => crate::i18n::fmt(
            // i18n: progress window's Networks tab: an internet connection's speed now and the limit set for it ("1.2 MB/sec of 2 MB/sec")
            crate::i18n::t("{speed} of {limit}"),
            &[
                ("speed", &model::rate_short(v.speed as f64)),
                ("limit", &model::rate_short(limit as f64)),
            ],
        ),
        None => model::rate_short(v.speed as f64),
    };
    let came = if v.downloaded == 0 {
        String::new()
    } else {
        format!(
            "{} ({})",
            model::size(v.downloaded),
            crate::i18n::percent(s.share, 0)
        )
    };
    (state, speed, came)
}

/// Who brought what, over the segment map's done parts (`x0`, `y0`: its first column and row).
pub(super) fn tint_segments(p: &egui::Painter, x0: f32, y0: f32, total: u64, shown: &Shown) {
    let dark = crate::theme::dark();
    for (a, b, net) in shown.columns(total, 511) {
        let Some(s) = shown.list.get(net) else {
            continue;
        };
        let colour = nets::colour(s.colour, dark);
        for (row, (_, done, _)) in seg_rows().enumerate() {
            // Its colour with the bar's own light, row by row.
            let light = f32::from(done.g()) / 255.0;
            let c = colour.lerp_to_gamma(Color32::WHITE, (light - 0.5).max(0.0) * 0.5);
            let y = y0 + row as f32;
            fill(p, x0 + a as f32, y, x0 + b as f32, y, c);
        }
    }
}

/// Each network's speed over the last seconds, for the speed graph.
pub(super) fn layers(shown: &Shown) -> Vec<(Color32, &[f32])> {
    let dark = crate::theme::dark();
    let any = shown.list.iter().filter(|s| s.seconds.len() > 1);
    any.map(|s| (nets::colour(s.colour, dark), s.seconds.as_slice()))
        .collect()
}
