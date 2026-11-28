//! Find subtitles' own checks: the hash, names, languages, ranking, encodings, archives and the
//! saved name; the providers against fake servers (`fake`).

use std::path::Path;

use super::*;

mod fake;

// ---- The hash ----------------------------------------------------------------------------------

/// The sum written out the long way (u128, then cut to 64 bits): the same as the wrapping one.
fn slow_hash(size: u64, head: &[u8], tail: &[u8]) -> String {
    let mut sum: u128 = u128::from(size);
    for w in head.chunks(8).chain(tail.chunks(8)) {
        let mut b = [0u8; 8];
        b.copy_from_slice(w);
        sum += u128::from(u64::from_le_bytes(b));
    }
    format!("{:016x}", sum as u64)
}

#[test]
fn the_hash_is_the_size_and_both_ends_summed() {
    let size = 3 * CHUNK + 12_345;
    let file: Vec<u8> = (0..size).map(|i| (i * 7 + i / 251) as u8).collect();
    let head = &file[..CHUNK as usize];
    let tail = &file[(size - CHUNK) as usize..];
    let h = moviehash(size, head, tail).unwrap();
    assert_eq!(h, slow_hash(size, head, tail));
    assert_eq!(h.len(), 16);
    // All zeros: the size alone, as OpenSubtitles' reference code gives it.
    let zeros = vec![0u8; CHUNK as usize];
    assert_eq!(
        moviehash(4_295_033_000, &zeros, &zeros).unwrap(),
        "00000001000100a8"
    );
    // Too short for both ends, or ends of another length: none.
    assert_eq!(moviehash(2 * CHUNK - 1, head, tail), None);
    assert_eq!(moviehash(size, &head[1..], tail), None);
    // From a file, and from a stream (a torrent's).
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v.mkv");
    std::fs::write(&path, &file).unwrap();
    assert_eq!(moviehash_file(&path).unwrap(), Some(h.clone()));
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut cur = std::io::Cursor::new(file.clone());
    assert_eq!(
        rt.block_on(moviehash_reader(&mut cur, size)).unwrap(),
        Some(h)
    );
    std::fs::write(&path, b"short").unwrap();
    assert_eq!(moviehash_file(&path).unwrap(), None);
}

/// OpenSubtitles' published sample: breakdance.avi (12,909,756 bytes) hashes to
/// 8e245d9679d31e12. Its two ends fetched by HTTP ranges from opensubtitles.org (the network):
///   cargo test -p mdm-tools published_sample -- --ignored
#[test]
#[ignore]
fn the_hash_of_opensubtitles_published_sample() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let url = "https://www.opensubtitles.org/addons/avi/breakdance.avi";
    let size: u64 = 12_909_756;
    let range = |from: u64| async move {
        reqwest::Client::builder()
            .user_agent(crate::USER_AGENT)
            .build()
            .unwrap()
            .get(url)
            .header("Range", format!("bytes={from}-{}", from + CHUNK - 1))
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap()
            .to_vec()
    };
    let (head, tail) = rt.block_on(async { (range(0).await, range(size - CHUNK).await) });
    assert_eq!(
        moviehash(size, &head, &tail).as_deref(),
        Some("8e245d9679d31e12")
    );
}

/// Gestdown's live API answers as DDM reads it: asked for an open film's name as a series
/// (Sintel, Blender's), it answers without an error (no such show: nothing found).
///   cargo test -p mdm-tools gestdown_answers -- --ignored
#[test]
#[ignore]
fn gestdown_answers_as_read() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let cfg = Config::new(crate::net(mdm_engine::Proxy::System));
    let q = Query {
        name: parse("Sintel.S01E01.mkv", None, None),
        size: None,
        hash: None,
        langs: vec!["en".into()],
    };
    let found = rt.block_on(search(&cfg, &q));
    assert!(found.problems.is_empty(), "{:?}", found.problems);
}

// ---- Names -------------------------------------------------------------------------------------

