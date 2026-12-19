//! What a screen reader calls a text box or a drop-down: the caption beside or above it, found by
//! where both are. A window paints its captions before its controls or after them, so those of
//! the pass before count too: each remembers the control it named.

use super::*;
use std::collections::VecDeque;

/// As many texts of one pass as are kept.
const CAPTIONS: usize = 160;
/// Further than any caption at a control's side: where those above it start.
const ABOVE: f32 = 200.0;

/// A text painted in this window, where (on screen), and the control it names.
#[derive(Clone)]
struct Caption {
    text: String,
    at: Rect,
    of: Option<Rect>,
}

#[derive(Clone, Default)]
struct Captions {
    pass: u64,
    painted: VecDeque<Caption>,
    /// The pass before's, whole.
    before: VecDeque<Caption>,
}

impl Captions {
    fn turn(&mut self, pass: u64) {
        if self.pass != pass {
            self.pass = pass;
            self.before = std::mem::take(&mut self.painted);
        }
    }
}

fn captions_key(ctx: &egui::Context) -> egui::Id {
    egui::Id::unique(("captions", ctx.viewport_id()))
}

/// `s` was painted at `drawn`: it may be a control's caption.
pub(super) fn note_caption(p: &Painter, s: &str, drawn: Rect) {
    let s = s.trim();
    if s.is_empty() || s.chars().count() > 80 {
        return;
    }
    let ctx = p.ctx();
    // The key first: asking the context inside its lock deadlocks.
    let (key, pass) = (captions_key(ctx), ctx.cumulative_pass_nr());
    ctx.data_mut(|d| {
        let c: &mut Captions = d.get_temp_mut_or_default(key);
        c.turn(pass);
        if c.painted.len() == CAPTIONS {
            c.painted.pop_front();
        }
        c.painted.push_back(Caption {
            text: s.to_owned(),
            at: drawn,
            of: None,
        });
    });
}

/// The caption that names `control` (its rect on screen): the nearest at its leading side on the
/// same row, else right above it; each names one control.
pub(super) fn caption_for(ctx: &egui::Context, control: Rect) -> Option<String> {
    let (key, pass) = (captions_key(ctx), ctx.cumulative_pass_nr());
    let s = ctx.data_mut(|d| {
        let c: &mut Captions = d.get_temp_mut_or_default(key);
        c.turn(pass);
        let now = nearest(&c.painted, control, true);
        let before = nearest(&c.before, control, false);
        let named = match (now, before) {
            (Some((near, _)), Some((nearer, i))) if nearer < near => &mut c.before[i],
            (Some((_, i)), _) => &mut c.painted[i],
            (None, Some((_, i))) => &mut c.before[i],
            (None, None) => return None,
        };
        named.of = Some(control);
        Some(named.text.clone())
    })?;
    Some(s.trim_end_matches(':').trim().replace('&', ""))
}

