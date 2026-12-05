//! The settings page's first cards (`setup`): the state (what the look at the DHT is doing now,
//! what it has found, what it uses of the connection, and its switch), its limits (its share of
//! the connection, when it goes on) and the index (its most room on the disk, how full it is,
//! adult content, Clear).

use egui::{Color32, Rect, Ui, pos2, vec2};

use crate::winui::{self, ButtonKind};

use super::service::{Shared, State};
use super::setup::{Col, LINE, Page, SetupState, card, para};
use super::{
    IDLE_GROWTH, MAX_DISK_MB, MAX_RATE_KB, MIN_DISK_MB, MIN_RATE_KB, SearchSettings, words,
};

/// What a torrent takes in the index until this one has enough to say (measured: under 400
/// bytes each with the first files' names).
const BYTES_PER_TORRENT: u64 = 400;

/// A number box's width.
const BOX_W: f32 = 76.0;

/// The state's colour: going (green), waiting or starting (amber), stuck (red), off (grey).
fn state_ink(on: bool, state: State) -> Color32 {
    let c = crate::theme::colors();
    if !on {
        return c.muted;
    }
    match state {
        State::Crawling => c.reach_near,
        State::Starting | State::Waiting(_) => c.reach_medium,
        State::NoNetwork => c.reach_far,
        State::Off => c.muted,
    }
}

/// The state: its dot and words, what it found and uses, and the switch.
pub(super) fn status(
    ui: &mut Ui,
    page: &Page,
    col: Col,
    s: &SearchSettings,
    shared: Option<&Shared>,
    next: &mut SearchSettings,
) -> f32 {
    // i18n: Search: the settings page's card heading: what the look for torrents is doing now, and its switch
    let head = crate::i18n::t("Status");
    card(page, col, head, |at| {
        let c = crate::theme::colors();
        let state = shared.map_or(State::Starting, |sh| sh.state);
        let line = if s.on {
            words::state(state)
        } else {
            // i18n: Search: the settings page: looking for torrents is off
            crate::i18n::t("Off: nothing is asked of the network.")
        };
        let dot = winui::rect(Rect::from_center_size(
            pos2(at.left + 4.0, at.y + 9.0),
            vec2(8.0, 8.0),
        ));
        page.p
            .circle_filled(dot.center(), 4.0, state_ink(s.on, state));
        let n = winui::paragraph(
            &page.p,
            at.left + 16.0,
            at.y + 13.0,
            line,
            c.text,
            at.right,
            LINE,
        );
        at.y += LINE * n as f32 + 4.0;
        if let Some(sh) = shared.filter(|_| s.on) {
            para(page, at, &words::found(sh), c.muted, 0.0);
        }
        at.y += 12.0;
        let label = if s.on {
            // i18n: Search: the settings page's button: stops looking for torrents in the background
            "Turn off"
        } else {
            // i18n: Search: the settings page's button: starts looking for torrents in the background
            "Turn on"
        };
        let w = winui::button_width(&page.p, label, 96.0);
        let switch = Rect::from_min_size(pos2(at.left, at.y), vec2(w, 27.0));
        let kind = if s.on {
            ButtonKind::Normal
        } else {
            ButtonKind::Accent
        };
        if page.inside(switch)
            && winui::button_light(ui, winui::rect(switch), label, kind, false).clicked()
        {
            next.on = !s.on;
        }
        at.y += 27.0;
    })
}

