//! What comes when the downloads are done (crate::desk::when_done): the window that says what it
//! still waits for, the countdown before the computer is turned off or DDM closes, and what is
//! told when turning off fails.

use super::*;

use crate::desk::when_done::{Going, Step};
use crate::queue::{TurnOff, WhenDone};

/// What the person answered in [`end_window`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndAnswer {
    None,
    /// What it waits for was read: it goes on waiting.
    Read,
    /// The countdown needs no more waiting.
    Now,
    /// Nothing is turned off or closed.
    TakeBack,
}

/// The window for `what` comes when the downloads are done: the countdown (30 s before the
/// computer shuts down, sleeps or hibernates, 10 before DDM closes), which can be skipped or
/// taken back, or, while something is still going (`left`), what it waits for. IDM's own prompt
/// is [unknown] (lab); turning a computer off unannounced is not acceptable.
pub fn end_window(ctx: &egui::Context, what: &WhenDone, left: Going, step: Step) -> EndAnswer {
    match step {
        Step::Count(time) => countdown(ctx, what.turn_off, time),
        _ => waiting(ctx, what.turn_off, left),
    }
}

fn countdown(ctx: &egui::Context, mode: Option<TurnOff>, left: std::time::Duration) -> EndAnswer {
    // Whole sentences: the verb's form and place differ between languages.
    let sentence = match mode {
        Some(TurnOff::ShutDown) => crate::i18n::t("The computer will shut down in {n} seconds."),
        Some(TurnOff::Sleep) => crate::i18n::t("The computer will go to sleep in {n} seconds."),
        Some(TurnOff::Hibernate) => crate::i18n::t("The computer will hibernate in {n} seconds."),
        // i18n: the countdown before DDM closes by itself, once every download is done
        None => crate::i18n::t("Dannex Download Manager will close in {n} seconds."),
    };
    let now_label = match mode {
        Some(_) => crate::i18n::mark("Turn off now"),
        // i18n: button in the countdown before DDM closes by itself: close it now
        None => crate::i18n::mark("Close now"),
    };
    let out = question(
        ctx,
        "turn-off",
        "Dannex Download Manager",
        [374.0, 100.0],
        false,
        winui::LIGHT_BG(),
        |ui, o| {
            let p = ui.painter().clone();
            let black = winui::LIGHT_TEXT();
            winui::text(
                &p,
                o.x + 11.0,
                o.y + 21.0,
                // i18n: the countdown before the computer is turned off, or DDM closes: first line
                crate::i18n::t("All downloads are done."),
                black,
            );
            let line = crate::i18n::fmt(
                sentence,
                &[(
                    "n",
                    &crate::i18n::integer(left.as_secs() + u64::from(left.subsec_millis() > 0)),
                )],
            );
            winui::text(&p, o.x + 11.0, o.y + 34.0, &line, black);
            // As wide as their labels in this language (#192): a longer one pushes Cancel
            // right.
            let [now_at, cancel_at] = winui::button_row_from_left(
                &p,
                &[(now_label, 94.0, 90.0), ("Cancel", 194.0, 73.0)],
                10.0,
                363.0,
                200.0,
            )[..] else {
                unreachable!("two buttons")
            };
            let now = winui::button_light(
                ui,
                r(o, now_at.0, 63.0, now_at.1, 21.0),
                now_label,
                ButtonKind::Normal,
                false,
            )
            .clicked();
            let cancel = winui::button_light(
                ui,
                r(o, cancel_at.0, 63.0, cancel_at.1, 21.0),
                "Cancel",
                ButtonKind::Default,
                false,
            )
            .clicked();
            // Enter: Cancel, the default button.
            if cancel || winui::escape_pressed(ui) || winui::enter_pressed(ui) {
                Outcome::Closed
            } else if now {
                Outcome::Done(())
            } else {
                Outcome::Open
            }
        },
    );
    match out {
        Outcome::Open => EndAnswer::None,
        Outcome::Done(()) => EndAnswer::Now,
        Outcome::Closed => EndAnswer::TakeBack,
    }
}

/// What is still going, in a line of its own.
fn going_line(left: Going) -> String {
    if left.downloads > 0 {
        let n = left.downloads as u64;
        // i18n: under "The computer will shut down once the other downloads are done."
        return crate::i18n::tn(
            n,
            "{n} download is still going.",
            "{n} downloads are still going.",
        );
    }
    // i18n: under "The computer will shut down once the other downloads are done."
    crate::i18n::t("Files are still being extracted, converted or moved.").to_owned()
}

