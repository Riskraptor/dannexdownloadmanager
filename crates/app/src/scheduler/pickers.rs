//! The Scheduler's time and date pickers (IDM's, in the time and long date patterns in use)
//! and the month calendar under a date picker.

use super::*;

/// Field text at English pen `x` with the selection look when it is the focused field; returns
/// its rect on screen.
pub(super) fn field(
    p: &egui::Painter,
    x: f32,
    base: f32,
    s: &str,
    selected: bool,
    enabled: bool,
) -> Rect {
    let w = winui::text_width(p, s);
    let rc = winui::rect(Rect::from_min_max(
        pos2(x - 1.0, base - 11.0),
        pos2(x + w + 1.0, base + 3.0),
    ));
    if selected && enabled {
        p.rect_filled(rc, 0.0, winui::SELECTION());
    }
    let c = match (enabled, selected) {
        (false, _) => LIGHT_DISABLED(),
        (true, true) => winui::SELECTION_TEXT(),
        (true, false) => LIGHT_TEXT(),
    };
    text(p, x, base, s, c);
    rc
}

/// Keyboard and wheel input for the focused picker field: (step, digit typed, move by).
/// Every picker's field and calendar closed (another queue, the Scheduler closing).
pub(super) fn close_pickers(ctx: &egui::Context, focus: &mut Focus) {
    focus.at = None;
    focus.typed.clear();
    let key = egui::Id::unique(("date-picker", "once-at"));
    ctx.data_mut(|d| {
        d.remove::<bool>(key);
        d.remove::<NaiveDate>(key.with("month"));
        d.remove::<NaiveDate>(key.with("cursor"));
    });
}

/// A time or date picker is one Tab stop: its field is chosen while it has the keys (Tab in:
/// the first), and none when they go elsewhere (it took arrows and digits meant for the box
/// Tab moved to).
pub(super) fn picker_focus(ui: &Ui, hold: &egui::Response, id: &'static str, focus: &mut Focus) {
    let ours = focus.at.is_some_and(|(fid, _)| fid == id);
    if hold.has_focus() {
        winui::keep_keys(ui, hold, true, true, false);
        if !ours {
            focus.at = Some((id, 0));
            focus.typed.clear();
        }
    } else if ours && !ui.input(|i| i.pointer.any_down()) {
        focus.at = None;
    }
}

pub(super) fn picker_keys(ui: &Ui, hovered: bool) -> (i32, Option<char>, i32) {
    ui.input(|i| {
        let mut step = 0;
        if i.key_pressed(egui::Key::ArrowUp) {
            step += 1;
        }
        if i.key_pressed(egui::Key::ArrowDown) {
            step -= 1;
        }
        if hovered {
            for e in &i.events {
                if let egui::Event::MouseWheel { delta, .. } = e
                    && delta.y != 0.0
                {
                    step += delta.y.signum() as i32;
                }
            }
        }
        let digit = i.events.iter().find_map(|e| match e {
            egui::Event::Text(t) => t.chars().find(|c| c.is_ascii_alphanumeric()),
            _ => None,
        });
        let mut mv = 0;
        if i.key_pressed(egui::Key::ArrowRight) {
            mv += 1;
        }
        if i.key_pressed(egui::Key::ArrowLeft) {
            mv -= 1;
        }
        (step, digit, mv)
    })
}

/// A part of a time or date picker, in reading order: a field (its number in the picker) or text
/// between fields, as the pattern in use writes it.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum PickerPart {
    /// A time's 0 hour, 1 minute, 2 second, 3 AM/PM; a date's 0 weekday, 1 month, 2 day, 3 year.
    /// With how many letters the pattern writes it (`HH`: 2, `MMMM`: 4).
    Field(usize, usize),
    Text(String),
}

