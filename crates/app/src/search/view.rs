//! The Search in the list's place: the search box (searched as it is typed), the filters and
//! the count, the results with the selected one's details beside them, and the status line
//! (what the crawl does, the index's size, Settings). Before it was ever turned on, and from
//! Settings, its own page (`setup`) instead. Laid out in English coordinates and mirrored in a
//! right-to-left interface, as the list is.

use std::time::{Duration, Instant};

use egui::{Pos2, Rect, Ui, pos2, vec2};
use mdm_search::index::query;
use mdm_search::{Details, Hit, Id, Order};

use crate::chrome::{MenuKind, PopupResult};
use crate::winui::{self, ButtonKind};

use super::menu::{self, Pick, SearchCmd};
use super::sample::Sample;
use super::service::{Lookup, Service, Shared, State};
use super::{SearchSettings, details, filters, results, setup, words};

/// How long typing rests before the search runs.
const TYPED_REST: Duration = Duration::from_millis(200);
/// A search shown is run again when the crawl found more, at most this often.
const LIVE_EVERY: Duration = Duration::from_secs(5);

const PAD: f32 = 12.0;
const BAR_H: f32 = 84.0;
const STATUS_H: f32 = 26.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Search,
    Setup,
}

#[derive(Default)]
pub struct ViewState {
    pub text: String,
    /// The text whose results show, and the generation asked last.
    searched: Option<String>,
    generation: u64,
    asked_at: Option<Instant>,
    typed_at: Option<Instant>,
    chosen: filters::Chosen,
    adult: bool,
    order: Order,
    descending: bool,
    rows: winui::RowList,
    files: winui::RowList,
    selected: Option<Id>,
    details_asked: Option<Id>,
    popup: Option<(Id, String, Pos2, u64, bool)>,
    serial: u64,
    pub page: Page,
    setup: setup::SetupState,
    pub sample: Option<Sample>,
    /// The box takes the keys when the view first shows.
    focused_once: bool,
}

impl ViewState {
    /// Made-up results shown as if "big buck bunny" was searched (the screenshots).
    pub fn load_sample(&mut self, s: Sample) {
        self.text = "big buck bunny".to_owned();
        self.searched = Some(self.text.clone());
        self.selected = s.hits.first().map(|h| h.hash);
        self.rows.selected = Some(0);
        self.sample = Some(s);
        self.page = Page::Search;
        self.focused_once = true;
    }

    /// Run the search now (Enter, a filter, a sort).
    fn ask(&mut self, svc: Option<&Service>, s: &SearchSettings) {
        self.typed_at = None;
        let text = self.text.trim().to_owned();
        if text.is_empty() {
            self.searched = None;
            return;
        }
        self.generation += 1;
        self.asked_at = Some(Instant::now());
        self.adult = s.adult;
        if self.searched.as_deref() != Some(&text) {
            self.rows = winui::RowList::default();
            self.selected = None;
        }
        self.searched = Some(text.clone());
        let filters = self.chosen.filters(s.adult, mdm_search::crawler::now());
        if let Some(svc) = svc {
            match query::hash_of(&text) {
                Some(hash) => {
                    svc.details(hash);
                    self.selected = Some(hash);
                    self.details_asked = Some(hash);
                }
                None => svc.search(self.generation, &text, filters, self.order, self.descending),
            }
        }
    }
}

