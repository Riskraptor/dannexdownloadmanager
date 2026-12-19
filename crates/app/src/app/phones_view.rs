//! The Phones node of the Categories tree and its view in the list's place, in sections under
//! clear headings (layout.rs draws them, sections.rs fills them): the paired phones in a card,
//! here or away since when, with Send files... and Send a folder... to the one chosen (asking
//! first when it can't take them now); the questions about very large files (Take it, Refuse);
//! what is coming from them (each moment named, as its window shows it, with Cancel, and once
//! saved Open, Show in folder and Send back); what is going to them (Waiting for the phone,
//! Sending, Delivered, Saved on the phone, with Send again and Cancel); and what each phone sent
//! (Open, Show in folder, Send back, Forget). Every row alike: the file's icon, its name over its
//! state, the phone, the size and the time in columns, its buttons in one column at the far end.
//! Laid out in English coordinates and mirrored in a right-to-left interface, as the list is.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use egui::Rect;
use mdm_remote::receiving::Stage;

use super::*;

mod layout;
mod sample;
mod sections;

use layout::PAD;

/// The Phones view's state.
#[derive(Default)]
pub(crate) struct ViewState {
    /// How far it is scrolled (English pixels).
    scroll: f32,
    /// The phone Send files... sends to (its id).
    to: Option<String>,
    /// Files (or a folder) chosen in the system's dialog, on its thread, for that phone.
    picked: Picked,
    /// Which of the files the phones sent are no longer where they were saved, asked beside the
    /// window (a drive can take seconds), and the last answer.
    look: crate::launch::Asked<Vec<PathBuf>, HashSet<PathBuf>>,
    gone: HashSet<PathBuf>,
    /// Made-up sends to a made-up phone drawn in place of the real ones (`/show
    /// phones:sending`, off the screens: the bars' screenshots).
    pub(crate) sample_sends: bool,
    /// Made-up phones, files coming, sends and files sent drawn in place of everything
    /// (`/show phones:sample`, off the screens: the view's screenshots, no phone needed).
    pub(crate) sample_all: bool,
}

/// What the system's dialog chose, on its thread: the phone (its id) and the paths.
type Picked = Arc<Mutex<Option<(String, Vec<PathBuf>)>>>;

/// What a row's button asked for.
enum Act {
    CancelUpload(String),
    Open(PathBuf),
    Show(PathBuf),
    SendBack(String, PathBuf),
    Answer(String, bool),
    CancelSend(String, String),
    SendAgain(String),
    Forget(PathBuf, u64),
    /// Send files... (false) or Send a folder... (true) to this phone.
    Pick(String, bool),
    /// Pair a phone... (no phone is paired yet).
    Pair,
}

