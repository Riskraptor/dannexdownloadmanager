//! The room on the drive the file goes to, in the right column under its size: what is free, and
//! in red that the file won't fit or that DDM can't save in that folder, the whole reason on hover.

use super::*;
use crate::space::Fit;

impl FileInfo {
    /// `o` moved as far as the column is in a window made wider.
    pub(super) fn room(&mut self, ui: &mut Ui, o: Pos2, wid: &str) {
        let dest = self.dest();
        let Some(folder) = dest.parent().filter(|f| f.is_absolute()) else {
            return;
        };
        self.space
            .ask(&self.rt, ui.ctx(), folder.to_owned(), self.early);
        let size = match &self.info {
            // Running already, it has its room (the engine looked), and part of the drive is its.
            Some(Ok(info)) if self.early.is_none() => info.size.unwrap_or_default(),
            _ => 0,
        };
        let (short, why) = match self.space.fit(folder, size, size) {
            Fit::Unknown => return,
            Fit::Fits(free) => {
                // The figure stays with its unit where the line takes two.
                let size = dialog_size(free).replace(' ', "\u{a0}");
                let free = crate::i18n::fmt(
                    // i18n: Download File Info, under the file's size: the free space on the drive it goes to; {free} is a size, "120 GB" (short: the column is about 90 pixels wide)
                    crate::i18n::t("{free} free"),
                    &[("free", &size)],
                );
                (free, None)
            }
            // i18n: Download File Info, under the file's size: the file won't fit on the drive, the whole reason on hover (short: the column is about 90 pixels wide)
            Fit::Refused(why) => (crate::i18n::t("Won't fit").to_owned(), Some(why)),
            // i18n: Download File Info, under the file's size: DDM can't write in the folder chosen, the whole reason on hover (short: the column is about 90 pixels wide)
            Fit::Locked(why) => (crate::i18n::t("Can't save here").to_owned(), Some(why)),
        };
        let p = ui.painter().clone();
        let ink = match why {
            Some(_) => winui::ERROR(),
            None => winui::MUTED(),
        };
        // Under Preview's place, in two lines where a language needs them.
        let mut at = egui::Rect::NOTHING;
        let mut cut = false;
        for (i, line) in winui::fit_lines(&p, winui::tahoma(), &short, SIZE_COLUMN)
            .iter()
            .enumerate()
        {
            let shown = winui::ellipsize(&p, &winui::tahoma(), line, SIZE_COLUMN);
            cut |= shown != *line;
            let x = o.x + 515.0 - winui::text_width(&p, &shown) / 2.0;
            let y = o.y + 155.0 + 14.0 * i as f32;
            at = at.union(winui::text(&p, x, y, &shown, ink));
        }
        if why.is_some() || cut {
            winui::copyable(ui, at, (wid, "room"), &why.unwrap_or(short), true);
        }
    }
}
