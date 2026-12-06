//! The Phones node of the Categories tree and its view in the list's place: every paired phone,
//! here or away since when; what is coming from them (each moment named, as its window shows
//! it, with Cancel, and once saved Open, Show in folder and Send back); the questions about very
//! large files (Take it, Refuse); what is going to them (Waiting for the phone, Sending, Delivered,
//! Saved on the phone, with Cancel and Send again); and what each phone sent (Open, Show in
//! folder, Send back). Send files... and Send a folder... send to the phone chosen beside them,
//! asking first when it can't take them now. Laid out in English coordinates and mirrored in a
//! right-to-left interface, as the list is.

use std::sync::{Arc, Mutex};

use egui::{Rect, pos2, vec2};
use mdm_remote::receiving::Stage;

use crate::winui::ButtonKind;

use super::*;

/// The Phones view's state.
#[derive(Default)]
pub(crate) struct ViewState {
    /// How far it is scrolled (English pixels).
    scroll: f32,
    /// The phone Send files... sends to (its id).
    to: Option<String>,
    /// Files (or a folder) chosen in the system's dialog, on its thread, for that phone.
    picked: Picked,
    /// Made-up sends to a made-up phone drawn in place of the real ones (`/show
    /// phones:sending`, off the screens: the bars' screenshots).
    pub(crate) sample_sends: bool,
}

/// The made-up phone of `sample_sends`.
const SAMPLE_PHONE: &str = "Pixel 8";

/// `sample_sends`' sends: one going, one waiting for its first bytes, one delivered.
fn sample_sends() -> Vec<mdm_remote::sent::SendView> {
    use mdm_remote::sent::{Going, SendView};
    let send = |id: &str, name: &str, going: Going, size: u64| SendView {
        id: id.to_owned(),
        name: name.to_owned(),
        link: false,
        device: SAMPLE_PHONE.to_owned(),
        going,
        size,
        folder: None,
        at: 0,
    };
    vec![
        send(
            "s1",
            "holiday-video.mp4",
            Going::Sending(287_000_000, 812_000_000),
            812_000_000,
        ),
        send("s2", "report.pdf", Going::Waiting, 2_400_000),
        send("s3", "song.mp3", Going::Delivered, 6_100_000),
    ]
}

/// What the system's dialog chose, on its thread: the phone (its id) and the paths.
type Picked = Arc<Mutex<Option<(String, Vec<PathBuf>)>>>;

