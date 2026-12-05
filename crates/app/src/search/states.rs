//! What the Search shows when it has no results to show, each state saying what it is and
//! what to do: before anything is typed (the look for torrents off, with Turn on; the index
//! still growing, how many so far and how fast, with Look for more; no DHT node answering),
//! and when nothing matched (a magnet link's lookup; words: what to try, the filters to drop,
//! the sources asked).

use std::time::Instant;

use egui::{Rect, Ui, pos2, vec2};
use mdm_search::Id;

use crate::winui::{self, ButtonKind};

use super::menu::SearchCmd;
use super::service::{Lookup, Service, Shared, State};
use super::{SearchSettings, words};

const LINE: f32 = 18.0;

/// A heading and its paragraph at `y`; where the next thing goes.
fn say(p: &egui::Painter, x: f32, y: f32, right: f32, head: &str, line: &str) -> f32 {
    let c = crate::theme::colors();
    winui::text_font(p, winui::tahoma_bold(), x, y, head, c.text);
    let n = winui::paragraph(p, x, y + 24.0, line, c.muted, right, LINE);
    y + 24.0 + LINE * n as f32 + 12.0
}

/// A button at (`x`, `y`); whether it was clicked.
fn state_button(
    ui: &mut Ui,
    p: &egui::Painter,
    x: f32,
    y: f32,
    label: &str,
    kind: ButtonKind,
) -> (bool, f32) {
    let w = winui::button_width(p, label, 96.0);
    let clicked = winui::button_light(
        ui,
        winui::rect(Rect::from_min_size(pos2(x, y), vec2(w, 25.0))),
        label,
        kind,
        false,
    )
    .clicked();
    (clicked, w)
}

/// Turn on: the settings with the look for torrents on.
fn turn_on(s: &SearchSettings) -> SearchCmd {
    let mut n = s.clone();
    n.on = true;
    SearchCmd::Set(n)
}

/// "N torrents so far, about M more an hour": how the index grows.
fn growth(sh: &Shared) -> String {
    let n = words::torrents(sh.totals.torrents);
    if sh.per_hour >= 1.0 {
        crate::i18n::fmt(
            // i18n: Search: how the index grows: {torrents} "12,345 torrents" found so far, {rate} "640 found an hour"
            crate::i18n::t("{torrents} on this computer so far, {rate}."),
            &[("torrents", &n), ("rate", &words::per_hour(sh.per_hour))],
        )
    } else {
        crate::i18n::fmt(
            // i18n: Search: how many torrents the index holds; {torrents} "12,345 torrents"
            crate::i18n::t("{torrents} on this computer so far."),
            &[("torrents", &n)],
        )
    }
}

/// Look for more, or how long it still looks.
fn look_more(
    ui: &mut Ui,
    p: &egui::Painter,
    x: f32,
    y: f32,
    right: f32,
    sh: Option<&Shared>,
    svc: Option<&Service>,
) {
    let c = crate::theme::colors();
    let burst = sh
        .and_then(|s| s.burst_until)
        .filter(|t| Instant::now() < *t);
    if let Some(until) = burst {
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
        return;
    }
    // i18n: Search: the button that looks at more of the DHT now, for ten minutes (new matches show as they come)
    let (clicked, w) = state_button(ui, p, x, y, "Look for more", ButtonKind::Default);
    if clicked && let Some(svc) = svc {
        svc.look_more();
    }
    // i18n: Search: beside Look for more: how long it looks and what it uses
    let note = crate::i18n::t("For ten minutes, within the speed set in Settings.");
    winui::text_fit(p, x + w + 12.0, y + 17.0, note, c.muted, right);
}

