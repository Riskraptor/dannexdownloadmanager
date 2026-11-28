//! A theme's icon set (#45): files named by what DDM needs them for (`tb-add-url`, `cat-music`,
//! `ft-pdf`…, the list in [`NEEDS`]), at 16 pixels and at 24 (drawn at 24 and up), pictures at
//! 32 and 48 too (a screen at 150 % to 300 %, [`SIZES`]). A theme that
//! has a set draws its icons where the classic look draws its own (the toolbar's outlines, the
//! categories' Silk icons, the file types' system icons); a need the set lacks keeps the classic
//! icon.
//!
//! Each file is an SVG drawing or a PNG picture, and says by its name how it is inked:
//! `<need>.png` and `<need>.svg` keep their colours, `<need>-symbolic.svg` and
//! `<need>-symbolic.png` are one colour (as the freedesktop icon themes name theirs): their
//! greys are drawn in the theme's text colour (greyed when disabled), their colours kept, as
//! GNOME and KDE recolour theirs. A set of SVGs all one colour says so once (`icon-mono = true`).
//!
//! Built-in sets are carried in the program (`assets/themes/<set>/icons/{16,24,32,48}/`). A theme file
//! in a folder of its own (`themes/<id>/theme.toml`) can bring one beside it
//! (`themes/<id>/icons/16/…`), read when the theme is chosen.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

use egui::{Color32, ImageSource};

mod recolour;
mod sets;
#[cfg(test)]
mod tests;

use self::recolour::*;
pub use self::sets::*;

/// Every icon DDM can take from a theme, with what it stands for (the Themes help page lists
/// them).
pub const NEEDS: &[(&str, &str)] = &[
    ("tb-add-url", "Toolbar: Add URL"),
    ("tb-add-torrent", "Toolbar: Add torrent"),
    ("tb-resume", "Toolbar: Resume"),
    ("tb-stop", "Toolbar: Stop"),
    ("tb-stop-all", "Toolbar: Stop all"),
    ("tb-delete", "Toolbar: Delete"),
    ("tb-delete-completed", "Toolbar: Delete completed"),
    ("tb-options", "Toolbar: Options"),
    ("tb-scheduler", "Toolbar: Scheduler"),
    ("tb-start-queue", "Toolbar: Start queue"),
    ("tb-stop-queue", "Toolbar: Stop queue"),
    ("cat-all", "Categories: All downloads"),
    ("cat-compressed", "Categories: Compressed"),
    ("cat-documents", "Categories: Documents (and General)"),
    ("cat-music", "Categories: Music"),
    ("cat-programs", "Categories: Programs"),
    ("cat-video", "Categories: Video"),
    ("cat-torrents", "Categories: Torrents"),
    ("cat-unfinished", "Categories: Unfinished"),
    ("cat-finished", "Categories: Finished"),
    ("cat-queues", "Categories: Queues"),
    (
        "cat-folder",
        "A folder (a category of your own, a torrent's folder)",
    ),
    ("cat-folder-open", "An open folder"),
    (
        "misc-emblem-ok",
        "The check badge (Finished, a synchronized queue)",
    ),
    ("misc-up", "Scheduler: Move up"),
    ("misc-down", "Scheduler: Move down"),
    ("misc-remove", "Scheduler: Remove"),
    ("ft-generic", "A file of no known type"),
    ("ft-archive", "Archives (zip, 7z, rar…)"),
    ("ft-audio", "Sound files"),
    ("ft-video", "Video files"),
    ("ft-image", "Pictures and drawings"),
    ("ft-document", "Documents (doc, odt, epub…)"),
    ("ft-pdf", "PDF documents"),
    ("ft-spreadsheet", "Spreadsheets"),
    ("ft-presentation", "Presentations"),
    ("ft-text", "Plain text"),
    ("ft-code", "Web pages and scripts"),
    ("ft-executable", "Programs and installers"),
    ("ft-disk-image", "Disk images (iso, dmg…)"),
    ("ft-font", "Fonts"),
    ("ft-torrent", "Torrent files"),
    ("st-complete", "Status: complete"),
    ("st-downloading", "Status: downloading"),
    ("st-paused", "Status: paused"),
    ("st-queued", "Status: queued"),
    ("st-error", "Status: failed"),
    ("st-seeding", "Status: seeding"),
    ("ui-minimize", "Title bar: Minimize"),
    ("ui-maximize", "Title bar: Maximize"),
    ("ui-restore", "Title bar: Restore"),
    ("ui-close", "Title bar: Close"),
    ("ui-to-tray", "Title bar: Hide to the notification area"),
];

/// How an icon's picture takes the ink: its own colours, the ink written into a one-colour
/// drawing, or a one-colour picture (made white) tinted with it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Paint {
    Colour,
    Inked,
    Tinted,
}

