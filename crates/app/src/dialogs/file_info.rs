//! Download File Info: the address probed (or a Metalink read), the name and folder chosen (Save
//! As's place, looked at beside the window), Start / Later / Cancel.

use super::*;

mod dialog;
mod lookups;
mod networks;
mod page;
mod place;
mod preview;
mod room;
#[cfg(test)]
mod tests;
mod zipdir;

pub(super) use self::lookups::*;
pub(crate) use self::place::*;
pub(crate) use self::preview::Preview;
use self::preview::{Previewed, preview_id};
pub use self::zipdir::MAX_DIRECTORY as MAX_ZIP_LIST;

// ---- Download File Info (client 570 × 208) -------------------------------------------------

pub struct FileInfo {
    pub url: Url,
    pub login: Option<(String, String)>,
    /// Shown relative to the user profile, like IDM (`Downloads\Video\a.mp4`).
    pub save_as: String,
    pub category: Category,
    pub description: String,
    /// "Always save … files to this folder"; starts as Options → Save to → "Change folder for
    /// … category on last selected" says.
    pub remember: bool,
    pub(super) url_text: String,
    /// The URL box holds no address DDM downloads: Start and Later wait.
    pub(super) url_bad: bool,
    /// Save As has been given the focus (once, when the dialog opens).
    pub(super) focused: bool,
    /// To look an edited address up again, with the headers and options the download's own
    /// requests carry (app::RequestParts).
    pub(super) rt: tokio::runtime::Handle,
    pub(super) request: crate::app::RequestParts,
    pub(super) probe: Asking<Probed>,
    pub(super) info: Option<Result<ProbeInfo, String>>,
    /// A `.metalink` / `.meta4` URL is read first; its one file is then probed just like a
    /// normal address. The descriptor itself is never put in the downloads list.
    pub(super) metalink: Option<Asking<MetalinkRead>>,
    pub(super) metalink_error: Option<String>,
    /// Alternate locations and the publisher's expected hashes from the Metalink's file.
    pub(super) mirrors: Vec<Url>,
    pub(super) checksum: Option<mdm_engine::verify::Hash>,
    pub(super) pieces: Option<mdm_engine::verify::Pieces>,
    /// A Metalink of several files, read: for Add Metalink. The dialog closes, and the app
    /// opens that window with it (`App::open_metalink`).
    pub handoff: Option<crate::metalinkdlg::Opened>,
    /// The look's open answer, for the download to read instead of asking again (#28).
    pub(super) kept: Option<mdm_engine::KeptAnswer>,
    /// Save As holds a name someone chose: typed or picked there, or given with the address
    /// (`/f`, the automation API's `name`). An answer's name doesn't replace it.
    pub(super) edited: bool,
    pub(super) downloads: PathBuf,
    /// Options → Save to folders per category (label, folder).
    pub(super) dirs: Vec<(String, String)>,
    /// The folder and the category the command line (`/p`) or the automation API (`dir`,
    /// `category`) gave: the file goes there whatever name the address answers with
    /// ([`given_place`]); choosing another category in the dialog takes that one's folder.
    pub(super) given_dir: Option<PathBuf>,
    pub(super) given_category: Option<Category>,
    pub(super) category_open: bool,
    /// Browser request context for the download this dialog adds.
    pub context: mdm_ipc::Command,
    /// Start or Later held while the folder is looked at, and asked to be created when missing.
    pub(super) asking: FolderGate<Start>,
    /// The name in Save As is the person's own (typed): one that is taken is asked about.
    pub(super) typed: bool,
    /// A file there whose replacing was agreed to in the system's Save window.
    pub(super) agreed: Option<PathBuf>,
    pub(super) naming: NameGate<Start>,
    /// The answer: the file there is replaced once the download is whole.
    pub replace: bool,
    /// The file the download started early goes into, which is in nobody's way. The app sets it.
    pub own: Option<PathBuf>,
    /// The download already running while the dialog shows (Options → Downloads → "Start
    /// downloading immediately while displaying Download File Info dialog").
    pub early: Option<u64>,
    /// The folders downloads were saved to before, newest first (the Save As drop list).
    pub folders: Vec<String>,
    pub(super) folders_open: bool,
    /// "+" was clicked: the app opens the new-category window.
    pub new_category: bool,
    /// The downloads waiting their turn behind this one (a browser selection's arrive one by
    /// one): Cancel asks whether they are cancelled too (#394). The app sets it each frame.
    pub waiting: usize,
    /// Cancel was pressed while some waited: the question is up, this dialog waits for it.
    pub(super) cancel_ask: bool,
    /// The question's answer was Yes: the waiting ones are cancelled with this one (`Closed`
    /// comes with it; the app clears the waiting ones).
    pub cancel_all: bool,
    /// The debrid accounts (#44): which one this address goes through, if any.
    pub(super) route: crate::debrid::Route,
    /// The account that takes the address ("Real-Debrid (labuser)"), as last looked at: the
    /// "Download through" line shows while there is one.
    pub(super) through: Option<String>,
    /// "Download through …" unticked: downloaded directly instead (`Item::direct`). Unticked
    /// from the start when the browser had already started the download.
    pub direct: bool,
    /// The internet connections chosen for it (`networks.rs`, kept as `Item::networks`); None:
    /// those ticked in Options.
    pub networks: Option<Vec<String>>,
    /// Whether Save As names a folder, looked at off the window's thread: it is asked every
    /// frame, and a folder on a network share that doesn't answer would freeze the window.
    pub(super) dest_dir: crate::launch::Asked<PathBuf, bool>,
    /// Save As's name numbered in its folder, and whether the folder is there, looked at off the
    /// window's thread (#743).
    pub(super) place: SaveAsPlace,
    /// The folder it goes to: whether it takes files, and the room on its drive.
    pub(super) space: crate::space::Space,
    /// The address is a web page: its links, once asked for (`page.rs`), and those found, which
    /// the app shows in Link grabber as this window closes.
    pub(super) page: Option<page::PageFiles>,
    pub page_links: Option<Vec<crate::transfer::Imported>>,
    /// When it opened: the log says how long the address took to answer (#3).
    pub opened: std::time::Instant,
    /// Preview's window: a ZIP archive's files, read from its end before it downloads.
    pub(super) preview: Option<Preview>,
    /// Some of the archive's files ticked in Preview: they are downloaded (`Start::Now`) instead
    /// of the archive, into a folder of its name beside where it would go.
    pub zip_pick: Option<crate::zippick::ZipPick>,
    /// Why Start is greyed, if it is: no download starts from Preview either.
    pub(super) blocked: bool,
    /// Which of the open Download File Info windows this is (one per download handed over, as
    /// IDM's): its window's id and title come from it ([`file_info_id`]). The app sets it.
    pub slot: usize,
}

