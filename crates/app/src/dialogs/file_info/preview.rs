//! Download File Info's Preview: a ZIP archive's files listed before it downloads. Its list is at
//! its end, so two or three small ranges (the end record, the central directory) are all that is
//! asked of the server, with the download's own request (`zipdir` reads them). A server that
//! doesn't send ranges says so: the list is then only had by downloading it all. The files
//! ticked in it can be downloaded without the rest (`zippick`).

use std::collections::HashMap;

use super::*;
use zipdir::{End, Entry, ZipError};

/// The file types that are ZIP archives inside, whose list Preview reads.
pub(crate) fn listable(name: &str) -> bool {
    let ext = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "zip" | "cbz" | "jar" | "apk" | "xpi" | "epub" | "whl" | "nupkg" | "vsix" | "ipa"
    )
}

/// Why the list wasn't read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Why {
    /// The server sends the file whole only (no ranges), and it is too large to read whole.
    NoRanges,
    Zip(ZipError),
    /// The server's or the network's error, in the interface language.
    Failed(String),
}

impl Why {
    /// In the interface language, for the Preview window.
    pub(crate) fn told(&self) -> String {
        match self {
            Why::NoRanges => crate::i18n::t(
                // i18n: Preview of a ZIP before it downloads: the server can't send part of the file
                "This server only sends the whole file, so the archive's list of files can't be read before it downloads.",
            )
            .to_owned(),
            Why::Zip(ZipError::NotZip) => crate::i18n::t(
                // i18n: Preview of a ZIP before it downloads: what the server sent isn't a ZIP archive
                "This file isn't a ZIP archive, or it is damaged: its list of files can't be read.",
            )
            .to_owned(),
            Why::Zip(ZipError::Split) => crate::i18n::t(
                // i18n: Preview of a ZIP before it downloads: an archive in several parts (.z01, .z02...)
                "This archive is in several parts: its list of files is in the last part.",
            )
            .to_owned(),
            Why::Zip(ZipError::TooLarge) => crate::i18n::t(
                // i18n: Preview of a ZIP before it downloads: its list of files is too large to show
                "This archive's list of files is too large to show.",
            )
            .to_owned(),
            Why::Failed(e) => e.clone(),
        }
    }
}

/// The most of a file read whole from a server that ignores ranges: a small archive's list is
/// still had that way.
pub(crate) const WHOLE: u64 = 4 << 20;

/// One request for `range` of `url`: where its bytes start in the file (None: the server sent
/// the whole file, at most [`WHOLE`] of it), and the bytes, at most `max`.
async fn fetch(
    client: &reqwest::Client,
    url: &Url,
    headers: &reqwest::header::HeaderMap,
    range: String,
    max: u64,
) -> Result<(Option<u64>, Vec<u8>), Why> {
    let failed =
        |e: reqwest::Error| Why::Failed(crate::errors::describe(&mdm_engine::Error::from(e)));
    let mut response = client
        .get(url.clone())
        .headers(headers.clone())
        .header(reqwest::header::RANGE, range)
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(failed)?;
    let status = response.status();
    let start = if status == reqwest::StatusCode::PARTIAL_CONTENT {
        // "bytes 100-199/1000": where the part starts.
        let start = response
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("bytes "))
            .and_then(|v| v.split('-').next())
            .and_then(|v| v.trim().parse::<u64>().ok());
        Some(start.ok_or(Why::NoRanges)?)
    } else if status.is_success() {
        None
    } else {
        let status = mdm_engine::Error::Status(status);
        return Err(Why::Failed(crate::errors::describe(&status)));
    };
    let limit = if start.is_some() { max } else { WHOLE };
    if response.content_length().is_some_and(|n| n > limit) {
        return Err(Why::NoRanges);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() as u64 > limit {
            return Err(if start.is_some() {
                Why::Zip(ZipError::NotZip)
            } else {
                Why::NoRanges
            });
        }
    }
    Ok((start, bytes))
}

/// An archive's list of files, as its server sent it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Contents {
    pub entries: Vec<Entry>,
    /// The archive's size, when its server sends parts of it: some of its files can be fetched
    /// without the rest.
    pub parts_of: Option<u64>,
}

