//! The Scheduler's tests: its pickers' patterns, the draft's merges, a queue's form.

use super::*;

fn piece(field: Option<usize>, shown: &str, room: &str, gap: f32) -> DatePiece {
    DatePiece {
        field,
        shown: shown.into(),
        room: room.into(),
        gap,
    }
}

/// The date box's pieces: English keeps IDM's fields and gaps (`Thursday,` 5 `November` 5
/// `19,` 4 `2026` 4, the numbers as wide as their widest), German its own order and dots,
/// Spanish its words between the fields, Japanese its characters after them.
#[test]
fn the_date_box_follows_the_long_date_in_use() {
    let d = NaiveDate::from_ymd_opt(2026, 11, 19).unwrap();
    let english = crate::regional::resolve(
        "en",
        &crate::regional::Formats {
            custom: false,
            order: crate::regional::DateOrder::Mdy,
            clock24: false,
            week_start: 0,
        },
    );
    let w = english.words();
    let parts = date_parts(&english.long);
    assert_eq!(reading_order(&parts), [0, 1, 2, 3]);
    assert_eq!(
        date_pieces(&parts, d, &w.get()),
        [
            piece(Some(0), "Thursday,", "Thursday,", 5.0),
            piece(Some(1), "November", "November", 5.0),
            piece(Some(2), "19,", "00,", 4.0),
            piece(Some(3), "2026", "0000", 4.0),
        ]
    );
    let names = |code: &str| {
        let l = crate::datefmt::lang(code).unwrap();
        (
            l,
            crate::datefmt::Words {
                months: &l.months,
                weekdays: &l.weekdays,
                am: "AM",
                pm: "PM",
                digits: None,
            },
        )
    };
    let (de, w) = names("de");
    let parts = date_parts(de.long);
    assert_eq!(reading_order(&parts), [0, 2, 1, 3]);
    assert_eq!(
        date_pieces(&parts, d, &w),
        [
            piece(Some(0), "Donnerstag,", "Donnerstag,", 5.0),
            piece(Some(2), "19.", "00.", 4.0),
            piece(Some(1), "November", "November", 5.0),
            piece(Some(3), "2026", "0000", 4.0),
        ]
    );
    let (es, w) = names("es");
    let pieces = date_pieces(&date_parts(es.long), d, &w);
    let shown: Vec<&str> = pieces.iter().map(|p| p.shown.as_str()).collect();
    assert_eq!(shown, ["jueves,", "19", "de", "noviembre", "de", "2026"]);
    assert_eq!(pieces[2].field, None);
    let (ja, w) = names("ja");
    let parts = date_parts(ja.long);
    assert_eq!(reading_order(&parts), [3, 1, 2, 0]);
    let pieces = date_pieces(&parts, d, &w);
    let shown: Vec<&str> = pieces.iter().map(|p| p.shown.as_str()).collect();
    assert_eq!(shown, ["2026年", "11月", "19日", "木曜日"]);
    assert_eq!(pieces[1].gap, 0.0, "no space between them");
}

/// The time box's fields and the text between them, as the time pattern in use writes a
/// time: AM/PM after IDM's time, before the Korean one, none on a 24-hour clock.
#[test]
fn the_time_box_follows_the_time_in_use() {
    use PickerPart::{Field, Text};
    assert_eq!(
        time_parts("h:mm:ss a", false),
        [
            Field(0, 1),
            Text(":".into()),
            Field(1, 2),
            Text(":".into()),
            Field(2, 2),
            Text(" ".into()),
            Field(3, 1),
        ]
    );
    let ko = time_parts("a h:mm:ss", false);
    assert_eq!(reading_order(&ko), [3, 0, 1, 2]);
    assert_eq!(step_field(&reading_order(&ko), 2, 1), 2, "kept within");
    assert_eq!(step_field(&reading_order(&ko), 0, -1), 3);
    let de = time_parts("HH:mm:ss", true);
    assert_eq!(reading_order(&de), [0, 1, 2]);
    // A 12-hour pattern without its mark gets one after the time; a 24-hour clock none.
    assert_eq!(reading_order(&time_parts("h:mm:ss", false)), [0, 1, 2, 3]);
    assert_eq!(reading_order(&time_parts("h:mm:ss a", true)), [0, 1, 2]);
    // Text that is only space at an end has no place in the box; words stay.
    assert_eq!(
        time_parts("H:mm:ss \u{433}.", true).last(),
        Some(&Text(" \u{433}.".into()))
    );
}

#[test]
fn the_draft_keeps_its_order_and_the_lists_changes() {
    // Opened with 1 2 3; the Scheduler moved 3 up and removed 1; meanwhile the main window
    // deleted 2 and added 4.
    assert_eq!(merge_items(&[1, 2, 3], &[3, 2], &[1, 3, 4]), vec![3, 4]);
    // Nothing changed elsewhere: the draft as it is.
    assert_eq!(merge_items(&[1, 2], &[2, 1], &[1, 2]), vec![2, 1]);
}

#[test]
fn a_form_round_trips_a_queue() {
    let mut q = Queue::new("Q", false);
    q.schedule.start_at = Some((6, 15, 0));
    q.schedule.once = Some((2026, 11, 2));
    q.schedule.turn_off = Some(TurnOff::Hibernate);
    q.schedule.retries = Some(3);
    q.files_at_once = 2;
    let mut back = Queue::new("Q", false);
    Form::of(&q).apply_to(&mut back);
    assert_eq!(back, q);
}

#[test]
fn unchecked_options_are_off_but_keep_their_values_in_the_form() {
    let q = Queue::new("Q", false);
    let mut f = Form::of(&q);
    assert_eq!(f.start_at, (23, 0, 0), "IDM's default time");
    assert_eq!(f.stop_at, (7, 30, 0));
    f.start_at = (5, 0, 0);
    let mut out = q.clone();
    f.apply_to(&mut out);
    assert_eq!(out.schedule.start_at, None);
    assert_eq!(out.files_at_once, 4);
    // "Once on" a date, its start time unticked and ticked again: still that date, not every day.
    f.start_at_on = true;
    f.once = true;
    f.date = NaiveDate::from_ymd_opt(2027, 1, 3).unwrap();
    f.apply_to(&mut out);
    let mut again = Form::of(&out);
    again.start_at_on = false;
    again.apply_to(&mut out);
    assert_eq!(out.schedule.start_at, None);
    let mut again = Form::of(&out);
    again.start_at_on = true;
    again.apply_to(&mut out);
    assert_eq!(out.schedule.once, Some((2027, 1, 3)));
}

#[test]
fn months_clamp_their_last_day() {
    let jan31 = NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
    assert_eq!(
        add_months(jan31, 1),
        NaiveDate::from_ymd_opt(2026, 2, 28).unwrap()
    );
    assert_eq!(
        add_months(jan31, -2),
        NaiveDate::from_ymd_opt(2025, 11, 30).unwrap()
    );
}
