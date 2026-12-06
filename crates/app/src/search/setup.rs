//! The Search's page about itself: what it is (it reads the public DHT; DDM shows what is
//! there and hosts nothing), then four cards: its state and switch, its limits, the index (its
//! size, the room left, a way to empty it) and the sources beside the DHT. Two columns of cards
//! in a wide window, one in a narrow one; scrolled by the wheel when it doesn't fit. Shown in
//! the view's place before it was ever turned on, and from its Settings link.
//!
//! * `setup_cards`: the state, the limits and the index.
//! * `setup_sources`: the Internet Archive and the person's own Torznab indexers.

use egui::epaint::RectShape;
use egui::{Rect, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::winui::{self, ButtonKind};

use super::service::Shared;
use super::{SearchSettings, setup_cards, setup_sources};

/// The page's own state: the number boxes as typed.
#[derive(Default)]
pub struct SetupState {
    pub(super) rate: Option<String>,
    pub(super) disk: Option<String>,
    pub(super) adding: setup_sources::Adding,
    /// Clear asked once: the second click empties.
    pub(super) clear_armed: bool,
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

/// The page's place: its painter (clipped to it) and which controls are in view.
pub(super) struct Page {
    pub p: egui::Painter,
    pub rc: Rect,
}

impl Page {
    /// Whether a control at `r` is in view, if only in part (cut at the page's edge, as the
    /// page's clip cuts what it draws and where it is clicked); one scrolled out of it isn't
    /// there to click.
    pub fn inside(&self, r: Rect) -> bool {
        r.bottom() > self.rc.top() && r.top() < self.rc.bottom()
    }
}

/// A column's room from `y` (English coordinates).
#[derive(Clone, Copy, Debug)]
pub(super) struct Col {
    pub left: f32,
    pub right: f32,
    pub y: f32,
}

impl Col {
    pub fn at(self, y: f32) -> Col {
        Col { y, ..self }
    }

    pub fn width(&self) -> f32 {
        self.right - self.left
    }
}

pub(super) const LINE: f32 = 18.0;
/// The page's margin, and the most its content takes (a very wide window keeps it readable).
const MARGIN: f32 = 32.0;
const MOST: f32 = 1080.0;
/// Between the columns and between the cards; inside a card.
pub(super) const GAP: f32 = 20.0;
const PAD: f32 = 20.0;
/// From this content width the cards stand in two columns.
const TWO_COLUMNS: f32 = 780.0;
/// The intro's lines at most this wide (a line across a wide window is hard to read).
const READ: f32 = 760.0;

/// A card from `col.y`: its heading, then `body` (it moves `y` down as it draws), and the card's
/// face behind them once their height is known. Where the next card goes.
pub(super) fn card(page: &Page, col: Col, head: &str, body: impl FnOnce(&mut Col)) -> f32 {
    let c = crate::theme::colors();
    let face = page.p.add(egui::Shape::Noop);
    let mut inner = Col {
        left: col.left + PAD,
        right: col.right - PAD,
        y: col.y + PAD - 2.0,
    };
    winui::text_font(
        &page.p,
        winui::tahoma_bold(),
        inner.left,
        inner.y + 12.0,
        head,
        c.text,
    );
    inner.y += 28.0;
    body(&mut inner);
    let bottom = inner.y + PAD - 4.0;
    let r = Rect::from_min_max(pos2(col.left, col.y), pos2(col.right, bottom));
    page.p.set(
        face,
        RectShape::new(
            winui::rect(r),
            8.0,
            c.tab_page,
            Stroke::new(1.0, c.group_line),
            StrokeKind::Inside,
        ),
    );
    bottom + GAP
}

/// A paragraph at `at.y` in `ink`; `at.y` moves past it and `after`.
pub(super) fn para(page: &Page, at: &mut Col, s: &str, ink: egui::Color32, after: f32) {
    let n = winui::paragraph(&page.p, at.left, at.y + 13.0, s, ink, at.right, LINE);
    at.y += LINE * n as f32 + after;
}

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
    // Scrolled by the wheel when it doesn't fit; drawn inside its place only.
    let max = (st.total - rc.height()).max(0.0);
    if ui.rect_contains_pointer(winui::rect(rc)) {
        let d = ui.input(|i| i.smooth_scroll_delta.y);
        st.scroll -= d;
    }
    st.scroll = st.scroll.clamp(0.0, max);
    // The controls drawn and clicked inside the page only: one scrolled half out of it shows
    // its half (it used to vanish, a number box with it, until it was whole in view).
    let clip = ui.clip_rect();
    ui.set_clip_rect(clip.intersect(winui::rect(rc)));
    let page = Page {
        p: ui.painter().with_clip_rect(winui::rect(rc)),
        rc,
    };
    let margin = if rc.width() >= 2.0 * MARGIN + 400.0 {
        MARGIN
    } else {
        16.0
    };
    let width = (rc.width() - 2.0 * margin).clamp(200.0, MOST);
    let left = rc.left() + ((rc.width() - width) / 2.0).max(margin.min(rc.width() / 8.0));
    let right = left + width;
    let mut y = rc.top() + 28.0 - st.scroll;

    // The heading, Back to search at its end.
    let mut head_right = right;
    if !first {
        let label = "Back to search";
        let w = winui::button_width(&page.p, label, 96.0);
        let back = Rect::from_min_size(pos2(right - w, y), vec2(w, 25.0));
        if page.inside(back)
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
        head_right = right - w - 16.0;
    }
    // i18n: Search: the settings page's heading
    let head = crate::i18n::t("Search torrents on the DHT");
    let font = winui::tahoma_title();
    let shown = winui::ellipsize(&page.p, &font, head, (head_right - left).max(0.0));
    winui::text_font(&page.p, font, left, y + 18.0, &shown, c.text);
    y += 40.0;
    let mut intro = Col {
        left,
        right: right.min(left + READ),
        y,
    };
    para(
        &page,
        &mut intro,
        // i18n: Search: the settings page, what it does: DDM finds torrents on the public BitTorrent DHT and keeps an index of them on this computer; searches look there, so results grow while it is on
        crate::i18n::t(
            "DDM finds torrents on the public BitTorrent DHT and keeps an index of them on this computer. Searches look there, so there is more to find the longer this is on.",
        ),
        c.text,
        4.0,
    );
    para(
        &page,
        &mut intro,
        // i18n: Search: the settings page: DDM hosts nothing, shares no index, shows what is on the DHT; downloading is the person's choice and responsibility (some things may be unlawful where they live)
        crate::i18n::t(
            "DDM hosts and shares nothing: it shows what the DHT has. What you download is your choice, and some of it may be unlawful where you live.",
        ),
        c.muted,
        0.0,
    );
    y = intro.y + 18.0;

    // The cards: the state and the limits, then the index and the sources (beside them when
    // the window is wide).
    let mut next = s.clone();
    let two = width >= TWO_COLUMNS;
    let (a, b) = if two {
        let w = ((width - GAP) / 2.0).floor();
        (
            Col {
                left,
                right: left + w,
                y,
            },
            Col {
                left: left + w + GAP,
                right,
                y,
            },
        )
    } else {
        let one = Col { left, right, y };
        (one, one)
    };
    let mut ya = setup_cards::status(ui, &page, a, s, shared, &mut next);
    ya = setup_cards::limits(ui, &page, a.at(ya), s, st, &mut next);
    let mut yb = if two { b.y } else { ya };
    yb = setup_cards::index(
        ui,
        &page,
        b.at(yb),
        s,
        shared,
        st,
        &mut next,
        &mut asked.clear,
    );
    yb = setup_sources::show(ui, &page, b.at(yb), &mut next, &mut st.adding);
    let end = if two { ya.max(yb) } else { yb };

    // How tall it is, for the next frame's scrolling; its bar when it doesn't fit.
    st.total = end - GAP + 28.0 + st.scroll - rc.top();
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
    ui.set_clip_rect(clip);
    if next != *s {
        asked.set = Some(next);
    }
    asked
}
