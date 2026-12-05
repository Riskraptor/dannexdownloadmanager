//! The phone's side end to end on this computer (127.0.0.1 only): the page as an installable
//! app (its manifest, worker, icons and the authority's certificate), links shared from other
//! apps, and files sent to the phone, saved in parts as a phone resumes them.

use std::time::Duration;

mod common;
use common::{client, paired, start};

#[test]
fn the_page_installs_as_an_app_that_takes_shared_links() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_remote, base, _seen, _dir) = start(&rt);
    rt.block_on(async {
        let c = client();
        let m: serde_json::Value = c
            .get(format!("{base}manifest.webmanifest"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(m["display"], "standalone");
        assert_eq!(m["share_target"]["action"], "share");
        assert_eq!(m["share_target"]["method"], "GET");
        assert_eq!(m["share_target"]["params"]["url"], "url");
        assert_eq!(m["share_target"]["params"]["text"], "text");
        for icon in m["icons"].as_array().unwrap() {
            let r = c
                .get(format!("{base}{}", icon["src"].as_str().unwrap()))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 200);
            assert_eq!(r.headers()["content-type"], "image/png");
        }
        let sizes: Vec<&str> = m["icons"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["sizes"].as_str().unwrap())
            .collect();
        assert!(sizes.contains(&"192x192") && sizes.contains(&"512x512"));
        // The page where a shared link lands, and the worker.
        let share = c.get(format!("{base}share?text=x")).send().await.unwrap();
        assert_eq!(share.status(), 200);
        assert!(share.text().await.unwrap().contains("js/share.js"));
        let sw = c.get(format!("{base}sw.js")).send().await.unwrap();
        assert_eq!(sw.status(), 200);
        assert!(
            sw.headers()["content-type"]
                .to_str()
                .unwrap()
                .starts_with("text/javascript")
        );
        // The authority's certificate, to install.
        let ca = c.get(format!("{base}ca.crt")).send().await.unwrap();
        assert_eq!(ca.status(), 200);
        assert_eq!(ca.headers()["content-type"], "application/x-x509-ca-cert");
        let der = ca.bytes().await.unwrap();
        assert_eq!(der[0], 0x30, "a DER certificate");
    });
}

#[test]
fn shared_links_reach_the_app() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (remote, base, seen, _dir) = start(&rt);
    rt.block_on(async {
        let c = client();
        let share = |token: Option<&str>, body: serde_json::Value| {
            let mut r = c.post(format!("{base}api/share")).json(&body);
            if let Some(t) = token {
                r = r.bearer_auth(t);
            }
            r.send()
        };
        // Paired devices only.
        let r = share(None, serde_json::json!({ "text": "https://x.test/a" }))
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
        let token = paired(&remote, &base, &c).await;
        // YouTube's app: its link in the text, with words around it.
        let r = share(
            Some(&token),
            serde_json::json!({ "title": "", "text": "Watch https://youtu.be/abc?si=Q1 now", "url": "" }),
        )
        .await
        .unwrap();
        assert_eq!(r.status(), 200);
        let body: serde_json::Value = r.json().await.unwrap();
        assert_eq!(body["seen"], "https://youtu.be/abc?si=Q1");
        assert_eq!(body["quality"], "", "not chosen yet: the app asks");
        {
            let log = seen.lock().unwrap();
            let cmd = log.last().unwrap();
            assert!(cmd.remote && cmd.silent && !cmd.later);
        }
        // A quality chosen, to wait in the queue.
        let r = share(
            Some(&token),
            serde_json::json!({ "url": "https://youtu.be/abc", "quality": "720", "start": false }),
        )
        .await
        .unwrap();
        let body: serde_json::Value = r.json().await.unwrap();
        assert_eq!(body["quality"], "720");
        assert!(seen.lock().unwrap().last().unwrap().later);
        // A social site's post (Facebook's app shares a /share/ link among words): its address
        // as it came, the quality for its videos, its title, for the app to find every photo
        // and video in it.
        let r = share(
            Some(&token),
            serde_json::json!({
                "title": "Night Sky Club",
                "text": "See this https://www.facebook.com/share/p/1AbCdEfGhI/ from last night",
                "quality": "1080",
            }),
        )
        .await
        .unwrap();
        assert_eq!(r.status(), 200);
        {
            let log = seen.lock().unwrap();
            let cmd = log.last().unwrap();
            assert_eq!(
                cmd.url.as_deref(),
                Some("https://www.facebook.com/share/p/1AbCdEfGhI/")
            );
            assert_eq!(cmd.video_quality.as_deref(), Some("1080"));
            assert_eq!(cmd.video_title.as_deref(), Some("Night Sky Club"));
            assert!(cmd.remote && cmd.silent && !cmd.later);
        }
        // Nothing to download; a quality that isn't one.
        let r = share(Some(&token), serde_json::json!({ "text": "hello there" }))
            .await
            .unwrap();
        assert_eq!(r.status(), 400);
        let body: serde_json::Value = r.json().await.unwrap();
        assert_eq!(body["code"], "no-link");
        let r = share(
            Some(&token),
            serde_json::json!({ "url": "https://youtu.be/abc", "quality": "8k" }),
        )
        .await
        .unwrap();
        assert_eq!(r.status(), 400);
        // Another site's page: refused.
        let r = c
            .post(format!("{base}api/share"))
            .bearer_auth(&token)
            .header("origin", "https://evil.example")
            .json(&serde_json::json!({ "url": "https://x.test/a" }))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403);
    });
}