/// Draw the view in `rect` (English) and take its clicks: the commands for the app.
pub fn show(
    ui: &mut Ui,
    rect: Rect,
    st: &mut ViewState,
    s: &SearchSettings,
    svc: Option<&Service>,
) -> Vec<SearchCmd> {
    let mut out = Vec::new();
    let c = crate::theme::colors();
    let p = ui.painter().clone();
    p.rect_filled(winui::rect(rect), 0.0, c.list);
    let now = mdm_search::crawler::now();
    let shared = svc.map(|s| s.shared_snapshot());
    let sample = st.sample.clone();

    // Before it was ever on and with an empty index: its page explains it first.
    let empty_index = shared
        .as_ref()
        .is_none_or(|sh| sh.shared.totals.torrents == 0);
    let first = !s.on && empty_index && sample.is_none();
    if st.page == Page::Setup || first {
        let asked = setup::show(
            ui,
            rect,
            s,
            shared.as_ref().map(|x| &x.shared),
            &mut st.setup,
            first,
        );
        if let Some(n) = asked.set {
            out.push(SearchCmd::Set(n));
        }
        if asked.clear
            && let Some(svc) = svc
        {
            svc.forget();
            st.searched = None;
            st.selected = None;
        }
        if asked.done {
            st.page = Page::Search;
        }
        return out;
    }

    // The bar: the search box, then the filters and the count.
    let bar = Rect::from_min_size(rect.min, vec2(rect.width(), BAR_H));
    let box_rc = Rect::from_min_max(
        pos2(bar.left() + PAD, bar.top() + PAD),
        pos2(bar.right() - PAD, bar.top() + PAD + 30.0),
    );
    let before = st.text.clone();
    let resp = winui::edit_light(ui, winui::rect(box_rc), &mut st.text, true, false);
    if !st.focused_once {
        st.focused_once = true;
        resp.request_focus();
    }
    if st.text.is_empty() && !resp.has_focus() {
        winui::text(
            &p,
            box_rc.left() + 8.0,
            box_rc.top() + 20.0,
            words::hint(),
            c.muted,
        );
    }
    if st.text != before {
        st.typed_at = Some(Instant::now());
    }
    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        st.text.clear();
        st.typed_at = Some(Instant::now());
    }
    let rest_over = st.typed_at.is_some_and(|t| t.elapsed() >= TYPED_REST);
    if enter || rest_over {
        st.ask(svc, s);
    } else if st.typed_at.is_some() {
        ui.ctx().request_repaint_after(TYPED_REST);
    }
    if st.adult != s.adult && st.searched.is_some() {
        st.ask(svc, s);
    }
    let fy = box_rc.bottom() + 10.0;
    let (changed, fx) = filters::row(ui, bar.left() + PAD, fy, &mut st.chosen, true);
    if changed && st.searched.is_some() {
        st.ask(svc, s);
    }

    // The answer shown: the sample's, else the service's (for the text searched).
    let answer: Option<(Vec<Hit>, usize)> = match (&sample, &shared) {
        (Some(sm), _) => Some((sm.hits.clone(), sm.hits.len())),
        (None, Some(sh)) => sh
            .shared
            .answer
            .as_ref()
            .filter(|_| st.searched.is_some())
            .map(|a| (a.results.hits.clone(), a.results.total)),
        _ => None,
    };
    let by_hash = st.searched.as_deref().and_then(query::hash_of);
    let hits: Vec<Hit> = match (by_hash, &shared) {
        (Some(h), Some(sh)) => sh
            .shared
            .details
            .iter()
            .filter(|d| d.hit.hash == h)
            .map(|d| d.hit.clone())
            .collect(),
        _ => answer.as_ref().map(|a| a.0.clone()).unwrap_or_default(),
    };
    let total = answer.as_ref().map_or(hits.len(), |a| a.1.max(hits.len()));
    // The selected torrent stays selected when the results come again in another order.
    if let Some(h) = st.selected
        && let Some(i) = hits.iter().position(|x| x.hash == h)
    {
        st.rows.selected = Some(i);
    }
    if st.searched.is_some() && (!hits.is_empty() || by_hash.is_some()) {
        let count = words::results(hits.len(), total);
        winui::text_right(&p, bar.right() - PAD, fy + 16.0, &count, c.muted);
    }
    let _ = fx;

    // A search shown is asked again when the crawl found more (results come as it finds them).
    if let (Some(sh), Some(_)) = (&shared, &st.searched) {
        let found_more = sh
            .shared
            .answer
            .as_ref()
            .is_some_and(|a| a.indexed < sh.shared.counters.indexed);
        if found_more && st.asked_at.is_none_or(|t| t.elapsed() >= LIVE_EVERY) && by_hash.is_none()
        {
            let (keep_sel, keep_rows) = (st.selected, st.rows);
            st.ask(svc, s);
            st.selected = keep_sel;
            st.rows = keep_rows;
        }
    }

    // The body: the results and the selected one's details, or what to do.
    let status = Rect::from_min_max(pos2(rect.left(), rect.bottom() - STATUS_H), rect.max);
    let body = Rect::from_min_max(
        pos2(rect.left(), bar.bottom()),
        pos2(rect.right(), status.top()),
    );
    if let Some(sh) = shared.as_ref().filter(|x| x.shared.broken.is_some()) {
        let why = crate::i18n::fmt(
            // i18n: Search: the index on this computer can't be opened; {error} the reason
            crate::i18n::t("The search's index can't be opened: {error}"),
            &[("error", sh.shared.broken.as_deref().unwrap_or_default())],
        );
        winui::paragraph(
            &p,
            body.left() + 24.0,
            body.top() + 40.0,
            &why,
            c.text,
            body.right() - 24.0,
            18.0,
        );
    } else if st.searched.is_none() {
        idle(&p, body, shared.as_ref(), s);
    } else if hits.is_empty() {
        nothing(ui, &p, body, st, shared.as_ref(), svc, by_hash, &mut out);
    } else {
        let wide = body.width() >= 720.0;
        let selected_hit = st
            .selected
            .and_then(|h| hits.iter().find(|x| x.hash == h))
            .cloned();
        let pane = (wide && selected_hit.is_some())
            .then(|| Rect::from_min_max(pos2(body.right() - details::WIDTH, body.top()), body.max));
        let table = Rect::from_min_max(
            pos2(body.left() + PAD, body.top()),
            pos2(
                pane.map_or(body.right() - PAD, |r| r.left() - 8.0),
                body.bottom() - 6.0,
            ),
        );
        let ev = results::show(ui, table, &hits, &mut st.rows, st.order, st.descending, now);
        if let Some(i) = ev.picked {
            st.selected = hits.get(i).map(|h| h.hash);
        }
        if st.selected.is_none() && st.rows.selected.is_none() && !hits.is_empty() {
            // Nothing chosen yet: the best match's details show.
            st.rows.selected = Some(0);
            st.selected = Some(hits[0].hash);
        }
        if let Some(sort) = ev.sort {
            let (o, d) = results::sorted_by((st.order, st.descending), sort);
            st.order = o;
            st.descending = d;
            st.ask(svc, s);
        }
        let details_of = |h: &Hit| -> Option<Details> {
            match (&sample, &shared) {
                (Some(sm), _) => sm.details.iter().find(|d| d.hit.hash == h.hash).cloned(),
                (None, Some(sh)) => sh.shared.details.clone().filter(|d| d.hit.hash == h.hash),
                _ => None,
            }
        };
        if let Some(i) = ev.open
            && let Some(h) = hits.get(i)
        {
            out.push(SearchCmd::Add(menu::magnet(&h.hash, &h.name)));
        }
        if let Some((i, at)) = ev.context
            && let Some(h) = hits.get(i)
        {
            st.selected = Some(h.hash);
            st.serial += 1;
            let playable = details_of(h).is_some_and(|d| details::playable(&d));
            st.popup = Some((h.hash, h.name.clone(), at, st.serial, playable));
        }
        // The selected one's files asked for once.
        if let (Some(h), Some(svc)) = (st.selected, svc)
            && st.details_asked != Some(h)
        {
            st.details_asked = Some(h);
            st.files = winui::RowList::default();
            svc.details(h);
        }
        if let (Some(pane), Some(h)) = (pane, selected_hit) {
            let d = details_of(&h);
            // The index's newer word on it (a swarm just checked) over the search's.
            let hit = d.as_ref().map_or(h.clone(), |d| d.hit.clone());
            let checking = shared
                .as_ref()
                .is_some_and(|sh| sh.shared.checking.contains(&h.hash));
            let a = details::show(ui, pane, &hit, d.as_ref(), checking, &mut st.files, now);
            let link = menu::magnet(&h.hash, &h.name);
            if a.add {
                out.push(SearchCmd::Add(link.clone()));
            }
            if a.watch {
                out.push(SearchCmd::Watch(link.clone()));
            }
            if a.copy {
                out.push(SearchCmd::Copy(link));
            }
            if a.check
                && let Some(svc) = svc
            {
                svc.check_swarm(h.hash);
            }
        }
    }

    // A result's right-click menu.
    if let Some((hash, name, at, serial, playable)) = st.popup.clone() {
        let entries = menu::entries(&hash, &name, playable);
        match crate::chrome::popup(
            ui.ctx(),
            MenuKind::Context,
            &format!("search-popup-{serial}"),
            at,
            &entries,
            &|_| None,
        ) {
            PopupResult::Open | PopupResult::Neighbor(_) => {}
            PopupResult::Chosen(Pick::App(cmd)) => {
                out.push(cmd);
                st.popup = None;
            }
            PopupResult::Chosen(Pick::Check(h)) => {
                if let Some(svc) = svc {
                    svc.check_swarm(h);
                }
                st.popup = None;
            }
            PopupResult::Dismissed => st.popup = None,
        }
    }

    // The status line.
    status_line(ui, &p, status, shared.as_ref(), sample.as_ref(), s, st);
    out
}

