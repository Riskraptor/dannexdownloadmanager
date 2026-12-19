//! Whether a font file can be drawn with. A system can name one that can't: a bitmap font
//! fontconfig prefers, a Type 1 font, a file whose copy stopped halfway. egui ends the program on
//! a font it is given and can't read, so each file is looked at once, as it is read, and one that
//! can't be used is passed over for the next.

use std::path::Path;

use skrifa::MetadataProvider as _;
use skrifa::raw::TableProvider as _;

/// The font file at `path`, when DDM can draw with it.
pub fn read_font(path: &Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    if usable(&bytes) {
        return Some(bytes);
    }
    tracing::warn!(
        "the font {} can't be drawn with: passed over",
        path.display()
    );
    None
}

/// Whether the first face of `bytes` is whole, as the parser egui reads fonts with sees it, and
/// has glyphs egui draws: outlines or colour ones, not bitmaps only.
pub(super) fn usable(bytes: &[u8]) -> bool {
    let Ok(font) = skrifa::FontRef::from_index(bytes, 0) else {
        return false;
    };
    // A file cut short lists its tables at the start, and they aren't all there.
    let whole = font
        .table_directory
        .table_records()
        .iter()
        .all(|t| font.table_data(t.tag()).is_some());
    whole
        && font.head().is_ok_and(|h| h.units_per_em() > 0)
        && font.hhea().is_ok()
        && font.maxp().is_ok()
        && font.cmap().is_ok()
        && (font.outline_glyphs().format().is_some()
            || font.colr().is_ok()
            || font.sbix().is_ok()
            || font.cbdt().is_ok())
}
