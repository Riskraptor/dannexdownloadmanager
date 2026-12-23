//! The post's window in the middle: the status line (looking, what was found, why nothing was),
//! the checklist of its items, and the buttons under it.

use egui::{Pos2, Ui, pos2};
use mdm_tools::post::{How, Kind, Post};

use super::PostDialog;
use crate::winui::{self, ButtonKind, r};

/// Where the checklist is, and its rows' height.
pub(super) const LIST_Y: f32 = 96.0;
pub(super) const LIST_H: f32 = 150.0;
const ROW_H: f32 = 18.0;
/// The row of buttons under the checklist.
pub(super) const BUTTONS_Y: f32 = 254.0;
/// An item's row while the post is looked up: its check box, its file's icon, its name, its
/// size.
const POST_BONES: [crate::loading::Col; 4] = [
    crate::loading::Col::icon(6.0, 12.0),
    crate::loading::Col::icon(23.0, 15.0),
    crate::loading::Col::text(23.0 + crate::fileicons::INDENT, 220.0),
    crate::loading::Col::end(6.0, 52.0),
];

impl PostDialog {
    /// Looking (a spinner), what the post holds, or why nothing can be downloaded.
    pub(super) fn status(&self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let line_y = o.y + 70.0;
        let (msg, color, x) = if let Some(l) = &self.looking {
            if l.getting_ready() {
                crate::loading::spinner(ui, pos2(winui::mx(o.x + 18.0), line_y - 4.0), 6.0);
                (
                    // i18n: in Download a post, while DDM gets the helper it reads posts' photos with (generic, as the status strip says it)
                    crate::i18n::t("Getting ready...").to_owned(),
                    winui::TEXT(),
                    31.0,
                )
            } else {
                // The checklist's rows stand in the list meanwhile (`checklist`): no ring here.
                // i18n: in Download a post, while DDM looks for every photo and video in the post
                let msg = crate::i18n::t("Looking for the post's photos and videos...");
                (msg.to_owned(), winui::TEXT(), 11.0)
            }
        } else if let Some(post) = self.post.as_ref().filter(|p| !p.items.is_empty()) {
            let msg = crate::i18n::fmt(
                // i18n: in Download a post: the post's name ("NASA - Webb's new picture"), then what it holds ("3 photos, 1 video")
                crate::i18n::t("{post}: {what}"),
                &[
                    ("post", &crate::i18n::isolate(&post.name())),
                    ("what", &summary(post)),
                ],
            );
            (msg, winui::TEXT(), 11.0)
        } else if let Some(post) = &self.post {
            // Why, in the list's place (`why_nothing`).
            let msg = if post.sign_in {
                // i18n: in Download a post: the site shows this post only to people signed in (what to do is said below)
                crate::i18n::t("This post needs signing in")
            } else {
                // i18n: in Download a post: neither a photo nor a video can be downloaded from it (why is said below)
                crate::i18n::t("Nothing to download in this post")
            };
            (msg.to_owned(), winui::ERROR(), 11.0)
        } else {
            return;
        };
        let rc = winui::fit(
            ui,
            &p,
            o.x + x,
            line_y,
            &msg,
            color,
            o.x + 489.0,
            "post-status",
        );
        winui::readable(ui, rc, "post-status", &msg);
    }

    /// Why nothing can be downloaded, in the empty list's place, as many lines as it takes.
    pub(super) fn why_nothing(&self, ui: &mut Ui, o: Pos2) {
        if self.looking.is_some() || self.post.as_ref().is_none_or(|p| !p.items.is_empty()) {
            return;
        }
        let msg = if self.no_helpers {
            // i18n: in Download a post, before DDM has its helper programs (it gets them by itself, in the background)
            crate::i18n::t("DDM is getting ready to read posts. Try again in a moment.")
        } else if self.post.as_ref().is_some_and(|p| p.sign_in) {
            // i18n: in Download a post: the site shows this post only to people signed in; "Options → Sites Logins → Cookies for video sites" names the setting, "Try again" the button under it
            crate::i18n::t(
                "The site shows this post only to people signed in. Sign in to it in your browser, choose that browser in Options → Sites Logins → Cookies for video sites, then click Try again.",
            )
        } else {
            // i18n: in Download a post: neither a photo nor a video was found at its address
            crate::i18n::t(
                "DDM found no photo or video at this address. The post may have been deleted, or be private.",
            )
        };
        let p = ui.painter().clone();
        winui::paragraph(
            &p,
            o.x + 21.0,
            o.y + LIST_Y + 22.0,
            msg,
            winui::TEXT(),
            o.x + 479.0,
            17.0,
        );
        winui::readable(
            ui,
            r(o, 11.0, LIST_Y, 478.0, LIST_H),
            "post-why-nothing",
            msg,
        );
    }