/// The time picker's parts for the time pattern in use (`h:mm:ss a`, `HH:mm:ss`, Korean
/// `a h:mm:ss`): the hour, minute and second, AM/PM on a 12-hour clock (after the time when the
/// pattern has none), and the text between them.
pub(super) fn time_parts(pattern: &str, clock24: bool) -> Vec<PickerPart> {
    use crate::datefmt::Part;
    let mut out: Vec<PickerPart> = Vec::new();
    for p in crate::datefmt::parse(pattern) {
        let part = match p {
            Part::Field('h' | 'H' | 'k' | 'K', n) => PickerPart::Field(0, n),
            Part::Field('m', n) => PickerPart::Field(1, n),
            Part::Field('s', n) => PickerPart::Field(2, n),
            Part::Field('a' | 'b' | 'B', n) if !clock24 => PickerPart::Field(3, n),
            Part::Field(..) => continue,
            Part::Text(s) => PickerPart::Text(s),
        };
        push_part(&mut out, part);
    }
    if !clock24 && !out.iter().any(|p| matches!(p, PickerPart::Field(3, _))) {
        out.push(PickerPart::Text(" ".into()));
        out.push(PickerPart::Field(3, 1));
    }
    trim_parts(out)
}

/// `part` after `out`'s, unless it is a field `out` has already.
pub(super) fn push_part(out: &mut Vec<PickerPart>, part: PickerPart) {
    if let PickerPart::Field(f, _) = part
        && out
            .iter()
            .any(|q| matches!(q, PickerPart::Field(g, _) if *g == f))
    {
        return;
    }
    out.push(part);
}

/// `parts` without text that is only space before the first field or after the last: it has
/// no place in a box.
pub(super) fn trim_parts(mut parts: Vec<PickerPart>) -> Vec<PickerPart> {
    while matches!(parts.first(), Some(PickerPart::Text(s)) if s.trim().is_empty()) {
        parts.remove(0);
    }
    while matches!(parts.last(), Some(PickerPart::Text(s)) if s.trim().is_empty()) {
        parts.pop();
    }
    parts
}

/// The date picker's parts for the long date pattern in use (`EEEE, MMMM d, y`, German
/// `EEEE, d. MMMM y`, Japanese `y年M月d日EEEE`): the weekday, month, day and year, and the text
/// between them.
pub(super) fn date_parts(pattern: &str) -> Vec<PickerPart> {
    use crate::datefmt::Part;
    let mut out: Vec<PickerPart> = Vec::new();
    for p in crate::datefmt::parse(pattern) {
        let part = match p {
            Part::Field('E' | 'c' | 'e', n) => PickerPart::Field(0, n),
            Part::Field('M' | 'L', n) => PickerPart::Field(1, n),
            Part::Field('d', n) => PickerPart::Field(2, n),
            Part::Field('y' | 'Y' | 'u', n) => PickerPart::Field(3, n),
            Part::Field(..) => continue,
            Part::Text(s) => PickerPart::Text(s),
        };
        push_part(&mut out, part);
    }
    trim_parts(out)
}

/// One piece of a date picker's line: a field (`Some(its number)`) or text, what it shows (a
/// field with the punctuation after it: `Thursday,`, `19.`, `2026年`), the room it takes (a
/// number as wide as its widest digits, so the date doesn't move as it changes) and the gap
/// after it where the date has a space (IDM's: 5 px after a name, 4 after a number).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct DatePiece {
    pub(super) field: Option<usize>,
    pub(super) shown: String,
    pub(super) room: String,
    pub(super) gap: f32,
}

