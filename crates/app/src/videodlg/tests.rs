use super::*;

/// The subtitles the window would save with choice `c` of video `v` as it opens, untouched:
/// the last video's choice (`pref`, settings.video_subs) where this video has that language
/// ([`picks_for`]), else none.
fn default_subs(v: &Video, c: &Choice, pref: &Subs) -> Subs {
    let subs = mdm_tools::resolve::sub_choices(v, &[crate::i18n::code()]);
    subs_for_choice(c, &subs_at(&subs, &picks_for(&subs, pref), pref.embed))
}

/// #359: a Dailymotion player embedded in another site is looked up at the video's own page,
/// without that site as its Referer (Dailymotion answers 403); any other page keeps it.

#[test]
fn an_embedded_player_taken_to_its_page_drops_the_embedding_sites_referer() {
    let from = |page: &str| {
        let context = mdm_ipc::Command {
            referer: Some("https://news.test/article".into()),
            ..Default::default()
        };
        VideoDialog::for_page(PathBuf::from("v"), page, context)
    };
    let embed = from("https://geo.dailymotion.com/player/x1abc.html?video=x9xyz12");
    assert_eq!(embed.page, "https://www.dailymotion.com/video/x9xyz12");
    assert_eq!(embed.context().referer, None);
    let plain = from("https://player.vimeo.test/video/1");
    assert_eq!(
        plain.context().referer.as_deref(),
        Some("https://news.test/article")
    );
}

/// #317: Cloudflare's check in plain words, saying what to try for each kind of cookies had.
#[test]
fn a_bot_check_says_what_to_try() {
    let check = "yt-dlp failed: [generic] Got HTTP Error 403 caused by Cloudflare anti-bot challenge; try again with --extractor-args \"generic:impersonate\"";
    let none = lookup_error(check, false, None);
    assert!(none.contains("bot check"), "{none}");
    assert!(none.contains("Cookies for video sites"), "{none}");
    let sent = lookup_error(check, true, None);
    assert!(sent.contains("even with your browser's cookies"), "{sent}");
    let firefox = mdm_tools::proc::BrowserCookies::new("firefox", "").unwrap();
    let chrome_had = lookup_error(check, false, Some(&firefox));
    assert!(
        chrome_had.contains("even with Firefox's cookies"),
        "{chrome_had}"
    );
    assert_eq!(
        lookup_error("yt-dlp failed: Something new", false, None),
        "yt-dlp failed: Something new"
    );
}

/// Why YouTube won't give a video, in plain words without the tools' names: removed, private,
/// members' only, signed-in adults only (what to do with or without the browser's sign-in),
/// another country, not started yet, a site change the tools can't read yet, or only
/// "unavailable". yt-dlp's own words as YouTube's pages make it say them.
#[test]
fn why_a_video_cant_be_had_in_plain_words() {
    let said = |e: &str, sent: bool| lookup_error(e, sent, None);
    let cases = [
        (
            "ERROR: [youtube] abc: Video unavailable. This video has been removed by the uploader",
            "was removed",
        ),
        (
            "ERROR: [youtube] abc: Video unavailable. This video is no longer available because the YouTube account associated with this video has been terminated.",
            "was removed",
        ),
        (
            "ERROR: [youtube] abc: Video unavailable. This video is no longer available due to a copyright claim by Someone",
            "for copyright",
        ),
        (
            "ERROR: [youtube] abc: Private video. Sign in if you've been granted access to this video",
            "is private",
        ),
        (
            "ERROR: [youtube] abc: Join this channel to get access to members-only content like this video, and other exclusive perks.",
            "Members-only",
        ),
        (
            "ERROR: [youtube] abc: This video is available to this channel's members on level: Fan",
            "Members-only",
        ),
        (
            "ERROR: [youtube] abc: The uploader has not made this video available in your country",
            "your country",
        ),
        (
            "ERROR: [youtube] abc: Premieres in 3 hours",
            "hasn't started yet",
        ),
        (
            "ERROR: [youtube] abc: This live event will begin in a few moments.",
            "hasn't started yet",
        ),
        (
            "ERROR: [youtube] abc: Video unavailable. This content isn’t available.",
            "isn't available (",
        ),
        ("yt-dlp failed: Video unavailable", "isn't available ("),
        (
            "ERROR: [youtube] abc: Failed to extract any player response; please report this issue on  https://github.com/yt-dlp/yt-dlp/issues?q= , filling out the appropriate issue template. Confirm you are on the latest version using  yt-dlp -U",
            "can't read this video yet",
        ),
        (
            "ERROR: [youtube] abc: Requested format is not available. Use --list-formats for a list of available formats",
            "can't read this video yet",
        ),
        (
            "ERROR: [youtube] abc: The page needs to be reloaded.",
            "can't read this video yet",
        ),
    ];
    for (e, want) in cases {
        let text = said(e, false);
        assert!(text.contains(want), "{e}\n  said: {text}");
        assert!(
            !text.contains("yt-dlp") && !text.contains("ffmpeg"),
            "no tool's name: {text}"
        );
    }
    let age = "ERROR: [youtube] abc: Sign in to confirm your age. This video may be inappropriate for some users.";
    assert!(
        said(age, false).contains("use the Download video button"),
        "{}",
        said(age, false)
    );
    assert!(
        said(age, true).contains("wasn't enough"),
        "{}",
        said(age, true)
    );
    let firefox = mdm_tools::proc::BrowserCookies::new("firefox", "").unwrap();
    assert!(lookup_error(age, false, Some(&firefox)).contains("wasn't enough"));
    // The tools may be too old for these: the look-up updates them and tries again.
    assert!(tools_outdated(cases[11].0) && tools_outdated(cases[12].0));
    assert!(tools_outdated(cases[13].0));
    assert!(!tools_outdated(cases[0].0) && !tools_outdated(age));
}

