//! Options → Archives (ours, #37): extracting archives when their download completes, and what
//! becomes of them.

use super::*;

impl OptionsDialog {
    /// Archives (ours, #37): extracting archives when their download completes, what becomes
    /// of them, and Link grabber's ways.
    pub(super) fn archives(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        // i18n: Options page title: extracting downloaded archives, and Link grabber
        let title = crate::i18n::mark("Archives and Link grabber");
        header(ui, o, Icon::PageArchives, title);
        let s = &mut self.s;
        // i18n: Options → Archives: group box title
        group(ui, o, 16.0, 92.0, 392.0, 220.0, "Archives");
        winui::checkbox_light(
            ui,
            o + vec2(30.0, 108.0),
            &mut s.extract_auto,
            // i18n: Options → Archives check box (a split archive in Link grabber has its own "Extract when done")
            "Extract archives when their download completes",
            true,
        );
        winui::checkbox_light(
            ui,
            o + vec2(30.0, 130.0),
            &mut s.extract_delete,
            if cfg!(windows) {
                // i18n: Options → Archives check box
                "Then move the archives to the Recycle Bin"
            } else {
                // i18n: Options → Archives check box (Linux and macOS)
                "Then move the archives to the Trash"
            },
            true,
        );
        winui::checkbox_light(
            ui,
            o + vec2(30.0, 152.0),
            &mut s.archive_passwords_keep,
            // i18n: Options → Archives check box: the passwords typed for locked archives are kept and tried on the next ones; unticked, the ones kept are forgotten
            "Keep the passwords that open archives, and try them first",
            true,
        );
        winui::checkbox_light(
            ui,
            o + vec2(30.0, 174.0),
            &mut s.archive_test,
            // i18n: Options → Archives check box: an archive downloaded is read through, to see that nothing in it is damaged; the damaged parts of a ZIP are downloaded again by themselves
            "Test finished archives, and get a ZIP's damaged parts again",
            true,
        );
        text(
            &p,
            o.x + 30.0,
            o.y + 204.0,
            // i18n: Options → Archives: a label before the list of where extracted files go
            crate::i18n::t("What an archive holds goes:"),
            LIGHT_TEXT(),
        );
        const INTO: [&str; 3] = [
            // i18n: Options → Archives: where extracted files go
            crate::i18n::mark("Into a folder named after it, when it holds several things"),
            // i18n: Options → Archives: where extracted files go
            crate::i18n::mark("Always into a folder named after it"),
            // i18n: Options → Archives: where extracted files go
            crate::i18n::mark("Straight into the archive's folder"),
        ];
        if let Some(i) = winui::combo_light(
            ui,
            r(o, 30.0, 210.0, 364.0, 21.0),
            &INTO,
            s.extract_subfolder.min(2) as usize,
            true,
            "opt-extract-into",
        ) {
            s.extract_subfolder = i as u8;
        }
        winui::paragraph(
            &p,
            o.x + 30.0,
            o.y + 250.0,
            crate::i18n::t(
                "ZIP, 7Z, RAR, TAR, GZ and XZ; a split archive (.part1.rar, .7z.001) once\nevery volume is in. A file there already is kept: the new one is numbered.",
            ),
            LIGHT_TEXT(),
            o.x + 400.0,
            13.0,
        );
        let (rar, ink) = match &self.seven_zip {
            Some(path) => (
                crate::i18n::fmt(
                    // i18n: Options → Archives: {path} is where 7-Zip's program is
                    crate::i18n::t("7z and RAR archives are extracted by 7-Zip ({path})."),
                    &[("path", &crate::i18n::ltr(&path.display().to_string()))],
                ),
                LIGHT_TEXT(),
            ),
            None => (
                // i18n: Options → Archives, when 7-Zip isn't installed
                crate::i18n::t(
                    "7z and RAR archives need 7-Zip (7-zip.org), which isn't installed.",
                )
                .to_owned(),
                winui::ERROR(),
            ),
        };
        // On two lines where the sentence is longer (a path is cut instead, whole on hover).
        let mut lines = match self.seven_zip {
            Some(_) => vec![rar],
            None => winui::fit_lines(&p, winui::tahoma(), &rar, 370.0),
        };
        lines.truncate(2);
        let up = if lines.len() > 1 { 5.0 } else { 0.0 };
        for (k, line) in lines.iter().enumerate() {
            winui::fit(
                ui,
                &p,
                o.x + 30.0,
                o.y + 296.0 - up + 13.0 * k as f32,
                line,
                ink,
                o.x + 400.0,
                ("opt-rar-tool", k),
            );
        }
        // i18n: Options → Archives: group box title
        group(ui, o, 16.0, 324.0, 392.0, 72.0, "Link grabber");
        winui::checkbox_light(
            ui,
            o + vec2(30.0, 342.0),
            &mut s.grabber_check,
            // i18n: Options → Archives → Link grabber check box (as the browser's Download all links hands them over: each is looked up)
            "Look links up when they arrive (name, size, online)",
            true,
        );
        winui::checkbox_light(
            ui,
            o + vec2(30.0, 366.0),
            &mut s.grabber_hide_pages,
            "Hide web pages",
            true,
        );
        // The Dannex Player, where DDM installs it (Windows, macOS): got and kept up to date by
        // itself while ticked (the setup's choice first). Kept on OK, as every other setting
        // (its own file in the tools folder, `mdm_tools::mpv::set_wanted`).
        if mdm_tools::mpv::installs()
            && let Some(look) = crate::app::player::found(Some(ui.ctx()))
        {
            // i18n: Options → Archives: group box title: DDM's own video and sound player
            group(ui, o, 16.0, 404.0, 392.0, 46.0, "Dannex Player");
            let mut on = self.player_wanted.unwrap_or(look.wanted);
            if winui::checkbox_light(
                ui,
                o + vec2(30.0, 422.0),
                &mut on,
                // i18n: Options → Archives → Dannex Player: checkbox; DDM installs its player by itself and keeps it up to date
                "Install and keep up to date",
                true,
            )
            .clicked()
            {
                self.player_wanted = Some(on);
            }
        }
    }
}
