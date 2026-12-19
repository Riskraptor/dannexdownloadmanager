//! Link grabber's window (#37), drawn from its model (`grabber`): a search box and the buttons
//! that tick what is shown; a button per kind of file the links have (`chips`); the one list of
//! links (`list`, its rows painted by `rows`): name, size (or what looking it up found), the
//! text the page shows for it, its address; under it "Hide web pages", "Group by site" and how
//! far the look-ups have got; "Save all to"; what Download now or Add to queue would add.
//!
//! The keys: Ctrl+F the search box (Escape empties it, Enter goes back to the list), Ctrl+A
//! ticks every link shown, Ctrl+Shift+A unticks them, Ctrl+I turns them round, Alt+1 to Alt+9
//! show one kind of file (Alt+1 all), Space ticks the selected row, Delete takes it out, Left and
//! Right close and open a split archive's or a site's row, Ctrl+C copies the selected link's
//! address, Ctrl+V adds the addresses in the clipboard, Enter downloads the ticked links.

mod chips;
mod list;
mod rows;

use egui::{Pos2, Rect, Ui, vec2};

use crate::dialogs::{Outcome, window};
use crate::grabber::{Grabber, Kind};
use crate::winui::{self, ButtonKind, LIGHT_BG, LIGHT_TEXT, r};

/// The window's client size.
const W: f32 = 960.0;
const H: f32 = 604.0;
const M: f32 = 12.0;
/// The rows' tops: the search box and the tick buttons, the kinds' buttons, the list, the line
/// under it, "Save all to", the last row of buttons.
const TOP: f32 = 12.0;
const CHIPS_Y: f32 = 45.0;
const LIST_Y: f32 = 80.0;
const BUTTONS_Y: f32 = H - M - 23.0;
const SAVE_Y: f32 = BUTTONS_Y - 38.0;
const UNDER_Y: f32 = SAVE_Y - 30.0;
const LIST_H: f32 = UNDER_Y - 8.0 - LIST_Y;
const SEARCH_W: f32 = 270.0;

crate::theme::themed! {
    LIST_HEAD => header;
    LIST_LINE => table_line;
    HEADER_SEP => header_sep;
    SORTED => sorted;
    SORT_ARROW => sort_arrow;
    ACCENT => accent;
    ON_ACCENT => button_accent_text;
    CHIP => button;
    CHIP_EDGE => button_border;
    WARNING => warning;
}

/// The window: `Done(true)` for Download now, `Done(false)` for Add to queue.
pub fn show(g: &mut Grabber, ctx: &egui::Context) -> Outcome<bool> {
    window(
        ctx,
        "grabber",
        "Link grabber",
        [W, H],
        true,
        LIGHT_BG(),
        |ui, o| body(g, ui, o),
    )
}