/// A site refusing yt-dlp outright is named (TikTok turns an address away for a while after
/// many requests), with what still works; a bot check or a sign-in keeps its own words.
#[test]
fn a_site_that_refused_is_named() {
    let page = "https://www.tiktok.com/@scout2015/video/6718335390845095173";
    let refused = "yt-dlp failed: [TikTok] 6718335390845095173: Unable to download webpage: HTTP Error 403: Forbidden (caused by <HTTPError 403: Forbidden>)";
    let said = lookup_error_at(refused, true, None, page);
    assert!(
        said.starts_with("tiktok.com refused the connection (HTTP 403 Forbidden)"),
        "{said}"
    );
    assert!(said.contains("Download video button"), "{said}");
    let often =
        "yt-dlp failed: [TikTok] 1: Unable to download webpage: HTTP Error 429: Too Many Requests";
    assert!(
        lookup_error_at(often, false, None, page)
            .starts_with("tiktok.com says it was asked too often")
    );
    // A bot check it names, a sign-in, anything else: as lookup_error says them.
    let check =
        "yt-dlp failed: [generic] Got HTTP Error 403 caused by Cloudflare anti-bot challenge";
    assert_eq!(
        lookup_error_at(check, true, None, page),
        lookup_error(check, true, None)
    );
    let sign_in = "yt-dlp failed: [youtube] x: Sign in to confirm you're not a bot. HTTP Error 403";
    assert_eq!(
        lookup_error_at(sign_in, true, None, page),
        lookup_error(sign_in, true, None)
    );
    let other = "yt-dlp failed: Something new";
    assert_eq!(lookup_error_at(other, true, None, page), other);
    // No site to name: as before.
    assert_eq!(lookup_error_at(refused, true, None, "not a page"), refused);
}

/// #229: yt-dlp's refusals and its trouble with a browser's cookies, in DDM's words, saying
/// which cookies it had.
#[test]
fn cookie_and_sign_in_errors_in_plain_words() {
    let bot = "yt-dlp failed: [youtube] A1WG3x-Ebpk: Sign in to confirm you're not a bot. Use --cookies-from-browser or --cookies for the authentication.";
    assert!(lookup_error(bot, false, None).contains("Cookies for video sites"));
    assert!(lookup_error(bot, true, None).contains("even with your browser's cookies"));
    let firefox = mdm_tools::proc::BrowserCookies::new("firefox", "").unwrap();
    let chrome = mdm_tools::proc::BrowserCookies::new("chrome", "").unwrap();
    assert_eq!(
        lookup_error(bot, false, Some(&firefox)),
        "The site wants you signed in, even with Firefox's cookies. Sign in to it in Firefox, then look the page up again."
    );
    // Chrome's app-bound cookies: only a warning, kept on the error (proc::with_cookie_trouble).
    let v20 = format!("{bot} (unknown cookie version: \"b'v20'\")");
    let said = lookup_error(&v20, false, Some(&chrome));
    if cfg!(windows) {
        assert!(
            said.starts_with("Chrome keeps its cookies locked"),
            "{said}"
        );
    } else {
        // No app-bound encryption elsewhere: yt-dlp's own words.
        assert!(
            said.starts_with("DDM couldn't read Chrome's cookies: "),
            "{said}"
        );
    }
    // Linux: the key wasn't in the keyring.
    let v11 = format!("{bot} (cannot decrypt v11 cookies: no key found)");
    let said = lookup_error(&v11, false, Some(&chrome));
    if cfg!(windows) {
        assert!(
            said.starts_with("Chrome keeps its cookies locked"),
            "{said}"
        );
    } else {
        assert!(said.contains("system's keyring"), "{said}");
    }
    assert!(
        lookup_error(
            "yt-dlp failed: failed to load cookies (Could not copy Chrome cookie database. See  https://github.com/yt-dlp/yt-dlp/issues/7271  for more info)",
            false,
            Some(&chrome)
        )
        .starts_with("DDM can't read Chrome's cookies while Chrome is open")
    );
    assert!(
        lookup_error(
            "yt-dlp failed: failed to load cookies (could not find firefox cookies database in 'C:\\p')",
            false,
            Some(&firefox)
        )
        .starts_with("DDM found no cookies of Firefox")
    );
    let keyring = lookup_error(
        "yt-dlp failed: Sign in (failed to read from keyring)",
        false,
        Some(&chrome),
    );
    assert!(keyring.contains("system's keyring"), "{keyring}");
    // Anything else stays yt-dlp's own words.
    assert_eq!(
        lookup_error("yt-dlp failed: Something new", false, Some(&firefox)),
        "yt-dlp failed: Something new"
    );
}

fn sub(code: &str, automatic: bool) -> SubChoice {
    SubChoice {
        code: code.into(),
        name: code.into(),
        automatic,
        translated: false,
        from: None,
    }
}

fn want(langs: &[&str], automatic: bool) -> Subs {
    Subs {
        langs: langs.iter().map(|l| l.to_string()).collect(),
        automatic,
        ..Default::default()
    }
}

