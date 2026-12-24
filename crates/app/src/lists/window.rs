//! The small window while a channel's lists are read and their videos added: which list, how many
//! videos so far, and Stop. Closed, it goes on without it.

use egui::{Pos2, Ui, pos2};

use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r};

/// What is under way, as the window shows it.
pub struct Now {
    /// The channel (or the playlist) being added.
    pub title: String,
    /// The list being read, and how many videos of it are listed so far.
    pub reading: Option<(String, u64)>,
    /// The lists left, the one being read among them.
    pub lists: usize,
    /// Videos added so far.
    pub added: u64,
    /// Seconds until a list the site refused is asked for again.
    pub again_in: Option<u64>,
}

#[derive(Default)]
pub struct ListsWindow;

const W: f32 = 430.0;

impl ListsWindow {
    /// `Done` for Stop, `Closed` for Hide.
    pub fn show(&mut self, ctx: &egui::Context, now: &Now) -> Outcome<()> {
        window(
            ctx,
            "adding-lists",
            // i18n: window title: the videos of a channel's playlists are being listed and added to the list of downloads
            "Adding the videos",
            [W, 139.0],
            false,
            winui::BG(),
            |ui, o| body(ui, o, now),
        )
    }
}

fn body(ui: &mut Ui, o: Pos2, now: &Now) -> Outcome<()> {
    let p = ui.painter().clone();
    let right = o.x + W - 11.0;
    winui::fit(
        ui,
        &p,
        o.x + 11.0,
        o.y + 24.0,
        &now.title,
        winui::TEXT(),
        right,
        "lists-title",
    );
    let line = match (&now.reading, now.again_in) {
        (Some((title, n)), _) => crate::i18n::fmt(
            // i18n: while a channel's playlists are added: the playlist being listed and how many of its videos are listed so far
            crate::i18n::t("Listing {title}: {n}"),
            &[
                ("title", &crate::i18n::isolate(title)),
                ("n", &crate::i18n::integer(*n)),
            ],
        ),
        (None, Some(secs)) => crate::i18n::fmt(
            // i18n: while a channel's playlists are added: the site refused or couldn't be reached; {time} is how long until the next try, as 1:30
            crate::i18n::t("The site didn't answer: trying again in {time}"),
            &[("time", &mdm_tools::playlist::clock(secs as f64))],
        ),
        (None, None) => crate::i18n::t("Getting ready...").to_owned(),
    };
    crate::loading::spinner(ui, pos2(winui::mx(o.x + 18.0), o.y + 43.0), 6.0);
    let rc = winui::fit(
        ui,
        &p,
        o.x + 31.0,
        o.y + 47.0,
        &line,
        winui::TEXT(),
        right,
        "lists-now",
    );
    winui::readable(ui, rc, "lists-now", &line);
    let count = crate::i18n::fmt(
        // i18n: while a channel's playlists are added: {lists} = how many playlists are left, {n} = how many videos were added to the list of downloads so far
        crate::i18n::t("Lists left: {lists}. Videos added: {n}."),
        &[
            ("lists", &crate::i18n::integer(now.lists as u64)),
            ("n", &crate::i18n::integer(now.added)),
        ],
    );
    winui::fit(
        ui,
        &p,
        o.x + 11.0,
        o.y + 68.0,
        &count,
        winui::TEXT(),
        right,
        "lists-count",
    );
    winui::fit(
        ui,
        &p,
        o.x + 11.0,
        o.y + 88.0,
        // i18n: a note in the window "Adding the videos": hiding it doesn't stop it, and closing DDM only pauses it
        crate::i18n::t("This goes on when the window is hidden, and after DDM is started again."),
        winui::MUTED(),
        right,
        "lists-note",
    );
    // i18n: button in "Adding the videos": list no more playlists (the videos added stay in the list of downloads)
    let stop = crate::i18n::mark("Stop");
    let [stop_at, hide_at] =
        winui::buttons_to_right(&p, W - 11.0, 8.0, &[(stop, 80.0), ("Hide", 80.0)], 150.0)[..]
    else {
        unreachable!("two buttons")
    };
    let stopped = winui::button(
        ui,
        r(o, stop_at.0, 107.0, stop_at.1, 21.0),
        stop,
        ButtonKind::Normal,
        false,
        None,
    )
    .clicked();
    let hidden = winui::button(
        ui,
        r(o, hide_at.0, 107.0, hide_at.1, 21.0),
        // i18n: button: close this window, what it shows goes on
        "Hide",
        ButtonKind::Default,
        false,
        None,
    )
    .clicked();
    if stopped {
        return Outcome::Done(());
    }
    if hidden || winui::escape_pressed(ui) || winui::enter_pressed(ui) {
        return Outcome::Closed;
    }
    Outcome::Open
}
