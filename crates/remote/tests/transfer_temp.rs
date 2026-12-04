//! A file from a phone while DDM keeps unfinished files in its own temporary folder (as the app
//! does since 2.2) and that folder isn't made yet: its part file goes there, the folder made,
//! and the file lands whole where it goes (it was refused "cannot-write" before). A file of its
//! own: the temporary folder is set for the whole process.

use std::sync::{Arc, Mutex};

use mdm_ipc::phone::{UploadPlace, UploadStatus};

mod common;
use common::{client, paired, start_answering};

#[test]
fn a_part_in_a_temporary_folder_not_made_yet() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let temp = dir.path().join("data").join("temp");
    mdm_engine::naming::set_own_temp_dir(Some(temp.clone()));
    let into = dir.path().join("in");
    let done = Arc::new(Mutex::new(0));
    let (to, seen) = (into.clone(), done.clone());
    let answers: common::Answers = Arc::new(move |cmd: &mdm_ipc::Command| {
        if let Some(ask) = &cmd.upload {
            let place = UploadPlace {
                path: to.join(&ask.name).to_string_lossy().into_owned(),
                free: Some(1 << 40),
                confirm: None,
            };
            return Some(serde_json::to_string(&place).unwrap());
        }
        if cmd.upload_done.is_some() {
            *seen.lock().unwrap() += 1;
            return Some("ok".into());
        }
        None
    });
    let (remote, base, _seen, _d) = start_answering(&rt, answers);
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let r = c
            .post(format!("{base}api/upload"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "name": "clip.mp4", "size": 4 }))
            .send()
            .await
            .unwrap();
        let status = r.status();
        let text = r.text().await.unwrap();
        assert_eq!(status, 200, "{text}");
        let s: UploadStatus = serde_json::from_str(&text).unwrap();
        let part = mdm_engine::naming::part_path(&into.join("clip.mp4"));
        assert!(
            part.starts_with(&temp),
            "the part waits in the temporary folder"
        );
        assert!(part.exists());
        let r = c
            .put(format!("{base}api/upload/{}", s.id))
            .bearer_auth(&token)
            .header("content-range", "bytes 0-3/4")
            .body(b"abcd".to_vec())
            .send()
            .await
            .unwrap();
        let s: UploadStatus = r.json().await.unwrap();
        assert!(s.complete);
        assert_eq!(std::fs::read(into.join("clip.mp4")).unwrap(), b"abcd");
        assert!(!part.exists(), "no part left");
        assert_eq!(*done.lock().unwrap(), 1);
    });
}
