//! The Phones view's sections, top to bottom: the paired phones (a card: each phone, here or
//! away since when, and Send files... / Send a folder... to the one chosen), the questions about
//! very large files, what is coming from the phones, what was sent to them, and what they sent.

use egui::{Rect, pos2, vec2};
use mdm_remote::receiving::Stage;
use mdm_remote::sent::Going;

use crate::chrome::IconKey;
use crate::winui::{self, ButtonKind};

use super::layout::{BTN_H, Btn, Facts, Page, ROW_H, icon_of};
use super::{Act, Data};

/// The most rows of the parts that move, and of what the phones sent.
const MOST: usize = 30;
const MOST_SENT: usize = 200;

/// The phone's icon, as the Categories tree draws the node.
fn phone_icon() -> IconKey {
    IconKey::Themed("cat-phones", "phone")
}

/// A file's name with the folder it came in.
fn named(folder: Option<&str>, name: &str) -> String {
    match folder {
        Some(f) => format!("{f}/{name}"),
        None => name.to_owned(),
    }
}

/// The paired phones: a card, a row each (its icon, its name, a dot and here or away since
/// when), and under them the phone to send to with Send files... and Send a folder....
pub(super) fn phones(page: &mut Page, data: &Data, to: &mut Option<String>) {
    let c = crate::theme::colors();
    page.heading(
        // i18n: the Phones view's heading: the paired phones
        crate::i18n::t("Paired phones"),
        Some(data.phones.len()),
    );
    if data.phones.is_empty() {
        if page.empty_card(
            phone_icon(),
            // i18n: the Phones view: button: opens Options → Remote's pairing window (as the Phones node's right-click command)
            "Pair a phone...",
            // i18n: the Phones view: no phone is paired yet (the card's title)
            crate::i18n::t("No phone is paired"),
            // i18n: the Phones view: how to pair a phone (once, with the phone app, which scans the code the pairing window shows)
            crate::i18n::t("Pair it once with DDM's app on the phone: it scans a code shown here."),
            "phones",
        ) {
            page.acts.push(Act::Pair);
        }
        return;
    }
    let shown: Vec<_> = data.phones.iter().take(8).collect();
    let line_h = 28.0;
    let controls_h = 44.0;
    let top = page.y + 6.0;
    let h = 10.0 + line_h * shown.len() as f32 + controls_h;
    let (left, right) = (page.cols.left, page.cols.right);
    if page.shown(top, h) {
        let card = Rect::from_min_max(pos2(left, top), pos2(right, top + h));
        page.p.rect_stroke(
            winui::rect(card),
            6.0,
            egui::Stroke::new(1.0, c.list_frame),
            egui::StrokeKind::Inside,
        );
    }
    let mut y = top + 6.0;
    for (k, d) in shown.iter().enumerate() {
        if page.shown(y, line_h) {
            page.icons
                .paint_in(page.ui, &page.p, phone_icon(), pos2(left + 14.0, y + 6.0));
            let bold = winui::tahoma_bold();
            let name = crate::i18n::isolate(&d.name);
            let room = (right - left) * 0.5;
            let shown_name = winui::ellipsize(&page.p, &bold, &name, room);
            let x = left + 40.0;
            winui::text_font(&page.p, bold.clone(), x, y + 18.0, &shown_name, c.text);
            let after = x + winui::text_width_font(&page.p, bold, &shown_name) + 14.0;
            // A dot: green while it is here, grey while away.
            let dot = winui::rect(Rect::from_center_size(
                pos2(after, y + 13.5),
                vec2(1.0, 1.0),
            ));
            let ink = if d.here { c.success } else { c.muted };
            page.p.circle_filled(dot.center(), 3.5, ink);
            let (rc, cut) = winui::text_fit(
                &page.p,
                after + 10.0,
                y + 18.0,
                &d.presence,
                c.muted,
                right - 14.0,
            );
            if cut {
                winui::full_on_hover(page.ui, rc, ("phones-presence", k), &d.presence);
            }
        }
        y += line_h;
    }
    // The phone to send to, and what to send it.
    let sep = y + 4.0;
    if page.shown(sep, 1.0) {
        let line = Rect::from_min_max(pos2(left + 1.0, sep), pos2(right - 1.0, sep + 1.0));
        page.p.rect_filled(winui::rect(line), 0.0, c.grid);
    }
    let chosen = to
        .clone()
        .filter(|t| data.phones.iter().any(|d| d.id == *t))
        .unwrap_or(data.phones[0].id.clone());
    *to = Some(chosen.clone());
    let cy = sep + (controls_h - BTN_H) / 2.0;
    if page.whole(cy, BTN_H) {
        let names: Vec<&str> = data.phones.iter().map(|d| d.name.as_str()).collect();
        let at = data.phones.iter().position(|d| d.id == chosen).unwrap_or(0);
        let mut x = left + 14.0;
        let cw = winui::combo_fit_width(&page.p, &names, 150.0, 220.0);
        if let Some(i) = winui::combo_light(
            page.ui,
            winui::rect(Rect::from_min_size(pos2(x, cy), vec2(cw, BTN_H))),
            &names,
            at,
            true,
            "phones-to",
        ) {
            *to = Some(data.phones[i].id.clone());
        }
        x += cw + 8.0;
        // A button at `x` as wide as its label: whether it was clicked, and where the next goes.
        let send = |page: &mut Page, x: f32, label: &str| {
            let w = winui::button_fit_width(&page.p, label, 100.0, 260.0);
            let rc = Rect::from_min_size(pos2(x, cy), vec2(w, BTN_H));
            let hit =
                winui::button_light(page.ui, winui::rect(rc), label, ButtonKind::Normal, false)
                    .clicked();
            (hit, x + w + 6.0)
        };
        // i18n: the Phones view: button: choose files to send to the phone chosen beside it
        let (files, x) = send(page, x, "Send files...");
        if files {
            page.acts.push(Act::Pick(chosen.clone(), false));
        }
        // i18n: the Phones view: button: choose a folder to send, as a folder, to the phone chosen beside it
        let (folder, _) = send(page, x, "Send a folder...");
        if folder {
            page.acts.push(Act::Pick(chosen, true));
        }
    }
    page.y = top + h + 4.0;
}