fn body(g: &mut Grabber, ui: &mut Ui, o: Pos2) -> Outcome<bool> {
    let p = ui.painter().clone();
    // Ctrl+V: the addresses in the pasted text, as Import finds them in a file; not while a box
    // has the keys (the text goes there).
    let pasted: Option<String> = ui.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Paste(t) => Some(t.clone()),
            _ => None,
        })
    });
    if let Some(t) = pasted.filter(|_| !g.editing) {
        let found = crate::transfer::import(&t);
        // i18n: Link grabber: where links came from: the clipboard (pasted with Ctrl+V)
        let from = crate::i18n::t("Pasted").to_owned();
        let first = g.links.len();
        g.add(found, from, |_| false);
        g.may_read(first);
    }
    let keys = shortcuts(ui, g.editing);

    let searching = search_row(g, ui, o, &keys);
    chips::show(g, ui, o, keys.kind);
    list::show(
        g,
        ui,
        Rect::from_min_size(o + vec2(M, LIST_Y), vec2(W - 2.0 * M, LIST_H)),
    );
    under_list(g, ui, o);
    let saving = save_row(g, ui, o);
    g.editing = searching || saving;

    // The last row: what would be added, and the buttons.
    let (ticked, total, bytes, unknown) = g.summary();
    let mut line = crate::i18n::fmt(
        // i18n: Link grabber, under its list: {n} links ticked of {total} (the ticked ones are added)
        crate::i18n::t("{n} of {total} links ticked"),
        &[
            ("n", &crate::i18n::integer(ticked as u64)),
            ("total", &crate::i18n::integer(total as u64)),
        ],
    );
    if ticked > 0 && bytes > 0 {
        line = crate::regional::list(&[&line, &crate::dialogs::dialog_size(bytes)]);
    }
    if ticked > 0 && unknown > 0 {
        let more = crate::i18n::tn(
            unknown as u64,
            // i18n: Link grabber: after the ticked links' size: {n} of them have no size known (yet)
            "{n} of unknown size",
            "{n} of unknown size",
        );
        line = crate::regional::list(&[&line, &more]);
    }
    let any = ticked > 0;
    let kind = |default: bool| match (any, default) {
        (false, _) => ButtonKind::Disabled,
        (true, true) => ButtonKind::Default,
        (true, false) => ButtonKind::Normal,
    };
    let row = winui::buttons_light_right(
        ui,
        o,
        W - M,
        BUTTONS_Y,
        &[
            // i18n: Link grabber button: add the ticked links to the download queue without starting them
            (crate::i18n::mark("Add to queue"), kind(false)),
            // i18n: Link grabber button: download the ticked links now
            (crate::i18n::mark("Download now"), kind(true)),
            (crate::i18n::mark("Cancel"), ButtonKind::Normal),
        ],
    );
    let left = row.iter().map(|b| left_of(o, b.rect)).fold(W, f32::min);
    winui::fit(
        ui,
        &p,
        o.x + M,
        o.y + BUTTONS_Y + 15.0,
        &line,
        LIGHT_TEXT(),
        o.x + left - 12.0,
        "grabber-summary",
    );
    let (later, start, cancel) = (row[0].clicked(), row[1].clicked(), row[2].clicked());
    // Escape and Enter as in any dialog (the search box takes its own first).
    if cancel || winui::escape_pressed(ui) {
        Outcome::Closed
    } else if any && (start || winui::enter_pressed(ui)) {
        Outcome::Done(true)
    } else if any && later {
        Outcome::Done(false)
    } else {
        Outcome::Open
    }
}

/// Row 1: the search box, where the links came from, the tick buttons. True while the search
/// box has the keys.
fn search_row(g: &mut Grabber, ui: &mut Ui, o: Pos2, keys: &Keys) -> bool {
    let p = ui.painter().clone();
    let search_rc = r(o, M, TOP, SEARCH_W, 23.0);
    let mut search = g.search.clone();
    let typed = winui::edit_light(ui, search_rc, &mut search, true, false).on_hover_text(
        // i18n: Link grabber: the search box's tip. ">100 KB" and "<2 GB" are typed as they are, in any language
        crate::i18n::t("Part of a name, a text or an address, or a size: >100 KB, <2 GB"),
    );
    // i18n: what a screen reader calls Link grabber's search box
    let search_name = crate::i18n::t("Search links");
    ui.ctx()
        .accesskit_node_builder(typed.id, |n| n.set_label(search_name));
    if std::mem::take(&mut g.focus_search) || keys.find {
        typed.request_focus();
    }
    if typed.has_focus() {
        // Escape empties it first (the window closes on the next one); Enter goes to the list.
        if !search.is_empty() && winui::take_key(ui, egui::Key::Escape) {
            search.clear();
        }
        if winui::take_key(ui, egui::Key::Enter) {
            typed.surrender_focus();
        }
    }
    if search.is_empty() && !typed.has_focus() {
        // i18n: Link grabber: the empty search box's hint (Ctrl+F is its shortcut)
        let hint = crate::i18n::t("Search links (Ctrl+F)");
        winui::fit(
            ui,
            &p,
            o.x + M + 6.0,
            o.y + TOP + 16.0,
            hint,
            winui::MUTED(),
            o.x + M + SEARCH_W - 6.0,
            "grabber-search-hint",
        );
    }
    g.set_search(search);
    let ticks = winui::buttons_light_right(
        ui,
        o,
        W - M,
        TOP,
        &[
            // i18n: Link grabber button: tick every link shown
            (crate::i18n::mark("Tick all"), ButtonKind::Normal),
            // i18n: Link grabber button: untick every link shown
            (crate::i18n::mark("Tick none"), ButtonKind::Normal),
            // i18n: Link grabber button: tick the unticked links shown and untick the ticked ones
            (crate::i18n::mark("Invert"), ButtonKind::Normal),
        ],
    );
    let tips = [
        // i18n: tooltip of Link grabber's Tick all button
        crate::i18n::t("Tick every link shown (Ctrl+A)"),
        // i18n: tooltip of Link grabber's Tick none button
        crate::i18n::t("Untick every link shown (Ctrl+Shift+A)"),
        // i18n: tooltip of Link grabber's Invert button
        crate::i18n::t("Tick the links shown that aren't, untick those that are (Ctrl+I)"),
    ];
    let mut tick_left = W - M;
    for (b, tip) in ticks.iter().zip(tips) {
        b.clone().on_hover_text(tip);
        tick_left = tick_left.min(left_of(o, b.rect));
    }
    if ticks[0].clicked() || keys.all {
        g.tick_shown(true);
    }
    if ticks[1].clicked() || keys.none {
        g.tick_shown(false);
    }
    if ticks[2].clicked() || keys.invert {
        g.invert_shown();
    }
    if !g.source().is_empty() {
        let line = crate::i18n::fmt(
            // i18n: Link grabber: {source} is where the links came from ("Links from the browser", a file's name, "Pasted")
            crate::i18n::t("Source: {source}"),
            &[("source", g.source())],
        );
        winui::fit(
            ui,
            &p,
            o.x + M + SEARCH_W + 14.0,
            o.y + TOP + 16.0,
            &line,
            winui::MUTED(),
            o.x + tick_left - 12.0,
            "grabber-source",
        );
    }
    typed.has_focus()
}

