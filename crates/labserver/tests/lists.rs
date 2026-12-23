//! The made-up playlists (`src/lists.rs`): a channel names its playlists, a playlist its videos, a
//! video its captions, whose translations are refused at first.

use mdm_labserver::LabServer;

async fn get(url: &str) -> (u16, String) {
    let r = reqwest::get(url).await.unwrap();
    (r.status().as_u16(), r.text().await.unwrap())
}

/// Every address `attribute`d (or in `<link>`s) on a page, as a reader of it takes them.
fn named<'a>(page: &'a str, open: &str, close: &str) -> Vec<String> {
    page.split(open)
        .skip(1)
        .filter_map(|s: &'a str| s.split(close).next())
        .map(|s| s.replace("&amp;", "&"))
        .collect()
}

#[tokio::test]
async fn a_channel_leads_to_its_playlists_and_their_videos() {
    let lab = LabServer::start(Default::default()).await.unwrap();
    let at = |p: &str| lab.url(p);
    let (_, channel) = get(&at("/lists/channel?playlists=2&videos=3&refuse=2")).await;
    let lists = named(&channel, "<link>", "</link>");
    assert_eq!(lists.len(), 2);
    let (_, list) = get(&lists[1]).await;
    let videos = named(&list, "<link>", "</link>");
    assert_eq!(videos.len(), 3);
    assert!(list.contains("Film 3 of list 2"));
    let (status, page) = get(&videos[2]).await;
    assert_eq!(status, 200);
    assert!(page.contains("<title>Film 3 of list 2</title>"));
    let captions = named(&page, "label=\"hr\" src=\"", "\"");
    // Refused twice, as the channel's address asked, then given.
    let mut answers = Vec::new();
    for _ in 0..3 {
        answers.push(get(&at(&captions[0])).await);
    }
    assert_eq!(
        answers.iter().map(|a| a.0).collect::<Vec<_>>(),
        [429, 429, 200]
    );
    assert!(answers[2].1.starts_with("WEBVTT") && answers[2].1.contains("Film 2-3, in hr"));
    // As SubRip files, for who asks for them.
    let (_, page) = get(&at("/lists/watch?v=2-3&subs=srt")).await;
    let spoken = named(&page, "label=\"French\" src=\"", "\"");
    assert!(spoken[0].starts_with("/lists/captions.srt?"), "{spoken:?}");
    assert!(
        (get(&at(&spoken[0])).await.1).starts_with("1\n00:00:01,000 --> "),
        "SubRip"
    );
}

#[tokio::test]
async fn a_translation_is_given_to_the_player_s_own_request() {
    let lab = LabServer::start(Default::default()).await.unwrap();
    let own = lab.url("/lists/captions.vtt?v=p-1&lang=fr&player=1&fmt=srt");
    // What is spoken: given to anyone.
    let (status, text) = get(&own).await;
    assert_eq!(status, 200);
    assert!(text.starts_with("1\n00:00:01,000 --> "), "{text}");
    for (more, want) in [
        ("&tlang=hr", 429),
        ("&tlang=hr", 429),
        ("&tlang=hr&pot=lab-player", 200),
        ("&tlang=hr&pot=other", 429),
    ] {
        assert_eq!(get(&format!("{own}{more}")).await.0, want, "{more}");
    }
    assert_eq!(get(&lab.url("/lists/watch?v=nothing")).await.0, 404);
}