/// The questions about very large files (or a nearly full drive): Take it, Refuse.
pub(super) fn asks(page: &mut Page, data: &Data) {
    if data.asks.is_empty() {
        return;
    }
    let c = crate::theme::colors();
    page.y += super::layout::SECTION_GAP;
    page.heading(
        // i18n: the Phones view's heading: files a phone wants to send that DDM asks about first (very large, or a nearly full drive)
        crate::i18n::t("Take these files?"),
        Some(data.asks.len()),
    );
    for a in &data.asks {
        let top = page.y;
        page.frame(top, ROW_H, ("ask", &a.id), false);
        let (first, why) = crate::phones::ask_text(a);
        let name = named(a.folder.as_deref(), &a.name);
        page.facts(
            top,
            &Facts {
                icon: icon_of(&a.name, false),
                name: &first,
                state: &why,
                state_ink: c.warning,
                phone: &a.device_name,
                size: crate::model::size(a.size),
                time: String::new(),
                gone: false,
            },
            ("ask", &name),
        );
        match page.buttons(
            top,
            ROW_H,
            &[
                (Btn::Take, ButtonKind::Default),
                (Btn::Refuse, ButtonKind::Normal),
            ],
        ) {
            Some(Btn::Take) => page.acts.push(Act::Answer(a.id.clone(), true)),
            Some(Btn::Refuse) => page.acts.push(Act::Answer(a.id.clone(), false)),
            _ => {}
        }
        page.y += ROW_H;
        page.divider(page.y);
    }
}

