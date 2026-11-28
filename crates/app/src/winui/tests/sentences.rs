//! Sentences with boxes in them (`SentenceLine`): pieces split at the boxes, the boxes placed as
//! the translation reads, from the right in right-to-left languages.

use super::*;

/// 6 px per character: a stand-in for the font.
fn w(s: &str) -> f32 {
    6.0 * s.chars().count() as f32
}

fn limits_lines() -> [SentenceLine; 2] {
    // Options → Connection's Download limits, as IDM places them.
    let line = |lead_baseline: f32, y: f32, gap: f32, baseline: f32| SentenceLine {
        lead: Lead::Right(170.0),
        lead_baseline,
        boxes: pos2(178.0, y),
        gap,
        baseline,
    };
    [
        line(345.0, 330.0, 8.0, 346.0),
        line(366.0, 351.0, 11.0, 364.0),
    ]
}

const BOXES: [(&str, egui::Vec2); 2] = [
    ("mb", egui::Vec2::new(36.0, 20.0)),
    ("hours", egui::Vec2::new(36.0, 20.0)),
];

#[test]
fn pieces_split_at_the_boxes_only() {
    let rows = sentence_pieces("Get {n} of {mb} MB\n{hours} h", &["mb", "hours"]);
    assert_eq!(
        rows,
        vec![
            vec![
                Piece::Text("Get {n} of"),
                Piece::Slot("mb"),
                Piece::Text("MB")
            ],
            vec![Piece::Slot("hours"), Piece::Text("h")],
        ]
    );
}

#[test]
fn a_long_right_aligned_lead_stays_in_the_window() {
    let w = |s: &str| 6.0 * s.chars().count() as f32;
    // 240 px ending at 170 would start at -70: it starts at the window's edge instead and the
    // box moves right to make room.
    let template = format!("{} {{mb}} MB\nevery {{hours}} hours", "x".repeat(40));
    let (texts, rects) = sentence_layout(&template, &limits_lines(), &BOXES, w, 6.0);
    assert_eq!(texts[0].0, 6.0);
    assert_eq!(rects[0].min.x, 6.0 + 240.0 + 3.0);
    // The second line, short, keeps its English place.
    assert_eq!(rects[1].min.x, 178.0);
}

#[test]
fn english_lands_where_the_pieces_were() {
    let (texts, rects) = sentence_layout(
        "Download no more than {mb} MBytes\nevery {hours} hours",
        &limits_lines(),
        &BOXES,
        w,
        f32::MIN,
    );
    let lead = w("Download no more than");
    assert_eq!(
        texts,
        vec![
            (170.0 - lead, 345.0, "Download no more than".to_owned()),
            (222.0, 346.0, "MBytes".to_owned()),
            (170.0 - w("every"), 366.0, "every".to_owned()),
            (225.0, 364.0, "hours".to_owned()),
        ]
    );
    assert_eq!(
        rects[0],
        Rect::from_min_size(pos2(178.0, 330.0), vec2(36.0, 20.0))
    );
    assert_eq!(
        rects[1],
        Rect::from_min_size(pos2(178.0, 351.0), vec2(36.0, 20.0))
    );
}

#[test]
fn a_translation_moves_the_boxes() {
    // Boxes first on each line, the hours on the first line.
    let (texts, rects) =
        sentence_layout("{hours} h: {mb} MB", &limits_lines(), &BOXES, w, f32::MIN);
    assert_eq!(rects[1].min, pos2(178.0, 330.0));
    assert_eq!(texts[0], (222.0, 346.0, "h:".to_owned()));
    assert_eq!(rects[0].min, pos2(222.0 + w("h:") + 8.0, 330.0));
    assert_eq!(texts[1].0, rects[0].right() + 8.0);
}

#[test]
fn a_long_lead_pushes_a_left_aligned_box() {
    let line = [SentenceLine {
        lead: Lead::Left(242.0),
        lead_baseline: 66.0,
        boxes: pos2(297.0, 53.0),
        gap: 5.0,
        baseline: 66.0,
    }];
    let files = [("files", vec2(39.0, 23.0))];
    let (_, rects) = sentence_layout("Download {files} files", &line, &files, w, f32::MIN);
    assert_eq!(rects[0].min.x, 297.0);
    let (_, rects) = sentence_layout("Herunterladen {files} Dateien", &line, &files, w, f32::MIN);
    assert_eq!(rects[0].min.x, 242.0 + w("Herunterladen") + 3.0);
}

#[test]
fn a_sentence_runs_from_the_right() {
    // Download limits as English places them, then mirrored: the lead text starts at the
    // right (its pen is mirrored by `text`), the boxes follow to its left.
    let (texts, rects) = sentence_layout(
        "Download no more than {mb} MBytes\nevery {hours} hours",
        &limits_lines(),
        &BOXES,
        w,
        f32::MIN,
    );
    let _s = Surface::enter_if(true, 0.0, 400.0);
    let shown: Vec<Rect> = rects.into_iter().map(rect).collect();
    assert_eq!(
        shown[0],
        Rect::from_min_size(pos2(400.0 - 178.0 - 36.0, 330.0), vec2(36.0, 20.0))
    );
    // The lead's English box ends at 170: on screen it starts there from the right, right of
    // the box.
    let lead = &texts[0];
    let lead_box = rect(Rect::from_min_size(
        pos2(lead.0, 0.0),
        vec2(w(&lead.2), 1.0),
    ));
    assert_eq!(lead_box.left(), 400.0 - 170.0);
    assert!(lead_box.left() > shown[0].right());
}

#[test]
fn extra_lines_join_the_last_and_a_missing_box_still_shows() {
    let (texts, rects) = sentence_layout("a {mb}\nb\nc", &limits_lines(), &BOXES, w, f32::MIN);
    assert_eq!(texts.last().unwrap().2, "c");
    assert_eq!(texts.last().unwrap().1, 364.0);
    assert!(rects[1].min.x > 170.0);
}
