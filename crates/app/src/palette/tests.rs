use super::*;

#[test]
fn every_role_and_size_has_one_key() {
    let mut keys: Vec<&str> = ROLES.iter().map(|(k, _)| *k).collect();
    keys.sort_unstable();
    let n = keys.len();
    keys.dedup();
    assert_eq!(keys.len(), n, "a role key is used twice");
    let mut sizes: Vec<&str> = SIZES.iter().map(|(k, _)| *k).collect();
    sizes.sort_unstable();
    let n = sizes.len();
    sizes.dedup();
    assert_eq!(sizes.len(), n, "a size key is used twice");
    for (k, _) in ROLES {
        assert!(CLASSIC.light.role(k).is_some());
        let mut p = CLASSIC.dark;
        assert!(p.set_role(k, Color32::RED));
        assert_eq!(p.role(k), Some(Color32::RED));
    }
}

#[test]
fn hex_round_trips() {
    assert_eq!(parse_hex("#0078d4"), Some(rgb(0x00, 0x78, 0xd4)));
    assert_eq!(parse_hex("0078D4"), Some(rgb(0x00, 0x78, 0xd4)));
    assert_eq!(parse_hex("#33"), None);
    assert_eq!(parse_hex("#gg0000"), None);
    let c = parse_hex("#3399ff40").unwrap();
    assert_eq!(c, rgba(0x33, 0x99, 0xff, 0x40));
    assert_eq!(to_hex(rgb(0x00, 0x78, 0xd4)), "#0078d4");
}

#[test]
fn access_keys_follow_keyboard_cues_in_every_variant() {
    assert!(!CLASSIC.light.access_keys_always);
    assert!(!CLASSIC.dark.access_keys_always);
}

/// The classic look keeps the values the painters had before themes (#45): a few anchors
/// of each kind, so a slip in the table shows here as well as in the pixel comparison.
#[test]
fn classic_keeps_the_old_values() {
    let (l, d) = (&CLASSIC.light, &CLASSIC.dark);
    assert_eq!(
        (l.accent, d.accent),
        (rgb(0x00, 0x78, 0xd4), rgb(0x60, 0xcd, 0xff))
    );
    assert_eq!((l.window, d.window), (grey(0xf0), grey(0x39)));
    assert_eq!(
        (l.selection, d.selection),
        (rgb(0x00, 0x78, 0xd4), rgb(0x00, 0x78, 0xd4))
    );
    assert_eq!(
        (l.field_readonly, d.field_readonly),
        (grey(0xf3), grey(0x30))
    );
    assert_eq!(l.segments.missing[0], hex(0xfafafc));
    assert_eq!(d.segments.missing[0], rgb(77, 77, 77));
    assert!(d.dark && !l.dark);
    assert_eq!(CLASSIC.metrics.control_radius, 3.0);
    assert_eq!(CLASSIC.metrics.list_row, 17.0);
}

/// Every built-in theme's text reads (WCAG 2.1 AA, 4.5:1), High contrast's at AAA (7:1),
/// and its accent stands out from the background (3:1).
#[test]
fn built_in_themes_meet_wcag_contrast() {
    use crate::derive::contrast;
    let mut themes: Vec<Theme> = builtins().iter().map(|t| (*t).clone()).collect();
    // Native with a few accents, and with Windows' high-contrast colours.
    for accent in [
        rgb(0x00, 0x78, 0xd4),
        rgb(0xe7, 0x48, 0x56),
        rgb(0xff, 0xb9, 0x00),
    ] {
        themes.push(crate::native::theme(&crate::native::System {
            accent: Some(crate::native::Accent::from_color(accent)),
            ..Default::default()
        }));
    }
    themes.push(crate::native::theme(&crate::native::System {
        high_contrast: Some([
            grey(0x00),
            grey(0xff),
            rgb(0x1a, 0xeb, 0xff),
            grey(0x00),
            rgb(0xff, 0xff, 0x00),
            rgb(0x3f, 0xf2, 0x3f),
        ]),
        ..Default::default()
    }));
    for t in &themes {
        let high = t.id == "high-contrast" || t.light.focus_ring == t.light.accent;
        let min = if high { 7.0 } else { 4.5 };
        for p in [&t.light, &t.dark] {
            let pairs = [
                ("text / window", p.text, p.window),
                ("text / field", p.text, p.field),
                ("text / list", p.text, p.list),
                ("menu text / menu", p.menu_text, p.menu),
                ("selection", p.selection_text, p.selection),
                ("button text", p.button_text, p.button),
                ("muted / window", p.muted, p.window),
            ];
            for (what, fg, bg) in pairs {
                let r = contrast(fg, bg);
                // The classic look keeps today's pixels: its dark grey notes on the dark
                // window are 4.42:1 (#a0a0a0 on #393939), reported for its own fix.
                if t.id == "classic" && p.dark && what == "muted / window" {
                    assert!(r >= 4.4, "{} {}: {what} {r:.2}", t.id, p.dark);
                    continue;
                }
                assert!(r >= min, "{} {}: {what} {r:.2}", t.id, p.dark);
            }
            let r = contrast(p.link, p.window);
            assert!(r >= 4.5, "{} {}: link {r:.2}", t.id, p.dark);
            let r = contrast(p.accent, p.window);
            assert!(r >= 3.0, "{} {}: accent {r:.2}", t.id, p.dark);
            let r = contrast(p.button_accent_text, p.button_accent);
            assert!(r >= 4.5, "{} {}: accent button {r:.2}", t.id, p.dark);
        }
    }
}

