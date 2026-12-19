//! Right to left: paired marks mirrored by the shaper, data kept left to right, and surfaces that
//! mirror what is drawn on them.

use super::*;

/// Which way a glyph's bitmap points: the side its middle row is inked on (`<` and `(` on
/// the left, `>` and `)` on the right).
fn points_left(image: &egui::ColorImage, g: &egui::epaint::text::Glyph) -> bool {
    let [x0, y0] = g.uv_rect.min.map(usize::from);
    let [x1, y1] = g.uv_rect.max.map(usize::from);
    let y = usize::midpoint(y0, y1);
    let ink: Vec<f32> = (x0..x1).map(|x| f32::from(image[(x, y)].a())).collect();
    let weighted: f32 = ink.iter().enumerate().map(|(i, a)| i as f32 * a).sum();
    weighted / ink.iter().sum::<f32>() < (ink.len() - 1) as f32 / 2.0
}

/// In a right-to-left line the paired marks are drawn mirrored, so a "< Back" arrow points
/// the way the line reads (to the right in Arabic) and brackets open towards their text.
#[test]
fn paired_marks_mirror_in_right_to_left_text() {
    use egui::epaint::text::{Fonts, LayoutJob, TextDirection, TextOptions};
    let mut fonts = Fonts::new(TextOptions::default(), egui::FontDefinitions::default());
    for (text, direction, left) in [
        ("< Back", TextDirection::LeftToRight, true),
        (
            "<< \u{625}\u{62e}\u{641}\u{627}\u{621}",
            TextDirection::RightToLeft,
            false,
        ),
        (
            "\u{62a}\u{627}\u{644}\u{64a} >",
            TextDirection::RightToLeft,
            true,
        ),
        ("( \u{645}\u{644}\u{641}", TextDirection::RightToLeft, false),
        (
            "\u{ab} \u{645}\u{644}\u{641}",
            TextDirection::RightToLeft,
            false,
        ),
    ] {
        let mut job = LayoutJob::simple(
            text.to_owned(),
            egui::FontId::proportional(14.0),
            egui::Color32::WHITE,
            f32::INFINITY,
        );
        job.direction = direction;
        let galley = fonts.with_pixels_per_point(1.0).layout_job(job);
        let image = fonts.image();
        let mark = galley.rows[0]
            .row
            .glyphs
            .iter()
            .find(|g| "<>()\u{ab}\u{bb}".contains(g.chr))
            .unwrap();
        assert_eq!(points_left(&image, mark), left, "{text:?}");
    }
}

/// The same with Windows' fonts and the classic text's rasterizer (win32::text_rasterizer),
/// as the windows draw: told the interface is right to left, it leaves every paired mark to
/// the shaper, which mirrors it (arrows, brackets, guillemets alike).
#[cfg(windows)]
#[test]
fn the_classic_text_leaves_paired_marks_to_the_shaper() {
    use egui::epaint::text::{Fonts, LayoutJob, TextDirection, TextOptions};
    let dir = std::path::PathBuf::from(
        std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into()),
    )
    .join("Fonts");
    let mut defs = egui::FontDefinitions::default();
    install_fonts(&mut defs, Some(&dir));
    let mut fonts = Fonts::new(TextOptions::default(), defs);
    fonts.set_glyph_rasterizers(
        crate::win32::text_rasterizer(dir, true, false)
            .into_iter()
            .collect(),
    );
    let arabic = "\u{625}\u{62e}\u{641}\u{627}\u{621}";
    for (mark, left) in [('<', false), ('>', true), ('(', false), ('\u{ab}', false)] {
        let text = format!("{mark}{mark} {arabic}");
        let mut job = LayoutJob::simple(text.clone(), tahoma(), Color32::WHITE, f32::INFINITY);
        job.direction = TextDirection::RightToLeft;
        let galley = fonts.with_pixels_per_point(1.25).layout_job(job);
        let image = fonts.image();
        let glyph = galley.rows[0]
            .row
            .glyphs
            .iter()
            .find(|g| g.chr == mark)
            .unwrap();
        assert_eq!(points_left(&image, glyph), left, "{text:?}");
    }
}

#[test]
fn data_keeps_its_own_lines_and_reads_left_to_right() {
    with_painter(|p| {
        // A report's lines (Windows' line ends too) stay lines; only a long one wraps.
        let report = "Kind: freeze\r\nTime: 2026-11-06 10:00:01\n\n  at mdm::app::update\nend";
        assert_eq!(
            wrap_lines(p, report, 1000.0),
            vec![
                "Kind: freeze",
                "Time: 2026-11-06 10:00:01",
                "",
                "  at mdm::app::update",
                "end"
            ]
        );
        let long = "one two three four five six seven eight nine ten";
        let lines = wrap_lines(p, long, text_width(p, "one two three") + 1.0);
        assert_eq!(lines[0], "one two three");
        assert!(
            lines
                .iter()
                .all(|l| text_width(p, l) <= text_width(p, "one two three") + 1.0)
        );
        // Drawn: as many lines (a translation's paragraph is flowed again, data never).
        assert_eq!(
            data_paragraph(p, 24.0, 100.0, report, TEXT(), 400.0, 14.0),
            5
        );
    });
}

