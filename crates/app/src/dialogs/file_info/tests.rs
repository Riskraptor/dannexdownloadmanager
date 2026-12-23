//! Preview's list of a ZIP archive's files: read from the archive's end (its ZIP64 form too),
//! asked of a server by range, and what it says when it can't be.

use super::preview::{self, Why};
use super::zipdir::{self, End, ZipError};

/// 2026-12-05 10:30:20 as ZIP writes dates and times.
const DATE: u16 = (46 << 9) | (12 << 5) | 5;
const TIME: u16 = (10 << 11) | (30 << 5) | 10;

/// One entry for [`zip`]: its name's bytes, its contents (stored) and its flags.
struct E {
    name: Vec<u8>,
    data: Vec<u8>,
    flags: u16,
}

fn e(name: &str, data: &[u8]) -> E {
    E {
        name: name.as_bytes().to_vec(),
        data: data.to_vec(),
        flags: 0,
    }
}

fn put16(b: &mut Vec<u8>, v: u16) {
    b.extend_from_slice(&v.to_le_bytes());
}

fn put32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}

fn put64(b: &mut Vec<u8>, v: u64) {
    b.extend_from_slice(&v.to_le_bytes());
}

/// A stored ZIP archive of `entries` up to its central directory, and where that starts and how
/// long it is (the end record is the caller's: [`end_record`], or a ZIP64 one).
fn body(entries: &[E]) -> (Vec<u8>, u64, u64) {
    let mut out = Vec::new();
    let mut offsets = Vec::new();
    for x in entries {
        offsets.push(out.len() as u32);
        put32(&mut out, 0x0403_4b50);
        put16(&mut out, 20);
        put16(&mut out, x.flags);
        put16(&mut out, 0);
        put16(&mut out, TIME);
        put16(&mut out, DATE);
        put32(&mut out, 0);
        put32(&mut out, x.data.len() as u32);
        put32(&mut out, x.data.len() as u32);
        put16(&mut out, x.name.len() as u16);
        put16(&mut out, 0);
        out.extend_from_slice(&x.name);
        out.extend_from_slice(&x.data);
    }
    let dir_at = out.len() as u64;
    for (x, at) in entries.iter().zip(offsets) {
        put32(&mut out, 0x0201_4b50);
        put16(&mut out, 20);
        put16(&mut out, 20);
        put16(&mut out, x.flags);
        put16(&mut out, 0);
        put16(&mut out, TIME);
        put16(&mut out, DATE);
        put32(&mut out, 0);
        put32(&mut out, x.data.len() as u32);
        put32(&mut out, x.data.len() as u32);
        put16(&mut out, x.name.len() as u16);
        put16(&mut out, 0);
        put16(&mut out, 0);
        put16(&mut out, 0);
        put16(&mut out, 0);
        put32(&mut out, 0);
        put32(&mut out, at);
        out.extend_from_slice(&x.name);
    }
    let dir_len = out.len() as u64 - dir_at;
    (out, dir_at, dir_len)
}

fn end_record(out: &mut Vec<u8>, n: u16, dir_at: u64, dir_len: u64, comment: &[u8]) {
    put32(out, 0x0605_4b50);
    put16(out, 0);
    put16(out, 0);
    put16(out, n);
    put16(out, n);
    put32(out, dir_len as u32);
    put32(out, dir_at as u32);
    put16(out, comment.len() as u16);
    out.extend_from_slice(comment);
}

fn zip(entries: &[E], comment: &[u8]) -> Vec<u8> {
    let (mut out, at, len) = body(entries);
    end_record(&mut out, entries.len() as u16, at, len, comment);
    out
}

/// The same archive in ZIP64's form: its end record's fields all "see the ZIP64 record".
fn zip64(entries: &[E]) -> Vec<u8> {
    let (mut out, at, len) = body(entries);
    let record = out.len() as u64;
    put32(&mut out, 0x0606_4b50);
    put64(&mut out, 44);
    put16(&mut out, 45);
    put16(&mut out, 45);
    put32(&mut out, 0);
    put32(&mut out, 0);
    put64(&mut out, entries.len() as u64);
    put64(&mut out, entries.len() as u64);
    put64(&mut out, len);
    put64(&mut out, at);
    put32(&mut out, 0x0706_4b50);
    put32(&mut out, 0);
    put64(&mut out, record);
    put32(&mut out, 1);
    put32(&mut out, 0x0605_4b50);
    put16(&mut out, 0xFFFF);
    put16(&mut out, 0xFFFF);
    put16(&mut out, 0xFFFF);
    put16(&mut out, 0xFFFF);
    put32(&mut out, 0xFFFF_FFFF);
    put32(&mut out, 0xFFFF_FFFF);
    put16(&mut out, 0);
    out
}

