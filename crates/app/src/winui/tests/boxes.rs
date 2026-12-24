//! Text boxes under a right click and under an open menu.

use super::*;

/// One pass with a text box holding `value`, `events` in, then (`menu`) an open menu drawn after
/// it. Returns the text selected in the box, and whether the menu got typed text.
fn pass(
    ctx: &egui::Context,
    value: &mut String,
    events: Vec<egui::Event>,
    focus: bool,
    menu: bool,
) -> (std::ops::Range<usize>, bool) {
    let input = egui::RawInput {
        events,
        ..Default::default()
    };
    let mut got = (0..0, false);
    let mut out = ctx.run_ui(input, |ui| {
        let rc = Rect::from_min_size(pos2(20.0, 20.0), egui::vec2(200.0, 21.0));
        let resp = edit_light(ui, rc, value, true, false);
        if focus {
            resp.request_focus();
        }
        let range = egui::text_edit::TextEditState::load(ui.ctx(), resp.id)
            .and_then(|s| s.cursor.char_range())
            .map(|r| (r.primary.index.0, r.secondary.index.0))
            .unwrap_or_default();
        got.0 = range.0.min(range.1)..range.0.max(range.1);
        if menu {
            menu_is_open(ui.ctx());
            got.1 = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(_))));
        }
    });
    out.textures_delta.clear();
    got
}

/// Where the caret stands in a focused box 200 px wide from x 20, laid out from the right or not.
fn caret_at_the_end_of(value: &str, from_the_right: bool) -> f32 {
    let ctx = context();
    let mut value = value.to_owned();
    let mut x = 0.0;
    for _ in 0..3 {
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let _s = Surface::enter_if(from_the_right, 0.0, 240.0);
            let rc = Rect::from_min_size(pos2(20.0, 20.0), egui::vec2(200.0, 21.0));
            edit_light(ui, rc, &mut value, true, false).request_focus();
        });
        out.textures_delta.clear();
        x = out
            .platform_output
            .ime
            .map_or(0.0, |ime| ime.cursor_rect.center().x);
    }
    x
}

/// Save As in Arabic showed a long path's start: its end, the file's name, was cut off.
#[test]
fn a_long_path_shows_its_end_in_a_box_laid_out_from_the_right_too() {
    let long = r"D:\Downloads\Compressed\a folder with a long name\holiday-photos.zip";
    for rtl in [false, true] {
        let x = caret_at_the_end_of(long, rtl);
        assert!(
            (190.0..=221.0).contains(&x),
            "right to left {rtl}: the caret at {x}"
        );
    }
    // A short one stays at its side.
    assert!(caret_at_the_end_of("a.zip", false) < 80.0);
    assert!(caret_at_the_end_of("a.zip", true) > 190.0);
}

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    let mut defs = egui::FontDefinitions::default();
    install_fonts(&mut defs, None);
    ctx.set_fonts(defs);
    ctx
}

fn right(at: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: Default::default(),
    }
}

/// Select all, then a right click on the text for Copy: the caret went to the click, and Copy had
/// nothing to copy.
#[test]
fn a_right_click_on_selected_text_keeps_it_selected() {
    let ctx = context();
    let mut value = "selected text".to_owned();
    pass(&ctx, &mut value, Vec::new(), true, false);
    let all = egui::Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    let (all, _) = pass(&ctx, &mut value, vec![all], false, false);
    assert_eq!(all, 0..13);
    let on = pos2(40.0, 30.0);
    pass(
        &ctx,
        &mut value,
        vec![egui::Event::PointerMoved(on)],
        false,
        false,
    );
    let (down, _) = pass(&ctx, &mut value, vec![right(on, true)], false, false);
    assert_eq!(down, 0..13);
    let (up, _) = pass(&ctx, &mut value, vec![right(on, false)], false, false);
    assert_eq!(up, 0..13);
}

/// The menu's letters (P for Paste) were typed into the box under it too.
#[test]
fn a_letter_for_an_open_menu_is_not_typed() {
    let ctx = context();
    let mut value = String::new();
    let typed = || vec![egui::Event::Text("p".to_owned())];
    pass(&ctx, &mut value, Vec::new(), true, false);
    pass(&ctx, &mut value, Vec::new(), false, true);
    let (_, seen) = pass(&ctx, &mut value, typed(), false, true);
    assert_eq!(value, "", "typed under the menu");
    assert!(seen, "the menu didn't get its letter");
    // Closed: the box has its keys again.
    pass(&ctx, &mut value, Vec::new(), false, false);
    pass(&ctx, &mut value, Vec::new(), false, false);
    pass(&ctx, &mut value, typed(), false, false);
    assert_eq!(value, "p");
}
