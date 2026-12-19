//! What comes once the downloads are done (crate::desk::when_done), and the computer kept awake
//! until then (crate::desk::awake): what is still going looked up at every tick, and the window
//! that says what is waited for or counts down.

use std::collections::HashSet;

use super::*;
use crate::desk::when_done::{self, Going, Step, Then};
use crate::dialogs::EndAnswer;
use crate::queue::WhenDone;

impl App {
    /// A queue's, or a download's (its progress window's When done), "when done": hang up, turn
    /// the computer off, or close DDM, once nothing else is going.
    pub(super) fn when_done(&mut self, what: WhenDone) {
        if when_done::is_nothing(&what) {
            return;
        }
        match &mut self.desk.then {
            Some(then) => then.join(what),
            None => self.desk.then = Some(Then::asked(what)),
        }
    }

    /// Downloads → When all downloads are done: `when_done::CHOICES`' one.
    pub(super) fn choose_when_done(&mut self, choice: usize) {
        self.desk.then = when_done::CHOICES
            .get(choice)
            .copied()
            .flatten()
            .map(Then::chosen);
    }

    /// Its menu.
    pub(super) fn when_done_menu(&self) -> Vec<MenuEntry<Cmd>> {
        use MenuEntry::{Radio, Sep};
        let chosen = self.when_done_choice();
        let is = |k| chosen == k;
        vec![
            // i18n: Downloads → When all downloads are done: nothing special happens
            Radio("Do &nothing", Cmd::WhenAllDone(0), true, is(0)),
            Sep,
            // i18n: Downloads → When all downloads are done: DDM closes
            Radio(
                "&Close Dannex Download Manager",
                Cmd::WhenAllDone(1),
                true,
                is(1),
            ),
            // i18n: Downloads → When all downloads are done: the computer shuts down
            Radio("&Shut down", Cmd::WhenAllDone(2), true, is(2)),
            // i18n: Downloads → When all downloads are done: the computer goes to sleep
            Radio("S&leep", Cmd::WhenAllDone(3), true, is(3)),
            // i18n: Downloads → When all downloads are done: the computer hibernates
            Radio("&Hibernate", Cmd::WhenAllDone(4), true, is(4)),
        ]
    }

    /// The menu's choice that stands now, a queue's or a download's too.
    fn when_done_choice(&self) -> usize {
        let Some(then) = &self.desk.then else {
            return 0;
        };
        when_done::CHOICES
            .iter()
            .flatten()
            .position(|c| match c.turn_off {
                Some(mode) => then.what.turn_off == Some(mode),
                None => then.what.turn_off.is_none() && then.what.exit,
            })
            .map_or(0, |k| k + 1)
    }

    /// The downloads running now, and those DDM will start by itself: what a running queue still
    /// has, the ones waiting for the network, an adapter, a limit or their next try. Not a
    /// torrent that only shares, nor one watched without saving.
    fn downloads_going(&self) -> HashSet<u64> {
        let by_itself = |i: &Item| {
            i.status != Status::Complete && i.listed() && !self.stopped_by_hand.contains(&i.id)
        };
        let queued: HashSet<u64> = self
            .queues
            .iter()
            .filter(|q| q.running)
            .flat_map(|q| &q.items)
            .chain(self.net.holds.keys())
            .chain(&self.quota.held)
            .chain(&self.adapter_paused)
            .copied()
            .chain(self.auto_resume.soon())
            .collect();
        self.items
            .iter()
            .filter(|i| {
                (i.live.is_some() && i.listed()) || (queued.contains(&i.id) && by_itself(i))
            })
            .map(|i| i.id)
            .collect()
    }

    /// Work on files that outlives their downloads: an archive being extracted, a file converted,
    /// sent, moved or renamed, one a phone sends, a site being explored for its files.
    fn files_going(&self) -> bool {
        self.extracts.busy()
            || self.after.jobs.busy()
            || !self.moving.is_empty()
            || !self.renaming.is_empty()
            || !self.renaming_torrents.is_empty()
            || !self.deferred_torrent_queue.is_empty()
            || self.grabs.crawl.is_some()
            || self
                .remote
                .as_ref()
                .is_some_and(|r| r.receiving().iter().any(|v| v.rate > 0))
    }