fn waiting(ctx: &egui::Context, mode: Option<TurnOff>, left: Going) -> EndAnswer {
    let sentence = match mode {
        Some(TurnOff::ShutDown) => {
            // i18n: a queue is done and was to turn the computer off, but other downloads still run
            crate::i18n::t("The computer will shut down once the other downloads are done.")
        }
        Some(TurnOff::Sleep) => {
            // i18n: a queue is done and was to put the computer to sleep, but other downloads still run
            crate::i18n::t("The computer will go to sleep once the other downloads are done.")
        }
        Some(TurnOff::Hibernate) => {
            // i18n: a queue is done and was to make the computer hibernate, but other downloads still run
            crate::i18n::t("The computer will hibernate once the other downloads are done.")
        }
        None => {
            // i18n: a queue is done and was to close DDM, but other downloads still run
            crate::i18n::t("Dannex Download Manager will close once the other downloads are done.")
        }
    };
    // i18n: button: the computer is not turned off (and DDM not closed) when the downloads are done
    let stay_on = crate::i18n::mark("Don't turn off");
    // i18n: button: DDM does not close by itself when the downloads are done
    let stay_open = crate::i18n::mark("Don't close");
    let not = if mode.is_some() { stay_on } else { stay_open };
    let out = question(
        ctx,
        "when-done",
        "Dannex Download Manager",
        [374.0, 112.0],
        false,
        winui::LIGHT_BG(),
        |ui, o| {
            let p = ui.painter().clone();
            let black = winui::LIGHT_TEXT();
            let lines = winui::paragraph(
                &p,
                o.x + 11.0,
                o.y + 21.0,
                sentence,
                black,
                o.x + 363.0,
                13.0,
            );
            winui::text_fit(
                &p,
                o.x + 11.0,
                o.y + 26.0 + 13.0 * lines as f32,
                &going_line(left),
                winui::MUTED(),
                o.x + 363.0,
            );
            let [ok_at, not_at] = winui::button_row_from_left(
                &p,
                &[("OK", 94.0, 73.0), (not, 177.0, 90.0)],
                10.0,
                363.0,
                200.0,
            )[..] else {
                unreachable!("two buttons")
            };
            let ok = winui::button_light(
                ui,
                r(o, ok_at.0, 75.0, ok_at.1, 21.0),
                "OK",
                ButtonKind::Default,
                false,
            )
            .clicked();
            let not = winui::button_light(
                ui,
                r(o, not_at.0, 75.0, not_at.1, 21.0),
                not,
                ButtonKind::Normal,
                false,
            )
            .clicked();
            if not {
                Outcome::Done(())
            } else if ok || winui::escape_pressed(ui) || winui::enter_pressed(ui) {
                Outcome::Closed
            } else {
                Outcome::Open
            }
        },
    );
    match out {
        Outcome::Open => EndAnswer::None,
        Outcome::Done(()) => EndAnswer::TakeBack,
        // Its title bar's × too: it only says what is coming, and the countdown asks again.
        Outcome::Closed => EndAnswer::Read,
    }
}

/// Shut down, sleep or hibernate now; `force`: don't wait for programs that hold it up.
pub fn turn_off(mode: TurnOff, force: bool) {
    // A test copy's countdown runs out like any other: the computer isn't its own.
    if crate::offscreen() {
        tracing::info!("a test copy turns nothing off ({mode:?})");
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("shutdown");
        match mode {
            TurnOff::ShutDown => cmd.args(["/s", "/t", "0"]),
            TurnOff::Hibernate => cmd.arg("/h"),
            TurnOff::Sleep => {
                if !crate::win32::sleep(force) {
                    // i18n: why the computer could not be put to sleep (fills {error})
                    tell_turn_off_failed(crate::i18n::t("Windows refused").to_owned());
                }
                return;
            }
        };
        // "Force processes to terminate": don't wait for programs that hold it up.
        if force {
            cmd.arg("/f");
        }
        // No console window flashing up (CREATE_NO_WINDOW).
        cmd.creation_flags(0x0800_0000);
        run_or_tell(cmd);
    }
    // Linux: systemd, as the desktop's own menu does; forcing ignores the programs that ask
    // to delay it (inhibitors).
    #[cfg(target_os = "linux")]
    {
        let verb = match mode {
            TurnOff::ShutDown => "poweroff",
            TurnOff::Hibernate => "hibernate",
            TurnOff::Sleep => "suspend",
        };
        let mut cmd = std::process::Command::new("systemctl");
        cmd.arg(verb);
        if force {
            cmd.arg("--ignore-inhibitors");
        }
        run_or_tell(cmd);
    }
    // macOS: through System Events, as the Apple menu does (macOS has no separate
    // hibernate: its sleep writes memory to disk as set up); apps can still object.
    #[cfg(target_os = "macos")]
    {
        let script = match mode {
            TurnOff::ShutDown => "tell application \"System Events\" to shut down",
            TurnOff::Hibernate | TurnOff::Sleep => "tell application \"System Events\" to sleep",
        };
        let mut cmd = std::process::Command::new("osascript");
        cmd.args(["-e", script]);
        run_or_tell(cmd);
        let _ = force;
    }
}

/// Run a shut down / sleep command and say when it fails (hibernation off, a program
/// holding it up): it did nothing, silently.
pub(super) fn run_or_tell(mut cmd: std::process::Command) {
    crate::launch::spawn("turn-off", move || match cmd.output() {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            let why = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            tell_turn_off_failed(if why.is_empty() {
                out.status.to_string()
            } else {
                why
            });
        }
        Err(e) => tell_turn_off_failed(e.to_string()),
    });
}

pub(super) fn tell_turn_off_failed(why: String) {
    tell(
        // i18n: title of the message when shutting down / sleep / hibernate failed
        crate::i18n::mark("Turn off computer"),
        crate::i18n::fmt(
            crate::i18n::t("The computer could not be turned off: {error}"),
            &[("error", &why)],
        ),
    );
}
