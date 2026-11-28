//! The drop lists' histories: the addresses typed into Add URL, the folders saved to.

/// The most entries a drop list keeps.
pub const HISTORY: usize = 20;

/// Put `value` first in a drop list's history: once, newest first, at most `HISTORY`.
pub fn remember(list: &mut Vec<String>, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    list.retain(|v| v != value);
    list.insert(0, value.to_owned());
    list.truncate(HISTORY);
}
