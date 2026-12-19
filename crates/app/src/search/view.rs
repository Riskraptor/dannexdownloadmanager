//! The Search in the list's place: the search box (searched as it is typed), the filters and
//! the count, the results (the index's and the sources', merged) with the selected one's
//! details beside them, what shows instead when there are none (`states`), and the status line
//! (what the crawl does, the index's size, its share, Settings). Before it was ever turned on,
//! and from Settings, its own page (`setup`) instead. Laid out in English coordinates and
//! mirrored in a right-to-left interface, as the list is.

use std::time::{Duration, Instant};

use egui::{Pos2, Rect, Ui, pos2, vec2};
use mdm_search::index::query;
use mdm_search::{Details, Hit, Id, Order};

use crate::chrome::{MenuKind, PopupResult};
use crate::winui;

use super::menu::{self, Pick, SearchCmd};
use super::sample::Sample;
use super::service::{Files, Service, Shared, State};
use super::{SearchSettings, details, filters, results, saved, setup, states, words};

/// How long typing rests before the sources (indexers, the Archive) are asked: the index on
/// this computer answers each key at once (item 21: typing waited this long for any result).
const TYPED_REST: Duration = Duration::from_millis(200);
/// A search shown is run again when the crawl found more, at most this often.
const LIVE_EVERY: Duration = Duration::from_secs(5);

