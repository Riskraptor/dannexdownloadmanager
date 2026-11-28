//! How a theme shapes its controls and inks its icons: [`Controls`] (text boxes, check boxes,
//! buttons, progress and scroll bars, the focus mark, the title bar) and [`IconStyle`].

/// How the outline icons (toolbar, Options pages, helpers) are inked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum IconStyle {
    /// Each icon's own two-colour gradient (the classic toolbar).
    #[default]
    Color,
    /// The text colour.
    Mono,
    /// The accent.
    Accent,
}

impl IconStyle {
    /// Its name in a theme file.
    pub fn key(self) -> &'static str {
        match self {
            IconStyle::Color => "color",
            IconStyle::Mono => "mono",
            IconStyle::Accent => "accent",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        match s {
            "color" | "colour" => Some(IconStyle::Color),
            "mono" => Some(IconStyle::Mono),
            "accent" => Some(IconStyle::Accent),
            _ => None,
        }
    }
}

/// How the shared painters draw each kind of control (#45): the classic look's are Windows 11's;
/// the style themes pick their era's. Colours and sizes still come from the palette and metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Controls {
    /// A focused text box: an accent line along its bottom (Windows 11), or its whole border in
    /// the accent (Windows 8, XP).
    pub field_focus: FieldFocus,
    /// A check box: Windows 11's (the accent filled, a light tick), or a box that keeps its
    /// inside and takes a tick in the accent (Windows 8).
    pub check: CheckLook,
    /// A progress bar: Windows 11's thin line, or a bordered bar filled (Windows 8).
    pub progress: ProgressLook,
    /// A scroll bar: Windows 11's (thin until hovered, arrows then), or arrows always shown and a
    /// square thumb the bar's width (Windows 8, the classic bars).
    pub scroll: ScrollLook,
    /// The title bar: the system's, or drawn by DDM in the theme's style (Windows only).
    pub caption: CaptionLook,
    /// The keyboard focus around a control: Windows' dotted rectangle, GNOME's rounded ring or
    /// KDE's frame.
    pub focus: FocusLook,
    /// A push button: Windows 11's, or KDE's (the edge in the accent under the pointer, the face
    /// tinted with it pressed).
    pub button: ButtonLook,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldFocus {
    Line,
    Border,
    /// GNOME: a 2-point ring inside the box, in the accent half seen through.
    Ring,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckLook {
    Fluent,
    Square,
    /// GNOME: a 2-point border at rest, the accent filled with a light tick when checked.
    Adwaita,
    /// KDE: the edge in the accent under the pointer; checked, the accent's edge, its inside
    /// tinted with it, a tick in the text's colour.
    Breeze,
    /// Windows XP: a box shaded from its top, a glow inside under the pointer, a thick tick in
    /// the checked colour; round radios with a shaded dot.
    Luna,
    /// Windows 7: a quiet box with a shaded square inside, its edge in the accent under the
    /// pointer, the tick in the check mark's colour.
    Aero,
    /// Mac OS X: a glossy box with round corners, filled with the accent's gel when checked.
    Aqua,
}

/// How a push button shows the pointer and a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonLook {
    /// Windows 11: its face lighter under the pointer, its bottom edge flattened pressed.
    Fluent,
    /// KDE: its edge in the accent under the pointer and pressed, its face tinted pressed.
    Breeze,
    /// Windows XP: a face shaded from white at its top, a dark edge, a glow inside under the
    /// pointer (`button.glow`) and on the default button (its border's colour).
    Luna,
    /// Windows 7: a glossy face, its top half lighter than the bottom, the edge in the accent
    /// under the pointer and pressed.
    Aero,
    /// Mac OS X: a gel face, round at the ends, the default button in the accent's gel.
    Aqua,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollLook {
    Overlay,
    Classic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressLook {
    Line,
    Bar,
    /// Windows XP: blocks in the bar's colour, shaded across, on a bordered track.
    Blocks,
    /// Windows 7 and Mac OS X: a glossy fill on a shaded, bordered track.
    Gloss,
}

/// A drawn title bar's look: its buttons and where the title sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptionLook {
    /// The system draws it (Windows' own frame, the window manager's elsewhere).
    System,
    /// Windows 8: a flat bar in the theme's caption colour, the title centred, flat buttons.
    Metro,
    /// GNOME's header bar: the title centred in bold, no icon, round buttons tinted at rest.
    Adwaita,
    /// KDE's title bar: the icon, the title centred, round buttons that fill with the title's
    /// colour under the pointer (Close red), their glyph then the bar's.
    Breeze,
    /// Windows XP: a shaded bar, the title in bold with a shadow, square buttons with a light
    /// edge (Close always red).
    Luna,
    /// Windows 7: a glassy bar, the title on a soft glow, glossy buttons hung from the bar's
    /// top (Close wider and red).
    Aero,
    /// Mac OS X: a shaded grey bar, the title centred, small round gel buttons whose glyphs
    /// show under the pointer.
    Aqua,
}

/// How the keyboard focus is drawn around a control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusLook {
    /// Windows: a dotted rectangle, every other pixel, in the focus ink.
    Dotted,
    /// GNOME: a 2-point ring in the focus ink, its corners the controls' radius.
    Ring,
    /// KDE: a 1-point frame in the focus ink, its corners the controls' radius.
    Frame,
}

