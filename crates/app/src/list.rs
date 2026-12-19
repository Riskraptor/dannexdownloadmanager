//! The download list, painted to IDM 6.42's pixels (notes/ui-spec/main-window.md "List view"),
//! with IDM's header behaviour: drag a header to reorder columns, drag a border to resize, click
//! to sort, right-click to choose columns.

use egui::{Color32, CursorIcon, Pos2, Rect, Sense, Ui, pos2};

use crate::chrome::{IconKey, ShellIcons};
use crate::scrollbar;
use crate::selection::Pick;
use crate::theme::themed;
// The list is laid out in English pixels; `fill` makes each one where it is on screen (the
// first column at the right in a right-to-left interface), as `screen` does a rect.
use crate::winui::{self, fill_l as fill, rect as screen, text_font};

mod body;
mod columns;
mod filter;
mod font;
mod header;
mod keys;
mod layout;
mod mark;
mod mouse;
mod rows;
mod state;
#[cfg(test)]
mod tests;
mod view;

use self::body::*;
pub(crate) use self::columns::*;
pub(crate) use self::filter::*;
pub(crate) use self::font::*;
pub(crate) use self::header::*;
use self::keys::*;
pub(crate) use self::layout::*;
pub(crate) use self::rows::*;
pub(crate) use self::state::*;
pub(crate) use self::view::*;

/// The column headers' height (the theme's size; 24 in the classic look).
pub fn header_h() -> f32 {
    crate::theme::metrics().list_header
}

// The active theme's colours (crate::palette, #45).
themed! {
    /// The list's border (it was #828790 in dark too): the lists' and tables' one edge.
    FRAME => list_frame;
    /// Inner ring and row background.
    BG => list;
    HEADER_BG => header;
    HEADER_SEP => header_sep;
    /// Sort indicator (an addition: IDM's header shows none).
    SORTED_BG => sorted;
    SORT_ARROW => sort_arrow;
    /// Light: the one grid colour, 1 px lines (light-main.md).
    GRID_H => list_grid;
    GRID_V_RIGHT => list_grid;
    /// Selected row (list focused): Windows' accent, as every list's (one blue across DDM), with
    /// white text and a dotted focus outline in its inverse, #ff9933.
    SELECTED => selection;
    TEXT => text;
    /// A filtered column's funnel.
    FILTER_ON => accent;
}

/// A point on screen in the list's English pixels: the pointer is read so to find the column
/// or row under it.
fn english(q: Pos2) -> Pos2 {
    pos2(winui::mx(q.x), q.y)
}