    /// The post's items, each ticked at first: only the rows in view are drawn.
    pub(super) fn checklist(&mut self, ui: &mut Ui, o: Pos2) {
        let Some(post) = &self.post else {
            // The empty list's frame, while looking; the rows to come in it as bones (item 27):
            // a check box, the file's icon, its name, its size.
            let list = r(o, 11.0, LIST_Y, 478.0, LIST_H);
            winui::row_list(
                ui,
                "post-rows",
                list,
                0,
                ROW_H,
                &mut self.rows,
                |_, _, _, _, _| {},
            );
            let looking = self.looking.as_ref().is_some_and(|l| !l.getting_ready());
            if let Some(alpha) =
                crate::loading::shown(ui, egui::Id::unique("post-looking"), looking)
            {
                let inner = list.shrink(1.0);
                let area =
                    egui::Rect::from_min_max(pos2(inner.left(), inner.top() + 1.0), inner.max);
                crate::loading::rows(
                    ui,
                    &ui.painter().clone(),
                    area,
                    ROW_H,
                    &POST_BONES,
                    winui::FIELD(),
                    alpha,
                );
            }
            return;
        };
        // i18n: what a screen reader calls the list of a post's photos and videos
        self.rows.name = crate::i18n::t("Photos and videos");
        let checked = &self.checked;
        let ext = self.quality().ext;
        let mut toggle = None;
        let ev = winui::row_list(
            ui,
            "post-rows",
            r(o, 11.0, LIST_Y, 478.0, LIST_H),
            post.items.len(),
            ROW_H,
            &mut self.rows,
            |ui, clip, i, row, look| {
                let item = &post.items[i];
                let mut name = post.file_name(i);
                if item.how == How::Video {
                    name = format!("{}.{ext}", name.rsplit_once('.').map_or(&*name, |(s, _)| s));
                }
                let right = row_note(item);
                look.name = format!("{name}, {right}");
                let glyph = pos2(row.left() + 5.0, row.top() + 2.0);
                let mut on = checked[i];
                if winui::row_check(ui, clip, glyph, &mut on, &name, ("post-row", i)) {
                    toggle = Some(i);
                }
                let kind = crate::fileicons::Kind::File(&name);
                crate::fileicons::paint_at(ui, clip, kind, pos2(glyph.x + 18.0, row.top()), 16.0);
                let right_w = winui::text_width(clip, &right);
                winui::fit(
                    ui,
                    clip,
                    glyph.x + 18.0 + crate::fileicons::INDENT,
                    row.top() + 13.0,
                    &crate::i18n::isolate(&name),
                    look.ink,
                    row.right() - 10.0 - right_w - 10.0,
                    ("post-name", i),
                );
                winui::text_right(clip, row.right() - 6.0, row.top() + 13.0, &right, look.ink);
            },
        );
        if let Some(i) = ev.space.or(ev.double_clicked) {
            toggle = Some(i);
        }
        if let Some(i) = toggle {
            self.checked[i] = !self.checked[i];
            self.chosen = self.checked.iter().filter(|c| **c).count();
        }
    }

