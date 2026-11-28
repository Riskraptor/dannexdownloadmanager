//! Site grabber (Tasks → Run site grabber…): a wizard as IDM's is laid out (behaviour only):
//! 1. a template (All images, All audio, All video, Documents, Whole site for offline reading,
//!    Custom), the start address, a login and cookies; 2. where the files go (a folder, the
//!    site's own folders kept or not, a category, the pages made to work offline, listed under
//!    All Downloads or under the project only); 3. how far to explore and what to collect
//!    (mdm_sitegrab::Spec). Start explores the site (live: pages explored, files found, the
//!    address being read), then lists the files found, ticked, to filter, sort and pick by type,
//!    for Download selected / Download all to add to a queue as one batch, through the same path
//!    Link grabber's links take (app/sitegrab.rs). Each grab is a project (grabproj.rs), listed
//!    in the Categories tree and the Tasks menu; its grab is the app's, so this window can close
//!    while it explores and open again on it.

use std::path::Path;

use egui::{Pos2, Rect, Ui, pos2, vec2};
use mdm_sitegrab::{End, Fault, Found, Group, Invalid, Phase, Scope, Status, Template};

use crate::chrome::MenuEntry;
use crate::dialogs::{Confirm, Outcome, window};
use crate::grabproj::Project;
use crate::model::Category;
use crate::winui::{self, ButtonKind, LIGHT_BG, LIGHT_TEXT, r, text};

mod explore;
mod files;
mod frame;
mod menu;
mod setup;
#[cfg(test)]
mod tests;
mod words;

pub use self::menu::*;
use self::words::*;

const W: f32 = 580.0;
const H: f32 = 462.0;
/// The top of the window's row of buttons.
const BUTTONS_Y: f32 = 430.0;
const ROW: f32 = 18.0;
/// The right edge of the content.
const RIGHT: f32 = W - 14.0;

crate::theme::themed! {
    // The file list's header colour, as Link grabber's.
    LIST_HEAD => header;
    LIST_LINE => table_line;
}

/// The wizard's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Start,
    Save,
    Explore,
    Run,
    Files,
}

/// The file list's columns, by which it sorts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Col {
    Name,
    Address,
    Type,
    Size,
}

/// What the wizard asks of the app.
pub enum Ask {
    /// Start (or run again): the app keeps the project and starts the grab.
    Crawl,
    /// Go on from where the last run stopped.
    Continue,
    /// Stop the grab (what it found stays).
    Stop,
    /// Add these files to the download list, into queue `queue`, started when `start`.
    Download {
        files: Vec<Found>,
        queue: usize,
        start: bool,
    },
}

pub struct SiteGrabDlg {
    project: Project,
    page: Page,
    /// The number boxes as typed.
    depth: String,
    max_pages: String,
    max_files: String,
    delay: String,
    connections: String,
    /// The project's name was typed (else it follows the start address's host).
    named: bool,
    /// Its project is exploring (the app's grab), and how far it is.
    running: bool,
    status: Status,
    /// The files found: ticked, and already in the download list.
    checked: Vec<bool>,
    known: Vec<bool>,
    filter: String,
    /// The type of file shown: 0 every type, then each of `KINDS`, then the others.
    kind: usize,
    /// The sizes shown, in KB as typed: larger than one, smaller than the other (empty: any).
    larger: String,
    smaller: String,
    sort: Option<(Col, bool)>,
    /// The rows shown, in order (worked out again when the filter, type, order or files change).
    order: Option<Vec<usize>>,
    rows: winui::RowList,
    /// What the page's own check found wrong (shown in red), until it is fixed.
    error: Option<&'static str>,
    focused: bool,
    /// Where an offline copy goes when no folder is typed (General's folder).
    default_folder: String,
}

/// The types of file the list can show alone (its Type drop-down).
const KINDS: [Group; 8] = [
    Group::Images,
    Group::Video,
    Group::Audio,
    Group::Documents,
    Group::Archives,
    Group::Programs,
    Group::Pages,
    Group::Assets,
];

impl SiteGrabDlg {
    /// A new project, starting from `defaults` (the last queue chosen, say).
    pub fn new(defaults: Project, default_folder: String) -> Self {
        let mut d = Self::edit(defaults, default_folder);
        d.named = false;
        d
    }

