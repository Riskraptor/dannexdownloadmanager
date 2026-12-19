//! Subtitle languages wanted on any video, chosen before one is looked up: a whole playlist's
//! (its window, playlistdlg.rs) and the preferred ones (Options → Regional). One drop-down for
//! both ([`SubsPick`]), and the window behind its "More languages..." ([`LangList`]): every
//! language with a search box, which a single video's window uses too, for the hundred and more
//! languages a site translates its captions into.

use egui::{Pos2, Rect, Ui, pos2};
use mdm_tools::subtitles_find::langs;
use mdm_tools::video::{ALL_UPLOADERS, Subs};

use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r};

/// The Subtitles drop-down for videos not looked up yet, and what is chosen in it.
pub struct SubsPick {
    /// The languages ticked (DDM's codes), in the order they were.
    langs: Vec<String>,
    /// Every language the uploader gave, whatever it is, rather than `langs`.
    all: bool,
    /// The site's own captions and translations where the uploader gave none.
    automatic: bool,
    /// "All the uploader's" is offered (a playlist: no language of its own to prefer).
    offer_all: bool,
    /// The languages the drop-down lists, in its order: one ticked once stays, unticked.
    offered: Vec<String>,
    more: Option<LangList>,
}

/// An entry of the drop-down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    None,
    All,
    /// A language, by its place in `offered`.
    Lang(usize),
    Automatic,
    More,
}

impl SubsPick {
    /// The drop-down with `subs` chosen: their languages, then the interface's and English.
    /// Nothing chosen: the automatic ones are ticked, for the first language ticked later.
    pub fn new(subs: &Subs, offer_all: bool) -> SubsPick {
        let all = offer_all && subs.langs.first().is_some_and(|l| l == ALL_UPLOADERS);
        let langs: Vec<String> = if all || !subs.wanted {
            Vec::new()
        } else {
            known(&subs.langs)
        };
        let mut offered = langs.clone();
        for c in [langs::from_ui(crate::i18n::code()), "en".to_owned()] {
            if !offered.contains(&c) {
                offered.push(c);
            }
        }
        SubsPick {
            automatic: subs.automatic || langs.is_empty(),
            langs,
            all,
            offer_all,
            offered,
            more: None,
        }
    }

    /// What is chosen, for any video, put into it when `embed`.
    pub fn subs(&self, embed: bool) -> Subs {
        if self.all {
            return Subs {
                langs: vec![ALL_UPLOADERS.into()],
                embed,
                ..Default::default()
            };
        }
        Subs::wanted(&self.langs, self.automatic, embed && !self.langs.is_empty())
    }

    /// Some subtitles are chosen.
    pub fn any(&self) -> bool {
        self.all || !self.langs.is_empty()
    }

    fn entries(&self) -> Vec<Entry> {
        let mut out = vec![Entry::None];
        if self.offer_all {
            out.push(Entry::All);
        }
        out.extend((0..self.offered.len()).map(Entry::Lang));
        out.extend([Entry::Automatic, Entry::More]);
        out
    }

    fn label(&self, e: Entry) -> &str {
        match e {
            Entry::None => crate::i18n::mark("None"),
            Entry::All => crate::i18n::mark("All the uploader's"),
            Entry::Lang(i) => langs::native(&self.offered[i]),
            // i18n: in the Subtitles list for a whole playlist, after the languages: a check; where the uploader gave no subtitles in a language ticked, the site's own (made from speech, or translated by it) are taken
            Entry::Automatic => crate::i18n::mark("Automatic ones where there are no others"),
            // i18n: in the Subtitles list, the last item: opens a window with every language and a search box
            Entry::More => crate::i18n::mark("More languages..."),
        }
    }

    fn ticked(&self, e: Entry) -> bool {
        match e {
            Entry::None => !self.any(),
            Entry::All => self.all,
            Entry::Lang(i) => self.langs.contains(&self.offered[i]),
            Entry::Automatic => self.automatic && !self.all,
            Entry::More => false,
        }
    }

    /// Entry `e` clicked: None unticks every language, All the uploader's stands alone, a
    /// language is ticked or unticked beside the others. True when the window with every
    /// language is wanted.
    fn click(&mut self, e: Entry) -> bool {
        match e {
            Entry::None => {
                self.langs.clear();
                self.all = false;
            }
            Entry::All => {
                self.all = !self.all;
                self.langs.clear();
            }
            Entry::Lang(i) => {
                self.all = false;
                let code = self.offered[i].clone();
                match self.langs.iter().position(|l| *l == code) {
                    Some(at) => {
                        self.langs.remove(at);
                    }
                    None => self.langs.push(code),
                }
            }
            Entry::Automatic => self.automatic = !self.automatic,
            Entry::More => return true,
        }
        false
    }

