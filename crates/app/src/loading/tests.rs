use std::time::Duration;

use egui::{Rect, pos2};

use super::bones::{light, row_bones, sweep_at};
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
    assert!(shown_after(SHOW_AFTER, false).unwrap() < 0.001);
    // Fast out, slow in: past half way at half the time.
    let half = shown_after(SHOW_AFTER + FADE_IN / 2, false).unwrap();
    assert!((0.7..0.9).contains(&half), "{half}");
    assert!(shown_after(SHOW_AFTER + FADE_IN * 3, false).unwrap() > 0.999);
    assert_eq!(shown_after(SHOW_AFTER, true), Some(1.0));
}

/// The sheen sweeps from 0 to 1 in 1.5 s on the phone's curve, then rests 0.8 s.
#[test]
fn the_sheen_sweeps_and_rests() {
    assert!(sweep_at(0.0).unwrap() < 0.001);
    // Material's fast out, slow in at half its time: about 0.78.
    let mid = sweep_at(0.75).unwrap();
    assert!((mid - 0.78).abs() < 0.02, "{mid}");
    assert!(sweep_at(1.49).unwrap() > 0.99);
    assert_eq!(sweep_at(1.6), None, "resting");
    assert!(sweep_at(2.31).unwrap() < 0.01, "the next sweep");
}

/// The light reaches both of a bone's rounded ends and keeps inside their curve, its peak drawn
/// (it stopped before them: a bone it crossed had dark ends).
#[test]
fn the_sheen_covers_a_bones_round_ends() {
    let bone = Rect::from_min_max(pos2(10.0, 0.0), pos2(110.0, 10.0));
    let over = light(bone, 5.0, -100.0, 300.0, 57.0);
    assert_eq!(over.first().map(|c| c.0), Some(10.0));
    assert_eq!(over.last().map(|c| c.0), Some(110.0));
    assert!(over.iter().any(|c| c.0 == 57.0), "the peak");
    for (x, inset) in over {
        // As far in as a circle of the corner's radius is there.
        let d = (x - 10.0).min(110.0 - x).min(5.0);
        let circle = 5.0 - (25.0 - (5.0 - d) * (5.0 - d)).max(0.0).sqrt();
        assert!((inset - circle).abs() < 1e-3, "{x}: {inset} for {circle}");
    }
    // Only where it is: nothing past its edges, nothing on a bone it is not over.
    let part = light(bone, 5.0, 40.0, 60.0, 50.0);
    assert!(
        part.iter()
            .all(|c| (40.0..=60.0).contains(&c.0) && c.1 == 0.0)
    );
    assert!(light(bone, 5.0, 200.0, 300.0, 250.0).is_empty());
}

/// The ring's comet turns clockwise from the top once every 1.8 s, its tail clear at its end,
/// ember half way and amber at the head; with less motion it stands a third of the way round.
#[test]
fn the_comet_turns_from_the_top_and_fades_behind() {
    use std::f32::consts::{FRAC_PI_2, PI};
    let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
    assert!(near(comet_head(0.0, false), -FRAC_PI_2), "the top");
    // A quarter turn later: the right (clockwise on the screen, y down).
    assert!(near(comet_head(TURN / 4.0, false), 0.0));
    assert!(
        near(comet_head(TURN * 3.5, false), FRAC_PI_2),
        "the bottom, turns later"
    );
    assert!(
        near(comet_head(12.3, true), -FRAC_PI_2 + 2.0 * PI / 3.0),
        "standing"
    );
    for dark in [false, true] {
        let (amber, ember) = comet_colors(dark);
        assert_eq!(tail_color(0.0, amber, ember).a(), 0, "clear");
        assert_eq!(tail_color(0.5, amber, ember), ember);
        assert_eq!(tail_color(1.0, amber, ember), amber);
        assert!(tail_color(0.25, amber, ember).a() < 200);
    }
    assert_ne!(
        comet_colors(true),
        comet_colors(false),
        "brighter on a dark theme"
    );
}

#[test]
fn fast_out_slow_in_is_materials_curve() {
    use super::bones::fast_out_slow_in as f;
    assert!(f(0.0).abs() < 1e-4 && (f(1.0) - 1.0).abs() < 1e-4);
    // Known points of cubic-bezier(0.4, 0, 0.2, 1).
    assert!((f(0.25) - 0.24).abs() < 0.02, "{}", f(0.25));
    assert!((f(0.5) - 0.78).abs() < 0.02, "{}", f(0.5));
    let mut last = 0.0;
    for i in 0..=100 {
        let y = f(i as f32 / 100.0);
        assert!(y >= last - 1e-5, "it only grows");
        last = y;
    }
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

/// The moving bar goes steadily forward: never back, never in a jump, a run every two seconds
/// whose end is the next one's start.
#[test]
fn the_moving_bar_runs_steadily() {
    const FRAMES: i32 = 60;
    let step = 1.0 / f64::from(FRAMES);
    let mut last = bar_time(1_000.0);
    for f in 1..=FRAMES * 6 {
        let now = bar_time(1_000.0 + f64::from(f) * step);
        let moved = (now - last) * 0.6;
        assert!(moved > 0.0, "frame {f} goes back by {moved}");
        assert!(moved < 0.013, "frame {f} jumps by {moved} of the track");
        last = now;
    }
    let run = (bar_time(1_000.0 + BAR_RUN) - bar_time(1_000.0)) * 0.6;
    assert!((run - 1.0).abs() < 1e-6, "{run}");
}
