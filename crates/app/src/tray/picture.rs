//! The icon's picture: DDM's mark in the taskbar's ink or in colour, and the bar of the running
//! downloads' progress, at the taskbar's icon size.

/// View → DDM tray icon: how the notification-area icon looks while it is shown (Don't show is
/// `Settings::tray_icon` off).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize)]
pub enum TrayStyle {
    /// The app icon in full colour, its hand-tuned drawing for the tray's size (the default).
    #[default]
    #[serde(rename = "3d")]
    ThreeD,
    /// The mark alone, flat, in one colour for the taskbar: white on a dark one, dark on a light
    /// one (Windows: the taskbar's own light or dark setting; Linux: the panel's; macOS: a
    /// template image, which the menu bar inks itself).
    #[serde(rename = "classic")]
    Classic,
}

/// A settings file's style; one this DDM doesn't know (a later one's) reads as the default.
impl<'de> serde::Deserialize<'de> for TrayStyle {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let saved = <serde_json::Value as serde::Deserialize>::deserialize(d)?;
        Ok(match saved.as_str() {
            Some("classic") => TrayStyle::Classic,
            _ => TrayStyle::ThreeD,
        })
    }
}

/// The running downloads, as the icon shows them: a slim bar along its foot, filled as far as
/// they are together (`Filled`, in pixels), or with a short piece going across in four steps,
/// two a second, while no size is known (`Sweep`). Changed only when the bar's pixels do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    None,
    Filled(u32),
    Sweep(u32),
}

/// What the icon's picture is drawn from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub style: TrayStyle,
    /// The picture's side in pixels: the tray's icon size at its screen's scale.
    pub side: u32,
    /// Classic: the bar it sits on is dark (the mark white) rather than light.
    pub dark_bar: bool,
    /// Classic, macOS: a template image (black, which the menu bar inks itself).
    pub template: bool,
    pub bar: Bar,
}

/// The bar's place in a picture `side` pixels square: its left and right (end excluded), its
/// top and bottom rows (end excluded). Along the foot, inside the tile.
pub(super) fn bar_rect(side: u32) -> (u32, u32, u32, u32) {
    let h = (side / 10).max(2);
    let x0 = (side / 8).max(2);
    let y1 = side - (side / 16).max(1);
    (x0, side - x0, y1 - h, y1)
}

impl Bar {
    /// The bar for `activity` (None: nothing runs; Some(None): downloads run, no size known;
    /// Some(Some(done)): their part done) in a picture `side` pixels square; `since` how long the
    /// app has run, for the sweep's step.
    pub fn of(activity: Option<Option<f64>>, side: u32, since: std::time::Duration) -> Bar {
        let (x0, x1, ..) = bar_rect(side);
        match activity {
            None => Bar::None,
            Some(Some(done)) => {
                Bar::Filled((done.clamp(0.0, 1.0) * f64::from(x1 - x0)).round() as u32)
            }
            Some(None) => Bar::Sweep(((since.as_millis() / 500) % 4) as u32),
        }
    }
}

/// The icon's picture for `look`, unpremultiplied RGBA, `look.side` pixels square.
pub fn picture_rgba(look: Look) -> Vec<u8> {
    const INK_LIGHT: [u8; 3] = [255, 255, 255];
    const INK_DARK: [u8; 3] = [0x1b, 0x1b, 0x1f];
    let side = look.side.max(8);
    let ink = if look.template {
        [0, 0, 0]
    } else if look.dark_bar {
        INK_LIGHT
    } else {
        INK_DARK
    };
    let mut px = match look.style {
        TrayStyle::ThreeD => crate::logo::rgba(side),
        TrayStyle::Classic => crate::logo::mark_rgba(side, ink),
    };
    let (x0, x1, y0, y1) = bar_rect(side);
    let (track, fill): ([u8; 4], [u8; 4]) = match look.style {
        // On the night tile: a dim indigo groove (lighter than the sky, so what is left to do
        // shows), filled in the comet's amber.
        TrayStyle::ThreeD => ([0x4a, 0x58, 0xa8, 0xff], [0xff, 0xb2, 0x3e, 0xff]),
        // In the mark's one ink: faint for the track, whole for the part done.
        TrayStyle::Classic => (
            [ink[0], ink[1], ink[2], 0x60],
            [ink[0], ink[1], ink[2], 0xff],
        ),
    };
    let filled = |x: u32| -> bool {
        let w = x1 - x0;
        match look.bar {
            Bar::None => false,
            Bar::Filled(n) => x - x0 < n,
            Bar::Sweep(step) => {
                let piece = (w / 3).max(2);
                let at = step.min(3) * (w - piece) / 3;
                (at..at + piece).contains(&(x - x0))
            }
        }
    };
    if look.bar != Bar::None {
        let mut put = |x: u32, y: u32, c: [u8; 4]| {
            let i = ((y * side + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&c);
        };
        if look.style == TrayStyle::Classic {
            // The mark stops a pixel above the bar: one ink, so they'd run into each other.
            for y in y0.saturating_sub(1)..side {
                for x in 0..side {
                    put(x, y, [ink[0], ink[1], ink[2], 0]);
                }
            }
        }
        for y in y0..y1 {
            for x in x0..x1 {
                put(x, y, if filled(x) { fill } else { track });
            }
        }
    }
    px
}

/// The icon's picture for `look` ([`picture_rgba`]), square. Never an empty one: tray-icon takes
/// a 0×0 picture, and macOS then fails to make the menu bar item of it (it encodes the picture as
/// a PNG, which can't be 0 wide), so before #529 macOS had no menu bar icon and closing the
/// window quit.
pub(super) fn picture(look: Look) -> Result<tray_icon::Icon, String> {
    let rgba = picture_rgba(look);
    let side = look.side.max(8);
    if rgba.len() != (side * side * 4) as usize || !rgba.chunks(4).any(|p| p[3] > 0) {
        return Err(format!("{side}×{side} px, empty"));
    }
    tray_icon::Icon::from_rgba(rgba, side, side).map_err(|e| e.to_string())
}

/// The tray's icon size in pixels and whether what it sits on is dark (for the classic mark's
/// ink). Windows: the notification area's small-icon size at the taskbar's scale, and the
/// taskbar's own light or dark setting ("Choose your default Windows mode"), which can differ
/// from the apps'. Linux: a 32-pixel picture (the panel scales it to its size), white on GNOME's
/// panel, which is always dark, else on a panel as dark as the desktop says. macOS: the menu
/// bar's 18 points at 2×; the classic mark is a template there, inked by the menu bar.
pub(super) fn place(ctx: &egui::Context) -> (u32, bool) {
    #[cfg(windows)]
    {
        let dark_bar = !crate::win32::system_look(ctx).taskbar_light;
        (crate::win32::tray_icon_px(), dark_bar)
    }
    #[cfg(target_os = "linux")]
    {
        let gnome = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| {
            d.split(':').any(|d| {
                matches!(
                    d.to_ascii_lowercase().as_str(),
                    "gnome" | "ubuntu" | "unity"
                )
            })
        });
        (32, gnome || crate::unix::desktop_dark(ctx).unwrap_or(true))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = ctx;
        (36, true)
    }
}