impl App {
    /// The Phones node, after the Search: its count is the files moving now.
    pub(super) fn phones_tree_row(&self, rows: &mut Vec<(TreeRow<'static>, Option<View>, Branch)>) {
        let Some(r) = &self.remote else { return };
        // Shown once a phone is paired, or something came from one.
        if r.devices().is_empty() && r.history().is_empty() {
            return;
        }
        let coming = r
            .receiving()
            .iter()
            .filter(|v| v.stage != Stage::Saved)
            .count();
        let going = r
            .sends()
            .iter()
            .filter(|s| {
                matches!(
                    s.going,
                    mdm_remote::sent::Going::Sending(..) | mdm_remote::sent::Going::Waiting
                )
            })
            .count();
        let n = coming + going + r.asks().len();
        rows.push((
            TreeRow {
                level: 0,
                // i18n: the Categories tree's node of files between the paired phones and this computer (coming, going, sent before); keep it short
                label: crate::i18n::mark("Phones").into(),
                expander: None,
                selected: self.view == View::Phones,
                icon: IconKey::Themed("cat-phones", "phone"),
                badge: None,
                count: (n > 0).then_some(n),
            },
            Some(View::Phones),
            Branch::Leaf,
        ));
    }

    /// The Phones node's right-click menu: Pair a phone.
    pub(super) fn phones_node_entries(&self) -> Vec<MenuEntry<Cmd>> {
        vec![MenuEntry::Item(
            // i18n: the Phones node's right-click menu: opens Options → Remote's pairing window
            "Pair a phone...",
            Cmd::PairPhone,
            true,
            false,
        )]
    }

    /// The Phones view in the list's place (`outer`, English), the status strip under it.
    pub(super) fn phones_paint(
        &mut self,
        ui: &mut Ui,
        outer: egui::Rect,
        frame: (Pos2, f32, f32),
        chosen: &mut Option<(Cmd, Option<u64>)>,
    ) {
        let (o, w, h) = frame;
        self.selection.retain(&[]);
        let acts = self.phones_body(ui, outer);
        for a in acts {
            if let Act::Pair = a {
                *chosen = Some((Cmd::PairPhone, None));
                continue;
            }
            self.phones_act(a);
        }
        self.phones_take_picked();
        let n = self.items.iter().filter(|i| i.listed()).count();
        if self.status_strip(ui, o, w, h, n) {
            *chosen = Some((Cmd::ClearFilters, None));
        }
    }

    /// What a row's button asked for, done.
    fn phones_act(&mut self, a: Act) {
        if let Act::Pick(device, folder) = a {
            self.phones_pick(device, folder);
            return;
        }
        let Some(r) = self.remote.clone() else { return };
        match a {
            Act::Pick(..) | Act::Pair => {}
            Act::CancelUpload(id) => r.cancel_upload(&id),
            Act::Open(p) => dialogs::open_file(&p),
            Act::Show(p) => crate::dialogs::show_in_folder(&p),
            Act::SendBack(device, p) => self.send_to_phone(&device, vec![p], Vec::new()),
            Act::Answer(id, ok) => r.answer(&id, ok),
            Act::CancelSend(id, device) => r.send_cancel(&id, &device),
            Act::SendAgain(id) => r.send_again(&id),
            Act::Forget(p, at) => r.forget_received(&p, at),
        }
    }

    /// Files chosen in Send files... / Send a folder..., sent once the dialog answered.
    fn phones_take_picked(&mut self) {
        let got = self.phones.view.picked.lock().unwrap().take();
        if let Some((device, paths)) = got
            && !paths.is_empty()
        {
            self.send_to_phone(&device, paths, Vec::new());
        }
    }

    /// The system's dialog for files (or a folder) to send to `device`, on its own thread
    /// (off the screens: `MDM_TEST_SEND_FILES`, paths separated by `;`).
    fn phones_pick(&self, device: String, folder: bool) {
        let slot = self.phones.view.picked.clone();
        let wake = self.ui_ctx.clone();
        crate::launch::spawn("phone-pick", move || {
            let paths = if crate::offscreen() {
                std::env::var("MDM_TEST_SEND_FILES")
                    .unwrap_or_default()
                    .split(';')
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .collect()
            } else if folder {
                rfd::FileDialog::new().pick_folder().into_iter().collect()
            } else {
                rfd::FileDialog::new().pick_files().unwrap_or_default()
            };
            *slot.lock().unwrap() = Some((device, paths));
            wake.request_repaint();
        });
    }

    /// The files of `history` (those the view lists) that are gone, as last looked at: again
    /// every few seconds while the view shows, never on the window's thread.
    fn phones_gone(&mut self, history: &[mdm_remote::history::Received]) -> HashSet<PathBuf> {
        let view = &mut self.phones.view;
        let files: Vec<PathBuf> = history
            .iter()
            .take(sections::MOST_SENT)
            .map(|h| h.path.clone())
            .collect();
        let found = view.look.get(
            &files,
            Duration::from_secs(3),
            Duration::ZERO,
            Some(&self.ui_ctx),
            |files| files.iter().filter(|f| !f.exists()).cloned().collect(),
        );
        // Another list: the last answer meanwhile, so nothing flickers.
        if let Some(gone) = found {
            view.gone = gone;
        }
        view.gone.clone()
    }

    /// The view itself: its parts top to bottom, scrolled; the buttons clicked.
    fn phones_body(&mut self, ui: &mut Ui, rect: Rect) -> Vec<Act> {
        let c = crate::theme::colors();
        let p = ui.painter().with_clip_rect(winui::rect(rect));
        p.rect_filled(winui::rect(rect), 0.0, c.list);
        let data = if self.phones.view.sample_all && crate::offscreen() {
            sample::data()
        } else if let Some(r) = self.remote.clone() {
            let mut d = Data::of(&r);
            d.gone = self.phones_gone(&d.history);
            if self.phones.view.sample_sends {
                d.sends = sample::sends();
            }
            d
        } else {
            // Phones turned off (Options → Remote): every part empty, Pair a phone... there.
            Data::empty()
        };
        // Scrolled by the wheel over it.
        if ui.rect_contains_pointer(winui::rect(rect)) {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            self.phones.view.scroll = (self.phones.view.scroll - dy).max(0.0);
        }
        let left = rect.left() + PAD;
        let right = (rect.right() - PAD).max(left + 200.0);
        let now = crate::phones::seen_text(mdm_remote::devices::now());
        let cols = layout::Cols::new(&p, left, right, &now);
        let mut page = layout::Page {
            ui,
            p,
            area: rect,
            cols,
            y: rect.top() + PAD - 6.0 - self.phones.view.scroll,
            acts: Vec::new(),
            icons: ShellIcons,
        };
        let mut to = self.phones.view.to.clone();
        sections::phones(&mut page, &data, &mut to);
        self.phones.view.to = to;
        sections::asks(&mut page, &data);
        sections::coming(&mut page, &data);
        sections::going(&mut page, &data);
        sections::sent(&mut page, &data);
        // Never scrolled past its end.
        let content = page.y + PAD + self.phones.view.scroll - rect.top();
        let most = (content - rect.height()).max(0.0);
        self.phones.view.scroll = self.phones.view.scroll.min(most);
        page.acts
    }
}

/// A paired phone as the view shows it.
pub(super) struct Phone {
    pub id: String,
    pub name: String,
    /// Here now (its app listens, or it was seen lately).
    pub here: bool,
    /// "here", "away since ...".
    pub presence: String,
}

/// What the view lists, read once a frame.
pub(super) struct Data {
    pub phones: Vec<Phone>,
    pub views: Vec<mdm_remote::receiving::UploadView>,
    pub asks: Vec<mdm_remote::asks::Ask>,
    pub sends: Vec<mdm_remote::sent::SendView>,
    pub history: Vec<mdm_remote::history::Received>,
    /// The files the phones sent that are no longer where they were saved.
    pub gone: HashSet<PathBuf>,
}

impl Data {
    /// Nothing at all: no phone, nothing coming, sent or kept.
    fn empty() -> Data {
        Data {
            phones: Vec::new(),
            views: Vec::new(),
            asks: Vec::new(),
            sends: Vec::new(),
            history: Vec::new(),
            gone: HashSet::new(),
        }
    }

    fn of(r: &mdm_remote::Remote) -> Data {
        let now = mdm_remote::devices::now();
        let phones = r
            .devices()
            .iter()
            .map(|d| {
                let pr = r.presence(&d.id);
                Phone {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    here: pr.as_ref().is_some_and(|p| p.here(now)),
                    presence: pr
                        .map(|p| crate::phones::presence_text(&p, now))
                        .unwrap_or_default(),
                }
            })
            .collect();
        Data {
            phones,
            views: r.receiving(),
            asks: r.asks(),
            sends: r.sends(),
            history: r.history(),
            ..Data::empty()
        }
    }

    /// A phone's name by its id ("" when it is no longer paired).
    fn phone_name(&self, id: &str) -> String {
        self.phones
            .iter()
            .find(|d| d.id == id)
            .map(|d| d.name.clone())
            .or_else(|| (id == sample::PHONE).then(|| sample::PHONE.to_owned()))
            .unwrap_or_default()
    }
}
