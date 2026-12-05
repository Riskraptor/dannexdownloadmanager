//! Every action instant, measured (2.3, item 21): how long a person's action takes to show its
//! result, and the guard that keeps slow work off the window's thread.
//!
//! - **The action** is a click or a key in the main window's pass, or a command from outside (the
//!   command line, the browser's host, `/show <window>`), marked at the moment the channel had it.
//! - **The result** is a window on the screen (`dialogs::keep_theme` shows it), or a view's content
//!   drawn ([`result`]: the Library's tiles, the search's results, a new row).
//! - Each result is logged as an "instant:" line: the milliseconds since the action, and the
//!   longest pass of the main window meanwhile (a pass that long is a frozen window). The lines
//!   are written at debug level, at info with `MDM_INSTANT=1` (tools/lab/instant.ps1 sets it and
//!   reads them). Never an address or a file name: the log outlives private windows.
//!
//! [`slow`] is how slow work (the disk, another program, a big encoding) says where it runs: on
//! the window's thread, during its pass, it is logged once per kind (a warning), and the tests
//! read what a path did ([`slow_work_in`]) to keep it off.

use std::cell::Cell;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// An action is matched with the results that follow it for this long; later ones are another
/// action's (or none: a window that opens by itself).
const MATCH_WITHIN: Duration = Duration::from_secs(10);

/// `MDM_INSTANT` is set: the lines are written at info level.
fn loud() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("MDM_INSTANT")
            .ok()
            .is_some_and(|v| !v.is_empty() && v != "0")
    })
}

#[derive(Clone, Debug)]
struct Action {
    what: String,
    at: Instant,
    /// The longest pass of the main window since the action.
    longest: Duration,
    /// The results logged once for it ([`result_once`]).
    reported: Vec<String>,
}

#[derive(Default)]
struct State {
    action: Option<Action>,
    /// When the pass running now began.
    pass: Option<Instant>,
    /// A download just added, whose row is the result ([`row_added`]).
    row: Option<u64>,
}

fn state() -> std::sync::MutexGuard<'static, State> {
    static S: Mutex<State> = Mutex::new(State {
        action: None,
        pass: None,
        row: None,
    });
    S.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// An action happened at `at` (a command's arrival on the channel, a click's pass).
pub fn action(what: impl Into<String>, at: Instant) {
    state().action = Some(Action {
        what: what.into(),
        at,
        longest: Duration::ZERO,
        reported: Vec::new(),
    });
}

/// A command from outside, taken at `at`: an action when it asks for something to show (a
/// window, a download handed over).
pub fn command(cmd: &mdm_ipc::Command, at: Instant) {
    let what = if let Some(show) = cmd.show.as_deref() {
        // `/show options:connection`: the window's name only says what was asked.
        format!("/show {show}")
    } else if let Some(kind) = crate::starttime::handed_over(cmd) {
        kind.to_owned()
    } else {
        return;
    };
    action(what, at);
}

/// A click or a key among this pass's input events, by name.
fn pressed(i: &egui::InputState) -> Option<&'static str> {
    i.events.iter().find_map(|e| match e {
        egui::Event::PointerButton { pressed: true, .. } => Some("click"),
        egui::Event::Key { pressed: true, .. } => Some("key"),
        _ => None,
    })
}

/// A click or a key in one of DDM's other windows (a dialog, a menu, a progress window), seen
/// as its part of the pass begins: an action, from now.
pub fn input_in(ui: &egui::Ui) {
    if let Some(what) = ui.input(pressed) {
        action(what, Instant::now());
    }
}

/// The main window's pass begins (`logic`): a click or a key in it is an action, from now.
pub fn pass_begin(ctx: &egui::Context) {
    let now = Instant::now();
    let input = ctx.input(pressed);
    let mut s = state();
    s.pass = Some(now);
    if let Some(what) = input {
        s.action = Some(Action {
            what: what.to_owned(),
            at: now,
            longest: Duration::ZERO,
            reported: Vec::new(),
        });
    }
}

/// The main window's pass is done (its windows drawn too).
pub fn pass_end() {
    let now = Instant::now();
    let mut s = state();
    if let Some(begun) = s.pass.take() {
        let took = now.saturating_duration_since(begun);
        if let Some(a) = s.action.as_mut()
            && a.longest < took
        {
            a.longest = took;
        }
    }
}

