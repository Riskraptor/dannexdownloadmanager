//! Where controls go: rows of buttons widened for long labels, titles on a second line, drop-downs
//! as wide as their choices, paths shortened in the middle.

use super::*;

/// `f` with a painter whose Tahoma is the interface font (as on macOS and Linux).
pub(in crate::winui) fn with_painter(f: impl FnOnce(&Painter)) {
    let ctx = egui::Context::default();
    let mut defs = egui::FontDefinitions::default();
    install_fonts(&mut defs, None);
    ctx.set_fonts(defs);
    let mut f = Some(f);
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        if let Some(f) = f.take() {
            f(ui.painter());
        }
    });
    out.textures_delta.clear();
}

#[test]
fn a_row_of_buttons_widens_for_long_labels_only() {
    with_painter(|p| {
        // Short labels keep their English places (Download video's bottom row).
        let row = [("Later", 73.0), ("Cancel", 73.0)];
        assert_eq!(
            buttons_to_right(p, 489.0, 8.0, &row, 160.0),
            vec![(335.0, 73.0), (416.0, 73.0)]
        );
        assert_eq!(
            buttons_from_left(p, 11.0, 8.0, &row, 160.0),
            vec![(11.0, 73.0), (92.0, 73.0)]
        );
        // A long one is as wide as its text and the room inside the border, up to the most
        // allowed; the row keeps its end and its gaps.
        let long = "A label much longer than its English button";
        let want = (text_width(p, long) + 16.0).ceil();
        let row = [(long, 90.0), ("Cancel", 73.0)];
        let placed = buttons_to_right(p, 489.0, 8.0, &row, 400.0);
        assert_eq!(placed[0], (489.0 - 73.0 - 8.0 - want, want));
        assert_eq!(placed[1], (416.0, 73.0));
        let placed = buttons_from_left(p, 11.0, 8.0, &row, 400.0);
        assert_eq!(placed[1].0, 11.0 + want + 8.0);
        assert_eq!(buttons_to_right(p, 489.0, 8.0, &row, 120.0)[0].1, 120.0);
        // Its label then fits whole (no "...").
        let rc = Rect::from_min_size(pos2(0.0, 0.0), vec2(want, 21.0));
        assert!(!fit_label(p, long, rc).1);
    });
}

#[test]
fn a_row_keeps_its_english_places_and_uneven_gaps() {
    // Download File Info's row: gaps of 19 and 18 px, ending at 461.
    let row = [
        (97.0, 109.0, 90.0),
        (225.0, 109.0, 95.0),
        (352.0, 109.0, 50.0),
    ];
    assert_eq!(
        place_row(&row, 19.0, 11.0, 200.0),
        vec![(97.0, 109.0), (225.0, 109.0), (352.0, 109.0)]
    );
    // The middle one grows: it widens to the left and pushes the first, the gaps kept.
    let row = [
        (97.0, 109.0, 90.0),
        (225.0, 109.0, 150.0),
        (352.0, 109.0, 50.0),
    ];
    assert_eq!(
        place_row(&row, 19.0, 11.0, 200.0),
        vec![(56.0, 109.0), (184.0, 150.0), (352.0, 109.0)]
    );
    // A button with room before it grows into it without moving the others.
    let row = [
        (30.0, 138.0, 100.0),
        (311.0, 82.0, 120.0),
        (422.0, 73.0, 60.0),
    ];
    assert_eq!(
        place_row(&row, 8.0, 30.0, 200.0),
        vec![(30.0, 138.0), (273.0, 120.0), (422.0, 73.0)]
    );
    // The last one grows into the room before it, then pushes, `gap` apart.
    let row = [(311.0, 82.0, 60.0), (422.0, 73.0, 120.0)];
    assert_eq!(
        place_row(&row, 8.0, 0.0, 200.0),
        vec![(285.0, 82.0), (375.0, 120.0)]
    );
    // At most `max`.
    let row = [(311.0, 82.0, 60.0), (422.0, 73.0, 300.0)];
    assert_eq!(place_row(&row, 8.0, 0.0, 150.0)[1], (345.0, 150.0));
    // The Scheduler's row: the first, at the row's start, grows; those it reaches move right
    // as little as they must, the rest keep their places.
    let english = [21.0, 102.0, 216.0, 297.0, 390.0, 484.0, 565.0];
    let row: Vec<(f32, f32, f32)> = english
        .iter()
        .enumerate()
        .map(|(i, &x)| (x, 73.0, if i == 0 { 116.0 } else { 60.0 }))
        .collect();
    let xs: Vec<f32> = place_row(&row, 8.0, 21.0, 200.0)
        .iter()
        .map(|p| p.0)
        .collect();
    assert_eq!(xs, [21.0, 145.0, 226.0, 307.0, 390.0, 484.0, 565.0]);
}

