//! The icon sets: the built-in ones carried in the program and a theme folder's own, each file
//! found by its need and size and read once.

use super::*;

/// One icon file of a set: its bytes, whether it is a picture (PNG) rather than a drawing (SVG),
/// and whether it is drawn in one colour (white, tinted with the theme's text colour).
#[derive(Clone)]
pub(super) struct File {
    pub(super) bytes: Arc<[u8]>,
    pub(super) png: bool,
    pub(super) mono: bool,
}

/// The sizes a set's icons are drawn at, in pixels: 16 and 24 (drawn at 24 and up), and for
/// pictures, which don't scale cleanly, 32 and 48 (a screen at 150 % to 300 %).
pub const SIZES: [u32; 4] = [16, 24, 32, 48];

/// One set: each need's icon at the sizes it has ([`SIZES`]).
#[derive(Default)]
pub struct Set {
    pub(super) files: HashMap<(String, u32), File>,
}

impl Set {
    #[cfg(test)]
    pub(super) fn has(&self, need: &str) -> bool {
        SIZES
            .iter()
            .any(|s| self.files.contains_key(&(need.to_owned(), *s)))
    }

    /// The file for `px` (the screen's pixels): the smallest drawn for at least that size, else
    /// the largest. A picture is drawn at most a pixel larger than its size (16 up to 17 pixels,
    /// 32 up to 34): larger, the next size is sharper. A drawing scales cleanly, a quarter up (16
    /// up to 20 pixels; 24 above, where it is the largest).
    pub(super) fn file(&self, need: &str, px: f32) -> Option<(u32, File)> {
        let have = SIZES
            .iter()
            .filter_map(|&s| self.files.get(&(need.to_owned(), s)).map(|f| (s, f)));
        let mut largest = None;
        for (s, f) in have {
            let stretch = if f.png { 1.0625 } else { 1.25 };
            if px <= s as f32 * stretch {
                return Some((s, f.clone()));
            }
            largest = Some((s, f.clone()));
        }
        largest
    }

    /// A set from its files: each `(size, file name, bytes)`, the file named after its need
    /// (`<need>.svg`, `<need>.png`, `<need>-symbolic.svg` or `<need>-symbolic.png`). An SVG is
    /// one colour when the set says so (`mono`) or its name ends in `-symbolic` (the freedesktop
    /// icon themes' one-colour icons, GNOME's and KDE's): its greys take the theme's ink when
    /// drawn. A PNG keeps its colours, unless its name ends in `-symbolic`: its greys are made
    /// white, to be tinted with the ink.
    /// Files of no known need are left out.
    pub(super) fn from_files<'a>(
        files: impl IntoIterator<Item = (u32, &'a str, Arc<[u8]>)>,
        mono: bool,
    ) -> Self {
        let mut set = Set::default();
        for (px, name, bytes) in files {
            let Some((stem, ext)) = name.rsplit_once('.') else {
                continue;
            };
            let (need, symbolic) = match stem.strip_suffix("-symbolic") {
                Some(n) => (n, true),
                None => (stem, false),
            };
            if !NEEDS.iter().any(|(n, _)| *n == need) {
                continue;
            }
            let file = match ext.to_ascii_lowercase().as_str() {
                "png" if !symbolic => File {
                    bytes,
                    png: true,
                    mono: false,
                },
                // A one-colour picture: its greys made white once, to be tinted.
                "png" => File {
                    bytes: whitened(&bytes),
                    png: true,
                    mono: true,
                },
                "svg" if symbolic => File {
                    bytes,
                    png: false,
                    mono: true,
                },
                "svg" => File {
                    bytes,
                    png: false,
                    mono,
                },
                _ => continue,
            };
            // One file per need and size: a one-colour icon before a picture, as a desktop's
            // icon theme prefers its symbolic icons.
            let key = (need.to_owned(), px);
            if set.files.get(&key).is_some_and(|f| f.mono && !file.mono) {
                continue;
            }
            set.files.insert(key, file);
        }
        set
    }
}

