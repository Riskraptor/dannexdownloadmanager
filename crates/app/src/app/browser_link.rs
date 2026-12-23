//! The browsers' open lines (mdm_ipc::session, from their native hosts): Options' rules for the
//! browsers pushed as they change, so an extension goes by a change at once instead of asking
//! again on a timer, and the lines told when DDM quits (their hosts end with it, and leave
//! their program free for the setup to replace).

use std::sync::{Mutex, PoisonError};

use mdm_ipc::capture::CaptureRules;

use super::*;

/// The rules the hosts were last given.
static PUSHED: Mutex<Option<CaptureRules>> = Mutex::new(None);

/// Options' rules for the browsers, as the native host reads them from the saved list
/// (`CaptureRules::load`): the same settings, under the same names.
pub(super) fn capture_rules(s: &Settings) -> CaptureRules {
    CaptureRules {
        advanced_integration: s.advanced_integration,
        browsers: s.browsers.clone(),
        custom_browsers: s.custom_browsers.clone(),
        auto_types: s.auto_types.clone(),
        excluded_sites: s.excluded_sites.clone(),
        excluded_addresses: s.excluded_addresses.clone(),
        video_panel: s.video_panel,
        video_panel_sites: s.video_panel_sites.clone(),
        video_panel_video: s.video_panel_video,
        video_panel_audio: s.video_panel_audio,
        video_panel_min_s: s.video_panel_min_s,
        video_panel_corner: s.video_panel_corner.clone(),
        video_panel_size: s.video_panel_size.clone(),
        video_panel_look: s.video_panel_look.clone(),
        capture_opened: s.capture_opened,
        capture_min_kb: s.capture_min_kb,
        key_prevent: s.key_prevent.clone(),
        key_force: s.key_force.clone(),
        key_take: s.key_take.clone(),
        browser_menu_hidden: s.browser_menu_hidden.clone(),
        tab_sites: s.tab_sites.clone(),
        extension_offers: s.extension_offers,
        torrent_associations: s.torrent_associations,
    }
    .upgraded()
}

impl App {
    /// Options' rules pushed to the browsers' hosts when they changed: asked at every pass
    /// (building them is a few small copies), so a change made in any way (Options, the
    /// extension's own menu, the automation API) goes at once.
    pub(super) fn push_browser_rules(&self) {
        let now = capture_rules(&self.settings);
        let mut pushed = PUSHED.lock().unwrap_or_else(PoisonError::into_inner);
        if pushed.as_ref() == Some(&now) {
            return;
        }
        if let Ok(rules) = serde_json::to_value(&now) {
            // In order, beside the window: a browser's host that doesn't read holds a write up.
            static RULES: crate::launch::Line = crate::launch::Line::new("browser rules", 1);
            RULES.add(move || ipc::session::push_rules(rules));
        }
        *pushed = Some(now);
    }
}

/// DDM quits: every browser's line is told, and closed. A host that doesn't read holds DDM half a
/// second at most; its line then ends with the program.
pub(super) fn bye() {
    let (told, all_told) = std::sync::mpsc::channel();
    crate::launch::spawn("browsers' bye", move || {
        ipc::session::push_bye();
        let _ = told.send(());
    });
    let _ = all_told.recv_timeout(std::time::Duration::from_millis(500));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rules pushed are the ones the host reads from the saved list: every capture setting
    /// changed from its default, both ways agree.
    #[test]
    fn pushed_rules_are_the_saved_ones() {
        let s = Settings {
            advanced_integration: false,
            browsers: vec![("Google Chrome".into(), false), ("Opera".into(), true)],
            custom_browsers: vec![("Thorium".into(), "C:\\Thorium\\thorium.exe".into())],
            auto_types: "ZIP ISO".into(),
            excluded_sites: "a.test *.b.test".into(),
            excluded_addresses: vec!["*/nope/*".into()],
            video_panel: false,
            video_panel_sites: "tube.test".into(),
            video_panel_video: false,
            video_panel_audio: false,
            video_panel_min_s: 45,
            video_panel_corner: "bottom-left".into(),
            video_panel_size: "small".into(),
            video_panel_look: "dark".into(),
            capture_opened: false,
            capture_min_kb: 12,
            key_prevent: "shift".into(),
            key_force: "ctrl+shift".into(),
            key_take: "alt".into(),
            browser_menu_hidden: vec!["media".into()],
            tab_sites: "files.test *.host.test".into(),
            extension_offers: false,
            torrent_associations: true,
            ..Default::default()
        };
        #[derive(serde::Deserialize)]
        struct List {
            settings: CaptureRules,
        }
        let saved = serde_json::json!({ "settings": serde_json::to_value(&s).unwrap() });
        let read = serde_json::from_value::<List>(saved)
            .unwrap()
            .settings
            .upgraded();
        assert_eq!(capture_rules(&s), read);
        let d = Settings::default();
        let saved = serde_json::json!({ "settings": serde_json::to_value(&d).unwrap() });
        let read = serde_json::from_value::<List>(saved)
            .unwrap()
            .settings
            .upgraded();
        assert_eq!(capture_rules(&d), read);
    }
}