/// The body before anything is searched: what the index holds, what to type.
fn idle(p: &egui::Painter, body: Rect, shared: Option<&Snap>, s: &SearchSettings) {
    let c = crate::theme::colors();
    let n = shared.map_or(0, |x| x.shared.totals.torrents);
    let (head, line) = if n == 0 && s.on {
        (
            // i18n: Search: the empty view while DDM looks for its first torrents
            crate::i18n::t("Looking for torrents..."),
            // i18n: Search: the empty view while the index is still empty: what happens next
            crate::i18n::t(
                "Torrents found on the DHT come into the index as DDM finds them. Type a search to look in what it has found.",
            ),
        )
    } else {
        (
            // i18n: Search: the empty view before a search is typed
            crate::i18n::t("Type a name to search"),
            // i18n: Search: the empty view: where results come from (the torrents DDM found on the DHT, kept on this computer)
            crate::i18n::t(
                "Results come from the torrents DDM found on the DHT, kept on this computer. A magnet link pasted here is looked up by itself.",
            ),
        )
    };
    let x = body.left() + 24.0;
    let y = body.top() + 56.0;
    winui::text_font(p, winui::tahoma_bold(), x, y, head, c.text);
    winui::paragraph(
        p,
        x,
        y + 24.0,
        line,
        c.muted,
        (x + 560.0).min(body.right() - 24.0),
        18.0,
    );
    if n > 0 {
        let held = crate::i18n::fmt(
            // i18n: Search: the empty view: how many torrents can be searched now; {torrents} "12,345 torrents"
            crate::i18n::t("{torrents} on this computer."),
            &[("torrents", &words::torrents(n))],
        );
        winui::text(p, x, y + 82.0, &held, c.muted);
    }
}