/// A built-in set's files, by size: their names as in its folder
/// (`assets/themes/<set>/icons/<size>/<name>`).
macro_rules! builtin_files {
    ($dir:literal; $($px:literal: [$($f:literal),* $(,)?]);* $(;)?) => {{
        let mut files: Vec<(u32, &'static str, Arc<[u8]>)> = Vec::new();
        $($(files.push((
            $px,
            $f,
            Arc::from(&include_bytes!(concat!(
                "../../assets/themes/", $dir, "/icons/", stringify!($px), "/", $f
            ))[..]),
        ));)*)*
        files
    }};
}

/// The sets loaded so far, by name: the built-in ones, and the theme folders' as their themes
/// are chosen.
static SETS: LazyLock<Mutex<HashMap<String, Arc<Set>>>> = LazyLock::new(|| {
    let mut sets = HashMap::new();
    // Microsoft's Fluent UI System Icons (MIT, assets/themes/metro/icons/LICENSE), recoloured
    // white to be tinted; the magnet and the torrent file are DDM's own at their weight, Hide
    // to the notification area DDM's own one-colour picture.
    let metro = builtin_files!("metro";
        16: ["cat-all.svg", "cat-compressed.svg", "cat-documents.svg", "cat-finished.svg",
            "cat-folder-open.svg", "cat-folder.svg", "cat-music.svg", "cat-programs.svg",
            "cat-queues.svg", "cat-torrents.svg", "cat-unfinished.svg", "cat-video.svg",
            "ft-archive.svg", "ft-audio.svg", "ft-code.svg", "ft-disk-image.svg", "ft-document.svg",
            "ft-executable.svg", "ft-font.svg", "ft-generic.svg", "ft-image.svg", "ft-pdf.svg",
            "ft-presentation.svg", "ft-spreadsheet.svg", "ft-text.svg", "ft-torrent.svg",
            "ft-video.svg", "misc-down.svg", "misc-emblem-ok.svg", "misc-remove.svg", "misc-up.svg",
            "st-complete.svg", "st-downloading.svg", "st-error.svg", "st-paused.svg",
            "st-queued.svg", "st-seeding.svg", "tb-add-torrent.svg", "tb-add-url.svg",
            "tb-delete-completed.svg", "tb-delete.svg", "tb-options.svg", "tb-resume.svg",
            "tb-scheduler.svg", "tb-start-queue.svg", "tb-stop-all.svg", "tb-stop-queue.svg",
            "tb-stop.svg", "ui-close.svg", "ui-maximize.svg", "ui-minimize.svg", "ui-restore.svg",
            "ui-to-tray-symbolic.png"];
        24: ["cat-all.svg", "cat-compressed.svg", "cat-documents.svg", "cat-finished.svg",
            "cat-folder-open.svg", "cat-folder.svg", "cat-music.svg", "cat-programs.svg",
            "cat-queues.svg", "cat-torrents.svg", "cat-unfinished.svg", "cat-video.svg",
            "ft-archive.svg", "ft-audio.svg", "ft-code.svg", "ft-document.svg", "ft-executable.svg",
            "ft-font.svg", "ft-generic.svg", "ft-image.svg", "ft-pdf.svg", "ft-presentation.svg",
            "ft-spreadsheet.svg", "ft-text.svg", "ft-torrent.svg", "ft-video.svg", "misc-down.svg",
            "misc-emblem-ok.svg", "misc-remove.svg", "misc-up.svg", "st-complete.svg",
            "st-downloading.svg", "st-error.svg", "st-paused.svg", "st-queued.svg",
            "st-seeding.svg", "tb-add-torrent.svg", "tb-add-url.svg", "tb-delete-completed.svg",
            "tb-delete.svg", "tb-options.svg", "tb-resume.svg", "tb-scheduler.svg",
            "tb-stop-all.svg", "tb-stop-queue.svg", "tb-stop.svg", "ui-close.svg",
            "ui-maximize.svg", "ui-minimize.svg", "ui-restore.svg", "ui-to-tray-symbolic.png"];
        32: ["ui-to-tray-symbolic.png"];
        48: ["ui-to-tray-symbolic.png"]);
    sets.insert("metro".to_owned(), Arc::new(Set::from_files(metro, true)));
    // GNOME's adwaita-icon-theme 51.0 (LGPL-3, assets/themes/adwaita/icons/LICENSE), its files
    // as GNOME ships them: colour pictures at 16 pixels and drawings above, one-colour symbolic
    // icons tinted. The PDF, torrent-file and Hide to the notification area icons are DDM's
    // own, in its style.
    let adwaita = builtin_files!("adwaita";
        16: ["cat-all.png", "cat-compressed.png", "cat-documents.png", "cat-finished.png",
            "cat-folder-open-symbolic.svg", "cat-folder.png", "cat-music.png", "cat-programs.png",
            "cat-queues-symbolic.svg", "cat-torrents.png", "cat-unfinished.png", "cat-video.png",
            "ft-archive.png", "ft-audio.png", "ft-code.png", "ft-disk-image-symbolic.svg",
            "ft-document.png", "ft-executable.png", "ft-font.png", "ft-generic.png", "ft-image.png",
            "ft-pdf.png", "ft-presentation.png", "ft-spreadsheet.png", "ft-text.png",
            "ft-torrent.png", "ft-video.png", "misc-down-symbolic.svg",
            "misc-emblem-ok-symbolic.svg", "misc-remove-symbolic.svg", "misc-up-symbolic.svg",
            "st-complete-symbolic.svg", "st-downloading-symbolic.svg", "st-error-symbolic.svg",
            "st-paused-symbolic.svg", "st-queued-symbolic.svg", "st-seeding-symbolic.svg",
            "tb-add-torrent-symbolic.svg", "tb-add-url-symbolic.svg",
            "tb-delete-completed-symbolic.svg", "tb-delete-symbolic.svg", "tb-options-symbolic.svg",
            "tb-resume-symbolic.svg", "tb-scheduler-symbolic.svg", "tb-start-queue-symbolic.svg",
            "tb-stop-all-symbolic.svg", "tb-stop-queue-symbolic.svg", "tb-stop-symbolic.svg",
            "ui-close-symbolic.svg", "ui-maximize-symbolic.svg", "ui-minimize-symbolic.svg",
            "ui-restore-symbolic.svg", "ui-to-tray-symbolic.png"];
        24: ["cat-all.svg", "cat-compressed.svg", "cat-documents.svg", "cat-finished.svg",
            "cat-folder-open-symbolic.svg", "cat-folder.svg", "cat-music.svg", "cat-programs.svg",
            "cat-queues-symbolic.svg", "cat-torrents.svg", "cat-unfinished.svg", "cat-video.svg",
            "ft-archive.svg", "ft-audio.svg", "ft-code.svg", "ft-disk-image.svg", "ft-document.svg",
            "ft-executable.svg", "ft-font.svg", "ft-generic.svg", "ft-image.svg", "ft-pdf.png",
            "ft-presentation.svg", "ft-spreadsheet.svg", "ft-text.svg", "ft-torrent.png",
            "ft-video.svg", "misc-down-symbolic.svg", "misc-emblem-ok-symbolic.svg",
            "misc-remove-symbolic.svg", "misc-up-symbolic.svg", "st-complete-symbolic.svg",
            "st-downloading-symbolic.svg", "st-error-symbolic.svg", "st-paused-symbolic.svg",
            "st-queued-symbolic.svg", "st-seeding-symbolic.svg", "tb-add-torrent-symbolic.svg",
            "tb-add-url-symbolic.svg", "tb-delete-completed-symbolic.svg", "tb-delete-symbolic.svg",
            "tb-options-symbolic.svg", "tb-resume-symbolic.svg", "tb-scheduler-symbolic.svg",
            "tb-start-queue-symbolic.svg", "tb-stop-all-symbolic.svg", "tb-stop-queue-symbolic.svg",
            "tb-stop-symbolic.svg", "ui-close-symbolic.svg", "ui-maximize-symbolic.svg",
            "ui-minimize-symbolic.svg", "ui-restore-symbolic.svg", "ui-to-tray-symbolic.png"];
        32: ["ft-pdf.png", "ft-torrent.png", "ui-to-tray-symbolic.png"];
        48: ["ft-pdf.png", "ft-torrent.png", "ui-to-tray-symbolic.png"]);
    sets.insert(
        "adwaita".to_owned(),
        Arc::new(Set::from_files(adwaita, false)),
    );
    // KDE's breeze-icons 6.31 (LGPL-3.0-or-later, assets/themes/breeze/icons/LICENSE), its files
    // as KDE ships them: colour drawings for files and categories, one-colour icons (its
    // ColorScheme-Text ones) in the theme's ink, their highlight and warning colours kept. The
    // PDF and Hide to the notification area icons are DDM's own, in its style.
    let breeze = builtin_files!("breeze";
        16: ["cat-all-symbolic.svg", "cat-compressed.svg", "cat-documents.svg",
            "cat-finished-symbolic.svg", "cat-folder-open-symbolic.svg", "cat-folder-symbolic.svg",
            "cat-music.svg", "cat-programs-symbolic.svg", "cat-queues-symbolic.svg",
            "cat-torrents.svg", "cat-unfinished-symbolic.svg", "cat-video.svg", "ft-archive.svg",
            "ft-audio.svg", "ft-code.svg", "ft-disk-image-symbolic.svg", "ft-document.svg",
            "ft-executable-symbolic.svg", "ft-font.svg", "ft-generic.svg", "ft-image.svg",
            "ft-pdf.png", "ft-presentation.svg", "ft-spreadsheet.svg", "ft-text.svg",
            "ft-torrent.svg", "ft-video.svg", "misc-down-symbolic.svg",
            "misc-emblem-ok-symbolic.svg", "misc-remove.svg", "misc-up-symbolic.svg",
            "st-complete-symbolic.svg", "st-downloading-symbolic.svg", "st-error-symbolic.svg",
            "st-paused-symbolic.svg", "st-queued-symbolic.svg", "st-seeding-symbolic.svg",
            "tb-add-url-symbolic.svg", "tb-delete-completed-symbolic.svg", "tb-delete.svg",
            "tb-options-symbolic.svg", "tb-resume-symbolic.svg", "tb-scheduler-symbolic.svg",
            "tb-stop-symbolic.svg", "ui-close-symbolic.svg", "ui-maximize-symbolic.svg",
            "ui-minimize-symbolic.svg", "ui-restore-symbolic.svg", "ui-to-tray-symbolic.png"];
        24: ["cat-all-symbolic.svg", "cat-compressed.svg", "cat-documents.svg",
            "cat-finished-symbolic.svg", "cat-folder-open-symbolic.svg", "cat-folder-symbolic.svg",
            "cat-music.svg", "cat-programs.svg", "cat-queues-symbolic.svg", "cat-torrents.svg",
            "cat-unfinished-symbolic.svg", "cat-video.svg", "ft-archive.svg", "ft-audio.svg",
            "ft-code.svg", "ft-disk-image.svg", "ft-document.svg", "ft-executable.svg",
            "ft-font.svg", "ft-generic.svg", "ft-image.svg", "ft-pdf.png", "ft-presentation.svg",
            "ft-spreadsheet.svg", "ft-text.svg", "ft-torrent.svg", "ft-video.svg",
            "misc-down-symbolic.svg", "misc-emblem-ok-symbolic.svg", "misc-remove.svg",
            "misc-up-symbolic.svg", "st-complete-symbolic.svg", "st-downloading-symbolic.svg",
            "st-error-symbolic.svg", "st-paused-symbolic.svg", "st-queued-symbolic.svg",
            "st-seeding-symbolic.svg", "tb-add-torrent-symbolic.svg", "tb-add-url-symbolic.svg",
            "tb-delete-completed-symbolic.svg", "tb-delete.svg", "tb-options-symbolic.svg",
            "tb-resume-symbolic.svg", "tb-scheduler-symbolic.svg", "tb-start-queue-symbolic.svg",
            "tb-stop-all-symbolic.svg", "tb-stop-queue-symbolic.svg", "tb-stop-symbolic.svg",
            "ui-close-symbolic.svg", "ui-maximize-symbolic.svg", "ui-minimize-symbolic.svg",
            "ui-restore-symbolic.svg", "ui-to-tray-symbolic.png"];
        32: ["ft-pdf.png", "ui-to-tray-symbolic.png"];
        48: ["ft-pdf.png", "ui-to-tray-symbolic.png"]);
    sets.insert(
        "breeze".to_owned(),
        Arc::new(Set::from_files(breeze, false)),
    );
    // The era themes' sets (#45): pictures drawn for DDM in the manner of Windows XP, Windows 7
    // and Mac OS X, in colour, at 16, 24, 32 and 48 pixels. The title bar's buttons are DDM's own
    // vector glyphs (drawn by `winui::caption`), but for Hide to the notification area.
    let luna = builtin_files!("luna";
        16: ["cat-all.png", "cat-compressed.png", "cat-documents.png", "cat-finished.png",
            "cat-folder-open.png", "cat-folder.png", "cat-music.png", "cat-programs.png",
            "cat-queues.png", "cat-torrents.png", "cat-unfinished.png", "cat-video.png",
            "ft-archive.png", "ft-audio.png", "ft-code.png", "ft-disk-image.png", "ft-document.png",
            "ft-executable.png", "ft-font.png", "ft-generic.png", "ft-image.png", "ft-pdf.png",
            "ft-presentation.png", "ft-spreadsheet.png", "ft-text.png", "ft-torrent.png",
            "ft-video.png", "misc-down.png", "misc-emblem-ok.png", "misc-remove.png", "misc-up.png",
            "st-complete.png", "st-downloading.png", "st-error.png", "st-paused.png",
            "st-queued.png", "st-seeding.png", "tb-add-torrent.png", "tb-add-url.png",
            "tb-delete-completed.png", "tb-delete.png", "tb-options.png", "tb-resume.png",
            "tb-scheduler.png", "tb-start-queue.png", "tb-stop-all.png", "tb-stop-queue.png",
            "tb-stop.png", "ui-to-tray.png"];
        24: ["cat-all.png", "cat-compressed.png", "cat-documents.png", "cat-finished.png",
            "cat-folder-open.png", "cat-folder.png", "cat-music.png", "cat-programs.png",
            "cat-queues.png", "cat-torrents.png", "cat-unfinished.png", "cat-video.png",
            "ft-archive.png", "ft-audio.png", "ft-code.png", "ft-disk-image.png", "ft-document.png",
            "ft-executable.png", "ft-font.png", "ft-generic.png", "ft-image.png", "ft-pdf.png",
            "ft-presentation.png", "ft-spreadsheet.png", "ft-text.png", "ft-torrent.png",
            "ft-video.png", "misc-down.png", "misc-emblem-ok.png", "misc-remove.png", "misc-up.png",
            "st-complete.png", "st-downloading.png", "st-error.png", "st-paused.png",
            "st-queued.png", "st-seeding.png", "tb-add-torrent.png", "tb-add-url.png",
            "tb-delete-completed.png", "tb-delete.png", "tb-options.png", "tb-resume.png",
            "tb-scheduler.png", "tb-start-queue.png", "tb-stop-all.png", "tb-stop-queue.png",
            "tb-stop.png", "ui-to-tray.png"];
        32: ["cat-all.png", "cat-compressed.png", "cat-documents.png", "cat-finished.png",
            "cat-folder-open.png", "cat-folder.png", "cat-music.png", "cat-programs.png",
            "cat-queues.png", "cat-torrents.png", "cat-unfinished.png", "cat-video.png",
            "ft-archive.png", "ft-audio.png", "ft-code.png", "ft-disk-image.png", "ft-document.png",
            "ft-executable.png", "ft-font.png", "ft-generic.png", "ft-image.png", "ft-pdf.png",
            "ft-presentation.png", "ft-spreadsheet.png", "ft-text.png", "ft-torrent.png",
            "ft-video.png", "misc-down.png", "misc-emblem-ok.png", "misc-remove.png", "misc-up.png",
            "st-complete.png", "st-downloading.png", "st-error.png", "st-paused.png",
            "st-queued.png", "st-seeding.png", "tb-add-torrent.png", "tb-add-url.png",
            "tb-delete-completed.png", "tb-delete.png", "tb-options.png", "tb-resume.png",
            "tb-scheduler.png", "tb-start-queue.png", "tb-stop-all.png", "tb-stop-queue.png",
            "tb-stop.png", "ui-to-tray.png"];
        48: ["cat-all.png", "cat-compressed.png", "cat-documents.png", "cat-finished.png",
            "cat-folder-open.png", "cat-folder.png", "cat-music.png", "cat-programs.png",
            "cat-queues.png", "cat-torrents.png", "cat-unfinished.png", "cat-video.png",
            "ft-archive.png", "ft-audio.png", "ft-code.png", "ft-disk-image.png", "ft-document.png",
            "ft-executable.png", "ft-font.png", "ft-generic.png", "ft-image.png", "ft-pdf.png",
            "ft-presentation.png", "ft-spreadsheet.png", "ft-text.png", "ft-torrent.png",
            "ft-video.png", "misc-down.png", "misc-emblem-ok.png", "misc-remove.png", "misc-up.png",
            "st-complete.png", "st-downloading.png", "st-error.png", "st-paused.png",
            "st-queued.png", "st-seeding.png", "tb-add-torrent.png", "tb-add-url.png",
            "tb-delete-completed.png", "tb-delete.png", "tb-options.png", "tb-resume.png",
            "tb-scheduler.png", "tb-start-queue.png", "tb-stop-all.png", "tb-stop-queue.png",
            "tb-stop.png", "ui-to-tray.png"]);
    sets.insert("luna".to_owned(), Arc::new(Set::from_files(luna, false)));
    let aero = builtin_files!("aero";
        16: ["cat-all.png", "cat-compressed.png", "cat-documents.png", "cat-finished.png",
            "cat-folder-open.png", "cat-folder.png", "cat-music.png", "cat-programs.png",
            "cat-queues.png", "cat-torrents.png", "cat-unfinished.png", "cat-video.png",
            "ft-archive.png", "ft-audio.png", "ft-code.png", "ft-disk-image.png", "ft-document.png",
            "ft-executable.png", "ft-font.png", "ft-generic.png", "ft-image.png", "ft-pdf.png",
            "ft-presentation.png", "ft-spreadsheet.png", "ft-text.png", "ft-torrent.png",
            "ft-video.png", "misc-down.png", "misc-emblem-ok.png", "misc-remove.png", "misc-up.png",
            "st-complete.png", "st-downloading.png", "st-error.png", "st-paused.png",
            "st-queued.png", "st-seeding.png", "tb-add-torrent.png", "tb-add-url.png",
            "tb-delete-completed.png", "tb-delete.png", "tb-options.png", "tb-resume.png",
            "tb-scheduler.png", "tb-start-queue.png", "tb-stop-all.png", "tb-stop-queue.png",
            "tb-stop.png", "ui-to-tray.png"];
        24: ["cat-all.png", "cat-compressed.png", "cat-documents.png", "cat-finished.png",
            "cat-folder-open.png", "cat-folder.png", "cat-music.png", "cat-programs.png",
            "cat-queues.png", "cat-torrents.png", "cat-unfinished.png", "cat-video.png",
            "ft-archive.png", "ft-audio.png", "ft-code.png", "ft-disk-image.png", "ft-document.png",
            "ft-executable.png", "ft-font.png", "ft-generic.png", "ft-image.png", "ft-pdf.png",
            "ft-presentation.png", "ft-spreadsheet.png", "ft-text.png", "ft-torrent.png",
            "ft-video.png", "misc-down.png", "misc-emblem-ok.png", "misc-remove.png", "misc-up.png",
            "st-complete.png", "st-downloading.png", "st-error.png", "st-paused.png",
            "st-queued.png", "st-seeding.png", "tb-add-torrent.png", "tb-add-url.png",
            "tb-delete-completed.png", "tb-delete.png", "tb-options.png", "tb-resume.png",
            "tb-scheduler.png", "tb-start-queue.png", "tb-stop-all.png", "tb-stop-queue.png",
            "tb-stop.png", "ui-to-tray.png"];
        32: ["cat-all.png", "cat-compressed.png", "cat-documents.png", "cat-finished.png",
            "cat-folder-open.png", "cat-folder.png", "cat-music.png", "cat-programs.png",
            "cat-queues.png", "cat-torrents.png", "cat-unfinished.png", "cat-video.png",
            "ft-archive.png", "ft-audio.png", "ft-code.png", "ft-disk-image.png", "ft-document.png",
            "ft-executable.png", "ft-font.png", "ft-generic.png", "ft-image.png", "ft-pdf.png",
            "ft-presentation.png", "ft-spreadsheet.png", "ft-text.png", "ft-torrent.png",
            "ft-video.png", "misc-down.png", "misc-emblem-ok.png", "misc-remove.png", "misc-up.png",
            "st-complete.png", "st-downloading.png", "st-error.png", "st-paused.png",
            "st-queued.png", "st-seeding.png", "tb-add-torrent.png", "tb-add-url.png",
            "tb-delete-completed.png", "tb-delete.png", "tb-options.png", "tb-resume.png",
            "tb-scheduler.png", "tb-start-queue.png", "tb-stop-all.png", "tb-stop-queue.png",
            "tb-stop.png", "ui-to-tray.png"];
        48: ["cat-all.png", "cat-compressed.png", "cat-documents.png", "cat-finished.png",
            "cat-folder-open.png", "cat-folder.png", "cat-music.png", "cat-programs.png",
            "cat-queues.png", "cat-torrents.png", "cat-unfinished.png", "cat-video.png",
            "ft-archive.png", "ft-audio.png", "ft-code.png", "ft-disk-image.png", "ft-document.png",
            "ft-executable.png", "ft-font.png", "ft-generic.png", "ft-image.png", "ft-pdf.png",
            "ft-presentation.png", "ft-spreadsheet.png", "ft-text.png", "ft-torrent.png",
            "ft-video.png", "misc-down.png", "misc-emblem-ok.png", "misc-remove.png", "misc-up.png",
            "st-complete.png", "st-downloading.png", "st-error.png", "st-paused.png",
            "st-queued.png", "st-seeding.png", "tb-add-torrent.png", "tb-add-url.png",
            "tb-delete-completed.png", "tb-delete.png", "tb-options.png", "tb-resume.png",
            "tb-scheduler.png", "tb-start-queue.png", "tb-stop-all.png", "tb-stop-queue.png",
            "tb-stop.png", "ui-to-tray.png"]);
    sets.insert("aero".to_owned(), Arc::new(Set::from_files(aero, false)));
    let aqua = builtin_files!("aqua";
        16: ["cat-all.png", "cat-compressed.png", "cat-documents.png", "cat-finished.png",
            "cat-folder-open.png", "cat-folder.png", "cat-music.png", "cat-programs.png",
            "cat-queues.png", "cat-torrents.png", "cat-unfinished.png", "cat-video.png",
            "ft-archive.png", "ft-audio.png", "ft-code.png", "ft-disk-image.png", "ft-document.png",
            "ft-executable.png", "ft-font.png", "ft-generic.png", "ft-image.png", "ft-pdf.png",
            "ft-presentation.png", "ft-spreadsheet.png", "ft-text.png", "ft-torrent.png",
            "ft-video.png", "misc-down.png", "misc-emblem-ok.png", "misc-remove.png", "misc-up.png",
            "st-complete.png", "st-downloading.png", "st-error.png", "st-paused.png",
            "st-queued.png", "st-seeding.png", "tb-add-torrent.png", "tb-add-url.png",
            "tb-delete-completed.png", "tb-delete.png", "tb-options.png", "tb-resume.png",
            "tb-scheduler.png", "tb-start-queue.png", "tb-stop-all.png", "tb-stop-queue.png",
            "tb-stop.png", "ui-to-tray.png"];
        24: ["cat-all.png", "cat-compressed.png", "cat-documents.png", "cat-finished.png",
            "cat-folder-open.png", "cat-folder.png", "cat-music.png", "cat-programs.png",
            "cat-queues.png", "cat-torrents.png", "cat-unfinished.png", "cat-video.png",
            "ft-archive.png", "ft-audio.png", "ft-code.png", "ft-disk-image.png", "ft-document.png",
            "ft-executable.png", "ft-font.png", "ft-generic.png", "ft-image.png", "ft-pdf.png",
            "ft-presentation.png", "ft-spreadsheet.png", "ft-text.png", "ft-torrent.png",
            "ft-video.png", "misc-down.png", "misc-emblem-ok.png", "misc-remove.png", "misc-up.png",
            "st-complete.png", "st-downloading.png", "st-error.png", "st-paused.png",
            "st-queued.png", "st-seeding.png", "tb-add-torrent.png", "tb-add-url.png",
            "tb-delete-completed.png", "tb-delete.png", "tb-options.png", "tb-resume.png",
            "tb-scheduler.png", "tb-start-queue.png", "tb-stop-all.png", "tb-stop-queue.png",
            "tb-stop.png", "ui-to-tray.png"];
        32: ["cat-all.png", "cat-compressed.png", "cat-documents.png", "cat-finished.png",
            "cat-folder-open.png", "cat-folder.png", "cat-music.png", "cat-programs.png",
            "cat-queues.png", "cat-torrents.png", "cat-unfinished.png", "cat-video.png",
            "ft-archive.png", "ft-audio.png", "ft-code.png", "ft-disk-image.png", "ft-document.png",
            "ft-executable.png", "ft-font.png", "ft-generic.png", "ft-image.png", "ft-pdf.png",
            "ft-presentation.png", "ft-spreadsheet.png", "ft-text.png", "ft-torrent.png",
            "ft-video.png", "misc-down.png", "misc-emblem-ok.png", "misc-remove.png", "misc-up.png",
            "st-complete.png", "st-downloading.png", "st-error.png", "st-paused.png",
            "st-queued.png", "st-seeding.png", "tb-add-torrent.png", "tb-add-url.png",
            "tb-delete-completed.png", "tb-delete.png", "tb-options.png", "tb-resume.png",
            "tb-scheduler.png", "tb-start-queue.png", "tb-stop-all.png", "tb-stop-queue.png",
            "tb-stop.png", "ui-to-tray.png"];
        48: ["cat-all.png", "cat-compressed.png", "cat-documents.png", "cat-finished.png",
            "cat-folder-open.png", "cat-folder.png", "cat-music.png", "cat-programs.png",
            "cat-queues.png", "cat-torrents.png", "cat-unfinished.png", "cat-video.png",
            "ft-archive.png", "ft-audio.png", "ft-code.png", "ft-disk-image.png", "ft-document.png",
            "ft-executable.png", "ft-font.png", "ft-generic.png", "ft-image.png", "ft-pdf.png",
            "ft-presentation.png", "ft-spreadsheet.png", "ft-text.png", "ft-torrent.png",
            "ft-video.png", "misc-down.png", "misc-emblem-ok.png", "misc-remove.png", "misc-up.png",
            "st-complete.png", "st-downloading.png", "st-error.png", "st-paused.png",
            "st-queued.png", "st-seeding.png", "tb-add-torrent.png", "tb-add-url.png",
            "tb-delete-completed.png", "tb-delete.png", "tb-options.png", "tb-resume.png",
            "tb-scheduler.png", "tb-start-queue.png", "tb-stop-all.png", "tb-stop-queue.png",
            "tb-stop.png", "ui-to-tray.png"]);
    sets.insert("aqua".to_owned(), Arc::new(Set::from_files(aqua, false)));
    Mutex::new(sets)
});

/// Reads the set in `dir` (`16/<need>.svg`, `.png`, `-symbolic.svg` or `-symbolic.png`, the
/// same in `24`, and in `32` and `48` for pictures) under `name`, for a theme file's own folder.
/// Only the known needs are read; other files are left alone. False when the folder holds none.
pub fn load_folder(name: &str, dir: &Path, mono: bool) -> bool {
    let mut files = Vec::new();
    for px in SIZES {
        for (need, _) in NEEDS {
            for f in [
                format!("{need}-symbolic.svg"),
                format!("{need}-symbolic.png"),
                format!("{need}.svg"),
                format!("{need}.png"),
            ] {
                let path = dir.join(px.to_string()).join(&f);
                // An icon file is small: anything over 256 KB isn't one.
                if let Ok(meta) = std::fs::metadata(&path)
                    && meta.len() <= 256 * 1024
                    && let Ok(bytes) = std::fs::read(&path)
                {
                    files.push((px, f, Arc::<[u8]>::from(bytes)));
                }
            }
        }
    }
    if files.is_empty() {
        return false;
    }
    let set = Set::from_files(
        files.iter().map(|(px, f, b)| (*px, f.as_str(), b.clone())),
        mono,
    );
    if let Ok(mut sets) = SETS.lock() {
        sets.insert(name.to_owned(), Arc::new(set));
    }
    true
}

pub(super) fn set(name: &str) -> Option<Arc<Set>> {
    SETS.lock().ok()?.get(name).cloned()
}
