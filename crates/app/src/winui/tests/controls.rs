//! Controls' states and pixels: keys handed on by a greyed control, labels centred, lines on whole
//! pixels, a paste in one line, pressed buttons in both themes.

use super::*;

#[test]
fn a_control_greyed_with_the_keys_hands_them_on() {
    let ctx = egui::Context::default();
    let a = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(75.0, 23.0));
    let b = a.translate(egui::vec2(0.0, 30.0));
    let mut first_id = None;
    // Labels from variables: the catalog's extractor takes literal ones as texts to translate.
    let (one, two) = ("OK", "Cancel");
    let frame = |enabled: bool, first_id: &mut Option<egui::Id>| {
        let mut second = None;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let kind = if enabled {
                ButtonKind::Normal
            } else {
                ButtonKind::Disabled
            };
            let r = button(ui, a, one, kind, false, None);
            if first_id.is_none() {
                r.request_focus();
            }
            *first_id = Some(r.id);
            second = Some(button(ui, b, two, ButtonKind::Normal, false, None).id);
        });
        out.textures_delta.clear();
        second.unwrap()
    };
    frame(true, &mut first_id);
    frame(true, &mut first_id);
    assert!(ctx.memory(|m| m.has_focus(first_id.unwrap())));
    // Greyed: the next button has the keys (egui had kept them on the greyed one).
    let second = frame(false, &mut first_id);
    frame(false, &mut first_id);
    assert!(
        ctx.memory(|m| m.has_focus(second)),
        "{:?}",
        ctx.memory(|m| m.focused())
    );
}

#[test]
fn button_labels_stay_centred_in_taller_buttons() {
    // The measured heights keep their measured baselines.
    assert_eq!(button_baseline(21.0), 13.0);
    assert_eq!(button_baseline(19.0), 13.0);
    assert_eq!(button_baseline(23.0), 14.0);
    // Taller: the label moves down by half the extra height.
    assert_eq!(button_baseline(25.0), 15.0);
    assert_eq!(button_baseline(27.0), 16.0);
    // Text boxes and read-only fields centre the same way.
    assert_eq!(baseline_in(100.0, 21.0), 113.0);
    assert_eq!(baseline_in(100.0, 23.0), 114.0);
    assert_eq!(baseline_in(100.0, 26.0), 116.0);
}

#[test]
fn lines_land_on_whole_pixels_at_any_scaling() {
    let r = Rect::from_min_max(pos2(10.0, 3.0), pos2(11.0, 4.0));
    assert_eq!(snap(1.0, r), r);
    // 125 %: a 1 pt line at x 10 → pixels 12.5..13.75: one whole pixel, on the grid.
    let s = snap(1.25, r);
    assert_eq!(
        ((s.min.x * 1.25).fract(), (s.max.x * 1.25).fract()),
        (0.0, 0.0)
    );
    assert!(s.width() * 1.25 >= 1.0);
}

#[test]
fn a_paste_into_one_line_is_one_clean_line() {
    assert_eq!(single_line("https://x/a.zip\r\n"), "https://x/a.zip");
    assert_eq!(single_line("a\r\nb\tc\u{7}"), "a b c");
}

#[test]
fn a_pressed_button_looks_pressed_in_both_themes() {
    // Issue #7: pressed was #f5f5f5 against hot #f6f6f6, the same to the eye.
    for theme in crate::palette::builtins() {
        for c in [&theme.light, &theme.dark] {
            button_states_differ(c, theme.controls.button);
        }
    }
}

fn button_states_differ(c: &crate::palette::Palette, look: crate::palette::ButtonLook) {
    let button_colors = |kind, state, c| button_colors_in(kind, state, c, look);
    {
        for kind in [ButtonKind::Normal, ButtonKind::Default] {
            let rest = button_colors(kind, State::Normal, c);
            let hot = button_colors(kind, State::Hot, c);
            let pressed = button_colors(kind, State::Pressed, c);
            // KDE: the edge takes the accent under the pointer, the face pressed; the label
            // stays.
            if look == crate::palette::ButtonLook::Breeze {
                assert_ne!(hot.border, rest.border, "hot takes the accent's edge");
                assert_ne!(pressed.fill, rest.fill, "pressed tints the face");
                assert_eq!(pressed.bottom, pressed.border, "one edge all round");
                continue;
            }
            // The era themes: pressed deepens the face; under the pointer the face lightens
            // (Windows 7, Mac OS X) or Windows XP's glow shows inside the edge.
            use crate::palette::ButtonLook as B;
            if matches!(look, B::Luna | B::Aero | B::Aqua) {
                assert_ne!(pressed.fill, rest.fill, "pressed deepens the face");
                if look == B::Luna {
                    assert!(c.button_glow.a() > 0, "XP glows under the pointer");
                } else {
                    assert_ne!(hot.fill, rest.fill, "hot differs from rest");
                }
                continue;
            }
            assert_ne!(pressed.text, rest.text, "pressed dims the label");
            assert_eq!(
                pressed.bottom, pressed.border,
                "pressed flattens the bottom edge"
            );
            // A flat style (Windows 8) has no darker bottom edge; pressed is then told by
            // its face.
            if c.button_bottom != c.button_border {
                assert_ne!(
                    rest.bottom, rest.border,
                    "at rest the bottom edge is darker"
                );
            } else {
                assert_ne!(
                    pressed.fill, rest.fill,
                    "a flat button's pressed face differs"
                );
            }
            assert_ne!(hot.fill, rest.fill, "hot differs from rest");
        }
        let disabled = button_colors(ButtonKind::Disabled, State::Disabled, c);
        let enabled = button_colors(ButtonKind::Normal, State::Normal, c);
        let gap = |a: Color32, b: Color32| (a.r() as i32 - b.r() as i32).abs();
        assert!(
            gap(disabled.text, enabled.text) >= 0x50,
            "disabled text is clearly dimmer"
        );
    }
}

