//! The Scheduler's Schedule tab: when a queue starts and stops, its days, waking the
//! computer, retries, and what happens when it is done.

use super::*;

/// Where the tab's check boxes and lines start, and how long the lines are: one column, to the
/// page's right edge.
const LEFT: f32 = 228.0;
const LINE_W: f32 = 399.0;

impl Scheduler {
    pub(super) fn schedule_page(&mut self, ui: &mut Ui, o: Pos2, wake_error: Option<&str>) {
        let p = ui.painter().clone();
        let sync = self.queues[self.selected].sync;
        let f = &mut self.forms[self.selected];
        let at = |x: f32, y: f32| o + vec2(x, y);
        // The queue's kind, shown (not chosen here): a download queue lets finished files go, a
        // synchronization queue keeps them.
        // i18n: Scheduler: the kind of queue (read-only choice): each download leaves the queue once it is finished
        winui::radio_light(ui, at(LEFT, 51.0), !sync, "Download once", !sync);
        // i18n: Scheduler: the kind of queue (read-only choice): finished downloads stay in the queue (the Synchronization queue)
        winui::radio_light(ui, at(429.0, 51.0), sync, "Keep finished files", sync);
        winui::etched_h(&p, o.x + LEFT, o.y + 71.0, LINE_W);
        winui::checkbox_light(
            ui,
            at(LEFT, 79.0),
            &mut f.start_on_startup,
            "Start when Dannex Download Manager starts",
            true,
        );
        winui::etched_h(&p, o.x + LEFT, o.y + 99.0, LINE_W);
        // A box after a caption starts where IDM has it, or after a longer translated caption,
        // as far as the page allows (`last`: its rightmost start); the caption ends in "..."
        // before it when even that is not enough.
        let after = |glyph_x: f32, caption: &str, idm: f32, last: f32| {
            let end = glyph_x + 16.0 + winui::text_width(&p, crate::i18n::t(caption)).ceil() + 6.0;
            end.clamp(idm, last.max(idm))
        };
        // The start time, the stop time and the retries share one column: after the longest of
        // their captions in this language (IDM's x 382 at least).
        let column = after(LEFT, START_AT, 382.0, 627.0 - 89.0)
            .max(after(LEFT, STOP_AT, 382.0, 627.0 - 89.0))
            .max(after(LEFT, RETRIES, 382.0, 627.0 - 89.0));
        let start_x = column;
        winui::checkbox_light_until(
            ui,
            at(LEFT, 114.0),
            &mut f.start_at_on,
            START_AT,
            true,
            Some(o.x + start_x),
        );
        let on = f.start_at_on;
        time_picker(
            ui,
            r(o, start_x, 108.0, 89.0, 24.0),
            &mut f.start_at,
            on,
            "start-at",
            &mut self.focus,
        );
        // i18n: Scheduler: start only one time, on the date that follows (a date box)
        let date_x = after(235.0, "Once on", 337.0, 627.0 - 188.0);
        let once = winui::radio_light_until(
            ui,
            at(235.0, 144.0),
            f.once,
            "Once on",
            on,
            Some(o.x + date_x),
        );
        if once.clicked() {
            f.once = true;
        }
        date_picker(
            ui,
            r(o, date_x, 141.0, 188.0, 24.0),
            &mut f.date,
            on && f.once,
            "once-at",
            &mut self.focus,
        );
        // The week's columns move right together after a longer "Repeat on", while the last one
        // still fits the page.
        let last_day = 16.0 + winui::text_width(&p, crate::i18n::t(WEEKDAYS[6])).ceil() + 4.0;
        // The days start 14 px after the caption at least (a box right after it read as part of
        // it).
        let shift = after(235.0, "Repeat on", 318.0, 627.0 - last_day - 221.0) - 310.0;
        // i18n: Scheduler: start every week on the days ticked after it (the other choice is once, on a date)
        let daily = winui::radio_light_until(
            ui,
            at(235.0, 173.0),
            !f.once,
            "Repeat on",
            on,
            Some(o.x + 310.0 + shift),
        );
        if daily.clicked() {
            f.once = false;
        }
        // The arrows between them, as in a Windows radio group.
        if let Some(i) = winui::radio_keys(ui, &[once, daily]) {
            f.once = i == 0;
        }
        let days = [
            (WEEKDAYS[0], 310.0, 173.0),
            (WEEKDAYS[1], 310.0, 189.0),
            (WEEKDAYS[2], 310.0, 205.0),
            (WEEKDAYS[3], 420.0, 173.0),
            (WEEKDAYS[4], 420.0, 189.0),
            (WEEKDAYS[5], 420.0, 205.0),
            (WEEKDAYS[6], 531.0, 173.0),
        ];
        for (i, (day, x, y)) in days.iter().enumerate() {
            // A long day name stops before the next column.
            let next = match *x as i32 {
                310 => Some(o.x + 420.0 + shift),
                420 => Some(o.x + 531.0 + shift),
                _ => None,
            };
            winui::checkbox_light_until(
                ui,
                at(*x + shift, *y),
                &mut f.days[i],
                day,
                on && !f.once,
                next,
            );
        }
        // A start that can never come says so where it is set (the queue just never ran).
        if f.start_at_on {
            let today = crate::clock::now().date_naive();
            let (bad, rc, why) = if f.once {
                (
                    f.date < today,
                    r(o, date_x, 141.0, 188.0, 24.0),
                    // i18n: tooltip on the Scheduler's date when it is in the past
                    "This date has passed: the queue will not start",
                )
            } else {
                (
                    !f.days.iter().any(|d| *d),
                    r(o, 306.0 + shift, 169.0, 321.0 - shift, 54.0),
                    // i18n: tooltip on the Scheduler's weekdays when none is ticked
                    "No day is ticked: the queue will not start",
                )
            };
            if bad {
                winui::error_frame(&p, rc);
                ui.interact(
                    rc,
                    egui::Id::unique(("start-warning", self.selected)),
                    Sense::hover(),
                )
                .on_hover_text(crate::i18n::t(why));
            }
        }
        self.wake_row(ui, o, wake_error);
        let f = &mut self.forms[self.selected];
        winui::etched_h(&p, o.x + LEFT, o.y + 227.0 + DY, LINE_W);
        let stop_x = column;
        winui::checkbox_light_until(
            ui,
            at(LEFT, 243.0 + DY),
            &mut f.stop_at_on,
            STOP_AT,
            true,
            Some(o.x + stop_x),
        );
        time_picker(
            ui,
            r(o, stop_x, 238.0 + DY, 89.0, 23.0),
            &mut f.stop_at,
            f.stop_at_on,
            "stop-at",
            &mut self.focus,
        );
        // The number box in the time boxes' column (the caption stops before it).
        let retries_x = column;
        winui::checkbox_light_until(
            ui,
            at(LEFT, 267.0 + DY),
            &mut f.retries_on,
            RETRIES,
            true,
            Some(o.x + retries_x),
        );
        winui::number_field(
            ui,
            r(o, retries_x, 260.0 + DY, 48.0, 23.0),
            &mut f.retries,
            1,
            9999,
            f.retries_on,
            LIGHT_PAGE(),
        );
        winui::etched_h(&p, o.x + LEFT, o.y + 290.0 + DY, LINE_W);
        winui::checkbox_light(
            ui,
            at(LEFT, 300.0 + DY),
            &mut f.open_on,
            // i18n: Scheduler: checkbox above a file's path: opened when the queue is done (a sound, a script, a program)
            "When done, open this file:",
            true,
        );
        winui::edit_light_on(
            ui,
            r(o, LEFT, 318.0 + DY, 356.0, 23.0),
            &mut f.open_file,
            f.open_on,
            false,
            LIGHT_PAGE(),
        );
        let browse = winui::button_light(
            ui,
            r(o, 592.0, 319.0 + DY, 21.0, 21.0),
            "...",
            if f.open_on {
                ButtonKind::Normal
            } else {
                ButtonKind::Disabled
            },
            false,
        )
        .clicked();
        if browse && f.open_on {
            // i18n: title of the file dialog picking the file the Scheduler opens when the queue is done
            let title = crate::i18n::t("Choose the file to open when the queue is done").to_owned();
            winui::start_pick(ui.ctx(), "sched-open-file", move || {
                rfd::FileDialog::new().set_title(title).pick_file()
            });
        }
        if let Some(path) = winui::picked(ui.ctx(), "sched-open-file") {
            f.open_file = path.display().to_string();
        }
        // Dial-up is hung up through Windows' rasdial; macOS and Linux have no such command.
        let hang_up = winui::checkbox_light(
            ui,
            at(LEFT, 348.0 + DY),
            &mut f.hang_up,
            crate::progress::HANG_UP,
            cfg!(windows),
        );
        winui::why_disabled(hang_up, !cfg!(windows), crate::progress::NO_DIAL_UP);
        winui::checkbox_light(
            ui,
            at(LEFT, 366.0 + DY),
            &mut f.exit,
            crate::progress::EXIT_WHEN_DONE,
            true,
        );
        // The drop-down as wide as its choices in this language need (#192), widening to the
        // left (its right end kept), up to 8 px after the caption, which stays whole.
        let caption_end = winui::checkbox_caption_end(&p, LEFT, crate::progress::TURN_OFF);
        let turn_off_w =
            winui::combo_fit_width(&p, &TurnOff::LABELS, 119.0, 627.0 - (caption_end + 8.0));
        let turn_off_x = 627.0 - turn_off_w;
        winui::checkbox_light_until(
            ui,
            at(LEFT, 384.0 + DY),
            &mut f.turn_off_on,
            crate::progress::TURN_OFF,
            true,
            Some(o.x + turn_off_x),
        );
        if let Some(i) = winui::combo_light(
            ui,
            r(o, turn_off_x, 383.0 + DY, turn_off_w, 21.0),
            &TurnOff::LABELS,
            f.turn_off,
            f.turn_off_on,
            "turn-off",
        ) {
            f.turn_off = i;
        }
        winui::checkbox_light(
            ui,
            at(246.0, 402.0 + DY),
            &mut f.force,
            crate::progress::FORCE,
            f.turn_off_on,
        );
    }