/// The list read from a whole archive in memory, as the Preview reads it from a server.
fn listed(bytes: &[u8]) -> Result<Vec<zipdir::Entry>, ZipError> {
    let End::Found(dir) = zipdir::end(bytes, 0)? else {
        panic!("the whole archive holds its end record");
    };
    let span = zipdir::within(&dir, 0, bytes.len()).expect("the directory is in it");
    zipdir::entries(&bytes[span], dir.entries)
}

#[test]
fn code_page_437_has_its_128_characters() {
    assert_eq!(zipdir::CP437_HIGH.chars().count(), 128);
    // Old Windows tools' names: "Café" with é as byte 0x82.
    assert_eq!(zipdir::decode_name(b"Caf\x82.txt", false), "Café.txt");
    // UTF-8 said or not, as many tools write it without the flag.
    assert_eq!(zipdir::decode_name("Été.txt".as_bytes(), false), "Été.txt");
}

#[test]
fn the_list_has_each_entry_its_size_date_and_folders() {
    let mut locked = e("photos/secret.jpg", b"0123456789");
    locked.flags = 1;
    let bytes = zip(
        &[
            e("readme.txt", b"hello"),
            e("photos/", b""),
            e("photos/2026/beach.jpg", &[7; 300]),
            locked,
            e("docs\\notes.txt", b"abc"),
        ],
        b"",
    );
    let list = listed(&bytes).unwrap();
    let names: Vec<&str> = list.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "readme.txt",
            "photos/",
            "photos/2026/beach.jpg",
            "photos/secret.jpg",
            // A backslash some Windows tools write is the folder separator.
            "docs/notes.txt",
        ]
    );
    assert!(list[1].folder && !list[0].folder);
    assert_eq!((list[2].size, list[2].packed), (300, 300));
    assert!(list[3].locked && !list[2].locked);
    let when = chrono::NaiveDate::from_ymd_opt(2026, 12, 5)
        .unwrap()
        .and_hms_opt(10, 30, 20)
        .unwrap();
    assert_eq!(list[0].modified, Some(when));
    let t = zipdir::totals(&list);
    // photos, photos/2026 and docs: listed or only gone through.
    assert_eq!(
        (t.files, t.folders, t.size, t.locked),
        (4, 3, 5 + 300 + 10 + 3, 1)
    );
}

#[test]
fn a_signature_in_the_comment_is_not_the_end_record() {
    // The comment holds what looks like an end record whose comment would run past the file.
    let mut comment = 0x0605_4b50u32.to_le_bytes().to_vec();
    comment.extend_from_slice(&[0; 16]);
    comment.extend_from_slice(&500u16.to_le_bytes());
    comment.extend_from_slice(b"made by a test");
    let bytes = zip(&[e("a.txt", b"x"), e("b.txt", b"yy")], &comment);
    assert_eq!(listed(&bytes).unwrap().len(), 2);
}