#[test]
fn a_full_row_takes_room_from_buttons_wider_than_their_label() {
    // The crash report window's row: 588 px from 16 to 604, gaps of 6, no room to spare.
    let english = [
        (16.0, 170.0),
        (192.0, 110.0),
        (308.0, 110.0),
        (424.0, 112.0),
        (542.0, 62.0),
    ];
    let with = |fits: [f32; 5]| -> Vec<(f32, f32, f32)> {
        english
            .iter()
            .zip(fits)
            .map(|(&(x, w), f)| (x, w, f))
            .collect()
    };
    // English: as it is.
    let row = with([100.0, 80.0, 75.0, 110.0, 50.0]);
    assert_eq!(place_row(&row, 6.0, 16.0, 260.0), english.to_vec());
    // The fourth needs 166: the room is taken from those with the most to spare (the first,
    // then the third); the row keeps both its ends and its gaps.
    let row = with([110.0, 100.0, 95.0, 166.0, 50.0]);
    let placed = place_row(&row, 6.0, 16.0, 260.0);
    assert_eq!(placed[0], (16.0, 121.0));
    assert_eq!(placed[1].1, 110.0);
    assert_eq!(placed[2].1, 105.0);
    assert_eq!(placed[3].1, 166.0);
    assert_eq!(placed[4], (542.0, 62.0));
    for w in placed.windows(2) {
        assert_eq!(w[1].0 - (w[0].0 + w[0].1), 6.0);
    }
    // Not even then: no button goes under 73 px or its label, and the widest widened ones
    // are narrowed (back to their English width at most).
    let row = with([200.0, 150.0, 150.0, 250.0, 50.0]);
    let placed = place_row(&row, 6.0, 16.0, 260.0);
    let total: f32 = placed.iter().map(|p| p.1).sum::<f32>() + 4.0 * 6.0;
    assert_eq!(placed[0].0, 16.0);
    assert_eq!(total, 588.0);
    assert!(placed.iter().zip(&english).all(|(p, e)| p.1 >= e.1));
    assert!(
        placed
            .iter()
            .zip(&row)
            .all(|(p, r)| p.1 < r.2.max(r.1 + 1.0))
    );
}

#[test]
fn a_label_that_fits_keeps_its_button_as_it_is() {
    with_painter(|p| {
        // Whole with less than the usual room around it (Download a gallery's English
        // Install button): not widened, alone or in a row.
        let label = "Install gallery-dl";
        let text = text_width(p, label);
        let tight = (text + 6.0).ceil();
        assert_eq!(button_fit_width(p, label, tight, 300.0), tight);
        assert_eq!(
            button_row(p, &[(label, 100.0, tight)], 8.0, 0.0, 300.0),
            vec![(100.0, tight)]
        );
        // Cut: as wide as the label and the usual room.
        let cut = (text + 2.0).floor();
        assert_eq!(button_fit_width(p, label, cut, 300.0), (text + 16.0).ceil());
    });
}

#[test]
fn a_title_takes_a_second_line_only_where_one_is_too_long() {
    with_painter(|p| {
        let font = tahoma_bold();
        let s = "Proxy socks configuration page";
        let whole = text_width_font(p, font.clone(), s);
        // Room for it: one line, as it is.
        assert_eq!(fit_lines(p, font.clone(), s, whole), vec![s]);
        // Short of room: two lines, broken where the wider is narrowest.
        let two = fit_lines(p, font.clone(), s, whole - 1.0);
        assert_eq!(two, vec!["Proxy socks", "configuration page"]);
        // After a slash or a hyphen, the mark kept on the first line.
        let two = fit_lines(p, font.clone(), "Proxyserver/SOCKS-konfiguration", 10.0);
        assert_eq!(two.concat(), "Proxyserver/SOCKS-konfiguration");
        assert!(two[0].ends_with('/') || two[0].ends_with('-'), "{two:?}");
        // A word with no place to break stays whole.
        assert_eq!(
            fit_lines(p, font.clone(), "Konfiguration", 10.0),
            vec!["Konfiguration"]
        );
        // Chinese breaks between its characters.
        assert_eq!(fit_lines(p, font, "代理服务器配置", 10.0).len(), 2);
    });
}

