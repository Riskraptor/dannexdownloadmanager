//! Options → General → Customize DDM menu items...: the commands the browsers' right-click menu
//! shows, and the sites whose open tabs Download links from all open tabs reads.

use super::*;

/// The browsers' right-click items (`mdm_ipc::capture::MENU_ITEMS`' order), named as the
/// extension names them.
const MENU_LABELS: [&str; 6] = [
    // i18n: Options → General → Customize DDM menu items: the browser's right-click command on a link, picture, video or sound (as the browser extension names it)
    crate::i18n::mark("Download with DDM"),
    // i18n: Options → General → Customize DDM menu items: the browser's right-click command on selected text (as the browser extension names it)
    crate::i18n::mark("Download selected links with DDM"),
    // i18n: Options → General → Customize DDM menu items: the browser's right-click command on a page (as the browser extension names it)
    crate::i18n::mark("Download all links with DDM"),
    // i18n: Options → General → Customize DDM menu items: the browser's right-click command on a page (as the browser extension names it)
    crate::i18n::mark("Download all images with DDM"),
    // i18n: Options → General → Customize DDM menu items: the browser's right-click command on a page (as the browser extension names it)
    crate::i18n::mark("Download all videos and audio with DDM"),
    // i18n: Options → General → Customize DDM menu items: the browser's right-click command on a page: the links of every tab open in the browser, in one list (as the browser extension names it)
    crate::i18n::mark("Download links from all open tabs with DDM"),
];

/// A copy of the choices, kept on OK.
pub(super) struct MenuEdit {
    /// The items shown, in `MENU_LABELS`' order.
    shown: [bool; 6],
    sites: String,
}

impl MenuEdit {
    pub(super) fn from(s: &Settings) -> Self {
        let hidden = |item: &str| s.browser_menu_hidden.iter().any(|h| h == item);
        MenuEdit {
            shown: mdm_ipc::capture::MENU_ITEMS.map(|item| !hidden(item)),
            sites: s.tab_sites.clone(),
        }
    }

    pub(super) fn save(self, s: &mut Settings) {
        s.browser_menu_hidden = (mdm_ipc::capture::MENU_ITEMS.iter())
            .zip(self.shown)
            .filter(|(_, on)| !on)
            .map(|(item, _)| (*item).to_owned())
            .collect();
        s.tab_sites = self.sites.split_whitespace().collect::<Vec<_>>().join(" ");
    }
}

/// The window's client size.
pub(super) const MENU_SIZE: [f32; 2] = [400.0, 304.0];

/// Which commands the browsers' right-click menu shows (the extension builds its menu again when
/// it next asks DDM for its rules), and the sites whose tabs count as open.
pub(super) fn menu_dialog(ui: &mut Ui, o: Pos2, e: &mut MenuEdit) -> Outcome<()> {
    let p = ui.painter().clone();
    winui::text_in_window(
        ui,
        &p,
        o.x + 14.0,
        o.y + 22.0,
        // i18n: Options → General → Customize DDM menu items: over the commands to tick
        crate::i18n::t("Show these commands in the browsers' right-click menu:"),
        LIGHT_TEXT(),
    );
    for (i, (on, label)) in e.shown.iter_mut().zip(MENU_LABELS).enumerate() {
        winui::checkbox_light(ui, o + vec2(24.0, 34.0 + 20.0 * i as f32), on, label, true);
    }
    winui::text_in_window(
        ui,
        &p,
        o.x + 14.0,
        o.y + 176.0,
        // i18n: Options → General → Customize DDM menu items: over a box for web sites (example.com), for "Download links from all open tabs": with sites typed, only the tabs showing them are read
        crate::i18n::t("Open tabs to read, by site (empty: every web page open):"),
        LIGHT_TEXT(),
    );
    multiline(
        ui,
        r(o, 14.0, 183.0, 372.0, 40.0),
        &mut e.sites,
        "tab-sites",
        true,
    );
    winui::paragraph(
        &p,
        o.x + 14.0,
        o.y + 240.0,
        // i18n: Options → General → Customize DDM menu items: when the browsers' menus change
        crate::i18n::t("A browser changes its menu when you next switch to it."),
        LIGHT_TEXT(),
        o.x + 386.0,
        14.0,
    );
    ok_cancel(ui, o, 232.0, 272.0, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window opens as the settings are and keeps what is chosen in it, the sites one after
    /// another however they were typed.
    #[test]
    fn the_menu_items_and_the_tabs_sites_are_kept() {
        let mut s = Settings {
            browser_menu_hidden: vec!["images".into()],
            tab_sites: "files.test".into(),
            ..Settings::default()
        };
        let mut e = MenuEdit::from(&s);
        assert_eq!(e.shown, [true, true, true, false, true, true]);
        e.shown[5] = false;
        e.sites.push_str("\n  *.host.test ");
        e.save(&mut s);
        assert_eq!(s.browser_menu_hidden, ["images", "tabs"]);
        assert_eq!(s.tab_sites, "files.test *.host.test");
    }
}
