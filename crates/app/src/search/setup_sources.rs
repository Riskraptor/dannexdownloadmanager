//! The Search's settings page, its sources beyond the DHT (`sources.rs`), in a card of their
//! own: the Internet Archive (a tick) and the person's own Torznab indexers (Jackett, Prowlarr),
//! each a name, its feed's address and its API key (kept in the system's keychain), on or off,
//! removed with a click. Both off until the person adds or ticks them.

use egui::{Rect, Ui, pos2, vec2};

use crate::winui::{self, ButtonKind};

use super::SearchSettings;
use super::setup::{Col, Page, card, para};
use super::sources::Indexer;

/// The indexer being added, as typed.
#[derive(Default)]
pub struct Adding {
    name: String,
    url: String,
    key: String,
}

/// The sources' card from `col.y`; where the page goes on.
pub(super) fn show(
    ui: &mut Ui,
    page: &Page,
    col: Col,
    next: &mut SearchSettings,
    adding: &mut Adding,
) -> f32 {
    // i18n: Search: the settings page's heading over the sources searched beside the DHT's torrents
    let head = crate::i18n::t("Also search");
    card(page, col, head, |at| {
        let c = crate::theme::colors();
        let p = &page.p;
        para(
            page,
            at,
            // i18n: Search: the settings page: what the sources beside the DHT are (the Internet Archive's legal torrents, the person's own indexers); DDM only asks them, shares nothing
            crate::i18n::t(
                "Asked beside the index when you search, off until you choose them. DDM only asks them what you typed.",
            ),
            c.muted,
            10.0,
        );
        let left = at.left;
        let check = |y: f32| Rect::from_min_size(pos2(left, y + 2.0), vec2(13.0, 16.0));
        if page.inside(check(at.y)) {
            winui::checkbox_light_until(
                ui,
                pos2(at.left, at.y + 2.0),
                &mut next.archive,
                // i18n: Search: the settings page's checkbox: the Internet Archive's public search is asked too (films, music, books and programs there, all with torrents)
                "The Internet Archive (public domain and open works)",
                true,
                Some(at.right),
            );
        }
        at.y += 28.0;

        // The person's indexers.
        let mut remove = None;
        // i18n: Search: the settings page's link beside an indexer: removes it (its API key too)
        let rm = crate::i18n::t("Remove");
        let rm_w = winui::text_width(p, rm);
        for (i, ix) in next.indexers.iter_mut().enumerate() {
            if page.inside(check(at.y)) {
                let label = format!(
                    "{} \u{2014} {}",
                    crate::i18n::isolate(ix.name.trim()),
                    crate::i18n::isolate(ix.url.trim())
                );
                let mut on = ix.on;
                winui::checkbox_light_until(
                    ui,
                    pos2(at.left, at.y + 2.0),
                    &mut on,
                    &label,
                    true,
                    Some(at.right - rm_w - 12.0),
                );
                ix.on = on;
                let link_x = at.right - rm_w;
                if winui::link(ui, p, link_x, at.y + 13.0, rm, &format!("search-ix-rm-{i}")) {
                    remove = Some(i);
                }
            }
            at.y += 26.0;
        }
        if let Some(i) = remove {
            next.indexers.remove(i);
        }

        // Adding one: a name, the feed's address, the key.
        at.y += 6.0;
        para(
            page,
            at,
            // i18n: Search: the settings page: how to add a Torznab indexer the person runs (Jackett's "Copy Torznab Feed", Prowlarr's feed address) with its API key
            crate::i18n::t(
                "Your own Torznab indexer (Jackett, Prowlarr): its feed's address and its API key, as Jackett's \u{201c}Copy Torznab Feed\u{201d} gives them.",
            ),
            c.muted,
            10.0,
        );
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
        // The labels beside their boxes while the boxes keep room for an address; else above.
        let beside = at.width() - label_w - 10.0 >= 180.0;
        let box_x = if beside {
            at.left + label_w + 10.0
        } else {
            at.left
        };
        for (label, value, secret) in fields {
            winui::text_fit(p, at.left, at.y + 15.0, label, c.text, at.right);
            if !beside {
                at.y += 22.0;
            }
            let field = Rect::from_min_max(pos2(box_x, at.y), pos2(at.right, at.y + 23.0));
            if page.inside(field) {
                if secret {
                    winui::password_light(ui, winui::rect(field), value, true);
                } else {
                    winui::edit_light(ui, winui::rect(field), value, true, false);
                }
            }
            at.y += 31.0;
        }
        let ok = super::sources::torznab_url(&adding.url, &adding.key, "x").is_some()
            && !adding.key.trim().is_empty();
        let w = winui::button_width(p, "Add indexer", 96.0);
        let button = Rect::from_min_size(pos2(box_x, at.y), vec2(w, 25.0));
        if page.inside(button)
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
        at.y += 25.0;
    })
}
