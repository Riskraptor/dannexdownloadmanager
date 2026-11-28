//! Find subtitles with a made-up open film and made-up subtitles, nothing asked of the network
//! (`/show subtitles:sample`, for screenshots and checks): `:searching`, `:done`, `:none` and
//! `:account` show its other states.

use std::path::PathBuf;

use mdm_tools::subtitles_find::{self as sf, Candidate, Provider, Query, langs};

use super::job::{self, Job, Stage};
use super::target::{Ask, Target, Video};

fn cand(lang: &str, release: &str, downloads: u64) -> Candidate {
    Candidate {
        provider: Provider::OpenSubtitles,
        id: release.to_owned(),
        lang: lang.to_owned(),
        release: release.to_owned(),
        title: "Sintel".into(),
        year: Some(2010),
        episode: None,
        downloads: Some(downloads),
        rating: None,
        hash_match: false,
        hearing_impaired: false,
        forced: false,
        machine: false,
        via: String::new(),
        score: 0,
    }
}

/// The made-up subtitles, the interface's language's first.
fn found(langs: &[String]) -> Vec<Candidate> {
    let first = langs.first().map_or("en", String::as_str);
    let mut synced = cand(first, "Sintel.2010.1080p.WEB-DL.x264-GRP", 18_240);
    synced.hash_match = true;
    let mut hi = cand("en", "Sintel.2010.BDRip.x264-DEV", 1_203);
    hi.hearing_impaired = true;
    let mut gest = cand("en", "WEB-DL GRP", 412);
    gest.provider = Provider::Gestdown;
    gest.via = "Addic7ed".into();
    vec![
        synced,
        cand(first, "Sintel.2010.720p.BluRay.x264-DEV", 9_632),
        cand("en", "Sintel.2010.1080p.WEB-DL.x264-GRP", 7_019),
        hi,
        gest,
        cand("fr", "Sintel.2010.DVDRip.XviD-FRA", 845),
        cand("es", "Sintel.2010.720p.WEBRip", 377),
    ]
}

/// `/show subtitles:<state>`.
pub fn show_named(state: &str, _rt: &tokio::runtime::Handle, ctx: &egui::Context) {
    let video = PathBuf::from("Sintel.2010.1080p.WEB-DL.x264-GRP.mkv");
    let wanted = langs::wanted(crate::i18n::code(), &["fr".into(), "es".into()]);
    let target = Target {
        item: 0,
        video: video.clone(),
        folder: None,
        size: Some(1_288_490_189),
        episode: None,
        torrent: None,
        playing: None,
    };
    let query = Query {
        name: sf::parse(&target.name(), None, None),
        size: target.size,
        hash: Some("8e245d9679d31e12".into()),
        langs: wanted.clone(),
    };
    let found = found(&wanted);
    let first = wanted.first().cloned().unwrap_or_else(|| "en".into());
    let stage = match state {
        "searching" => Stage::Searching,
        "done" => Stage::Done(first),
        // i18n: Find subtitles: no subtitle was found for the video in the languages asked
        "none" => Stage::Nothing(crate::i18n::t("No subtitles found").to_owned()),
        _ => Stage::Choosing,
    };
    let listed = matches!(stage, Stage::Choosing | Stage::Done(_));
    let mut j = Job {
        round: 0,
        ask: Ask {
            item: 0,
            video: Video::File(video),
            playing: None,
        },
        target: Some(target),
        query: Some(query),
        cfg: None,
        langs: wanted,
        stage,
        found: if listed { found } else { Vec::new() },
        notes: Vec::new(),
        shown: true,
        from_player: false,
        // Screenshots: it stays.
        done_at: None,
        account: state == "account",
        account_user: if state == "account" {
            "dannex".into()
        } else {
            String::new()
        },
        ui: Default::default(),
    };
    if listed {
        j.ui.rows.selected = Some(0);
    }
    if state == "account" {
        j.ui.account = Some(super::account::Form::new(j.account_user.clone(), true));
    }
    *job::lock() = Some(j);
    ctx.request_repaint();
}