#[test]
fn names_are_read_as_releases_are_named() {
    let p = parse("Sintel.2010.1080p.BluRay.x264-GRP.mkv", None, None);
    assert_eq!(p.title, "Sintel");
    assert_eq!(p.year, Some(2010));
    assert_eq!(p.resolution, Some(1080));
    assert_eq!(p.source, Some(Source::BluRay));
    assert_eq!(p.group.as_deref(), Some("GRP"));
    assert_eq!(p.episode, None);

    let p = parse(
        "The.Expanse.S02E05.Home.1080p.AMZN.WEB-DL.DDP5.1.H.264-NTb.mkv",
        None,
        None,
    );
    assert_eq!(p.title, "The Expanse");
    assert_eq!(p.episode, Some((2, 5)));
    assert_eq!(p.source, Some(Source::Web));
    assert_eq!(p.group.as_deref(), Some("NTb"));

    // A title that is a number, a year in the title, a remake's year.
    assert_eq!(parse("1917.2019.720p.WEBRip.mp4", None, None).title, "1917");
    let p = parse("Blade.Runner.2049.2017.2160p.UHD.BluRay.mkv", None, None);
    assert_eq!(
        (p.title.as_str(), p.year),
        ("Blade Runner 2049", Some(2017))
    );
    let p = parse(
        "Doctor Who (2005) - 1x02 - The End of the World.avi",
        None,
        None,
    );
    assert_eq!(
        (p.title.as_str(), p.year, p.episode),
        ("Doctor Who", Some(2005), Some((1, 2)))
    );

    // A fansub: the group in brackets, the episode after a dash.
    let p = parse(
        "[SubsPlease] Sousou no Frieren - 07 (1080p) [ABCD1234].mkv",
        None,
        None,
    );
    assert_eq!(p.title, "Sousou no Frieren");
    assert_eq!(p.group.as_deref(), Some("SubsPlease"));
    assert_eq!(p.episode, Some((1, 7)));

    // "WEB-DL" at the end is no group; the app's finer episode reader wins.
    assert_eq!(parse("Show.S01E01.720p.WEB-DL.mkv", None, None).group, None);
    assert_eq!(
        parse("Show.Staffel.1.Folge.3.mkv", None, Some((1, 3))).episode,
        Some((1, 3))
    );

    // A name without the release's words takes its folder's.
    let p = parse(
        "grp-sintel.mkv",
        Some("Sintel.2010.1080p.BluRay.x264-GRP"),
        None,
    );
    assert_eq!((p.title.as_str(), p.year), ("Sintel", Some(2010)));
    assert_eq!(p.source, Some(Source::BluRay));
    let p = parse("S01E02.mkv", Some("The.Expanse.S01.1080p.WEB-DL-NTb"), None);
    assert_eq!((p.title.as_str(), p.episode), ("The Expanse", Some((1, 2))));
    assert_eq!(p.group.as_deref(), Some("NTb"));
}

// ---- Languages ---------------------------------------------------------------------------------

#[test]
fn languages_in_the_order_wanted() {
    assert_eq!(langs::from_ui("de"), "de");
    assert_eq!(langs::from_ui("pt-br"), "pt-br");
    assert_eq!(langs::from_ui("pt"), "pt-pt");
    assert_eq!(langs::from_ui("zh-hans"), "zh-cn");
    assert_eq!(langs::from_ui("zh-hant"), "zh-tw");
    assert_eq!(langs::from_ui("sr-latn"), "sr");
    assert_eq!(langs::from_ui("nb"), "no");
    assert_eq!(langs::from_ui("ca-es-valencia"), "ca");
    // The interface's, then those picked before, then English; each once, four at most.
    assert_eq!(langs::wanted("ar", &[]), ["ar", "en"]);
    assert_eq!(
        langs::wanted("de", &["fr".into(), "de".into(), "es".into(), "it".into()]),
        ["de", "fr", "es", "it"]
    );
    assert_eq!(langs::wanted("en", &["fr".into()]), ["en", "fr"]);
    // Providers' tags.
    for (tag, code) in [
        ("pt-BR", "pt-br"),
        ("pob", "pt-br"),
        ("por", "pt-pt"),
        ("English", "en"),
        ("ger", "de"),
        ("deu", "de"),
        ("zh-CN", "zh-cn"),
        ("chi", "zh-cn"),
        ("zh-TW", "zh-tw"),
        ("es-MX", "es"),
        ("Arabic", "ar"),
    ] {
        assert_eq!(langs::normalize(tag).as_deref(), Some(code), "{tag}");
    }
    assert_eq!(langs::normalize(""), None);
    assert_eq!(langs::file_tag("pt-br"), "pt-BR");
    assert_eq!(langs::file_tag("en"), "en");
    assert_eq!(langs::alpha3("de"), Some("deu"));
    assert_eq!(langs::native("ar"), "العربية");
    assert!(langs::all().count() > 40);
}

