//! File list for any torrent, including ones no longer held in the torrent session: wider than
//! the progress window's Files tab, so long names show whole more often (cut in their middle
//! otherwise, whole on hover), its rows made only when shown (tens of thousands of files).
use std::path::PathBuf;

use crate::{
    dialogs::{self, Outcome},
    model::{Item, Status},
    torrents::FileChoice,
    winui::{self, ButtonKind, LIGHT_BG, r},
};

/// A file of the torrent.
struct Row {
    /// Its place in the torrent's list.
    i: usize,
    file: mdm_torrent::FileEntry,
    ticked: bool,
    /// Downloaded before the others.
    first: bool,
    done: u64,
}

pub struct TorrentFiles {
    pub id: u64,
    rows: Vec<Row>,
    base: PathBuf,
    complete: bool,
    pending: Option<FileChoice>,
    /// The torrent's name, and how many files and bytes it holds (the window's first line).
    heading: String,
    /// What is looked for (`mdm_torrent::find`), and the rows it leaves.
    typed: String,
    shown: Vec<usize>,
}

/// Rows the list shows at once.
const SHOWN: usize = 15;
/// The search box's width, after the heading.
const FIND_W: f32 = 210.0;
/// The progress window's table sits at y 273; this window's starts near the top.
const TABLE_DY: f32 = 36.0 - 273.0;
/// The window's width, and its table across it.
const W: f32 = 760.0;
const TABLE: crate::progress::Frame = crate::progress::Frame {
    x: 17.0,
    w: W - 34.0,
};

/// A download's torrent, for its files to be read beside the window ([`TorrentFiles::read`]):
/// its `.torrent`, and each file's size on the disk while the session doesn't hold it (tens of
/// thousands of files, perhaps on a drive that sleeps).
pub struct Asked {
    pub id: u64,
    name: String,
    spec: crate::torrents::TorrentSpec,
    complete: bool,
    session: Option<InSession>,
}

/// The files the session has of a torrent, those chosen and how far each is, as last read.
type InSession = (Vec<mdm_torrent::FileEntry>, Option<Vec<usize>>, Vec<u64>);

impl Asked {
    /// What the list and the session know of `item`'s torrent (None: it isn't one).
    pub fn of(item: &Item, host: &crate::torrents::Host) -> Option<Asked> {
        let spec = item.torrent.clone()?;
        // As last read: the window's thread never waits on librqbit (#693).
        let session = host.get().and_then(|t| {
            let (files, chosen, _) = t.seen_files(&spec.hash)?;
            let file_done = t
                .seen(&spec.hash)
                .map(|stats| stats.file_done)
                .unwrap_or_default();
            Some((files, chosen, file_done))
        });
        Some(Asked {
            id: item.id,
            name: item.file_name.clone(),
            complete: item.status == Status::Complete,
            spec,
            session,
        })
    }
}

impl TorrentFiles {
    /// The window for `asked`'s files; None when its `.torrent` can't be read. Asks the disk:
    /// for a thread other than the window's.
    pub fn read(asked: Asked) -> Option<Self> {
        let Asked {
            id,
            name,
            spec,
            complete,
            session,
        } = asked;
        let (files, chosen, file_done) = if let Some((files, chosen, file_done)) = session {
            (files, chosen, file_done)
        } else {
            let bytes = std::fs::read(crate::torrents::torrent_file(&spec.hash)?).ok()?;
            // By the pieces saved for it: a file's length on disk is its whole place, made
            // before its data comes.
            let saved = crate::torrents::state_dir()
                .and_then(|d| mdm_torrent::file_progress(&d, &spec.hash, &bytes));
            (
                mdm_torrent::files_from_bytes(&bytes).ok()?,
                spec.files.clone(),
                saved.unwrap_or_default(),
            )
        };
        // `folder` already holds a torrent of several files' own folder (Meta::folder_in).
        let root = spec.folder;
        let picked = crate::torrents::chosen_set(chosen.as_deref());
        let rows: Vec<_> = files
            .into_iter()
            .enumerate()
            .filter(|(_, f)| !f.padding)
            .map(|(i, f)| {
                let chosen = picked.as_ref().is_none_or(|v| v.contains(&i));
                let done = if complete {
                    f.size
                } else {
                    file_done.get(i).copied().unwrap_or(0).min(f.size)
                };
                Row {
                    first: spec.first.contains(&i),
                    i,
                    file: f,
                    ticked: chosen,
                    done,
                }
            })
            .collect();
        let total: u64 = rows.iter().map(|r| r.file.size).sum();
        let heading = format!(
            "{}  ({}, {})",
            name,
            crate::i18n::tn(rows.len() as u64, "{n} file", "{n} files"),
            crate::model::size(total)
        );
        Some(Self {
            id,
            heading,
            typed: String::new(),
            shown: (0..rows.len()).collect(),
            rows,
            base: root,
            complete,
            pending: None,
        })
    }