/// `parts` ([`date_parts`]) for `date` as pieces laid out one after the other.
pub(super) fn date_pieces(
    parts: &[PickerPart],
    date: NaiveDate,
    w: &crate::datefmt::Words,
) -> Vec<DatePiece> {
    let num = |v: i64, width: usize| crate::datefmt::number(v, width, w.digits);
    let mut out: Vec<DatePiece> = Vec::new();
    // A name's gap is wider than a number's (IDM's).
    let gap_after = |p: &DatePiece| match p.field {
        Some(0) => 5.0,
        Some(1) if p.room == p.shown => 5.0,
        _ => 4.0,
    };
    for part in parts {
        match part {
            PickerPart::Field(f, n) => {
                let (shown, room) = match f {
                    0 => {
                        let s = w.weekdays[date.weekday().num_days_from_sunday() as usize];
                        (s.to_owned(), s.to_owned())
                    }
                    1 if *n >= 3 => {
                        let s = w.months[date.month0() as usize];
                        (s.to_owned(), s.to_owned())
                    }
                    1 => (num(i64::from(date.month()), (*n).min(2)), num(0, 2)),
                    2 => (num(i64::from(date.day()), (*n).min(2)), num(0, 2)),
                    _ if *n == 2 => (num(i64::from(date.year().rem_euclid(100)), 2), num(0, 2)),
                    _ => (num(i64::from(date.year()), 1), num(0, 4)),
                };
                out.push(DatePiece {
                    field: Some(*f),
                    shown,
                    room,
                    gap: 0.0,
                });
            }
            PickerPart::Text(s) => {
                // The punctuation right after a piece is part of it ("Thursday,", "19.",
                // "2026年"); a space is a gap; a word ("de", "г.") is a piece of text.
                let mut rest = s.as_str();
                let head = rest.find(char::is_whitespace).unwrap_or(rest.len());
                if head > 0
                    && let Some(last) = out.last_mut()
                {
                    last.shown.push_str(&rest[..head]);
                    last.room.push_str(&rest[..head]);
                    rest = &rest[head..];
                }
                while !rest.is_empty() {
                    let space = rest
                        .find(|c: char| !c.is_whitespace())
                        .unwrap_or(rest.len());
                    if space > 0 {
                        if let Some(last) = out.last_mut() {
                            last.gap = gap_after(last);
                        }
                        rest = &rest[space..];
                        continue;
                    }
                    let word = rest.find(char::is_whitespace).unwrap_or(rest.len());
                    out.push(DatePiece {
                        field: None,
                        shown: rest[..word].to_owned(),
                        room: rest[..word].to_owned(),
                        gap: 0.0,
                    });
                    rest = &rest[word..];
                }
            }
        }
    }
    // The last piece keeps its gap too: the box's room after the date (IDM's).
    if let Some(last) = out.last_mut()
        && last.gap == 0.0
    {
        last.gap = gap_after(last);
    }
    out
}

/// The fields of `parts` in reading order (Left and Right go through them so).
pub(super) fn reading_order(parts: &[PickerPart]) -> Vec<usize> {
    parts
        .iter()
        .filter_map(|p| match p {
            PickerPart::Field(f, _) => Some(*f),
            PickerPart::Text(_) => None,
        })
        .collect()
}

/// The field `by` places from `f` in reading `order` (kept within it).
pub(super) fn step_field(order: &[usize], f: usize, by: i32) -> usize {
    let at = order.iter().position(|&x| x == f).unwrap_or(0) as i32;
    order[(at + by).clamp(0, order.len().saturating_sub(1) as i32) as usize]
}

