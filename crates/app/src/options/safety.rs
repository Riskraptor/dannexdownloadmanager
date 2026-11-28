//! Options → Downloads → Virus checking's safety part, under the antivirus program: whether
//! downloaded files are marked as coming from the internet, and VirusTotal's automatic lookups
//! with the user's own free API key (crate::safety).

use super::*;

/// The safety part's height, from its separator to the end of its last line.
pub(super) const SAFETY_H: f32 = 132.0;

/// Draw it from `top` (its separator) in the window `virus_dialog` draws; false while what is
/// typed can't be kept (VirusTotal on with a key that isn't one).
pub(super) fn safety_section(ui: &mut Ui, o: Pos2, top: f32, e: &mut VirusEdit) -> bool {
    let p = ui.painter().clone();
    winui::etched_h(&p, o.x + 14.0, o.y + top, 442.0);
    winui::checkbox_light_until(
        ui,
        o + vec2(14.0, top + 12.0),
        &mut e.mark,
        // i18n: Options → Virus checking: check box (on by default): write on each downloaded file that it came from the internet, as browsers do (Windows' Mark of the Web), so the system checks it when it opens
        "Mark downloaded files as coming from the internet",
        true,
        Some(o.x + 456.0),
    );
    winui::etched_h(&p, o.x + 14.0, o.y + top + 38.0, 442.0);
    winui::checkbox_light_until(
        ui,
        o + vec2(14.0, top + 50.0),
        &mut e.vt,
        // i18n: Options → Virus checking: check box: ask VirusTotal (a name) about each downloaded program and archive, by its SHA-256 hash only
        "Look up programs and archives on VirusTotal",
        true,
        Some(o.x + 456.0),
    );
    // The key: its label, the box, and where one is had.
    // i18n: Options → Virus checking: label before the user's own VirusTotal API key
    let label = crate::i18n::t("API key:");
    let lx = 32.0;
    winui::text(&p, o.x + lx, o.y + top + 88.0, label, ink(e.vt));
    let field_x = lx + winui::text_width(&p, label).ceil() + 8.0;
    // i18n: Options → Virus checking: link after the API key box to VirusTotal's sign-up page, where a free key is had
    let get_w = winui::text_width(&p, crate::i18n::t("Get a free key")).ceil();
    let field_w = (456.0 - get_w - 12.0 - field_x).max(120.0);
    winui::password_light_on(
        ui,
        r(o, field_x, top + 72.0, field_w, 23.0),
        &mut e.key,
        e.vt,
        winui::LIGHT_BG(),
    );
    if winui::link(
        ui,
        &p,
        o.x + field_x + field_w + 12.0,
        o.y + top + 88.0,
        "Get a free key",
        "opt-vt-join",
    ) && !crate::offscreen()
    {
        crate::launch::open(crate::safety::VT_JOIN);
    }
    let key = e.key.trim();
    let valid = !e.vt || crate::safety::vt_key_ok(key);
    let (line, color) = if e.vt && !key.is_empty() && !valid {
        (
            // i18n: Options → Virus checking: under the API key box when what is typed isn't a VirusTotal key
            crate::i18n::t("A VirusTotal API key is 64 letters and digits"),
            winui::ERROR(),
        )
    } else if e.vt
        && key == e.from_key
        && crate::safety::vt_status() == crate::safety::VtStatus::BadKey
    {
        (
            // i18n: Options → Virus checking: under the API key box: VirusTotal refused the key last time it was used
            crate::i18n::t("VirusTotal refused this key"),
            winui::ERROR(),
        )
    } else {
        (
            // i18n: Options → Virus checking: under the API key box: what is sent to VirusTotal (never the file)
            crate::i18n::t("Only each file's SHA-256 is sent, never the file."),
            winui::MUTED(),
        )
    };
    winui::fit(
        ui,
        &p,
        o.x + field_x,
        o.y + top + 112.0,
        line,
        color,
        o.x + 456.0,
        "opt-vt-note",
    );
    valid
}

fn ink(enabled: bool) -> egui::Color32 {
    if enabled {
        LIGHT_TEXT()
    } else {
        LIGHT_DISABLED()
    }
}