    /// The rows `typed` leaves, every one while it is empty.
    fn look(&mut self, typed: String) {
        let finder = mdm_torrent::find::Finder::new(&typed);
        self.shown = (0..self.rows.len())
            .filter(|k| finder.finds(&self.rows[*k].file))
            .collect();
        self.typed = typed;
    }

    /// The search box at the window's top end.
    fn find_box(&mut self, ui: &mut egui::Ui, o: egui::Pos2) {
        let x = W - 17.0 - FIND_W;
        let mut typed = self.typed.clone();
        let field = winui::edit(ui, r(o, x, 9.0, FIND_W, 21.0), &mut typed, true, false);
        let name = crate::i18n::t("Find files");
        ui.ctx()
            .accesskit_node_builder(field.id, |n| n.set_label(name));
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            field.request_focus();
        }
        if field.has_focus() && !typed.is_empty() && winui::take_key(ui, egui::Key::Escape) {
            typed.clear();
        }
        if typed.is_empty() && !field.has_focus() {
            let p = ui.painter().clone();
            winui::fit(
                ui,
                &p,
                o.x + x + 6.0,
                o.y + 24.0,
                crate::i18n::t("Find files (Ctrl+F)"),
                winui::MUTED(),
                o.x + W - 23.0,
                "torrent-files-find-hint",
            );
        }
        field.on_hover_text(crate::i18n::t(crate::torrentdlg::HOW_TO_FIND));
        if typed != self.typed {
            self.look(typed);
        }
    }

    pub fn take_selection(&mut self) -> Option<FileChoice> {
        self.pending.take()
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        dialogs::window(
            ctx,
            &format!("torrent-files-{}", self.id),
            // i18n: title of the separate window listing a torrent's files
            "Torrent files",
            [W, 430.0],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let (head_rect, head_cut) = winui::text_fit(
                    &p,
                    o.x + 18.0,
                    o.y + 24.0,
                    &self.heading,
                    winui::TEXT(),
                    o.x + W - 17.0 - FIND_W - 12.0,
                );
                winui::copyable(
                    ui,
                    head_rect,
                    "torrent-files-heading",
                    &self.heading,
                    head_cut,
                );
                self.find_box(ui, o);
                let table_o = o + egui::vec2(0.0, TABLE_DY);
                let body_top = table_o.y + 299.0;
                let body_bottom = body_top + crate::progress::table_body_height(SHOWN);
                // The box and the table are of the rows found.
                let mut all =
                    !self.shown.is_empty() && self.shown.iter().all(|k| self.rows[*k].ticked);
                // i18n: check or uncheck all file rows in the torrent file list
                let response = winui::checkbox(
                    ui,
                    egui::pos2(o.x + 20.0, body_bottom + 12.0),
                    &mut all,
                    crate::i18n::t("Select all"),
                    true,
                );
                if response.changed() {
                    for k in &self.shown {
                        self.rows[*k].ticked = all;
                    }
                    // Never none: a torrent of nothing.
                    if !self.rows.iter().any(|row| row.ticked)
                        && let Some(last) = self.rows.last_mut()
                    {
                        last.ticked = true;
                    }
                }
                if !self.complete && self.rows.len() > 1 {
                    winui::fit(
                        ui,
                        &p,
                        o.x + 200.0,
                        body_bottom + 23.0,
                        // i18n: a hint under the list of a torrent's files
                        crate::i18n::t("Right-click a file to download it first."),
                        winui::MUTED(),
                        o.x + TABLE.right(),
                        "torrent-files-first-hint",
                    );
                }
                // Each row made only while it is shown.
                let (rows, shown) = (&self.rows, &self.shown);
                let table_row = |k: usize| -> Vec<String> {
                    let Some(row) = shown.get(k).and_then(|k| rows.get(*k)) else {
                        return vec![String::new(); 3];
                    };
                    vec![
                        row.file.path.display().to_string(),
                        crate::model::size(row.file.size),
                        if !row.ticked {
                            // i18n: status of a torrent file the user chose not to download
                            crate::i18n::t("Skipped").into()
                        } else {
                            crate::i18n::percent(
                                if row.file.size == 0 {
                                    1.0
                                } else {
                                    row.done as f64 / row.file.size as f64
                                },
                                1,
                            )
                        },
                    ]
                };
                let row_of = |k: usize| shown.get(k).and_then(|k| rows.get(*k));
                let files = crate::progress::FileRows {
                    ticked: &|k| row_of(k).is_some_and(|r| r.ticked),
                    first: &|k| row_of(k).is_some_and(|r| r.ticked && r.first),
                };
                let asked = crate::progress::files_table(
                    ui,
                    &p,
                    table_o,
                    TABLE,
                    "torrent-files",
                    shown.len(),
                    &table_row,
                    &files,
                    SHOWN,
                );
                let changed = response.changed() || asked.is_some();
                if let Some((row, to)) = asked
                    && let Some(&row) = self.shown.get(row)
                {
                    (self.rows[row].ticked, self.rows[row].first) = to.marks();
                    if !self.rows.iter().any(|row| row.ticked) {
                        self.rows[row].ticked = true;
                    }
                }
                let double = ui.input(|i| {
                    i.pointer
                        .button_double_clicked(egui::PointerButton::Primary)
                        .then(|| i.pointer.interact_pos())
                        .flatten()
                });
                if self.complete
                    && let Some(pos) = double
                {
                    let first = crate::progress::table_first_row(ui.ctx(), "torrent-files");
                    let row = ((pos.y - body_top) / 17.0).floor() as isize + first as isize;
                    // Past the row's check box and short of the scroll bar.
                    let on_a_name =
                        pos.x >= o.x + TABLE.x + 25.0 && pos.x < o.x + TABLE.right() - 19.0;
                    if on_a_name
                        && pos.y >= body_top
                        && pos.y < body_bottom
                        && row >= 0
                        && let Some(&k) = self.shown.get(row as usize)
                        && let Some(row) = self.rows.get(k)
                    {
                        dialogs::open_file(&self.base.join(&row.file.path));
                    }
                }
                let (open_at, folder_at, close_at) = (18.0, W - 168.0, W - 90.0);
                let open = winui::button(
                    ui,
                    r(o, open_at, 407.0, 75.0, 22.0),
                    "Open",
                    // Nothing says which of several files: those open by a double click.
                    if self.complete && self.rows.len() == 1 {
                        ButtonKind::Normal
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                    None,
                )
                .clicked();
                if open
                    && self.complete
                    && self.rows.len() == 1
                    && let Some(row) = self.rows.first()
                {
                    dialogs::open_file(&self.base.join(&row.file.path));
                }
                if winui::button(
                    ui,
                    r(o, folder_at, 407.0, 75.0, 22.0),
                    // i18n: button that opens the torrent's containing folder in the file manager
                    "Open folder",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked()
                {
                    dialogs::show_in_folder(&self.base);
                }
                let close = winui::button(
                    ui,
                    r(o, close_at, 407.0, 72.0, 22.0),
                    // i18n: button that closes the torrent file list window
                    "Close",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                if winui::escape_pressed(ui) || close {
                    Outcome::Closed
                } else {
                    if changed {
                        let rows = self.rows.iter();
                        self.pending =
                            FileChoice::of(rows.map(|r| (r.i, r.file.size, r.ticked, r.first)));
                    }
                    Outcome::Open
                }
            },
        )
    }
}