#[test]
fn a_drop_down_is_as_wide_as_its_widest_choice() {
    with_painter(|p| {
        // Short choices: its English width.
        assert_eq!(
            combo_fit_width(p, &["Sleep", "Hibernate"], 119.0, 300.0),
            119.0
        );
        // A long one: it and the chevron's room, whichever is chosen.
        let long = "A choice much longer than its English box";
        let want = (text_width(p, long) + 24.0).ceil();
        assert_eq!(combo_fit_width(p, &["Sleep", long], 119.0, 300.0), want);
        // No room for it: as wide as there is (it ends in "..."), never below English.
        assert_eq!(combo_fit_width(p, &[long], 119.0, 150.0), 150.0);
        assert_eq!(combo_fit_width(p, &[long], 119.0, 80.0), 119.0);
    });
}

#[test]
fn a_row_from_the_left_widens_to_the_right() {
    with_painter(|p| {
        let long = "A label much longer than its English button";
        let want = (text_width(p, long) + 16.0).ceil();
        // Short labels: their English places.
        let row = [("OK", 11.0, 90.0), ("Cancel", 107.0, 90.0)];
        assert_eq!(
            button_row_from_left(p, &row, 6.0, 400.0, 300.0),
            vec![(11.0, 90.0), (107.0, 90.0)]
        );
        assert_eq!(
            button_row(p, &row, 6.0, 0.0, 300.0),
            vec![(11.0, 90.0), (107.0, 90.0)]
        );
        // A long first one pushes the second right, the gap kept.
        let row = [(long, 11.0, 90.0), ("Cancel", 107.0, 90.0)];
        let placed = button_row_from_left(p, &row, 6.0, 600.0, 400.0);
        assert_eq!(placed, vec![(11.0, want), (11.0 + want + 6.0, 90.0)]);
        // The same as a row ending at the right: the first grows to the left.
        let placed = button_row(p, &row, 6.0, -400.0, 400.0);
        assert_eq!(placed, vec![(101.0 - want, want), (107.0, 90.0)]);
        // Toggling labels: laid out for the widest translation.
        assert_eq!(widest_label(p, &["OK", long]), long);
        // A lone button widens around its centre, inside its room. (Labels from variables:
        // the catalog's extractor takes literal ones as texts to translate.)
        let short = "OK";
        assert_eq!(
            button_around(p, short, 480.0, 73.0, 460.0, 562.0),
            (480.0, 73.0)
        );
        assert_eq!(
            button_around(p, long, 480.0, 73.0, 460.0, 562.0),
            (460.0, 102.0)
        );
        let label = "Preview the part downloaded";
        let w = (text_width(p, label) + 16.0).ceil();
        let (x, got) = button_around(p, label, 480.0, 73.0, 400.0, 600.0);
        assert_eq!(got, w);
        assert!((x + w / 2.0 - 516.5).abs() <= 1.0);
    });
}

#[test]
fn a_path_is_shortened_in_the_middle_and_keeps_its_file_name() {
    let ctx = egui::Context::default();
    let font = FontId::proportional(11.0);
    let path = r"C:\Users\Someone\Downloads\Video\Ştirile PRO TV - 4 Noiembrie 2026 _ Cutremur politic după alegerile din Statele Unite.mp4";
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let p = ui.painter();
        let width = |s: &str| text_width_font(p, font.clone(), s);
        // Fits: as it is.
        assert_eq!(ellipsize_middle(p, &font, "C:\\a.mp4", 400.0), "C:\\a.mp4");
        for max in [120.0, 200.0, 300.0] {
            let s = ellipsize_middle(p, &font, path, max);
            assert!(width(&s) <= max, "{s} is wider than {max}");
            assert!(s.starts_with("C:\\") && s.ends_with(".mp4"), "{s}");
            assert!(s.contains("..."), "{s}");
        }
        // Nothing fits but the dots: no panic, the dots alone.
        assert_eq!(ellipsize_middle(p, &font, path, 1.0), "...");
    });
    out.textures_delta.clear();
}
