//! View → Font: how large the rows write their text, and how much taller the rows grow for it.

/// View → Font: how large the rows write their text, from the theme's own size (Normal). The
/// header keeps the theme's; the rows grow with the text, as a list view's do with its font.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FontSize {
    Small,
    #[default]
    Normal,
    Large,
    ExtraLarge,
}

impl FontSize {
    pub const ALL: [FontSize; 4] = [
        FontSize::Small,
        FontSize::Normal,
        FontSize::Large,
        FontSize::ExtraLarge,
    ];

    /// Its name in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            FontSize::Small => "small",
            FontSize::Normal => "normal",
            FontSize::Large => "large",
            FontSize::ExtraLarge => "extra-large",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.key() == key)
    }

    /// Points added to the theme's text size (11 in the classic look: 10, 11, 13, 15).
    pub fn grow(self) -> f32 {
        match self {
            FontSize::Small => -1.0,
            FontSize::Normal => 0.0,
            FontSize::Large => 2.0,
            FontSize::ExtraLarge => 4.0,
        }
    }

    /// Points added to the theme's row height. Never fewer: a file's 16-point icon and the grid
    /// line under it take the classic row whole (a list view's rows don't get lower than their
    /// icons either).
    pub fn row_grow(self) -> f32 {
        match self {
            FontSize::Small | FontSize::Normal => 0.0,
            FontSize::Large => 3.0,
            FontSize::ExtraLarge => 6.0,
        }
    }

    /// How far the text's baseline moves down in its row: the larger text stays in the middle
    /// of the taller row, the smaller one in the middle of the same row.
    pub(super) fn baseline_shift(self) -> f32 {
        match self {
            FontSize::Small => -1.0,
            FontSize::Normal => 0.0,
            FontSize::Large => 2.0,
            FontSize::ExtraLarge => 4.0,
        }
    }

    /// How far the icons move down in the taller row (to its middle).
    pub(super) fn icon_shift(self) -> f32 {
        (self.row_grow() / 2.0).floor()
    }
}

/// Read by its name; one this build doesn't know (a later DDM's size) is Normal, rather than
/// the settings it is saved with failing to read.
impl<'de> serde::Deserialize<'de> for FontSize {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let saved = <serde_json::Value as serde::Deserialize>::deserialize(d)?;
        Ok(saved
            .as_str()
            .and_then(FontSize::from_key)
            .unwrap_or_default())
    }
}