    /// Edit `project`'s settings, from the first page.
    pub fn edit(project: Project, default_folder: String) -> Self {
        let n = project.found.len();
        let spec = &project.spec;
        SiteGrabDlg {
            depth: spec.depth.to_string(),
            max_pages: spec.max_pages.to_string(),
            max_files: spec.max_files.to_string(),
            delay: spec.delay_ms.to_string(),
            connections: spec.connections.to_string(),
            named: !project.name.trim().is_empty(),
            page: Page::Start,
            running: false,
            status: Status::default(),
            checked: vec![true; n],
            known: vec![false; n],
            filter: String::new(),
            kind: 0,
            larger: String::new(),
            smaller: String::new(),
            sort: None,
            order: None,
            rows: Default::default(),
            error: None,
            focused: false,
            project,
            default_folder,
        }
    }

    /// The files `project`'s last run found, to download.
    pub fn files_of(project: Project, default_folder: String) -> Self {
        let mut d = Self::edit(project, default_folder);
        d.page = Page::Files;
        d
    }

    /// A project with files found, without the network (`/show site-grabber`: its screenshots
    /// and the window's check in every language).
    pub fn sample() -> Self {
        let mut p = Project {
            name: "photos.example".into(),
            ..Project::default()
        };
        p.spec.start = "https://photos.example/gallery/".into();
        let files = [
            ("gallery/harbour.jpg", Some(1_843_200)),
            ("gallery/harbour-wide.jpg", Some(3_276_800)),
            ("gallery/lighthouse.png", Some(942_080)),
            ("gallery/2025/market.jpg", Some(2_097_152)),
            ("gallery/2025/night.webp", None),
            ("images/logo.svg", Some(5_120)),
        ];
        p.found = files
            .iter()
            .map(|(path, size)| Found {
                url: format!("https://photos.example/{path}"),
                page: "https://photos.example/gallery/".into(),
                name: path.rsplit('/').next().unwrap_or(path).into(),
                size: *size,
                kind: Default::default(),
                also: Vec::new(),
            })
            .collect();
        p.ended = Some(End::Finished);
        let mut d = Self::files_of(p, String::new());
        if let Some(k) = d.checked.last_mut() {
            *k = false;
        }
        d
    }

    /// [`Self::sample`] on one of its pages (`start`, `save`, `explore`, `run`; else the files):
    /// each page's screenshot. `run` shows a grab under way.
    pub fn sample_on(page: &str) -> Self {
        let mut d = Self::sample();
        d.project.offline = page == "save";
        d.page = match page {
            "start" => Page::Start,
            "save" => Page::Save,
            "explore" => Page::Explore,
            "run" => {
                d.running = true;
                d.status = Status {
                    pages: 42,
                    waiting: 17,
                    files: 318,
                    current: Some("https://photos.example/gallery/2025/".into()),
                    ..Status::default()
                };
                Page::Run
            }
            _ => Page::Files,
        };
        if page == "files-early" {
            d.project.ended = Some(End::MaxPages);
            d.project.frontier = Some(Default::default());
        }
        d
    }

    /// Download all, as its button asks (an off-screen test's: tests/site_grab.rs).
    pub fn download_all(&self) -> Ask {
        let files = self
            .project
            .found
            .iter()
            .enumerate()
            .filter(|&(i, _)| !self.known.get(i).copied().unwrap_or(false))
            .map(|(_, f)| f.clone())
            .collect();
        Ask::Download {
            files,
            queue: self.project.queue,
            start: self.project.start_now,
        }
    }

    pub fn id(&self) -> u64 {
        self.project.id
    }

    pub fn set_id(&mut self, id: u64) {
        self.project.id = id;
    }

    /// The project as the pages have it now (the number boxes read).
    pub fn project(&self) -> Project {
        let mut p = self.project.clone();
        let n = |s: &str, min: u32, max: u32| winui::number_in(s, min.into(), max.into()) as u32;
        p.spec.depth = n(&self.depth, 0, mdm_sitegrab::MAX_DEPTH);
        p.spec.max_pages = n(&self.max_pages, 1, mdm_sitegrab::MAX_PAGES);
        p.spec.max_files = n(&self.max_files, 1, mdm_sitegrab::MAX_FILES);
        p.spec.delay_ms = n(&self.delay, 0, mdm_sitegrab::MAX_DELAY_MS);
        p.spec.connections = n(&self.connections, 1, mdm_sitegrab::MAX_CONNECTIONS);
        p.spec.start = p.spec.start.trim().to_owned();
        p.name = p.name.trim().to_owned();
        p.folder = p.folder.trim().to_owned();
        p
    }

