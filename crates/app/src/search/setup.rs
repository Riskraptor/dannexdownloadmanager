//! The Search's page about itself: what it does and doesn't (it reads the public DHT; DDM shows
//! what is there and hosts nothing), what it costs, the switch, its limits, the index's size
//! (what it uses, what room is left) with a way to empty it, and the sources beside the DHT
//! (`setup_sources`). Shown in the view's place before it was ever turned on, and from its
//! Settings link.

use egui::{Rect, Ui, pos2, vec2};

use crate::winui::{self, ButtonKind};

use super::service::Shared;
use super::{
    IDLE_GROWTH, MAX_DISK_MB, MAX_RATE_KB, MIN_DISK_MB, MIN_RATE_KB, SearchSettings, setup_sources,
    words,
};

/// What a torrent takes in the index until this one has enough to say (measured: under 400
/// bytes each with the first files' names).
const BYTES_PER_TORRENT: u64 = 400;

/// The page's own state: the number boxes as typed.
#[derive(Default)]
pub struct SetupState {
    rate: Option<String>,
    disk: Option<String>,
    adding: setup_sources::Adding,
    /// Clear asked once: the second click empties.
    clear_armed: bool,
    /// How far the page is scrolled, and how tall it was last drawn (a small window, a long
    /// language).
    scroll: f32,
    total: f32,
}

/// What the page asked for.
#[derive(Default)]
pub struct Asked {
    pub set: Option<SearchSettings>,
    pub clear: bool,
    /// Back to the results.
    pub done: bool,
}

const WIDTH: f32 = 620.0;
/// From this width the page has two columns.
const WIDE: f32 = 720.0;
const LINE: f32 = 18.0;