/// The Subtitles list (#68): None, All the uploader's when they gave two or more, then each
/// language, the automatic ones marked.
#[test]
fn subtitle_list_entries() {
    let subs = [sub("de", false), sub("fr", false), sub("en", true)];
    assert_eq!(
        sub_items(&subs, true),
        ["None", "All the uploader's", "de", "fr", "en, automatic"]
    );
    assert_eq!(sub_items(&subs[2..], true), ["None", "en, automatic"]);
    assert_eq!(sub_items(&[], true), ["None on this page"]);
    assert_eq!(sub_items(&[], false), ["None"]);
}

/// The last video's choice finds its place in the next video's list: the same language
/// (the uploader's first), a variant of it, every uploader's again, or none.
#[test]
fn the_last_choice_is_offered_again() {
    let subs = [sub("de", false), sub("pt-BR", false), sub("en", true)];
    let none: Vec<usize> = Vec::new();
    assert_eq!(picks_for(&subs, &Subs::default()), none);
    assert_eq!(picks_for(&subs, &want(&[ALL_UPLOADERS], false)), [1]);
    assert_eq!(picks_for(&subs, &want(&["de"], false)), [2]);
    assert_eq!(picks_for(&subs, &want(&["pt"], false)), [3], "pt for pt-BR");
    assert_eq!(
        picks_for(&subs, &want(&["en"], false)),
        [4],
        "the automatic one"
    );
    assert_eq!(picks_for(&subs, &want(&["ja"], false)), none);
    // Several: each found, in the list's order; one missing, the others still.
    assert_eq!(picks_for(&subs, &want(&["en", "ja", "de"], true)), [2, 4]);
    // One uploader's language only: "all" stands for it.
    let one = [sub("fr", false), sub("en", true)];
    assert_eq!(picks_for(&one, &want(&[ALL_UPLOADERS], false)), [1]);
}

/// onehack.st, 2026-12-03: several subtitles at once. A language is ticked beside the others,
/// None unticks them all, All the uploader's stands alone; uploader's and automatic languages
/// together ask for both kinds, and the next video finds them again.
#[test]
fn several_subtitles_at_once() {
    let subs = [sub("de", false), sub("fr", false), sub("en", true)];
    // None, All the uploader's, de, fr, en (automatic).
    let mut picks: Vec<usize> = Vec::new();
    for i in [2, 4, 3] {
        picks = toggled(&picks, i, true);
    }
    assert_eq!(picks, [2, 3, 4]);
    assert_eq!(toggled(&picks, 3, true), [2, 4], "unticked");
    assert_eq!(toggled(&picks, 1, true), [1], "All the uploader's alone");
    assert_eq!(toggled(&[1], 3, true), [3], "a language unticks it");
    assert_eq!(toggled(&[1], 1, true), Vec::<usize>::new());
    assert_eq!(toggled(&picks, 0, true), Vec::<usize>::new(), "None");
    // Without All the uploader's, entry 1 is a language.
    assert_eq!(toggled(&[2], 1, false), [1, 2]);
    let items = ["None", "All the uploader's", "de", "fr", "en, automatic"];
    assert_eq!(sub_face(&items, &[2, 4]), "de, en, automatic");
    assert_eq!(sub_face(&items, &[]), "None");
    let both = subs_at(&subs, &[2, 4], true);
    assert_eq!(both.langs, ["de", "en"]);
    assert!(both.automatic && both.with_uploaders && both.embed);
    let theirs = subs_at(&subs, &[2, 3], false);
    assert_eq!(theirs.langs, ["de", "fr"]);
    assert!(!theirs.automatic && !theirs.with_uploaders);
    assert_eq!(subs_at(&subs, &[1, 3], false).langs, [ALL_UPLOADERS]);
    assert_eq!(picks_for(&subs, &both), [2, 4]);
    assert_eq!(picks_for(&subs, &theirs), [2, 3]);
}

/// Each entry stands for what yt-dlp is asked.
#[test]
fn entries_ask_for_their_subtitles() {
    let mut d = VideoDialog::blank(PathBuf::from("."));
    d.subs = vec![sub("de", false), sub("fr", false), sub("en-orig", true)];
    d.embed = true;
    let mut at = |i: usize| {
        d.sub_picks = if i == 0 { Vec::new() } else { vec![i] };
        d.chosen_subs()
    };
    assert!(at(0).langs.is_empty());
    assert_eq!(at(1).langs, [ALL_UPLOADERS]);
    assert_eq!(at(3).langs, ["fr"]);
    let auto = at(4);
    assert_eq!(auto.langs, ["en-orig"]);
    assert!(auto.automatic && auto.embed);
}

