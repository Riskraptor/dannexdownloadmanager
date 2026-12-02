//! `{"query": "file", "ids": [id]}`: where download `id`'s file can be read now. The remote
//! control asks it for `GET /api/file/{id}` (a paired phone plays the file, crates/remote
//! http/files.rs), and gives the phone the bytes only, never the path: the finished file when it
//! is one file in its place, or the part file a download under way writes to.

use super::*;

/// The answer for download `id` of `items` (a JSON line: an `ipc::api::FileAnswer`, or an
/// `ErrorAnswer` whose code says why there is nothing to read: `no-such-download`, `gone`,
/// `not-ready`).
pub(super) fn file_answer(items: &[Item], id: Option<u64>) -> String {
    use ipc::api::{ErrorAnswer, FileAnswer, line};
    let fail = |code: &str, error: &str| {
        line(&ErrorAnswer {
            error: error.into(),
            code: Some(code.into()),
        })
    };
    let Some(i) = id.and_then(|id| items.iter().find(|i| i.id == id && i.listed())) else {
        return fail("no-such-download", "no such download");
    };
    let file = i.file_name.clone();
    if i.status == Status::Complete {
        // One file in its place (a torrent's folder isn't one).
        if i.missing || !i.dest.is_file() {
            return fail("gone", "its file isn't there");
        }
        return line(&FileAnswer {
            file,
            path: Some(i.dest.to_string_lossy().into_owned()),
            part: None,
            size: i.size,
        });
    }
    // Running: the file its download writes to now (DDM's own engine; read as far as its main
    // server's bytes have come, mdm_engine::sharing).
    let part = i
        .live
        .as_ref()
        .and(i.snap.as_ref())
        .and_then(|s| s.file.clone());
    match part {
        Some(p) => line(&FileAnswer {
            file,
            path: None,
            part: Some(p.to_string_lossy().into_owned()),
            size: i.size,
        }),
        None => fail("not-ready", "not downloaded yet"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64, dest: &std::path::Path, status: Status) -> Item {
        let mut i = Item::new(
            id,
            "https://example.com/a.mp4".parse().unwrap(),
            dest.to_owned(),
            Category::General,
        );
        i.file_name = "a.mp4".into();
        i.status = status;
        i.size = Some(5);
        i
    }

    fn parse(s: &str) -> Result<ipc::api::FileAnswer, ipc::api::ErrorAnswer> {
        ipc::api::parse(s).unwrap()
    }

    #[test]
    fn a_finished_file_its_path_and_never_another() {
        let dir = tempfile::tempdir().unwrap();
        let done = dir.path().join("a.mp4");
        std::fs::write(&done, b"12345").unwrap();
        let items = vec![
            item(1, &done, Status::Complete),
            item(2, &dir.path().join("gone.mp4"), Status::Complete),
            item(3, &dir.path().join("later.mp4"), Status::Queued),
            item(4, dir.path(), Status::Complete),
        ];
        let a = parse(&file_answer(&items, Some(1))).unwrap();
        assert_eq!(a.path.as_deref(), Some(done.to_string_lossy().as_ref()));
        assert_eq!((a.file.as_str(), a.size, a.part), ("a.mp4", Some(5), None));
        let code = |id| parse(&file_answer(&items, id)).unwrap_err().code.unwrap();
        assert_eq!(code(Some(2)), "gone");
        assert_eq!(code(Some(3)), "not-ready", "not started: nothing to read");
        assert_eq!(code(Some(4)), "gone", "a folder (a torrent's) isn't a file");
        assert_eq!(code(Some(99)), "no-such-download");
        assert_eq!(code(None), "no-such-download");
    }
}
