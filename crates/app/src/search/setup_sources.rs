//! The Search's settings page, its sources beyond the DHT (`sources.rs`): the Internet Archive
//! (a tick) and the person's own Torznab indexers (Jackett, Prowlarr), each a name, its feed's
//! address and its API key (kept in the system's keychain), on or off, removed with a click.
//! Both off until the person adds or ticks them.

use egui::{Rect, Ui, pos2, vec2};

use crate::winui::{self, ButtonKind};

use super::SearchSettings;
use super::sources::Indexer;

const LINE: f32 = 18.0;

/// The indexer being added, as typed.
#[derive(Default)]
pub struct Adding {
    name: String,
    url: String,
    key: String,
}

/// The sources part of the page from `y`, between `left` and `right`; `inside`: whether a
/// control there is shown (scrolled into the page). Where the page goes on.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    p: &egui::Painter,
    left: f32,
    right: f32,
    mut y: f32,
    inside: &dyn Fn(Rect) -> bool,
    next: &mut SearchSettings,
    adding: &mut Adding,
) -> f32 {
    let c = crate::theme::colors();
    // i18n: Search: the settings page's heading over the sources searched beside the DHT's torrents
    winui::text_font(
        p,
        winui::tahoma_bold(),
        left,
        y + 14.0,
        crate::i18n::t("Also search"),
        c.text,
    );
    y += 24.0;
    let n = winui::paragraph(
        p,
        left,
        y + 12.0,
        // i18n: Search: the settings page: what the sources beside the DHT are (the Internet Archive's legal torrents, the person's own indexers); DDM only asks them, shares nothing
        crate::i18n::t(
            "Asked beside the index when you search, off until you choose them. DDM only asks them what you typed.",
        ),
        c.muted,
        right,
        LINE,
    );
    y += LINE * n as f32 + 8.0;
    let check = |y: f32| Rect::from_min_size(pos2(left, y), vec2(13.0, 16.0));
    if inside(check(y)) {
        winui::checkbox_light(
            ui,
            pos2(left, y),
            &mut next.archive,
            // i18n: Search: the settings page's checkbox: the Internet Archive's public search is asked too (films, music, books and programs there, all with torrents)
            "The Internet Archive (public domain and open works)",
            true,
        );
    }
    y += 26.0;

    // The person's indexers.
    let mut remove = None;
    for (i, ix) in next.indexers.iter_mut().enumerate() {
        if inside(check(y)) {
            let label = format!(
                "{} \u{2014} {}",
                crate::i18n::isolate(ix.name.trim()),
                crate::i18n::isolate(ix.url.trim())
            );
            let mut on = ix.on;
            winui::checkbox_light(ui, pos2(left, y), &mut on, &label, true);
            ix.on = on;
            // i18n: Search: the settings page's link beside an indexer: removes it (its API key too)
            let rm = crate::i18n::t("Remove");
            let w = winui::text_width(p, rm);
            if winui::link(ui, p, right - w, y + 12.0, rm, &format!("search-ix-rm-{i}")) {
                remove = Some(i);
            }
        }
        y += 24.0;
    }
    if let Some(i) = remove {
        next.indexers.remove(i);
    }

    // Adding one: a name, the feed's address, the key.
    y += 4.0;
    let n = winui::paragraph(
        p,
        left,
        y + 12.0,
        // i18n: Search: the settings page: how to add a Torznab indexer the person runs (Jackett's "Copy Torznab Feed", Prowlarr's feed address) with its API key
        crate::i18n::t(
            "Your own Torznab indexer (Jackett, Prowlarr): its feed's address and its API key, as Jackett's \u{201c}Copy Torznab Feed\u{201d} gives them.",
        ),
        c.muted,
        right,
        LINE,
    );
    y += LINE * n as f32 + 8.0;
    let fields: [(&str, &mut String, bool); 3] = [
        // i18n: Search: the settings page: the name shown beside an indexer's results (a box follows)
        (crate::i18n::t("Name:"), &mut adding.name, false),
        // i18n: Search: the settings page: an indexer's Torznab feed address (a box follows)
        (crate::i18n::t("Feed address:"), &mut adding.url, false),
        // i18n: Search: the settings page: an indexer's API key (a box follows; kept in the system's keychain)
        (crate::i18n::t("API key:"), &mut adding.key, true),
    ];
    let label_w = fields
        .iter()
        .map(|(l, _, _)| winui::text_width(p, l))
        .fold(0.0, f32::max);
    for (label, value, secret) in fields {
        let field = Rect::from_min_max(pos2(left + label_w + 10.0, y), pos2(right, y + 21.0));
        if inside(field) {
            winui::text(p, left, y + 15.0, label, c.text);
            if secret {
                winui::password_light(ui, winui::rect(field), value, true);
            } else {
                winui::edit_light(ui, winui::rect(field), value, true, false);
            }
        }
        y += 27.0;
    }
    let ok = super::sources::torznab_url(&adding.url, &adding.key, "x").is_some()
        && !adding.key.trim().is_empty();
    let w = winui::button_width(p, "Add indexer", 96.0);
    let button = Rect::from_min_size(pos2(left + label_w + 10.0, y), vec2(w, 23.0));
    if inside(button)
        && winui::button_light(
            ui,
            winui::rect(button),
            // i18n: Search: the settings page's button: adds the Torznab indexer typed above
            "Add indexer",
            if ok {
                ButtonKind::Normal
            } else {
                ButtonKind::Disabled
            },
            false,
        )
        .clicked()
        && ok
    {
        next.indexers.push(Indexer {
            name: adding.name.trim().to_owned(),
            url: adding.url.trim().to_owned(),
            key: adding.key.trim().to_owned(),
            on: true,
        });
        *adding = Adding::default();
    }
    y + 23.0 + 16.0
}
