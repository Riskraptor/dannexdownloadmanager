//! A dialog's changes put into the live settings (Options → OK, Torrent settings), keeping what
//! changed elsewhere while it was open.

use super::*;

/// The names in `live` (a space-separated list of sites) that `from` didn't have.
fn live_additions<'a>(live: &'a str, from: &str) -> Vec<&'a str> {
    live.split_whitespace()
        .filter(|s| !from.split_whitespace().any(|f| f.eq_ignore_ascii_case(s)))
        .collect()
}

impl Settings {
    /// `live` with the settings a dialog changed (`from` → `to`) put in, field by field: what
    /// changed elsewhere while it was open (the toolbar's Speed Limiter, Torrent settings, the
    /// Categories pane) is kept, not reverted to the copy the dialog started from.
    pub fn merge_changes(live: &Settings, from: &Settings, to: &Settings) -> Settings {
        // Compared as they are, secrets too: sealed (Windows' DPAPI salts each sealing), the
        // same password would differ from itself, and every secret would count as changed by
        // the dialog, putting back its copy over one changed meanwhile.
        let mut merged: Settings = crate::secrets::prepared(|| {
            let value = |s: &Settings| serde_json::to_value(s).unwrap_or_default();
            let (mut out, before, after) = (value(live), value(from), value(to));
            if let (Some(out), Some(before), Some(after)) =
                (out.as_object_mut(), before.as_object(), after.as_object())
            {
                for (k, v) in after {
                    if before.get(k) != Some(v) {
                        out.insert(k.clone(), v.clone());
                    }
                }
            }
            serde_json::from_value(out).unwrap_or_else(|_| to.clone())
        });
        // The lists of sites the browser adds to itself (the button's "Never on <site>", the
        // popup's "Never take downloads from"), edited in the dialog meanwhile too: the dialog's
        // list, with the sites the browser added since it opened.
        let sites = |field: fn(&Settings) -> &String| {
            let added = live_additions(field(live), field(from));
            added.iter().fold(field(to).clone(), |list, site| {
                mdm_ipc::capture::add_site(&list, site)
            })
        };
        if to.video_panel_sites != from.video_panel_sites {
            merged.video_panel_sites = sites(|s| &s.video_panel_sites);
        }
        if to.excluded_sites != from.excluded_sites {
            merged.excluded_sites = sites(|s| &s.excluded_sites);
        }
        merged
    }
}
