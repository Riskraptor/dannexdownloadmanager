//! "A file of this name is there": asked when a name typed in Save As is taken in its folder.

use super::*;

/// Replace the file there, or keep both (the new one numbered, as a name DDM gives is).
pub struct NameTaken {
    name: String,
    replace: bool,
}

/// [`ensure_name`]'s: whether the name is taken; the question.
pub type NameGate<T> = Gate<T, bool, NameTaken>;

impl NameTaken {
    pub fn new(dest: &Path) -> Self {
        NameTaken {
            name: dest
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            replace: false,
        }
    }

    /// `Done` with the choice made (`replace`); `Closed` goes back to the dialog.
    fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        question(
            ctx,
            "name-taken",
            // i18n: title of the question asked when the name typed for a download is another file's
            "File already there",
            [420.0, 160.0],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::TEXT();
                let (left, right) = (o.x + 11.0, o.x + 409.0);
                // i18n: the name typed for a download is taken; the file's name follows on its own line
                let there = crate::i18n::t("There is already a file with this name in the folder:");
                let lines = winui::paragraph(&p, left, o.y + 21.0, there, ink, right, 18.0);
                let name_y = o.y + 21.0 + lines as f32 * 18.0;
                crate::fileicons::paint_at(
                    ui,
                    &p,
                    crate::fileicons::Kind::File(&self.name),
                    egui::pos2(left, name_y - 12.0),
                    16.0,
                );
                let (rect, cut) = winui::text_fit(
                    &p,
                    left + crate::fileicons::INDENT,
                    name_y,
                    &self.name,
                    ink,
                    right,
                );
                if cut {
                    winui::full_on_hover(ui, rect, "name-taken-name", &self.name);
                }
                winui::paragraph(
                    &p,
                    left,
                    name_y + 24.0,
                    // i18n: under the name of a file that is there already; "Replace" and "Keep both" are the buttons under it
                    crate::i18n::t(
                        "Replace puts the new file in its place once it is whole. Keep both gives the new one a number.",
                    ),
                    winui::MUTED(),
                    right,
                    18.0,
                );
                let row = winui::button_row(
                    &p,
                    &[
                        ("Replace", 154.0, 79.0),
                        ("Keep both", 242.0, 79.0),
                        ("Cancel", 330.0, 79.0),
                    ],
                    9.0,
                    11.0,
                    180.0,
                );
                let button = |ui: &mut Ui, k: usize, label: &str, kind| {
                    let (x, w) = row[k];
                    winui::button(ui, r(o, x, 126.0, w, 21.0), label, kind, false, None).clicked()
                };
                // i18n: button: put the downloaded file in the place of the one there
                let replace = button(ui, 0, crate::i18n::mark("Replace"), ButtonKind::Normal);
                // Keep both is the default: nothing is lost by it.
                // i18n: button: keep the file there, the downloaded one gets a number
                let both = button(ui, 1, crate::i18n::mark("Keep both"), ButtonKind::Default);
                let cancel = button(ui, 2, "Cancel", ButtonKind::Normal);
                if replace {
                    self.replace = true;
                    Outcome::Done(())
                } else if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if both || winui::enter_pressed(ui) {
                    Outcome::Done(())
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// Holds a dialog's "start" (`out`) while the person's own name for the file (`dest`) is looked
/// for on the disk, off the window's thread, and asked about when it is taken: it was saved as
/// "name (1)" without a word. `agreed`: replacing it was agreed to already (the system's own Save
/// window asks). The answer says whether the file there is replaced.
pub fn ensure_name<T>(
    ctx: &egui::Context,
    gate: &mut NameGate<T>,
    out: Outcome<T>,
    dest: &Path,
    agreed: bool,
) -> Outcome<(T, bool)> {
    let replace = std::cell::Cell::new(false);
    let out = gate.pass(
        ctx,
        out,
        dest,
        || |f: &PathBuf| f.is_file(),
        |there| {
            replace.set(there && agreed);
            (there && !agreed).then(|| NameTaken::new(dest))
        },
        |question, ctx| {
            let out = question.show(ctx);
            replace.set(question.replace);
            out
        },
    );
    match out {
        Outcome::Open => Outcome::Open,
        Outcome::Closed => Outcome::Closed,
        Outcome::Done(v) => Outcome::Done((v, replace.get())),
    }
}