const PAD: f32 = 12.0;
const BAR_H: f32 = 84.0;
const STATUS_H: f32 = 26.0;
/// Where the saved searches begin on the first page, under its own words and button.
const SAVED_AT: f32 = 216.0;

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
    /// The generation that first asked for the words shown (or their filters, order): until
    /// its answer comes they are on their way, and the rows to come show as bones.
    asked_words: u64,
    asked_at: Option<Instant>,
    typed_at: Option<Instant>,
    chosen: filters::Chosen,
    adult: bool,
    order: Order,
    descending: bool,
    rows: winui::RowList,
    pane: details::PaneState,
    selected: Option<Id>,
    details_asked: Option<Id>,
    /// The result whose whole list of files was asked of its peers.
    files_asked: Option<Id>,
    /// The right-click menu: the result's hash and link, where, its serial, playable.
    popup: Option<(Id, String, String, Pos2, u64, bool)>,
    serial: u64,
    pub page: Page,
    setup: setup::SetupState,
    pub sample: Option<Sample>,
    /// When films are looked up (Movies' settings, the app's at every pass).
    pub films: crate::films::Ask,
    /// With the sample: the results on their way (`/show search:looking`), the selected
    /// one's swarm being asked (`search:details`, its details on their way too).
    pub sample_looking: bool,
    pub sample_checking: bool,
    /// The box takes the keys when the view first shows.
    focused_once: bool,
    /// What the box holds after the next pass's keys, as if typed (`/show search:type:WORDS`,
    /// off the screens: tools/lab/instant.ps1 times a word typed without the keyboard).
    pub typed: Option<String>,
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

    /// Run the search now (Enter, a filter, a sort, the typing rested), the sources asked too.
    fn ask(&mut self, svc: Option<&Service>, s: &SearchSettings) {
        self.typed_at = None;
        self.ask_with(svc, s, true);
        self.asked_words = self.generation;
    }

    /// The typing rested on words the index was already asked for: only the sources are left.
    fn rested(&mut self, svc: Option<&Service>, s: &SearchSettings) {
        let text = self.text.trim().to_owned();
        if self.searched.as_deref() != Some(text.as_str()) || query::hash_of(&text).is_some() {
            return self.ask(svc, s);
        }
        self.typed_at = None;
        if let Some(svc) = svc {
            let filters = self.chosen.filters(s.adult, mdm_search::crawler::now());
            svc.sources(self.generation, &text, filters);
        }
    }

    /// Ask the index (and the sources when `sources`) for the words in the box.
    fn ask_with(&mut self, svc: Option<&Service>, s: &SearchSettings, sources: bool) {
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
            self.asked_words = self.generation;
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
                None => svc.search(
                    self.generation,
                    &text,
                    filters,
                    (self.order, self.descending),
                    sources,
                ),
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
    later: &crate::movies::Later,
    saved: &mut saved::List,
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
    if let Some(typed) = st.typed.take() {
        st.text = typed;
    }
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
    if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        st.text.clear();
    }
    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if st.text != before && !enter {
        // Each key asks the index at once; the sources wait for the typing to rest.
        st.typed_at = Some(Instant::now());
        if query::hash_of(st.text.trim()).is_none() {
            st.ask_with(svc, s, false);
        }
    }
    let rest_over = st.typed_at.is_some_and(|t| t.elapsed() >= TYPED_REST);
    if enter {
        st.ask(svc, s);
    } else if rest_over {
        st.rested(svc, s);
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
    let mut hits: Vec<Hit> = match (by_hash, &shared) {
        (Some(h), Some(sh)) => sh
            .shared
            .details
            .iter()
            .filter(|d| d.hit.hash == h)
            .map(|d| d.hit.clone())
            .collect(),
        _ => answer.as_ref().map(|a| a.0.clone()).unwrap_or_default(),
    };
    // The sources' results join the index's (a torrent both have shows once, the index's),
    // all in the order asked.
    let mut total = answer.as_ref().map_or(hits.len(), |a| a.1.max(hits.len()));
    if let (Some(sh), None, true) = (&shared, by_hash, st.searched.is_some())
        && let Some(e) = &sh.shared.extra
        && !e.hits.is_empty()
    {
        let before = hits.len();
        for h in &e.hits {
            if !hits.iter().any(|x| x.hash == h.hash) {
                hits.push(h.clone());
            }
        }
        total += hits.len() - before;
        mdm_search::index::search::sort(&mut hits, st.order, st.descending);
    }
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
    // Told about new ones: a tick beside the filters, where there is room before the count.
    if let Some(words) = st.searched.clone()
        && by_hash.is_none()
        && sample.is_none()
    {
        let mut on = saved.has(&words, st.chosen);
        // i18n: Search: a box to tick beside the filters: DDM notifies when it finds new torrents for the words searched now; keep it short
        let label = crate::i18n::mark("Tell me about new ones");
        let count = words::results(hits.len(), total);
        let end = bar.right() - PAD - winui::text_width(&p, &count) - 16.0;
        if winui::checkbox_caption_end(&p, fx + 12.0, label) <= end
            && winui::checkbox_light(ui, pos2(fx + 8.0, fy + 5.0), &mut on, label, true).clicked()
        {
            saved.toggle(&words, st.chosen, now);
        }
        if !hits.is_empty() {
            saved.looked(&words, st.chosen, now);
        }
    }

    // A search shown is asked again when the crawl found more (results come as it finds them).
    if let (Some(sh), Some(_)) = (&shared, &st.searched) {
        let found_more = sh
            .shared
            .answer
            .as_ref()
            .is_some_and(|a| a.indexed < sh.shared.counters.indexed);
        if found_more && st.asked_at.is_none_or(|t| t.elapsed() >= LIVE_EVERY) && by_hash.is_none()
        {
            let (keep_sel, keep_rows, keep_words) = (st.selected, st.rows, st.asked_words);
            st.ask(svc, s);
            st.selected = keep_sel;
            st.rows = keep_rows;
            // The same words asked again: what shows stays until the new answer.
            st.asked_words = keep_words;
        }
    }

    // The answer to the text searched now is drawn below: the search's result (instant.rs).
    if let (Some(sh), Some(_)) = (&shared, &st.searched)
        && sh
            .shared
            .answer
            .as_ref()
            .is_some_and(|a| a.generation == st.generation)
    {
        crate::instant::result_once("the search's answer drawn");
    }
    // The words asked not answered yet (the index's answer to them, not the sources').
    let pending = st.searched.is_some()
        && by_hash.is_none()
        && match (&sample, &shared) {
            (Some(_), _) => st.sample_looking,
            (None, Some(sh)) => sh
                .shared
                .answer
                .as_ref()
                .is_none_or(|a| a.generation < st.asked_words),
            (None, None) => false,
        };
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
        states::idle(
            ui,
            &p,
            body,
            shared.as_ref().map(|x| &x.shared),
            s,
            svc,
            &mut out,
        );
        let under = Rect::from_min_max(
            pos2(body.left() + 24.0, body.top() + SAVED_AT),
            pos2(
                (body.left() + 624.0).min(body.right() - 24.0),
                body.bottom(),
            ),
        );
        if !saved.list.is_empty() && under.height() > 60.0 {
            match saved::show(ui, under, &saved.list) {
                Some(saved::Asked::Run(one)) => {
                    (st.text, st.chosen) = (one.words, one.chosen);
                    st.ask(svc, s);
                }
                Some(saved::Asked::Remove(one)) => saved.toggle(&one.words, one.chosen, now),
                None => {}
            }
        }
    } else if hits.is_empty() && pending {
        // The rows to come under the table's header: nothing for a quick answer, bones fading
        // in for a slower one (item 27), never "Nothing found" before the index answered.
        let table = Rect::from_min_max(
            pos2(body.left() + PAD, body.top()),
            pos2(body.right() - PAD, body.bottom() - 6.0),
        );
        if let Some(alpha) = crate::loading::shown(ui, egui::Id::unique("search-looking"), true) {
            let ev = results::show(ui, table, &[], &mut st.rows, st.order, st.descending, now);
            results::skeleton(ui, table, alpha);
            if let Some(sort) = ev.sort {
                let (o, d) = results::sorted_by((st.order, st.descending), sort);
                st.order = o;
                st.descending = d;
                st.ask(svc, s);
            }
        }
    } else if hits.is_empty() {
        let filtered = st.chosen != filters::Chosen::default();
        let asked = states::nothing(
            ui,
            &p,
            body,
            st.searched.as_deref().unwrap_or_default(),
            filtered,
            shared.as_ref().map(|x| &x.shared),
            s,
            svc,
            by_hash,
            &mut out,
        );
        if asked.clear_filters {
            st.chosen = filters::Chosen::default();
            st.ask(svc, s);
        }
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
            out.push(SearchCmd::Add(menu::link_of(h)));
        }
        if let Some((i, at)) = ev.context
            && let Some(h) = hits.get(i)
        {
            st.selected = Some(h.hash);
            st.serial += 1;
            let playable = details_of(h).map_or(
                matches!(h.kind, mdm_search::Kind::Video | mdm_search::Kind::Audio),
                |d| details::playable(&d),
            );
            let link = menu::link_of(h);
            st.popup = Some((h.hash, h.name.clone(), link, at, st.serial, playable));
        }
        // The selected one's details asked for once (a source's result has none here).
        let selected_local = selected_hit.as_ref().filter(|h| h.source.is_none());
        if let (Some(h), Some(svc)) = (selected_local, svc)
            && st.details_asked != Some(h.hash)
        {
            st.details_asked = Some(h.hash);
            st.pane = details::PaneState::default();
            svc.details(h.hash);
        }
        if let (Some(pane), Some(h)) = (pane, selected_hit) {
            let d = details_of(&h);
            // The index keeps its first files only: the whole list asked of its peers, once.
            if let (Some(d), Some(svc)) = (&d, svc)
                && d.partial()
                && st.files_asked != Some(h.hash)
            {
                st.files_asked = Some(h.hash);
                svc.files(h.hash);
            }
            // The index's newer word on it (a swarm just checked) over the search's.
            let hit = d.as_ref().map_or(h.clone(), |d| d.hit.clone());
            let hit = Hit {
                source: h.source.clone(),
                link: h.link.clone(),
                ..hit
            };
            let checking = shared
                .as_ref()
                .is_some_and(|sh| sh.shared.checking.contains(&h.hash))
                || sample.is_some() && st.sample_checking;
            let files: Option<Files> = shared.as_ref().and_then(|sh| {
                sh.shared
                    .files
                    .as_ref()
                    .filter(|(x, _)| *x == h.hash)
                    .map(|(_, f)| f.clone())
            });
            let shown = details::Shown {
                hit: &hit,
                details: d.as_ref(),
                files: files.as_ref(),
                checking,
                now,
                films: st.films,
            };
            let a = details::show(ui, pane, shown, &mut st.pane);
            let link = menu::link_of(&h);
            if a.add {
                out.push(SearchCmd::Add(link.clone()));
            }
            if a.watch {
                out.push(SearchCmd::Watch(link.clone()));
            }
            if a.copy {
                out.push(SearchCmd::Copy(link));
            }
            out.extend(a.page.map(SearchCmd::Page));
            if a.check
                && let Some(svc) = svc
            {
                svc.check_swarm(h.hash);
            }
        }
    }

    // A result's right-click menu.
    if let Some((hash, name, link, at, serial, playable)) = st.popup.clone() {
        let saved = later.has(&crate::movies::What::Torrent {
            hash: hash.hex(),
            link: link.clone(),
        });
        let entries = menu::entries(&hash, &name, &link, playable, saved);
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
        if per_hour > 0.0 {
            parts.push(words::per_hour(per_hour));
        }
        // The speed said for what it is: the look's own traffic, of its share (alone, it read
        // as a download's).
        match shared.filter(|x| x.shared.rate_now > 0) {
            Some(sh) => parts.push(words::traffic(rate, sh.shared.rate_now, sh.shared.set_rate)),
            None => parts.push(words::traffic(rate, s.rate(), s.rate())),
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