/// The body when nothing matched: why, and Look for more (or a hash's lookup).
#[allow(clippy::too_many_arguments)]
fn nothing(
    ui: &mut Ui,
    p: &egui::Painter,
    body: Rect,
    st: &ViewState,
    shared: Option<&Snap>,
    svc: Option<&Service>,
    by_hash: Option<Id>,
    out: &mut Vec<SearchCmd>,
) {
    let c = crate::theme::colors();
    let x = body.left() + 24.0;
    let right = (x + 600.0).min(body.right() - 24.0);
    let mut y = body.top() + 56.0;
    if let Some(hash) = by_hash {
        let state = shared.and_then(|sh| {
            sh.shared
                .lookups
                .iter()
                .find(|(h, _)| *h == hash)
                .map(|(_, l)| l.clone())
        });
        let (head, line) = match state {
            Some(Lookup::Running) => (
                // i18n: Search: a magnet link pasted in the search: DDM asks the DHT for its peers and its files now
                crate::i18n::t("Asking the DHT for this torrent..."),
                // i18n: Search: while a pasted magnet link is looked up: what DDM does
                crate::i18n::t(
                    "Its peers are found on the DHT, and one of them gives its name and files.",
                ),
            ),
            Some(Lookup::NotFound) => (
                // i18n: Search: a pasted magnet link's lookup found no peer that gave its files
                crate::i18n::t("No peer gave this torrent's files"),
                // i18n: Search: after a pasted magnet link's lookup failed: what may help
                crate::i18n::t(
                    "It may have no peers now. Add torrent keeps asking for longer, and its trackers too.",
                ),
            ),
            _ => (
                // i18n: Search: a magnet link pasted in the search that the index doesn't hold
                crate::i18n::t("This torrent isn't in the index"),
                // i18n: Search: a pasted magnet link not in the index: what Look it up does
                crate::i18n::t(
                    "DDM can ask the DHT for it now: its peers give its name and files.",
                ),
            ),
        };
        winui::text_font(p, winui::tahoma_bold(), x, y, head, c.text);
        let n = winui::paragraph(p, x, y + 24.0, line, c.muted, right, 18.0);
        y += 24.0 + 18.0 * n as f32 + 12.0;
        let running = matches!(state, Some(Lookup::Running));
        let w = winui::button_width(p, "Look it up", 96.0);
        if !running
            && winui::button_light(
                ui,
                winui::rect(Rect::from_min_size(pos2(x, y), vec2(w, 25.0))),
                // i18n: Search: the button that asks the DHT for a pasted magnet link's torrent now
                "Look it up",
                ButtonKind::Default,
                false,
            )
            .clicked()
            && let Some(svc) = svc
        {
            svc.fetch(hash);
        }
        let w2 = winui::button_width(p, "Add torrent...", 96.0);
        if winui::button_light(
            ui,
            winui::rect(Rect::from_min_size(
                pos2(x + if running { 0.0 } else { w + 8.0 }, y),
                vec2(w2, 25.0),
            )),
            "Add torrent...",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            out.push(SearchCmd::Add(st.searched.clone().unwrap_or_default()));
        }
        return;
    }
    let what = crate::i18n::fmt(
        // i18n: Search: no result for the words typed; {words} what was typed
        crate::i18n::t("Nothing found for \u{201c}{words}\u{201d} yet"),
        &[("words", st.searched.as_deref().unwrap_or_default())],
    );
    winui::text_font(p, winui::tahoma_bold(), x, y, &what, c.text);
    let n = shared.map_or(0, |sh| sh.shared.totals.torrents);
    let line = crate::i18n::fmt(
        // i18n: Search: why nothing matched: the index holds only what DDM has found so far ({torrents}: "12,345 torrents"); the DHT can't be asked for words
        crate::i18n::t(
            "The index holds {torrents} found so far, and grows while DDM looks at the DHT. The DHT can't be asked for words, so DDM looks at more of it and shows new matches here as they come.",
        ),
        &[("torrents", &words::torrents(n))],
    );
    let lines = winui::paragraph(p, x, y + 24.0, &line, c.muted, right, 18.0);
    y += 24.0 + 18.0 * lines as f32 + 12.0;
    let burst = shared
        .and_then(|sh| sh.shared.burst_until)
        .filter(|t| Instant::now() < *t);
    match burst {
        Some(until) => {
            let mins = until
                .saturating_duration_since(Instant::now())
                .as_secs()
                .div_ceil(60);
            let s = crate::i18n::tn(
                mins,
                // i18n: Search: Look for more runs: DDM looks at more of the DHT; {n} minutes left
                "Looking for more: {n} minute left",
                "Looking for more: {n} minutes left",
            );
            winui::text(p, x, y + 16.0, &s, c.text);
        }
        None => {
            let w = winui::button_width(p, "Look for more", 110.0);
            if winui::button_light(
                ui,
                winui::rect(Rect::from_min_size(pos2(x, y), vec2(w, 25.0))),
                // i18n: Search: the button that looks at more of the DHT now, for ten minutes (new matches show as they come)
                "Look for more",
                ButtonKind::Default,
                false,
            )
            .clicked()
                && let Some(svc) = svc
            {
                svc.look_more();
            }
            // i18n: Search: beside Look for more: how long it looks and what it uses
            let note = crate::i18n::t("For ten minutes, within the speed set in Settings.");
            winui::text_fit(p, x + w + 12.0, y + 17.0, note, c.muted, right);
        }
    }
}