impl Controls {
    pub const CLASSIC: Self = Self {
        field_focus: FieldFocus::Line,
        check: CheckLook::Fluent,
        progress: ProgressLook::Line,
        scroll: ScrollLook::Overlay,
        caption: CaptionLook::System,
        focus: FocusLook::Dotted,
        button: ButtonLook::Fluent,
    };

    /// Each control's key and its style's name, as a theme file writes them (`set` reads them).
    pub fn entries(&self) -> [(&'static str, &'static str); 7] {
        [
            (
                "field-focus",
                match self.field_focus {
                    FieldFocus::Line => "line",
                    FieldFocus::Border => "border",
                    FieldFocus::Ring => "ring",
                },
            ),
            (
                "check",
                match self.check {
                    CheckLook::Fluent => "fluent",
                    CheckLook::Square => "square",
                    CheckLook::Adwaita => "adwaita",
                    CheckLook::Breeze => "breeze",
                    CheckLook::Luna => "luna",
                    CheckLook::Aero => "aero",
                    CheckLook::Aqua => "aqua",
                },
            ),
            (
                "button",
                match self.button {
                    ButtonLook::Fluent => "fluent",
                    ButtonLook::Breeze => "breeze",
                    ButtonLook::Luna => "luna",
                    ButtonLook::Aero => "aero",
                    ButtonLook::Aqua => "aqua",
                },
            ),
            (
                "progress",
                match self.progress {
                    ProgressLook::Line => "line",
                    ProgressLook::Bar => "bar",
                    ProgressLook::Blocks => "blocks",
                    ProgressLook::Gloss => "gloss",
                },
            ),
            (
                "scroll",
                match self.scroll {
                    ScrollLook::Overlay => "overlay",
                    ScrollLook::Classic => "classic",
                },
            ),
            (
                "caption",
                match self.caption {
                    CaptionLook::System => "system",
                    CaptionLook::Metro => "metro",
                    CaptionLook::Adwaita => "adwaita",
                    CaptionLook::Breeze => "breeze",
                    CaptionLook::Luna => "luna",
                    CaptionLook::Aero => "aero",
                    CaptionLook::Aqua => "aqua",
                },
            ),
            (
                "focus",
                match self.focus {
                    FocusLook::Dotted => "dotted",
                    FocusLook::Ring => "ring",
                    FocusLook::Frame => "frame",
                },
            ),
        ]
    }

    /// Sets the control with this key to the style named `value`; false when either is unknown.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        match (key, value) {
            ("field-focus", "line") => self.field_focus = FieldFocus::Line,
            ("field-focus", "border") => self.field_focus = FieldFocus::Border,
            ("field-focus", "ring") => self.field_focus = FieldFocus::Ring,
            ("check", "fluent") => self.check = CheckLook::Fluent,
            ("check", "square") => self.check = CheckLook::Square,
            ("check", "adwaita") => self.check = CheckLook::Adwaita,
            ("check", "breeze") => self.check = CheckLook::Breeze,
            ("check", "luna") => self.check = CheckLook::Luna,
            ("check", "aero") => self.check = CheckLook::Aero,
            ("check", "aqua") => self.check = CheckLook::Aqua,
            ("button", "fluent") => self.button = ButtonLook::Fluent,
            ("button", "breeze") => self.button = ButtonLook::Breeze,
            ("button", "luna") => self.button = ButtonLook::Luna,
            ("button", "aero") => self.button = ButtonLook::Aero,
            ("button", "aqua") => self.button = ButtonLook::Aqua,
            ("progress", "line") => self.progress = ProgressLook::Line,
            ("progress", "bar") => self.progress = ProgressLook::Bar,
            ("progress", "blocks") => self.progress = ProgressLook::Blocks,
            ("progress", "gloss") => self.progress = ProgressLook::Gloss,
            ("scroll", "overlay") => self.scroll = ScrollLook::Overlay,
            ("scroll", "classic") => self.scroll = ScrollLook::Classic,
            ("caption", "system") => self.caption = CaptionLook::System,
            ("caption", "metro") => self.caption = CaptionLook::Metro,
            ("caption", "adwaita") => self.caption = CaptionLook::Adwaita,
            ("caption", "breeze") => self.caption = CaptionLook::Breeze,
            ("caption", "luna") => self.caption = CaptionLook::Luna,
            ("caption", "aero") => self.caption = CaptionLook::Aero,
            ("caption", "aqua") => self.caption = CaptionLook::Aqua,
            ("focus", "dotted") => self.focus = FocusLook::Dotted,
            ("focus", "ring") => self.focus = FocusLook::Ring,
            ("focus", "frame") => self.focus = FocusLook::Frame,
            _ => return false,
        }
        true
    }
}
