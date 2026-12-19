//! The name a torrent's files are saved under, changed before they are downloaded (the Name box
//! under Save to), and the same answer given to the other torrents waiting for the window.

use super::*;
use crate::deferred_rename::{build_renamed_file_name, validate_name};

/// The name its files are saved under: the folder of a torrent of several files, the file of a
/// torrent of one.
#[derive(Default)]
pub(super) struct Name {
    typed: String,
    /// As the torrent has it.
    own: String,
    /// The torrent's name, for the window's first line: `Meta::name` follows what is typed.
    pub(super) title: String,
    several: bool,
    /// Why what is typed can't be a name.
    pub(super) error: Option<&'static str>,
}

impl Name {
    pub(super) fn of(meta: &Meta) -> Name {
        let mut files = meta.files.iter().filter(|f| !f.padding);
        let first = files.next().map(|f| f.path.clone()).unwrap_or_default();
        let several = files.next().is_some();
        // As it is written on the disk: characters a file name can't have are replaced there.
        let path = if several {
            meta.folder_in(std::path::Path::new(""))
        } else {
            first
        };
        let own = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Name {
            typed: own.clone(),
            own,
            title: meta.name.clone(),
            several,
            error: None,
        }
    }

    /// `typed` is the name now: a torrent of several files goes into the folder of that name. An
    /// empty box is the torrent's own.
    pub(super) fn set(&mut self, typed: &str, meta: &mut Meta) {
        typed.clone_into(&mut self.typed);
        let name = validate_name(typed);
        self.error = name.as_ref().err().map(|e| crate::progress::why_not(*e));
        if self.several
            && let Ok(name) = name
        {
            meta.name = name.unwrap_or_else(|| self.title.clone());
        }
    }

    /// The name chosen, when it isn't the torrent's own.
    pub(super) fn chosen(&self) -> Option<String> {
        let name = validate_name(&self.typed).ok().flatten()?;
        (name != self.own).then_some(name)
    }

    /// Where the files go in `dir`: the folder of several, the file of one.
    fn place(&self, meta: &Meta, dir: &std::path::Path) -> PathBuf {
        let folder = meta.folder_in(dir);
        if self.several {
            return folder;
        }
        let name = self.chosen().unwrap_or_else(|| self.own.clone());
        folder.join(build_renamed_file_name(&self.own, &name, false))
    }
}

impl TorrentDialog {
    /// The Name box, under Save to, and where the files go under it; `fx`: where the boxes start.
    pub(super) fn name_row(&mut self, ui: &mut Ui, p: &egui::Painter, o: Pos2, fx: f32) {
        let label = crate::i18n::t("Name");
        text(p, o.x + 11.0, o.y + NAME_Y + 14.0, label, winui::TEXT());
        let mut typed = self.name.typed.clone();
        let field = winui::edit(
            ui,
            r(o, fx, NAME_Y, RIGHT - fx, 21.0),
            &mut typed,
            self.meta.is_some(),
            false,
        );
        ui.ctx()
            .accesskit_node_builder(field.id, |n| n.set_label(label));
        let Some(meta) = &mut self.meta else { return };
        if typed != self.name.typed {
            self.name.set(&typed, meta);
        }
        let (s, color) = match self.name.error {
            Some(why) => (crate::i18n::t(why).to_owned(), winui::ERROR()),
            None => {
                let dir = crate::dialogs::resolve_path(&self.folder);
                let place = self.name.place(meta, &dir).display().to_string();
                let place = crate::i18n::ltr(&place);
                let words = if self.name.several {
                    crate::i18n::fmt(
                        // i18n: {folder} = the folder the torrent's files are saved in
                        crate::i18n::t("Files go to: {folder}"),
                        &[("folder", &place)],
                    )
                } else {
                    crate::i18n::fmt(
                        // i18n: Add torrent, a torrent of one file; {path} = the file it is saved as, its folder first
                        crate::i18n::t("Saved as: {path}"),
                        &[("path", &place)],
                    )
                };
                (words, winui::MUTED())
            }
        };
        let (rect, cut) = winui::text_fit(p, o.x + fx, o.y + GOES_Y, &s, color, o.x + RIGHT);
        if cut {
            winui::full_on_hover(ui, rect, "torrent-goes", &s);
        }
    }