/// The status line: what the crawl does, the index, the speed, and Settings.
fn status_line(
    ui: &mut Ui,
    p: &egui::Painter,
    rc: Rect,
    shared: Option<&Snap>,
    sample: Option<&Sample>,
    s: &SearchSettings,
    st: &mut ViewState,
) {
    let c = crate::theme::colors();
    p.rect_filled(
        winui::rect(Rect::from_min_max(rc.min, pos2(rc.right(), rc.top() + 1.0))),
        0.0,
        c.grid,
    );
    let base = rc.top() + 17.0;
    let (state, torrents, bytes, rate, per_hour) = match (sample, shared) {
        (Some(sm), _) => (sm.state, sm.torrents, sm.bytes, sm.rate, sm.per_hour),
        (None, Some(sh)) => (
            sh.shared.state,
            sh.shared.totals.torrents,
            sh.shared.totals.bytes,
            sh.shared.rate,
            sh.shared.per_hour,
        ),
        _ => (State::Off, 0, 0, 0.0, 0.0),
    };
    let mut parts = vec![
        words::state(if s.on || sample.is_some() {
            state
        } else {
            State::Off
        })
        .to_owned(),
    ];
    parts.push(format!(
        "{} ({})",
        words::torrents(torrents),
        crate::model::size(bytes)
    ));
    if state == State::Crawling {
        parts.push(crate::model::rate(rate));
        if per_hour > 0.0 {
            parts.push(words::per_hour(per_hour));
        }
    }
    let line = parts.join(" \u{00b7} ");
    // i18n: Search: the status line's link to the Search's settings page
    let link = crate::i18n::t("Settings...");
    let lw = winui::text_width(p, link);
    winui::text_fit(
        p,
        rc.left() + PAD,
        base,
        &line,
        c.muted,
        rc.right() - PAD - lw - 16.0,
    );
    if winui::link(ui, p, rc.right() - PAD - lw, base, link, "search-settings") {
        st.page = Page::Setup;
    }
}

/// What the view reads of the service in one frame: a copy, so the service's lock isn't held
/// while it draws.
pub struct Snap {
    pub shared: Shared,
}

impl Service {
    pub fn shared_snapshot(&self) -> Snap {
        Snap {
            shared: self.read(Shared::clone),
        }
    }
}