    /// What the closed list shows: the languages ticked, one after another.
    pub fn face(&self) -> String {
        if self.all {
            return crate::i18n::t(self.label(Entry::All)).to_owned();
        }
        if self.langs.is_empty() {
            return crate::i18n::t(self.label(Entry::None)).to_owned();
        }
        self.langs
            .iter()
            .map(|l| langs::native(l))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The drop-down in `rc`; greyed, and showing None, when not `on` (only the sound is saved).
    /// True when something was ticked or unticked.
    pub fn show(&mut self, ui: &mut Ui, rc: Rect, on: bool, id: &str) -> bool {
        let entries = self.entries();
        let labels: Vec<&str> = entries.iter().map(|e| self.label(*e)).collect();
        let checked: Vec<bool> = entries.iter().map(|e| self.ticked(*e)).collect();
        let face = if on {
            self.face()
        } else {
            crate::i18n::t(self.label(Entry::None)).to_owned()
        };
        let Some(i) = winui::combo_checks(ui, rc, &labels, &checked, &face, on, id) else {
            return false;
        };
        if self.click(entries[i]) {
            winui::close_combo_checks(ui, id);
            self.more = Some(LangList::every(&self.langs));
            return false;
        }
        true
    }

    /// The window with every language, while it is open (a window of its own: called outside
    /// the one the drop-down is in). What is ticked there is what is wanted from then on: true
    /// once it was closed with OK.
    pub fn more(&mut self, ctx: &egui::Context) -> bool {
        let Some(w) = &mut self.more else {
            return false;
        };
        match w.show(ctx) {
            Outcome::Open => false,
            Outcome::Closed => {
                self.more = None;
                false
            }
            Outcome::Done(picked) => {
                self.more = None;
                self.take(picked);
                true
            }
        }
    }

    fn take(&mut self, picked: Vec<String>) {
        for l in &picked {
            if !self.offered.contains(l) {
                self.offered.push(l.clone());
            }
        }
        self.all &= picked.is_empty();
        self.langs = picked;
    }

    /// The window with every language is open (Escape and Enter are its keys).
    pub fn asking(&self) -> bool {
        self.more.is_some()
    }

    /// Languages `codes` ticked (`/show`: screenshots).
    pub fn tick(&mut self, codes: &[&str]) {
        for c in codes {
            if !self.offered.iter().any(|o| o == c) {
                self.offered.insert(0, (*c).to_owned());
            }
            if !self.langs.iter().any(|l| l == c) {
                self.langs.push((*c).to_owned());
            }
        }
    }

    /// "More languages..." opened (`/show`: screenshots).
    pub fn open_more(&mut self) {
        self.more = Some(LangList::every(&self.langs));
    }
}

/// `codes` DDM knows, each once (a settings file edited by hand, or from another DDM).
pub fn known(codes: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in codes {
        if let Some(l) = langs::on_sites().find(|l| l == c)
            && !out.iter().any(|o| o == l)
        {
            out.push(l.to_owned());
        }
    }
    out
}

/// The preferred languages `pref` (settings.preferred_subs) as they are asked of a video:
/// nothing unless a language DDM knows is there.
pub fn preferred(pref: &Subs) -> Subs {
    Subs::wanted(&known(&pref.langs), pref.automatic, pref.embed)
}

/// A row of [`LangList`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LangRow {
    /// What it stands for (a language's code).
    pub key: String,
    pub name: String,
    /// Written after it, muted ("Croatian" for Hrvatski, "auto-translated from French").
    pub note: String,
    on: bool,
}

impl LangRow {
    pub fn new(key: String, name: String, note: String, on: bool) -> LangRow {
        LangRow {
            key,
            name,
            note,
            on,
        }
    }

    /// The words typed are all in it, whatever their case.
    fn has(&self, words: &str) -> bool {
        let text = format!("{} {} {}", self.name, self.note, self.key).to_lowercase();
        words
            .to_lowercase()
            .split_whitespace()
            .all(|w| text.contains(w))
    }
}

/// Every language in one list with a search box, as many ticked as are wanted.
pub struct LangList {
    rows: Vec<LangRow>,
    search: String,
    /// The rows the words typed leave.
    shown: Vec<usize>,
    list: winui::RowList,
    focused: bool,
}

const W: f32 = 340.0;
const LIST_H: f32 = 17.0 * 15.0 + 5.0;

