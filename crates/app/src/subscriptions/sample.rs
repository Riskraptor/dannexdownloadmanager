//! Made-up subscriptions for the window's pictures (`/show subscriptions:sample`, off-screen
//! test copies only): a channel, a podcast and a playlist, their items in every state.

use super::model::{Entry, Kind, Listed, Opts, Problem, State, Tabs};
use super::source::Source;
use super::store::Store;

/// A store of made-up subscriptions as of `now`.
pub fn sample(now: i64) -> Store {
    let mut s = Store::default();
    let day = 86_400;
    let channel = s.add(
        "https://www.youtube.com/@BlenderStudio",
        Source::YoutubeChannel {
            page: "https://www.youtube.com/@BlenderStudio".into(),
            channel_id: Some("UCz75RVbH8q2jdeV5ng9uKRw".into()),
        },
        "",
        Opts {
            tabs: Tabs {
                videos: true,
                shorts: false,
                live: true,
            },
            ..Opts::default()
        },
        0,
        now - 30 * day,
    );
    let videos = [
        ("Behind the scenes: lighting a forest", 1),
        ("Character rigging, part 3", 4),
        ("Open movie premiere", 9),
        ("Sculpting live", 12),
        ("Rendering in the cloud", 20),
    ];
    let listed: Vec<Listed> = videos
        .iter()
        .enumerate()
        .map(|(k, (t, d))| Listed {
            key: format!("youtube:sample{k}"),
            title: (*t).into(),
            url: format!("https://www.youtube.com/watch?v=sample{k}"),
            kind: Kind::Video,
            date: Some(now - d * day),
            ..Default::default()
        })
        .collect();
    s.take(channel, Some("Blender Studio"), &listed[2..], now - 8 * day);
    s.take(channel, None, &listed, now - 1800);
    if let Some(sub) = s.get_mut(channel) {
        sub.title = "Blender Studio".into();
        for (e, (state, dl)) in sub.entries.iter_mut().zip([
            // Downloads no list has (the pictures' list is their own).
            (State::Queued, Some(u64::MAX - 1)),
            (State::Done, Some(u64::MAX - 2)),
            (State::Skipped, None),
            (State::Skipped, None),
            (State::Skipped, None),
        ]) {
            e.state = state;
            e.download = dl;
            if state == State::Done {
                e.file = Some("Behind the scenes.mp4".into());
            }
        }
        sub.unseen = 2;
    }
    let podcast = s.add(
        "https://feeds.example.org/open-space-hour.xml",
        Source::Feed {
            url: "https://feeds.example.org/open-space-hour.xml".into(),
        },
        "Open Space Hour",
        Opts {
            keep: 10,
            ..Opts::default()
        },
        3,
        now - 60 * day,
    );
    if let Some(sub) = s.get_mut(podcast) {
        sub.checked = Some(now - 600);
        sub.ok_at = sub.checked;
        for (k, state) in [State::Done, State::Done, State::Done, State::Deleted]
            .into_iter()
            .enumerate()
        {
            sub.entries.push(Entry {
                key: format!("osh-{k}"),
                title: format!(
                    "Episode {}: {}",
                    42 - k,
                    ["The Moon", "Mars rovers", "Comets", "Night sky"][k]
                ),
                url: format!("https://feeds.example.org/media/osh-{k}.mp3"),
                kind: Kind::File,
                date: Some(now - (k as i64 * 7 + 2) * day),
                episode: Some(42 - k as u32),
                ext: Some("mp3".into()),
                state,
                ..Default::default()
            });
        }
    }
    let list = s.add(
        "https://www.youtube.com/playlist?list=PLsample",
        Source::YoutubePlaylist {
            list: "PLsample".into(),
        },
        "Tutorials",
        Opts::default(),
        0,
        now - 90 * day,
    );
    s.failed(list, Problem::Refused, "HTTP Error 429".into(), now - 300);
    let paused = s.add(
        "https://vimeo.com/openmovies",
        Source::Site {
            url: "https://vimeo.com/openmovies".into(),
        },
        "Open Movies",
        Opts::default(),
        0,
        now - 9 * day,
    );
    if let Some(sub) = s.get_mut(paused) {
        sub.paused = true;
        sub.checked = Some(now - 2 * day);
        sub.ok_at = sub.checked;
    }
    s
}