/// The folder (`/p`, the automation API's `dir`) and the category (the API's `category`, by its
/// key) a command gave for its download, as Download File Info opens with them; None each when
/// not given (an empty folder, an unknown category's key).
pub fn given_place(context: &mdm_ipc::Command) -> (Option<PathBuf>, Option<Category>) {
    let dir = context
        .dir
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(PathBuf::from);
    let category = context
        .category
        .as_deref()
        .and_then(|k| Category::all().into_iter().find(|c| c.key() == k));
    (dir, category)
}

pub enum Start {
    Now,
    Later,
}

/// Download File Info's size line under the file's icon: the most it may take (px), centred on
/// x 515 between the boxes' right edge and the window's.
pub(super) const SIZE_COLUMN: f32 = 88.0;

/// Whether `context` comes from the browser, whose own download had the server's answer (its
/// name, size and type): Download File Info asks nothing again then. The command line
/// (`/d URL /f name`) and the automation API carry none of the browser's fields: their name only
/// names the file.
fn from_the_browser(context: &mdm_ipc::Command) -> bool {
    context.from_browser.is_some()
        || context.browser_waits
        || context.referer.is_some()
        || context.cookies.is_some()
        || crate::debrid::browser_started(context)
}

impl FileInfo {
    /// Opens the dialog and looks the URL up in the background (name, size), like IDM, with
    /// `request`'s headers (the download's own). A download from the browser needs no look-up:
    /// the browser has had the answer, and its name (a link's `download` name, a Unicode
    /// `filename*`) is the one it checked; asking again could get another. A name the command
    /// line gave (`/f`, the automation API's `name`) is kept as one typed in Save As is, and the
    /// address is still looked up: its size and the rest.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        new: NewUrl,
        context: mdm_ipc::Command,
        request: crate::app::RequestParts,
        route: crate::debrid::Route,
        downloads: PathBuf,
        dirs: Vec<(String, String)>,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
    ) -> Self {
        let direct = crate::debrid::browser_started(&context);
        let through = route.through(&new.url);
        let given_name = context
            .name
            .as_deref()
            .map(mdm_engine::naming::sanitize)
            .filter(|n| !n.is_empty());
        let from_browser = given_name.clone().filter(|_| from_the_browser(&context));
        // The command line's name: chosen, so the look-up's answer doesn't replace it.
        let named = given_name.is_some() && from_browser.is_none();
        let name = given_name.unwrap_or_else(|| mdm_engine::naming::file_name(None, &new.url));
        let (given_dir, given_category) = given_place(&context);
        let from = [context.referer.as_deref(), Some(new.url.as_str())];
        let category = given_category.unwrap_or_else(|| Category::of_download(&name, &from));
        let folder = given_dir
            .clone()
            .unwrap_or_else(|| crate::model::category_folder(category, &downloads, &dirs));
        let mut place = SaveAsPlace::new(Some(ctx));
        let save_as = place.name_in(&folder, &name);
        let metalink = crate::metalinkdlg::is_metalink_url(
            &new.url,
            context.name.as_deref(),
            context.mime.as_deref(),
        )
        .then(|| start_metalink(rt, ctx, &new.url, &request));
        let (probe, info) = if metalink.is_some() {
            (Asking::default(), None)
        } else {
            match from_browser {
                Some(file_name) => (
                    Asking::default(),
                    Some(Ok(ProbeInfo {
                        final_url: context
                            .final_url
                            .as_deref()
                            .and_then(|u| Url::parse(u).ok())
                            .unwrap_or_else(|| new.url.clone()),
                        size: context.size,
                        file_name,
                        // The browser had the answer: nothing was asked of the server here.
                        server: None,
                    })),
                ),
                None => (start_probe(rt, ctx, &new.url, &request), None),
            }
        };
        FileInfo {
            dest_dir: Default::default(),
            place,
            url_text: new.url.to_string(),
            url_bad: false,
            focused: false,
            rt: rt.clone(),
            request,
            url: new.url,
            login: new.login,
            save_as,
            category,
            description: String::new(),
            remember: false,
            probe,
            info,
            metalink,
            metalink_error: None,
            mirrors: Vec::new(),
            checksum: None,
            pieces: None,
            handoff: None,
            kept: None,
            edited: named,
            downloads,
            dirs,
            given_dir,
            given_category,
            category_open: false,
            context,
            asking: FolderGate::default(),
            typed: false,
            agreed: None,
            naming: NameGate::default(),
            replace: false,
            own: None,
            early: None,
            folders: Vec::new(),
            folders_open: false,
            new_category: false,
            waiting: 0,
            cancel_ask: false,
            cancel_all: false,
            route,
            through,
            direct,
            networks: None,
            space: Default::default(),
            opened: std::time::Instant::now(),
            preview: None,
            page: None,
            page_links: None,
            zip_pick: None,
            blocked: false,
            slot: 0,
        }
    }

    /// This window's id: the first's `file-info`, the next ones' `file-info-1`, … (several are
    /// open at once, one per download handed over).
    pub fn window_id(&self) -> String {
        file_info_id(self.slot)
    }

    /// Save As keeps its file name in `folder`.
    pub(super) fn set_folder(&mut self, folder: &Path) {
        let name = Path::new(&self.save_as)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Fitted to the new folder too (#28): a deeper one leaves a long name less room.
        self.save_as = self.place.name_in(folder, &name);
        self.edited = true;
        self.typed = false;
    }

    /// The file chosen in the system's Save window, which asks about one that is there.
    pub(super) fn set_file(&mut self, file: PathBuf) {
        self.save_as = display_path(&file);
        self.edited = true;
        self.typed = true;
        self.agreed = Some(file);
    }

    /// "Always save … files to this folder": the category and the folder to keep for it.
    pub fn remembered(&self) -> Option<(Category, String)> {
        self.remember.then(|| {
            let dir = Path::new(&self.save_as)
                .parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default();
            (self.category, dir)
        })
    }

    /// The look's open answer, for the download of this address to start from (#28); taken
    /// once.
    pub fn take_kept(&mut self) -> Option<mdm_engine::KeptAnswer> {
        self.kept.take()
    }

    /// The Metalink locations that accompany the primary `url` when the dialog adds it.
    pub fn mirrors(&self) -> Vec<Url> {
        self.mirrors.clone()
    }

    /// The Metalink's expected whole-file hash, automatically checked by the engine.
    pub fn checksum(&self) -> Option<mdm_engine::verify::Hash> {
        self.checksum.clone()
    }

    /// The Metalink's piece hashes: a bad piece is fetched again (`Item::pieces`).
    pub fn pieces(&self) -> Option<mdm_engine::verify::Pieces> {
        self.pieces.clone()
    }

    /// The address was looked up and answered (name and size known): the moment IDM starts an
    /// early download.
    pub fn probed(&self) -> bool {
        matches!(self.info, Some(Ok(_)))
    }

    /// The name in Save As is only the address's guess: not edited, and no answer (the
    /// browser's, the look-up's) gave one. The server names the file when it starts (#28).
    pub fn name_guessed(&self) -> bool {
        !self.edited && !self.probed()
    }

    pub fn size(&self) -> Option<u64> {
        self.info
            .as_ref()
            .and_then(|i| i.as_ref().ok())
            .and_then(|i| i.size)
    }

    /// The chosen destination as an absolute path.
    pub fn dest(&self) -> PathBuf {
        resolve_path(&self.save_as)
    }

    pub(crate) fn set_category(&mut self, c: Category) {
        self.category = c;
        let name = Path::new(&self.save_as)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let folder = crate::model::category_folder(c, &self.downloads, &self.dirs);
        self.save_as = self.place.name_in(&folder, &name);
        self.typed = false;
    }

    /// Preview pressed, as its button does once the address has answered (`/show
    /// file-info-preview`, the off-screen pictures).
    pub fn press_preview(&mut self, ctx: &egui::Context) {
        if self.probed() && preview::listable(&self.save_as) {
            self.open_preview(ctx);
        }
    }

    /// The question about a name that is taken, as Start asks it (`/show name-taken`, the
    /// off-screen pictures).
    pub fn ask_taken(&mut self) {
        self.typed = true;
        self.naming.held = Some(Start::Later);
        self.naming.question = Some(NameTaken::new(&self.dest()));
    }

    /// The category and folder for a file named `name` that the address answered with (or
    /// a new address guessed): the ones the command line gave (`given_place`), else the name's
    /// category and its folder.
    pub(super) fn place_of(&self, name: &str) -> (Category, PathBuf) {
        let from = [self.context.referer.as_deref(), Some(self.url.as_str())];
        let category = self
            .given_category
            .unwrap_or_else(|| Category::of_download(name, &from));
        let folder = self.given_dir.clone().unwrap_or_else(|| {
            crate::model::category_folder(category, &self.downloads, &self.dirs)
        });
        (category, folder)
    }

    /// Whether Save As's folder is there, as looked at off the window's thread for the name it
    /// shows now (None: not known yet). A name DDM gave has its free numbered name by then.
    pub fn folder_found(&mut self) -> Option<bool> {
        self.place.folder(&mut self.save_as)
    }

    /// The dialog; Start (or Download Later) waits for a missing folder to be created.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        icons: &mut crate::chrome::ShellIcons,
    ) -> Outcome<Start> {
        let folder = self
            .dest()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let out = self.dialog(ctx, icons);
        // Preview's window, beside the dialog while it is open (it goes with it).
        let shown = self.preview.as_mut().map(|p| p.show(ctx));
        if matches!(shown, Some(Previewed::Closed)) {
            self.preview = None;
        }
        let out = match (out, shown) {
            (Outcome::Open, Some(Previewed::Picked(pick))) if !self.blocked => {
                self.zip_pick = Some(pick);
                Outcome::Done(Start::Now)
            }
            // Start or Download Later, pressed here: the archive.
            (Outcome::Done(start), _) => {
                self.zip_pick = None;
                Outcome::Done(start)
            }
            (out, _) => out,
        };
        let out = ensure_folder(ctx, &mut self.asking, out, &folder);
        // A name of the person's own that is taken: replaced, or both kept. DDM's names are
        // numbered as they are given.
        let dest = self.dest();
        let out = if self.typed && self.own.as_ref() != Some(&dest) {
            let agreed = self.agreed.as_ref() == Some(&dest);
            match ensure_name(ctx, &mut self.naming, out, &dest, agreed) {
                Outcome::Done((start, replace)) => {
                    self.replace = replace;
                    Outcome::Done(start)
                }
                Outcome::Closed => Outcome::Closed,
                Outcome::Open => Outcome::Open,
            }
        } else {
            out
        };
        // #394: more downloads wait their turn behind this one (the browser's selected links):
        // Cancel (the button, Escape, the window's ×) asks whether they are cancelled too.
        if matches!(out, Outcome::Closed) && self.waiting > 0 && !self.cancel_ask {
            self.cancel_ask = true;
        }
        if self.cancel_ask {
            // The question answers for the dialog: a Start pressed meanwhile waits for it, as
            // with the Create folder question.
            return match cancel_waiting(ctx, &self.window_id(), self.waiting) {
                Outcome::Done(all) => {
                    self.cancel_ask = false;
                    self.cancel_all = all;
                    Outcome::Closed
                }
                // The question's own ×: as No, this one alone is skipped.
                Outcome::Closed => {
                    self.cancel_ask = false;
                    Outcome::Closed
                }
                Outcome::Open => Outcome::Open,
            };
        }
        out
    }
}