/// The body before anything is typed.
pub fn idle(
    ui: &mut Ui,
    p: &egui::Painter,
    body: Rect,
    sh: Option<&Shared>,
    s: &SearchSettings,
    svc: Option<&Service>,
    out: &mut Vec<SearchCmd>,
) {
    let x = body.left() + 24.0;
    let right = (x + 600.0).min(body.right() - 24.0);
    let y = body.top() + 56.0;
    let n = sh.map_or(0, |x| x.totals.torrents);
    let state = sh.map_or(State::Off, |x| x.state);
    if !s.on {
        // Off: what the index holds, and Turn on.
        let line = crate::i18n::fmt(
            // i18n: Search: the look for torrents is off: what the index holds ({torrents} "12,345 torrents", found before) and what turning it on does
            crate::i18n::t(
                "The index holds {torrents} found before; type to search them. Turn it on and DDM looks at the DHT for more, within the share set in Settings.",
            ),
            &[("torrents", &words::torrents(n))],
        );
        // i18n: Search: heading when the look for torrents is off
        let y = say(
            p,
            x,
            y,
            right,
            crate::i18n::t("Looking for torrents is off"),
            &line,
        );
        // i18n: Search: the button that turns the look for torrents on (from the empty view)
        if state_button(ui, p, x, y, "Turn on", ButtonKind::Accent).0 {
            out.push(turn_on(s));
        }
        return;
    }
    if state == State::NoNetwork {
        let y = say(
            p,
            x,
            y,
            right,
            words::state(state),
            // i18n: Search: no DHT node answers: what may help
            crate::i18n::t(
                "DDM keeps asking. Check that this computer is online; a firewall or the network may block BitTorrent's UDP traffic. The torrents found before can still be searched.",
            ),
        );
        look_more(ui, p, x, y, right, sh, svc);
        return;
    }
    if n == 0 {
        let line = match state {
            State::Waiting(_) => crate::i18n::fmt(
                // i18n: Search: the index is empty and the look for torrents waits; {why} the reason ("Waiting while downloads run")
                crate::i18n::t("{why}. Torrents come into the index once it goes on."),
                &[("why", words::state(state))],
            ),
            // i18n: Search: the empty view while the index is still empty: what happens next
            _ => crate::i18n::t(
                "Torrents found on the DHT come into the index as DDM finds them, a few hundred an hour on a slow line. Type a search to look in what it has found.",
            )
            .to_owned(),
        };
        // i18n: Search: the empty view while DDM looks for its first torrents
        say(
            p,
            x,
            y,
            right,
            crate::i18n::t("Looking for torrents..."),
            &line,
        );
        return;
    }
    // Growing: how many so far, how fast, and Look for more.
    let mut line = growth(sh.expect("torrents counted"));
    line.push(' ');
    // i18n: Search: the empty view: where results come from; a magnet link pasted is looked up by itself
    line.push_str(crate::i18n::t(
        "A search finds what DDM has seen so far. A magnet link pasted here is looked up by itself.",
    ));
    // i18n: Search: the empty view before a search is typed
    let y = say(
        p,
        x,
        y,
        right,
        crate::i18n::t("Type a name to search"),
        &line,
    );
    look_more(ui, p, x, y, right, sh, svc);
}

/// What `nothing` asked beyond the app's commands.
#[derive(Default)]
pub struct Asked {
    /// Show every type, size and date again.
    pub clear_filters: bool,
}