// ---- Ranking -----------------------------------------------------------------------------------

pub(super) fn cand(provider: Provider, id: &str, lang: &str, release: &str) -> Candidate {
    Candidate {
        provider,
        id: id.into(),
        lang: lang.into(),
        release: release.into(),
        title: String::new(),
        year: None,
        episode: None,
        downloads: None,
        rating: None,
        hash_match: false,
        hearing_impaired: false,
        forced: false,
        machine: false,
        via: String::new(),
        score: 0,
    }
}

fn query(name: &str, langs: &[&str]) -> Query {
    Query {
        name: parse(name, None, None),
        size: None,
        hash: None,
        langs: langs.iter().map(|l| (*l).to_owned()).collect(),
    }
}

#[test]
fn synced_first_then_language_then_the_release() {
    let q = query("Sintel.2010.1080p.WEB-DL.x264-GRP.mkv", &["de", "en"]);
    let mut synced = cand(
        Provider::OpenSubtitles,
        "1",
        "en",
        "Sintel.2010.720p.BluRay",
    );
    synced.hash_match = true;
    let mut de = cand(
        Provider::OpenSubtitles,
        "2",
        "de",
        "Sintel.2010.1080p.WEB-DL-GRP",
    );
    de.title = "Sintel".into();
    de.year = Some(2010);
    let mut de_other = cand(Provider::OpenSubtitles, "3", "de", "Sintel.2010.DVDRip");
    de_other.title = "Sintel".into();
    de_other.year = Some(2010);
    de_other.downloads = Some(90_000);
    let mut wrong = cand(Provider::OpenSubtitles, "4", "de", "Big.Buck.Bunny.2008");
    wrong.title = "Big Buck Bunny".into();
    let fr = cand(
        Provider::OpenSubtitles,
        "5",
        "fr",
        "Sintel.2010.1080p.WEB-DL-GRP",
    );
    let (r, clear) = rank(
        &q,
        vec![de_other.clone(), wrong, fr, de.clone(), synced.clone()],
    );
    let ids: Vec<&str> = r.iter().map(|c| c.id.as_str()).collect();
    // Synced to this file wins; then German timed to this release, before the popular DVD one;
    // another film and a language not wanted are left out.
    assert_eq!(ids, ["1", "2", "3"]);
    assert!(!clear, "the synced one isn't in the first language: asked");
    assert!(release_match(&q, &de) && !release_match(&q, &de_other));

    // Synced and in the first language: taken by itself.
    let mut synced_de = synced.clone();
    synced_de.lang = "de".into();
    assert!(rank(&q, vec![synced_de, de_other.clone()]).1);
    // Timed to this release, well ahead of the next: taken; two alike: asked.
    assert!(rank(&q, vec![de.clone(), de_other.clone()]).1);
    let mut de_twin = de.clone();
    de_twin.id = "6".into();
    assert!(!rank(&q, vec![de.clone(), de_twin]).1);
    // Only a popular one of another release: asked.
    assert!(!rank(&q, vec![de_other]).1);
    // The same subtitle twice (two searches found it): once.
    assert_eq!(rank(&q, vec![de.clone(), de.clone()]).0.len(), 1);
}

#[test]
fn a_series_wants_its_own_episode() {
    let q = query("The.Expanse.S02E05.1080p.WEB-DL-NTb.mkv", &["en"]);
    let ep = |id: &str, e: (u32, u32), release: &str| {
        let mut c = cand(Provider::Gestdown, id, "en", release);
        c.title = "The Expanse".into();
        c.episode = Some(e);
        c
    };
    let mut forced = ep("f", (2, 5), "WEB-DL NTb");
    forced.forced = true;
    let mut hi = ep("hi", (2, 5), "WEB-DL NTb");
    hi.hearing_impaired = true;
    let (r, clear) = rank(
        &q,
        vec![
            ep("other", (2, 6), "WEB-DL NTb"),
            ep("ok", (2, 5), "WEB-DL NTb"),
            forced,
            hi,
            ep("tv", (2, 5), "HDTV KILLERS"),
        ],
    );
    let ids: Vec<&str> = r.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids[0], "ok");
    assert!(!ids.contains(&"other"), "another episode is left out");
    assert_eq!(*ids.last().unwrap(), "f", "foreign parts only go last");
    assert!(ids.iter().position(|i| *i == "hi") > Some(0));
    assert!(clear);
    // A film's subtitle never fits a series' episode, nor an episode's a film.
    let film = cand(Provider::OpenSubtitles, "film", "en", "The.Expanse.2015");
    assert!(rank(&q, vec![film]).0.is_empty());
    let q = query("Sintel.2010.mkv", &["en"]);
    assert!(rank(&q, vec![ep("e", (1, 1), "Sintel")]).0.is_empty());
}

