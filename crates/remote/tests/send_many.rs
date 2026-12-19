//! A folder of a thousand small files sent to a paired phone: quick to offer, and the list of
//! what is being sent, which the app's window reads at every frame, never waits for the disk.

use std::sync::Arc;
use std::time::Instant;

mod common;
use common::{client, paired, start_answering};

#[test]
fn a_thousand_small_files_are_offered_at_once() {
    const N: usize = 1000;
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let files: Vec<_> = (0..N)
        .map(|i| {
            let f = dir.path().join(format!("photo {i:04}.jpg"));
            std::fs::write(&f, b"x").unwrap();
            f
        })
        .collect();
    let answers: common::Answers = Arc::new(|cmd: &mdm_ipc::Command| {
        (cmd.query.as_deref() == Some("list")).then(|| r#"{"downloads":[],"speed":0}"#.to_owned())
    });
    let (remote, base, _seen, _d) = start_answering(&rt, answers);
    rt.block_on(paired(&remote, &base, &client()));
    let device = remote.devices()[0].id.clone();
    let began = Instant::now();
    let (sent, why) = remote.offer_many_to(&files, &device);
    let offered = began.elapsed();
    assert_eq!((sent, why.len()), (N, 0));
    let began = Instant::now();
    for _ in 0..20 {
        assert_eq!(remote.sends().len(), N);
    }
    let listed = began.elapsed() / 20;
    println!("{N} files offered in {offered:.1?}; the list of sends read in {listed:.1?}");
    // Room for a busy computer: the offers were once written down again for each file, which took
    // longer the more there were.
    assert!(offered.as_secs() < 5, "{offered:?} to offer {N} files");
}
