//! Tasks → Show drop target (D-021): a small floating box that takes links dragged onto it.
//! Always on top, moved by dragging it, double-click brings the main window back, right-click
//! opens its menu. Its face is the Comet's night tile (`assets/icons/app/drop-target.svg`, from
//! tools/icon/comet_logo.py), drawn at its size on screen so it stays crisp at every scale; with
//! something droppable over it, the head burns hotter and the tile takes a double amber rule.
//! Browsers hand dragged links over through OLE drag and drop (the
//! "UniformResourceLocatorW" format, else text), which egui doesn't expose (it only takes
//! dropped files): the window gets its own `IDropTarget` (`win32::ole`, D-008; elsewhere it
//! shows but takes nothing yet).

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, atomic::AtomicBool, atomic::Ordering};

use egui::{Pos2, ViewportCommand, ViewportId, pos2, vec2};

/// The window's title (its OLE target is found by it).
const TITLE: &str = "Dannex Download Manager drop target"; // not translated: an id
/// Its sizes (logical points), from its menu: small (IDM's is about 47 × 56), medium (as it was),
/// large.
const SIZES: [f32; 3] = [44.0, 56.0, 80.0];

/// The face, and the face while something droppable is over it (SVG: drawn at the size shown).
const FACE: &[u8] = include_bytes!("../assets/icons/app/drop-target.svg");
const FACE_HOT: &[u8] = include_bytes!("../assets/icons/app/drop-target-hot.svg");

/// The window's border, which Windows 11 draws round the rounded tile: the tile's own rim, or
/// amber while something droppable is over it (0x00BBGGRR).
#[cfg(windows)]
const BORDER: u32 = 0x0085_473B;
#[cfg(windows)]
const BORDER_HOT: u32 = 0x003E_B2FF;

/// What was dropped: an address or a file path.
pub type Dropped = String;

pub enum Event {
    /// Something to download (an address, or a .torrent file's path).
    Drop(Dropped),
    /// Double-click: the main window.
    ShowMain,
    /// Right-click at this screen point: the app shows the drop target's menu there.
    Context(Pos2),
    /// Moved: where it is now (screen, logical points).
    Moved(Pos2),
}

/// Links and files dropped on one of the app's windows (the drop target, the main window).
/// On Windows through the window's own OLE `IDropTarget` (browsers hand links over that way);
/// macOS and Linux have no such hook here: winit passes dropped files only, which the main
/// window reads from egui itself.
pub struct Drops {
    rx: Receiver<Dropped>,
    #[cfg_attr(not(windows), allow(dead_code))]
    tx: Sender<Dropped>,
    /// Something droppable is being dragged over the window (highlight).
    over: Arc<AtomicBool>,
    #[cfg(windows)]
    ole: Option<crate::win32::ole::Registration>,
}

impl Default for Drops {
    fn default() -> Self {
        let (tx, rx) = channel();
        Drops {
            rx,
            tx,
            over: Arc::new(AtomicBool::new(false)),
            #[cfg(windows)]
            ole: None,
        }
    }
}

impl Drops {
    /// What was dropped on the window titled `title` since the last call (it is registered
    /// as a drop target once it exists).
    #[cfg_attr(not(windows), allow(unused_variables))]
    pub fn poll(&mut self, ctx: &egui::Context, title: &str) -> Vec<Dropped> {
        #[cfg(windows)]
        if self.ole.is_none() {
            self.ole = crate::win32::ole::Registration::new(
                title,
                self.tx.clone(),
                self.over.clone(),
                ctx,
            );
        }
        self.rx.try_iter().collect()
    }

    /// Something droppable is over the window.
    pub fn over(&self) -> bool {
        self.over.load(Ordering::Relaxed)
    }
}

pub struct DropTarget {
    drops: Drops,
    /// Where it is (screen, logical points), followed as it is dragged: saved, and where its menu
    /// opens.
    pos: Pos2,
    /// Where its window was told to be: given once, as it opens (and again when DDM moves it,
    /// `rescale`). The builder gave `pos` every frame before: dragged by Windows, the window was
    /// put back where it had been a frame earlier, and the box shook under the pointer.
    placed: Pos2,
    /// Its side (logical points): one of `SIZES`.
    size: f32,
    /// The look the window's border was last given (None: not yet), so it's set on a change.
    #[cfg(windows)]
    border_hot: Option<bool>,
    /// MDM_TEST_DROP's link was dropped (once).
    #[cfg(windows)]
    test_dropped: bool,
}

impl DropTarget {
    pub fn new(pos: Option<Pos2>, size: u8) -> Self {
        let pos = pos.unwrap_or(pos2(200.0, 200.0));
        DropTarget {
            drops: Drops::default(),
            pos,
            placed: pos,
            size: SIZES[usize::from(size.min(2))],
            #[cfg(windows)]
            border_hot: None,
            #[cfg(windows)]
            test_dropped: false,
        }
    }

