//! The notes laid out in a room of a given width: runs of text and list marks where they go.

use super::{Block, Style};

/// Between two lines' baselines.
pub const LINE: f32 = 15.0;
/// Between two blocks; more before a heading.
const GAP: f32 = 5.0;
const HEAD_GAP: f32 = 4.0;
/// A list item's text, from its mark's place; and each level of nesting.
const INDENT: f32 = 13.0;
const DEPTH: f32 = 13.0;
/// Room each side of a code run's text, inside its shading.
pub const CODE_PAD: f32 = 2.0;
/// The first line's baseline, below the top.
const FIRST_BASELINE: f32 = 12.0;

/// A run of text where the notes put it: `x` from the room's left edge, `baseline` from its top.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub x: f32,
    pub baseline: f32,
    pub text: String,
    pub style: Style,
    /// Its width as measured (a code run's shading).
    pub w: f32,
}

/// A list item's mark: a dot, or its number.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub x: f32,
    pub baseline: f32,
    pub number: Option<u32>,
}

/// The notes laid out in a room `width` wide.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub runs: Vec<Placed>,
    pub marks: Vec<Mark>,
    /// From the top of the first line to below the last.
    pub height: f32,
}

/// Lay `blocks` out in a room `width` wide, words measured by `measure` (a run's text and style;
/// a heading's runs are bold), wrapped at spaces; a word wider than the room breaks between its
/// characters. A list item's wrapped lines start under its text, not under its mark.
pub fn lay_out(blocks: &[Block], width: f32, measure: &dyn Fn(&str, Style) -> f32) -> Laid {
    let mut laid = Laid::default();
    let space = measure(" ", Style::Plain);
    let mut top = 0.0f32;
    for (k, block) in blocks.iter().enumerate() {
        if matches!(block, Block::Heading(_)) && k > 0 {
            top += HEAD_GAP;
        }
        let (left, spans, heading) = match block {
            Block::Heading(s) => (0.0, s, true),
            Block::Para(s) => (0.0, s, false),
            Block::Bullet {
                depth,
                number,
                spans,
            } => {
                let at = *depth as f32 * DEPTH;
                laid.marks.push(Mark {
                    x: at,
                    baseline: top + FIRST_BASELINE,
                    number: *number,
                });
                let left = at
                    + number.map_or(INDENT, |n| {
                        INDENT.max(measure(&format!("{n}."), Style::Plain) + 4.0)
                    });
                (left, spans, false)
            }
        };
        let room = (width - left).max(8.0);
        // Words: runs of text between spaces, whatever their styles ("**Add URL**," is two
        // words, the comma on the second).
        let mut words: Vec<Vec<(String, Style)>> = Vec::new();
        let mut gap_before = true;
        for s in spans {
            let style = if heading { Style::Bold } else { s.style };
            for (j, part) in s.text.split(' ').enumerate() {
                if j > 0 {
                    gap_before = true;
                }
                if part.is_empty() {
                    continue;
                }
                if gap_before || words.is_empty() {
                    words.push(Vec::new());
                }
                if let Some(w) = words.last_mut() {
                    w.push((part.to_owned(), style));
                }
                gap_before = false;
            }
        }
        let mut line = 0usize;
        let mut x = 0.0f32;
        let place = |laid: &mut Laid, line: usize, x: f32, text: String, style: Style, w: f32| {
            laid.runs.push(Placed {
                x: left + x,
                baseline: top + FIRST_BASELINE + LINE * line as f32,
                text,
                style,
                w,
            });
        };
        for word in words {
            let widths: Vec<f32> = word.iter().map(|(t, s)| measure(t, *s)).collect();
            let w: f32 = widths.iter().sum();
            let start = if x > 0.0 { x + space } else { 0.0 };
            if x > 0.0 && start + w > room {
                line += 1;
                x = 0.0;
            } else {
                x = start;
            }
            if w <= room {
                for ((t, s), pw) in word.into_iter().zip(widths) {
                    place(&mut laid, line, x, t, s, pw);
                    x += pw;
                }
                continue;
            }
            // Wider than the room (an address): broken between its characters.
            for (t, s) in word {
                let mut run = String::new();
                let mut rw = 0.0;
                for ch in t.chars() {
                    let cw = measure(&ch.to_string(), s);
                    if x + rw + cw > room && (x > 0.0 || !run.is_empty()) {
                        if !run.is_empty() {
                            place(&mut laid, line, x, std::mem::take(&mut run), s, rw);
                        }
                        line += 1;
                        x = 0.0;
                        rw = 0.0;
                    }
                    run.push(ch);
                    rw += cw;
                }
                if !run.is_empty() {
                    place(&mut laid, line, x, run, s, rw);
                    x += rw;
                }
            }
        }
        top += LINE * (line + 1) as f32 + GAP;
    }
    laid.height = (top - GAP).max(0.0) + 4.0;
    laid
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::parse;

    /// Each character 6 px, a space 3 px: a list item's wrapped lines start under its text.
    #[test]
    fn a_bullet_wraps_under_its_text() {
        let measure = |t: &str, s: Style| {
            let w = t.chars().count() as f32 * if t == " " { 3.0 } else { 6.0 };
            if s == Style::Code {
                w + 2.0 * CODE_PAD
            } else {
                w
            }
        };
        let blocks = parse("- aaaa bbbb cccc dddd\n\nNext");
        // Room for two words a line after the mark's indent: 13 + 24 + 3 + 24 = 64.
        let laid = lay_out(&blocks, 66.0, &measure);
        let xs: Vec<(f32, f32, &str)> = laid
            .runs
            .iter()
            .map(|r| (r.x, r.baseline, r.text.as_str()))
            .collect();
        assert_eq!(
            xs,
            vec![
                (13.0, 12.0, "aaaa"),
                (40.0, 12.0, "bbbb"),
                (13.0, 27.0, "cccc"),
                (40.0, 27.0, "dddd"),
                (0.0, 47.0, "Next"),
            ]
        );
        assert_eq!(
            laid.marks,
            vec![Mark {
                x: 0.0,
                baseline: 12.0,
                number: None
            }]
        );
        assert_eq!(laid.height, 2.0 * LINE + GAP + LINE + 4.0);
        // A word glued to the next run ("**URL**,") moves as one.
        let glued = lay_out(&parse("aaaaaaaa **bb**,"), 60.0, &measure);
        assert_eq!(glued.runs[1].baseline, glued.runs[2].baseline);
        assert_eq!(glued.runs[2].x, glued.runs[1].x + 12.0);
        // A word wider than the room breaks between its characters.
        let long = lay_out(&parse("abcdefghij"), 30.0, &measure);
        let texts: Vec<&str> = long.runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, ["abcde", "fghij"]);
        // A heading's runs are bold, with more room above it.
        let head = lay_out(&parse("a\n\n## H"), 100.0, &measure);
        assert_eq!(head.runs[1].style, Style::Bold);
        assert_eq!(head.runs[1].baseline, 12.0 + LINE + GAP + HEAD_GAP);
    }
}