impl LangList {
    /// `rows`, those ticked already first.
    pub fn new(mut rows: Vec<LangRow>) -> LangList {
        rows.sort_by_key(|r| !r.on);
        LangList {
            shown: (0..rows.len()).collect(),
            rows,
            search: String::new(),
            list: Default::default(),
            focused: false,
        }
    }

    /// Every language a video site may have, `ticked` ones first, in their order.
    fn every(ticked: &[String]) -> LangList {
        let row = |code: &str, on: bool| {
            let name = langs::native(code).to_owned();
            let note = langs::english(code)
                .filter(|e| *e != name)
                .unwrap_or_default()
                .to_owned();
            LangRow::new(code.to_owned(), name, note, on)
        };
        let mut rows: Vec<LangRow> = ticked.iter().map(|c| row(c, true)).collect();
        let mut rest: Vec<LangRow> = langs::on_sites()
            .filter(|c| !ticked.iter().any(|t| t == c))
            .map(|c| row(c, false))
            .collect();
        // By the English names: the one order people of any language can look through.
        rest.sort_by_key(|r| {
            let by = if r.note.is_empty() { &r.name } else { &r.note };
            by.to_lowercase()
        });
        rows.extend(rest);
        LangList::new(rows)
    }

    /// The keys ticked, in the list's order.
    fn ticked(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter(|r| r.on)
            .map(|r| r.key.clone())
            .collect()
    }

    fn filter(&mut self) {
        self.shown = (0..self.rows.len())
            .filter(|i| self.rows[*i].has(&self.search))
            .collect();
        self.list = Default::default();
        self.list.selected =
            (!self.search.trim().is_empty() && !self.shown.is_empty()).then_some(0);
    }