/// What is coming from the phones (and was saved this run): its stage, how far, and Cancel; once
/// saved Open, Show in folder and Send back. A stalled one says why under it.
pub(super) fn coming(page: &mut Page, data: &Data) {
    let c = crate::theme::colors();
    page.y += super::layout::SECTION_GAP;
    page.heading(
        // i18n: the Phones view's heading: files coming from the phones now (and those saved today)
        crate::i18n::t("Coming from the phones"),
        Some(data.views.len()),
    );
    if data.views.is_empty() {
        page.empty_card(
            IconKey::Ext(String::new()),
            "",
            // i18n: the Phones view: nothing is coming from a phone (the card's title)
            crate::i18n::t("Nothing is coming now"),
            // i18n: the Phones view: how to send a file from the phone (DDM's phone app's Send to computer)
            crate::i18n::t(
                "On the phone, share a file to DDM, or use Send to computer in DDM's app.",
            ),
            "coming",
        );
        return;
    }
    for v in data.views.iter().take(MOST) {
        let top = page.y;
        let saved = v.stage == Stage::Saved;
        let why = crate::phones::stalled_why(v);
        // A stalled file's why under it, wrapped.
        let extra = why
            .as_ref()
            .map(|w| {
                let room = (page.cols.name_end - page.cols.name).max(120.0);
                let n = winui::wrap_lines(&page.p, w, room).len();
                16.0 * n as f32 + 6.0
            })
            .unwrap_or(0.0);
        let h = ROW_H + extra;
        if page.frame(top, h, ("coming", &v.id), saved) {
            page.acts.push(Act::Open(v.dest.clone()));
        }
        let state = if saved {
            crate::phones::headline(v)
        } else {
            format!(
                "{} \u{b7} {}",
                crate::phones::headline(v),
                crate::phones::details(v)
            )
        };
        let ink = match v.stage {
            Stage::Stalled(_) | Stage::Mismatch => c.error_strong,
            _ => c.muted,
        };
        let name = named(v.folder.as_deref(), &v.name);
        page.facts(
            top,
            &Facts {
                icon: icon_of(&v.name, false),
                name: &name,
                state: &state,
                state_ink: ink,
                phone: &v.device_name,
                size: crate::model::size(v.size),
                time: crate::phones::seen_text(v.at as i64),
                gone: false,
            },
            ("coming", &v.id),
        );
        if !saved {
            let fraction = match v.stage {
                Stage::Waiting if v.have == 0 => None,
                _ if v.size == 0 => Some(1.0),
                _ => Some(v.have as f32 / v.size as f32),
            };
            page.bar(top, fraction);
        }
        if let Some(why) = &why
            && page.shown(top + ROW_H, extra)
        {
            winui::paragraph(
                &page.p,
                page.cols.name,
                top + ROW_H + 10.0,
                why,
                c.muted,
                page.cols.name_end,
                16.0,
            );
        }
        if saved {
            let row = [
                (Btn::Open, ButtonKind::Normal),
                (Btn::Show, ButtonKind::Normal),
                (Btn::SendBack, ButtonKind::Normal),
            ];
            match page.buttons(top, ROW_H, &row) {
                Some(Btn::Open) => page.acts.push(Act::Open(v.dest.clone())),
                Some(Btn::Show) => page.acts.push(Act::Show(v.dest.clone())),
                Some(Btn::SendBack) => page
                    .acts
                    .push(Act::SendBack(v.device.clone(), v.dest.clone())),
                _ => {}
            }
        } else if page.buttons(top, ROW_H, &[(Btn::Cancel, ButtonKind::Normal)])
            == Some(Btn::Cancel)
        {
            page.acts.push(Act::CancelUpload(v.id.clone()));
        }
        page.y += h;
        page.divider(page.y);
    }
}

/// What was sent to the phones and how each is going (its bar gliding to each new step): Send
/// again, and Cancel until the phone saved it.
pub(super) fn going(page: &mut Page, data: &Data) {
    let c = crate::theme::colors();
    page.y += super::layout::SECTION_GAP;
    page.heading(
        // i18n: the Phones view's heading: files and links sent to the phones and how each is going
        crate::i18n::t("Sent to the phones"),
        Some(data.sends.len()),
    );
    if data.sends.is_empty() {
        page.empty_card(
            phone_icon(),
            "",
            // i18n: the Phones view: nothing was sent to a phone (the card's title)
            crate::i18n::t("Nothing sent to a phone yet"),
            // i18n: the Phones view: how to send to a phone (a download's right-click, Send to, or Send files... above)
            crate::i18n::t(
                "Right-click a download and choose Send to, or use Send files... above.",
            ),
            "going",
        );
        return;
    }
    for s in data.sends.iter().take(MOST) {
        let top = page.y;
        page.frame(top, ROW_H, ("going", &s.id), false);
        let who = data.phone_name(&s.device);
        let state = crate::phones::send_stage(&s.going, &who);
        let ink = match s.going {
            Going::Received => c.success,
            _ => c.muted,
        };
        let name = named(s.folder.as_deref(), &s.name);
        page.facts(
            top,
            &Facts {
                icon: icon_of(&s.name, s.link),
                name: &name,
                state: &state,
                state_ink: ink,
                phone: &who,
                size: if s.link {
                    String::new()
                } else {
                    crate::model::size(s.size)
                },
                time: crate::phones::seen_text(s.at as i64),
                gone: false,
            },
            ("going", &s.id),
        );
        if let Going::Sending(done, size) = s.going {
            let f = crate::loading::glide(
                page.ui,
                egui::Id::unique(("phone-send", &s.id)),
                done as f32 / size.max(1) as f32,
            );
            page.bar(top, Some(f));
        }
        let mut row = vec![(Btn::SendAgain, ButtonKind::Normal)];
        if s.going != Going::Received {
            row.push((Btn::Cancel, ButtonKind::Normal));
        }
        match page.buttons(top, ROW_H, &row) {
            Some(Btn::SendAgain) => page.acts.push(Act::SendAgain(s.id.clone())),
            Some(Btn::Cancel) => page
                .acts
                .push(Act::CancelSend(s.id.clone(), s.device.clone())),
            _ => {}
        }
        page.y += ROW_H;
        page.divider(page.y);
    }
}