/// Under the list: Hide web pages, Group by site, and how far the look-ups have got.
fn under_list(g: &mut Grabber, ui: &mut Ui, o: Pos2) {
    let p = ui.painter().clone();
    let mut hide = g.hide_pages;
    // i18n: Link grabber check box: links to web pages (HTML files) are not shown
    winui::checkbox_light(
        ui,
        o + vec2(M, UNDER_Y + 3.0),
        &mut hide,
        "Hide web pages",
        true,
    );
    g.set_hide_pages(hide);
    let after = M + 18.0 + winui::text_width(&p, crate::i18n::t("Hide web pages")) + 24.0;
    let mut grouped = g.grouped;
    winui::checkbox_light(
        ui,
        o + vec2(after, UNDER_Y + 3.0),
        &mut grouped,
        // i18n: Link grabber check box: the links shown under a row for each web site they are on
        "Group by site",
        true,
    );
    g.set_grouped(grouped);
    if !looking_up(g, ui, o) && !reading(g, o, &p) {
        whole_list(g, ui, o);
    }
}

/// Under the list, on the right, while the pages given are read for their links. False when none
/// is.
fn reading(g: &Grabber, o: Pos2, p: &egui::Painter) -> bool {
    let Some(line) = reading_text(g) else {
        return false;
    };
    winui::text_right(p, o.x + W - M, o.y + UNDER_Y + 15.0, &line, winui::MUTED());
    true
}

/// What is said while pages are read.
fn reading_text(g: &Grabber) -> Option<String> {
    let n = g.pages_to_read() as u64;
    (n > 0).then(|| {
        // i18n: Link grabber, while the web pages and the folders on servers that the person gave it ({n} of them) are read: their links and files are listed next
        let text = crate::i18n::tn(
            n,
            "Reading {n} page or folder...",
            "Reading {n} pages or folders...",
        );
        crate::i18n::fmt(&text, &[("n", &crate::i18n::integer(n))])
    })
}

/// Under the list, on the right, when the page is a playlist's or a channel's itself: every
/// video of it listed in Download video (the page shows only its first ones).
fn whole_list(g: &mut Grabber, ui: &mut Ui, o: Pos2) {
    let Some(label) = whole_list_label(g) else {
        return;
    };
    let p = ui.painter().clone();
    let w = winui::text_width(&p, crate::i18n::t(label));
    let x = o.x + W - M - w;
    if winui::link(ui, &p, x, o.y + UNDER_Y + 15.0, label, "grabber-list-page") {
        g.ask_list();
    }
}

/// What the link to the page's own list says (English); None: the page is no list.
fn whole_list_label(g: &Grabber) -> Option<&'static str> {
    Some(if g.list_page()? {
        // i18n: a link in Link grabber, when the links' page is a channel of a video site: opens Download video with every video and playlist of the channel
        crate::i18n::mark("List the whole channel")
    } else {
        // i18n: a link in Link grabber, when the links' page is a playlist of a video site: opens Download video with every video of the playlist
        crate::i18n::mark("List the whole playlist")
    })
}