    /// "Wake the computer to run this queue" under the start time, and a line under it: when
    /// the computer will be woken, or why it can't be (#142).
    pub(super) fn wake_row(&mut self, ui: &mut Ui, o: Pos2, wake_error: Option<&str>) {
        use crate::wake::Support;
        let p = ui.painter().clone();
        let support = crate::wake::support();
        let mut q = self.queues[self.selected].clone();
        let f = &mut self.forms[self.selected];
        let can = support.can_tick();
        let enabled = f.start_at_on && can;
        // Where waking can't be, the box shows it off (the setting is kept, for a data folder
        // carried to a system that can).
        let mut shown = f.wake && can;
        let resp =
            winui::checkbox_light(ui, o + vec2(LEFT, 229.0), &mut shown, WAKE_LABEL, enabled);
        if enabled {
            f.wake = shown;
        }
        let why = if !can {
            support_reason(&support).unwrap_or("")
        } else {
            // i18n: tooltip on the Scheduler's "Wake the computer to run this queue" while "Start at" is off
            "Tick \"Start at\" first: the computer is woken for the start time"
        };
        let resp = winui::why_disabled(resp, !enabled, why);
        if enabled {
            resp.on_hover_text(crate::i18n::t(
                // i18n: tooltip on the Scheduler's "Wake the computer to run this queue"
                "The computer is woken a minute before the start time and kept awake while the queue runs. Dannex Download Manager has to be running (it can wait in the notification area).",
            ));
        }
        // The line under it: a problem (in the error colour when it stops the wake), else when
        // the computer wakes.
        let (note, link, error): (String, Option<&str>, bool) = match &support {
            Support::NeedsAdmin | Support::NoAlarm | Support::MacAdmin => (
                crate::i18n::t(support_reason(&support).unwrap_or("")).to_owned(),
                // i18n: link after why the computer can't be woken (Linux, macOS): opens the guide's page that shows how an administrator can allow it
                (support != Support::NoAlarm).then_some(crate::i18n::mark("How to allow it")),
                false,
            ),
            _ if !(f.wake && f.start_at_on) => (String::new(), None, false),
            Support::TimersOff { .. } | Support::NotOnBattery => (
                crate::i18n::t(support_reason(&support).unwrap_or("")).to_owned(),
                // i18n: link after "Windows' power options don't allow wake timers": opens Power Options' advanced settings, where it can be changed
                Some(crate::i18n::mark("Change")),
                matches!(support, Support::TimersOff { .. }),
            ),
            Support::Ready => match wake_error {
                Some(e) => (e.to_owned(), None, true),
                None => {
                    f.apply_to(&mut q);
                    let now = crate::clock::now().naive_local();
                    match crate::wake::next_start(&q.schedule, now) {
                        Some(start) => (wake_note(crate::wake::wake_for(start, now)), None, false),
                        None => (String::new(), None, false),
                    }
                }
            },
        };
        if note.is_empty() {
            return;
        }
        let (x, right, baseline) = (244.0, 627.0, 257.0);
        let lw = link.map_or(0.0, |l| {
            winui::text_width(&p, crate::i18n::t(l)).ceil() + 8.0
        });
        let room = (right - x - lw).max(0.0);
        let color = if error { winui::ERROR() } else { LIGHT_TEXT() };
        winui::fit(
            ui,
            &p,
            o.x + x,
            o.y + baseline,
            &note,
            color,
            o.x + x + room,
            "sched-wake-note",
        );
        let Some(l) = link else {
            return;
        };
        let end = x + winui::text_width(&p, &note).ceil().min(room) + 8.0;
        if winui::link(ui, &p, o.x + end, o.y + baseline, l, "sched-wake-link") {
            match support {
                #[cfg(windows)]
                Support::TimersOff { .. } | Support::NotOnBattery => {
                    crate::win32::open_power_options()
                }
                // The guide's section on it (never from an off-screen test run).
                _ if !crate::offscreen() => crate::help::open_page(
                    "queues-and-scheduler.md#wake-the-computer-to-run-a-queue",
                ),
                _ => {}
            }
        }
    }
}