    /// Select all, Select none (or Try again when nothing was found), and how many are chosen.
    /// True when Try again was clicked.
    pub(super) fn list_buttons(&mut self, ui: &mut Ui, o: Pos2) -> bool {
        let p = ui.painter().clone();
        let n = self.post.as_ref().map_or(0, |p| p.items.len());
        if self.looking.is_none() && self.post.is_some() && n == 0 {
            // i18n: button in Download a post: look the post up again (after signing in, say)
            let again = crate::i18n::mark("Try again");
            let at = winui::buttons_from_left(&p, 11.0, 8.0, &[(again, 90.0)], 200.0)[0];
            return winui::button(
                ui,
                r(o, at.0, BUTTONS_Y, at.1, 21.0),
                again,
                ButtonKind::Normal,
                false,
                None,
            )
            .clicked();
        }
        let [all_at, none_at] = winui::buttons_from_left(
            &p,
            11.0,
            8.0,
            &[("Select all", 90.0), ("Select none", 90.0)],
            200.0,
        )[..] else {
            unreachable!("two buttons")
        };
        let kind = if n == 0 {
            ButtonKind::Disabled
        } else {
            ButtonKind::Normal
        };
        let all = winui::button(
            ui,
            r(o, all_at.0, BUTTONS_Y, all_at.1, 21.0),
            "Select all",
            kind,
            false,
            None,
        )
        .clicked();
        let none = winui::button(
            ui,
            r(o, none_at.0, BUTTONS_Y, none_at.1, 21.0),
            "Select none",
            kind,
            false,
            None,
        )
        .clicked();
        if n > 0 && (all || none) {
            self.checked.iter_mut().for_each(|c| *c = all);
            self.chosen = if all { n } else { 0 };
        }
        if n > 0 {
            let chosen = crate::i18n::fmt(
                // i18n: in Download a post: how many of its photos and videos are ticked, of how many
                crate::i18n::t("{n} of {total} chosen"),
                &[
                    ("n", &crate::i18n::integer(self.chosen as u64)),
                    ("total", &crate::i18n::integer(n as u64)),
                ],
            );
            winui::text_right(
                &p,
                o.x + 489.0,
                o.y + BUTTONS_Y + 14.0,
                &chosen,
                winui::MUTED(),
            );
        }
        false
    }
}

/// What a post holds, as people say it: "3 photos, 1 video, 1 sound".
pub(super) fn summary(post: &Post) -> String {
    let count = |k: Kind| post.items.iter().filter(|i| i.kind == k).count() as u64;
    let (photos, videos, sounds) = (count(Kind::Photo), count(Kind::Video), count(Kind::Audio));
    let mut parts = Vec::new();
    if photos > 0 {
        // i18n: in Download a post: how many photos it holds
        let t = crate::i18n::tn(photos, "{n} photo", "{n} photos");
        parts.push(crate::i18n::fmt(
            &t,
            &[("n", &crate::i18n::integer(photos))],
        ));
    }
    if videos > 0 {
        // i18n: in Download a post: how many videos it holds
        let t = crate::i18n::tn(videos, "{n} video", "{n} videos");
        parts.push(crate::i18n::fmt(
            &t,
            &[("n", &crate::i18n::integer(videos))],
        ));
    }
    if sounds > 0 {
        // i18n: in Download a post: how many sounds it holds (a TikTok photo slideshow's music)
        let t = crate::i18n::tn(sounds, "{n} sound", "{n} sounds");
        parts.push(crate::i18n::fmt(
            &t,
            &[("n", &crate::i18n::integer(sounds))],
        ));
    }
    // i18n: between the counts of a post's photos, videos and sounds ("3 photos, 1 video")
    parts.join(crate::i18n::t(", "))
}

/// An item's kind, and its size or length when the site says ("Photo, 1.2 MB", "Video, 0:31").
fn row_note(item: &mdm_tools::post::Item) -> String {
    let kind = match item.kind {
        // i18n: in Download a post's list: the item is a photo
        Kind::Photo => crate::i18n::t("Photo"),
        // i18n: in Download a post's list: the item is a video
        Kind::Video => crate::i18n::t("Video"),
        // i18n: in Download a post's list: the item is a sound (a slideshow's music)
        Kind::Audio => crate::i18n::t("Sound"),
    };
    let more = match (item.size, item.duration) {
        (Some(s), _) if item.approx => format!("~{}", crate::model::size(s)),
        (Some(s), _) => crate::model::size(s),
        (None, Some(d)) => mdm_tools::playlist::clock(d),
        (None, None) => String::new(),
    };
    if more.is_empty() {
        kind.to_owned()
    } else {
        // i18n: in Download a post's list: an item's kind, then its size or its length ("Photo, 1.2 MB")
        crate::i18n::fmt(
            crate::i18n::t("{kind}, {size}"),
            &[("kind", kind), ("size", &more)],
        )
    }
}
