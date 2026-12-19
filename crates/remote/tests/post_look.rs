//! A post shared from a phone, followed to what the computer found in it (127.0.0.1 only): the
//! share's answer gives the look-up's id, `GET /api/share/{look}` says it is looking, then what
//! the app found or why nothing, `event: post` tells it at once, and only the phone that shared
//! it hears of it. A share the app takes as no post gives no id. A torrent is followed the same
//! way, whichever way the phone sent it.

use std::sync::Arc;
use std::time::Duration;

use mdm_ipc::phone::{PostLook, PostReason, PostState};

mod common;
use common::{client, paired, start_answering};

/// The stand-in app: a post's address (facebook.com here) is looked up under the id it is given,
/// as crates/app's `remote_post` answers; a torrent as its `remote_add` does; anything else as
/// usual.
fn app() -> common::Answers {
    Arc::new(|cmd: &mdm_ipc::Command| {
        let magnet = cmd.url.as_deref().is_some_and(|u| u.starts_with("magnet:"));
        if magnet || cmd.torrent_file.is_some() {
            let answer = mdm_ipc::api::AddAnswer {
                pending: true,
                torrent: cmd.post_look.clone(),
                ..Default::default()
            };
            return serde_json::to_string(&answer).ok();
        }
        let url = cmd.url.as_deref()?;
        if !url.contains("facebook.com") {
            return None;
        }
        let mut a = serde_json::json!({
            "pending": true,
            "quality": cmd.video_quality.clone().unwrap_or_default(),
            "post": true,
        });
        if let Some(l) = &cmd.post_look {
            a["look"] = l.clone().into();
        }
        Some(a.to_string())
    })
}