/// #345: a stream the browser's button sent (its manifest, which yt-dlp names after its
/// address) is saved under the title of the page that played it; a video yt-dlp titled
/// itself keeps yt-dlp's title.
#[test]
fn a_streams_file_is_named_after_its_page() {
    const STREAM: &str = r#"{"title": "master", "formats": [
        {"format_id": "hls-720", "ext": "mp4", "height": 720, "vcodec": "avc1", "acodec": "mp4a"}]}"#;
    let video = || mdm_tools::resolve::parse(STREAM.as_bytes()).unwrap();
    let src = "https://cdn.test/v/hls/master.m3u8";
    let context = mdm_ipc::Command {
        video_page: Some(src.into()),
        video_title: Some("A talk: about download managers? ".into()),
        ..Default::default()
    };
    let mut d = VideoDialog::for_page(PathBuf::from("."), src, context.clone());
    d.set_video(video());
    assert_eq!(d.name, "A talk - about download managers.mp4");
    // No page title came (an older extension, or a page yt-dlp read itself): yt-dlp's.
    let mut d = VideoDialog::for_page(PathBuf::from("."), src, Default::default());
    d.set_video(video());
    assert_eq!(d.name, "master.mp4");
    // The address edited: the browser's title is not for it.
    let mut d = VideoDialog::for_page(PathBuf::from("."), src, context.clone());
    d.page = "https://cdn.test/other/index.m3u8".into();
    d.set_video(video());
    assert_eq!(d.name, "master.mp4");
    // A page yt-dlp read itself: its title, not the browser's.
    const TITLED: &str = r#"{"title": "Its own title", "formats": [
        {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a"}]}"#;
    let page = "https://videos.test/watch?v=1";
    let mut d = VideoDialog::for_page(PathBuf::from("."), page, context);
    d.set_video(mdm_tools::resolve::parse(TITLED.as_bytes()).unwrap());
    assert_eq!(d.name, "Its own title.mp4");
}

/// The browser's quality menu adds its choice as this window would, untouched: the same
/// file name, and the subtitles it preselects from the last video's choice.
#[test]
fn the_quality_menu_adds_what_the_window_would() {
    const TALK: &str = r#"{"title": "A talk: in Lisbon", "language": "en", "duration": 60, "formats": [
        {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 29000000},
        {"format_id": "43", "ext": "webm", "height": 480, "vcodec": "vp8", "acodec": "vorbis"},
        {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "filesize": 61000000}],
        "subtitles": {"de": [{"name": "German"}], "fr": [{"name": "French"}]}}"#;
    let v = mdm_tools::resolve::parse(TALK.as_bytes()).unwrap();
    let page = "https://videos.test/talk";
    let with_title = mdm_ipc::Command {
        video_page: Some(page.into()),
        video_title: Some(" The page's title ".into()),
        ..Default::default()
    };
    let embed = |mut s: Subs| {
        s.embed = true;
        s
    };
    for merge in [false, true] {
        let choices = mdm_tools::resolve::choices(&v, merge);
        assert!(choices.len() >= 2);
        for context in [mdm_ipc::Command::default(), with_title.clone()] {
            for pref in [
                Subs::default(),
                want(&["de"], false),
                embed(want(&["fr"], false)),
                want(&["ja"], false),
                embed(want(&[ALL_UPLOADERS], false)),
            ] {
                let mut d = VideoDialog::for_page(PathBuf::from("."), page, context.clone())
                    .with_subs(pref.clone());
                // As set_video leaves it, with or without ffmpeg (not this computer's):
                // yt-dlp's title is the page's own, which no browser title replaces.
                assert_eq!(page_title(&context, &v, page), None);
                d.video = Some((v.clone(), choices.clone()));
                d.subs = mdm_tools::resolve::sub_choices(&v, &[crate::i18n::code()]);
                d.sub_picks = picks_for(&d.subs, &d.pref);
                for (i, c) in choices.iter().enumerate() {
                    d.chosen = i;
                    d.name_from_choice();
                    assert_eq!(
                        subs_for_choice(c, &d.chosen_subs()),
                        default_subs(&v, c, &pref),
                        "{pref:?} {c:?}"
                    );
                    assert_eq!(d.name, file_name(&v.title, page, c));
                }
            }
        }
    }
    let choices = mdm_tools::resolve::choices(&v, false);
    let mp4 = choices.iter().find(|c| c.ext == "mp4").unwrap();
    let webm = choices.iter().find(|c| c.ext == "webm").unwrap();
    let audio = choices
        .iter()
        .find(|c| mdm_tools::resolve::is_audio(c))
        .unwrap();
    assert_eq!(default_subs(&v, mp4, &want(&["de"], false)).langs, ["de"]);
    let fr = default_subs(&v, webm, &embed(want(&["fr"], false)));
    assert_eq!(fr.langs, ["fr"]);
    assert!(!fr.embed, "a WebM can't hold them: beside it");
    assert!(default_subs(&v, mp4, &embed(want(&["fr"], false))).embed);
    assert!(
        default_subs(&v, audio, &want(&["de"], false))
            .langs
            .is_empty(),
        "none with the sound alone"
    );
    assert!(
        default_subs(&v, mp4, &want(&["ja"], false))
            .langs
            .is_empty(),
        "not on this page: none"
    );
    assert_eq!(file_name(&v.title, page, mp4), "A talk - in Lisbon.mp4");
    // Named after its address (`talk`): the page's title, trimmed (#345).
    let hashed = Video {
        title: "talk".into(),
        ..v.clone()
    };
    assert_eq!(
        page_title(&with_title, &hashed, page),
        Some("The page's title")
    );
    assert_eq!(
        page_title(&mdm_ipc::Command::default(), &hashed, page),
        None
    );
    // A stream DDM read itself, named by the page's data rather than looked up at its own
    // address: its title is the stream's name (`master`), and the page's title names it.
    let read = mdm_tools::direct::Read {
        manifest: url::Url::parse("https://cdn.test/v/master.m3u8").unwrap(),
        kind: mdm_tools::direct::Kind::Hls,
        title: "master".into(),
        duration: None,
        formats: Vec::new(),
        captions: Vec::new(),
    };
    assert_eq!(
        page_title(&with_title, &read.video(), page),
        Some("The page's title")
    );
    // A title that names nothing (a Facebook video's number, a stream's word): the page's, a
    // count of unread items off, and the file named without the site's name.
    let fb_page = "https://www.facebook.com/watch/?v=1459196862990387";
    let fb = |title: &str| mdm_ipc::Command {
        video_title: Some(title.into()),
        ..Default::default()
    };
    for nothing in [
        "1459196862990387",
        "videoplayback",
        "video_1459196862990387",
    ] {
        let numbered = Video {
            title: nothing.into(),
            ..v.clone()
        };
        let context = fb("(3) Sunset over the lake | Facebook");
        let title = page_title(&context, &numbered, fb_page);
        assert_eq!(title, Some("Sunset over the lake | Facebook"), "{nothing}");
        assert_eq!(
            file_name(title.unwrap(), fb_page, mp4),
            "Sunset over the lake.mp4"
        );
        // A page's title that is only the site's name: yt-dlp's stays.
        assert_eq!(page_title(&fb("(3) Facebook"), &numbered, fb_page), None);
    }
    // A real title from yt-dlp stays whatever the page's.
    assert_eq!(page_title(&fb("Other | Facebook"), &v, fb_page), None);
}

