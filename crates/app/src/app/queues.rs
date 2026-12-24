//! Queues and the Scheduler: starting and stopping queues, what running queues allow at each tick,
//! the download limits, and a queue's "when done".

use super::*;

impl App {
    /// Apply what the Scheduler asks for.
    pub(super) fn scheduler_action(&mut self, a: crate::scheduler::Action) {
        use crate::scheduler::Action;
        let index = |queues: &[Queue], name: &str| queues.iter().position(|q| q.name == name);
        match a {
            Action::Apply { queues, limits } => {
                // A running queue the Scheduler deleted stops first (its downloads stay).
                for q in 0..self.queues.len() {
                    if self.queues[q].running
                        && !queues.iter().any(|n| n.name == self.queues[q].name)
                    {
                        self.stop_queue(q);
                    }
                }
                // The list showing a queue follows it to its new place (All Downloads when
                // it is gone).
                if let View::Queue(i) = self.view {
                    let name = self.queues.get(i).map(|q| q.name.clone());
                    self.view = name
                        .and_then(|n| queues.iter().position(|q| q.name == n))
                        .map_or(View::All, View::Queue);
                }
                // Running state belongs to the app, not the draft.
                let was = std::mem::replace(&mut self.queues, queues);
                for q in &mut self.queues {
                    q.runs_as(was.iter().find(|o| o.name == q.name));
                }
                self.settings.limits_on = limits.on;
                self.settings.limits_mb = limits.mb;
                self.settings.limits_hours = limits.hours;
                self.settings.limits_warn = limits.warn;
                self.settings.network.plan = limits.plan;
                self.dirty = true;
            }
            Action::Start(name) => {
                if let Some(q) = index(&self.queues, &name) {
                    self.start_queue(q);
                }
            }
            Action::Stop(name) => {
                if let Some(q) = index(&self.queues, &name) {
                    self.stop_queue(q);
                }
            }
        }
    }

    /// Queue `q` started by the person: all of it, what was paused in it too.
    pub(super) fn start_queue(&mut self, q: usize) {
        self.run_queue(q, None);
        self.tick_queues();
    }

    /// Queue `q` started for the downloads `added` to it just now (a playlist, links, a
    /// subscription's news): what else the person paused in it stays paused.
    pub(super) fn start_queue_for(&mut self, q: usize, added: &[u64]) {
        self.run_queue(q, Some(added));
        self.tick_queues();
    }

    /// Queue `q` is started anew, by hand or by its schedule: it takes up the downloads stopped by
    /// hand too, or only those `added` to it just now ([`queue::wake`]).
    fn run_queue(&mut self, q: usize, added: Option<&[u64]>) {
        if !self.queues[q].running {
            self.sound(2);
        }
        self.queues[q].run();
        queue::wake(&self.queues[q], &mut self.stopped_by_hand, added);
    }

    /// Which downloads the person stopped, noted in the list before it is written.
    pub(super) fn note_stopped_by_hand(&mut self) {
        for i in &mut self.items {
            i.by_hand = self.stopped_by_hand.contains(&i.id);
        }
    }

    /// Download `id`, stopped by hand, is started again: the queue that ended because of it goes
    /// on, and so does what comes when it is done.
    pub(super) fn queue_goes_on(&mut self, id: u64) {
        for q in 0..self.queues.len() {
            if self.queues[q].cut_short && self.queues[q].items.contains(&id) {
                self.queues[q].run();
                self.queues[q].left = vec![id];
                self.sound(2);
            }
        }
    }

    pub(super) fn stop_queue(&mut self, q: usize) {
        // Options → Sounds → "Queue processing stopped/finished": stopped by hand, by the
        // Scheduler's stop time or by Stop All, as when it finishes (`queue_done`).
        if self.queues[q].running {
            self.sound(3);
        }
        self.queues[q].halt();
        for id in self.queues[q].items.clone() {
            self.stop(id);
            // One whose site rests waits for the queue, not for the rest's end.
            self.auto_resume.forget(id);
            if let Some(item) = self.item(id) {
                item.retry = None;
            }
        }
    }

