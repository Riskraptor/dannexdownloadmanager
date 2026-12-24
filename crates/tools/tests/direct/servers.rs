//! What servers do to a stream's pieces besides refusing them: one lost while the others are there,
//! a bot check that lets no program through, answers compressed unasked, parts of a file ignored
//! or cut short (`/tube`'s `gone`, `guard`, `gzip`, `file`, `cut`). Each stream still ends whole,
//! or without the lost piece and saying so.

use super::harness::*;
use super::tube_with;

/// The tube stream `id` with `params` downloaded by DDM, at `lab`.
fn run(rt: &tokio::runtime::Runtime, lab: &LabServer, id: &str, params: &str) -> (Progress, Saved) {
    let page = lab.url(&format!("/tube/_stream?id={id}&{params}"));
    let manifest = lab.url(&format!("/tube/{id}/index.m3u8?{params}"));
    let out = tempfile::tempdir().unwrap();
    let dest = out.path().join(format!("{id}.mp4"));
    let p = wait(&tube_with(rt, &manifest, asked(&page), dest), 120);
    let file = match &p.state {
        State::Done(f) => Some(std::fs::read(f).unwrap()),
        _ => None,
    };
    (p, file)
}

/// What was saved, when the download is done.
type Saved = Option<Vec<u8>>;

fn lab() -> (tokio::runtime::Runtime, LabServer) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    (rt, lab)
}

/// The plain pieces `of` the tube stream, one after another.
fn pieces(rt: &tokio::runtime::Runtime, lab: &LabServer, of: impl Iterator<Item = u32>) -> Vec<u8> {
    of.flat_map(|i| {
        get(
            rt,
            &lab.url(&format!("/tube/plain/s_{i}.ts?pieces=100&ext=ts")),
        )
    })
    .collect()
}

/// One piece lost on the server used to lose the whole video. Now it is asked for once more, left
/// out, and the download says how long the gap is and where.
#[test]
fn a_piece_lost_on_the_server_doesn_t_lose_the_video() {
    let (rt, lab) = lab();
    let (p, file) = run(&rt, &lab, "lost", "pieces=24&ext=ts&gone=7,15");
    let log = log_of(&p);
    let file = file.unwrap_or_else(|| panic!("{:?}: {log:?}", p.state));
    let whole = pieces(&rt, &lab, (0..24).filter(|i| ![7, 15].contains(i)));
    assert_eq!(file.len(), whole.len(), "{log:?}");
    assert_eq!(file, whole);
    assert!(
        log.iter().any(|l| l.contains("of the video are missing")
            && l.contains("doesn't have 2 of its 24 pieces")),
        "{log:?}"
    );
    // The person is told too, not the log alone.
    assert!(p.missing.is_some_and(|ms| ms > 0), "{:?}", p.missing);
    // Asked for twice, never again and again.
    let asked = requests(&lab, "/tube/lost/s_7.ts").len();
    assert_eq!(asked, 2, "{log:?}");
}

/// Four in a row are no lost piece: the stream isn't all there, and the download says so instead
/// of keeping a video with a hole in it.
#[test]
fn many_pieces_lost_fail_the_video() {
    let (rt, lab) = lab();
    let (p, _) = run(&rt, &lab, "holes", "pieces=24&ext=ts&gone=7,8,9,10");
    assert!(matches!(p.state, State::Failed(_)), "{:?}", p.state);
    assert!(
        log_of(&p)
            .iter()
            .any(|l| l.contains("too many others are missing")),
        "{:?}",
        log_of(&p)
    );
}

/// The first piece says what the video is: without it nothing would play.
#[test]
fn the_first_piece_is_never_left_out() {
    let (rt, lab) = lab();
    let (p, _) = run(&rt, &lab, "head", "pieces=12&ext=ts&gone=0");
    assert!(matches!(p.state, State::Failed(_)), "{:?}", p.state);
}

/// A site's bot check lets no program at its pieces, though the page plays them: they come the way
/// a browser connects, all on one connection, whether the check says what it is or only 403.
#[test]
fn pieces_behind_a_bot_check_come_as_a_browser_asks() {
    if !mdm_engine::BrowserConnection::AVAILABLE {
        return;
    }
    for guard in ["1", "plain", "all"] {
        let (rt, lab) = lab();
        let id = format!("guard-{guard}");
        let (p, file) = run(&rt, &lab, &id, &format!("pieces=12&ext=ts&guard={guard}"));
        let log = log_of(&p);
        let file = file.unwrap_or_else(|| panic!("{guard}: {:?}: {log:?}", p.state));
        assert_eq!(file, pieces(&rt, &lab, 0..12), "{guard}: {log:?}");
        // Refused at most once for each connection that asked before the way was found.
        let refused = lab
            .log()
            .into_iter()
            .filter(|e| e.path.starts_with(&format!("/tube/{id}/s_")) && e.status == 403)
            .count();
        assert!(refused <= 3, "{guard}: {refused} refused: {log:?}");
    }
}

/// A key sent as a gzip file was "not a key"; the playlists and the pieces sent so are read too.
#[test]
fn what_a_server_compresses_unasked_is_undone() {
    let (rt, lab) = lab();
    for gzip in ["key", "quiet", "list", "pieces"] {
        let id = format!("gzip-{gzip}");
        let (p, file) = run(
            &rt,
            &lab,
            &id,
            &format!("pieces=12&ext=ts&aes=1&gzip={gzip}"),
        );
        let log = log_of(&p);
        let file = file.unwrap_or_else(|| panic!("{gzip}: {:?}: {log:?}", p.state));
        assert_eq!(file, pieces(&rt, &lab, 0..12), "{gzip}: {log:?}");
        assert_eq!(requests(&lab, &format!("/tube/{id}/key.bin")).len(), 1);
    }
}

/// Pieces that are parts of one file: from a server that sends the whole file for each, the part is
/// cut out; one that sends half of it is asked again. A piece of no said length that stops in the
/// middle of its media is asked again too. None of them ever ends in the video damaged.
#[test]
fn what_a_server_sends_for_a_part_is_checked() {
    let (rt, lab) = lab();
    for what in ["file=1", "file=whole", "file=short", "cut=5"] {
        let id = what.replace('=', "-");
        let (p, file) = run(&rt, &lab, &id, &format!("pieces=12&ext=ts&{what}"));
        let log = log_of(&p);
        let file = file.unwrap_or_else(|| panic!("{what}: {:?}: {log:?}", p.state));
        assert_eq!(file.len(), 12 * 188 * 32, "{what}: {log:?}");
        assert_eq!(file, pieces(&rt, &lab, 0..12), "{what}: {log:?}");
    }
}
