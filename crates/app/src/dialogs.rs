//! IDM's small dialogs as separate OS windows, laid out to the pixel from
//! notes/ui-spec/dialogs.md: "Add a download", "Download File Info",
//! "Download complete". All coordinates below are client pixels from the spec.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui::{Pos2, Ui, ViewportId, vec2};
use mdm_engine::ProbeInfo;
use url::Url;

use crate::model::{self, Category};
use crate::winui::{self, ButtonKind, r};

mod add_url;
mod complete;
mod complete_many;
mod confirm;
mod file_info;
mod files;
mod folders;
mod list_copies;
mod list_trouble;
mod outside;
mod pair_ask;
mod phone_ask;
mod phone_file;
pub mod places;
mod search_ask;
mod sized;
mod speed;
mod taken;
mod turn_off;
mod viewport;

pub use self::add_url::*;
pub use self::complete::*;
pub use self::complete_many::*;
pub use self::confirm::*;
pub use self::file_info::*;
pub use self::files::*;
pub use self::folders::*;
pub use self::list_copies::*;
pub use self::list_trouble::*;
pub use self::outside::asked_outside;
pub use self::pair_ask::*;
pub use self::phone_ask::*;
pub use self::phone_file::*;
pub use self::places::{forget_place, place_as};
pub use self::search_ask::*;
pub use self::sized::{keep as keep_place, *};
pub use self::speed::*;
pub use self::taken::*;
pub use self::turn_off::*;
pub use self::viewport::*;

pub enum Outcome<T> {
    Open,
    Done(T),
    Closed,
}

#[cfg(test)]
mod tests;