    /// Every download's standing for the queues, by id.
    pub(super) fn members(&self, now: Instant) -> std::collections::HashMap<u64, Member> {
        self.items
            .iter()
            .map(|i| (i.id, self.member_of(i, now)))
            .collect()
    }

    /// How a queue sees one of its downloads.
    pub(super) fn member_of(&self, i: &Item, now: Instant) -> Member {
        let id = i.id;
        // Waiting for the network, or for its new address: left alone until it may go (the queue
        // goes on with others).
        if i.live.is_none()
            && i.status != Status::Complete
            && (self.net.holds.contains_key(&id)
                || self.refreshing.waits.open().any(|w| w.id == id))
        {
            return Member::Held;
        }
        // Its site refused a download with its bot check, and rests.
        if i.live.is_none() && self.site_holds(i, now) {
            return Member::Held;
        }
        match i.status {
            // Stopped by hand, or a failed one handed to the browser (#376): not retried.
            Status::Stopped | Status::Error if self.stopped_by_hand.contains(&id) => {
                Member::Stopped
            }
            Status::Queued | Status::Stopped => Member::Waiting,
            Status::Downloading if self.torrent_rest.resting(id) => Member::Resting,
            Status::Downloading => Member::Running,
            Status::Complete => Member::Complete,
            Status::Error => {
                let long_ago = now.checked_sub(queue::RETRY_DELAY).unwrap_or(now);
                let (at, tries) = self.failures.get(&id).copied().unwrap_or((long_ago, 0));
                Member::Failed { at, tries }
            }
        }
    }

    /// Scheduler times, then start what running queues allow (notes/ENGINE.md §5).
    pub(super) fn tick_queues(&mut self) {
        use chrono::Datelike;
        // The local time with the offset the clock's thread keeps: asking Windows here held the
        // window for 8 s (#536). Until its first answer, schedules wait.
        if let Some(now) = crate::clock::now_known().map(|t| t.naive_local()) {
            let prev = self.clock.unwrap_or(now);
            self.clock = Some(queue::clock_from(prev, now));
            for q in 0..self.queues.len() {
                let sch = self.queues[q].schedule.clone();
                if let Some(t) = sch.start_at
                    && let Some(day) = queue::crossed(t, prev, now)
                    && sch.starts_on(
                        (day.year(), day.month(), day.day()),
                        day.weekday().num_days_from_sunday() as usize,
                    )
                    && !self.queues[q].running
                {
                    self.run_queue(q, None);
                }
                if let Some(t) = sch.stop_at
                    && queue::crossed(t, prev, now).is_some()
                {
                    self.stop_queue(q);
                }
            }
        }
        let now = Instant::now();
        self.look_at_resting(now);
        for q in 0..self.queues.len() {
            if !self.queues[q].running {
                continue;
            }
            // Each download's standing, looked up once (a linear search per queued id before).
            let members = self.members(now);
            let starts = queue::to_start(&self.queues[q], |id| member_in(&members, id), now);
            for id in starts {
                // After a site's rest one download goes first (the one just started, maybe).
                if let Some(i) = self.items.iter().find(|i| i.id == id)
                    && self.site_holds(i, now)
                {
                    continue;
                }
                // A queue's download opens no window: its progress window starts hidden (Show
                // progress, the tray) and its end opens no Download complete (atch_quiet).
                self.queue_started.insert(id);
                self.start(id, false);
            }
            let members = self.members(now);
            match queue::look(&mut self.queues[q], |id| members.get(&id).copied()) {
                queue::Stands::GoesOn => {}
                queue::Stands::Done => self.queue_done(q),
                queue::Stands::CutShort => self.sound(3),
            }
        }
        // The next wake follows the schedules (set again when they change); what keeps the
        // computer awake meanwhile is looked at with everything that runs (`when_done_tick`).
        self.wake.sync(&self.queues);
    }