const PAD: f32 = 16.0;
const LINE: f32 = 18.0;
/// The most rows of each part (the rest: "and N more").
const MOST: usize = 30;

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
        let Some(r) = self.remote.clone() else { return };
        match a {
            Act::CancelUpload(id) => r.cancel_upload(&id),
            Act::Open(p) => {
                let _ = open::that_detached(&p);
            }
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

    /// The view itself: its parts top to bottom, scrolled; the buttons clicked.
    fn phones_body(&mut self, ui: &mut Ui, rect: Rect) -> Vec<Act> {
        let mut acts = Vec::new();
        let c = crate::theme::colors();
        let p = ui.painter().with_clip_rect(winui::rect(rect));
        p.rect_filled(winui::rect(rect), 0.0, c.list);
        let Some(r) = self.remote.clone() else {
            return acts;
        };
        let devices = r.devices();
        let views = r.receiving();
        let asks = r.asks();
        let sends = if self.phones.view.sample_sends {
            sample_sends()
        } else {
            r.sends()
        };
        let history = r.history();
        let now = mdm_remote::devices::now();
        // Scrolled by the wheel over it.
        if ui.rect_contains_pointer(winui::rect(rect)) {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            self.phones.view.scroll = (self.phones.view.scroll - dy).max(0.0);
        }
        let x = rect.left() + PAD;
        let right = rect.right() - PAD;
        let mut y = rect.top() + PAD + 14.0 - self.phones.view.scroll;
        let visible = |y: f32, h: f32| y - 14.0 >= rect.top() && y + h <= rect.bottom();
        let bold = |p: &egui::Painter, y: f32, s: &str| {
            if y > rect.top() && y - 14.0 < rect.bottom() {
                winui::text_font(p, winui::tahoma_bold(), x, y, s, c.text);
            }
        };
        let line = |p: &egui::Painter, x: f32, y: f32, s: &str, ink: egui::Color32| {
            if y > rect.top() && y - 14.0 < rect.bottom() {
                winui::text_fit(p, x, y, s, ink, right);
            }
        };

        // The phones, and Send files... / Send a folder... to the one chosen.
        // i18n: the Phones view's heading: the paired phones
        bold(&p, y, crate::i18n::t("Paired phones"));
        y += LINE + 4.0;
        if devices.is_empty() {
            line(
                &p,
                x,
                y,
                // i18n: the Phones view: no phone is paired yet ("Pair a phone..." is the node's right-click command, and Options → Remote's)
                crate::i18n::t("No phone is paired: right-click Phones, Pair a phone..."),
                c.muted,
            );
            y += LINE;
        }
        for d in devices.iter().take(8) {
            let presence = r
                .presence(&d.id)
                .map(|pr| crate::phones::presence_text(&pr, now))
                .unwrap_or_default();
            line(
                &p,
                x,
                y,
                &format!("{} \u{2014} {presence}", crate::i18n::isolate(&d.name)),
                c.text,
            );
            y += LINE;
        }
        if let Some(first) = devices.first() {
            let to = self
                .phones
                .view
                .to
                .clone()
                .filter(|t| devices.iter().any(|d| d.id == *t))
                .unwrap_or(first.id.clone());
            self.phones.view.to = Some(to.clone());
            y += 4.0;
            if visible(y + 6.0, 21.0) {
                let names: Vec<String> = devices.iter().map(|d| d.name.clone()).collect();
                let shown: Vec<&str> = names.iter().map(String::as_str).collect();
                let at = devices.iter().position(|d| d.id == to).unwrap_or(0);
                if let Some(i) = winui::combo_light(
                    ui,
                    winui::rect(Rect::from_min_size(pos2(x, y - 14.0), vec2(180.0, 21.0))),
                    &shown,
                    at,
                    true,
                    "phones-to",
                ) {
                    self.phones.view.to = Some(devices[i].id.clone());
                }
                let files = Rect::from_min_size(pos2(x + 188.0, y - 14.0), vec2(110.0, 21.0));
                // i18n: the Phones view: button: choose files to send to the phone chosen beside it
                if winui::button_light(
                    ui,
                    winui::rect(files),
                    "Send files...",
                    ButtonKind::Normal,
                    false,
                )
                .clicked()
                {
                    self.phones_pick(to.clone(), false);
                }
                let folder = Rect::from_min_size(pos2(x + 304.0, y - 14.0), vec2(120.0, 21.0));
                // i18n: the Phones view: button: choose a folder to send, as a folder, to the phone chosen beside it
                if winui::button_light(
                    ui,
                    winui::rect(folder),
                    "Send a folder...",
                    ButtonKind::Normal,
                    false,
                )
                .clicked()
                {
                    self.phones_pick(to.clone(), true);
                }
            }
            y += 28.0;
        }

        // Questions about very large files.
        if !asks.is_empty() {
            y += 8.0;
            // i18n: the Phones view's heading: files a phone wants to send that DDM asks about first (very large, or a nearly full drive)
            bold(&p, y, crate::i18n::t("Take these files?"));
            y += LINE + 4.0;
            for a in &asks {
                let (first, why) = crate::phones::ask_text(a);
                line(&p, x, y, &first, c.text);
                line(&p, x, y + LINE, &why, c.muted);
                if visible(y, 21.0) {
                    let take = Rect::from_min_size(pos2(right - 160.0, y - 14.0), vec2(80.0, 21.0));
                    // i18n: the question before taking a file from a phone: button: take the file
                    if winui::button_light(
                        ui,
                        winui::rect(take),
                        "Take it",
                        ButtonKind::Default,
                        false,
                    )
                    .clicked()
                    {
                        acts.push(Act::Answer(a.id.clone(), true));
                    }
                    let refuse =
                        Rect::from_min_size(pos2(right - 74.0, y - 14.0), vec2(74.0, 21.0));
                    // i18n: the question before taking a file from a phone: button: refuse the file (the phone is told)
                    if winui::button_light(
                        ui,
                        winui::rect(refuse),
                        "Refuse",
                        ButtonKind::Normal,
                        false,
                    )
                    .clicked()
                    {
                        acts.push(Act::Answer(a.id.clone(), false));
                    }
                }
                y += LINE * 2.0 + 8.0;
            }
        }

        // Coming in.
        y += 8.0;
        // i18n: the Phones view's heading: files coming from the phones now (and those saved today)
        bold(&p, y, crate::i18n::t("Coming from the phones"));
        y += LINE + 4.0;
        if views.is_empty() {
            line(
                &p,
                x,
                y,
                // i18n: the Phones view: nothing is coming from a phone (how to send: DDM's phone app's Send to computer)
                crate::i18n::t(
                    "Nothing is coming now. On the phone, share a file to DDM, or use Send to computer in DDM's app.",
                ),
                c.muted,
            );
            y += LINE;
        }
        for v in views.iter().take(MOST) {
            let name = match &v.folder {
                Some(f) => format!("{f}/{}", v.name),
                None => v.name.clone(),
            };
            let from = crate::i18n::fmt(
                // i18n: the Phones view: a file and the phone it comes from; {file} = its name, {device} = the phone's name
                crate::i18n::t("{file} from {device}"),
                &[
                    ("file", &crate::i18n::isolate(&name)),
                    ("device", &crate::i18n::isolate(&v.device_name)),
                ],
            );
            let buttons_w = if v.stage == Stage::Saved { 290.0 } else { 80.0 };
            if y > rect.top() && y - 14.0 < rect.bottom() {
                winui::text_fit(&p, x, y, &from, c.text, right - buttons_w - 8.0);
            }
            let ink = match v.stage {
                Stage::Stalled(_) | Stage::Mismatch => c.error_strong,
                _ => c.text,
            };
            line(&p, x, y + LINE, &crate::phones::headline(v), ink);
            line(&p, x, y + LINE * 2.0, &crate::phones::details(v), c.muted);
            let bar_y = y + LINE * 2.0 + 6.0;
            if v.stage != Stage::Saved && bar_y > rect.top() && bar_y + 4.0 < rect.bottom() {
                let fraction = match v.stage {
                    Stage::Waiting if v.have == 0 => None,
                    _ if v.size == 0 => Some(1.0),
                    _ => Some(v.have as f32 / v.size as f32),
                };
                winui::progress_bar(
                    &p,
                    Rect::from_min_size(pos2(x, bar_y), vec2((right - x).min(520.0), 4.0)),
                    fraction,
                    ui.input(|i| i.time),
                );
            }
            let mut h = LINE * 3.0 + 4.0;
            if let Some(why) = crate::phones::stalled_why(v)
                && y + h > rect.top()
                && y + h < rect.bottom()
            {
                let n = winui::paragraph(
                    &p,
                    x,
                    y + h + 4.0,
                    &why,
                    c.muted,
                    right.min(x + 640.0),
                    16.0,
                );
                h += 16.0 * n as f32 + 6.0;
            }
            if visible(y, 21.0) {
                let mut bx = right;
                let mut button = |ui: &mut Ui, label: &str, wid: f32| {
                    bx -= wid;
                    let rc = Rect::from_min_size(pos2(bx, y - 14.0), vec2(wid, 21.0));
                    bx -= 6.0;
                    winui::button_light(ui, winui::rect(rc), label, ButtonKind::Normal, false)
                        .clicked()
                };
                if v.stage == Stage::Saved {
                    // i18n: the Phones view: button: send this file back to the phone it came from (or to another, after it changed)
                    if button(ui, "Send back", 84.0) {
                        acts.push(Act::SendBack(v.device.clone(), v.dest.clone()));
                    }
                    // i18n: the Phones view: button: show the file selected in its folder
                    if button(ui, "Show in folder", 104.0) {
                        acts.push(Act::Show(v.dest.clone()));
                    }
                    // i18n: the Phones view: button: open the file
                    if button(ui, "Open", 80.0) {
                        acts.push(Act::Open(v.dest.clone()));
                    }
                } else if button(ui, "Cancel", 80.0) {
                    acts.push(Act::CancelUpload(v.id.clone()));
                }
            }
            y += h + 10.0;
        }

        // Going out.
        y += 8.0;
        // i18n: the Phones view's heading: files and links sent to the phones and how each is going
        bold(&p, y, crate::i18n::t("Sent to the phones"));
        y += LINE + 4.0;
        if sends.is_empty() {
            line(
                &p,
                x,
                y,
                // i18n: the Phones view: nothing was sent to a phone (how to: a download's right-click, Send to, or Send files... above)
                crate::i18n::t(
                    "Nothing yet: right-click a download, Send to, or Send files... above.",
                ),
                c.muted,
            );
            y += LINE;
        }
        for s in sends.iter().take(MOST) {
            let who = devices
                .iter()
                .find(|d| d.id == s.device)
                .map(|d| d.name.clone())
                .or_else(|| (s.device == SAMPLE_PHONE).then(|| SAMPLE_PHONE.to_owned()))
                .unwrap_or_default();
            let name = match &s.folder {
                Some(f) => format!("{f}/{}", s.name),
                None => s.name.clone(),
            };
            let row = format!(
                "{} \u{2192} {}: {}",
                crate::i18n::isolate(&name),
                crate::i18n::isolate(&who),
                crate::phones::send_stage(&s.going, &who)
            );
            if y > rect.top() && y - 14.0 < rect.bottom() {
                winui::text_fit(&p, x, y, &row, c.text, right - 180.0);
            }
            // How far it went, under its line: the bar glides to each new step.
            if let mdm_remote::sent::Going::Sending(done, size) = s.going
                && y + 8.0 > rect.top()
                && y + 8.0 < rect.bottom()
            {
                let f = crate::loading::glide(
                    ui,
                    egui::Id::unique(("phone-send", &s.id)),
                    done as f32 / size.max(1) as f32,
                );
                winui::progress_bar(
                    &p,
                    Rect::from_min_size(
                        pos2(x, y + 5.0),
                        vec2((right - 180.0 - x).clamp(0.0, 520.0), 3.0),
                    ),
                    Some(f),
                    0.0,
                );
            }
            if visible(y, 21.0) {
                let done = s.going == mdm_remote::sent::Going::Received;
                let again = Rect::from_min_size(pos2(right - 170.0, y - 14.0), vec2(90.0, 21.0));
                // i18n: the Phones view: button: send this again (it failed on the phone, or ran out)
                if winui::button_light(
                    ui,
                    winui::rect(again),
                    "Send again",
                    ButtonKind::Normal,
                    false,
                )
                .clicked()
                {
                    acts.push(Act::SendAgain(s.id.clone()));
                }
                if !done {
                    let cancel =
                        Rect::from_min_size(pos2(right - 74.0, y - 14.0), vec2(74.0, 21.0));
                    // i18n: the Phones view: button: stop sending this to that phone
                    if winui::button_light(
                        ui,
                        winui::rect(cancel),
                        "Cancel",
                        ButtonKind::Normal,
                        false,
                    )
                    .clicked()
                    {
                        acts.push(Act::CancelSend(s.id.clone(), s.device.clone()));
                    }
                }
            }
            y += LINE + 10.0;
        }

        // What the phones sent.
        y += 8.0;
        // i18n: the Phones view's heading: every file the phones sent this computer, newest first
        bold(&p, y, crate::i18n::t("What the phones sent"));
        y += LINE + 4.0;
        if history.is_empty() {
            line(
                &p,
                x,
                y,
                // i18n: the Phones view: no file came from a phone yet
                crate::i18n::t("No file came from a phone yet."),
                c.muted,
            );
            y += LINE;
        }
        for (k, h) in history.iter().enumerate().take(200) {
            let when = crate::phones::seen_text(h.at as i64);
            let mut facts = vec![
                crate::i18n::isolate(&h.device_name),
                crate::model::size(h.size),
                when,
            ];
            if let Some(v) = h.via.as_deref().and_then(mdm_remote::receiving::Via::parse) {
                facts.push(crate::phones::via_text(v).to_owned());
            }
            let name = match &h.folder {
                Some(f) => format!("{f}/{}", h.name),
                None => h.name.clone(),
            };
            let gone = !h.path.exists();
            let row = format!(
                "{} \u{2014} {}",
                crate::i18n::isolate(&name),
                facts.join(" \u{b7} ")
            );
            if y > rect.top() && y - 14.0 < rect.bottom() {
                let ink = if gone { c.muted } else { c.text };
                let (rc, cut) = winui::text_fit(&p, x, y, &row, ink, right - 380.0);
                if cut {
                    winui::full_on_hover(ui, rc, ("phones-sent", k), &row);
                }
            }
            if visible(y, 21.0) {
                let mut bx = right;
                let mut button = |ui: &mut Ui, label: &str, wid: f32, on: bool| {
                    bx -= wid;
                    let rc = Rect::from_min_size(pos2(bx, y - 14.0), vec2(wid, 21.0));
                    bx -= 6.0;
                    // A file gone from the disk: only Forget.
                    let kind = if on {
                        ButtonKind::Normal
                    } else {
                        ButtonKind::Disabled
                    };
                    winui::button_light(ui, winui::rect(rc), label, kind, false).clicked()
                };
                // i18n: the Phones view: button: forget this file in the list of what the phones sent (the file stays on the disk)
                if button(ui, "Forget", 70.0, true) {
                    acts.push(Act::Forget(h.path.clone(), h.at));
                }
                if button(ui, "Send back", 84.0, !gone) {
                    acts.push(Act::SendBack(h.device.clone(), h.path.clone()));
                }
                if button(ui, "Show in folder", 104.0, !gone) {
                    acts.push(Act::Show(h.path.clone()));
                }
                if button(ui, "Open", 80.0, !gone) {
                    acts.push(Act::Open(h.path.clone()));
                }
            }
            y += LINE + 10.0;
        }
        // Never scrolled past its end.
        let content = y + self.phones.view.scroll - rect.top();
        let most = (content - rect.height() + PAD).max(0.0);
        self.phones.view.scroll = self.phones.view.scroll.min(most);
        acts
    }
}