/// What `result` logs, once timed: None when no action is near enough.
fn timed(what: &str, now: Instant) -> Option<String> {
    let s = state();
    let a = s.action.as_ref()?;
    let since = now.checked_duration_since(a.at)?;
    if since > MATCH_WITHIN {
        return None;
    }
    // The pass running now counts for the longest too (a result drawn at its end).
    let running = s
        .pass
        .map_or(Duration::ZERO, |p| now.saturating_duration_since(p));
    Some(format!(
        "instant: {what} {} ms after the action ({}), longest pass {} ms",
        since.as_millis(),
        a.what,
        a.longest.max(running).as_millis()
    ))
}

/// A result is on the screen (`what`: "window \"Options\"", "the Library's tiles"): logged with
/// the time since the action that led to it.
pub fn result(what: &str) {
    if let Some(line) = timed(what, Instant::now()) {
        if loud() {
            tracing::info!("{line}");
        } else {
            tracing::debug!("{line}");
        }
    }
}

/// A view's content drawn (`what`: "the Library's tiles"), logged the first time only for its
/// action (a view drawn again at every pass is one result).
pub fn result_once(what: &str) {
    {
        let mut s = state();
        let Some(a) = s.action.as_mut() else { return };
        if a.reported.iter().any(|r| r == what) {
            return;
        }
        a.reported.push(what.to_owned());
    }
    result(what);
}

/// Download `id` was added to the list: its row drawn is the result ([`rows_drawn`]).
pub fn row_added(id: u64) {
    state().row = Some(id);
}

/// The list drew these rows (`ids`, in its order): the row added last among them is a result.
pub fn rows_drawn(ids: &[u64]) {
    let pending = state().row;
    if let Some(id) = pending
        && ids.contains(&id)
    {
        state().row = None;
        result("its row drawn");
    }
}

/// A window was shown (`dialogs::keep_theme`).
pub fn window_shown(title: &str) {
    result(&format!("window {title:?} shown"));
}

// ---- Slow work and the window's thread ------------------------------------------------------

thread_local! {
    /// This thread runs a pass of the window now ([`WindowPass`]).
    static IN_PASS: Cell<u32> = const { Cell::new(0) };
    /// The slow work done meanwhile, for the tests ([`slow_work_in`]).
    static SEEN: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// While alive, this thread runs the window's pass: slow work done meanwhile is the window's.
pub struct WindowPass(());

impl WindowPass {
    pub fn enter() -> WindowPass {
        IN_PASS.with(|c| c.set(c.get() + 1));
        WindowPass(())
    }
}

impl Drop for WindowPass {
    fn drop(&mut self) {
        IN_PASS.with(|c| c.set(c.get().saturating_sub(1)));
    }
}

/// Whether this thread runs the window's pass now.
pub fn on_window_thread() -> bool {
    IN_PASS.with(|c| c.get() > 0)
}

/// Slow work (`what`: "the list encoded", "a folder read") is about to run: on the window's
/// thread it is noted, and logged once per kind, so a freeze is found by its name.
pub fn slow(what: &'static str) {
    if !on_window_thread() {
        return;
    }
    SEEN.with(|s| s.borrow_mut().push(what));
    static WARNED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut warned = WARNED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if !warned.contains(&what) {
        warned.push(what);
        tracing::warn!("slow work on the window's thread: {what}");
    }
}

/// The slow work `f` did on the window's thread, as if run in its pass (tests).
#[cfg(test)]
pub fn slow_work_in(f: impl FnOnce()) -> Vec<&'static str> {
    SEEN.with(|s| s.borrow_mut().clear());
    {
        let _pass = WindowPass::enter();
        f();
    }
    SEEN.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A result is timed from the action before it, with the longest pass meanwhile; one long
    /// after the action is no one's.
    #[test]
    fn results_are_timed_from_their_action() {
        let t0 = Instant::now();
        action("/show options", t0);
        {
            let mut s = state();
            s.action.as_mut().unwrap().longest = Duration::from_millis(12);
        }
        let line = timed("window \"Options\" shown", t0 + Duration::from_millis(40)).unwrap();
        assert!(
            line.contains("40 ms after the action (/show options)"),
            "{line}"
        );
        assert!(line.contains("longest pass 12 ms"), "{line}");
        assert!(timed("late", t0 + MATCH_WITHIN + Duration::from_secs(1)).is_none());
    }

    /// Slow work is the window's only inside its pass.
    #[test]
    fn slow_work_is_noted_on_the_window_thread_only() {
        slow("outside");
        assert!(slow_work_in(|| {}).is_empty());
        assert_eq!(slow_work_in(|| slow("inside")), vec!["inside"]);
        assert!(!on_window_thread());
    }
}