/// The nearest of `list` that may name `control`: how far, and which. `just_now`: painted this
/// pass, so its last one was painted just before the control.
fn nearest(list: &VecDeque<Caption>, control: Rect, just_now: bool) -> Option<(f32, usize)> {
    let same = |r: Rect| (r.min - control.min).length() < 1.0;
    // In English (a right-to-left window has its captions at the right).
    let c = rect(control);
    list.iter()
        .enumerate()
        .filter(|(_, k)| k.of.is_none_or(same))
        .filter_map(|(i, k)| {
            let last = just_now && i + 1 == list.len();
            beside_or_above(rect(k.at), c, last).map(|far| (far, i))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// How far caption `b` is from control `c` it may name (both in English): None when it is
/// neither at its side nor above it. `last`: painted just before it, so it may be further off,
/// and goes before another one above it. At its side is on its row: the next row's text may reach
/// a pixel or two into the box.
fn beside_or_above(b: Rect, c: Rect, last: bool) -> Option<f32> {
    let gap = c.left() - b.right();
    if gap >= -4.0 && (c.top()..=c.bottom()).contains(&b.center().y) {
        return (last || gap < 120.0).then_some(gap.clamp(0.0, ABOVE - 1.0));
    }
    let under = c.top() - b.bottom();
    let starts = if last {
        b.left() < c.right()
    } else {
        (b.left() - c.left()).abs() <= 12.0
    };
    let far = ABOVE + under.max(0.0) + if last { 0.0 } else { 30.0 };
    ((-3.0..=24.0).contains(&under) && starts).then_some(far)
}

/// A text box's or drop-down's name for screen readers, from its caption ([`caption_for`]).
pub(super) fn name_from_caption(resp: &Response) {
    if let Some(name) = caption_for(&resp.ctx, resp.rect) {
        resp.ctx
            .accesskit_node_builder(resp.id, |node| node.set_label(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What each control is called in a window's third pass, painted by `paint`.
    fn named(paint: impl Fn(&Painter, &mut Vec<Option<String>>)) -> Vec<Option<String>> {
        let ctx = egui::Context::default();
        let mut names = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 600.0))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                names.clear();
                paint(&ui.painter().clone(), &mut names);
            });
            out.textures_delta.clear();
        }
        names
    }

    fn at(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }

    /// Download video's boxes: a list's last row ends just above "From"'s box, whose caption is
    /// painted after it, as the Subtitles' is. ("From" was read as "Audio only OPUS".)
    #[test]
    fn a_caption_painted_after_its_box_names_it() {
        let names = named(|p, names| {
            note_caption(p, "Audio only OPUS", at(40.0, 333.0, 90.0, 13.0));
            names.push(caption_for(p.ctx(), at(93.0, 351.0, 60.0, 25.0)));
            names.push(caption_for(p.ctx(), at(87.0, 463.0, 200.0, 25.0)));
            note_caption(p, "Subtitles:", at(14.0, 468.0, 50.0, 13.0));
            note_caption(p, "From", at(14.0, 356.0, 28.0, 13.0));
        });
        assert_eq!(names, [Some("From".into()), Some("Subtitles".into())]);
    }

    /// The Scheduler's "When done, turn off the computer" and its drop-down, with the next row's
    /// check box painted between them, which the drop-down was called after.
    #[test]
    fn the_next_row_s_caption_names_nothing_on_this_one() {
        let names = named(|p, names| {
            note_caption(p, "When done, turn off", at(289.0, 453.0, 172.0, 14.0));
            note_caption(p, "Don't wait", at(306.0, 471.0, 192.0, 14.0));
            names.push(caption_for(p.ctx(), at(552.0, 452.0, 118.0, 21.0)));
        });
        assert_eq!(names, [Some("When done, turn off".into())]);
    }

    #[test]
    fn a_label_taken_is_not_taken_again() {
        let names = named(|p, names| {
            note_caption(p, "Login", at(14.0, 54.0, 30.0, 13.0));
            names.push(caption_for(p.ctx(), at(50.0, 50.0, 40.0, 21.0)));
            names.push(caption_for(p.ctx(), at(95.0, 50.0, 40.0, 21.0)));
            note_caption(p, "&Find:", at(14.0, 100.0, 30.0, 13.0));
            names.push(caption_for(p.ctx(), at(14.0, 118.0, 300.0, 21.0)));
        });
        assert_eq!(names, [Some("Login".into()), None, Some("Find".into())]);
    }

    /// Captions painted at these places (right, top of a row 13 px high), then each control's
    /// name.
    fn names(captions: &[(&str, f32, f32)], controls: &[(f32, f32)]) -> Vec<Option<String>> {
        let ctx = egui::Context::default();
        let mut out = Vec::new();
        let mut frame = ctx.run_ui(Default::default(), |ui| {
            out.clear();
            let p = ui.painter().clone();
            for (s, right, top) in captions {
                let at = Rect::from_min_max(pos2(right - 40.0, *top), pos2(*right, top + 13.0));
                note_caption(&p, s, at);
            }
            for (left, top) in controls {
                let at = Rect::from_min_size(pos2(*left, *top), vec2(64.0, 21.0));
                out.push(caption_for(ui.ctx(), at));
            }
        });
        frame.textures_delta.clear();
        out
    }

    fn some(names: &[&str]) -> Vec<Option<String>> {
        names.iter().map(|n| Some((*n).to_owned())).collect()
    }

    #[test]
    fn captions_painted_first_name_their_own_controls() {
        // A column of captions, then the column of their fields, in any order.
        let captions = [
            ("From:", 50.0, 4.0),
            ("Save &in", 50.0, 34.0),
            ("File name", 50.0, 64.0),
        ];
        assert_eq!(
            names(&captions, &[(60.0, 60.0), (60.0, 0.0), (60.0, 30.0)]),
            some(&["File name", "From", "Save in"])
        );
        // Two pairs on one row: each field its own caption.
        assert_eq!(
            names(
                &[("From", 50.0, 4.0), ("To", 170.0, 4.0)],
                &[(60.0, 0.0), (180.0, 0.0)]
            ),
            some(&["From", "To"])
        );
    }

    #[test]
    fn a_caption_names_one_control_and_none_far_from_it() {
        let one = [("Quality", 50.0, 4.0)];
        assert_eq!(names(&one, &[(60.0, 0.0), (140.0, 0.0)])[1], None);
        // Another row, and another column of the same row.
        assert_eq!(names(&one, &[(60.0, 60.0)]), [None]);
        let two = [("Quality", 50.0, 4.0), ("Status", 50.0, 300.0)];
        assert_eq!(names(&two, &[(400.0, 0.0)]), [None]);
        // Right above.
        assert_eq!(
            names(&[("Address", 50.0, 0.0)], &[(10.0, 16.0)]),
            some(&["Address"])
        );
    }
}
