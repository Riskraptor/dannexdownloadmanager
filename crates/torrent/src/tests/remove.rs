//! A torrent's files deleted with it, in the session or not.

use super::*;

async fn a_set(root: &Path) -> (PathBuf, Vec<u8>) {
    let src = root.join("seed").join("set");
    std::fs::create_dir_all(src.join("extras")).unwrap();
    std::fs::write(src.join("a.bin"), vec![7u8; 300_000]).unwrap();
    std::fs::write(src.join("extras").join("b.bin"), vec![9u8; 120_000]).unwrap();
    let torrent = make_torrent(&src).await;
    (src, torrent)
}

/// A finished torrent has left the session: asked of the session, its files were never deleted.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_finished_torrents_files_go_though_it_left_the_session() {
    let tmp = tempfile::tempdir().unwrap();
    let (src, torrent) = a_set(tmp.path()).await;
    let (seeder, _) = seeding(offline(&tmp.path().join("s")), &torrent, &src).await;
    let from = vec![seeder.listen_addr().expect("listens")];
    let state = tmp.path().join("l");
    let t = Torrents::start(offline(&state)).await.unwrap();
    let out = tmp.path().join("got").join("set");
    let hash = t.add(&torrent, &out, None, from, false).await.unwrap();
    finished(&t, &hash, 30).await;
    t.remove(&hash).await.unwrap();
    assert!(out.join("a.bin").exists(), "only out of the session so far");
    let left = crate::delete_files(&state, &torrent, &out, None).unwrap();
    assert!(left.is_empty(), "{left:?}");
    assert!(!out.exists(), "its folder too, empty now");
    assert!(
        tmp.path().join("got").exists(),
        "not the one it was saved in"
    );
    t.stop().await;
    seeder.stop().await;
}

/// What somebody else put in its folder stays: a file of an unticked one's name, and any other.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn files_of_others_in_its_folder_stay() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, torrent) = a_set(tmp.path()).await;
    let out = tmp.path().join("got").join("set");
    std::fs::create_dir_all(out.join("extras")).unwrap();
    for name in ["a.bin", "extras/b.bin", "mine.txt"] {
        std::fs::write(out.join(name), b"here").unwrap();
    }
    let a = files_from_bytes(&torrent)
        .unwrap()
        .iter()
        .position(|f| f.path.ends_with("a.bin"))
        .unwrap();
    let state = tmp.path().join("state");
    let left = crate::delete_files(&state, &torrent, &out, Some(&[a])).unwrap();
    assert!(left.is_empty(), "{left:?}");
    assert!(!out.join("a.bin").exists(), "the one ticked");
    assert!(out.join("extras/b.bin").exists(), "unticked, and not DDM's");
    assert!(out.join("mine.txt").exists());
}