    /// The window's client height: one row more while other torrents wait for it.
    pub(super) fn height(&self) -> f32 {
        if self.others > 0 { H + OTHERS_H } else { H }
    }

    /// How many torrents wait for the window (told before each frame).
    pub fn others(&mut self, waiting: usize) {
        self.others = waiting;
    }

    /// The others are added as this one is, when it is: chosen together with it.
    pub fn same_for_the_others(&mut self) {
        self.same = true;
    }

    /// Whether they are.
    pub fn is_same_for_the_others(&self) -> bool {
        self.same && self.others > 0
    }

    /// The .torrent files chosen together with the one shown, once.
    pub fn take_more_files(&mut self) -> Vec<String> {
        std::mem::take(&mut self.more_files)
    }

    /// The .torrent files chosen with "...": the first is looked up here, the rest wait.
    pub(super) fn chosen_files(
        &mut self,
        files: Vec<PathBuf>,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
    ) {
        let mut files = files.into_iter().map(|f| f.display().to_string());
        let Some(first) = files.next() else { return };
        self.more_files = files.collect();
        self.same |= !self.more_files.is_empty();
        self.source = first;
        self.look_up(rt, ctx);
    }

    /// "Do the same for the others", over the buttons while torrents wait.
    pub(super) fn others_row(&mut self, ui: &mut Ui, o: Pos2) {
        if self.others == 0 {
            return;
        }
        let caption = crate::i18n::tn(
            self.others as u64,
            // i18n: Add torrent, a checkbox while other torrents wait for this window: they are added as this one is (the same folder, started or left for later), without asking; {n} = how many
            "Do the same for {n} more torrent",
            "Do the same for {n} more torrents",
        );
        winui::checkbox(
            ui,
            pos2(o.x + 14.0, o.y + H - 32.0),
            &mut self.same,
            &caption,
            true,
        )
        .on_hover_text(crate::i18n::t(
            // i18n: the hint of Add torrent's "Do the same for {n} more torrents"
            "They go into the same folder and start, or wait, as this one does. All their files are taken, except the names Torrent settings leaves out.",
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::meta;
    use super::*;
    use std::path::Path;

    #[test]
    fn several_files_go_into_the_folder_of_the_name_typed() {
        let mut m = meta(&[("a.bin", 1), ("sub/b.bin", 1)]);
        m.name = "Set: 1".into();
        let mut name = Name::of(&m);
        assert_eq!(name.typed, "Set_ 1", "as the folder is written");
        assert_eq!(name.chosen(), None);
        let dir = Path::new("D:/Torrents");
        assert_eq!(name.place(&m, dir), dir.join("Set_ 1"));

        name.set("Holiday films ", &mut m);
        assert_eq!(name.chosen().as_deref(), Some("Holiday films"));
        assert_eq!(m.folder_in(dir), dir.join("Holiday films"));
        assert_eq!(name.title, "Set: 1");

        // Not a name: the folder stays as it was last good, and the window says why.
        name.set("a/b", &mut m);
        assert!(name.error.is_some());
        assert_eq!(name.chosen(), None);
        // Emptied: its own again.
        name.set("", &mut m);
        assert_eq!((name.error, name.chosen()), (None, None));
        assert_eq!(m.folder_in(dir), dir.join("Set_ 1"));
    }

    #[test]
    fn a_torrent_of_one_file_keeps_the_files_type() {
        let mut m = meta(&[("Film.2021.1080p.mkv", 1)]);
        let mut name = Name::of(&m);
        assert_eq!(name.typed, "Film.2021.1080p.mkv");
        let dir = Path::new("D:/Torrents");
        for typed in ["Film (2021)", "Film (2021).mkv"] {
            name.set(typed, &mut m);
            assert_eq!(name.place(&m, dir), dir.join("Film (2021).mkv"));
            assert!(name.chosen().is_some());
        }
        assert_eq!(m.name, "Set", "what the engine downloads is as it was");
    }
}