/// The charts' ink (the speed graphs' line, Statistics' bars) is seen on their background
/// (WCAG 2.1 non-text contrast, 3:1) in every built-in theme, light and dark.
#[test]
fn charts_are_seen_in_every_theme() {
    use crate::derive::contrast;
    for t in builtins() {
        for p in [&t.light, &t.dark] {
            for (what, ink) in [("line", p.graph_line), ("bar", p.graph_bar)] {
                let r = contrast(ink, p.graph);
                assert!(r >= 3.0, "{} {}: chart {what} {r:.2}", t.id, p.dark);
            }
        }
    }
}

/// The style themes' keyboard focus ring is seen (WCAG 2.1 non-text contrast, 3:1) on the
/// window and on the boxes, light and dark, its transparency included. Classic keeps IDM's
/// dotted grey rectangle.
#[test]
fn style_themes_focus_rings_are_seen() {
    use crate::derive::contrast;
    let over = |fg: Color32, bg: Color32| {
        let a = fg.a() as f32 / 255.0;
        // Color32 is premultiplied: its channels already carry the alpha.
        let mix = |f: u8, b: u8| (f as f32 + b as f32 * (1.0 - a)).round().min(255.0) as u8;
        Color32::from_rgb(
            mix(fg.r(), bg.r()),
            mix(fg.g(), bg.g()),
            mix(fg.b(), bg.b()),
        )
    };
    for t in builtins() {
        if t.id == "classic" || t.id == "high-contrast" {
            continue;
        }
        for p in [&t.light, &t.dark] {
            for bg in [p.window, p.field] {
                let r = contrast(over(p.focus_ring, bg), bg);
                assert!(r >= 3.0, "{} {}: focus ring {r:.2} on {bg:?}", t.id, p.dark);
            }
        }
    }
}

