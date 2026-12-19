//! Which downloads the small window lists: those that run, and those that ran until a moment ago.

use std::time::{Duration, Instant};

use crate::model::{Item, Status};

/// How long a download that stopped, finished or failed stays listed.
const ENDED: Duration = Duration::from_secs(60);

/// How a download stands, as far as the small window tells them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Running,
    Paused,
    Done,
    Failed,
}

impl State {
    pub fn of(i: &Item) -> State {
        match i.status {
            _ if i.live.is_some() => State::Running,
            Status::Complete => State::Done,
            Status::Error => State::Failed,
            _ => State::Paused,
        }
    }
}

/// A download seen running while the window is there.
#[derive(Debug)]
struct Seen {
    id: u64,
    state: State,
    /// Since when it is in that state.
    since: Instant,
    /// Paused in the window: it waits there to go on.
    here: bool,
}

#[derive(Debug, Default)]
pub struct Follow {
    seen: Vec<Seen>,
}

impl Follow {
    /// What to list of `all` (the list's downloads, in its order) at `now`: those that run, those
    /// that ended a moment ago, and those paused here. In the list's order, so that one stays under
    /// the pointer that paused it.
    pub fn look(
        &mut self,
        now: Instant,
        all: impl Iterator<Item = (u64, State)>,
    ) -> Vec<(u64, State)> {
        let mut shown = Vec::new();
        for (id, state) in all {
            match self.seen.iter_mut().find(|s| s.id == id) {
                Some(s) => {
                    if s.state != state {
                        // Pausing takes a moment: the mark stays until it has run again.
                        s.here &= s.state == State::Running && state == State::Paused;
                        (s.state, s.since) = (state, now);
                    }
                    let ended = now.saturating_duration_since(s.since) >= ENDED;
                    if state != State::Running && !s.here && ended {
                        continue;
                    }
                }
                None if state == State::Running => self.seen.push(Seen {
                    id,
                    state,
                    since: now,
                    here: false,
                }),
                None => continue,
            }
            shown.push((id, state));
        }
        self.seen
            .retain(|s| shown.iter().any(|(id, _)| *id == s.id));
        shown
    }

    /// Download `id` (none: every one that runs) is being paused in the window.
    pub fn paused_here(&mut self, id: Option<u64>) {
        for s in &mut self.seen {
            s.here |= s.state == State::Running && id.is_none_or(|id| id == s.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::State::*;
    use super::*;

    fn ids(f: &mut Follow, now: Instant, all: &[(u64, State)]) -> Vec<u64> {
        let shown = f.look(now, all.iter().copied());
        shown.into_iter().map(|(id, _)| id).collect()
    }

    /// The running downloads in the list's order; one that ended stays a minute, one that was
    /// never seen running isn't listed, and one gone from the list is gone here.
    #[test]
    fn lists_what_runs_and_what_just_ended() {
        let (mut f, t) = (Follow::default(), Instant::now());
        let after = |s: u64| t + Duration::from_secs(s);
        let all = [(1, Running), (2, Paused), (3, Running)];
        assert_eq!(ids(&mut f, t, &all), [1, 3]);
        let all = [(1, Done), (2, Paused), (3, Running)];
        assert_eq!(ids(&mut f, after(5), &all), [1, 3]);
        let all = [(1, Done), (2, Paused), (3, Failed)];
        assert_eq!(ids(&mut f, after(66), &all), [3]);
        assert!(ids(&mut f, after(67), &[(1, Done), (2, Paused)]).is_empty());
        assert!(f.seen.is_empty(), "nothing is kept of what isn't listed");
    }

    /// One paused in the window waits in it however long; paused elsewhere, it goes after a minute.
    #[test]
    fn one_paused_here_waits_here() {
        let (mut f, t) = (Follow::default(), Instant::now());
        let after = |s: u64| t + Duration::from_secs(s);
        ids(&mut f, t, &[(1, Running), (2, Running)]);
        f.paused_here(Some(1));
        // It stops a moment after it was asked to.
        assert_eq!(ids(&mut f, after(1), &[(1, Running), (2, Paused)]), [1, 2]);
        assert_eq!(ids(&mut f, after(2), &[(1, Paused), (2, Paused)]), [1, 2]);
        assert_eq!(ids(&mut f, after(600), &[(1, Paused), (2, Paused)]), [1]);
        // It goes on, and is paused in the main window: no longer this window's.
        assert_eq!(ids(&mut f, after(601), &[(1, Running)]), [1]);
        assert_eq!(ids(&mut f, after(602), &[(1, Paused)]), [1]);
        assert!(ids(&mut f, after(700), &[(1, Paused)]).is_empty());
        // Pause all marks those that ran.
        ids(&mut f, after(701), &[(1, Running), (2, Running)]);
        f.paused_here(None);
        let all = [(1, Paused), (2, Paused)];
        ids(&mut f, after(702), &all);
        assert_eq!(ids(&mut f, after(1800), &all), [1, 2]);
    }
}
