//! What the list shows: a row (`Row`), and where the rows come from (`Rows`), each made only
//! when a frame needs it.

use super::*;

#[derive(Clone)]
pub struct Row {
    /// What the Status filter sees: Downloading, Stopped, Waiting, Complete or Error.
    pub status_group: &'static str,
    pub icon: IconKey,
    /// In a queue: the Q column shows a queue icon (IDM: stacked files).
    pub queued: bool,
    /// Finished, and its file is gone: the row is drawn fainter, its Status says why.
    pub dimmed: bool,
    pub cells: [String; COLS],
}

/// The rows a list shows, each made when it is needed: a frame makes the rows in view (and
/// those a screen reader reaches), not every row's texts. A list of 10,000 downloads took about
/// 40 ms a frame to make them all, at every frame (MDM_FRAME_STATS, framestats.rs).
pub trait Rows {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Row `i`, for `i < len()`.
    fn row(&self, i: usize) -> Row;
    /// Row `i`'s file name (all type-ahead looks at).
    fn name(&self, i: usize) -> String {
        self.row(i).cells[0].clone()
    }
}

impl Rows for Vec<Row> {
    fn len(&self) -> usize {
        Vec::len(self)
    }
    fn row(&self, i: usize) -> Row {
        self[i].clone()
    }
    fn name(&self, i: usize) -> String {
        self[i].cells[0].clone()
    }
}
