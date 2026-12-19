use super::{copy_over, place_in};

/// A file moved to another drive takes its name there once it is whole, and never another file's;
/// nothing is left of a copy that couldn't end, and the file stays where it was.
#[test]
fn a_move_to_another_drive_is_whole_or_not_there() {
    let dir = tempfile::tempdir().unwrap();
    let (from, to) = (dir.path().join("a.zip"), dir.path().join("there"));
    std::fs::create_dir(&to).unwrap();
    std::fs::write(&from, b"mine").unwrap();
    std::fs::write(to.join("a.zip"), b"another's").unwrap();
    assert!(copy_over(&from, &to.join("a.zip")).is_err());
    assert_eq!(std::fs::read(to.join("a.zip")).unwrap(), b"another's");
    assert_eq!(std::fs::read(&from).unwrap(), b"mine");
    copy_over(&from, &to.join("b.zip")).unwrap();
    assert_eq!(std::fs::read(to.join("b.zip")).unwrap(), b"mine");
    assert!(!from.exists());
    let there = std::fs::read_dir(&to).unwrap().count();
    assert_eq!(there, 2, "no part of a copy left");
}

/// #333: a selection moved to one folder keeps each its own name, or the next free one when
/// several would land on the same name (not started: no file yet) or one is on the disk.
#[test]
fn a_selection_gets_a_free_name_each() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::fs::write(d.join("a.zip"), b"x").unwrap();
    let mut taken = std::collections::HashSet::new();
    let names: Vec<String> = ["a.zip", "a.zip", "b.bin", "b.bin"]
        .iter()
        .map(|n| {
            place_in(d, n, &mut taken)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(names, ["a (1).zip", "a (2).zip", "b.bin", "b (1).bin"]);
}