#[test]
fn a_shared_post_says_what_was_found() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (remote, base, seen, _dir) = start_answering(&rt, app());
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let other = paired(&remote, &base, &c).await;
        let r = c
            .post(format!("{base}api/share"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "title": "Night Sky Club",
                "text": "See https://www.facebook.com/share/p/1AbCdEfGhI/",
                "quality": "1080",
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let body: serde_json::Value = r.json().await.unwrap();
        assert_eq!(body["post"], true);
        assert_eq!(body["pending"], true);
        let look = body["look"].as_str().unwrap().to_owned();
        assert_eq!(
            seen.lock().unwrap().last().unwrap().post_look.as_deref(),
            Some(look.as_str()),
            "the app was given the id it answered with"
        );
        let ask = |tok: &str| {
            c.get(format!("{base}api/share/{look}"))
                .bearer_auth(tok.to_owned())
                .send()
        };
        // Looking.
        let r = ask(&token).await.unwrap();
        assert_eq!(r.status(), 200);
        let l: PostLook = r.json().await.unwrap();
        assert_eq!(l.state, PostState::Looking);
        assert_eq!(l.look, look);
        // Another device's look-up is none of this one's.
        let r = ask(&other).await.unwrap();
        assert_eq!(r.status(), 404);
        let e: serde_json::Value = r.json().await.unwrap();
        assert_eq!(e["code"], "no-such-look");

        // The phone listens; the app finds nothing in it: the phone hears why, at once.
        let mut events = c
            .get(format!("{base}api/events"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        let mut heard = String::new();
        let until = |heard: &String, what: &str| heard.contains(what);
        let end = std::time::Instant::now() + Duration::from_secs(8);
        while !until(&heard, "event: outbox") {
            assert!(std::time::Instant::now() < end, "no outbox: {heard}");
            if let Ok(Ok(Some(b))) =
                tokio::time::timeout(Duration::from_millis(300), events.chunk()).await
            {
                heard.push_str(&String::from_utf8_lossy(&b));
            }
        }
        let nothing = PostLook {
            look: look.clone(),
            state: PostState::Nothing,
            title: None,
            reason: Some(PostReason::SignIn),
            ..Default::default()
        };
        remote.post_looked(nothing.clone());
        while !until(&heard, "event: post") {
            assert!(std::time::Instant::now() < end, "no post event: {heard}");
            if let Ok(Ok(Some(b))) =
                tokio::time::timeout(Duration::from_millis(300), events.chunk()).await
            {
                heard.push_str(&String::from_utf8_lossy(&b));
            }
        }
        let line = heard
            .split("event: post\ndata: ")
            .nth(1)
            .and_then(|r| r.lines().next())
            .unwrap();
        let said: PostLook = serde_json::from_str(line).unwrap();
        assert_eq!(said, nothing);
        assert!(line.contains(r#""state":"nothing""#), "{line}");
        assert!(line.contains(r#""reason":"sign-in""#), "{line}");
        // And when asked.
        let l: PostLook = ask(&token).await.unwrap().json().await.unwrap();
        assert_eq!(l, nothing);
        // Its first answer stays.
        remote.post_looked(PostLook {
            look: look.clone(),
            state: PostState::Found,
            items: 9,
            ..Default::default()
        });
        let l: PostLook = ask(&token).await.unwrap().json().await.unwrap();
        assert_eq!(l, nothing);

        // Found: the items added, with their kinds and the post's name.
        let r = c
            .post(format!("{base}api/share"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "url": "https://www.facebook.com/nightsky/posts/pfbid02abc",
                "quality": "720",
                "start": false,
            }))
            .send()
            .await
            .unwrap();
        let body: serde_json::Value = r.json().await.unwrap();
        let second = body["look"].as_str().unwrap().to_owned();
        assert_ne!(second, look);
        let found = PostLook {
            look: second.clone(),
            state: PostState::Found,
            items: 5,
            photos: 4,
            videos: 1,
            started: false,
            title: Some("Night Sky Club - Full moon".into()),
            reason: None,
            more: false,
        };
        remote.post_looked(found.clone());
        let l: PostLook = c
            .get(format!("{base}api/share/{second}"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(l, found);
    });
}

/// A torrent sent as an address, as a file or from another app: the phone that sent it hears what
/// came of it, the others nothing.
#[test]
fn a_torrent_that_is_not_added_is_said_to_the_phone_that_sent_it() {
    const MAGNET: &str = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (remote, base, _seen, _dir) = start_answering(&rt, app());
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let other = paired(&remote, &base, &c).await;
        let post = |path: &str| c.post(format!("{base}api/{path}")).bearer_auth(&token);
        let sent = [
            post("add").json(&serde_json::json!({ "url": MAGNET, "start": true })),
            post("share").json(&serde_json::json!({ "text": MAGNET })),
            post("torrent?start=true").body("d8:announce0:e"),
        ];
        for (request, why) in
            sent.into_iter()
                .zip([PostReason::Timeout, PostReason::Error, PostReason::Exists])
        {
            let r = request.send().await.unwrap();
            assert_eq!(r.status(), 200);
            let body: serde_json::Value = r.json().await.unwrap();
            assert_eq!(body["pending"], true);
            assert!(body.get("look").is_none(), "no post: {body}");
            let id = body["torrent"].as_str().unwrap().to_owned();
            let ask = |tok: &str| {
                c.get(format!("{base}api/share/{id}"))
                    .bearer_auth(tok.to_owned())
                    .send()
            };
            let l: PostLook = ask(&token).await.unwrap().json().await.unwrap();
            assert_eq!(l.state, PostState::Looking);
            let not = PostLook {
                look: id.clone(),
                state: why.state(),
                reason: Some(why),
                ..Default::default()
            };
            remote.post_looked(not.clone());
            let l: PostLook = ask(&token).await.unwrap().json().await.unwrap();
            assert_eq!(l, not);
            assert_eq!(ask(&other).await.unwrap().status(), 404);
        }
    });
}

#[test]
fn a_share_that_is_no_post_gives_no_look_up() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (remote, base, seen, _dir) = start_answering(&rt, app());
    rt.block_on(async {
        let c = client();
        let token = paired(&remote, &base, &c).await;
        let r = c
            .post(format!("{base}api/share"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "url": "https://x.test/file.zip" }))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let body: serde_json::Value = r.json().await.unwrap();
        assert!(body.get("look").is_none(), "{body}");
        // The id it was handed is forgotten.
        let given = seen
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .post_look
            .clone()
            .unwrap();
        let r = c
            .get(format!("{base}api/share/{given}"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 404);
        // Telling it anyway changes nothing.
        remote.post_looked(PostLook {
            look: given.clone(),
            state: PostState::Found,
            ..Default::default()
        });
        let r = c
            .get(format!("{base}api/share/{given}"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 404);
        // Unpaired: nothing at all.
        let r = c
            .get(format!("{base}api/share/{given}"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
    });
}