/// In an Arabic window an English error reads as English; names and labels stay the line's own.
#[test]
fn a_sentence_nobody_translated_keeps_its_own_direction() {
    for s in [
        "The site answered: not found (404).",
        "Unsupported URL: https://example.org/watch (see the help).",
    ] {
        assert!(foreign_sentence(s), "{s}");
    }
    for s in [
        "URL:",
        "Dannex Download Manager",
        "12:30 - 2026-11-06",
        "",
        "\u{62e}\u{637}\u{623}: the site answered not found (404).",
        "\u{2068}A long film name in English.mkv\u{2069}.",
    ] {
        assert!(!foreign_sentence(s), "{s}");
    }
}

#[test]
fn data_starts_at_the_left_of_its_room_in_rtl_too() {
    assert_eq!(data_left(24.0, 400.0), 24.0);
    // English 24..400 in a 600 px window, mirrored: on screen 200..576, read from 200.
    let _s = Surface::enter_if(true, 0.0, 600.0);
    assert_eq!(data_left(24.0, 400.0), 200.0);
}

#[test]
fn a_widened_button_grows_into_the_room_before_it_in_rtl_too() {
    with_painter(|p| {
        let long = "A label much longer than its English button";
        let english = Rect::from_min_size(pos2(401.0, 135.0), vec2(96.0, 21.0));
        let ltr = button_rect_for(p, english, long, 300.0);
        assert_eq!(ltr.right(), 497.0);
        assert!(ltr.left() < 401.0);
        // Mirrored: the button is at the window's left, and grows to the right (inwards).
        let _s = Surface::enter_if(true, 0.0, 600.0);
        let shown = button_rect_for(p, rect(english), long, 300.0);
        assert_eq!(shown.left(), 600.0 - 497.0);
        assert_eq!(shown.width(), ltr.width());
        assert_eq!(rect(shown), ltr);
    });
}

/// A 400 px client area at x 100..500.
fn mirrored() -> Surface {
    Surface::enter_if(true, 100.0, 500.0)
}

#[test]
fn a_left_to_right_surface_changes_nothing() {
    let _s = Surface::enter_if(false, 100.0, 500.0);
    assert!(!rtl());
    let o = pos2(100.0, 50.0);
    assert_eq!(
        r(o, 10.0, 5.0, 30.0, 8.0),
        Rect::from_min_size(pos2(110.0, 55.0), vec2(30.0, 8.0))
    );
    assert_eq!((mx(110.0), mcol(110.0), fwd()), (110.0, 110.0, 1.0));
    assert_eq!(at(pos2(110.0, 7.0), 13.0), pos2(110.0, 7.0));
}

#[test]
fn rects_are_made_at_their_mirrored_place() {
    let _s = mirrored();
    assert!(rtl());
    let o = pos2(100.0, 50.0);
    // x → L + R − x − w: 10 px from the left edge, 30 wide → ends 10 px from the right.
    let rc = r(o, 10.0, 5.0, 30.0, 8.0);
    assert_eq!(rc, Rect::from_min_size(pos2(460.0, 55.0), vec2(30.0, 8.0)));
    // Made twice is where it was: `rect` turns a screen rect back into its English one.
    assert_eq!(
        rect(rc),
        Rect::from_min_size(pos2(110.0, 55.0), vec2(30.0, 8.0))
    );
    // An edge, a pixel column, a point that starts something 13 wide.
    assert_eq!(mx(110.0), 490.0);
    assert_eq!(mcol(110.0), 489.0);
    assert_eq!(at(pos2(110.0, 7.0), 13.0), pos2(477.0, 7.0));
    // Leading edge and reading direction.
    assert_eq!(lead(rc), rc.right());
    assert_eq!(fwd(), -1.0);
    assert_eq!(start_align(), egui::Align::RIGHT);
    assert_eq!(end_align(), egui::Align::LEFT);
}

#[test]
fn surfaces_nest_and_end() {
    {
        let _outer = mirrored();
        {
            // A popup's own surface, then a time picker's left-to-right inside.
            let _popup = Surface::enter_if(true, 0.0, 200.0);
            assert_eq!(mx(20.0), 180.0);
            let _ltr = Surface::enter_if(false, 0.0, 0.0);
            assert!(!rtl());
            assert_eq!(mx(20.0), 20.0);
        }
        assert_eq!(mx(110.0), 490.0);
    }
    assert!(!rtl());
    assert_eq!(mx(110.0), 110.0);
}

/// A caption drawn apart from its box ticks it where the caption is seen, not at its English
/// place.
#[test]
fn a_caption_apart_is_clicked_where_it_is_seen_in_rtl() {
    let ticked_at = |x: f32| {
        let ctx = egui::Context::default();
        let (at, mut on) = (pos2(x, 60.0), false);
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        for events in [
            vec![egui::Event::PointerMoved(at)],
            vec![press(true)],
            vec![press(false)],
        ] {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 200.0))),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let _s = mirrored();
                let caption = r(pos2(100.0, 50.0), 10.0, 0.0, 150.0, 20.0);
                caption_click(ui, caption, "apart", &mut on, true);
            });
            out.textures_delta.clear();
        }
        on
    };
    // English 110..260 of 100..500: seen at 340..490.
    assert!(ticked_at(480.0));
    assert!(!ticked_at(120.0));
}