/// #661: a page's address from the clipboard comes a frame or more after the window opens:
/// it fills an empty box only, and only with a web address.
#[test]
fn the_clipboard_fills_only_an_empty_page_box() {
    let (video, _) = dirs();
    let mut d = VideoDialog::blank(video.clone());
    d.fill_from_clipboard(
        " https://video.example/talk 
",
    );
    assert_eq!(d.page, "https://video.example/talk");
    d.fill_from_clipboard("https://video.example/other");
    assert_eq!(
        d.page, "https://video.example/talk",
        "not over what is there"
    );
    let mut d = VideoDialog::blank(video);
    d.fill_from_clipboard("ftp://files.example/a.mp4");
    assert_eq!(d.page, "");
}

/// The Video and Music categories' folders (not made: only their names are compared).
fn dirs() -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join("mdm-611");
    (base.join("Video"), base.join("Music"))
}

/// Download video as the app opens it (Save to: Video's folder, Music's offered), a video
/// with a sound-only choice and video ones looked up, without yt-dlp or ffmpeg.
fn looked_up(music: bool) -> VideoDialog {
    const SAMPLE: &str = r#"{"title": "A talk", "duration": 60, "formats": [
        {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 2900},
        {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "filesize": 6100}]}"#;
    let (video, music_dir) = dirs();
    let mut d = VideoDialog::for_page(video, "https://video.example/talk", Default::default())
        .with_music_folder(music.then_some(music_dir));
    // No helpers looked for on this computer: no merged qualities.
    d.tools = Some((None, None, None));
    d.looked_up = d.page.clone();
    d.set_video(mdm_tools::resolve::parse(SAMPLE.as_bytes()).unwrap());
    d
}

/// #743: Download video takes the helpers as found beside the window (`found_tools`, read
/// there): a new answer is taken, a looked-up video's qualities following ffmpeg (the merged
/// ones once it is there, as when the window read it on its own thread after an install). The
/// same answer again changes nothing, and the older one, still standing while the folder is
/// read again after an install, doesn't undo what the install read on its own thread.
#[test]
fn the_helpers_found_beside_the_window_are_taken() {
    let mut d = looked_up(false);
    let v = d.video.as_ref().unwrap().0.clone();
    let choices = |d: &VideoDialog| d.video.as_ref().unwrap().1.clone();
    assert_eq!(choices(&d), mdm_tools::resolve::choices(&v, false));
    let tool = |exe: &str| mdm_tools::Installed {
        version: "1".into(),
        exe: PathBuf::from(exe),
    };
    let old: Tools = (None, Some(tool("yt-dlp")), None);
    d.take_tools(Some(old.clone()));
    assert_eq!(d.tools, Some(old.clone()));
    assert_eq!(choices(&d), mdm_tools::resolve::choices(&v, false));
    // ffmpeg installed, the helpers read after it on the install's thread.
    let new: Tools = (None, Some(tool("yt-dlp")), Some(tool("ffmpeg")));
    d.set_tools(new.clone());
    assert_eq!(choices(&d), mdm_tools::resolve::choices(&v, true));
    // The older answer, still standing: not taken back.
    d.take_tools(Some(old));
    d.take_tools(None);
    assert_eq!(d.tools, Some(new.clone()));
    // The folder read again, as the install read it: the same.
    d.take_tools(Some(new.clone()));
    assert_eq!(d.tools, Some(new));
    assert_eq!(choices(&d), mdm_tools::resolve::choices(&v, true));
}

/// The choices' rows: (a sound-only one, a video one).
fn rows(d: &VideoDialog) -> (usize, usize) {
    let choices = &d.video.as_ref().unwrap().1;
    let sound = choices.iter().position(mdm_tools::resolve::is_audio);
    let video = choices
        .iter()
        .position(|c| !mdm_tools::resolve::is_audio(c));
    (sound.unwrap(), video.unwrap())
}

/// A row clicked in the choices list, as the list does it.
fn choose(d: &mut VideoDialog, row: usize) {
    d.chosen = row;
    d.name_from_choice();
}

