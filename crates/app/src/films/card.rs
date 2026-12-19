//! A film beside its torrent's files: its picture, its title and year, what its name says of the
//! copy, its story. Before the person has said that it may be looked up, the picture's place has
//! the question, in plain words: what is sent, and to whom.

use egui::{Rect, Ui, pos2, vec2};
use mdm_films::{Details, Film, Size, best};

use super::draw::{self, TMDB, lines, minutes};
use super::{About, Answer, Ask, Picture, What, service};
use crate::winui::{self, ButtonKind};

/// The card's width (English px).
pub const WIDTH: f32 = 236.0;
const LINE: f32 = 15.0;
const POSTER: egui::Vec2 = egui::Vec2::new(148.0, 222.0);

/// Where the picture is in a card at `rc` (English).
pub fn poster_in(rc: Rect) -> Rect {
    let left = (rc.center().x - POSTER.x / 2.0).round();
    Rect::from_min_size(pos2(left, rc.top()), POSTER)
}

/// What was pressed in it, for the window to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Pressed {
    /// Look films up without asking from now on, or never.
    Always,
    Never,
    /// A web page: the trailer, the film's page.
    Open(String),
}

/// One torrent's card.
#[derive(Default)]
pub struct Card {
    about: About,
    /// A private torrent: nobody outside is asked about it, whatever the settings say.
    private: bool,
    /// The person pressed Show for this torrent.
    show: bool,
}

/// What there is to say of the film.
pub(super) enum Look {
    /// Not a film or a series, or films can't be looked up.
    Plain,
    /// May it be looked up?
    Question,
    Coming,
    Here(Box<Film>, Option<std::sync::Arc<Details>>),
    Unknown,
    Failed,
}

/// A series found: names its episodes' files.
#[derive(Clone, Copy, Debug)]
pub struct Series {
    id: u64,
}

impl Series {
    /// What the episode in file `path` is called, once its season's answer came.
    pub fn name(self, path: &std::path::Path) -> Option<String> {
        let e = mdm_torrent::media::episode(path)?;
        let season = service::season(self.id, u16::try_from(e.season).ok()?, true);
        let one = season
            .ready()?
            .iter()
            .find(|x| u32::from(x.number) == e.episode)?;
        (!one.name.is_empty()).then(|| one.name.clone())
    }
}

impl Card {
    pub fn of(name: &str, files: &[mdm_torrent::FileEntry], private: bool) -> Card {
        Card {
            about: About::of(name, files),
            private,
            show: false,
        }
    }

    /// The person asked for its film: looked up from now on.
    pub fn show(&mut self) {
        self.show = true;
    }

    pub fn shown(&self) -> bool {
        self.show
    }

    pub fn about(&self) -> &About {
        &self.about
    }

    /// The film, when it was looked up and found.
    pub fn film(&self, ask: Ask) -> Option<Film> {
        match self.look(ask) {
            Look::Here(f, _) => Some(*f),
            _ => None,
        }
    }

    /// The series it is, for its episodes' names, when it was looked up and found.
    pub fn series(&self, ask: Ask) -> Option<Series> {
        let f = self.film(ask)?;
        (f.kind == mdm_films::Kind::Series).then_some(Series { id: f.id })
    }

    /// What to ask outside, if anything.
    fn wanted(&self) -> Option<mdm_films::Wanted> {
        self.about.wanted().filter(|_| !self.private)
    }