    /// At every tick, after the downloads' figures: what is still going, the computer kept awake
    /// for it, and what comes once nothing is.
    pub(super) fn when_done_tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let going = self.downloads_going();
        let files = self.files_going();
        // What ended since the last look, and whether the person stopped all of it.
        let mut ended = self.desk.going.difference(&going).peekable();
        let by_hand = ended.peek().is_some()
            && ended.all(|id| {
                self.stopped_by_hand.contains(id) || !self.items.iter().any(|i| i.id == *id)
            });
        let coming = files || self.items.iter().any(|i| i.listed() && i.rate() > 0.0);
        let running = files || self.items.iter().any(|i| i.listed() && i.live.is_some());
        let moving = self.desk.moving.look(running, coming, now);
        let waking = self
            .queues
            .iter()
            .find(|q| q.running && q.schedule.wake)
            .map(|q| q.name.as_str());
        self.wake.keep_awake(crate::desk::awake::why(
            waking,
            moving,
            self.settings.desk.stay_awake,
        ));
        let left = Going {
            downloads: going.len() + self.desk.pretend.downloads,
            files: files || self.desk.pretend.files,
        };
        self.desk.going = going;
        let Some(then) = &mut self.desk.then else {
            return;
        };
        let step = match then.look(left, by_hand, now) {
            // Nobody could take the countdown back on a computer without a window.
            Step::Count(_) if self.headless => Step::Act,
            step => step,
        };
        let what = then.what;
        self.desk.end = Some((left, step));
        match step {
            Step::Wait => {}
            Step::Count(_) => {
                // Its window needs a pass of the main window's, minimized too.
                ctx.request_repaint_after(Duration::from_millis(250));
                ctx.request_ui_pass(egui::ViewportId::ROOT);
            }
            Step::Act => {
                self.desk.then = None;
                self.do_when_done(what, ctx);
            }
        }
    }

    fn do_when_done(&mut self, what: WhenDone, ctx: &egui::Context) {
        tracing::info!("the downloads are done: {what:?}");
        // Ends dial-up (RAS) connections; nothing happens without one. Windows only: macOS and
        // Linux have no dial-up command to call. Beside the window: it may take a while to start.
        #[cfg(windows)]
        if what.hang_up {
            crate::launch::spawn("hang-up", || {
                use std::os::windows::process::CommandExt;
                let _ = std::process::Command::new("rasdial")
                    .arg("/disconnect")
                    .creation_flags(0x0800_0000)
                    .status();
            });
        }
        match what.turn_off {
            // A server's computer isn't DDM's to turn off (and nobody could take it back).
            Some(_) if self.headless => {}
            Some(mode) => dialogs::turn_off(mode, what.force),
            None if what.exit => self.quit(ctx),
            None => {}
        }
    }

    /// The end's window: what it waits for, or the countdown.
    pub(super) fn when_done_answer(&mut self, ctx: &egui::Context) {
        let (Some(then), Some((left, step))) = (&self.desk.then, self.desk.end) else {
            self.may_open("when-done", false);
            return;
        };
        let counting = matches!(step, Step::Count(_));
        // Hanging up alone needs no word.
        let says = then.what.turn_off.is_some() || then.what.exit;
        let waits = !counting && !then.read && says && left.any();
        // What it waits for may wait for the film; the countdown may not.
        let waits = self.may_open("when-done", waits);
        let Some(then) = &mut self.desk.then else {
            return;
        };
        if !counting && !waits {
            return;
        }
        match dialogs::end_window(ctx, &then.what, left, step) {
            EndAnswer::None => {}
            EndAnswer::Read => then.read = true,
            EndAnswer::Now => then.now(Instant::now()),
            EndAnswer::TakeBack => self.desk.then = None,
        }
    }
}