/// What Download Now adds for a single video: (its folder, its category).
fn one(d: &VideoDialog) -> (PathBuf, Category) {
    match d.added() {
        Some(VideoOut::One(add)) => (add.dest.parent().unwrap().to_owned(), add.category),
        _ => panic!("a video is added"),
    }
}

/// #611: a sound-only choice saves in the Music category's folder and is listed under Music;
/// a video choice again goes back to Video's.
#[test]
fn a_sound_only_choice_saves_in_music_and_back() {
    let (video, music) = dirs();
    let mut d = looked_up(true);
    let (sound, film) = rows(&d);
    choose(&mut d, film);
    assert_eq!(d.save_folder(), video);
    assert_eq!(one(&d), (video.clone(), Category::Video));
    choose(&mut d, sound);
    assert_eq!(
        d.save_folder(),
        music,
        "Save to follows a sound-only choice"
    );
    assert_eq!(one(&d), (music.clone(), Category::Music));
    assert_eq!(d.category(), Category::Music, "the folder kept is Music's");
    choose(&mut d, film);
    assert_eq!(d.save_folder(), video, "and goes back for a video");
    assert_eq!(one(&d), (video, Category::Video));
}

/// #611: a folder the user typed or picked stays whatever is chosen; a sound-only download
/// into it is still listed under Music.
#[test]
fn a_folder_the_user_chose_stays() {
    let mut d = looked_up(true);
    let (sound, film) = rows(&d);
    let own = std::env::temp_dir().join("mdm-611").join("Talks");
    d.folder = own.display().to_string();
    choose(&mut d, sound);
    assert_eq!(d.save_folder(), own);
    assert_eq!(one(&d), (own.clone(), Category::Music));
    choose(&mut d, film);
    assert_eq!(d.save_folder(), own);
    assert_eq!(one(&d), (own, Category::Video));
}

/// The Music category deleted (#93): sound-only goes where video does, as before.
#[test]
fn without_a_music_category_sound_goes_as_video() {
    let (video, _) = dirs();
    let mut d = looked_up(false);
    let (sound, _) = rows(&d);
    choose(&mut d, sound);
    assert_eq!(d.save_folder(), video);
    assert_eq!(one(&d), (video, Category::Video));
}

/// #611: a playlist downloaded as sound only goes into the Music category's folder (then the
/// list's own folder) and each of its videos is listed under Music; a video quality, Video's.
#[test]
fn a_playlist_as_sound_saves_in_music() {
    let (video, music) = dirs();
    let many = |d: &VideoDialog| match d.added() {
        Some(VideoOut::Many(add)) => (add.folder.parent().unwrap().to_owned(), add.how.category),
        _ => panic!("a playlist is added"),
    };
    // "Audio only, original" (8), then "Up to 1080p" (3).
    for (pick, folder, category) in [("8", music, Category::Music), ("3", video, Category::Video)] {
        let mut d = looked_up(true);
        d.show_sample_list(pick);
        // As each frame of the window does.
        d.follow_sound();
        assert_eq!(d.save_folder(), folder, "quality {pick}");
        assert_eq!(many(&d), (folder, category), "quality {pick}");
    }
}

/// #171: the Download video window opened for what the browser's player loaded itself (the
/// browser's `video_src`) reads a stream there with no yt-dlp, whatever its address (no `.m3u8`
/// or `.mpd`, served as text/plain); a page, or such an address typed in, is yt-dlp's.
#[test]
fn the_window_reads_the_stream_a_player_loaded_whatever_its_address() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt
        .block_on(mdm_labserver::LabServer::start(Default::default()))
        .unwrap();
    let page = lab.url("/page?hls2=1");
    let browser = mdm_tools::proc::FromBrowser {
        referer: Some(page.clone()),
        ..Default::default()
    };
    let stream = lab.url("/hls2/playlist?id=lab");
    let read = read_stream(&stream, true, &browser, rt.handle()).expect("read by DDM");
    assert!(read.formats.iter().any(|f| f.height == Some(720)));
    assert!(read_stream(&stream, false, &browser, rt.handle()).is_none());
    assert!(read_stream(&page, true, &browser, rt.handle()).is_none());
    // An address that names a stream is read as before, from anywhere.
    let named = lab.url("/hls/master.m3u8");
    assert!(read_stream(&named, false, &browser, rt.handle()).is_some());
    // The browser's command says which address is the player's own.
    let mut d = VideoDialog::for_page(
        std::path::PathBuf::from("."),
        &stream,
        mdm_ipc::Command {
            video_page: Some(stream.clone()),
            video_src: true,
            referer: Some(page.clone()),
            ..Default::default()
        },
    );
    assert!(d.context().video_src);
    d.page = page.clone();
    assert!(!d.context().video_src, "another address typed in");
}

/// `/show video-subs:several` (screenshots): the sample's German and English (Original)
/// subtitles ticked.
#[test]
fn the_samples_several_subtitles() {
    let mut d = VideoDialog::blank(PathBuf::from("."));
    d.show_sample();
    d.tick_sample_subs();
    let s = d.chosen_subs();
    assert_eq!(s.langs, ["de", "en-orig"]);
    assert!(s.automatic && s.with_uploaders);
}