/// Every file the phones sent, newest first: Open, Show in folder, Send back, and Forget (a file
/// gone from the disk: only Forget).
pub(super) fn sent(page: &mut Page, data: &Data) {
    let c = crate::theme::colors();
    page.y += super::layout::SECTION_GAP;
    page.heading(
        // i18n: the Phones view's heading: every file the phones sent this computer, newest first
        crate::i18n::t("What the phones sent"),
        Some(data.history.len()),
    );
    if data.history.is_empty() {
        page.empty_card(
            IconKey::Ext(String::new()),
            "",
            // i18n: the Phones view: no file came from a phone yet
            crate::i18n::t("No file came from a phone yet."),
            // i18n: the Phones view: what the list of what the phones sent will hold
            crate::i18n::t("Every file a phone sends is kept here, newest first."),
            "sent",
        );
        return;
    }
    for (k, h) in data.history.iter().enumerate().take(MOST_SENT) {
        let top = page.y;
        // Only drawn rows look at the disk.
        if !page.shown(top, ROW_H) {
            page.y += ROW_H;
            continue;
        }
        let gone = !(data.on_disk)(&h.path);
        if page.frame(top, ROW_H, ("sent", k), !gone) {
            page.acts.push(Act::Open(h.path.clone()));
        }
        let mut state = crate::i18n::fmt(
            // i18n: the Phones view: where a file a phone sent was saved; {folder} = the name of the folder it is in
            crate::i18n::t("Saved in {folder}"),
            &[(
                "folder",
                &crate::i18n::isolate(&crate::phones::folder_name(&h.path)),
            )],
        );
        if gone {
            // i18n: the Phones view: a file the phones sent is no longer on the disk (deleted or moved)
            state = crate::i18n::t("No longer on the disk").to_owned();
        } else if let Some(v) = h.via.as_deref().and_then(mdm_remote::receiving::Via::parse) {
            state = format!("{state} \u{b7} {}", crate::phones::via_text(v));
        }
        let name = named(h.folder.as_deref(), &h.name);
        page.facts(
            top,
            &Facts {
                icon: icon_of(&h.name, false),
                name: &name,
                state: &state,
                state_ink: c.muted,
                phone: &h.device_name,
                size: crate::model::size(h.size),
                time: crate::phones::seen_text(h.at as i64),
                gone,
            },
            ("sent", k),
        );
        let kind = if gone {
            ButtonKind::Disabled
        } else {
            ButtonKind::Normal
        };
        let row = [(Btn::Open, kind), (Btn::Show, kind), (Btn::SendBack, kind)];
        match page.buttons(top, ROW_H, &row) {
            Some(Btn::Open) => page.acts.push(Act::Open(h.path.clone())),
            Some(Btn::Show) => page.acts.push(Act::Show(h.path.clone())),
            Some(Btn::SendBack) => page
                .acts
                .push(Act::SendBack(h.device.clone(), h.path.clone())),
            _ => {}
        }
        if page.forget(top, ROW_H, ("sent", k)) {
            page.acts.push(Act::Forget(h.path.clone(), h.at));
        }
        page.y += ROW_H;
        page.divider(page.y);
    }
}