/// IDM's time picker (`h:mm:ss tt` with an up-down), as the time pattern in use writes a time
/// (the interface language's, Options → Regional's): click a field, then the arrows, the wheel,
/// Up/Down or digits change it; Left/Right move between fields.
pub(super) fn time_picker(
    ui: &mut Ui,
    rc: Rect,
    value: &mut (u8, u8, u8),
    enabled: bool,
    id: &'static str,
    focus: &mut Focus,
) {
    let p = ui.painter().clone();
    let (h, m, s) = *value;
    let style = crate::regional::style();
    let words = style.words();
    // A 24-hour clock has no AM/PM field.
    let clock24 = style.clock24();
    let parts = time_parts(&style.time, clock24);
    let order = reading_order(&parts);
    let ampm = if h < 12 { words.am } else { words.pm };
    let num = |v: u8| crate::datefmt::number(i64::from(v), 2, words.digits.as_ref());
    // IDM's box holds "12:00:00 PM"; a time written wider (a longer AM/PM, "مساء"; text between
    // the fields) widens it by the difference at its trailing edge, into the room after it.
    let rtl = winui::rtl();
    let width = |s: &str| winui::text_width(&p, s);
    let w2 = width(&num(0));
    let marks = width(words.am).max(width(words.pm));
    let english = 3.0 * width("00") + 2.0 * width(":") + width(" ") + width("AM").max(width("PM"));
    let shown: f32 = parts
        .iter()
        .map(|part| match part {
            PickerPart::Field(3, _) => marks,
            PickerPart::Field(..) => w2,
            PickerPart::Text(s) => width(s),
        })
        .sum();
    let extra = (shown - english).max(0.0).ceil();
    let rc = if rtl {
        Rect::from_min_max(rc.min - vec2(extra, 0.0), rc.max)
    } else {
        Rect::from_min_max(rc.min, rc.max + vec2(extra, 0.0))
    };
    let hover = ui.interact(
        rc,
        egui::Id::unique(("time-picker", id)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    picker_focus(ui, &hover, id, focus);
    // A spin box's look (the number boxes' too): a text box, its arrows inside its end; focused,
    // the accent along its bottom. A time reads left to right in every language: its fields are
    // laid out on screen as they are; in RTL the arrows are at the left and the fields follow.
    winui::edit_frame(&p, rc, enabled);
    if hover.has_focus() {
        winui::focus_bottom(&p, rc);
    }
    let spin = winui::spin_zone(rc);
    let fields_left = if rtl { rc.left() + 17.0 } else { rc.left() };
    let _ltr = winui::Surface::enter_if(false, 0.0, 0.0);
    let sel = match focus.at {
        Some((fid, f)) if fid == id && enabled => Some(f),
        _ => None,
    };
    let h12 = if h % 12 == 0 { 12 } else { h % 12 };
    let base = winui::baseline_in(rc.top(), rc.height());
    let ink = if enabled {
        LIGHT_TEXT()
    } else {
        LIGHT_DISABLED()
    };
    let mut x = fields_left + 4.0;
    let mut rects: Vec<(usize, Rect)> = Vec::new();
    for part in &parts {
        match part {
            PickerPart::Field(0, n) => {
                let hour = if clock24 { h } else { h12 };
                let hs = if *n >= 2 {
                    num(hour)
                } else {
                    crate::datefmt::number(i64::from(hour), 1, words.digits.as_ref())
                };
                // The hour is right-aligned in a two-digit field.
                let at = x + w2 - width(&hs);
                rects.push((0, field(&p, at, base, &hs, sel == Some(0), enabled)));
                x += w2;
            }
            PickerPart::Field(f @ (1 | 2), _) => {
                let v = if *f == 1 { m } else { s };
                rects.push((*f, field(&p, x, base, &num(v), sel == Some(*f), enabled)));
                x += w2;
            }
            PickerPart::Field(f, _) => {
                rects.push((*f, field(&p, x, base, ampm, sel == Some(*f), enabled)));
                x += marks;
            }
            PickerPart::Text(t) => {
                text(&p, x, base, t, ink);
                x += width(t);
            }
        }
    }
    let step_btn = winui::spin_arrows(ui, spin, enabled, id);
    if !enabled {
        return;
    }
    for (i, fr) in &rects {
        if ui
            .interact(
                *fr,
                egui::Id::unique(("time-field", id, *i)),
                winui::pointer_only(),
            )
            .clicked()
        {
            focus.at = Some((id, *i));
            focus.typed.clear();
            hover.request_focus();
        }
    }
    if ui.input(|i| i.pointer.any_pressed()) && !ui.rect_contains_pointer(rc) && sel.is_some() {
        focus.at = None;
    }
    let f = sel.unwrap_or(0);
    let (mut step, typed, mv) = if sel.is_some() {
        picker_keys(ui, hover.hovered())
    } else {
        (0, None, 0)
    };
    step += step_btn;
    if step_btn != 0 {
        if sel.is_none() {
            focus.at = Some((id, 0));
        }
        hover.request_focus();
    }
    if step != 0 {
        let (h, m, s) = value;
        match f {
            0 => *h = ((*h as i32 + step).rem_euclid(24)) as u8,
            1 => *m = ((*m as i32 + step).rem_euclid(60)) as u8,
            2 => *s = ((*s as i32 + step).rem_euclid(60)) as u8,
            _ => *h = (*h + 12) % 24,
        }
    }
    if mv != 0 && sel.is_some() {
        focus.at = Some((id, step_field(&order, f, mv)));
        focus.typed.clear();
    }
    if let (Some(c), Some(f)) = (typed, sel) {
        let (h, m, s) = value;
        if f == 3 && !clock24 {
            match c.to_ascii_lowercase() {
                'a' if *h >= 12 => *h -= 12,
                'p' if *h < 12 => *h += 12,
                _ => {}
            }
        } else if let Some(d) = c.to_digit(10) {
            focus.typed.push(c);
            let n: u32 = focus.typed.parse().unwrap_or(d);
            match f {
                0 if clock24 => *h = n.min(23) as u8,
                0 => {
                    let pm = *h >= 12;
                    let n = n.clamp(1, 12) as u8 % 12;
                    *h = if pm { n + 12 } else { n };
                }
                1 => *m = n.min(59) as u8,
                _ => *s = n.min(59) as u8,
            }
            if focus.typed.len() >= 2 {
                focus.typed.clear();
                focus.at = Some((id, step_field(&order, f, 1)));
            }
        }
    }
}

/// The calendar's column heads, Sunday first.
pub(super) const SHORT_DAYS: [&str; 7] = [
    // i18n: Sunday, as short as a calendar's column head (two letters in English)
    crate::i18n::mark("Su"),
    // i18n: Monday, as short as a calendar's column head (two letters in English)
    crate::i18n::mark("Mo"),
    // i18n: Tuesday, as short as a calendar's column head (two letters in English)
    crate::i18n::mark("Tu"),
    // i18n: Wednesday, as short as a calendar's column head (two letters in English)
    crate::i18n::mark("We"),
    // i18n: Thursday, as short as a calendar's column head (two letters in English)
    crate::i18n::mark("Th"),
    // i18n: Friday, as short as a calendar's column head (two letters in English)
    crate::i18n::mark("Fr"),
    // i18n: Saturday, as short as a calendar's column head (two letters in English)
    crate::i18n::mark("Sa"),
];

/// `date` moved by `n` months, the day clamped to the month's length.
pub(super) fn add_months(date: NaiveDate, n: i32) -> NaiveDate {
    let total = date.year() * 12 + date.month0() as i32 + n;
    let (y, m) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
    let mut d = date.day();
    loop {
        if let Some(x) = NaiveDate::from_ymd_opt(y, m, d) {
            return x;
        }
        d -= 1;
    }
}

/// IDM's long-date picker (`Wednesday,  October  28, 2026`, fixed-width numbers, like
/// Windows'), as the long date in use writes a day (the interface language's: `Donnerstag,
/// 19. November 2026`; Options → Regional's order): fields change with the wheel, Up/Down and
/// digits; the chevron opens a month calendar.
pub(super) fn date_picker(
    ui: &mut Ui,
    mut rc: Rect,
    date: &mut NaiveDate,
    enabled: bool,
    id: &'static str,
    focus: &mut Focus,
) {
    let p = ui.painter().clone();
    // The four fields (0 weekday, 1 month, 2 day, 3 year) and the text between them in the
    // order the long date in use writes them: `Thursday, October 30, 2026` (IDM's),
    // `Thursday, 30 October 2026`, `2026 October 30, Thursday`, German's, Japanese's...
    let style = crate::regional::style();
    let words = style.words();
    let parts = date_parts(&style.long);
    let visual = reading_order(&parts);
    let pieces = date_pieces(&parts, *date, &words.get());
    // Where the pieces start, from the box's leading edge: one after the other as the date reads
    // (Windows' date picker flows its text too), from 5 px in as every text box's text, the box
    // growing at its trailing edge when they need more room. IDM's fixed places let "September"
    // (53 px) run into the day; fields sized for the widest names left gaps after short ones.
    let mut xs = Vec::with_capacity(pieces.len());
    {
        let mut x = 5.0;
        for piece in &pieces {
            xs.push(x);
            x += winui::text_width(&p, &piece.room).ceil() + piece.gap;
        }
        let need = x + 20.0;
        let mut english = winui::rect(rc);
        english.max.x = english.max.x.max(english.min.x + need);
        rc = winui::rect(english);
    }
    let key = egui::Id::unique(("date-picker", id));
    let hover = ui.interact(
        rc,
        key,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    picker_focus(ui, &hover, id, focus);
    let mut open = ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false)) && enabled;
    winui::dropdown_frame_light(&p, rc, winui::State::of(&hover, enabled).open_if(open));
    let sel = match focus.at {
        Some((fid, f)) if fid == id && enabled => Some(f),
        _ => None,
    };
    let base = winui::baseline_in(rc.top(), rc.height());
    // A date in words: its pieces from the leading edge (the weekday at the right in RTL), the
    // chevron at the trailing edge.
    let screen = rc;
    let rc = winui::rect(rc);
    let ink = if enabled {
        LIGHT_TEXT()
    } else {
        LIGHT_DISABLED()
    };
    let mut rects: Vec<(usize, Rect)> = Vec::new();
    for (piece, x) in pieces.iter().zip(&xs) {
        match piece.field {
            Some(f) => rects.push((
                f,
                field(
                    &p,
                    rc.left() + x,
                    base,
                    &piece.shown,
                    sel == Some(f),
                    enabled,
                ),
            )),
            None => {
                text(&p, rc.left() + x, base, &piece.shown, ink);
            }
        }
    }
    let chevron = winui::at(pos2(rc.right() - 13.0, rc.top() + 10.0), 8.0);
    winui::chevron_light(&p, chevron, enabled);
    let rc = screen;
    if !enabled {
        return;
    }
    let drop = winui::rect(Rect::from_min_max(
        pos2(winui::rect(rc).right() - 20.0, rc.top()),
        winui::rect(rc).max,
    ));
    let drop_resp = ui.interact(drop, key.with("drop"), winui::pointer_only());
    winui::tint_part(
        &p,
        drop.shrink(1.0),
        winui::subtle_fill(
            winui::State::of(&drop_resp, true).open_if(open),
            crate::theme::colors(),
        ),
        |p| winui::chevron_light(p, chevron, true),
    );
    if drop_resp.clicked() {
        open = !open;
    }
    for (i, fr) in &rects {
        if ui
            .interact(*fr, key.with(("field", *i)), winui::pointer_only())
            .clicked()
        {
            focus.at = Some((id, *i));
            focus.typed.clear();
            hover.request_focus();
        }
    }
    if ui.input(|i| i.pointer.any_pressed()) && !ui.rect_contains_pointer(rc) && sel.is_some() {
        focus.at = None;
    }
    // The fields' keys wait while the calendar is open (it has its own).
    if let Some(f) = sel.filter(|_| !open) {
        let (step, typed, mv) = picker_keys(ui, hover.hovered());
        if step != 0 {
            *date = match f {
                0 | 2 => *date + Days::days(step as i64),
                1 => add_months(*date, step),
                _ => add_months(*date, 12 * step),
            };
        }
        if mv != 0 {
            // Left and right go through the fields in reading order.
            focus.at = Some((id, step_field(&visual, f, mv)));
            focus.typed.clear();
        }
        if let Some(d) = typed.and_then(|c| c.to_digit(10)) {
            focus.typed.push(char::from_digit(d, 10).unwrap_or('0'));
            let n: i32 = focus.typed.parse().unwrap_or(0);
            let candidate = match f {
                1 => NaiveDate::from_ymd_opt(date.year(), n.clamp(1, 12) as u32, 1)
                    .map(|first| add_months(first, 0).with_day(date.day()).unwrap_or(first)),
                2 => date.with_day(n.max(1) as u32),
                3 if focus.typed.len() == 4 => date.with_year(n),
                _ => None,
            };
            if let Some(c) = candidate {
                *date = c;
            }
            let full = if f == 3 { 4 } else { 2 };
            if focus.typed.len() >= full {
                focus.typed.clear();
            }
        }
    }
    if open {
        let (picked, over) = calendar(ui, key, rc, *date);
        if let Some(picked) = picked {
            *date = picked;
            open = false;
        }
        // The calendar answers Escape itself (the Scheduler under it doesn't close), and a
        // click anywhere else closes it.
        let outside =
            ui.input(|i| i.pointer.any_pressed()) && !over && !ui.rect_contains_pointer(rc);
        if winui::take_key(ui, egui::Key::Escape) || outside {
            open = false;
        }
    }
    if !open {
        // Opened again, it shows the chosen date's month.
        ui.data_mut(|d| {
            d.remove::<NaiveDate>(key.with("month"));
            d.remove::<NaiveDate>(key.with("cursor"));
        });
    }
    ui.data_mut(|d| d.insert_temp(key, open));
}

/// The month calendar under a date picker, as Windows' has it: the arrows move a day cursor
/// (Left / Right a day, Up / Down a week), Page Up / Down a month, Enter picks it, and Today
/// at the bottom. Returns the day picked, and whether the pointer is over the calendar.
pub(super) fn calendar(
    ui: &mut Ui,
    key: egui::Id,
    under: Rect,
    date: NaiveDate,
) -> (Option<NaiveDate>, bool) {
    let month_key = key.with("month");
    let cursor_key = key.with("cursor");
    let mut cursor: NaiveDate = ui.data(|d| d.get_temp(cursor_key)).unwrap_or(date);
    let mut month: NaiveDate = ui
        .data(|d| d.get_temp(month_key))
        .unwrap_or_else(|| date.with_day(1).unwrap_or(date));
    let (cw, ch) = (28.0, 19.0);
    let size = vec2(cw * 7.0 + 12.0, 26.0 + 18.0 + ch * 6.0 + 8.0 + 18.0);
    let mut picked = None;
    let today = crate::clock::now().date_naive();
    // The keys (the week runs from the right in RTL: Left and Right swap there).
    let back = if winui::rtl() { 1 } else { -1 };
    let moves = [
        (egui::Key::ArrowLeft, Days::days(1), back),
        (egui::Key::ArrowRight, Days::days(1), -back),
        (egui::Key::ArrowUp, Days::days(7), -1),
        (egui::Key::ArrowDown, Days::days(7), 1),
    ];
    let before = cursor;
    for (k, by, dir) in moves {
        if winui::take_key(ui, k) {
            cursor = if dir > 0 { cursor + by } else { cursor - by };
        }
    }
    if winui::take_key(ui, egui::Key::PageUp) {
        cursor = add_months(cursor, -1);
    }
    if winui::take_key(ui, egui::Key::PageDown) {
        cursor = add_months(cursor, 1);
    }
    if winui::take_key(ui, egui::Key::Enter) {
        picked = Some(cursor);
    }
    // A moved cursor brings its month.
    if cursor != before {
        month = cursor.with_day(1).unwrap_or(month);
    }
    // Under the picker's leading edge; the month laid out in English (the week from the right
    // in RTL), each part made where it is on screen.
    let at = winui::at(
        pos2(winui::rect(under).left(), under.bottom() + 1.0),
        size.x,
    );
    let area = egui::Area::new(key.with("calendar"))
        .order(egui::Order::Foreground)
        .fixed_pos(at)
        .show(ui.ctx(), |ui| {
            let (rect, p) = ui.allocate_painter(size, Sense::hover());
            let shown = rect.rect;
            crate::chrome::popup_surface(&p, shown);
            let rect = winui::rect(shown);
            let title = crate::i18n::fmt(
                // i18n: the calendar's title: {month} = a month's name, {year} = its year
                crate::i18n::t("{month} {year}"),
                &[
                    ("month", crate::i18n::t(MONTHS[month.month0() as usize])),
                    ("year", &crate::i18n::ltr(&month.year().to_string())),
                ],
            );
            let tw = winui::text_width(&p, &title);
            text(
                &p,
                (rect.center().x - tw / 2.0).round(),
                rect.top() + 17.0,
                &title,
                LIGHT_TEXT(),
            );
            for (dir, x, glyph) in [(-1, rect.left() + 8.0, "<"), (1, rect.right() - 22.0, ">")] {
                let b = Rect::from_min_size(pos2(x, rect.top() + 5.0), vec2(14.0, 16.0));
                let r = ui.interact(
                    winui::rect(b),
                    key.with(("cal-nav", dir)),
                    winui::pointer_only(),
                );
                if let Some(c) =
                    winui::highlight_fill(winui::State::of(&r, true), crate::theme::colors())
                {
                    p.rect_filled(winui::rect(b), crate::theme::metrics().part_radius, c);
                }
                text(&p, b.left() + 4.0, b.top() + 12.0, glyph, LIGHT_TEXT());
                if r.clicked() {
                    month = add_months(month, dir);
                }
            }
            let x0 = rect.left() + 6.0;
            let y0 = rect.top() + 26.0;
            // The week from its first day (Options → Regional).
            let start = crate::regional::style().week_start as usize;
            for i in 0..7 {
                let d = crate::i18n::t(SHORT_DAYS[(start + i) % 7]);
                let w = winui::text_width(&p, d);
                text(
                    &p,
                    x0 + cw * i as f32 + (cw - w) / 2.0,
                    y0 + 12.0,
                    d,
                    LIGHT_DISABLED(),
                );
            }
            let lead = (month.weekday().num_days_from_sunday() as i64 + 7 - start as i64) % 7;
            let first = month - Days::days(lead);
            for k in 0..42i64 {
                let day = first + Days::days(k);
                let (col, row) = ((k % 7) as f32, (k / 7) as f32);
                let cell =
                    Rect::from_min_size(pos2(x0 + cw * col, y0 + 18.0 + ch * row), vec2(cw, ch));
                let r = ui.interact(
                    winui::rect(cell),
                    key.with(("cal-day", k)),
                    winui::pointer_only(),
                );
                let label = day.day().to_string();
                let w = winui::text_width(&p, &label);
                let chosen = day == date;
                let mark = winui::rect(cell.shrink(1.0));
                if chosen {
                    p.rect_filled(mark, winui::control_radius(), winui::SELECTION());
                } else if let Some(c) =
                    winui::highlight_fill(winui::State::of(&r, true), crate::theme::colors())
                {
                    p.rect_filled(mark, winui::control_radius(), c);
                }
                if day == today && !chosen {
                    p.rect_stroke(
                        mark,
                        3.0,
                        egui::Stroke::new(1.0, winui::SELECTION()),
                        egui::StrokeKind::Inside,
                    );
                }
                if day == cursor && cursor != date {
                    winui::focus_ring(&p, mark);
                }
                let c = if chosen {
                    winui::SELECTION_TEXT()
                } else if day.month() != month.month() {
                    winui::TEXT_DISABLED()
                } else {
                    LIGHT_TEXT()
                };
                text(
                    &p,
                    cell.left() + (cw - w) / 2.0,
                    cell.top() + 13.0,
                    &label,
                    c,
                );
                if r.clicked() {
                    picked = Some(day);
                }
            }
            // Today, under the month: a click picks it.
            let label = crate::i18n::fmt(
                // i18n: link under the calendar: {date} = today's date
                crate::i18n::t("Today: {date}"),
                &[(
                    "date",
                    &crate::i18n::ltr(&crate::regional::short_date(today)),
                )],
            );
            let ty = y0 + 18.0 + ch * 6.0 + 16.0;
            let tw = winui::text_width(&p, &label);
            if winui::link(
                ui,
                &p,
                (rect.center().x - tw / 2.0).round(),
                ty,
                &label,
                "cal-today",
            ) {
                picked = Some(today);
            }
        });
    let over = area.response.contains_pointer();
    if picked.is_some() {
        ui.data_mut(|d| d.remove::<NaiveDate>(month_key));
    } else {
        ui.data_mut(|d| {
            d.insert_temp(month_key, month);
            d.insert_temp(cursor_key, cursor);
        });
    }
    (picked, over)
}