/// Save part of a video: From / To start as the whole video, a part typed is checked against the
/// video, marks the file name (the person's own name kept before the mark), sizes the download by
/// its share and goes with it; an impossible one adds nothing.
#[test]
fn a_part_of_the_video() {
    let mut d = VideoDialog::blank(PathBuf::from("."));
    d.show_sample();
    // The sample is 1830 s long: 0:00 to 30:30, the whole of it.
    assert_eq!(
        (d.part_from.as_str(), d.part_to.as_str()),
        ("0:00", "30:30")
    );
    assert_eq!(d.take(), Ok(Default::default()));
    let Some(VideoOut::One(whole)) = d.added() else {
        panic!("nothing added")
    };
    assert!(whole.take.is_whole());
    d.show_sample_part("");
    let take = d.take().unwrap();
    assert_eq!(take, take_of(60, 150, true));
    assert!(d.name.ends_with(" (1m00s-2m30s).mp4"), "{}", d.name);
    // Other times: the mark follows, the rest of the name as the person left it.
    d.name = format!("My talk{}", &d.name[d.name.find(" (").unwrap()..]);
    d.part_to = "3:00".into();
    d.follow_mark();
    assert_eq!(d.name, "My talk (1m00s-3m00s).mp4");
    let Some(VideoOut::One(a)) = d.added() else {
        panic!("nothing added")
    };
    assert_eq!(a.take, take_of(60, 180, true));
    // Its size: its share (120 s of 1830) of the whole choice's, an estimate.
    let full = whole.size.unwrap();
    assert_eq!(a.size, Some((full as f64 * 120.0 / 1830.0) as u64));
    assert!(a.size_approx);
    // To before From: said, and nothing added.
    d.show_sample_part("error");
    assert_eq!(d.take(), Err(mdm_tools::video::SectionError::Order));
    assert_eq!(
        part_error_text(mdm_tools::video::SectionError::Order),
        "To must come after From."
    );
    assert!(d.added().is_none());
    d.part_from = "29:00".into();
    d.part_to = "31:00".into();
    assert_eq!(
        part_error_text(d.take().unwrap_err()),
        "The video is only 30:30 long."
    );
}

fn take_of(start: u64, end: u64, exact: bool) -> mdm_tools::video::Take {
    mdm_tools::video::Take {
        section: Some(mdm_tools::video::Section {
            start,
            end: Some(end),
        }),
        exact,
        ..Default::default()
    }
}

/// A live broadcast: recorded from now unless From the start is chosen, with no size; the next
/// video looked up starts from now again.
#[test]
fn a_live_broadcast_and_where_its_recording_begins() {
    use mdm_tools::video::LiveFrom;
    let mut d = VideoDialog::blank(PathBuf::from("."));
    d.show_sample_live();
    assert_eq!(d.take().unwrap().live, Some(LiveFrom::Start));
    d.live_start = false;
    let Some(VideoOut::One(a)) = d.added() else {
        panic!("nothing added")
    };
    assert_eq!(a.take.live, Some(LiveFrom::Now));
    assert_eq!(a.size, None);
    d.show_sample_live();
    d.show_sample();
    assert_eq!(d.take().unwrap().live, None);
    assert!(!d.live_start);
}

/// With the sound alone, the song's cover is asked for and the answer handed on; a film says
/// nothing of it.
#[test]
fn a_songs_cover_is_chosen_with_it() {
    let covers = |d: &VideoDialog| match d.added() {
        Some(VideoOut::One(add)) => add.covers,
        _ => panic!("a video is added"),
    };
    let mut d = looked_up(true);
    let (song, film) = rows(&d);
    choose(&mut d, film);
    assert_eq!(covers(&d), None);
    choose(&mut d, song);
    assert_eq!(covers(&d), Some(true));
    let mut d = d.with_covers(false);
    choose(&mut d, song);
    assert_eq!(covers(&d), Some(false));
}

/// "More choices..." shows every kind of picture, the first of them chosen, and is gone then;
/// one for televisions is among the sizes from the start.
#[test]
fn more_qualities_come_under_the_list() {
    let mut d = VideoDialog::blank(PathBuf::from("Videos"));
    d.show_sample_dubbed();
    let short = d.video.as_ref().unwrap().1.len();
    let labels = |d: &VideoDialog| -> Vec<String> {
        let all = &d.video.as_ref().unwrap().1;
        all.iter().map(|c| choice_label(&c.label)).collect()
    };
    let tv = choice_label(&format!("{} 1080p MP4", mdm_tools::resolve::COMPATIBLE));
    assert!(labels(&d).contains(&tv), "{:?}", labels(&d));
    assert!(!d.more.is_empty());
    d.show_more();
    assert_eq!(d.chosen, short);
    assert!(labels(&d)[short].contains("2160p 60fps HDR AV1 MP4"));
    assert!(d.more.is_empty());
    d.show_more();
    assert_eq!(d.chosen, short, "once");
}

/// The subtitles alone can be asked for: one language at least is ticked then, and what was
/// ticked for it isn't remembered for the next video.
#[test]
fn the_subtitles_alone_are_a_choice() {
    let mut d = VideoDialog::blank(PathBuf::from("Videos"));
    d.show_sample();
    d.show_more();
    let rows = &d.video.as_ref().unwrap().1;
    let row = rows.len() - 1;
    assert_eq!(choice_label(&rows[row].label), "Subtitles only");
    d.sub_picks.clear();
    choose(&mut d, row);
    let Some(VideoOut::One(add)) = d.added() else {
        panic!("the subtitles are added")
    };
    assert!(!add.subs.langs.is_empty());
    assert!(add.remember.is_none());
    assert!(add.take.is_whole());
    assert!(d.name.ends_with(".srt"), "{}", d.name);
}