/// IDM shows paths under the user profile relative to it: `Downloads\Compressed\a.zip`.
pub fn display_path(p: &Path) -> String {
    match dirs::home_dir().and_then(|h| p.strip_prefix(h).ok().map(Path::to_owned)) {
        Some(rel) => rel.display().to_string(),
        None => p.display().to_string(),
    }
}

/// The inverse of `display_path`: relative paths are under the user profile.
pub fn resolve_path(s: &str) -> PathBuf {
    let p = PathBuf::from(s.trim());
    if p.is_absolute() {
        p
    } else {
        dirs::home_dir().map_or(p.clone(), |h| h.join(p))
    }
}

/// Cancel in Download File Info `window` while more downloads wait their turn (#394): are those
/// cancelled too? `Done(true)`: yes; `Done(false)`: this one alone is skipped.
pub(super) fn cancel_waiting(ctx: &egui::Context, window: &str, n: usize) -> Outcome<bool> {
    let id = format!("{window}-cancel-waiting");
    let extra = grow_extra(ctx, &id);
    question(
        ctx,
        &id,
        "Dannex Download Manager",
        [374.0, 100.0 + extra],
        false,
        winui::BG(),
        |ui, o| {
            let p = ui.painter().clone();
            let text = crate::i18n::fmt(
                // i18n: Cancel in Download File Info with downloads waiting behind it
                &crate::i18n::tn(
                    n as u64,
                    "There is {n} more download waiting. Cancel it too?",
                    "There are {n} more downloads waiting. Cancel them too?",
                ),
                &[("n", &crate::i18n::integer(n as u64))],
            );
            let lines = winui::paragraph(
                &p,
                o.x + 11.0,
                o.y + 21.0,
                &text,
                winui::TEXT(),
                o.x + 362.0,
                13.0,
            );
            grow_to(ui.ctx(), &id, lines, 2);
            let o = o + vec2(0.0, extra);
            let yes = winui::button(
                ui,
                r(o, 94.0, 63.0, 73.0, 21.0),
                "Yes",
                ButtonKind::Default,
                false,
                None,
            )
            .clicked();
            let no = winui::button(
                ui,
                r(o, 207.0, 63.0, 73.0, 21.0),
                "No",
                ButtonKind::Normal,
                false,
                None,
            )
            .clicked();
            if no || winui::escape_pressed(ui) {
                Outcome::Done(false)
            } else if yes || winui::enter_pressed(ui) {
                Outcome::Done(true)
            } else {
                Outcome::Open
            }
        },
    )
}
