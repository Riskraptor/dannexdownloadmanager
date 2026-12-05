//! Row lists: the glide, the wheel's whole rows, and the rows accessibility tools can reach.

use super::*;

/// A glide covers most of its way at first and slows as it nears, never going past its
/// target and ending on it exactly; it goes either way.
#[test]
fn a_glide_eases_to_its_target() {
    let mut pos = 0.0;
    let mut steps = Vec::new();
    for _ in 0..60 {
        pos = glide_toward(pos, 51.0, 1.0 / 60.0);
        steps.push(pos);
    }
    assert!(steps[0] > 10.0 && steps[0] < 51.0, "{steps:?}");
    assert!(steps.windows(2).all(|w| w[1] >= w[0] && w[1] <= 51.0));
    let gains: Vec<f32> = steps.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gains[0] > gains[3], "slows down: {gains:?}");
    let there = steps.iter().position(|&p| p == 51.0).expect("arrives");
    assert!(
        there < 20,
        "in about a sixth of a second at 60 Hz: {there} frames"
    );
    assert_eq!(
        glide_toward(100.0, 49.0, 1.0),
        49.0,
        "a long frame: there at once"
    );
    assert!(glide_toward(100.0, 49.0, 1.0 / 60.0) < 100.0);
    assert_eq!(glide_toward(5.0, 5.0, 0.0), 5.0);
}

/// The wheel glides a row list to where its notch takes it, part of the way at the first
/// frame and the rest over the next ones, ending on a whole row; the keys move it at once,
/// by whole rows, ending the glide.
#[test]
fn the_wheel_glides_a_row_list_to_whole_rows() {
    let ctx = egui::Context::default();
    let mut defs = egui::FontDefinitions::default();
    install_fonts(&mut defs, None);
    ctx.set_fonts(defs);
    let mut st = RowList::default();
    let mut t = 0.0;
    let mut frame = |st: &mut RowList, events: Vec<egui::Event>| {
        t += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))),
            time: Some(t),
            predicted_dt: 1.0 / 60.0,
            events,
            ..Default::default()
        };
        let mut ev = RowEvents::default();
        let mut out = ctx.run_ui(input, |ui| {
            let rc = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(200.0, 102.0));
            ev = row_list(ui, "glide-rows", rc, 100, 20.0, st, |_, _, _, _, _| {});
        });
        out.textures_delta.clear();
        ev
    };
    frame(&mut st, vec![egui::Event::PointerMoved(pos2(50.0, 50.0))]);
    let notch = || egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, -1.0),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    };
    #[cfg(windows)]
    let lines = crate::win32::wheel_lines();
    #[cfg(unix)]
    let lines = crate::unix::wheel_lines();
    // Five rows show in the box: a page if the system scrolls pages.
    let rows = lines.unwrap_or(5.0).round() as usize;
    frame(&mut st, vec![notch()]);
    let first = st.first as f32 * 20.0 + st.px;
    assert!(
        first > 0.0 && first < rows as f32 * 20.0,
        "part of the way: {first}"
    );
    for _ in 0..40 {
        frame(&mut st, vec![]);
    }
    assert_eq!((st.first, st.px), (rows, 0.0), "on a whole row");
    // Another notch, then a key halfway: at once, on whole rows.
    frame(&mut st, vec![notch()]);
    assert!(st.px > 0.0 || st.first > rows);
    st.selected = Some(rows + 40);
    st.pending = true;
    frame(&mut st, vec![]);
    assert_eq!(st.px, 0.0);
    let at = st.first;
    for _ in 0..10 {
        frame(&mut st, vec![]);
    }
    assert_eq!(st.first, at, "the glide ended there");
}

/// A row list drawn headless with AccessKit on: its rows' nodes (role, name, place in the
/// list) and the list's state after the frame.
struct Drawn {
    rows: Vec<(egui::accesskit::NodeId, String, usize, usize)>,
    list_children: usize,
    st: RowList,
    events: RowEvents,
    took: std::time::Duration,
}

fn draw_list(ctx: &egui::Context, n: usize, st: RowList, events: Vec<egui::Event>) -> Drawn {
    let mut st = st;
    let mut ev = RowEvents::default();
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))),
        events,
        ..Default::default()
    };
    let started = std::time::Instant::now();
    let mut out = ctx.run_ui(input, |ui| {
        let rc = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(200.0, 102.0));
        ev = row_list(ui, "test-rows", rc, n, 20.0, &mut st, |_, _, i, _, look| {
            look.name = format!("Row {i}");
        });
    });
    let took = started.elapsed();
    out.textures_delta.clear();
    let update = out
        .platform_output
        .accesskit_update
        .expect("AccessKit is on");
    let mut rows = Vec::new();
    let by_id: std::collections::HashMap<_, _> =
        update.nodes.iter().map(|(id, n)| (*id, n)).collect();
    // The list's rows as a screen reader sees them: its children, through the containers
    // that AccessKit leaves out.
    fn options(
        by_id: &std::collections::HashMap<egui::accesskit::NodeId, &egui::accesskit::Node>,
        node: &egui::accesskit::Node,
    ) -> usize {
        node.children()
            .iter()
            .filter_map(|c| by_id.get(c))
            .map(|c| match c.role() {
                egui::accesskit::Role::ListBoxOption => 1,
                egui::accesskit::Role::GenericContainer => options(by_id, c),
                _ => 0,
            })
            .sum()
    }
    let mut list_children = 0;
    for (id, node) in &update.nodes {
        match node.role() {
            egui::accesskit::Role::ListBoxOption => rows.push((
                *id,
                node.label().unwrap_or_default().to_owned(),
                node.position_in_set().unwrap_or(0),
                node.size_of_set().unwrap_or(0),
            )),
            egui::accesskit::Role::ListBox => list_children = options(&by_id, node),
            _ => {}
        }
    }
    rows.sort_by_key(|r| r.2);
    Drawn {
        rows,
        list_children,
        st,
        events: ev,
        took,
    }
}

