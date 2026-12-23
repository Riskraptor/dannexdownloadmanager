//! Download video's Sound row, for a video that can be heard in several languages (a dubbed one):
//! which of them the file gets, several of them when there is a picture for them to go with. The
//! choice is remembered for the next such video.

use super::*;
use mdm_tools::resolve::Sound;
use mdm_tools::subtitles_find::langs;

/// The row's height: the qualities' list gives it up.
pub(super) const SOUND_ROW: f32 = 31.0;

/// The languages a video can be heard in, and those ticked.
#[derive(Default)]
pub(super) struct SoundPick {
    sounds: Vec<Sound>,
    /// By their place in `sounds`, in order; never empty while there are any.
    picks: Vec<usize>,
}

impl SoundPick {
    /// For a video heard in `sounds`, those of the languages `liked` (as chosen last) ticked;
    /// the usual one when it has none of them.
    pub(super) fn new(sounds: Vec<Sound>, liked: &[String]) -> SoundPick {
        let like = |s: &Sound| liked.iter().any(|l| same_language(l, &s.code));
        let mut picks: Vec<usize> = Vec::new();
        for (i, s) in sounds.iter().enumerate() {
            // (German for Austria and for Germany: one of them.)
            let there = |p: &usize| same_language(&sounds[*p].code, &s.code);
            if like(s) && !picks.iter().any(there) {
                picks.push(i);
            }
        }
        if picks.is_empty() && !sounds.is_empty() {
            picks.push(0);
        }
        SoundPick { sounds, picks }
    }

    /// Whether there is anything to choose.
    pub(super) fn offered(&self) -> bool {
        !self.sounds.is_empty()
    }

    /// What the download is asked for; nothing for the usual sound. With the sound alone
    /// (`one`) a file holds one of them.
    pub(super) fn asked(&self, one: bool) -> Vec<String> {
        let most = if one { 1 } else { usize::MAX };
        let chosen: Vec<&Sound> = self
            .picks
            .iter()
            .take(most)
            .map(|i| &self.sounds[*i])
            .collect();
        if let [only] = chosen[..]
            && only.usual
        {
            return Vec::new();
        }
        chosen.iter().map(|s| s.code.clone()).collect()
    }

    /// To be remembered: the languages ticked, none when it is the usual sound; None when there
    /// was nothing to choose.
    pub(super) fn liked(&self) -> Option<Vec<String>> {
        self.offered().then(|| self.asked(false))
    }

    /// Row `i` clicked; `one`: it alone is ticked then.
    fn click(&mut self, i: usize, one: bool) {
        if one {
            self.picks = vec![i];
        } else if let Some(at) = self.picks.iter().position(|p| *p == i) {
            // The last one stays: a video without any sound is another choice.
            if self.picks.len() > 1 {
                self.picks.remove(at);
            }
        } else {
            self.picks.push(i);
            self.picks.sort_unstable();
        }
    }

    /// Each language by its own name, its country's code after it where that tells two apart.
    fn names(&self) -> Vec<String> {
        let name = |s: &Sound| langs::of_site(&s.code).map(langs::native);
        self.sounds
            .iter()
            .map(|s| {
                let plain = name(s);
                let twins = self.sounds.iter().filter(|o| name(o) == plain).count() > 1;
                let shown = match plain {
                    Some(n) if !twins => n.to_owned(),
                    Some(n) => format!("{n} ({})", s.code),
                    None => s.code.clone(),
                };
                if s.usual {
                    crate::i18n::fmt(
                        // i18n: in Download video's list of the languages a video can be heard in: the one it has when nothing is chosen; {language} = the language's name
                        crate::i18n::t("{language} (the usual one)"),
                        &[("language", &shown)],
                    )
                } else {
                    shown
                }
            })
            .collect()
    }

    /// The list in `rc`, with the sound alone (`one`) a choice of one.
    pub(super) fn show(&mut self, ui: &mut Ui, rc: egui::Rect, one: bool) {
        let names = self.names();
        let shown: Vec<&str> = names.iter().map(String::as_str).collect();
        let ticked = |i: usize| match one {
            true => self.picks.first() == Some(&i),
            false => self.picks.contains(&i),
        };
        let checked: Vec<bool> = (0..shown.len()).map(ticked).collect();
        let face: Vec<&str> = (0..shown.len())
            .filter(|i| checked[*i])
            .map(|i| shown[i])
            .collect();
        let face = face.join(", ");
        if let Some(i) = winui::combo_checks(ui, rc, &shown, &checked, &face, true, "video-sound") {
            self.click(i, one);
        }
    }
}

/// Whether `a` and `b` are one language, whatever the country.
fn same_language(a: &str, b: &str) -> bool {
    let base = |c: &str| {
        let known = langs::of_site(c).map(|k| langs::primary(k).to_owned());
        known.unwrap_or_else(|| c.to_ascii_lowercase())
    };
    base(a) == base(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sounds() -> Vec<Sound> {
        ["en-US", "de-DE", "de-AT", "fr"]
            .iter()
            .enumerate()
            .map(|(i, c)| Sound {
                code: (*c).into(),
                usual: i == 0,
            })
            .collect()
    }

    #[test]
    fn the_last_choice_is_ticked_where_it_is_there() {
        let liked = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        // Nothing chosen: nothing asked for, as before.
        let p = SoundPick::new(sounds(), &[]);
        assert_eq!((p.asked(false), p.liked()), (vec![], Some(vec![])));
        // German, whichever country's the last one was; one of the two.
        let p = SoundPick::new(sounds(), &liked(&["de"]));
        assert_eq!(p.asked(false), ["de-DE"]);
        // None of them here: the usual one.
        let p = SoundPick::new(sounds(), &liked(&["hr"]));
        assert!(p.asked(false).is_empty());
        // One sound: nothing to choose, and the last choice stays.
        assert_eq!(SoundPick::new(Vec::new(), &liked(&["de"])).liked(), None);
    }

    #[test]
    fn several_go_with_a_picture_one_with_none() {
        let mut p = SoundPick::new(sounds(), &[]);
        p.click(3, false);
        p.click(1, false);
        assert_eq!(p.asked(false), ["en-US", "de-DE", "fr"]);
        assert_eq!(
            p.asked(true),
            Vec::<String>::new(),
            "the first: the usual one"
        );
        p.click(0, false);
        assert_eq!(p.asked(true), ["de-DE"]);
        p.click(1, false);
        p.click(3, false);
        assert_eq!(p.asked(false), ["fr"], "the last one stays");
        p.click(1, true);
        assert_eq!(p.asked(false), ["de-DE"]);
    }

    #[test]
    fn two_countries_are_told_apart() {
        let names = SoundPick::new(sounds(), &[]).names();
        assert_eq!(names[1], "Deutsch (de-DE)");
        assert!(names[0].contains("English"), "{names:?}");
        assert_eq!(names[3], langs::native("fr"));
    }
}
