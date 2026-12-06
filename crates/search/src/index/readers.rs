//! The index's readers: a few connections, so a search (the window's, a phone's) never waits
//! for another one, nor for the details pane; and the results kept for a search's next pages.
//!
//! Measured at a million torrents (`bench`): a quick search asked while "2160p bluray" was
//! searched took 22.7 ms with one reader (1–2 ms alone); a next page asked of the same search
//! cost the whole search again (8 ms, 14 ms on the phone's measurements).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use rusqlite::Connection;

use super::search::{Filters, Order, Results};
use super::{Index, IndexError};

/// The readers. Each keeps its own page cache (`schema::tune`, a few megabytes); the index's
/// file is mapped once for all of them.
pub(crate) const READERS: usize = 3;

/// The searches whose results are kept for their next pages, and for how long: a page asked
/// later than that is searched again (the crawl has found more since).
const KEPT: usize = 4;
const KEPT_FOR: Duration = Duration::from_secs(60);

pub(crate) struct Reader {
    conn: Mutex<Connection>,
    /// Stops what this reader runs (a search a newer one replaces).
    interrupt: rusqlite::InterruptHandle,
    /// The search it runs now, by its generation (0: none, or one that can't be stopped): set
    /// and cleared while the reader is held, so stopping it never stops another question.
    running: Mutex<u64>,
}

impl Reader {
    pub(crate) fn new(conn: Connection) -> Reader {
        Reader {
            interrupt: conn.get_interrupt_handle(),
            conn: Mutex::new(conn),
            running: Mutex::new(0),
        }
    }
}

/// A reader held: its connection, and the search it runs marked on it.
pub(crate) struct Held<'a> {
    reader: &'a Reader,
    conn: MutexGuard<'a, Connection>,
}

impl std::ops::Deref for Held<'_> {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        &self.conn
    }
}

impl Held<'_> {
    /// Marks search `generation` as the one this reader runs (0: none).
    pub(crate) fn runs(&self, generation: u64) {
        *self.reader.running.lock().unwrap() = generation;
    }
}

/// One search's results kept.
pub(crate) struct Kept {
    text: String,
    filters: Filters,
    order: Order,
    descending: bool,
    at: Instant,
    results: Arc<Results>,
}

#[derive(Default)]
pub(crate) struct Pool {
    readers: Vec<Reader>,
    /// The reader waited for when none is free (in turn).
    next: AtomicUsize,
    kept: Mutex<VecDeque<Kept>>,
}

impl Pool {
    pub(crate) fn new(readers: Vec<Reader>) -> Pool {
        Pool {
            readers,
            ..Pool::default()
        }
    }

    /// A free reader, else the next in turn, waited for.
    pub(crate) fn hold(&self) -> Held<'_> {
        for reader in &self.readers {
            if let Ok(conn) = reader.conn.try_lock() {
                return Held { reader, conn };
            }
        }
        let reader = &self.readers[self.next.fetch_add(1, Ordering::Relaxed) % self.readers.len()];
        Held {
            reader,
            conn: reader.conn.lock().unwrap(),
        }
    }

    /// Stops every search running older than `generation`.
    pub(crate) fn stop_older(&self, generation: u64) {
        for r in &self.readers {
            let running = r.running.lock().unwrap();
            if *running != 0 && *running < generation {
                r.interrupt.interrupt();
            }
        }
    }

    /// Forgets the results kept (the index emptied).
    pub(crate) fn forget(&self) {
        self.kept.lock().unwrap().clear();
    }
}

impl Index {
    /// A page of a search: the first searched, its results kept; the next ones from the
    /// results kept while they are under a minute old (searched again past that), so a next
    /// page costs nothing and every page comes from the same answer.
    pub fn search_page(
        &self,
        first: bool,
        text: &str,
        filters: &Filters,
        order: Order,
        descending: bool,
    ) -> Result<Arc<Results>, IndexError> {
        let same = |k: &Kept| {
            k.text == text
                && k.filters == *filters
                && k.order == order
                && k.descending == descending
        };
        if !first {
            let kept = self.pool.kept.lock().unwrap();
            if let Some(k) = kept.iter().find(|k| same(k) && k.at.elapsed() < KEPT_FOR) {
                return Ok(k.results.clone());
            }
        }
        let results = Arc::new(self.search(text, filters, order, descending)?);
        let mut kept = self.pool.kept.lock().unwrap();
        kept.retain(|k| !same(k));
        kept.push_front(Kept {
            text: text.to_owned(),
            filters: filters.clone(),
            order,
            descending,
            at: Instant::now(),
            results: results.clone(),
        });
        kept.truncate(KEPT);
        Ok(results)
    }
}