fn ask(target: egui::accesskit::NodeId, action: egui::accesskit::Action) -> egui::Event {
    egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
        action,
        target_tree: egui::accesskit::TreeId::ROOT,
        target_node: target,
        data: None,
    })
}

/// #111: every row of a short list is in the accessibility tree, in view or not, inside the
/// list, named, with its place; a screen reader can scroll one into view or select it.
#[test]
fn every_row_of_a_short_list_is_reachable() {
    use egui::accesskit::Action;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let st = RowList::default();
    let d = draw_list(&ctx, 40, st, vec![]);
    let d = draw_list(&ctx, 40, d.st, vec![]);
    assert_eq!(d.rows.len(), 40, "every row has a node");
    assert_eq!(d.list_children, 40, "inside the list");
    for (i, (_, name, pos, size)) in d.rows.iter().enumerate() {
        assert_eq!(
            (name.as_str(), *pos, *size),
            (format!("Row {i}").as_str(), i, 40)
        );
    }
    assert_eq!(d.st.first, 0);
    // Scroll into view: row 35 shows (the view is 5 rows).
    let row35 = d.rows[35].0;
    let d = draw_list(&ctx, 40, d.st, vec![ask(row35, Action::ScrollIntoView)]);
    assert!((d.st.first..d.st.first + 5).contains(&35), "{:?}", d.st);
    // Select (AccessKit's click) a row out of view: selected and brought into view.
    let row2 = d.rows[2].0;
    let d = draw_list(&ctx, 40, d.st, vec![ask(row2, Action::Click)]);
    assert_eq!((d.st.selected, d.events.picked), (Some(2), Some(2)));
    let d = draw_list(&ctx, 40, d.st, vec![]);
    assert!((d.st.first..d.st.first + 5).contains(&2), "{:?}", d.st);
}

/// #111: a list of thousands (a playlist, #69) exposes a bounded window of rows around the
/// view, each with its place among all of them, so a frame costs what a short list's does.
#[test]
fn a_long_list_exposes_a_window_of_rows_around_the_view() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let st = RowList {
        first: 5_000,
        ..RowList::default()
    };
    let d = draw_list(&ctx, 10_000, st, vec![]);
    let d = draw_list(&ctx, 10_000, d.st, vec![]);
    assert_eq!(d.rows.len(), A11Y_ROWS);
    let (lo, hi) = (d.rows[0].2, d.rows[A11Y_ROWS - 1].2);
    assert!(lo < 5_000 && hi >= 5_004, "{lo}..={hi}");
    assert!(d.rows.iter().all(|r| r.3 == 10_000));
    // Timing, for the record (cargo test --release -- --nocapture): AccessKit on vs off.
    let mut on = std::time::Duration::ZERO;
    let mut st = d.st;
    for _ in 0..20 {
        let d = draw_list(&ctx, 10_000, st, vec![]);
        on += d.took;
        st = d.st;
    }
    let off_ctx = egui::Context::default();
    let mut off = std::time::Duration::ZERO;
    for _ in 0..20 {
        let started = std::time::Instant::now();
        let mut out = off_ctx.run_ui(egui::RawInput::default(), |ui| {
            let rc = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(200.0, 102.0));
            row_list(
                ui,
                "test-rows",
                rc,
                10_000,
                20.0,
                &mut st,
                |_, _, i, _, look| {
                    look.name = format!("Row {i}");
                },
            );
        });
        off += started.elapsed();
        out.textures_delta.clear();
    }
    println!(
        "10,000 rows, a frame: {:?} with a screen reader on, {:?} off",
        on / 20,
        off / 20
    );
}

/// The rows a screen reader reaches out of view are made for their names only: their painter
/// lays out, measures and draws no text (2.3, item 21: painted as if seen, they took Link
/// grabber's first frame 100 ms with 5,000 links). The rows in view are drawn.
#[test]
fn rows_out_of_view_lay_out_no_text() {
    let ctx = egui::Context::default();
    let mut defs = egui::FontDefinitions::default();
    install_fonts(&mut defs, None);
    ctx.set_fonts(defs);
    ctx.enable_accesskit();
    let mut st = RowList::default();
    let (mut seen, mut unseen_rows) = (0, 0);
    for _ in 0..2 {
        (seen, unseen_rows) = (0, 0);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rc = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(200.0, 102.0));
            row_list(
                ui,
                "unseen-rows",
                rc,
                5_000,
                20.0,
                &mut st,
                |_, p, i, _, look| {
                    look.name = format!("Row {i}");
                    if unseen(p) {
                        unseen_rows += 1;
                        assert_eq!(text_width(p, "A file's name.zip"), 0.0);
                        assert_eq!(text(p, 0.0, 10.0, "A file's name.zip", TEXT()).width(), 0.0);
                    } else {
                        seen += 1;
                        assert!(text_width(p, "A file's name.zip") > 0.0);
                    }
                },
            );
        });
        out.textures_delta.clear();
    }
    // Four whole rows fit in its 100 points inside the border (one more, cut, while the view rests
    // between rows).
    assert!((4..=5).contains(&seen), "the rows in view: {seen}");
    assert_eq!(seen + unseen_rows, A11Y_ROWS);
}