// ---- Encodings and formats ---------------------------------------------------------------------

fn srt(lines: &[&str]) -> String {
    let mut s = String::new();
    for (i, l) in lines.iter().enumerate() {
        s.push_str(&format!(
            "{}\r\n00:00:{:02},000 --> 00:00:{:02},500\r\n{l}\r\n\r\n",
            i + 1,
            i * 3,
            i * 3 + 2
        ));
    }
    s
}

#[test]
fn legacy_encodings_become_utf8() {
    let fr = srt(&[
        "Où êtes-vous allés cet été ?",
        "Déjà vu, à côté de la forêt.",
        "Ça m'étonne, c'était génial.",
        "Nous sommes arrivés très tôt à l'hôtel.",
    ]);
    let ar = srt(&[
        "مرحبا، كيف حالك اليوم؟",
        "أنا بخير، شكرا جزيلا لك.",
        "هل رأيت التنين في الجبال؟",
        "لقد كان يبحث عن صديقه القديم.",
        "سنذهب معا إلى المدينة غدا.",
    ]);
    let zh = srt(&[
        "你好，今天过得怎么样？",
        "我很好，谢谢你的关心。",
        "你在山里看到那条龙了吗？",
        "它一直在寻找它的老朋友。",
    ]);
    let ru = srt(&[
        "Привет, как у тебя дела сегодня?",
        "Я в порядке, большое спасибо.",
        "Ты видел дракона в горах?",
    ]);
    for (text, enc, lang) in [
        (&fr, encoding_rs::WINDOWS_1252, "fr"),
        (&ar, encoding_rs::WINDOWS_1256, "ar"),
        (&zh, encoding_rs::GB18030, "zh-cn"),
        (&ru, encoding_rs::WINDOWS_1251, "ru"),
    ] {
        let (bytes, _, bad) = enc.encode(text);
        assert!(!bad);
        let got = decode(&bytes, Some(lang));
        assert_eq!(got, text.replace("\r\n", "\n"), "{}", enc.name());
        assert_eq!(format_of(&got), Some(Format::Srt));
    }
    // UTF-8 with and without its mark, UTF-16 with its mark and without.
    let plain = fr.replace("\r\n", "\n");
    let mut bom = vec![0xef, 0xbb, 0xbf];
    bom.extend_from_slice(fr.as_bytes());
    assert_eq!(decode(&bom, None), plain);
    assert_eq!(decode(fr.as_bytes(), Some("ar")), plain);
    let mut le = vec![0xff, 0xfe];
    le.extend(fr.encode_utf16().flat_map(u16::to_le_bytes));
    assert_eq!(decode(&le, None), plain);
    let be: Vec<u8> = fr.encode_utf16().flat_map(u16::to_be_bytes).collect();
    assert_eq!(decode(&be, None), plain);
}

#[test]
fn only_srt_ass_and_vtt_are_kept() {
    assert_eq!(format_of(&srt(&["Hello"])), Some(Format::Srt));
    assert_eq!(
        format_of("WEBVTT\n\n00:01.000 --> 00:04.000\nHello\n"),
        Some(Format::Vtt)
    );
    assert_eq!(
        format_of(
            "[Script Info]\nTitle: x\n\n[Events]\nFormat: Layer, Start, End, Text\nDialogue: 0,0:00:01.00,0:00:02.00,Hi\n"
        ),
        Some(Format::Ass)
    );
    for not in [
        "<!DOCTYPE html><html><body>Too many requests</body></html>",
        "{100}{200}A MicroDVD line",
        "Just some text",
        "",
    ] {
        assert_eq!(format_of(not), None, "{not}");
    }
    assert_eq!(
        text::subtitle_text(b"MZ\x90\x00\x03\x00\x00\x00\x04\x00", "en"),
        Err(Problem::NotSubtitle)
    );
    let big = vec![b'a'; (MAX_FILE + 1) as usize];
    assert_eq!(text::subtitle_text(&big, "en"), Err(Problem::TooBig));
}