/// Under the list, on the right, while links are being looked up: how many have answered.
/// False when none is.
fn looking_up(g: &Grabber, ui: &Ui, o: Pos2) -> bool {
    let (done, all) = g.look_ups();
    if !g.look_up || done >= all {
        return false;
    }
    let p = ui.painter().clone();
    let line = crate::i18n::fmt(
        // i18n: Link grabber, under its list: links being looked up (their name, size and whether they are there): {n} of {total} so far
        crate::i18n::t("Looking up sizes: {n} of {total}"),
        &[
            ("n", &crate::i18n::integer(done as u64)),
            ("total", &crate::i18n::integer(all as u64)),
        ],
    );
    let bar_w = 90.0;
    let right = W - M;
    let bar = winui::r(o, right - bar_w, UNDER_Y + 7.0, bar_w, 6.0);
    winui::meter(&p, bar, done as f32 / all.max(1) as f32);
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(250));
    let base = o.y + UNDER_Y + 15.0;
    winui::text_right(&p, o.x + right - bar_w - 8.0, base, &line, winui::MUTED());
    true
}

/// "Save all to": off, each file goes to its own category's folder (as Add URL and IDM); on,
/// every file to the folder typed or chosen. True while its box has the keys.
fn save_row(g: &mut Grabber, ui: &mut Ui, o: Pos2) -> bool {
    let p = ui.painter().clone();
    let mut on = g.save_all;
    // i18n: Link grabber check box before a folder: every ticked file is saved there (unticked, each to its category's folder)
    let caption = crate::i18n::mark("Save all to:");
    winui::checkbox_light(ui, o + vec2(M, SAVE_Y + 5.0), &mut on, caption, true);
    let bx = (M + 18.0 + winui::text_width(&p, crate::i18n::t(caption)) + 10.0).min(260.0);
    // i18n: verb: choose a folder
    let bw = winui::button_width(&p, "Browse", 73.0);
    let right = W - M;
    let mut folder = g.save_to.clone();
    let typed = winui::edit_light(
        ui,
        r(o, bx, SAVE_Y, right - bw - 8.0 - bx, 23.0),
        &mut folder,
        on,
        false,
    );
    let browse = winui::button_light(
        ui,
        r(o, right - bw, SAVE_Y + 1.0, bw, 21.0),
        "Browse",
        ButtonKind::Normal,
        false,
    )
    .clicked();
    if browse {
        let from = folder.clone();
        winui::start_pick(ui.ctx(), "grabber-folder", move || {
            rfd::FileDialog::new().set_directory(from).pick_folder()
        });
    }
    let mut chose = false;
    if let Some(dir) = winui::picked(ui.ctx(), "grabber-folder") {
        folder = dir.display().to_string();
        chose = true;
    }
    // A folder chosen is where they go.
    if chose {
        on = true;
    }
    if on != g.save_all || folder != g.save_to {
        g.save_all = on;
        g.save_to = folder;
        g.save_all_changed();
    }
    typed.has_focus()
}

/// A button's left edge on screen as an English x from the window's origin (its right in
/// right-to-left).
fn left_of(o: Pos2, rc: Rect) -> f32 {
    winui::rect(rc).left() - o.x
}

/// The window's own keys this frame.
#[derive(Default)]
struct Keys {
    find: bool,
    all: bool,
    none: bool,
    invert: bool,
    /// Alt+1 (all) to Alt+9: the kind to show.
    kind: Option<Option<Kind>>,
}

fn shortcuts(ui: &Ui, typing: bool) -> Keys {
    use egui::{Key, Modifiers};
    let mut k = Keys::default();
    ui.input_mut(|i| {
        k.find = i.consume_key(Modifiers::COMMAND, Key::F);
        if !typing {
            k.none = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::A);
            k.all = i.consume_key(Modifiers::COMMAND, Key::A);
            k.invert = i.consume_key(Modifiers::COMMAND, Key::I);
        }
        let digits = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        for (n, key) in digits.into_iter().enumerate() {
            if i.consume_key(Modifiers::ALT, key) {
                k.kind = Some(n.checked_sub(1).map(|n| Kind::ALL[n]));
            }
        }
    });
    k
}