/// The archive at `url`'s list of files, from its end: the last [`zipdir::TAIL`] bytes (the end
/// record), the ZIP64 end record when it lies before them, and the central directory when it
/// isn't in them already. A server that sends the file whole serves a small one still.
pub(crate) async fn list(
    client: &reqwest::Client,
    url: &Url,
    headers: &reqwest::header::HeaderMap,
) -> Result<Contents, Why> {
    let (tail_at, tail) = fetch(
        client,
        url,
        headers,
        format!("bytes=-{}", zipdir::TAIL),
        zipdir::TAIL,
    )
    .await?;
    let whole = tail_at.is_none();
    let parts_of = tail_at.map(|at| at + tail.len() as u64);
    let contents = |entries| Contents { entries, parts_of };
    let tail_at = tail_at.unwrap_or(0);
    let dir = match zipdir::end(&tail, tail_at).map_err(Why::Zip)? {
        End::Found(dir) => dir,
        End::Zip64At(_) if whole => return Err(Why::Zip(ZipError::NotZip)),
        End::Zip64At(at) => {
            let range = format!("bytes={at}-{}", at + zipdir::ZIP64_RECORD - 1);
            let (got, rec) = fetch(client, url, headers, range, zipdir::ZIP64_RECORD).await?;
            if got != Some(at) {
                return Err(Why::NoRanges);
            }
            zipdir::zip64_record(&rec).map_err(Why::Zip)?
        }
    };
    if dir.size > zipdir::MAX_DIRECTORY {
        return Err(Why::Zip(ZipError::TooLarge));
    }
    if let Some(span) = zipdir::within(&dir, tail_at, tail.len()) {
        return zipdir::entries(&tail[span], dir.entries)
            .map(contents)
            .map_err(Why::Zip);
    }
    if whole || dir.size == 0 {
        return Err(Why::Zip(ZipError::NotZip));
    }
    let range = format!("bytes={}-{}", dir.offset, dir.offset + dir.size - 1);
    let (got, bytes) = fetch(client, url, headers, range, dir.size).await?;
    if got != Some(dir.offset) {
        return Err(Why::NoRanges);
    }
    zipdir::entries(&bytes, dir.entries)
        .map(contents)
        .map_err(Why::Zip)
}

/// A list read, or why not (in the interface language).
type Listed = Result<Contents, String>;

/// The most files fetched out of an archive by themselves: for more, the whole archive is the
/// shorter way (each is one more request, and a line of the download's own list).
const MAX_PICK: usize = 5_000;

const ROW: f32 = 18.0;

crate::theme::themed! {
    // The lists' header colour, as Add Metalink's and Add torrent's file lists.
    LIST_HEAD => header;
    LIST_LINE => table_line;
}

/// The Preview window's id of Download File Info `slot` (the first's as it always was).
pub(in crate::dialogs) fn preview_id(slot: usize) -> String {
    match slot {
        0 => "zip-preview".to_owned(),
        n => format!("zip-preview-{n}"),
    }
}

/// What became of the Preview window this frame.
pub(in crate::dialogs) enum Previewed {
    Open,
    /// Close, Escape, Enter, its ×.
    Closed,
    /// "Download the ticked files": these, without the rest of the archive.
    Picked(crate::zippick::ZipPick),
}

/// The Preview window: the archive's name, what it holds in all, and its files, listed as the
/// archive has them (a folder before what is in it), each with a box to tick.
pub(crate) struct Preview {
    /// Its window's id: each Download File Info's Preview is its own ([`preview_id`]).
    id: String,
    name: String,
    /// The list asked for.
    asking: Asking<Listed>,
    got: Option<Listed>,
    totals: zipdir::Totals,
    rows: winui::RowList,
    ticks: Ticks,
}

/// The files ticked in the Preview.
#[derive(Default)]
pub(crate) struct Ticks {
    /// Of each entry of the list: ticked (a folder's own says nothing: `folders` does).
    on: Vec<bool>,
    /// Of each folder's path (without its last `/`): how many of the files in it are ticked, of
    /// how many can be.
    folders: HashMap<String, (usize, usize)>,
    /// How many are ticked, and what is downloaded for them.
    files: usize,
    packed: u64,
}

