//! How DDM's windows behave around the person: waiting while something else fills the screen
//! (`hold`), finished downloads told together or later (`finish`), what comes once all are done
//! (`when_done`) and the computer kept awake until then (`awake`), and what is kept of all that
//! in the settings.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub mod awake;
pub mod back;
pub mod finish;
pub mod hold;
pub mod when_done;

/// What the window keeps of all that while it runs (`App::desk`).
#[derive(Default)]
pub struct Desk {
    /// Whether windows that open by themselves wait now.
    pub hold: hold::Hold,
    /// Those that did open (by name): they stay open however busy the person gets.
    pub open: std::collections::HashSet<&'static str>,
    /// The finished downloads no window has told yet, and the window that tells several.
    pub finished: finish::Finished,
    pub many: Option<crate::dialogs::CompleteMany>,
    /// What comes once the downloads are done, and where it stood at the last look.
    pub then: Option<when_done::Then>,
    pub end: Option<(when_done::Going, when_done::Step)>,
    /// The downloads going at the last look, and whether any gets somewhere.
    pub going: std::collections::HashSet<u64>,
    pub moving: awake::Moving,
    /// Counted as still going in a test copy's pictures (`/show when-done:wait`).
    pub pretend: when_done::Going,
    /// DDM's end is done (`App::finish`): saved, everything stopped.
    pub ended: bool,
    /// The main window as it comes back from the notification area.
    pub back: back::Back,
    /// The list's Length column, filled in.
    pub lengths: crate::app::Lengths,
    /// The clipboard asked for its links: for what, and since when.
    pub clip: Option<(
        crate::app::ClipAsk,
        crate::clipboard::Prefill,
        std::time::Instant,
    )>,
    /// Link grabber's magnet links, on their way into the list.
    pub magnets: crate::app::Magnets,
    /// Tasks → Export / Import → DDM settings, open.
    pub settings_out: Option<crate::settingsdlg::Export>,
    pub settings_in: Option<crate::settingsdlg::Review>,
    /// Downloads dragged from the list, until they are let go.
    pub rows: Option<crate::app::RowDrag>,
    /// Files dragged out of DDM, told of as they are moved.
    pub dragged: Vec<crate::app::DraggedOut>,
    /// Where in the toolbar the keys are.
    pub toolbar: crate::chrome::ToolbarKeys,
    /// The small window of the running downloads, and when it last went: a click on the
    /// notification-area icon takes its focus, which closes it before the click comes in.
    pub small: Option<crate::smallwin::Small>,
    pub small_shut: Option<std::time::Instant>,
    /// The icon's last double click: a single click comes in after it too.
    pub icon_double: Option<std::time::Instant>,
    /// The keys that show or hide DDM, listened for, and the window that chooses them.
    pub listening: Option<crate::hotkey::Listening>,
    pub show_key: Option<crate::hotkeydlg::ShowKey>,
}

impl Desk {
    /// At DDM's start, with its settings.
    pub fn new(settings: &crate::settings::Settings) -> Self {
        crate::dialogs::places::load(&settings.desk.places);
        Desk {
            finished: finish::Finished::at_start(),
            ..Default::default()
        }
    }

    /// Download `id` is gone: no window tells of it any more.
    pub fn forget(&mut self, id: u64) {
        self.finished.forget(id);
        if let Some(many) = &mut self.many {
            many.forget(id);
            if many.rows.is_empty() {
                self.many = None;
            }
        }
    }

    /// Every finished download some window is to tell of, to follow a move, a rename or a check.
    pub fn each_finished(&mut self) -> impl Iterator<Item = &mut finish::Told> {
        let rows = self.many.iter_mut().flat_map(|m| m.rows.iter_mut());
        self.finished.each().chain(rows)
    }
}

/// The settings of DDM's windows and list (in `Settings`, flattened).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeskSettings {
    /// Options → Downloads → DDM's windows: those that open by themselves wait while a program
    /// is full screen, during a presentation and while the computer is locked.
    #[serde(rename = "windows_wait")]
    pub wait: bool,
    /// Download complete → Later: the downloads put off, and until when.
    #[serde(rename = "complete_later", skip_serializing_if = "Option::is_none")]
    pub later: Option<finish::Later>,
    /// Where windows were left, by name (`dialogs::places`).
    #[serde(rename = "window_places", skip_serializing_if = "BTreeMap::is_empty")]
    pub places: BTreeMap<String, [i32; 4]>,
    /// The progress window opens with its details shown, as the last one was left.
    pub progress_details: bool,
    /// Options → Downloads: the computer doesn't go to sleep while anything downloads.
    pub stay_awake: bool,
    /// View → Details pane: what is known of the chosen download beside the list, and how wide.
    pub list_pane: bool,
    pub list_pane_width: u32,
    /// It opens by itself while the chosen torrent is a film, to show its picture and story;
    /// closed there, it stays closed.
    pub list_pane_films: bool,
    /// Downloads → Statistics → Count my downloads.
    #[serde(rename = "statistics_on")]
    pub statistics: bool,
    /// View → Small window: it is there, and over the other windows (its pin).
    pub small_window: bool,
    pub small_on_top: bool,
    /// View → DDM tray icon: a click on the icon shows the running downloads in that window.
    pub tray_downloads: bool,
    /// View → DDM tray icon: the keys that show or hide DDM from any program
    /// (`hotkey::Keys::saved`); empty: none.
    pub show_key: String,
}

impl Default for DeskSettings {
    fn default() -> Self {
        DeskSettings {
            wait: true,
            later: None,
            places: BTreeMap::new(),
            progress_details: true,
            stay_awake: true,
            list_pane: false,
            list_pane_width: crate::listpane::WIDTH,
            list_pane_films: true,
            statistics: true,
            small_window: false,
            small_on_top: true,
            tray_downloads: false,
            show_key: String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    /// A settings file from before these settings loads with their defaults, and one with a
    /// part of them keeps it.
    #[test]
    fn older_settings_files_load() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.desk, DeskSettings::default());
        let s: Settings =
            serde_json::from_str(r#"{"windows_wait":false,"window_places":{"grabber":[1,2,3,4]}}"#)
                .unwrap();
        assert!(!s.desk.wait);
        assert_eq!(s.desk.places["grabber"], [1, 2, 3, 4]);
        let again: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(again, s);
    }
}
