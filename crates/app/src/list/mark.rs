//! The State column's small picture: how a download stands, told by a shape as well as a colour,
//! so it reads without telling colours apart.

use egui::{Color32, Pos2, Stroke, pos2, vec2};

use crate::winui;

/// How a row stands, as its picture shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    /// An arrow down.
    Coming,
    /// Two bars.
    Stopped,
    /// A clock.
    Waiting,
    /// A tick.
    Done,
    /// A cross.
    Failed,
    /// A ring with nothing in it: finished, and its file is gone.
    Gone,
}

fn mark_of(status_group: &str, dimmed: bool) -> Option<Mark> {
    Some(match status_group {
        "Complete" if dimmed => Mark::Gone,
        "Complete" => Mark::Done,
        "Downloading" => Mark::Coming,
        "Stopped" => Mark::Stopped,
        "Waiting" => Mark::Waiting,
        "Error" => Mark::Failed,
        _ => return None,
    })
}

/// The picture of a row in state `status_group`, 13 px wide around English point `at`; `ink`
/// when the row is selected (its fill would swallow the colours).
pub(super) fn paint(
    p: &egui::Painter,
    at: Pos2,
    status_group: &str,
    dimmed: bool,
    ink: Option<Color32>,
) {
    let Some(mark) = mark_of(status_group, dimmed) else {
        return;
    };
    let c = crate::theme::colors();
    let color = ink.unwrap_or(match mark {
        Mark::Coming => winui::accent(),
        Mark::Done => c.chip_web,
        Mark::Failed => winui::ERROR(),
        Mark::Stopped | Mark::Waiting | Mark::Gone => winui::MUTED(),
    });
    let o = pos2(winui::mx(at.x), at.y);
    let line = |from: egui::Vec2, to: egui::Vec2, w: f32| {
        p.line_segment([o + from, o + to], Stroke::new(w, color));
    };
    match mark {
        Mark::Coming => {
            line(vec2(0.0, -4.5), vec2(0.0, 3.5), 1.6);
            line(vec2(-3.5, 0.5), vec2(0.0, 4.0), 1.6);
            line(vec2(3.5, 0.5), vec2(0.0, 4.0), 1.6);
        }
        Mark::Stopped => {
            line(vec2(-2.0, -4.0), vec2(-2.0, 4.0), 2.0);
            line(vec2(2.0, -4.0), vec2(2.0, 4.0), 2.0);
        }
        Mark::Waiting => {
            p.circle_stroke(o, 4.5, Stroke::new(1.2, color));
            line(vec2(0.0, -2.5), vec2(0.0, 0.2), 1.2);
            line(vec2(0.0, 0.2), vec2(2.0, 1.4), 1.2);
        }
        Mark::Done => {
            line(vec2(-4.0, 0.2), vec2(-1.2, 3.2), 1.8);
            line(vec2(-1.2, 3.2), vec2(4.2, -3.2), 1.8);
        }
        Mark::Failed => {
            line(vec2(-3.2, -3.2), vec2(3.2, 3.2), 1.8);
            line(vec2(-3.2, 3.2), vec2(3.2, -3.2), 1.8);
        }
        Mark::Gone => {
            p.circle_stroke(o, 3.8, Stroke::new(1.2, color));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every state the Status filter knows has its own picture.
    #[test]
    fn each_state_has_a_mark() {
        let states = super::super::filter_values(3).unwrap();
        let mut marks: Vec<Mark> = states.iter().map(|s| mark_of(s, false).expect(s)).collect();
        marks.push(mark_of("Complete", true).unwrap());
        for (i, m) in marks.iter().enumerate() {
            assert!(!marks[..i].contains(m), "{m:?}");
        }
        assert_eq!(mark_of("", false), None);
    }
}