/// The body when nothing matched `searched`.
#[allow(clippy::too_many_arguments)]
pub fn nothing(
    ui: &mut Ui,
    p: &egui::Painter,
    body: Rect,
    searched: &str,
    filtered: bool,
    sh: Option<&Shared>,
    s: &SearchSettings,
    svc: Option<&Service>,
    by_hash: Option<Id>,
    out: &mut Vec<SearchCmd>,
) -> Asked {
    let mut asked = Asked::default();
    let c = crate::theme::colors();
    let x = body.left() + 24.0;
    let right = (x + 600.0).min(body.right() - 24.0);
    let y = body.top() + 56.0;
    if let Some(hash) = by_hash {
        by_hash_state(ui, p, x, y, right, hash, searched, sh, svc, out);
        return asked;
    }
    let head = crate::i18n::fmt(
        // i18n: Search: no result for the words typed; {words} what was typed
        crate::i18n::t("Nothing found for \u{201c}{words}\u{201d} yet"),
        &[("words", searched)],
    );
    let n = sh.map_or(0, |x| x.totals.torrents);
    let mut line = crate::i18n::fmt(
        // i18n: Search: why nothing matched: the index holds only what DDM has found so far ({torrents}: "12,345 torrents"); the DHT can't be asked for words
        crate::i18n::t(
            "The index holds {torrents} found so far; the DHT can't be asked for words, so a search finds only what DDM has seen.",
        ),
        &[("torrents", &words::torrents(n))],
    );
    line.push(' ');
    line.push_str(if filtered {
        // i18n: Search: nothing matched with filters on: what to try
        crate::i18n::t("Try without the filters, with fewer or shorter words, or another spelling.")
    } else {
        // i18n: Search: nothing matched: what to try
        crate::i18n::t(
            "Try fewer or shorter words, or another spelling; a magnet link finds its torrent at once.",
        )
    });
    let mut y = say(p, x, y, right, &head, &line);
    if let Some(src) = sources_line(sh) {
        let k = winui::paragraph(p, x, y - 4.0, &src, c.muted, right, LINE);
        y += LINE * k as f32 + 8.0;
    }
    let mut bx = x;
    if filtered {
        // i18n: Search: the button that clears the type, size and date filters
        let (clicked, w) = state_button(ui, p, bx, y, "Show everything", ButtonKind::Normal);
        asked.clear_filters = clicked;
        bx += w + 8.0;
    }
    if !s.on {
        // i18n: Search: the button that turns the look for torrents on (nothing found while it is off)
        let (clicked, _) = state_button(ui, p, bx, y, "Turn on", ButtonKind::Accent);
        if clicked {
            out.push(turn_on(s));
        }
        // i18n: Search: beside Turn on, when nothing matched while the look for torrents is off
        let note = crate::i18n::t("Looking for torrents is off: the index doesn't grow.");
        winui::text_fit(p, bx + 110.0, y + 17.0, note, c.muted, right);
        return asked;
    }
    if bx > x {
        y += 33.0;
    }
    look_more(ui, p, x, y, right, sh, svc);
    asked
}

/// A magnet link or hash pasted that the index doesn't hold: its lookup on the DHT.
#[allow(clippy::too_many_arguments)]
fn by_hash_state(
    ui: &mut Ui,
    p: &egui::Painter,
    x: f32,
    y: f32,
    right: f32,
    hash: Id,
    searched: &str,
    sh: Option<&Shared>,
    svc: Option<&Service>,
    out: &mut Vec<SearchCmd>,
) {
    let state = sh.and_then(|s| {
        s.lookups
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
            crate::i18n::t("DDM can ask the DHT for it now: its peers give its name and files."),
        ),
    };
    let y = say(p, x, y, right, head, line);
    let running = matches!(state, Some(Lookup::Running));
    let mut bx = x;
    if !running {
        // i18n: Search: the button that asks the DHT for a pasted magnet link's torrent now
        let (clicked, w) = state_button(ui, p, bx, y, "Look it up", ButtonKind::Default);
        if clicked && let Some(svc) = svc {
            svc.fetch(hash);
        }
        bx += w + 8.0;
    }
    if state_button(ui, p, bx, y, "Add torrent...", ButtonKind::Normal).0 {
        out.push(SearchCmd::Add(searched.to_owned()));
    }
}

/// What the sources gave for this search: "Also asked: Internet Archive (3), Jackett (no
/// answer)". None when none is on.
pub fn sources_line(sh: Option<&Shared>) -> Option<String> {
    let e = sh?.extra.as_ref()?;
    if e.sources.is_empty() {
        return None;
    }
    let parts: Vec<String> = e
        .sources
        .iter()
        .map(|(name, o)| {
            let what = match o {
                // i18n: Search: a source (an indexer, the Internet Archive) still being asked
                super::sources::Outcome::Asking => crate::i18n::t("asking...").to_owned(),
                super::sources::Outcome::Found(n) => crate::i18n::tn(
                    *n as u64,
                    // i18n: Search: what a source gave for the search; {n} results
                    "{n} result",
                    "{n} results",
                ),
                super::sources::Outcome::Failed(why) => crate::i18n::fmt(
                    // i18n: Search: a source gave nothing; {why} what it said ("no answer", "HTTP 401")
                    crate::i18n::t("failed: {why}"),
                    &[("why", why)],
                ),
            };
            format!("{} ({what})", crate::i18n::isolate(name))
        })
        .collect();
    Some(crate::i18n::fmt(
        // i18n: Search: the sources asked beside the index; {list} "Internet Archive (3 results), Jackett (failed: no answer)"
        crate::i18n::t("Also asked: {list}"),
        &[("list", &parts.join(", "))],
    ))
}
