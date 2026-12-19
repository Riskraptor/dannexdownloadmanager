//! A torrent's own sharing once it has finished (Speed Limiter tab, under its upload limit): as
//! Torrent settings say, or this torrent's own choice, with its ratio or minutes beside it.

use super::*;
use crate::torrents::OwnShare;

/// The choices, in the list's order (`kind_of`).
const CHOICES: [&str; 5] = [
    // i18n: a torrent's progress window, Speed Limiter tab, what happens once it has finished: the choice made in Torrent settings applies
    crate::i18n::mark("Share as Torrent settings say"),
    // i18n: a torrent's progress window, what happens once it has finished: it isn't shared with others
    crate::i18n::mark("Don't share once finished"),
    // i18n: a torrent's progress window, what happens once it has finished: it is shared with others until the person stops it
    crate::i18n::mark("Share until I stop it"),
    // i18n: a torrent's progress window, what happens once it has finished: shared until what it sent, divided by its size, reaches the number in the box after this
    crate::i18n::mark("Share up to this ratio:"),
    // i18n: a torrent's progress window, what happens once it has finished: shared for the number of minutes in the box after this
    crate::i18n::mark("Share for these minutes:"),
];

/// The box's number when a choice with one is first picked: a ratio of 1.00, an hour.
const FIRST_RATIO: u32 = 100;
const FIRST_MINUTES: u32 = 60;

fn kind_of(s: OwnShare) -> usize {
    match s {
        OwnShare::AsSettings => 0,
        OwnShare::Never => 1,
        OwnShare::Always => 2,
        OwnShare::Ratio(_) => 3,
        OwnShare::Minutes(_) => 4,
    }
}

/// The choice picked in the list, with the number it starts from.
fn picked(i: usize) -> OwnShare {
    match i {
        1 => OwnShare::Never,
        2 => OwnShare::Always,
        3 => OwnShare::Ratio(FIRST_RATIO),
        4 => OwnShare::Minutes(FIRST_MINUTES),
        _ => OwnShare::AsSettings,
    }
}

/// What the box shows for a choice (empty: it has no number).
fn boxed(s: OwnShare) -> String {
    match s {
        OwnShare::Ratio(r) => format!("{:.2}", f64::from(r) / 100.0),
        OwnShare::Minutes(m) => m.to_string(),
        _ => String::new(),
    }
}

/// The choice with the number typed for it; None while what is typed is no number.
fn typed(s: OwnShare, text: &str) -> Option<OwnShare> {
    match s {
        OwnShare::Ratio(_) => crate::torrentdlg::ratio_hundredths(text).map(OwnShare::Ratio),
        OwnShare::Minutes(_) => text
            .trim()
            .parse()
            .ok()
            .filter(|m| *m > 0)
            .map(OwnShare::Minutes),
        s => Some(s),
    }
}

impl Progress {
    /// The list of choices and its box, right of the download side's "Keep this limit".
    pub(super) fn own_share(&mut self, ui: &mut Ui, o: Pos2) {
        if let Some(i) = winui::combo_light(
            ui,
            r(o, 300.0, 133.0, 160.0, 22.0),
            &CHOICES,
            kind_of(self.share),
            true,
            "progress-own-share",
        ) {
            self.share = picked(i);
            self.share_text = boxed(self.share);
            self.pending_share = Some(self.share);
        }
        if self.share_text.is_empty() && boxed(self.share).is_empty() {
            return;
        }
        let value = winui::edit_right(
            ui,
            r(o, 464.0, 133.0, 61.0, 22.0),
            &mut self.share_text,
            true,
        );
        self.share_text
            .retain(|c| c.is_ascii_digit() || c == '.' || c == ',');
        self.share_text.truncate(6);
        // Applied once typed, as the limits above are (not at each digit).
        let done = value.lost_focus()
            || (value.has_focus() && winui::enter_pressed(ui))
            || winui::value_set_by_assistive(&value);
        if done && let Some(s) = typed(self.share, &self.share_text) {
            self.share_text = boxed(s);
            if s != self.share {
                self.share = s;
                self.pending_share = Some(s);
            }
        }
    }

    /// The tab's first showing: the torrent's own choice, as it is kept.
    pub(super) fn read_own_share(&mut self, share: OwnShare) {
        self.share = share;
        self.share_text = boxed(share);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_of_the_list_is_the_one_it_says() {
        for i in 0..CHOICES.len() {
            assert_eq!(kind_of(picked(i)), i);
        }
    }

    #[test]
    fn a_number_is_read_as_it_is_shown() {
        for s in [
            OwnShare::Ratio(150),
            OwnShare::Minutes(90),
            OwnShare::Always,
        ] {
            assert_eq!(typed(s, &boxed(s)), Some(s));
        }
        assert_eq!(
            typed(OwnShare::Ratio(100), "1,5"),
            Some(OwnShare::Ratio(150))
        );
        assert_eq!(typed(OwnShare::Ratio(100), ""), None, "nothing typed yet");
        assert_eq!(typed(OwnShare::Minutes(60), "0"), None);
    }
}