/// A dubbed video is downloaded in the language chosen last time, and the choice goes with it.
#[test]
fn a_dubbed_video_is_heard_in_the_language_chosen() {
    let add = |d: &VideoDialog| match d.added() {
        Some(VideoOut::One(add)) => (add.take.sounds.clone(), add.heard.clone()),
        _ => panic!("a video is added"),
    };
    let blank = || VideoDialog::blank(PathBuf::from("Videos"));
    let mut d = blank();
    d.show_sample_dubbed();
    assert_eq!(add(&d), (vec![], Some(vec![])), "the usual one");
    let mut d = blank().with_sounds(vec!["fr".into()]);
    d.show_sample_dubbed();
    let french = vec!["fr-FR".to_owned()];
    assert_eq!(add(&d), (french.clone(), Some(french)));
    // One heard in one language alone: the last choice isn't touched.
    let mut d = blank().with_sounds(vec!["fr".into()]);
    d.show_sample();
    assert_eq!(add(&d), (vec![], None));
}

/// A video with chapters can be saved as a file for each of them too; another isn't asked.
#[test]
fn a_video_with_chapters_is_offered_in_files() {
    let asked = |d: &VideoDialog| d.take().unwrap().per_chapter;
    let mut d = VideoDialog::blank(PathBuf::from("Videos"));
    d.show_sample_dubbed();
    assert!(d.in_chapters() && !asked(&d), "not unless it is ticked");
    d.per_chapter = true;
    assert!(asked(&d));
    d.show_sample();
    assert!(!d.in_chapters() && !asked(&d));
}

/// The part's mark replaces the last one before the extension, and only that.
#[test]
fn the_parts_mark_in_a_name() {
    let mark = Some(" (1m00s-2m30s)");
    assert_eq!(remark("Talk.mp4", None, mark), "Talk (1m00s-2m30s).mp4");
    assert_eq!(
        remark("Talk (1m00s-2m30s).mp4", mark, Some(" (5s-9s)")),
        "Talk (5s-9s).mp4"
    );
    assert_eq!(
        remark("Talk (5s-9s).mp4", Some(" (5s-9s)"), None),
        "Talk.mp4"
    );
    // A name changed so the old mark is gone: the new one is added.
    assert_eq!(
        remark("Renamed.mkv", Some(" (5s-9s)"), Some(" (1s-2s)")),
        "Renamed (1s-2s).mkv"
    );
    assert_eq!(
        remark("No extension", None, Some(" (1s-2s)")),
        "No extension (1s-2s)"
    );
}

/// A YouTube page whose player was offered only SABR, and a yt-dlp that found no format: said in
/// plain words; any other failure, or a page that said nothing of SABR, as before.
#[test]
fn only_sabr_offered_is_said_plainly() {
    let facts = |sabr| mdm_ipc::page::YouTubeFacts {
        video: "aqz-KE-bpKQ".into(),
        sabr,
        ..Default::default()
    };
    let none = "ERROR: [youtube] aqz-KE-bpKQ: Requested format is not available";
    assert!(sabr_lookup_error(none, Some(&facts(true))).is_some_and(|w| w.contains("SABR")));
    assert!(sabr_lookup_error("ERROR: no video formats found", Some(&facts(true))).is_some());
    assert_eq!(sabr_lookup_error(none, Some(&facts(false))), None);
    assert_eq!(sabr_lookup_error(none, None), None);
    let other = "ERROR: [youtube] aqz-KE-bpKQ: Video unavailable";
    assert_eq!(sabr_lookup_error(other, Some(&facts(true))), None);
}

/// A look-up that found no picture is made again once what reads the page's scripts is there;
/// one that did, a broadcast, a playlist and any other failure aren't.
#[test]
fn a_look_up_without_a_picture_is_made_again() {
    let none = |e: &str| super::words::no_format(e);
    assert!(none(
        "ERROR: [youtube] aqz-KE-bpKQ: Requested format is not available"
    ));
    assert!(none("WARNING: Only images are available for download."));
    assert!(!none("ERROR: [youtube] aqz-KE-bpKQ: Video unavailable"));
    assert!(!none("ERROR: unable to download webpage: HTTP Error 404"));
    // Only the sites whose pages need it.
    assert!(!crate::autohelpers::scripts::missing_for(
        "https://video.example/watch?v=1"
    ));
}

/// The stream read beside yt-dlp's look-up: the first HLS or DASH stream the page's own data
/// named, never a file (the menu lists those at once).
#[test]
fn the_page_named_stream_read_beside_yt_dlp() {
    let s = |url: &str, kind: &str| mdm_ipc::page::PageStream {
        url: url.into(),
        kind: kind.into(),
        ..Default::default()
    };
    let mut cmd = mdm_ipc::Command::default();
    assert_eq!(crate::videolookup::page_stream_of(&cmd), None);
    cmd.page_streams = vec![s("https://cdn.test/a.mp4", "file")];
    assert_eq!(crate::videolookup::page_stream_of(&cmd), None);
    cmd.page_streams
        .push(s("https://social.test/p#ddm-dash-1", "dash"));
    cmd.page_streams.push(s("https://cdn.test/b.m3u8", "hls"));
    assert_eq!(
        crate::videolookup::page_stream_of(&cmd).as_deref(),
        Some("https://social.test/p#ddm-dash-1")
    );
}
