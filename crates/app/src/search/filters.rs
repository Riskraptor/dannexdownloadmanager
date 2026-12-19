//! The filters under the search box: the type, the size, when it was found. Each a drop-down
//! whose first choice is "any"; the results are asked again when one changes.

use egui::{Rect, Ui, pos2, vec2};
use mdm_search::{Filters, Kind};
use serde::{Deserialize, Serialize};

use crate::winui;

use super::words;

const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;

/// The filters chosen (indexes into each drop-down's choices; kept with a saved search, so a new
/// choice goes at the end of its list).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Chosen {
    /// 0: every type; else `Kind::ALL[i - 1]`.
    pub kind: usize,
    pub size: usize,
    pub added: usize,
}

/// The size choices: (min, max) bytes.
const SIZES: [(u64, u64); 5] = [
    (0, u64::MAX),
    (0, 100 * MB),
    (100 * MB, GB),
    (GB, 10 * GB),
    (10 * GB, u64::MAX),
];

/// How far back "found" goes, seconds (0: any time).
const ADDED: [i64; 4] = [0, 86_400, 7 * 86_400, 30 * 86_400];

fn size_labels() -> [&'static str; 5] {
    [
        // i18n: Search: the Size filter's first choice: no limit on a torrent's size
        crate::i18n::t("Any size"),
        // i18n: Search: the Size filter: torrents smaller than 100 MB
        crate::i18n::t("Under 100 MB"),
        // i18n: Search: the Size filter: torrents from 100 MB to 1 GB
        crate::i18n::t("100 MB to 1 GB"),
        // i18n: Search: the Size filter: torrents from 1 GB to 10 GB
        crate::i18n::t("1 GB to 10 GB"),
        // i18n: Search: the Size filter: torrents bigger than 10 GB
        crate::i18n::t("Over 10 GB"),
    ]
}

fn added_labels() -> [&'static str; 4] {
    [
        // i18n: Search: the Found filter's first choice: torrents found at any time
        crate::i18n::t("Found any time"),
        // i18n: Search: the Found filter: torrents DDM found in the last 24 hours
        crate::i18n::t("Found today"),
        // i18n: Search: the Found filter: torrents DDM found in the last 7 days
        crate::i18n::t("Found this week"),
        // i18n: Search: the Found filter: torrents DDM found in the last 30 days
        crate::i18n::t("Found this month"),
    ]
}

fn kind_labels() -> Vec<&'static str> {
    // i18n: Search: the Type filter's first choice: torrents of every type
    let mut v = vec![crate::i18n::t("All types")];
    v.extend(Kind::ALL.iter().map(|k| words::kind(*k)));
    v
}

impl Chosen {
    /// As the index's filters, `now` (Unix seconds) for "found since".
    pub fn filters(&self, adult: bool, now: i64) -> Filters {
        let (min_size, max_size) = SIZES[self.size.min(SIZES.len() - 1)];
        let back = ADDED[self.added.min(ADDED.len() - 1)];
        Filters {
            kinds: match self.kind {
                0 => Vec::new(),
                i => Kind::ALL.get(i - 1).copied().into_iter().collect(),
            },
            min_size,
            max_size,
            since: if back > 0 { now - back } else { 0 },
            adult,
        }
    }
}

/// The drop-downs from English x `left` along `y` (h 23), each as wide as its widest choice.
/// True when one changed. Returns where they end, too.
pub fn row(ui: &mut Ui, left: f32, y: f32, st: &mut Chosen, enabled: bool) -> (bool, f32) {
    let p = ui.painter().clone();
    let mut x = left;
    let mut changed = false;
    let kinds = kind_labels();
    let sizes = size_labels();
    let added = added_labels();
    let lists: [(&[&str], &mut usize, &str); 3] = [
        (&kinds, &mut st.kind, "search-filter-kind"),
        (&sizes, &mut st.size, "search-filter-size"),
        (&added, &mut st.added, "search-filter-added"),
    ];
    for (items, at, id) in lists {
        let w = winui::combo_fit_width(&p, items, 96.0, 220.0);
        let rc = winui::rect(Rect::from_min_size(pos2(x, y), vec2(w, 23.0)));
        if let Some(i) = winui::combo_light(ui, rc, items, *at, enabled, id)
            && i != *at
        {
            *at = i;
            changed = true;
        }
        x += w + 8.0;
    }
    (changed, x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choices_become_the_indexs_filters() {
        let now = 1_000_000;
        let any = Chosen::default().filters(false, now);
        assert_eq!(any, Filters::default());
        let f = Chosen {
            kind: 1,
            size: 3,
            added: 2,
        }
        .filters(true, now);
        assert_eq!(f.kinds, vec![Kind::Video]);
        assert_eq!((f.min_size, f.max_size), (GB, 10 * GB));
        assert_eq!(f.since, now - 7 * 86_400);
        assert!(f.adult);
        assert_eq!(kind_labels().len(), Kind::ALL.len() + 1);
    }
}
