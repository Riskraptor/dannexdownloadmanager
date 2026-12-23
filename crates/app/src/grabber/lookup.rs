//! Looking links up (#37): each link's real name and size asked of its server, in parallel
//! (a few at once from one host), links whose names say they are files first; each answer
//! comes back on a channel and shows as it arrives.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};

use url::Url;

use super::Grabber;
use super::link::Answer;
use crate::transfer::Imported;

/// Links looked up at once, and at once from one host (a page's links are mostly on its own).
pub(super) const CHECKS: usize = 24;
pub(super) const CHECKS_PER_HOST: usize = 8;
/// How far one frame looks for the next links to look up, from the first one waiting.
const SCAN: usize = 4096;

/// The look-ups' answers' channel: each link's index and its answer.
type Answers = (Sender<(usize, Answer)>, Receiver<(usize, Answer)>);

/// The look-ups under way and their answers' channel.
pub(super) struct Lookups {
    answers: Answers,
    in_flight: usize,
    per_host: HashMap<String, usize>,
    /// Per round (names of files first, then the rest): the first link that may still wait.
    cursors: [usize; 2],
    /// How many have answered.
    pub(super) looked: usize,
    /// Since when links are being looked up, and how many: the log says how long they took.
    since: Option<std::time::Instant>,
    batch: usize,
}

impl Default for Lookups {
    fn default() -> Self {
        Lookups {
            answers: channel(),
            in_flight: 0,
            per_host: HashMap::new(),
            cursors: [0; 2],
            looked: 0,
            since: None,
            batch: 0,
        }
    }
}

impl Grabber {
    /// Links to look up now (at most `CHECKS` at once, `CHECKS_PER_HOST` from one host), names
    /// of files before the others: the caller starts each ([`Grabber::checking`]) with the
    /// link's request and sends its answer on [`Grabber::answers`].
    pub fn next_checks(&mut self) -> Vec<(usize, Url, Imported)> {
        let mut out = Vec::new();
        let mut room = CHECKS.saturating_sub(self.lookups.in_flight);
        if room == 0 || !self.look_up {
            return out;
        }
        let mut planned: HashMap<String, usize> = HashMap::new();
        for round in 0..2 {
            let first = round == 0;
            let wanted = |l: &super::Link| l.waits() && l.first_to_look_up() == first;
            let mut at = self.lookups.cursors[round];
            while at < self.links.len() && !wanted(&self.links[at]) {
                at += 1;
            }
            self.lookups.cursors[round] = at;
            for (i, l) in self.links.iter().enumerate().skip(at).take(SCAN) {
                if room == 0 {
                    return out;
                }
                if !wanted(l) {
                    continue;
                }
                let host = l.url.host_str().unwrap_or_default();
                let busy = self.lookups.per_host.get(host).copied().unwrap_or(0);
                let now = planned.entry(host.to_owned()).or_default();
                if busy + *now >= CHECKS_PER_HOST {
                    continue;
                }
                *now += 1;
                room -= 1;
                out.push((i, l.url.clone(), l.found.clone()));
            }
        }
        out
    }

    /// Link `i` is being looked up; its answer comes on [`Grabber::answers`].
    pub fn checking(&mut self, i: usize) {
        if let Some(l) = self.links.get_mut(i) {
            l.state = super::LinkState::Checking;
            let host = l.url.host_str().unwrap_or_default().to_owned();
            let lk = &mut self.lookups;
            *lk.per_host.entry(host).or_default() += 1;
            lk.in_flight += 1;
            if lk.since.is_none() {
                lk.since = Some(std::time::Instant::now());
                lk.batch = 0;
            }
            lk.batch += 1;
            self.changed();
        }
    }

    /// Link `i` is looked up after all, like any other.
    pub(super) fn look_up_again(&mut self, i: usize) {
        if let Some(l) = self.links.get_mut(i) {
            l.folder = false;
            l.state = super::LinkState::Unchecked;
            self.lookups.cursors = [0; 2];
            self.changed();
        }
    }

    /// Where a look-up sends its answer (the link's index, and what the server said).
    pub fn answers(&self) -> Sender<(usize, Answer)> {
        self.lookups.answers.0.clone()
    }

    /// How many links are looked up in all (none in the list already, none taken out, no
    /// video's page), and how many have answered.
    pub fn look_ups(&self) -> (usize, usize) {
        let all = self.links.iter().filter(|l| l.looked_up()).count();
        (self.lookups.looked.min(all), all)
    }

    /// Look-ups under way.
    pub fn looking(&self) -> bool {
        self.lookups.in_flight > 0
    }

    /// Answers that came: the server's name and size, or why the link is no file.
    pub(super) fn take_answers(&mut self) {
        let mut any = false;
        while let Ok((i, answer)) = self.lookups.answers.1.try_recv() {
            let Some(l) = self.links.get_mut(i) else {
                continue;
            };
            any = true;
            if l.state == super::LinkState::Checking {
                let host = l.url.host_str().unwrap_or_default();
                if let Some(n) = self.lookups.per_host.get_mut(host) {
                    *n = n.saturating_sub(1);
                }
                self.lookups.in_flight = self.lookups.in_flight.saturating_sub(1);
            }
            self.lookups.looked += 1;
            l.answer(answer);
            self.name_by_words(i);
            self.looked_at_page(i);
        }
        if any {
            // A new name may be another file's place on the disk.
            self.disk_due = true;
            self.changed();
            if self.lookups.in_flight == 0
                && !self.links.iter().any(super::Link::waits)
                && let Some(since) = self.lookups.since.take()
            {
                tracing::info!(
                    "link grabber: {} links looked up in {} ms",
                    self.lookups.batch,
                    since.elapsed().as_millis()
                );
            }
        }
    }
}