/// A number setting's row: its label, its box, its unit and its range (under the box when the
/// row has no room for them). The number when one was set (typed in range, or the box left).
#[allow(clippy::too_many_arguments)]
fn number_row(
    ui: &mut Ui,
    page: &Page,
    at: &mut Col,
    label: &str,
    unit: &str,
    typed: &mut Option<String>,
    value: u64,
    (min, max): (u64, u64),
) -> Option<u64> {
    let c = crate::theme::colors();
    let p = &page.p;
    let range = winui::number_range(min, max);
    let label_w = winui::text_width(p, label);
    let unit_w = winui::text_width(p, unit);
    let range_w = winui::text_width(p, &range);
    // The label, then the box on its line when they fit, else the box under it.
    let beside = label_w + 12.0 + BOX_W + 8.0 + unit_w <= at.width();
    winui::text_fit(p, at.left, at.y + 15.0, label, c.text, at.right);
    if !beside {
        at.y += 24.0;
    }
    let x = if beside {
        at.left + label_w + 12.0
    } else {
        at.left
    };
    let field = Rect::from_min_size(pos2(x, at.y), vec2(BOX_W, 23.0));
    let unit_x = field.right() + 8.0;
    winui::text(p, unit_x, at.y + 16.0, unit, c.text);
    let range_x = unit_x + unit_w + 12.0;
    let range_below = range_x + range_w > at.right;
    if !range_below {
        winui::text(p, range_x, at.y + 16.0, &range, c.muted);
    }
    let text = typed.get_or_insert_with(|| value.to_string());
    let mut set = None;
    if page.inside(field) {
        let resp = winui::number_field(ui, winui::rect(field), text, min, max, true, c.field);
        let n = winui::number_in(text, min, max);
        let fits = text.parse::<u64>().is_ok_and(|v| (min..=max).contains(&v));
        if resp.lost_focus() || (resp.changed() && fits) {
            set = Some(n);
        }
        if resp.lost_focus() {
            *text = n.to_string();
        } else if !resp.has_focus() && *text != value.to_string() {
            // Changed elsewhere (a phone, another window): the box follows.
            *text = value.to_string();
        }
    }
    at.y += 23.0;
    if range_below {
        winui::text_fit(p, at.left, at.y + 16.0, &range, c.muted, at.right);
        at.y += LINE;
    }
    at.y += 12.0;
    set
}

/// A checkbox row at `at.y`, its caption kept inside the card.
fn check(ui: &mut Ui, page: &Page, at: &mut Col, value: &mut bool, caption: &str) {
    let glyph = pos2(at.left, at.y + 2.0);
    if page.inside(Rect::from_min_size(glyph, vec2(13.0, 16.0))) {
        winui::checkbox_light_until(ui, glyph, value, caption, true, Some(at.right));
    }
    at.y += 26.0;
}

/// Its limits: the share of the connection, growing while the line is idle, going on beside
/// downloads; what that can cost in a day.
pub(super) fn limits(
    ui: &mut Ui,
    page: &Page,
    col: Col,
    s: &SearchSettings,
    st: &mut SetupState,
    next: &mut SearchSettings,
) -> f32 {
    // i18n: Search: the settings page's card heading: how much of the connection the look for torrents may use, and when
    let head = crate::i18n::t("Limits");
    card(page, col, head, |at| {
        let c = crate::theme::colors();
        if let Some(n) = number_row(
            ui,
            page,
            at,
            // i18n: Search: the settings page: the most of the connection the look for torrents uses (a number box follows, in KB/s)
            crate::i18n::t("Speed limit"),
            // i18n: unit after a number box: kilobytes per second
            crate::i18n::t("KBytes/sec"),
            &mut st.rate,
            s.rate_kb,
            (MIN_RATE_KB, MAX_RATE_KB),
        ) {
            next.rate_kb = n;
        }
        let idle = crate::i18n::fmt(
            // i18n: Search: the settings page's checkbox: the search's share of the connection grows while no download runs (up to {n} times the share set) and falls back when one starts
            crate::i18n::t("Use up to {n} times as much while the line is idle"),
            &[("n", &IDLE_GROWTH.to_string())],
        );
        check(ui, page, at, &mut next.grow_idle, &idle);
        check(
            ui,
            page,
            at,
            &mut next.with_downloads,
            // i18n: Search: the settings page's checkbox: keep looking for torrents while downloads run (off: it waits, so downloads have the connection)
            "Go on while downloads run",
        );
        let day = crate::i18n::fmt(
            // i18n: Search: the settings page: the most data the look for torrents can use in a day at the limits set ({size}: "1.32 GB"); it waits on a metered connection and when the data plan's cap is reached
            crate::i18n::t(
                "At most {size} a day. It waits on a metered connection and when the data plan's cap is reached.",
            ),
            &[("size", &crate::model::size(next.most_rate() * 86_400))],
        );
        at.y += 2.0;
        para(page, at, &day, c.muted, 0.0);
    })
}