/// The ink a one-colour icon is drawn in: the text colour, greyed when disabled.
pub fn ink(enabled: bool) -> Color32 {
    let c = crate::theme::colors();
    if enabled { c.text } else { c.icon_disabled }
}

/// The active theme's icon for `need` at about `px` pixels on screen, a one-colour icon in
/// `ink`, and the tint to draw it with (the ink's opacity; a coloured icon its own colours,
/// faded when not `enabled`). None when the theme has no set, or its set lacks this need. Made
/// once per set, need, size and ink, then reused: drawing it each frame allocates nothing.
pub fn source(
    need: &str,
    px: f32,
    ink: Color32,
    enabled: bool,
) -> Option<(ImageSource<'static>, Color32)> {
    use std::cell::RefCell;
    type Key = (Cow<'static, str>, String, u32, [u8; 3]);
    thread_local! {
        static MADE: RefCell<HashMap<Key, Option<(ImageSource<'static>, Paint)>>> = RefCell::default();
    }
    let name = crate::theme::current().icon_set.clone()?;
    let [r, g, b, a] = ink.to_srgba_unmultiplied();
    let (src, paint) = MADE.with(|made| {
        made.borrow_mut()
            .entry((name.clone(), need.to_owned(), px.round() as u32, [r, g, b]))
            .or_insert_with(|| {
                let set = set(&name)?;
                let (size, file) = set.file(need, px)?;
                let ext = if file.png { "png" } else { "svg" };
                let (ink_name, bytes) = if file.mono && file.png {
                    // White, tinted with the ink when drawn.
                    ("white".to_owned(), file.bytes)
                } else if file.mono {
                    let hex = format!("#{r:02x}{g:02x}{b:02x}");
                    let bytes = inked(&file.bytes, &hex);
                    (hex[1..].to_owned(), bytes)
                } else {
                    ("color".to_owned(), file.bytes)
                };
                // Kept for the program's life, as its texture is.
                let uri: &'static str = Box::leak(
                    format!("bytes://mdm/icon-set/{name}/{size}/{ink_name}/{need}.{ext}")
                        .into_boxed_str(),
                );
                let paint = match (file.mono, file.png) {
                    (true, true) => Paint::Tinted,
                    (true, false) => Paint::Inked,
                    _ => Paint::Colour,
                };
                Some((
                    ImageSource::Bytes {
                        uri: uri.into(),
                        bytes: egui::load::Bytes::Shared(bytes),
                    },
                    paint,
                ))
            })
            .clone()
    })?;
    let tint = match (paint, enabled) {
        (Paint::Tinted, _) => ink,
        (Paint::Inked, _) => Color32::WHITE.gamma_multiply(f32::from(a) / 255.0),
        (Paint::Colour, true) => Color32::WHITE,
        (Paint::Colour, false) => Color32::WHITE.gamma_multiply(0.45),
    };
    Some((src, tint))
}

/// Paints the active theme's icon for `need` into `rc` (enabled or greyed); false when the theme
/// has none for it (the caller draws the classic icon).
pub fn paint(
    ui: &egui::Ui,
    painter: &egui::Painter,
    need: &str,
    rc: egui::Rect,
    enabled: bool,
) -> bool {
    let px = rc.width() * ui.ctx().pixels_per_point();
    let Some((src, tint)) = source(need, px, ink(enabled), enabled) else {
        return false;
    };
    let img = egui::Image::new(src);
    if let Ok(egui::load::TexturePoll::Ready { texture }) = img.load_for_size(ui.ctx(), rc.size()) {
        painter.image(
            texture.id,
            rc,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            tint,
        );
    }
    true
}

/// A file type's need, from the classic fallback icon's kind (fileicons.rs).
pub fn file_need(tango: &str, ext: Option<&str>) -> &'static str {
    match ext {
        Some("torrent") => return "ft-torrent",
        Some("pdf") => return "ft-pdf",
        _ => {}
    }
    match tango {
        "folder" => "cat-folder",
        "folder-open" => "cat-folder-open",
        "video-x-generic" => "ft-video",
        "audio-x-generic" => "ft-audio",
        "image-x-generic" | "x-office-drawing" | "x-office-drawing-template" => "ft-image",
        "package-x-generic" => "ft-archive",
        "application-x-executable" => "ft-executable",
        "media-optical" => "ft-disk-image",
        "x-office-document" | "x-office-document-template" => "ft-document",
        "x-office-spreadsheet" | "x-office-spreadsheet-template" => "ft-spreadsheet",
        "x-office-presentation" | "x-office-presentation-template" => "ft-presentation",
        "text-html" | "text-x-script" => "ft-code",
        "font-x-generic" => "ft-font",
        "text-x-generic" => "ft-text",
        _ => "ft-generic",
    }
}
