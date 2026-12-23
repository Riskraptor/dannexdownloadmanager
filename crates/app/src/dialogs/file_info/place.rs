//! Save As's place (#743): what the window asks the disk about the name it shows (taken, a folder
//! of that name), looked at beside the window by the engine's naming rules.

use super::*;

/// What Download File Info asks the disk about Save As (#743).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlaceAsk {
    pub dir: PathBuf,
    pub name: String,
    /// A name DDM gave: numbered on when it is taken there (`naming::destination`). A typed one
    /// only has its folder looked at (its download is numbered as it starts if it is taken).
    pub number: bool,
}

/// The disk's answer: where the download goes, and whether its folder is there.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Found {
    pub dest: PathBuf,
    pub folder: bool,
}

/// How the disk is looked at: [`look`], or a test's slow one.
pub(crate) type Look = Arc<dyn Fn(&PlaceAsk) -> Found + Send + Sync>;

/// Save As's place, looked at off the window's thread (#743, #751): a sleeping hard disk, a USB
/// drive or a network folder can take seconds to answer whether a name is taken, and the window
/// waited for it (the freeze report caught 8 s). Save As shows the name as given meanwhile
/// (fitted, without " (1)"), and takes the numbered one when the answer comes, unless it was
/// typed over. A download started before the answer is numbered as it starts
/// (`Destination::Free`, `Item::number_at_start`): nothing is overwritten either way.
pub(crate) struct SaveAsPlace {
    pub(in crate::dialogs) look: Look,
    pub(in crate::dialogs) repaint: Option<egui::Context>,
    /// The last question, Save As's text it is for (as the answer set it, once taken), and its
    /// answer to come. A new question asks on a thread of its own: one that hangs on a dead
    /// share holds up nothing else.
    pub(in crate::dialogs) asking:
        Option<(PlaceAsk, String, crate::launch::Asked<PlaceAsk, Found>)>,
}

impl SaveAsPlace {
    /// Looked at on the disk; `repaint` shows the answer when it comes.
    pub fn new(repaint: Option<&egui::Context>) -> Self {
        Self::with(Arc::new(look), repaint)
    }

    /// Looked at with `look` (a test's).
    pub fn with(look: Look, repaint: Option<&egui::Context>) -> Self {
        SaveAsPlace {
            look,
            repaint: repaint.cloned(),
            asking: None,
        }
    }

    /// `name` in `dir` as DDM names it: Save As's text for now (fitted, not numbered: no wait
    /// for the disk), its free numbered name asked for.
    pub fn name_in(&mut self, dir: &Path, name: &str) -> String {
        let shown = display_path(&mdm_engine::naming::guess(dir, name));
        let ask = PlaceAsk {
            dir: dir.to_owned(),
            name: name.to_owned(),
            number: true,
        };
        self.ask(ask, &shown);
        shown
    }

    pub(in crate::dialogs) fn ask(&mut self, ask: PlaceAsk, shown: &str) {
        if self
            .asking
            .as_ref()
            .is_some_and(|(a, s, _)| *a == ask && s == shown)
        {
            return;
        }
        let asked = crate::launch::Asked::default();
        let look = self.look.clone();
        // Never waits: the answer is taken on a later frame (`follow`).
        let _ = asked.get(
            &ask,
            std::time::Duration::MAX,
            std::time::Duration::ZERO,
            self.repaint.as_ref(),
            move |a| look(a),
        );
        self.asking = Some((ask, shown.to_owned(), asked));
    }

    /// Each frame, never waiting: once the answer has come for what Save As (`save_as`) still
    /// shows, a name DDM gave takes its free numbered name; whether its folder is there. None
    /// while it hasn't come, or when Save As was typed over since.
    pub fn follow(&mut self, save_as: &mut String) -> Option<bool> {
        let (ask, shown, asked) = self.asking.as_mut()?;
        if shown != save_as {
            return None;
        }
        let found = asked.answer(ask)?;
        if ask.number {
            *save_as = display_path(&found.dest);
            shown.clone_from(save_as);
        }
        Some(found.folder)
    }

    /// Whether Save As's folder is there, as looked at for the text it shows (None: not known
    /// yet). A path typed in Save As is asked about here, as it is (its folder only).
    pub fn folder(&mut self, save_as: &mut String) -> Option<bool> {
        if let Some(there) = self.follow(save_as) {
            return Some(there);
        }
        if self.asking.as_ref().is_some_and(|(_, s, _)| s == save_as) {
            return None; // asked: the answer is on its way
        }
        let dest = resolve_path(save_as);
        let (Some(dir), Some(name)) = (dest.parent(), dest.file_name()) else {
            return None;
        };
        let ask = PlaceAsk {
            dir: dir.to_owned(),
            name: name.to_string_lossy().into_owned(),
            number: false,
        };
        self.ask(ask, &save_as.clone());
        self.follow(save_as)
    }
}

/// Why nothing can be saved as `dest`, for the window to say while it is typed (the download said
/// so only once it had started): its name or its folder is too long, or Windows takes no file of
/// that name. None: nothing is wrong with it.
pub(super) fn fault(dest: &Path) -> Option<&'static str> {
    use crate::deferred_rename::{RenameError, validate_name};
    let name = dest.file_name()?.to_string_lossy();
    if !mdm_engine::naming::path_fits(dest) {
        let folder = dest.parent().unwrap_or(Path::new(""));
        return Some(match mdm_engine::naming::fit_name(folder, &name) {
            Some(_) => crate::progress::why_not(RenameError::TooLong),
            // i18n: why Start Download is greyed in Download File Info: the folder chosen is so deep that no file's name fits after it
            None => crate::i18n::mark("The folder's path is too long"),
        });
    }
    // Other systems take these names.
    if !cfg!(windows) {
        return None;
    }
    match validate_name(&name) {
        // Longer than what the Rename box takes, but it fits here.
        Ok(_) | Err(RenameError::TooLong) => None,
        Err(why) => Some(crate::progress::why_not(why)),
    }
}

/// The engine's naming rules on the disk as it is now; on a thread of its own (it may wait).
pub(in crate::dialogs) fn look(ask: &PlaceAsk) -> Found {
    Found {
        dest: if ask.number {
            mdm_engine::naming::destination(&ask.dir, &ask.name)
        } else {
            ask.dir.join(&ask.name)
        },
        folder: ask.dir.is_dir(),
    }
}