/// Whether `e` can be fetched by itself: a file no password locks, whose name can be a path on
/// this computer.
pub(crate) fn pickable(e: &Entry) -> bool {
    !e.folder && !e.locked && mdm_extract::takes_name(&e.name)
}

impl Ticks {
    pub(crate) fn new(entries: &[Entry]) -> Ticks {
        let mut t = Ticks {
            on: vec![false; entries.len()],
            ..Default::default()
        };
        t.count(entries);
        t
    }

    /// Row `k`'s box clicked: the file ticked or not; a folder, every file in it (all of them,
    /// unless all were).
    pub(crate) fn toggle(&mut self, entries: &[Entry], k: usize) {
        let Some(e) = entries.get(k) else { return };
        if e.folder {
            let all = self.folder(e).is_some_and(|(on, of)| on == of);
            for (on, f) in self.on.iter_mut().zip(entries) {
                if pickable(f) && f.name.starts_with(&e.name) {
                    *on = !all;
                }
            }
        } else if pickable(e) {
            self.on[k] = !self.on[k];
        }
        self.count(entries);
    }

    /// How many of the files in folder `e` are ticked, of how many; None: none can be.
    pub(crate) fn folder(&self, e: &Entry) -> Option<(usize, usize)> {
        self.folders.get(e.name.trim_end_matches('/')).copied()
    }

    fn count(&mut self, entries: &[Entry]) {
        (self.files, self.packed) = (0, 0);
        self.folders.clear();
        for (on, e) in self.on.iter().zip(entries).filter(|(_, e)| pickable(e)) {
            if *on {
                self.files += 1;
                self.packed = self.packed.saturating_add(e.packed);
            }
            let mut path = e.name.as_str();
            while let Some(i) = path.rfind('/') {
                path = &path[..i];
                match self.folders.get_mut(path) {
                    Some(n) => *n = (n.0 + usize::from(*on), n.1 + 1),
                    None => {
                        self.folders.insert(path.to_owned(), (usize::from(*on), 1));
                    }
                }
            }
        }
    }

    /// The files ticked, to download out of the archive of `archive` bytes.
    pub(crate) fn pick(&self, entries: &[Entry], archive: u64) -> crate::zippick::ZipPick {
        crate::zippick::ZipPick {
            files: (self.on.iter().zip(entries))
                .filter(|(on, _)| **on)
                .map(|(_, e)| crate::zippick::Ticked {
                    name: e.name.clone(),
                    at: e.at,
                    size: e.size,
                    packed: e.packed,
                    saved: None,
                })
                .collect(),
            archive,
        }
    }
}

impl Preview {
    /// Asks the server for `url`'s list (with `request`'s headers and route: the download's
    /// own), the window showing meanwhile.
    pub(in crate::dialogs) fn start(
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        url: &Url,
        request: &crate::app::RequestParts,
        name: &str,
        id: String,
    ) -> Self {
        let url = url.clone();
        let (headers, opts) = (request.headers.clone(), request.opts.clone());
        let asking = Asking::start(rt, ctx, async move {
            let listed = match mdm_engine::http_client(&opts, &url) {
                Ok(client) => list(&client, &url, &headers).await,
                Err(e) => Err(Why::Failed(crate::errors::describe(&e))),
            };
            match &listed {
                Ok(list) => tracing::info!("preview: {} entries listed", list.entries.len()),
                Err(why) => tracing::info!("preview: no list ({why:?})"),
            }
            listed.map_err(|w| w.told())
        });
        Preview {
            id,
            name: name.to_owned(),
            asking,
            got: None,
            totals: Default::default(),
            rows: Default::default(),
            ticks: Default::default(),
        }
    }

    /// The window with its list read already.
    #[cfg(test)]
    pub(super) fn of(contents: Contents) -> Self {
        Preview {
            id: preview_id(0),
            name: "holiday.zip".into(),
            asking: Default::default(),
            totals: zipdir::totals(&contents.entries),
            ticks: Ticks::new(&contents.entries),
            got: Some(Ok(contents)),
            rows: Default::default(),
        }
    }

    /// Whether its list is still asked for.
    pub(super) fn waits(&self) -> bool {
        self.got.is_none()
    }