    /// `Done` with the keys ticked, on OK.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Vec<String>> {
        window(
            ctx,
            "subtitle-languages",
            // i18n: window title: every subtitle language in a list with a search box, as many ticked as are wanted
            "Subtitle languages",
            [W, 46.0 + LIST_H + 13.0 + 21.0 + 11.0],
            false,
            winui::BG(),
            |ui, o| self.body(ui, o),
        )
    }

    fn body(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Vec<String>> {
        let p = ui.painter().clone();
        let rc = r(o, 11.0, 13.0, W - 22.0, 23.0);
        let before = self.search.clone();
        let edit = winui::edit(ui, rc, &mut self.search, true, false);
        // i18n: in an empty search box over a list of languages
        let hint = crate::i18n::t("Search languages");
        if self.search.is_empty() {
            winui::text_fit(
                &p,
                o.x + 17.0,
                o.y + 28.0,
                hint,
                winui::MUTED(),
                o.x + W - 17.0,
            );
        }
        if !self.focused {
            edit.request_focus();
            self.focused = true;
        }
        if self.search != before {
            self.filter();
        }
        self.list.name = crate::i18n::t("Languages");
        let (rows, shown) = (&mut self.rows, &self.shown);
        let mut toggle = None;
        let ev = winui::row_list(
            ui,
            "subtitle-languages",
            r(o, 11.0, 46.0, W - 22.0, LIST_H),
            shown.len(),
            17.0,
            &mut self.list,
            |ui, clip, i, row, look| {
                let at = shown[i];
                let lang = &rows[at];
                look.name = if lang.note.is_empty() {
                    lang.name.clone()
                } else {
                    format!("{}, {}", lang.name, lang.note)
                };
                let mut on = lang.on;
                let glyph = pos2(row.left() + 5.0, row.top() + 2.0);
                if winui::row_check(ui, clip, glyph, &mut on, &lang.name, ("sub-lang", at)) {
                    toggle = Some(i);
                }
                let y = row.top() + 12.0;
                let note_w = winui::text_width(clip, &lang.note);
                winui::text_fit(
                    clip,
                    row.left() + 23.0,
                    y,
                    &lang.name,
                    look.ink,
                    row.right() - 16.0 - note_w,
                );
                let ink = if look.selected {
                    look.ink
                } else {
                    winui::MUTED()
                };
                winui::text_right(clip, row.right() - 6.0, y, &lang.note, ink);
            },
        );
        // Enter on what the words typed left ticks it, as a click does (OK is the button).
        let enter = edit.has_focus()
            && self.list.selected.is_some()
            && winui::enter_pressed(ui)
            && winui::take_key(ui, egui::Key::Enter);
        let entered = self.list.selected.filter(|_| enter);
        if let Some(i) = ev.space.or(ev.double_clicked).or(toggle).or(entered)
            && let Some(at) = self.shown.get(i)
        {
            self.rows[*at].on = !self.rows[*at].on;
            if enter {
                self.search.clear();
                self.filter();
            }
        }
        let y = 46.0 + LIST_H + 13.0;
        let [ok_at, cancel_at] = winui::buttons_to_right(
            &p,
            W - 11.0,
            8.0,
            &[("OK", 73.0), ("Cancel", 73.0)],
            120.0,
        )[..] else {
            unreachable!("two buttons")
        };
        let ok = winui::button(
            ui,
            r(o, ok_at.0, y, ok_at.1, 21.0),
            "OK",
            ButtonKind::Default,
            false,
            None,
        )
        .clicked()
            || winui::enter_pressed(ui);
        let cancel = winui::button(
            ui,
            r(o, cancel_at.0, y, cancel_at.1, 21.0),
            "Cancel",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked();
        if cancel || winui::escape_pressed(ui) {
            return Outcome::Closed;
        }
        if ok {
            return Outcome::Done(self.ticked());
        }
        Outcome::Open
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subs(langs: &[&str], automatic: bool) -> Subs {
        let langs: Vec<String> = langs.iter().map(|l| (*l).to_owned()).collect();
        Subs::wanted(&langs, automatic, false)
    }

    /// The drop-down opens on what was chosen before, and gives it back.
    #[test]
    fn what_is_chosen_comes_back() {
        for s in [subs(&["hr", "en"], true), subs(&["pt-br"], false)] {
            let p = SubsPick::new(&s, true);
            assert!(p.any());
            assert_eq!(p.subs(false), s);
        }
        let all = Subs {
            langs: vec![ALL_UPLOADERS.into()],
            ..Default::default()
        };
        assert_eq!(SubsPick::new(&all, true).subs(false), all);
        // Not offered where a language is asked for (Options).
        assert!(!SubsPick::new(&all, false).any());
        // Nothing chosen: none, and the automatic ones ready for the first language ticked.
        let mut none = SubsPick::new(&Subs::default(), true);
        assert!(!none.any() && none.subs(true).none());
        none.click(Entry::Lang(0));
        let s = none.subs(true);
        assert!(s.wanted && s.automatic && s.embed && s.langs.len() == 1);
    }

    /// None and All the uploader's stand alone; languages go together.
    #[test]
    fn languages_go_together_and_the_others_alone() {
        let mut p = SubsPick::new(&subs(&["hr", "fr"], false), true);
        assert_eq!(p.face(), "Hrvatski, Français");
        p.click(Entry::All);
        assert!(p.all && p.langs.is_empty());
        p.click(Entry::Lang(1));
        assert!(!p.all);
        assert_eq!(p.langs, ["fr"]);
        p.click(Entry::Lang(0));
        assert_eq!(p.langs, ["fr", "hr"], "in the order ticked");
        p.click(Entry::Lang(1));
        assert_eq!(p.langs, ["hr"]);
        p.click(Entry::None);
        assert!(!p.any());
        assert!(!p.automatic, "the automatic ones stay as chosen");
        assert!(p.click(Entry::More), "opens the window with every language");
        p.take(vec!["hr".into(), "lb".into()]);
        assert_eq!(p.langs, ["hr", "lb"]);
        assert!(
            p.offered.contains(&"lb".to_owned()),
            "stays in the drop-down"
        );
    }

    /// A settings file with codes DDM doesn't know asks for none of them.
    #[test]
    fn only_languages_ddm_knows() {
        let langs: Vec<String> = ["hr", ".*", "all", "hr", "klingon", "lb"]
            .map(String::from)
            .to_vec();
        assert_eq!(known(&langs), ["hr", "lb"]);
        let pref = Subs {
            langs: vec!["-en".into()],
            automatic: true,
            ..Default::default()
        };
        assert!(preferred(&pref).none() && !preferred(&pref).wanted);
    }

    /// Every language, the ticked ones first, found by their own name, the English one or the
    /// code.
    #[test]
    fn languages_are_searched_by_any_of_their_names() {
        let mut l = LangList::every(&["fr".to_owned()]);
        assert!(l.rows.len() > 100);
        assert_eq!(l.rows[0].key, "fr");
        assert_eq!(l.ticked(), ["fr"]);
        for (typed, key) in [("croat", "hr"), ("HRVAT", "hr"), ("deut", "de")] {
            l.search = typed.into();
            l.filter();
            assert!(
                l.shown.iter().any(|i| l.rows[*i].key == key),
                "{typed} finds {key}"
            );
            assert!(l.shown.len() < 10, "{typed}: {}", l.shown.len());
        }
        l.search = "no such language".into();
        l.filter();
        assert!(l.shown.is_empty() && l.list.selected.is_none());
    }
}