#[test]
fn sent_files_resume_where_they_stopped() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (remote, base, _seen, dir) = start(&rt);
    let file = dir.path().join("clip.mp4");
    let data: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7 % 251) as u8).collect();
    std::fs::write(&file, &data).unwrap();
    // Nobody to send it to yet.
    assert!(remote.offer(&file).is_err());
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let id = remote.offer(&file).unwrap();
        let list: serde_json::Value = c
            .get(format!("{base}api/list"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(list["seen"], "list", "the app's list, as it was");
        let sent = &list["sent"][0];
        assert_eq!(sent["id"], id.as_str());
        assert_eq!(sent["name"], "clip.mp4");
        assert_eq!(sent["size"], data.len());
        let url = format!("{base}{}", sent["url"].as_str().unwrap());
        assert!(
            !url.contains(&dir.path().to_string_lossy().to_string()),
            "no path"
        );

        // The phone's download: it stops after a part (the network dropped)...
        let r = c.get(&url).send().await.unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(r.headers()["accept-ranges"], "bytes");
        assert!(
            r.headers()["content-disposition"]
                .to_str()
                .unwrap()
                .starts_with("attachment;")
        );
        assert_eq!(r.headers()["content-type"], "video/mp4");
        let etag = r.headers()["etag"].to_str().unwrap().to_owned();
        let mut got = Vec::new();
        let mut r = r;
        while got.len() < 700_000 {
            let chunk = r.chunk().await.unwrap().unwrap();
            got.extend_from_slice(&chunk);
        }
        drop(r);
        // ...and goes on from there.
        let r = c
            .get(&url)
            .header("range", format!("bytes={}-", got.len()))
            .header("if-range", &etag)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 206);
        assert_eq!(
            r.headers()["content-range"],
            format!("bytes {}-{}/{}", got.len(), data.len() - 1, data.len()).as_str()
        );
        got.extend_from_slice(&r.bytes().await.unwrap());
        assert_eq!(got.len(), data.len());
        assert!(got == data, "the same file, whole");
        // A resume of another file (changed since): the whole file again.
        let r = c
            .get(&url)
            .header("range", "bytes=10-")
            .header("if-range", "\"other\"")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        // Past its end; another key; done.
        let r = c
            .get(&url)
            .header("range", format!("bytes={}-", data.len()))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 416);
        let key = sent["url"].as_str().unwrap().split('/').nth(2).unwrap();
        let wrong = url.replace(key, &"0".repeat(32));
        assert_ne!(wrong, url);
        assert_eq!(c.get(&wrong).send().await.unwrap().status(), 404);
        let r = c
            .post(format!("{base}api/sent/done"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "id": id }))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 204);
        let list: serde_json::Value = c
            .get(format!("{base}api/list"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(list["sent"].as_array().unwrap().len(), 0);
        tokio::time::sleep(Duration::from_millis(10)).await;
    });
}