/// The index: its most room on the disk, how full it is, adult content, Clear.
#[allow(clippy::too_many_arguments)]
pub(super) fn index(
    ui: &mut Ui,
    page: &Page,
    col: Col,
    s: &SearchSettings,
    shared: Option<&Shared>,
    st: &mut SetupState,
    next: &mut SearchSettings,
    clear: &mut bool,
) -> f32 {
    // i18n: Search: the settings page's card heading: the index of torrents kept on this computer
    let head = crate::i18n::t("Index");
    card(page, col, head, |at| {
        let c = crate::theme::colors();
        if let Some(n) = number_row(
            ui,
            page,
            at,
            // i18n: Search: the settings page: the most room the index takes on the disk (a number box follows, in MB)
            crate::i18n::t("Size limit"),
            // i18n: unit after a number box: megabytes
            crate::i18n::t("MB"),
            &mut st.disk,
            s.disk_mb,
            (MIN_DISK_MB, MAX_DISK_MB),
        ) {
            next.disk_mb = n;
        }
        if let Some(sh) = shared {
            // How full it is: a bar, then the numbers.
            let most = s.max_disk().max(1);
            let share = (sh.totals.bytes as f32 / most as f32).clamp(0.0, 1.0);
            let track = Rect::from_min_size(pos2(at.left, at.y), vec2(at.width(), 6.0));
            page.p.rect_filled(winui::rect(track), 3.0, c.graph_grid);
            if share > 0.0 {
                let fill = Rect::from_min_size(
                    track.min,
                    vec2((track.width() * share).max(6.0), track.height()),
                );
                page.p.rect_filled(winui::rect(fill), 3.0, c.progress_bar);
            }
            at.y += 14.0;
            let held = crate::i18n::fmt(
                // i18n: Search: the settings page: what the index on this computer holds: {torrents} ("12,345 torrents"), {size} its room on the disk ("35.20 MB"), {max} its most ("256 MB")
                crate::i18n::t("{torrents} in {size} of {max}"),
                &[
                    ("torrents", &words::torrents(sh.totals.torrents)),
                    ("size", &crate::model::size(sh.totals.bytes)),
                    ("max", &crate::model::size(s.max_disk())),
                ],
            );
            para(page, at, &held, c.text, 2.0);
            let per = sh.totals.per_torrent().unwrap_or(BYTES_PER_TORRENT).max(1);
            let room = s.max_disk().saturating_sub(sh.totals.bytes) / per;
            let more = crate::i18n::fmt(
                // i18n: Search: the settings page: about how many more torrents fit in the index ({more}: "700,000"); when it is full, dead and stale torrents make room first
                crate::i18n::t(
                    "Room for about {more} more. When it is full, dead and stale torrents go first.",
                ),
                &[("more", &crate::i18n::count(room))],
            );
            para(page, at, &more, c.muted, 12.0);
        }
        check(
            ui,
            page,
            at,
            &mut next.adult,
            // i18n: Search: the settings page's checkbox: results include torrents whose names say they are adult content
            "Show adult content in results",
        );
        at.y += 4.0;
        let label = if st.clear_armed {
            // i18n: Search: the settings page's button after Clear the index was clicked once: click again to empty it
            "Click again to clear"
        } else {
            // i18n: Search: the settings page's button: empties the index (every torrent found is forgotten)
            "Clear the index"
        };
        let w = winui::button_width(&page.p, label, 96.0);
        let enabled = shared.is_some_and(|sh| sh.totals.torrents > 0);
        let button = Rect::from_min_size(pos2(at.left, at.y), vec2(w, 25.0));
        let kind = if enabled {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        if page.inside(button)
            && winui::button_light(ui, winui::rect(button), label, kind, false).clicked()
            && enabled
        {
            if st.clear_armed {
                *clear = true;
                st.clear_armed = false;
            } else {
                st.clear_armed = true;
            }
        }
        at.y += 25.0;
    })
}