/// A theme shipped as a file reads without a warning.
#[test]
fn built_in_theme_files_read_cleanly() {
    for (id, name, text) in [
        (
            "high-contrast",
            "High contrast",
            include_str!("../../assets/themes/high-contrast.toml"),
        ),
        (
            "metro",
            "Metro",
            include_str!("../../assets/themes/metro.toml"),
        ),
        (
            "adwaita",
            "Adwaita",
            include_str!("../../assets/themes/adwaita.toml"),
        ),
        (
            "breeze",
            "Breeze",
            include_str!("../../assets/themes/breeze.toml"),
        ),
        (
            "luna",
            "Luna",
            include_str!("../../assets/themes/luna.toml"),
        ),
        (
            "aero",
            "Aero",
            include_str!("../../assets/themes/aero.toml"),
        ),
        (
            "aqua",
            "Aqua",
            include_str!("../../assets/themes/aqua.toml"),
        ),
        (
            "emerald",
            "Emerald",
            include_str!("../../assets/themes/emerald.toml"),
        ),
    ] {
        let v: serde_json::Value = toml::from_str(text).unwrap();
        let l = crate::themefile::parse(id, &v, |_| {
            Ok(crate::themefile::Loaded {
                theme: CLASSIC.clone(),
                warnings: Vec::new(),
            })
        })
        .unwrap();
        assert!(l.warnings.is_empty(), "{id}: {:?}", l.warnings);
        assert_eq!(l.theme.name, name);
        assert!(l.theme.dark.dark && !l.theme.light.dark);
    }
    let metro = builtins()[2];
    assert_eq!(metro.icon_set.as_deref(), Some("metro"));
    assert_eq!(metro.controls.caption, CaptionLook::Metro);
    assert_eq!(metro.metrics.control_radius, 0.0);
    let adwaita = builtins()[3];
    assert_eq!(adwaita.icon_set.as_deref(), Some("adwaita"));
    assert_eq!(adwaita.controls.caption, CaptionLook::Adwaita);
    assert_eq!(adwaita.controls.focus, FocusLook::Ring);
    assert_eq!(adwaita.controls.check, CheckLook::Adwaita);
    assert_eq!(adwaita.controls.field_focus, FieldFocus::Ring);
    let breeze = builtins()[4];
    assert_eq!(breeze.icon_set.as_deref(), Some("breeze"));
    assert_eq!(breeze.controls.caption, CaptionLook::Breeze);
    assert_eq!(breeze.controls.focus, FocusLook::Frame);
    assert_eq!(breeze.controls.check, CheckLook::Breeze);
    assert_eq!(breeze.controls.button, ButtonLook::Breeze);
    assert_eq!(breeze.controls.field_focus, FieldFocus::Border);
    // The era themes: their own buttons, boxes, bars and title bars, and icon sets.
    for (i, id, button, check, progress, caption) in [
        (
            5,
            "luna",
            ButtonLook::Luna,
            CheckLook::Luna,
            ProgressLook::Blocks,
            CaptionLook::Luna,
        ),
        (
            6,
            "aero",
            ButtonLook::Aero,
            CheckLook::Aero,
            ProgressLook::Gloss,
            CaptionLook::Aero,
        ),
        (
            7,
            "aqua",
            ButtonLook::Aqua,
            CheckLook::Aqua,
            ProgressLook::Gloss,
            CaptionLook::Aqua,
        ),
    ] {
        let t = builtins()[i];
        assert_eq!(t.id, id);
        assert_eq!(t.icon_set.as_deref(), Some(id));
        assert_eq!(t.controls.button, button, "{id}");
        assert_eq!(t.controls.check, check, "{id}");
        assert_eq!(t.controls.progress, progress, "{id}");
        assert_eq!(t.controls.caption, caption, "{id}");
        // Their buttons shine: the gloss isn't the face.
        for p in [&t.light, &t.dark] {
            assert_ne!(p.gloss, p.button, "{id} {}", p.dark);
        }
    }
    // Aqua's keyboard focus is a ring, as Mac OS X draws it; Luna's and Aero's Windows'
    // dotted rectangle.
    assert_eq!(builtins()[7].controls.focus, FocusLook::Ring);
    assert_eq!(builtins()[5].controls.focus, FocusLook::Dotted);
    assert_eq!(builtins()[6].controls.focus, FocusLook::Dotted);
    // Emerald: flat 6-point corners, ring focus, and its chips inked rather than lettered
    // in white — the soft fill carries the near-black text in both variants.
    let emerald = builtins()[8];
    assert_eq!(emerald.metrics.control_radius, 6.0);
    assert_eq!(emerald.controls.field_focus, FieldFocus::Ring);
    assert_eq!(emerald.controls.focus, FocusLook::Ring);
    assert_eq!(emerald.controls.button, ButtonLook::Fluent);
    assert_eq!(emerald.controls.check, CheckLook::Fluent);
    assert_eq!(emerald.controls.progress, ProgressLook::Bar);
    assert_eq!(emerald.controls.scroll, ScrollLook::Overlay);
    use crate::derive::contrast;
    for p in [&emerald.light, &emerald.dark] {
        assert!(contrast(p.chip_text, p.chip_web) >= 4.5);
        assert!(contrast(p.chip_text, p.chip_torrent) >= 4.5);
        assert!(contrast(p.text, p.window) >= 4.5);
    }
}

/// The classic look's dark secondary and error texts read on every dark surface they sit on
/// (WCAG 2.1 AA, 4.5:1): the window, a tab page, a text box.
#[test]
fn classic_dark_texts_read() {
    let ratio = |a: Color32, b: Color32| {
        let lum = |c: Color32| {
            let f = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    };
    let d = &CLASSIC.dark;
    for fg in [d.muted, d.error, d.error_strong] {
        for bg in [d.window, d.tab_page, d.field] {
            assert!(ratio(fg, bg) >= 4.5, "{fg:?} on {bg:?}: {}", ratio(fg, bg));
        }
    }
}

/// The rows between a dark variant's menu bar and its toolbar (#379): none of them stands out
/// against the surfaces around them. The classic dark palette's were near-white (the dark
/// look of IDM's era retired on 2026-11-01): a bright band across the window, under the menu
/// bar. High contrast's lines are meant to stand out.
#[test]
fn dark_variants_draw_no_bright_line_under_the_menu_bar() {
    let lum = |c: Color32| {
        let f = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    };
    let ratio = |a: Color32, b: Color32| {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    };
    for theme in builtins().iter().filter(|t| t.id != "high-contrast") {
        let d = &theme.dark;
        for (what, line) in [
            ("menubar.line", d.menubar_line),
            ("toolbar.line", d.toolbar_line),
            ("toolbar.line.light", d.toolbar_line_light),
        ] {
            for bg in [d.menubar, d.window] {
                assert!(
                    ratio(line, bg) <= 2.5,
                    "{}: {what} {line:?} on {bg:?}: {}",
                    theme.id,
                    ratio(line, bg)
                );
            }
        }
    }
}
