//! A theme: every colour, size and icon style the painters draw with (#45). The painters read
//! the active theme through `crate::theme::colors()` and `crate::theme::metrics()`; nothing in
//! the painting code holds a colour or a control's size of its own.
//!
//! - [`Palette`]: one variant's colours (a theme has a light and a dark one; the mode picks
//!   which), by role. Each role has a stable key (`"button.hot"`), which theme files use.
//! - [`Metrics`]: the sizes a control painter owns (corner radii, border and focus widths, font
//!   sizes, row heights). Where a window puts its controls stays the window's layout.
//! - [`IconStyle`]: how the toolbar's and Options' outline icons are inked.
//!
//! [`CLASSIC`] is DDM's own look (IDM's classic layout, Windows 11 controls, accent #0078D4),
//! written out with the exact values the painters had before themes: the default, unchanged.

use std::borrow::Cow;

use egui::Color32;

mod controls;
mod roles;
#[cfg(test)]
mod tests;

pub use self::controls::*;
pub use self::roles::*;

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
const fn grey(v: u8) -> Color32 {
    rgb(v, v, v)
}
const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(r, g, b, a)
}

/// A whole theme: its two variants, its sizes and its icons.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// Built-in: its fixed id; from a file: the file's name without its extension.
    pub id: Cow<'static, str>,
    /// What the theme calls itself.
    pub name: Cow<'static, str>,
    pub light: Palette,
    pub dark: Palette,
    pub metrics: Metrics,
    pub icons: IconStyle,
    /// The theme's icon set (`crate::themeicons`), by name; None: the classic icons.
    pub icon_set: Option<Cow<'static, str>>,
    /// How each kind of control is drawn.
    pub controls: Controls,
}

impl Theme {
    /// The variant for the mode: dark or light.
    pub fn palette(&self, dark: bool) -> &Palette {
        if dark { &self.dark } else { &self.light }
    }
}

/// The classic look, DDM's default.
pub static CLASSIC: Theme = Theme {
    id: Cow::Borrowed("classic"),
    name: Cow::Borrowed("Classic"),
    light: Palette::classic(false),
    dark: Palette::classic(true),
    metrics: Metrics::CLASSIC,
    icons: IconStyle::Color,
    icon_set: None,
    controls: Controls::CLASSIC,
};

/// The built-in themes that don't change by themselves, the default first: the classic look
/// (written out above), then the ones shipped as theme files (`assets/themes/`, in the format
/// users write, so they double as examples). Native follows the system and is made when chosen
/// (`crate::native`).
pub fn builtins() -> [&'static Theme; 9] {
    static HIGH_CONTRAST: std::sync::LazyLock<Theme> = std::sync::LazyLock::new(|| {
        crate::themefile::builtin(
            "high-contrast",
            include_str!("../assets/themes/high-contrast.toml"),
        )
    });
    // The style themes (#45): their era's look, the layout kept.
    static METRO: std::sync::LazyLock<Theme> = std::sync::LazyLock::new(|| {
        crate::themefile::builtin("metro", include_str!("../assets/themes/metro.toml"))
    });
    static ADWAITA: std::sync::LazyLock<Theme> = std::sync::LazyLock::new(|| {
        crate::themefile::builtin("adwaita", include_str!("../assets/themes/adwaita.toml"))
    });
    static BREEZE: std::sync::LazyLock<Theme> = std::sync::LazyLock::new(|| {
        crate::themefile::builtin("breeze", include_str!("../assets/themes/breeze.toml"))
    });
    static LUNA: std::sync::LazyLock<Theme> = std::sync::LazyLock::new(|| {
        crate::themefile::builtin("luna", include_str!("../assets/themes/luna.toml"))
    });
    static AERO: std::sync::LazyLock<Theme> = std::sync::LazyLock::new(|| {
        crate::themefile::builtin("aero", include_str!("../assets/themes/aero.toml"))
    });
    static AQUA: std::sync::LazyLock<Theme> = std::sync::LazyLock::new(|| {
        crate::themefile::builtin("aqua", include_str!("../assets/themes/aqua.toml"))
    });
    static EMERALD: std::sync::LazyLock<Theme> = std::sync::LazyLock::new(|| {
        crate::themefile::builtin("emerald", include_str!("../assets/themes/emerald.toml"))
    });
    [
        &CLASSIC,
        &HIGH_CONTRAST,
        &METRO,
        &ADWAITA,
        &BREEZE,
        &LUNA,
        &AERO,
        &AQUA,
        &EMERALD,
    ]
}

/// `#rrggbb` or `#rrggbbaa` (the `#` optional, as Base16 writes them) as a colour.
pub fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.trim().trim_start_matches('#');
    if !h.is_ascii() || !(h.len() == 6 || h.len() == 8) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    let (r, g, b) = (byte(0)?, byte(2)?, byte(4)?);
    let a = if h.len() == 8 { byte(6)? } else { 0xff };
    Some(Color32::from_rgba_unmultiplied(r, g, b, a))
}

/// A colour as `#rrggbb`, or `#rrggbbaa` when it isn't opaque.
pub fn to_hex(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 0xff {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}