pub fn show(
    ui: &mut Ui,
    rc: Rect,
    s: &SearchSettings,
    shared: Option<&Shared>,
    st: &mut SetupState,
    first: bool,
) -> Asked {
    let mut asked = Asked::default();
    let c = crate::theme::colors();
    ui.painter().rect_filled(winui::rect(rc), 0.0, c.list);
    // Scrolled by the wheel when it doesn't fit; drawn inside its place only, and a control
    // scrolled out of it isn't there to click.
    let max = (st.total - rc.height()).max(0.0);
    if ui.rect_contains_pointer(winui::rect(rc)) {
        let d = ui.input(|i| i.smooth_scroll_delta.y);
        st.scroll -= d;
    }
    st.scroll = st.scroll.clamp(0.0, max);
    let p = ui.painter().with_clip_rect(winui::rect(rc));
    let inside = |r: Rect| r.top() >= rc.top() && r.bottom() <= rc.bottom();
    // Wide: what it is on the left, its settings on the right; else one column.
    let wide = rc.width() >= WIDE;
    let (left, right) = if wide {
        let l = rc.left() + 32.0;
        (l, l + ((rc.width() - 104.0) * 0.55).min(WIDTH))
    } else {
        let l = rc.left() + ((rc.width() - WIDTH) / 2.0).max(16.0);
        (l, (l + WIDTH).min(rc.right() - 16.0))
    };
    let mut y = rc.top() + 36.0 - st.scroll;

    // i18n: Search: the settings page's heading
    let head = crate::i18n::t("Search torrents on the DHT");
    winui::text_font(&p, winui::tahoma_title(), left, y, head, c.text);
    y += 30.0;
    let columns_top = y;
    let para = |p: &egui::Painter, y: &mut f32, s: &str, ink| {
        let n = winui::paragraph(p, left, *y, s, ink, right, LINE);
        *y += LINE * n as f32 + 10.0;
    };
    para(
        &p,
        &mut y,
        // i18n: Search: the settings page, what it does: DDM reads the public BitTorrent DHT (nodes say which torrents they track, peers give their names and files), keeps what it finds on this computer and searches there
        crate::i18n::t(
            "DDM looks at the public BitTorrent DHT: its nodes say which torrents they track, and their peers give each one's name and files. DDM keeps what it finds on this computer and searches there.",
        ),
        c.text,
    );
    para(
        &p,
        &mut y,
        // i18n: Search: the settings page: DDM hosts nothing, shares no index, shows what is on the DHT; downloading is the person's choice and responsibility (some things may be unlawful where they live)
        crate::i18n::t(
            "DDM hosts nothing and shares nothing: it shows what the DHT has. Some of it may be unlawful to download where you live; what you download is your choice.",
        ),
        c.text,
    );
    para(
        &p,
        &mut y,
        // i18n: Search: the settings page, what to expect: the index starts empty and grows while it is on (a few hundred torrents an hour on a slow line); the DHT can't be asked for words, only for torrents by their hash
        crate::i18n::t(
            "The index starts empty and grows while this is on: a few hundred torrents an hour on a slow line, more on a fast one. The DHT can't be asked for words, only for a torrent by its hash, so a search finds what DDM has seen so far.",
        ),
        c.muted,
    );

    // The switch.
    let mut next = s.clone();
    y += 4.0;
    let label = if s.on {
        // i18n: Search: the settings page's button: stops looking for torrents in the background
        "Turn off"
    } else {
        // i18n: Search: the settings page's button: starts looking for torrents in the background
        "Turn on"
    };
    let bw = winui::button_width(&p, label, 96.0);
    let switch = Rect::from_min_size(pos2(left, y), vec2(bw, 27.0));
    if inside(switch)
        && winui::button_light(
            ui,
            winui::rect(switch),
            label,
            if s.on {
                ButtonKind::Normal
            } else {
                ButtonKind::Accent
            },
            false,
        )
        .clicked()
    {
        next.on = !s.on;
    }
    if let Some(sh) = shared {
        let line = if s.on {
            words::state(sh.state).to_owned()
        } else {
            // i18n: Search: the settings page, beside the switch: looking for torrents is off
            crate::i18n::t("Off: nothing is asked of the network.").to_owned()
        };
        winui::text_fit(&p, left + bw + 12.0, y + 18.0, &line, c.muted, right);
    }
    y += 27.0 + 22.0;
    let first_column_end = y;

    // Its limits: in the right column when wide.
    let (left, right) = if wide {
        y = columns_top;
        let l = right + 40.0;
        (l, rc.right() - 32.0)
    } else {
        (left, right)
    };
    // i18n: Search: the settings page: the most of the connection the look at the DHT uses, in KB/s (a number box follows)
    let rate_label = crate::i18n::t("Use at most this much of the connection (KB/s):");
    // i18n: Search: the settings page: the most room the index takes on the disk, in MB (a number box follows)
    let disk_label = crate::i18n::t("Keep the index under (MB):");
    let labels_w = winui::text_width(&p, rate_label).max(winui::text_width(&p, disk_label));
    // A label and its box on one line when they fit, else the box under its label.
    let beside = left + labels_w + 12.0 + 72.0 <= right;
    let field_x = if beside { left + labels_w + 12.0 } else { left };
    let rows: [(&str, &mut Option<String>, u64, u64, u64); 2] = [
        (
            rate_label,
            &mut st.rate,
            s.rate_kb,
            MIN_RATE_KB,
            MAX_RATE_KB,
        ),
        (
            disk_label,
            &mut st.disk,
            s.disk_mb,
            MIN_DISK_MB,
            MAX_DISK_MB,
        ),
    ];
    for (k, (label, typed, value, min, max)) in rows.into_iter().enumerate() {
        winui::text_fit(&p, left, y + 15.0, label, c.text, right);
        if !beside {
            y += 22.0;
        }
        let text = typed.get_or_insert_with(|| value.to_string());
        let field = Rect::from_min_size(pos2(field_x, y), vec2(72.0, 21.0));
        if !inside(field) {
            y += 29.0;
            continue;
        }
        let resp = winui::number_field(ui, winui::rect(field), text, min, max, true, c.list);
        let n = winui::number_in(text, min, max);
        if resp.lost_focus()
            || (resp.changed() && text.parse::<u64>().is_ok_and(|v| (min..=max).contains(&v)))
        {
            if k == 0 {
                next.rate_kb = n;
            } else {
                next.disk_mb = n;
            }
        }
        if resp.lost_focus() {
            *typed = Some(n.to_string());
        }
        y += 29.0;
    }
    y += 4.0;
    let check_row = |y: f32| Rect::from_min_size(pos2(left, y), vec2(13.0, 16.0));
    if inside(check_row(y)) {
        winui::checkbox_light(
            ui,
            pos2(left, y),
            &mut next.with_downloads,
            // i18n: Search: the settings page's checkbox: keep looking for torrents while downloads run (off: it waits, so downloads have the connection)
            "Go on while downloads run",
            true,
        );
    }
    y += 24.0;
    if inside(check_row(y)) {
        winui::checkbox_light(
            ui,
            pos2(left, y),
            &mut next.adult,
            // i18n: Search: the settings page's checkbox: results include torrents whose names say they are adult content
            "Show adult content in results",
            true,
        );
    }
    y += 24.0;
    if inside(check_row(y)) {
        let label = crate::i18n::fmt(
            // i18n: Search: the settings page's checkbox: the search's share of the connection grows while no download runs (up to {n} times the share set) and falls back when one starts
            crate::i18n::t("Use up to {n} times as much while the line is idle"),
            &[("n", &IDLE_GROWTH.to_string())],
        );
        winui::checkbox_light(ui, pos2(left, y), &mut next.grow_idle, &label, true);
    }
    y += 24.0;
    let day = crate::i18n::fmt(
        // i18n: Search: the settings page: the most data the look at the DHT can use in a day at the speed set ({size}: "1.32 GB"), and that it waits on a metered connection or when the data plan's cap is reached (and counts in the data plan)
        crate::i18n::t(
            "At most {size} a day. It waits on a metered connection and when the data plan's cap is reached, and counts in the data plan.",
        ),
        &[("size", &crate::model::size(s.rate() * 86_400))],
    );
    let n = winui::paragraph(&p, left, y + 12.0, &day, c.muted, right, LINE);
    y += 22.0 + LINE * n as f32;

    // The index: what it uses, the room left, and Clear.
    if let Some(sh) = shared {
        let per = sh.totals.per_torrent().unwrap_or(BYTES_PER_TORRENT).max(1);
        let room = s.max_disk().saturating_sub(sh.totals.bytes) / per;
        let held = crate::i18n::fmt(
            // i18n: Search: the settings page: what the index on this computer holds and the room left: {torrents} ("12,345 torrents"), {size} its room on the disk ("35.20 MB"), {max} its most ("256 MB"), {more} about how many more fit ("700,000")
            crate::i18n::t(
                "The index holds {torrents} in {size} of {max}: room for about {more} more. When it is full, dead and stale torrents make room first.",
            ),
            &[
                ("torrents", &words::torrents(sh.totals.torrents)),
                ("size", &crate::model::size(sh.totals.bytes)),
                ("max", &crate::model::size(s.max_disk())),
                ("more", &crate::i18n::integer(room)),
            ],
        );
        let n = winui::paragraph(&p, left, y + 15.0, &held, c.text, right, LINE);
        y += 8.0 + LINE * n as f32;
        let label = if st.clear_armed {
            // i18n: Search: the settings page's button after Clear the index was clicked once: click again to empty it
            "Click again to clear"
        } else {
            // i18n: Search: the settings page's button: empties the index (every torrent found is forgotten)
            "Clear the index"
        };
        let w = winui::button_width(&p, label, 96.0);
        let enabled = sh.totals.torrents > 0;
        let button = Rect::from_min_size(pos2(left, y), vec2(w, 23.0));
        if inside(button)
            && winui::button_light(
                ui,
                winui::rect(button),
                label,
                if enabled {
                    ButtonKind::Normal
                } else {
                    ButtonKind::Disabled
                },
                false,
            )
            .clicked()
            && enabled
        {
            if st.clear_armed {
                asked.clear = true;
                st.clear_armed = false;
            } else {
                st.clear_armed = true;
            }
        }
        y += 40.0;
    }
    y = setup_sources::show(ui, &p, left, right, y, &inside, &mut next, &mut st.adding);
    if !first {
        let w = winui::button_width(&p, "Back to search", 96.0);
        let back = Rect::from_min_size(pos2(left, y), vec2(w, 23.0));
        if inside(back)
            && winui::button_light(
                ui,
                winui::rect(back),
                // i18n: Search: the settings page's button: back to the search and its results
                "Back to search",
                ButtonKind::Normal,
                false,
            )
            .clicked()
        {
            asked.done = true;
        }
        y += 23.0;
    }
    // How tall it is, for the next frame's scrolling; its bar when it doesn't fit.
    st.total = y.max(first_column_end) + st.scroll - rc.top() + 24.0;
    if max > 0.0 {
        let bar = crate::scrollbar::THICK;
        let track = Rect::from_min_max(pos2(rc.right() - bar, rc.top()), rc.max);
        let mut pos = st.scroll;
        if crate::scrollbar::bar(
            ui,
            egui::Id::unique("search-setup-scroll"),
            winui::rect(track),
            true,
            st.total,
            rc.height(),
            40.0,
            &mut pos,
        ) {
            st.scroll = pos.clamp(0.0, max);
        }
    }
    if next != *s {
        asked.set = Some(next);
    }
    asked
}