/// Why the computer can't be woken, or only partly (English, translated where shown).
pub(super) fn support_reason(s: &crate::wake::Support) -> Option<&'static str> {
    use crate::wake::Support;
    Some(match s {
        Support::Ready => return None,
        Support::TimersOff { battery: true } => {
            // i18n: the Scheduler, under "Wake the computer to run this queue" (Windows): its power option "Allow wake timers" is off, on battery
            crate::i18n::mark("On battery, Windows' power options don't allow wake timers")
        }
        Support::TimersOff { battery: false } => {
            // i18n: the Scheduler, under "Wake the computer to run this queue" (Windows): its power option "Allow wake timers" is off
            crate::i18n::mark("Windows' power options don't allow wake timers")
        }
        Support::NotOnBattery => {
            // i18n: the Scheduler, under "Wake the computer to run this queue" (Windows): "Allow wake timers" is on when plugged in, off on battery
            crate::i18n::mark("Windows allows wake timers only while plugged in")
        }
        Support::NeedsAdmin => {
            // i18n: the Scheduler, under "Wake the computer to run this queue" (Linux): the computer's wake alarm can be set by an administrator only
            crate::i18n::mark("Only an administrator can allow this")
        }
        Support::NoAlarm => {
            // i18n: the Scheduler, under "Wake the computer to run this queue" (Linux): the computer has no clock chip with a wake alarm that Linux shows
            crate::i18n::mark("This computer has no wake alarm that programs can set")
        }
        Support::MacAdmin => {
            // i18n: the Scheduler, under "Wake the computer to run this queue" (macOS): scheduling a wake needs an administrator's password
            crate::i18n::mark("On macOS, only an administrator can schedule a wake")
        }
    })
}

/// "The computer will be woken on 06/11/2026 at 22:59:00", in the formats in use.
pub(super) fn wake_note(at: chrono::NaiveDateTime) -> String {
    use chrono::Timelike;
    let time = crate::regional::time_text(at.hour(), at.minute(), at.second());
    crate::i18n::fmt(
        // i18n: the Scheduler, under "Wake the computer to run this queue": when it will happen; {date} = e.g. 06/11/2026, {time} = e.g. 22:59:00
        crate::i18n::t("The computer will be woken on {date} at {time}"),
        &[
            (
                "date",
                &crate::i18n::ltr(&crate::regional::short_date(at.date())),
            ),
            ("time", &crate::i18n::ltr(&time)),
        ],
    )
}
