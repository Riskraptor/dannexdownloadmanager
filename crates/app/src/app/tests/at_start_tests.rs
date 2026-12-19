//! What DDM does once with the list it read at start (`app/at_start.rs`).

use super::*;
use crate::app::at_start::{add_back, cant_save as cant, take_progress};

fn row(id: u64, dest: &str, status: Status) -> Item {
    let url = format!("http://files.test/{id}/file.zip").parse().unwrap();
    let mut i = Item::new(id, url, dest.into(), Category::General);
    i.status = status;
    i.size = Some(10);
    i
}

/// The progress read from the drives goes to the rows that haven't finished; one without an
/// answer keeps the figures it was saved with.
#[test]
fn progress_found_on_a_drive_goes_to_its_unfinished_rows() {
    let mut items = [
        row(1, "a.zip", Status::Stopped),
        row(2, "b.zip", Status::Complete),
        row(3, "c.zip", Status::Queued),
    ];
    items[2].downloaded = 4;
    take_progress(
        &mut items,
        vec![(1, 7, Some(20)), (2, 0, None), (9, 1, None)],
    );
    let figures: Vec<_> = items.iter().map(|i| (i.downloaded, i.size)).collect();
    assert_eq!(figures, [(7, Some(20)), (0, Some(10)), (4, Some(10))]);
}

/// Downloads of a list put aside come back under numbers of their own, each once.
#[test]
fn downloads_brought_back_get_numbers_of_their_own() {
    let mut items = vec![row(1, "a.zip", Status::Stopped)];
    let mut next_id = 2;
    let mut other = row(1, "other.zip", Status::Queued);
    other.url = "http://files.test/other.zip".parse().unwrap();
    add_back(
        &mut items,
        &mut next_id,
        vec![row(1, "a.zip", Status::Stopped), other],
    );
    let ids: Vec<u64> = items.iter().map(|i| i.id).collect();
    assert_eq!((ids, next_id), (vec![1, 2], 3));
    assert_eq!(items[1].dest, std::path::Path::new("other.zip"));
}

/// At start the folders downloads go to are tried: one that takes no files is told, General's
/// whatever the reason, another's not while only its drive is away.
#[test]
fn a_folder_that_takes_no_files_is_told_at_start() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a file");
    std::fs::write(&file, b"").unwrap();
    let ok = dir.path().join("new");
    assert!(cant(vec![(Category::General, ok.clone())]).is_none());
    let found = cant(vec![
        (Category::General, ok),
        (Category::Video, file.join("under")),
    ]);
    let (category, folder, why) = found.expect("a folder under a file takes nothing");
    assert_eq!((category, folder), (Category::Video, file.join("under")));
    assert!(!why.is_empty());
}
