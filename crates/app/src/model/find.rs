//! A download's row by its number.
//!
//! Numbers grow as downloads are added, and the list keeps that order: halving it finds a row in
//! 16 steps among 50,000. Walked from the top instead, one answer for each row of such a list (is
//! its file still there?) held the window for three seconds.

use super::Item;

/// Where download `id` stands in `items`.
pub fn row_at(items: &[Item], id: u64) -> Option<usize> {
    match items.binary_search_by_key(&id, |i| i.id) {
        Ok(at) => Some(at),
        // Not where the order has it: gone, or a list file whose rows were moved by hand.
        Err(_) => items.iter().position(|i| i.id == id),
    }
}

/// Download `id`'s row.
pub fn row(items: &[Item], id: u64) -> Option<&Item> {
    row_at(items, id).map(|at| &items[at])
}

/// Download `id`'s row, to change it.
pub fn row_mut(items: &mut [Item], id: u64) -> Option<&mut Item> {
    row_at(items, id).map(|at| &mut items[at])
}
