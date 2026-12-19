//! Links that come again, several at once, or for different files of one address.

use super::*;
use crate::app::duplicates::{other_file, same_file};
use crate::app::watch::{clipboard_catches, copied_links, in_good_hands};

fn url(s: &str) -> url::Url {
    url::Url::parse(s).unwrap()
}

fn given(name: &str, size: Option<u64>) -> ipc::Command {
    ipc::Command {
        name: Some(name.to_owned()),
        size,
        ..Default::default()
    }
}

fn known(address: &str, name: &str) -> Item {
    Item::new(1, url(address), PathBuf::from(name), Category::General)
}

/// `download.php` gives a file for each visit or form: the second was "a duplicate" of the first.
#[test]
fn another_file_of_the_same_address_is_no_duplicate() {
    let php = known("https://files.test/download.php", "January.pdf");
    assert!(other_file(&php, &given("February.pdf", None)));
    assert!(!other_file(&php, &given("january.PDF", None)));
    // Numbered here, or renamed since (as large as it was).
    let numbered = known("https://files.test/download.php", "January (2).pdf");
    assert!(!other_file(&numbered, &given("January.pdf", None)));
    let mut renamed = known("https://files.test/download.php", "My report.pdf");
    renamed.size = Some(900);
    assert!(!other_file(&renamed, &given("January.pdf", Some(900))));
    assert!(other_file(&renamed, &given("February.pdf", Some(901))));
    // An address that names its file, and a browser that says nothing more.
    let zip = known("https://files.test/tool.zip", "Renamed.zip");
    assert!(!other_file(&zip, &given("tool.zip", None)));
    assert!(!other_file(&php, &ipc::Command::default()));
    // The same address, another form sent to it.
    let mut form = known("https://files.test/export", "export");
    form.context.post = Some("month=1".into());
    let mut next = given("export", None);
    next.post = Some("month=2".into());
    assert!(other_file(&form, &next));
}

/// One link clicked twice opened two windows about one file.
#[test]
fn a_link_clicked_twice_is_one_file() {
    let a = url("https://files.test/get?token=1");
    let b = url("https://files.test/get?token=2");
    let film = given("film.mkv", Some(700));
    assert!(same_file((&a, &film), (&a, &film)));
    assert!(same_file((&a, &ipc::Command::default()), (&a, &film)));
    assert!(same_file((&a, &film), (&b, &film)), "a new token each time");
    assert!(!same_file(
        (&a, &film),
        (&a, &given("other.mkv", Some(700)))
    ));
    assert!(!same_file((&a, &film), (&b, &given("film.mkv", Some(701)))));
    assert!(!same_file(
        (&a, &given("film.mkv", None)),
        (&b, &given("film.mkv", None))
    ));
    let elsewhere = url("https://mirror.test/get?token=1");
    assert!(!same_file((&a, &film), (&elsewhere, &film)));
}

/// Links copied together ran together into one address.
#[test]
fn links_copied_together_are_taken_one_by_one() {
    let s = Settings::default();
    let text =
        "https://files.test/a.zip\r\nhttps://files.test/b.zip\r\n\r\nhttps://files.test/a.zip";
    assert!(!clipboard_catches(&s, text));
    assert_eq!(
        copied_links(&s, text),
        ["https://files.test/a.zip", "https://files.test/b.zip"]
    );
    // One link broken over two lines by a mail is still one.
    assert!(clipboard_catches(&s, "https://files.test/long-\nname.zip"));
    for none in [
        "https://files.test/a.zip",
        "https://files.test/a.zip\nhttps://files.test/page.html",
        "See https://files.test/a.zip\nand https://files.test/b.zip",
        "https://files.test/a.zip\nthen this\nhttps://files.test/b.zip",
    ] {
        assert!(copied_links(&s, none).is_empty(), "{none}");
    }
}

/// A copied link DDM has isn't offered again; what failed or lost its file is.
#[test]
fn a_copied_link_that_is_had_is_not_offered() {
    let mut i = known("https://files.test/a.zip", "a.zip");
    i.status = Status::Complete;
    assert!(in_good_hands(&i, false));
    i.missing = true;
    assert!(!in_good_hands(&i, false));
    i.missing = false;
    i.status = Status::Queued;
    assert!(in_good_hands(&i, true) && !in_good_hands(&i, false));
    i.status = Status::Error;
    assert!(!in_good_hands(&i, true));
}
