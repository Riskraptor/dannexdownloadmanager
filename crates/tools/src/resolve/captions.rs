//! A video site's machine translations, asked for as its page's own player asks for captions.
//!
//! YouTube refuses its translations (HTTP 429) to a program sooner than anything else. The
//! player's request for captions, as the browser extension saw it leave
//! (`mdm_ipc::page::YouTubeFacts::captions`), carries what shows a real player asks; the same
//! request with another language (`tlang=`) is how the player itself gets a translation. So the
//! looked-up page's translations are given that address, and whoever downloads them asks as the
//! player would. The captions people wrote or spoke keep their own addresses: those are given to
//! anyone.

use mdm_ipc::page::YouTubeFacts;
use url::Url;

/// What an address says of the captions wanted (the track, the language it is translated into,
/// the kind of file): the only things taken from the looked-up page's.
const WHICH: [&str; 5] = ["lang", "kind", "name", "tlang", "fmt"];

/// `json`, a looked-up page of the video `facts` are about, its translations asked for as its
/// player asked for captions; as it is when the player asked for none.
pub(super) fn as_the_player(json: Vec<u8>, url: &str, facts: Option<&YouTubeFacts>) -> Vec<u8> {
    let Some(asked) = crate::proc::youtube_facts_for(facts, url)
        .and_then(|f| f.captions.as_deref())
        .and_then(|a| Url::parse(a).ok())
    else {
        return json;
    };
    let Ok(mut info) = serde_json::from_slice::<serde_json::Value>(&json) else {
        return json;
    };
    if !readdress(&mut info, &asked) {
        return json;
    }
    tracing::info!("subtitles: translations asked for as the page's player asked for captions");
    serde_json::to_vec(&info).unwrap_or(json)
}

/// Give every translation on page `info` the player's address `asked`; false when it has none.
fn readdress(info: &mut serde_json::Value, asked: &Url) -> bool {
    let Some(languages) = info["automatic_captions"].as_object_mut() else {
        return false;
    };
    let mut any = false;
    for file in languages
        .values_mut()
        .filter_map(|l| l.as_array_mut())
        .flatten()
    {
        let Some(new) = (file["url"].as_str())
            .filter(|u| super::is_translation(u))
            .and_then(|u| Url::parse(u).ok())
            .and_then(|u| merged(&u, asked))
        else {
            continue;
        };
        file["url"] = new.into();
        any = true;
    }
    any
}

/// The player's address `asked`, for the captions address `wanted` names; None when they are
/// not the same video's.
fn merged(wanted: &Url, asked: &Url) -> Option<String> {
    let video = |u: &Url| {
        u.query_pairs()
            .find(|(k, _)| k == "v")
            .map(|(_, v)| v.into_owned())
    };
    if wanted.path() != asked.path() || video(wanted)? != video(asked)? {
        return None;
    }
    let is_which = |k: &str| WHICH.contains(&k);
    let mut out = asked.clone();
    out.query_pairs_mut()
        .clear()
        .extend_pairs(asked.query_pairs().filter(|(k, _)| !is_which(k)))
        .extend_pairs(wanted.query_pairs().filter(|(k, _)| is_which(k)));
    Some(out.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://www.youtube.com/watch?v=aqz-KE-bpKQ";

    fn facts(captions: Option<&str>) -> YouTubeFacts {
        YouTubeFacts {
            video: "aqz-KE-bpKQ".into(),
            captions: captions.map(str::to_owned),
            ..Default::default()
        }
    }

    fn page() -> Vec<u8> {
        let tt = |q: &str| {
            format!("https://www.youtube.com/api/timedtext?v=aqz-KE-bpKQ&signature=HELPER&{q}")
        };
        serde_json::to_vec(&serde_json::json!({
            "id": "aqz-KE-bpKQ",
            "subtitles": {"fr": [{"ext": "srt", "url": tt("lang=fr&fmt=srt")}]},
            "automatic_captions": {
                "fr-orig": [{"ext": "srt", "url": tt("lang=fr&kind=asr&fmt=srt")}],
                "hr": [
                    {"ext": "srt", "url": tt("lang=fr&kind=asr&tlang=hr&fmt=srt")},
                    {"ext": "vtt", "url": tt("lang=fr&kind=asr&tlang=hr&fmt=vtt")},
                ],
                "other": [{"ext": "srt", "url": "https://www.youtube.com/api/timedtext?v=another0000&tlang=hr"}],
            },
        }))
        .unwrap()
    }

    /// The player's request for its captions, English shown in German.
    const ASKED: &str = "https://www.youtube.com/api/timedtext?v=aqz-KE-bpKQ&ei=x&sparams=ip%2Cexpire&signature=PLAYER&lang=en&name=Hand%20made&tlang=de&fmt=json3&pot=MnSubs%3D&c=WEB";

    #[test]
    fn a_translation_is_asked_for_as_the_player_asks() {
        let out = as_the_player(page(), PAGE, Some(&facts(Some(ASKED))));
        let info: serde_json::Value = serde_json::from_slice(&out).unwrap();
        let url = |lang: &str, n: usize| {
            let u = Url::parse(info["automatic_captions"][lang][n]["url"].as_str().unwrap());
            u.unwrap()
        };
        let pairs = |u: &Url| -> std::collections::BTreeMap<String, String> {
            u.query_pairs().into_owned().collect()
        };
        for (n, fmt) in [(0, "srt"), (1, "vtt")] {
            let p = pairs(&url("hr", n));
            // The player's session and token; the track, the language and the kind of file are
            // the ones wanted, and nothing of the track the player showed stays.
            for (k, v) in [
                ("signature", "PLAYER"),
                ("pot", "MnSubs="),
                ("sparams", "ip,expire"),
                ("lang", "fr"),
                ("kind", "asr"),
                ("tlang", "hr"),
                ("fmt", fmt),
            ] {
                assert_eq!(p.get(k).map(String::as_str), Some(v), "{k}");
            }
            assert!(!p.contains_key("name"));
            assert_eq!(url("hr", n).query_pairs().count(), p.len(), "each once");
        }
        // It is still known for a translation, from the same captions.
        assert!(super::super::is_translation(url("hr", 0).as_str()));
        // The captions themselves, and another video's, as they were.
        for (list, lang) in [("subtitles", "fr"), ("automatic_captions", "fr-orig")] {
            let u = info[list][lang][0]["url"].as_str().unwrap();
            assert!(u.contains("signature=HELPER") && !u.contains("pot="), "{u}");
        }
        assert!(url("other", 0).as_str().contains("another0000"));
    }

    #[test]
    fn a_page_is_left_alone_without_the_player_s_request() {
        for f in [
            None,
            Some(facts(None)),
            Some(facts(Some("not an address"))),
            Some(YouTubeFacts {
                video: "another0000".into(),
                ..facts(Some(ASKED))
            }),
        ] {
            assert_eq!(as_the_player(page(), PAGE, f.as_ref()), page());
        }
        assert_eq!(
            as_the_player(b"not json".to_vec(), PAGE, Some(&facts(Some(ASKED)))),
            b"not json"
        );
    }
}
