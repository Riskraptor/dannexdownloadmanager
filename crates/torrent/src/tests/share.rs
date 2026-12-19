//! Finished torrents shared again, and the ones whose files have gone left alone.

use super::*;

async fn a_set(root: &Path) -> (PathBuf, Vec<u8>) {
    let src = root.join("seed").join("set");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("a.bin"), vec![7u8; 300_000]).unwrap();
    std::fs::write(src.join("b.bin"), vec![9u8; 120_000]).unwrap();
    let torrent = make_torrent(&src).await;
    (src, torrent)
}

/// It leaves the session when it finishes: resuming it there did nothing, so sharing never
/// started again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_finished_torrent_out_of_the_session_is_shared_again() {
    let tmp = tempfile::tempdir().unwrap();
    let (src, torrent) = a_set(tmp.path()).await;
    let (t, hash) = seeding(offline(&tmp.path().join("s")), &torrent, &src).await;
    t.remove(&hash).await.unwrap();
    assert!(t.resume(&hash).await.is_err(), "nothing to resume");
    assert!(t.share(&torrent, &src, None).await.unwrap());
    assert_eq!(t.stats(&hash).unwrap().phase, Phase::Finished);
    // Asked again while it is shared: it goes on.
    assert!(t.share(&torrent, &src, None).await.unwrap());
    assert_eq!(t.stats(&hash).unwrap().phase, Phase::Finished);
    t.stop().await;
}

/// A finished torrent's pieces are kept when it leaves the session, and one more of its files
/// ticked goes on from them: nothing is read again. A file changed since: all of it is.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_finished_torrent_comes_back_with_its_pieces() {
    use crate::session::kept;
    let tmp = tempfile::tempdir().unwrap();
    let (src, torrent) = a_set(tmp.path()).await;
    let (seeder, _) = seeding(offline(&tmp.path().join("s")), &torrent, &src).await;
    let from = vec![seeder.listen_addr().expect("listens")];
    let state = tmp.path().join("l");
    let t = Torrents::start(offline(&state)).await.unwrap();
    let out = tmp.path().join("got");
    let names: Vec<PathBuf> = files_from_bytes(&torrent)
        .unwrap()
        .iter()
        .map(|f| f.path.clone())
        .collect();
    let hash = t
        .add(&torrent, &out, Some(vec![0]), from.clone(), false)
        .await
        .unwrap();
    finished(&t, &hash, 30).await;
    t.remove(&hash).await.unwrap();
    // The session's own list of pieces goes with it; DDM's says what is there.
    let dir = state.join(crate::parking::PARTS).join(&hash);
    let of_files = file_progress(&state, &hash, &torrent).unwrap();
    let sizes: Vec<u64> = files_from_bytes(&torrent)
        .unwrap()
        .iter()
        .map(|f| f.size)
        .collect();
    assert_eq!(of_files[0], sizes[0]);
    assert!(of_files[1] < sizes[1], "{of_files:?}");
    let kept_as = std::fs::read(dir.join("pieces")).unwrap();
    // Both files now: the pieces it had are believed, and the other file comes.
    assert!(kept::take(&dir, &torrent, &out).is_some());
    std::fs::write(dir.join("pieces"), &kept_as).unwrap();
    let again = t.add(&torrent, &out, None, from, false).await.unwrap();
    assert_eq!(again, hash);
    assert!(!dir.join("pieces").exists(), "the session has them now");
    finished(&t, &hash, 30).await;
    for name in &names {
        assert_eq!(
            std::fs::read(out.join(name)).unwrap(),
            std::fs::read(src.join(name)).unwrap()
        );
    }
    // Written since, or gone: not believed.
    std::fs::write(dir.join("pieces"), &kept_as).unwrap();
    std::fs::write(out.join(&names[0]), vec![1u8; sizes[0] as usize]).unwrap();
    assert!(kept::take(&dir, &torrent, &out).is_none());
    assert!(!dir.join("pieces").exists());
    std::fs::write(dir.join("pieces"), &kept_as).unwrap();
    std::fs::remove_file(out.join(&names[0])).unwrap();
    assert!(kept::take(&dir, &torrent, &out).is_none());
    t.stop().await;
    seeder.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_with_a_file_gone_or_changed_is_left_as_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let (src, torrent) = a_set(tmp.path()).await;
    let (seeder, _) = seeding(offline(&tmp.path().join("s")), &torrent, &src).await;
    let from = vec![seeder.listen_addr().expect("listens")];
    let t = Torrents::start(offline(&tmp.path().join("l")))
        .await
        .unwrap();
    // One file chosen and downloaded: whole, though the other one isn't there.
    let out = tmp.path().join("got").join("set");
    let only = Some(vec![0]);
    let hash = t
        .add(&torrent, &out, only.clone(), from, false)
        .await
        .unwrap();
    finished(&t, &hash, 30).await;
    t.remove(&hash).await.unwrap();
    assert!(t.share(&torrent, &out, only.clone()).await.unwrap());
    t.remove(&hash).await.unwrap();
    // Both asked for: one isn't there.
    assert!(!t.share(&torrent, &out, None).await.unwrap());
    assert!(!out.join("b.bin").exists(), "nothing was made again");
    assert!(t.hashes().is_empty());
    // The same length, not the same file: found by the check, and not written over.
    std::fs::write(out.join("a.bin"), vec![1u8; 300_000]).unwrap();
    assert!(!t.share(&torrent, &out, only).await.unwrap());
    assert!(t.hashes().is_empty());
    assert_eq!(
        std::fs::read(out.join("a.bin")).unwrap(),
        vec![1u8; 300_000]
    );
    t.stop().await;
    seeder.stop().await;
}

/// Deleted while DDM was closed: the session at the next start made the files again and fetched
/// them, out of sight.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn files_deleted_while_closed_are_not_fetched_again_at_start() {
    let tmp = tempfile::tempdir().unwrap();
    let (src, torrent) = a_set(tmp.path()).await;
    let state = tmp.path().join("s");
    let (t, hash) = seeding(offline(&state), &torrent, &src).await;
    t.stop().await;
    drop(t);
    // All there: it comes back.
    let t = Torrents::start(offline(&state)).await.unwrap();
    assert_eq!(t.hashes(), std::slice::from_ref(&hash));
    t.stop().await;
    drop(t);
    std::fs::remove_file(src.join("a.bin")).unwrap();
    let t = Torrents::start(offline(&state)).await.unwrap();
    assert!(t.hashes().is_empty());
    assert!(!src.join("a.bin").exists());
    // Put back (a drive plugged in again): it can be shared.
    std::fs::write(src.join("a.bin"), vec![7u8; 300_000]).unwrap();
    assert!(t.share(&torrent, &src, None).await.unwrap());
    t.stop().await;
}

/// One still downloading keeps its place whatever is missing of it.
#[test]
fn only_a_whole_one_can_be_lost() {
    let torrent = torrent_naming("fine.bin");
    let nowhere = Path::new("no such folder");
    assert!(crate::session::share::lost(
        &torrent,
        nowhere,
        None,
        &[0x80]
    ));
    assert!(!crate::session::share::lost(&torrent, nowhere, None, &[0]));
    assert!(!crate::session::share::lost(&torrent, nowhere, None, &[]));
}