    pub(in crate::dialogs) fn show(&mut self, ctx: &egui::Context) -> Previewed {
        if self.got.is_none()
            && let Some(listed) = self.asking.take()
        {
            if let Ok(list) = &listed {
                self.totals = zipdir::totals(&list.entries);
                self.ticks = Ticks::new(&list.entries);
            }
            self.got = Some(listed);
        }
        let id = self.id.clone();
        let out = window(
            ctx,
            &id,
            // i18n: title of the window listing a ZIP archive's files before it downloads (Download File Info's Preview button)
            "Preview",
            [540.0, 330.0],
            false,
            winui::BG(),
            |ui, o| self.body(ui, o),
        );
        match out {
            Outcome::Open => Previewed::Open,
            Outcome::Closed => Previewed::Closed,
            Outcome::Done(pick) => Previewed::Picked(pick),
        }
    }

    fn body(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<crate::zippick::ZipPick> {
        let p = ui.painter().clone();
        crate::fileicons::paint_at(
            ui,
            &p,
            crate::fileicons::Kind::File(&self.name),
            o + vec2(12.0, 10.0),
            32.0,
        );
        let name = crate::i18n::isolate(&self.name);
        winui::fit(
            ui,
            &p,
            o.x + 54.0,
            o.y + 22.0,
            &name,
            winui::TEXT(),
            o.x + 528.0,
            "preview-name",
        );
        let summary = match &self.got {
            // i18n: Preview of a ZIP: while its list of files is asked of the server
            None => crate::i18n::t("Reading the archive's list of files...").to_owned(),
            Some(Ok(_)) => summary(&self.totals),
            // i18n: Preview of a ZIP: its list couldn't be read (the reason is shown below)
            Some(Err(_)) => crate::i18n::t("No list of files").to_owned(),
        };
        let x = if self.got.is_none() {
            crate::loading::before_line(ui, &p, o.x + 54.0, o.y + 38.0)
        } else {
            o.x + 54.0
        };
        winui::fit(
            ui,
            &p,
            x,
            o.y + 38.0,
            &summary,
            winui::MUTED(),
            o.x + 528.0,
            "preview-summary",
        );
        let list = r(o, 12.0, 52.0, 516.0, 236.0);
        match self.got.take() {
            Some(Ok(contents)) => {
                self.file_list(ui, list, &contents);
                self.got = Some(Ok(contents));
            }
            other => {
                winui::solid(&p, list, winui::FIELD_EDGE());
                p.rect_filled(list.shrink(1.0), 0.0, winui::FIELD());
                // While it is read, the line above says so, with its ring.
                if let Some(Err(e)) = &other {
                    let ink = winui::ERROR();
                    winui::paragraph(&p, o.x + 24.0, o.y + 76.0, e, ink, o.x + 516.0, 15.0);
                }
                self.got = other;
            }
        }
        self.buttons(ui, o)
    }

    /// Under the list: what is ticked, "Download the ticked files" and Close.
    fn buttons(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<crate::zippick::ZipPick> {
        let p = ui.painter().clone();
        let contents = self.got.as_ref().and_then(|l| l.as_ref().ok());
        // i18n: Preview of a ZIP: button: downloads only the files ticked in the list, not the whole archive
        let (download, shut) = (crate::i18n::mark("Download ticked files"), "Close");
        let [download_at, close_at] =
            winui::buttons_to_right(&p, 528.0, 8.0, &[(download, 140.0), (shut, 73.0)], 220.0)[..]
        else {
            unreachable!("two buttons")
        };
        let blocked = match contents {
            // The line above says what is the matter, or that the list is still read.
            None => Some(""),
            Some(c) if c.parts_of.is_none() => Some(
                // i18n: Preview of a ZIP: why "Download ticked files" is greyed: the server can't send parts of a file
                crate::i18n::mark("This server only sends the whole archive"),
            ),
            Some(_) if self.ticks.files == 0 => {
                // i18n: Preview of a ZIP: why "Download ticked files" is greyed
                Some(crate::i18n::mark("Tick the files to download"))
            }
            Some(_) if self.ticks.files > MAX_PICK => Some(
                // i18n: Preview of a ZIP: why "Download ticked files" is greyed: too many files are ticked
                crate::i18n::mark("So many files come faster with the whole archive"),
            ),
            Some(_) => None,
        };
        if self.ticks.files > 0 {
            let line = crate::i18n::fmt(
                // i18n: Preview of a ZIP: what is ticked in its list: {n} files, {size} = what is downloaded for them
                &crate::i18n::tn(
                    self.ticks.files as u64,
                    "{n} file ticked, {size} to download",
                    "{n} files ticked, {size} to download",
                ),
                &[
                    ("n", &crate::i18n::integer(self.ticks.files as u64)),
                    ("size", &crate::dialogs::dialog_size(self.ticks.packed)),
                ],
            );
            winui::fit(
                ui,
                &p,
                o.x + 12.0,
                o.y + 313.0,
                &line,
                winui::TEXT(),
                o.x + download_at.0 - 10.0,
                "preview-ticked",
            );
        }
        // Enter's button: the download, once something is ticked.
        let (of_download, of_close) = match blocked {
            Some(_) => (ButtonKind::Disabled, ButtonKind::Default),
            None => (ButtonKind::Default, ButtonKind::Normal),
        };
        let at = r(o, download_at.0, 298.0, download_at.1, 21.0);
        let resp = winui::button(ui, at, download, of_download, false, None);
        let resp = match blocked {
            Some(why) if !why.is_empty() => winui::why_disabled(resp, true, why),
            _ => resp,
        };
        let at = r(o, close_at.0, 298.0, close_at.1, 21.0);
        // i18n: verb: closes this window
        let close = winui::button(ui, at, shut, of_close, false, None).clicked();
        let enter = winui::enter_pressed(ui);
        if close || winui::escape_pressed(ui) || (enter && blocked.is_some()) {
            return Outcome::Closed;
        }
        match contents.and_then(|c| Some((&c.entries, c.parts_of?))) {
            Some((entries, archive)) if blocked.is_none() && (enter || resp.clicked()) => {
                Outcome::Done(self.ticks.pick(entries, archive))
            }
            _ => Outcome::Open,
        }
    }

    /// The archive's entries: each with its box (when its server sends parts of it), its type's
    /// icon, its path, its size and its date.
    fn file_list(&mut self, ui: &mut Ui, list: egui::Rect, contents: &Contents) {
        let entries = &contents.entries;
        // The boxes' column.
        let boxes = contents.parts_of.map_or(0.0, |_| 19.0);
        let p = ui.painter().clone();
        winui::solid(&p, list, winui::FIELD_EDGE());
        // Laid out in English (`list` comes on screen); each part made where it is on screen.
        let list = winui::rect(list);
        let inner = list.shrink(1.0);
        p.rect_filled(winui::rect(inner), 0.0, winui::FIELD());
        let head = egui::Rect::from_min_size(inner.min, vec2(inner.width(), 20.0));
        let body = egui::Rect::from_min_max(egui::pos2(inner.left(), head.bottom()), inner.max);
        let date_right = head.right() - 24.0;
        let size_right = date_right - 128.0;
        p.rect_filled(winui::rect(head), 0.0, LIST_HEAD());
        winui::fill_l(
            &p,
            head.left(),
            head.bottom() - 1.0,
            head.right() - 1.0,
            head.bottom() - 1.0,
            LIST_LINE(),
        );
        let y = head.top() + 14.0;
        // i18n: column title: file name
        winui::text(
            &p,
            head.left() + 25.0 + boxes,
            y,
            crate::i18n::t("Name"),
            winui::TEXT(),
        );
        // i18n: column title: file size
        winui::text_right(&p, size_right, y, crate::i18n::t("Size"), winui::TEXT());
        // i18n: column title: when a file was last changed
        winui::text_right(&p, date_right, y, crate::i18n::t("Modified"), winui::TEXT());
        // i18n: what a screen reader calls the list of a ZIP archive's files in Preview
        self.rows.name = crate::i18n::t("Files");
        let ticks = &self.ticks;
        let mut toggle = None;
        let ev = winui::row_list(
            ui,
            "zip-preview-files",
            winui::rect(body.expand(1.0)),
            entries.len(),
            ROW,
            &mut self.rows,
            |ui, clip, k, row, look| {
                let e = &entries[k];
                let top = row.top();
                let path = e.name.trim_end_matches('/');
                // A folder's box: ticked with all its files, or partly.
                let tick = match ticks.folder(e) {
                    _ if boxes == 0.0 => None,
                    Some((on, of)) if e.folder => Some((on == of, on > 0 && on < of)),
                    _ => pickable(e).then(|| (ticks.on[k], false)),
                };
                if let Some((mut on, part)) = tick {
                    let glyph = egui::pos2(row.left() + 6.0, top + 2.0);
                    if winui::row_check(ui, clip, glyph, &mut on, path, ("zip-file", k)) {
                        toggle = Some(k);
                    }
                    if part {
                        winui::row_check_mixed(clip, glyph);
                    }
                }
                let kind = if e.folder {
                    crate::fileicons::Kind::Folder
                } else {
                    crate::fileicons::Kind::File(&e.name)
                };
                crate::fileicons::paint_at(
                    ui,
                    clip,
                    kind,
                    egui::pos2(row.left() + 5.0 + boxes, top + (ROW - 16.0) / 2.0),
                    16.0,
                );
                let size = if e.folder {
                    String::new()
                } else {
                    crate::dialogs::dialog_size(e.size)
                };
                let date = e
                    .modified
                    .map(|t| crate::i18n::ltr(&crate::regional::short_date_time(t)))
                    .unwrap_or_default();
                look.name = format!("{path}, {size}");
                // A path keeps its own direction; its file's name stays in sight when cut.
                winui::fit_middle(
                    ui,
                    clip,
                    row.left() + 5.0 + boxes + crate::fileicons::INDENT,
                    top + 13.0,
                    &crate::i18n::isolate(path),
                    look.ink,
                    size_right - 70.0,
                    ("zip-preview-name", k),
                );
                winui::text_right(clip, size_right, top + 13.0, &size, look.ink);
                winui::text_right(clip, date_right, top + 13.0, &date, look.ink);
                // A password opens it: said after its date, on hover.
                if e.locked {
                    // i18n: Preview of a ZIP: tooltip on a file a password opens
                    let why = crate::i18n::t("This file is protected by a password");
                    winui::full_on_hover(ui, row, ("zip-preview-locked", k), why);
                }
            },
        );
        if boxes > 0.0
            && let Some(k) = toggle.or(ev.double_clicked).or(ev.space)
        {
            self.ticks.toggle(entries, k);
        }
    }
}

/// "12 files in 3 folders, 4.20 MB (4.01 MB to download)", and how many a password opens.
pub(crate) fn summary(t: &zipdir::Totals) -> String {
    let files = crate::i18n::fmt(
        // i18n: Preview of a ZIP: how many files it holds
        &crate::i18n::tn(t.files as u64, "{n} file", "{n} files"),
        &[("n", &crate::i18n::integer(t.files as u64))],
    );
    let folders = crate::i18n::fmt(
        // i18n: Preview of a ZIP: in how many folders its files are
        &crate::i18n::tn(t.folders as u64, "{n} folder", "{n} folders"),
        &[("n", &crate::i18n::integer(t.folders as u64))],
    );
    let mut s = crate::i18n::fmt(
        // i18n: Preview of a ZIP's summary line: {files} "12 files", {folders} "3 folders", {size} unpacked, {packed} the archive's own size
        crate::i18n::t("{files} in {folders}, {size} unpacked ({packed} to download)"),
        &[
            ("files", &files),
            ("folders", &folders),
            ("size", &crate::dialogs::dialog_size(t.size)),
            ("packed", &crate::dialogs::dialog_size(t.packed)),
        ],
    );
    if t.locked > 0 {
        s.push_str(" · ");
        s.push_str(&crate::i18n::fmt(
            // i18n: Preview of a ZIP: how many of its files a password opens
            &crate::i18n::tn(
                t.locked as u64,
                "{n} protected by a password",
                "{n} protected by a password",
            ),
            &[("n", &crate::i18n::integer(t.locked as u64))],
        ));
    }
    s
}