// ---- Archives ----------------------------------------------------------------------------------

pub(super) fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut z = zip::ZipWriter::new(&mut buf);
    for (name, bytes) in files {
        z.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(bytes).unwrap();
    }
    z.finish().unwrap();
    buf.into_inner()
}

#[test]
fn archives_give_their_subtitle_and_nothing_else() {
    let s = srt(&["Hello"]);
    // A zip with notes and a program beside the subtitle: the subtitle only.
    let z = zip_of(&[
        ("readme.nfo", b"made by"),
        ("setup.exe", b"MZ\x90"),
        ("Sintel.en.srt", s.as_bytes()),
    ]);
    let (got, name) = archive::unpack(&z, None).unwrap();
    assert_eq!(got, s.as_bytes());
    assert_eq!(name.as_deref(), Some("Sintel.en.srt"));
    // A season pack: the episode wanted, not the largest.
    let e5 = srt(&["five"]);
    let e6 = srt(&["six, a longer episode's subtitle than the fifth's"]);
    let pack = zip_of(&[
        ("Show/Show.S02E06.srt", e6.as_bytes()),
        ("Show/Show.S02E05.srt", e5.as_bytes()),
    ]);
    let (got, name) = archive::unpack(&pack, Some((2, 5))).unwrap();
    assert_eq!(got, e5.as_bytes());
    assert_eq!(name.as_deref(), Some("Show.S02E05.srt"), "no folders");
    // A gzip.
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut gz, s.as_bytes()).unwrap();
    assert_eq!(
        archive::unpack(&gz.finish().unwrap(), None).unwrap().0,
        s.as_bytes()
    );
    // Plain text passes as it is (checked as a subtitle later).
    assert_eq!(archive::unpack(s.as_bytes(), None).unwrap().0, s.as_bytes());
    // Refused: a zip with no subtitle, RAR, 7z, a program, too big.
    assert_eq!(
        archive::unpack(&zip_of(&[("a.exe", b"MZ")]), None),
        Err(Problem::NotSubtitle)
    );
    for bad in [
        &b"Rar!\x1a\x07\x00"[..],
        b"7z\xbc\xaf\x27\x1c",
        b"MZ\x90\x00",
    ] {
        assert_eq!(archive::unpack(bad, None), Err(Problem::NotSubtitle));
    }
    let huge = vec![b'1'; (MAX_DOWNLOAD + 1) as usize];
    assert_eq!(archive::unpack(&huge, None), Err(Problem::TooBig));
}

// ---- Saved beside the video --------------------------------------------------------------------

#[test]
fn saved_beside_the_video_never_over_the_persons_own() {
    let dir = tempfile::tempdir().unwrap();
    let video = dir.path().join("Sintel.2010.1080p.mkv");
    std::fs::write(&video, b"video").unwrap();
    let sub = |lang: &str, text: &str| Subtitle {
        text: text.into(),
        format: Format::Srt,
        lang: lang.into(),
    };
    let first = save(&video, &sub("en", "one"), &|_| false).unwrap();
    assert_eq!(first, dir.path().join("Sintel.2010.1080p.en.srt"));
    assert_eq!(std::fs::read_to_string(&first).unwrap(), "one");
    // The same text: the same file. Another, where the person's file is: the next name.
    assert_eq!(save(&video, &sub("en", "one"), &|_| false).unwrap(), first);
    let second = save(&video, &sub("en", "two"), &|_| false).unwrap();
    assert_eq!(second, dir.path().join("Sintel.2010.1080p.en.2.srt"));
    assert_eq!(std::fs::read_to_string(&first).unwrap(), "one");
    // One DDM wrote itself is replaced.
    let again = save(&video, &sub("en", "three"), &|p: &Path| p == first).unwrap();
    assert_eq!(again, first);
    assert_eq!(std::fs::read_to_string(&first).unwrap(), "three");
    // A regional language's tag, another format.
    let br = Subtitle {
        format: Format::Ass,
        ..sub("pt-br", "[Script Info]")
    };
    assert_eq!(
        save(&video, &br, &|_| false).unwrap(),
        dir.path().join("Sintel.2010.1080p.pt-BR.ass")
    );
    assert_eq!(
        path_for(Path::new("/v/Show.S01E02.mkv"), "en", Format::Srt),
        Path::new("/v/Show.S01E02.en.srt")
    );
}