    /// Torrents nobody sends anything for leave their queue place, and take one again when bytes
    /// come; their event logs say so.
    fn look_at_resting(&mut self, now: Instant) {
        let running = self
            .items
            .iter()
            .filter(|i| i.torrent.is_some() && i.live.is_some() && i.status == Status::Downloading)
            .map(|i| (i.id, i.downloaded, i.torrent_check.is_some()));
        let turns = self.torrent_rest.look(running, now);
        for (id, turn) in turns {
            if !self
                .queues
                .iter()
                .any(|q| q.running && q.items.contains(&id))
            {
                continue;
            }
            if let Some(item) = self.item(id) {
                item.note(match turn {
                    // i18n: event log entry: a torrent in a running queue has received nothing for some minutes; it keeps looking for other computers that share it, and the queue starts its next download meanwhile
                    crate::torrents::Turn::Rests => crate::i18n::t(
                        "Nobody sends it anything now: the queue goes on with the next download while this one keeps looking",
                    ),
                    // i18n: event log entry: a torrent that had received nothing for a while is downloading again
                    crate::torrents::Turn::Wakes => crate::i18n::t("Downloading again"),
                });
                self.dirty = true;
            }
        }
    }

    /// Scheduler → Download limits: stop at the limit, go on when the window has room.
    pub(super) fn check_limits(&mut self, now: Instant) {
        self.quota
            .record(now, self.items.iter().map(|i| (i.id, i.downloaded)));
        let s = &self.settings;
        let limit = u64::from(s.limits_mb.max(1)) << 20;
        let window = Duration::from_secs(u64::from(s.limits_hours.max(1)) * 3600);
        let change = if s.limits_on {
            self.quota.check(now, limit, window)
        } else if self.quota.blocked {
            self.quota.blocked = false;
            Some(false)
        } else {
            None
        };
        match change {
            Some(true) => {
                let running: Vec<u64> = self
                    .items
                    .iter()
                    .filter(|i| i.live.is_some())
                    .map(|i| i.id)
                    .collect();
                for id in running {
                    self.stop(id);
                    self.quota.held.push(id);
                }
                for id in self.quota.held.clone() {
                    if let Some(item) = self.item(id) {
                        item.status = Status::Queued;
                    }
                }
                if self.settings.limits_warn {
                    let wait = self.quota.room_in(now, limit, window);
                    self.limit_notice = Some(dialogs::LimitNotice::new(
                        self.settings.limits_mb,
                        self.settings.limits_hours,
                        wait,
                    ));
                }
                self.dirty = true;
            }
            Some(false) => {
                for id in std::mem::take(&mut self.quota.held) {
                    if let Some(item) = self.item(id) {
                        item.status = Status::Stopped;
                    }
                    self.start(id, false);
                }
                self.dirty = true;
            }
            None => {}
        }
    }

    /// A queue ran out of work: its "when done" actions (Scheduler).
    pub(super) fn queue_done(&mut self, q: usize) {
        self.sound(3);
        let sch = self.queues[q].schedule.clone();
        if let Some(path) = &sch.open_when_done {
            crate::launch::open(path);
        }
        self.when_done(sch.when_done());
    }

    /// Delete a queue of the user's (not the two built-in ones); its downloads stay in the list.
    pub(super) fn delete_queue(&mut self, q: usize) {
        if q < 2 || q >= self.queues.len() {
            return;
        }
        if self.queues[q].running {
            self.stop_queue(q);
        }
        self.queues.remove(q);
        self.grab_queue_removed(q);
        // The tree's selection follows the queues after it, and leaves the deleted one.
        self.view = match self.view {
            View::Queue(v) if v == q => View::All,
            View::Queue(v) if v > q => View::Queue(v - 1),
            v => v,
        };
        self.dirty = true;
    }
}

/// A download's standing (a gone one counts as complete: nothing to start).
pub(super) fn member_in(members: &std::collections::HashMap<u64, Member>, id: u64) -> Member {
    members.get(&id).copied().unwrap_or(Member::Complete)
}
