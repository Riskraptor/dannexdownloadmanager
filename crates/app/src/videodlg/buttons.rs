//! The window's rows of buttons, sized for their labels in the interface's language.

use egui::Painter;

use super::*;

/// The room beside a label, both sides together: as wide as Windows' buttons have it, or less
/// where the row is too long with that.
const MARGINS: [f32; 4] = [24.0, 18.0, 12.0, 8.0];

/// A row of `buttons` (label, English width), 8 px apart, for winui's rows to place: each wide
/// enough for its translated label and [`MARGINS`], at most `max`. Left to themselves winui's
/// rows keep a button at its English width while its label just fits in it, and German's "Jetzt
/// herunterladen" touched its edges. Where the row is longer than `room` even so, the widths as
/// they came: a tight button is better than one cut off.
pub(crate) fn roomy<'a, const N: usize>(
    p: &Painter,
    buttons: [(&'a str, f32); N],
    max: f32,
    room: f32,
) -> [(&'a str, f32); N] {
    let gaps = 8.0 * N.saturating_sub(1) as f32;
    MARGINS
        .into_iter()
        .map(|margins| {
            buttons.map(|(label, w)| {
                let text = winui::text_width(p, crate::i18n::t(label));
                (label, (text + margins).ceil().clamp(w, max.max(w)))
            })
        })
        .find(|row| row.iter().map(|(_, w)| w).sum::<f32>() + gaps <= room)
        .unwrap_or(buttons)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `f` with a painter that has the interface's fonts.
    fn with_painter(f: impl FnOnce(&Painter)) {
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        winui::install_fonts(&mut defs, None);
        ctx.set_fonts(defs);
        let mut f = Some(f);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            if let Some(f) = f.take() {
                f(ui.painter());
            }
        });
        out.textures_delta.clear();
    }

    /// A label that only just fits a button's English width gets the room beside it an English
    /// one has; a short one changes nothing.
    #[test]
    fn a_label_that_just_fits_gets_room_beside_it() {
        with_painter(|p| {
            let mut label = String::from("n");
            while winui::text_width(p, &format!("{label}n")) <= 105.0 - 4.0 {
                label.push('n');
            }
            let text = winui::text_width(p, &label);
            let plain = [(label.as_str(), 105.0), ("OK", 73.0)];
            let width = |row: &[(&str, f32)]| winui::buttons_to_right(p, 489.0, 8.0, row, 160.0);
            // As winui's rows leave it: its label a few pixels from its edges.
            assert!(width(&plain)[0].1 - text < 16.0);
            let row = width(&roomy(p, plain, 160.0, 478.0));
            assert!(row[0].1 - text >= 24.0, "{row:?} for {text}");
            assert_eq!(row[1], (416.0, 73.0));
            // No room for it in the row: as it was.
            assert_eq!(roomy(p, plain, 160.0, 150.0), plain);
            // Never wider than the most allowed.
            assert_eq!(roomy(p, plain, 110.0, 478.0)[0].1, 110.0);
        });
    }

    /// The window's rows in German: every label with its margins, the rows inside the window.
    #[test]
    fn the_german_rows_have_room_and_stay_in_the_window() {
        let i = crate::i18n::i18n();
        let german = i.from_code("de").expect("a German catalog");
        let t = |label: &'static str| i.t(german, label);
        with_painter(|p| {
            let fits = |row: &[(&str, f32)], room: f32, margins: f32| {
                for (label, w) in row {
                    let text = winui::text_width(p, label);
                    assert!(w - text >= margins, "{label}: {w} for {text}");
                }
                let long = row.iter().map(|b| b.1).sum::<f32>() + 8.0 * (row.len() - 1) as f32;
                assert!(long <= room, "{row:?}");
            };
            let bottom = [
                (t("Helpers..."), 90.0),
                (t("Download Now"), 105.0),
                (t("Later"), 73.0),
                (t("Cancel"), 73.0),
            ];
            fits(&roomy(p, bottom, 160.0, 478.0), 478.0, 24.0);
            let single = [
                (t("Download Later"), 109.0),
                (t("Start Download"), 109.0),
                (t("Cancel"), 73.0),
            ];
            fits(&roomy(p, single, 200.0, 478.0), 478.0, 24.0);
            // A playlist's, before how many are chosen of a long one.
            let chosen = crate::i18n::fmt(
                t("{n} of {total} chosen"),
                &[("n", "1.234"), ("total", "1.234")],
            );
            let room = 478.0 - 8.0 - winui::text_width(p, &chosen);
            let list = [
                (t("Select all"), 90.0),
                (t("Select none"), 90.0),
                (t("Stop listing"), 100.0),
            ];
            fits(&roomy(p, list, 150.0, room), room, 12.0);
        });
    }
}