    /// The interface size changed (#262; `ratio`: the old zoom over the new): kept where it is
    /// on the screen, its place being in points, and made its size at the new one.
    pub fn rescale(&mut self, ctx: &egui::Context, ratio: f32) {
        self.pos = (self.pos.to_vec2() * ratio).round().to_pos2();
        self.placed = self.pos;
        let vid = ViewportId::from_hash_of("drop-target");
        ctx.send_viewport_cmd_to(vid, ViewportCommand::InnerSize(vec2(self.size, self.size)));
        ctx.send_viewport_cmd_to(vid, ViewportCommand::OuterPosition(self.placed));
    }

    /// Its size from its menu (`n`: 0 small, 1 medium, 2 large), its top-left corner kept.
    pub fn set_size(&mut self, ctx: &egui::Context, n: u8) {
        self.size = SIZES[usize::from(n.min(2))];
        let vid = ViewportId::from_hash_of("drop-target");
        ctx.send_viewport_cmd_to(vid, ViewportCommand::InnerSize(vec2(self.size, self.size)));
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Vec<Event> {
        let mut events: Vec<Event> = self
            .drops
            .poll(ctx, TITLE)
            .into_iter()
            .map(Event::Drop)
            .collect();
        // Off-screen test copies: MDM_TEST_DROP=<link> is dropped on the box once, through its
        // OLE drop target, as a browser drops one (#208's checks: it still takes links as a
        // popup window). Taken at the next poll, as a real drop is.
        #[cfg(windows)]
        if !self.test_dropped
            && let Some(ole) = &self.drops.ole
            && crate::offscreen()
            && let Ok(link) = std::env::var("MDM_TEST_DROP")
        {
            self.test_dropped = true;
            ole.test_drop(&link);
        }
        // A borderless window as menus are (a plain popup on Windows, #208).
        let builder = crate::chrome::popup_viewport(TITLE)
            // Windows: our own OLE target takes links and files; elsewhere winit's own
            // (files only: macOS and Linux hand links over no other way here).
            .with_drag_and_drop(!cfg!(windows))
            .with_position(self.placed)
            .with_inner_size(vec2(self.size, self.size));
        // Off-screen test copies: MDM_TEST_DROP_OVER shows the look with something over it
        // (screenshots of both looks).
        let over = self.drops.over()
            || (crate::offscreen() && std::env::var_os("MDM_TEST_DROP_OVER").is_some());
        let vid = ViewportId::from_hash_of("drop-target");
        let mut styled = false;
        ctx.show_viewport_immediate(vid, builder, |ui, _| {
            // Styled in its own pass, before anything is drawn in it.
            styled = crate::chrome::style_popup(TITLE, crate::chrome::PopupLook::Floating);
            #[cfg(windows)]
            if self.border_hot != Some(over) || styled {
                self.border_hot = Some(over);
                crate::win32::popup_border(TITLE, if over { BORDER_HOT } else { BORDER });
            }
            let rect = ui.max_rect();
            // The night tile in both modes (it is the icon's), filling the window.
            let (uri, bytes) = if over {
                ("bytes://ddm/drop-target-hot.svg", FACE_HOT)
            } else {
                ("bytes://ddm/drop-target.svg", FACE)
            };
            egui::Image::new(egui::ImageSource::Bytes {
                uri: uri.into(),
                bytes: egui::load::Bytes::Static(bytes),
            })
            .paint_at(ui, rect);
            let resp = ui
                .interact(
                    rect,
                    ui.scope_id().with("drop-target"),
                    crate::winui::pointer_drag(),
                )
                .on_hover_text(if cfg!(windows) {
                    crate::i18n::t("Drag links here to download them")
                } else {
                    // i18n: the drop target's tooltip on macOS and Linux (they hand over files only)
                    crate::i18n::t("Drag .torrent files or lists of addresses here")
                });
            #[cfg(not(windows))]
            for f in ui.ctx().input(|i| i.raw.dropped_files.clone()) {
                let path = f.path().display().to_string();
                if !path.is_empty() {
                    events.push(Event::Drop(path));
                }
            }
            if resp.drag_started() {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if resp.double_clicked() {
                events.push(Event::ShowMain);
            }
            // The menu is the app's (a box this small can't hold one).
            if resp.secondary_clicked()
                && let (Some(at), Some(win)) = (
                    resp.interact_pointer_pos(),
                    ui.ctx().input(|i| i.viewport().inner_rect),
                )
            {
                events.push(Event::Context(win.min + at.to_vec2()));
            }
            if let Some(r) = ui.ctx().input(|i| i.viewport().outer_rect)
                && (r.min - self.pos).length() > 0.5
            {
                self.pos = r.min;
                events.push(Event::Moved(r.min));
            }
        });
        if styled {
            crate::chrome::show_popup(ctx, vid);
        }
        events
    }

    /// The middle of the box (screen, logical points): where a right-click opens its menu in
    /// the off-screen checks (`/show drop-target-menu`).
    pub fn center(&self) -> Pos2 {
        self.pos + vec2(self.size, self.size) / 2.0
    }
}
