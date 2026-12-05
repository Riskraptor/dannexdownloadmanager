use std::time::Duration;

use egui::{Rect, pos2};

use super::bones::{row_bones, sweep_at};
use super::*;

/// Nothing shows before SHOW_AFTER; then the signs fade in over FADE_IN, or show whole at once
/// with less motion.
#[test]
fn a_short_wait_shows_nothing_and_a_longer_one_fades_in() {
    assert_eq!(shown_after(Duration::from_millis(40), false), None);
    assert_eq!(
        shown_after(SHOW_AFTER - Duration::from_millis(1), true),
        None
    );
    assert_eq!(shown_after(SHOW_AFTER, false), Some(0.0));
    let half = shown_after(SHOW_AFTER + FADE_IN / 2, false).unwrap();
    assert!((half - 0.5).abs() < 0.01, "{half}");
    assert_eq!(shown_after(SHOW_AFTER + FADE_IN * 3, false), Some(1.0));
    assert_eq!(shown_after(SHOW_AFTER, true), Some(1.0));
}

/// The sheen sweeps from 0 to 1, eased, then rests.
#[test]
fn the_sheen_sweeps_and_rests() {
    assert_eq!(sweep_at(0.0), Some(0.0));
    let mid = sweep_at(0.6).unwrap();
    assert!((mid - 0.5).abs() < 0.01, "{mid}");
    assert!(sweep_at(0.3).unwrap() < 0.25, "eased in");
    assert_eq!(sweep_at(1.5), None, "resting");
    assert!(sweep_at(1.91).unwrap() < 0.01, "the next sweep");
}

/// Skeleton rows: one per row height (at most a screenful's few), a text line's width varies from
/// row to row, the ones at the end keep to the trailing edge, and the whole is mirrored in RTL.
#[test]
fn skeleton_rows_take_their_columns_places() {
    let area = Rect::from_min_max(pos2(100.0, 50.0), pos2(400.0, 152.0));
    let cols = [
        Col::icon(4.0, 16.0),
        Col::text(24.0, 200.0),
        Col::end(6.0, 48.0),
    ];
    let ltr = row_bones(area, 17.0, &cols, false);
    assert_eq!(ltr.len(), 6 * 3, "102 / 17 rows");
    let (icon, _) = ltr[0];
    assert_eq!(
        (icon.left(), icon.width(), icon.height()),
        (104.0, 16.0, 16.0)
    );
    let (size, _) = ltr[2];
    assert_eq!(size.right(), 394.0);
    let widths: Vec<f32> = ltr
        .iter()
        .skip(1)
        .step_by(3)
        .map(|(r, _)| r.width())
        .collect();
    assert!(widths.windows(2).any(|w| w[0] != w[1]), "{widths:?}");
    assert!(widths.iter().all(|w| *w <= 200.0));
    // Fading towards the bottom.
    assert!(ltr[0].1 > ltr[15].1);
    let rtl = row_bones(area, 17.0, &cols, true);
    assert_eq!(rtl[0].0.right(), 396.0);
    assert_eq!(rtl[2].0.left(), 106.0);
    // In a narrow list a name's bone stops short of the size's.
    let narrow = Rect::from_min_max(pos2(0.0, 0.0), pos2(200.0, 40.0));
    let bones = row_bones(narrow, 17.0, &cols, false);
    assert!(bones[1].0.right() + 12.0 <= bones[2].0.left(), "{bones:?}");
    // A tall list draws a screenful's rows, not thousands.
    let tall = Rect::from_min_max(pos2(0.0, 0.0), pos2(300.0, 50_000.0));
    assert!(row_bones(tall, 17.0, &cols, false).len() <= 14 * 3);
}