#[test]
fn zip64_archives_are_read_from_their_zip64_record() {
    let bytes = zip64(&[e("big.iso", &[1; 64]), e("small.txt", b"s")]);
    assert_eq!(listed(&bytes).unwrap().len(), 2);
    // Only the last bytes read (the record before them): the record is asked for by its place.
    let tail_at = bytes.len() as u64 - 22 - 20;
    match zipdir::end(&bytes[tail_at as usize..], tail_at).unwrap() {
        End::Zip64At(at) => {
            let dir = zipdir::zip64_record(&bytes[at as usize..]).unwrap();
            assert_eq!(dir.entries, 2);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_isnt_an_archive_says_so() {
    assert_eq!(zipdir::end(&[0; 100], 0), Err(ZipError::NotZip));
    assert_eq!(zipdir::end(b"PK", 0), Err(ZipError::NotZip));
    // An archive's last part, which says it is disk 3 of a split archive.
    let mut bytes = zip(&[e("a.txt", b"x")], b"");
    let at = bytes.len() - 22;
    bytes[at + 4] = 3;
    assert_eq!(zipdir::end(&bytes, 0), Err(ZipError::Split));
    // A directory with nothing readable where it said it had entries.
    assert_eq!(zipdir::entries(&[0; 64], 3), Err(ZipError::NotZip));
}

#[test]
fn preview_is_offered_for_zip_archives_only() {
    for name in ["holiday-photos.zip", "BOOK.EPUB", "app.apk", "comic.cbz"] {
        assert!(preview::listable(name), "{name}");
    }
    for name in ["movie.mp4", "setup.exe", "photos.rar", "zip", "a.7z"] {
        assert!(!preview::listable(name), "{name}");
    }
}

/// The lab server serving `files` (name, bytes) from a folder of its own.
async fn serve(files: &[(&str, Vec<u8>)]) -> (mdm_labserver::LabServer, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in files {
        std::fs::write(dir.path().join(name), bytes).unwrap();
    }
    let cfg = mdm_labserver::Config {
        files: Some(dir.path().to_path_buf()),
        ..Default::default()
    };
    (mdm_labserver::LabServer::start(cfg).await.unwrap(), dir)
}

async fn list_of(server: &mdm_labserver::LabServer, path: &str) -> Result<usize, Why> {
    let url = url::Url::parse(&server.url(path)).unwrap();
    preview::list(&reqwest::Client::new(), &url, &Default::default())
        .await
        .map(|l| l.len())
}

#[tokio::test]
async fn the_server_is_asked_for_the_archives_end_by_range() {
    // A large file before a small directory: the directory comes with the end record. Many
    // long names: the directory is larger than the end's range and is asked for by itself.
    let big = zip(
        &[e("disc.iso", &vec![9u8; 300_000]), e("notes.txt", b"n")],
        b"",
    );
    let many: Vec<E> = (0..2000)
        .map(|i| {
            e(
                &format!("folder-with-a-long-name/file-number-{i:05}.txt"),
                b"x",
            )
        })
        .collect();
    let many = zip(&many, b"");
    assert!(many.len() as u64 > zipdir::TAIL);
    let modern = zip64(&[e("a.bin", &vec![3u8; 100_000]), e("b.bin", b"b")]);
    let (server, _dir) = serve(&[
        ("big.zip", big.clone()),
        ("many.zip", many),
        ("modern.zip", modern),
    ])
    .await;
    assert_eq!(list_of(&server, "/files/big.zip").await, Ok(2));
    assert_eq!(list_of(&server, "/files/many.zip").await, Ok(2000));
    assert_eq!(list_of(&server, "/files/modern.zip").await, Ok(2));
    // A server that sends no parts: a small archive is still read whole.
    assert_eq!(list_of(&server, "/files/big.zip?no_range=1").await, Ok(2));
}

#[tokio::test]
async fn a_server_without_ranges_or_an_archive_says_why() {
    // Larger than what is read whole: only downloading it gets its list.
    let huge = zip(
        &[e("huge.bin", &vec![0u8; (preview::WHOLE + 1000) as usize])],
        b"",
    );
    let (server, _dir) = serve(&[("huge.zip", huge), ("fake.zip", vec![0x42; 90_000])]).await;
    assert_eq!(
        list_of(&server, "/files/huge.zip?no_range=1").await,
        Err(Why::NoRanges)
    );
    assert_eq!(
        list_of(&server, "/files/fake.zip").await,
        Err(Why::Zip(ZipError::NotZip))
    );
    // Gone: the server's answer, in words.
    assert!(matches!(
        list_of(&server, "/files/missing.zip").await,
        Err(Why::Failed(_))
    ));
    // Each reason reads as a sentence of its own.
    for why in [
        Why::NoRanges,
        Why::Zip(ZipError::NotZip),
        Why::Zip(ZipError::Split),
        Why::Zip(ZipError::TooLarge),
    ] {
        assert!(why.told().ends_with('.'), "{why:?}");
    }
}

#[test]
fn the_summary_counts_files_folders_and_sizes() {
    let t = zipdir::Totals {
        files: 12,
        folders: 3,
        size: 4_404_019,
        packed: 4_204_019,
        locked: 0,
    };
    let s = preview::summary(&t);
    assert!(s.starts_with("12 files in 3 folders, "), "{s}");
    assert!(!s.contains("password"));
    let s = preview::summary(&zipdir::Totals {
        files: 1,
        folders: 1,
        locked: 1,
        ..t
    });
    assert!(
        s.starts_with("1 file in 1 folder, ") && s.contains("1 protected"),
        "{s}"
    );
}

/// A name that can't be is said in the window, not by the download once it has started.
#[test]
fn a_name_that_cannot_be_is_said_as_it_is_typed() {
    use super::place::fault;
    let root = if cfg!(windows) { r"C:\" } else { "/" };
    let dir = std::path::Path::new(root).join("dl");
    assert_eq!(fault(&dir.join("report.pdf")), None);
    // DDM's own names may be longer than what the Rename box takes.
    assert_eq!(fault(&dir.join("n".repeat(220) + ".zip")), None);
    let long = fault(&dir.join("n".repeat(300) + ".zip"));
    assert_eq!(long, Some("The name is too long"));
    if cfg!(windows) {
        let deep = dir.join("d".repeat(240));
        assert_eq!(
            fault(&deep.join("a.zip")),
            Some("The folder's path is too long")
        );
        let wrong = fault(&dir.join("what?.zip"));
        assert_eq!(wrong, Some("This character is not allowed in a file name"));
        assert_eq!(
            fault(&dir.join("con.txt")),
            Some("This name is reserved by Windows")
        );
    } else {
        assert_eq!(fault(&dir.join("what?.zip")), None);
    }
}
