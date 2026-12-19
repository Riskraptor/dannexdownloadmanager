//! What is typed in Link grabber's search box: a part of a link's name, text or address, and how
//! large its file is (`>100 KB`, `<2 GB`, or both), so that a page's pictures are listed without
//! its icons. Each change of the box and each look-up's answer read it again.

use super::link::Link;

#[derive(Debug, Default, PartialEq)]
pub(super) struct Search {
    /// In small letters, as `Link::hay`.
    text: String,
    /// At least, and at most, this many bytes.
    least: Option<u64>,
    most: Option<u64>,
}

impl Search {
    pub(super) fn read(typed: &str) -> Search {
        let typed = typed.trim().to_lowercase();
        let words: Vec<&str> = typed.split_whitespace().collect();
        let mut found = Search::default();
        let mut text = Vec::new();
        let mut i = 0;
        while i < words.len() {
            // Written in one (`>100kb`) or apart (`> 100 KB`): the longest that reads.
            let size = (1..=3).rev().find_map(|n| {
                let parts = words.get(i..i + n)?;
                let digit = |c: char| c.is_ascii_digit();
                // Two numbers beside each other are two.
                if parts
                    .windows(2)
                    .any(|w| w[0].ends_with(digit) && w[1].starts_with(digit))
                {
                    return None;
                }
                Some((n, size_of(&parts.concat())?))
            });
            match size {
                Some((n, (over, bytes))) => {
                    let side = if over {
                        &mut found.least
                    } else {
                        &mut found.most
                    };
                    *side = Some(bytes);
                    i += n;
                }
                None => {
                    text.push(words[i]);
                    i += 1;
                }
            }
        }
        // Without a size, as typed (two spaces are two).
        found.text = if text.len() == words.len() {
            typed
        } else {
            text.join(" ")
        };
        found
    }

    /// Found by it (every link while the box is empty). A size is the server's, known once the
    /// link is looked up: one not known yet is not found by a size.
    pub(super) fn finds(&self, l: &Link) -> bool {
        (self.text.is_empty() || l.hay.contains(&self.text))
            && self
                .least
                .is_none_or(|b| l.size.is_some_and(|size| size >= b))
            && self
                .most
                .is_none_or(|b| l.size.is_some_and(|size| size <= b))
    }
}

/// `>1.5mb` as (over, bytes), `<` as under; KB without a unit. None: not a size.
fn size_of(word: &str) -> Option<(bool, u64)> {
    let (over, rest) = match word.strip_prefix('>') {
        Some(rest) => (true, rest),
        None => (false, word.strip_prefix('<')?),
    };
    let at = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .unwrap_or(rest.len());
    let (number, unit) = rest.split_at(at);
    let number: f64 = number.replace(',', ".").parse().ok()?;
    let power = match unit {
        "b" => 0,
        "" | "k" | "kb" | "kib" => 1,
        "m" | "mb" | "mib" => 2,
        "g" | "gb" | "gib" => 3,
        "t" | "tb" | "tib" => 4,
        _ => return None,
    };
    Some((over, (number * 1024f64.powi(power)) as u64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_read_beside_the_words() {
        let read = |typed: &str| {
            let s = Search::read(typed);
            (s.text, s.least, s.most)
        };
        let (kb, mb) = (1024, 1024 * 1024);
        let text = |t: &str| t.to_owned();
        assert_eq!(read(""), (text(""), None, None));
        assert_eq!(read(" My  Photo "), (text("my  photo"), None, None));
        assert_eq!(read(">100kb"), (text(""), Some(100 * kb), None));
        assert_eq!(read("> 100 KB .jpg"), (text(".jpg"), Some(100 * kb), None));
        assert_eq!(
            read("cat >100 <2 MB"),
            (text("cat"), Some(100 * kb), Some(2 * mb))
        );
        assert_eq!(
            read("<1,5mb red cat"),
            (text("red cat"), None, Some(3 * mb / 2))
        );
        assert_eq!(read(">10 parts"), (text("parts"), Some(10 * kb), None));
        assert_eq!(read(">10 5"), (text("5"), Some(10 * kb), None));
        // Not a size: looked for as it is.
        for typed in [">", "a > b", ">kb", "<b>", ">1.2.3"] {
            assert_eq!(read(typed), (text(typed), None, None));
        }
    }
}