#[test]
fn control_states_open_and_tint() {
    assert_eq!(State::Hot.open_if(true), State::Open);
    assert_eq!(State::Normal.open_if(true), State::Open);
    assert_eq!(State::Pressed.open_if(true), State::Pressed);
    assert_eq!(State::Disabled.open_if(true), State::Disabled);
    assert_eq!(State::Hot.open_if(false), State::Hot);
    let (light, dark) = (
        &crate::palette::CLASSIC.light,
        &crate::palette::CLASSIC.dark,
    );
    for c in [light, dark] {
        assert_eq!(subtle_fill(State::Normal, c), None);
        assert_eq!(subtle_fill(State::Disabled, c), None);
        let grey = |s| subtle_fill(s, c).unwrap().r();
        // Pressed (and open) is deeper than hot, on either surface.
        assert!(grey(State::Pressed) < grey(State::Hot));
        assert_eq!(subtle_fill(State::Open, c), subtle_fill(State::Pressed, c));
    }
    assert!(
        highlight_fill(State::Pressed, light).unwrap().r()
            < highlight_fill(State::Hot, light).unwrap().r()
    );
    // Windows 11 boxes: deeper under the pointer, deeper still pressed.
    // Light: darker under the pointer, darker still pressed. Dark: lighter under the
    // pointer, lighter still pressed (Windows 11). The three differ; disabled is empty.
    let fill = |s, c| fluent_box_in(s, c).0.unwrap().r();
    assert!(
        fill(State::Pressed, light) < fill(State::Hot, light)
            && fill(State::Hot, light) < fill(State::Normal, light)
    );
    assert!(
        fill(State::Normal, dark) < fill(State::Hot, dark)
            && fill(State::Hot, dark) < fill(State::Pressed, dark)
    );
    for c in [light, dark] {
        assert_eq!(fluent_box_in(State::Disabled, c).0, None);
    }
}

/// What a number box holds after `keys` were typed into it (focused, the caret at its end),
/// and after it was left.
fn typed_number(start: &str, min: u64, max: u64, keys: &[&str]) -> (String, String) {
    let ctx = egui::Context::default();
    let mut defs = egui::FontDefinitions::default();
    install_fonts(&mut defs, None);
    ctx.set_fonts(defs);
    let rc = Rect::from_min_size(pos2(20.0, 20.0), egui::vec2(72.0, 21.0));
    let mut value = start.to_owned();
    // `focus`: asked on the next pass; `leave`: the box gives the keys up.
    let pass = |value: &mut String, events: Vec<egui::Event>, focus: bool, leave: bool| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let r = number_field(ui, rc, value, min, max, true, egui::Color32::WHITE);
            if focus {
                r.request_focus();
            }
            if leave {
                r.surrender_focus();
            }
        });
        out.textures_delta.clear();
    };
    pass(&mut value, Vec::new(), true, false);
    let end = egui::Event::Key {
        key: egui::Key::End,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    };
    pass(&mut value, vec![end], false, false);
    for k in keys {
        pass(
            &mut value,
            vec![egui::Event::Text((*k).to_owned())],
            false,
            false,
        );
    }
    let typed = value.clone();
    pass(&mut value, Vec::new(), false, true);
    pass(&mut value, Vec::new(), false, false);
    (typed, value)
}

#[test]
fn a_full_number_box_takes_the_next_key() {
    // The search's speed box held "1024" with 1024 its most: a key typed at its end did
    // nothing (the box kept as many digits as its most has), which read as "can't edit".
    let (typed, left) = typed_number("1024", 4, 1024, &["5"]);
    assert_eq!(typed, "10245", "the key shows, red, its range under it");
    assert_eq!(left, "1024", "left, it comes back into range");
    let (typed, left) = typed_number("64", 4, 8192, &["0", "0"]);
    assert_eq!((typed.as_str(), left.as_str()), ("6400", "6400"));
    // Letters are left out (and the range shows for a moment to say why).
    let (typed, _) = typed_number("12", 1, 999, &["a", "3"]);
    assert_eq!(typed, "123");
}

#[test]
fn a_number_box_keeps_digits_only() {
    let mut v = "1a2 3".to_owned();
    assert!(number_clean(&mut v), "something was left out");
    assert_eq!(v, "123");
    let mut v = "4096".to_owned();
    assert!(!number_clean(&mut v));
    let mut v = "9".repeat(40);
    number_clean(&mut v);
    assert_eq!(v.len(), 18, "never past what a u64 reads");
    assert!(v.parse::<u64>().is_ok());
}