    /// The app started its project's grab (Start, Continue, Run again): its progress is shown.
    pub fn run_started(&mut self) {
        self.running = true;
        self.status = Status::default();
        self.page = Page::Run;
        self.error = None;
    }

    /// How far the grab is (each frame while it runs, from the app).
    pub fn set_status(&mut self, status: Option<Status>) {
        match status {
            Some(s) => {
                self.running = !matches!(s.phase, Phase::Ended(_));
                self.status = s;
            }
            None => self.running = false,
        }
    }

    /// The grab couldn't start: the page to fix shows why.
    pub fn refused(&mut self, why: Invalid) {
        self.running = false;
        match why {
            Invalid::Address => {
                self.page = Page::Start;
                self.error = Some(bad_address());
            }
            Invalid::NoTypes => {
                self.page = Page::Explore;
                self.error = Some(no_types());
            }
        }
    }

    /// Another project's grab is under way: this one waits.
    pub fn refuse_busy(&mut self) {
        // i18n: Site grabber: Start or Continue while another project explores its site
        self.error = Some(crate::i18n::mark(
            "Another project is exploring a site. Wait for it to end, or stop it first.",
        ));
    }

    /// The grab ended: `p` holds what it found (the app kept it). A start page that gave
    /// nothing stays on the progress page, which says why; else the files are listed.
    pub fn crawl_ended(&mut self, p: Project, known: impl Fn(&str) -> bool) {
        self.running = false;
        let failed = matches!(p.ended, Some(End::Failed(_)));
        self.project.found = p.found;
        self.project.ended = p.ended;
        self.project.frontier = p.frontier;
        self.project.last_run = p.last_run;
        let n = self.project.found.len();
        self.checked = vec![true; n];
        self.mark_known(known);
        self.rows = Default::default();
        self.order = None;
        if !failed {
            self.page = Page::Files;
        }
    }

    /// Files already in the download list are shown so and left unticked.
    pub fn mark_known(&mut self, known: impl Fn(&str) -> bool) {
        self.known = self.project.found.iter().map(|f| known(&f.url)).collect();
        self.checked.resize(self.project.found.len(), true);
        for (c, k) in self.checked.iter_mut().zip(&self.known) {
            if *k {
                *c = false;
            }
        }
    }

    /// `queues`: the queues' names, in order (the files join one of them).
    pub fn show(&mut self, ctx: &egui::Context, queues: &[String]) -> Outcome<Ask> {
        if self.running {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        window(
            ctx,
            "site-grabber",
            // i18n: title of the Site grabber window (Tasks → Run site grabber)
            "Site grabber",
            [W, H],
            true,
            LIGHT_BG(),
            |ui, o| self.body(ui, o, queues),
        )
    }
}

/// Where file `name` is in the Type drop-down: 1 + its group's place in `KINDS`, or the last
/// (other files).
fn kind_of(name: &str) -> usize {
    mdm_sitegrab::filter::extension(name)
        .and_then(|e| Group::of(&e))
        .and_then(|g| KINDS.iter().position(|k| *k == g))
        .map_or(KINDS.len() + 1, |i| i + 1)
}

/// A group box with its caption in the top line (as Options draws them).
fn group(ui: &Ui, o: Pos2, x: f32, y: f32, w: f32, h: f32, caption: &str) {
    let p = ui.painter();
    let full = crate::i18n::t(caption);
    let caption = winui::ellipsize(p, &winui::tahoma(), full, w - 18.0);
    let cw = winui::text_width(p, &caption);
    winui::group_box(
        p,
        r(o, x, y, w, h),
        Some((o.x + x + 7.0, o.x + x + 9.0 + cw + 2.0)),
    );
    let rc = text(p, o.x + x + 9.0, o.y + y + 4.0, &caption, LIGHT_TEXT());
    if caption != full {
        winui::full_on_hover(ui, rc, ("sitegrab-group", caption.as_str()), full);
    }
}