    pub(super) fn look(&self, ask: Ask) -> Look {
        let Some(w) = self.wanted() else {
            return Look::Plain;
        };
        if !service::ready() {
            return Look::Plain;
        }
        let may = self.show || ask == Ask::Always;
        if !may && ask == Ask::Never {
            return Look::Plain;
        }
        let mut answer = service::found(&w.title, w.kind, w.year, may);
        // Some give a film another year than its release does: asked again without it.
        if w.year.is_some()
            && let Answer::Ready(list) = &answer
            && best(list, &w).is_none()
        {
            answer = service::found(&w.title, w.kind, None, may);
        }
        match answer {
            Answer::Unasked => Look::Question,
            Answer::Waiting => Look::Coming,
            Answer::Failed(_) => Look::Failed,
            Answer::Ready(list) => match best(&list, &w) {
                None => Look::Unknown,
                Some(f) => {
                    let details = service::details(f.kind, f.id, may);
                    Look::Here(Box::new(f.clone()), details.ready().cloned())
                }
            },
        }
    }

    /// Draws it in `rc` (English).
    pub fn draw(&mut self, ui: &mut Ui, rc: Rect, ask: Ask) -> Option<Pressed> {
        let p = ui.painter().clone();
        let look = self.look(ask);
        let mut pressed = None;
        let poster = poster_in(rc);
        self.poster(ui, &p, poster, &look);
        let (left, right) = (rc.left(), rc.right());
        let mut y = poster.bottom() + 20.0;

        // Its title, on two lines at most.
        let title = match &look {
            Look::Here(f, _) if !f.title.is_empty() => f.title.as_str(),
            _ => self.about.title.as_str(),
        };
        let bold = winui::tahoma_bold();
        for line in lines(&p, &bold, title, right - left, 2) {
            winui::text_font(
                &p,
                bold.clone(),
                left,
                y,
                &crate::i18n::isolate(&line),
                winui::TEXT(),
            );
            y += LINE;
        }
        let facts = self.facts(&look).join("  \u{00b7}  ");
        if !facts.is_empty() {
            winui::text_fit(&p, left, y, &facts, winui::MUTED(), right);
            y += LINE;
        }
        let copy = self.copy().join("  \u{00b7}  ");
        if !copy.is_empty() {
            let (at, cut) = winui::text_fit(&p, left, y, &copy, winui::MUTED(), right);
            if cut {
                winui::full_on_hover(ui, at, "film-copy", &copy);
            }
            y += LINE;
        }
        y += 6.0;

        let story = Rect::from_min_max(pos2(left, y), pos2(right, rc.bottom()));
        match &look {
            Look::Plain => {}
            Look::Question => pressed = self.question(ui, &p, story),
            Look::Coming => {
                if let Some(a) =
                    crate::loading::shown(ui, ui.scope_id().with("film-story-coming"), true)
                {
                    let bones = (0..5).map(|k| {
                        let w = if k == 4 { 0.6 } else { 1.0 };
                        winui::rect(Rect::from_min_size(
                            pos2(left, y - 8.0 + 15.0 * k as f32),
                            vec2((right - left) * w, 8.0),
                        ))
                    });
                    crate::loading::bones(ui, &p, winui::BG(), a, bones);
                }
            }
            Look::Unknown => {
                // i18n: beside a torrent's files: its film wasn't found where pictures and stories come from ({name} = The Movie Database)
                let s = crate::i18n::fmt(
                    crate::i18n::t("{name} has no film of this name."),
                    &[("name", TMDB)],
                );
                winui::paragraph(&p, left, y, &s, winui::MUTED(), right, LINE);
            }
            Look::Failed => {
                // i18n: beside a torrent's files: the picture and story couldn't be fetched now ({name} = The Movie Database)
                let s = crate::i18n::fmt(
                    crate::i18n::t("{name} didn't answer. DDM asks again in a moment."),
                    &[("name", TMDB)],
                );
                winui::paragraph(&p, left, y, &s, winui::MUTED(), right, LINE);
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs(5));
            }
            Look::Here(f, d) => pressed = self.story(ui, &p, story, f, d.as_deref()),
        }
        pressed
    }

    fn poster(&self, ui: &mut Ui, p: &egui::Painter, rc: Rect, look: &Look) {
        let on_screen = winui::rect(rc);
        let path = match look {
            Look::Here(f, _) => f.poster.as_deref(),
            _ => None,
        };
        let picture = path.map_or(Picture::None, |path| service::picture(path, Size::Large));
        let waiting =
            matches!(look, Look::Coming) || (path.is_some() && picture == Picture::Waiting);
        let id = ui.scope_id().with("film-poster");
        if draw::poster(ui, p, rc, id, picture, waiting, winui::BG()) {
            return;
        }
        p.rect_filled(on_screen, 6.0, crate::loading::bone_fill(winui::BG()));
        let name;
        let kind = match self.about.what {
            What::Film | What::Series | What::Video => crate::fileicons::Kind::File("a.mkv"),
            What::Music => crate::fileicons::Kind::File("a.mp3"),
            What::Other => {
                name = self.about.title.clone();
                if name.contains('.') {
                    crate::fileicons::Kind::File(&name)
                } else {
                    crate::fileicons::Kind::Folder
                }
            }
        };
        let side = 48.0;
        let at = rc.center() - vec2(side / 2.0, side / 2.0);
        crate::fileicons::paint_at(ui, p, kind, at, side);
    }

    /// The year, how long it is, its kinds; a series' seasons.
    fn facts(&self, look: &Look) -> Vec<String> {
        let mut out = Vec::new();
        let (film, details) = match look {
            Look::Here(f, d) => (Some(f), d.as_ref()),
            _ => (None, None),
        };
        if let Some(y) = film.and_then(|f| f.year).or(self.about.year) {
            out.push(y.to_string());
        }
        if let Some(m) = details.and_then(|d| d.minutes).filter(|m| *m > 0) {
            out.push(minutes(m));
        }
        match self.about.seasons.as_slice() {
            [] => {}
            [one] => out.push(crate::i18n::fmt(
                // i18n: a series' season, by its number ("Season 2")
                crate::i18n::t("Season {n}"),
                &[("n", &crate::i18n::integer(u64::from(*one)))],
            )),
            many => out.push(crate::i18n::tn(
                many.len() as u64,
                // i18n: how many of a series' seasons a torrent has; {n} a number
                "{n} season",
                "{n} seasons",
            )),
        }
        if let Some(d) = details {
            out.extend(d.genres.iter().take(2).map(|g| crate::i18n::isolate(g)));
        }
        out
    }

    /// What the names say of this copy: its quality, where it is from, its subtitles.
    fn copy(&self) -> Vec<String> {
        let r = &self.about.release;
        let mut out = Vec::new();
        if r.poor() {
            out.push(crate::i18n::t("Cam copy").to_owned());
        }
        out.extend(r.quality.map(str::to_owned));
        if r.hdr {
            out.push("HDR".to_owned());
        }
        if let Some(s) = r.source.filter(|_| !r.poor()) {
            out.push(crate::search::words::release_source(s).to_owned());
        }
        match self.about.subtitles.len() {
            0 => {}
            n => out.push(crate::i18n::tn(
                n as u64,
                // i18n: how many languages a torrent has subtitle files in; {n} a number
                "{n} subtitle language",
                "{n} subtitle languages",
            )),
        }
        out
    }

    /// Before anything is asked: what would be sent, and to whom.
    fn question(&mut self, ui: &mut Ui, p: &egui::Painter, rc: Rect) -> Option<Pressed> {
        let s = crate::i18n::fmt(
            // i18n: beside a torrent's files, over the buttons Show, Always show and Never: {name} = The Movie Database. Says exactly what is sent
            crate::i18n::t(
                "Show its picture and story? DDM asks {name} for this title and year. Nothing else about the torrent is sent.",
            ),
            &[("name", TMDB)],
        );
        let n = winui::paragraph(p, rc.left(), rc.top(), &s, winui::TEXT(), rc.right(), LINE);
        let y = rc.top() + LINE * n as f32 - 4.0;
        // i18n: button: show this film's picture and story
        let show = crate::i18n::mark("Show");
        // i18n: button: show films' pictures and stories from now on, without asking
        let always = crate::i18n::mark("Always show");
        let (w1, w2) = (
            winui::button_width(p, show, 68.0),
            winui::button_width(p, always, 68.0),
        );
        let first = Rect::from_min_size(pos2(rc.left(), y), vec2(w1, 23.0));
        // Beside the first, or under it in a longer language.
        let second = if first.right() + 6.0 + w2 <= rc.right() {
            pos2(first.right() + 6.0, y)
        } else {
            pos2(rc.left(), y + 29.0)
        };
        if winui::button(
            ui,
            winui::rect(first),
            show,
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked()
        {
            self.show = true;
            ui.ctx().request_repaint();
        }
        let second = Rect::from_min_size(second, vec2(w2, 23.0));
        if winui::button(
            ui,
            winui::rect(second),
            always,
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked()
        {
            self.show = true;
            return Some(Pressed::Always);
        }
        // i18n: link: never offer to show films' pictures and stories (Torrent settings can bring it back)
        let never = crate::i18n::mark("Don't ask again");
        winui::link(
            ui,
            p,
            rc.left(),
            second.bottom() + 18.0,
            never,
            "film-never",
        )
        .then_some(Pressed::Never)
    }

    fn story(
        &self,
        ui: &mut Ui,
        p: &egui::Painter,
        rc: Rect,
        f: &Film,
        d: Option<&Details>,
    ) -> Option<Pressed> {
        let mut pressed = None;
        let mut y = rc.top();
        if f.marks >= 10 {
            winui::text_fit(p, rc.left(), y, &draw::mark(f), winui::TEXT(), rc.right());
            y += LINE + 4.0;
        }
        // Its links and whom it is from keep the foot: the story has the room between.
        let foot = rc.bottom() - 4.0;
        let text = match d {
            Some(d) if !d.film.story.is_empty() => &d.film.story,
            _ => &f.story,
        };
        let room = ((foot - 2.0 * LINE - y) / LINE).floor().max(0.0) as usize;
        let whole = lines(p, &winui::tahoma(), text, rc.width(), usize::MAX);
        let shown = lines(p, &winui::tahoma(), text, rc.width(), room);
        let top = y;
        for line in &shown {
            winui::text(p, rc.left(), y, &crate::i18n::isolate(line), winui::TEXT());
            y += LINE;
        }
        if whole.len() > shown.len() {
            let at = Rect::from_min_max(pos2(rc.left(), top - LINE), pos2(rc.right(), y - LINE));
            winui::full_on_hover(ui, winui::rect(at), "film-story", text);
        }
        if let Some(t) = d.and_then(|d| d.trailer.as_deref()) {
            // i18n: link beside a torrent's files: opens the film's trailer in the browser
            let label = crate::i18n::mark("Trailer");
            if winui::link(ui, p, rc.left(), foot - LINE - 2.0, label, "film-trailer") {
                pressed = Some(Pressed::Open(format!(
                    "https://www.youtube.com/watch?v={t}"
                )));
            }
        }
        let from = crate::i18n::fmt(
            // i18n: under a film's story: where it and the picture come from ({name} = The Movie Database)
            crate::i18n::t("From {name}"),
            &[("name", TMDB)],
        );
        if winui::link(ui, p, rc.left(), foot, &from, "film-page") {
            pressed = Some(Pressed::Open(f.page()));
        }
        pressed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_is_asked_about_a_private_torrent() {
        let files = [mdm_torrent::FileEntry {
            path: "Sintel.2010.1080p.mkv".into(),
            size: 1 << 30,
            padding: false,
        }];
        let card = |private| Card::of("Sintel.2010.1080p", &files, private);
        assert!(card(false).wanted().is_some());
        assert!(card(true).wanted().is_none());
        assert!(matches!(card(true).look(Ask::Always), Look::Plain));
    }
}
