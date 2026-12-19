//! Jobs that wait their turn, a few at a time: a thousand files finishing (a phone's photos) or
//! moved together must not start a thousand threads, or programs, at once.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, MutexGuard};

type Job = Box<dyn FnOnce() + Send>;

/// The jobs waiting, first come first served, and how many threads are at them.
pub struct Line {
    /// Its threads' name.
    name: &'static str,
    /// The most jobs at once.
    most: usize,
    state: Mutex<(usize, VecDeque<Job>)>,
}

impl Line {
    pub const fn new(name: &'static str, most: usize) -> Line {
        Line {
            name,
            most,
            state: Mutex::new((0, VecDeque::new())),
        }
    }

    /// Add `job`, and return at once: done on a thread of its own, or by the next of the line's
    /// threads that is free.
    pub fn add(&'static self, job: impl FnOnce() + Send + 'static) {
        {
            let mut s = self.lock();
            s.1.push_back(Box::new(job));
            if s.0 >= self.most {
                return;
            }
            s.0 += 1;
        }
        super::spawn_else(
            self.name,
            move || {
                while let Some(job) = self.next() {
                    // One that panics (the hook reported it) leaves the line to the others.
                    let _ = catch_unwind(AssertUnwindSafe(job));
                }
            },
            // No thread (the system out of memory): the jobs wait for the next one added.
            move || self.lock().0 -= 1,
        );
    }

    /// The next job; with none left, the thread asking is done (said under the same lock, so
    /// that a job added now starts another).
    fn next(&self) -> Option<Job> {
        let mut s = self.lock();
        let next = s.1.pop_front();
        if next.is_none() {
            s.0 -= 1;
        }
        next
    }

    fn lock(&self) -> MutexGuard<'_, (usize, VecDeque<Job>)> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[test]
    fn every_job_is_done_a_few_at_a_time() {
        static LINE: Line = Line::new("line-test", 3);
        static NOW: AtomicUsize = AtomicUsize::new(0);
        static MOST: AtomicUsize = AtomicUsize::new(0);
        let (tx, rx) = std::sync::mpsc::channel();
        for n in 0..200 {
            let tx = tx.clone();
            LINE.add(move || {
                MOST.fetch_max(NOW.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(1));
                NOW.fetch_sub(1, Ordering::SeqCst);
                let _ = tx.send(n);
            });
        }
        let mut done: Vec<i32> = (0..200)
            .map(|_| rx.recv_timeout(Duration::from_secs(30)).unwrap())
            .collect();
        done.sort_unstable();
        assert_eq!(done, (0..200).collect::<Vec<_>>());
        assert!(MOST.load(Ordering::SeqCst) <= 3);
        // Its threads done, the next job starts another.
        std::thread::sleep(Duration::from_millis(50));
        let (tx, rx) = std::sync::mpsc::channel();
        LINE.add(move || tx.send(()).unwrap());
        rx.recv_timeout(Duration::from_secs(30)).unwrap();
    }
}
